//! One FIFO for presented positions. Barriers retry the latest failed save and
//! acknowledge only after the durable write; speculative pages never enter it.
//! Reading statistics ride the same FIFO, best effort: a failed write is
//! logged and retried at the next barrier, never reported. Finished history
//! reports its optional outcome separately; it never retries the required status
//! solely for history. Derived files wait until idle, after acknowledgement.
use super::{BookState, BookWrite, HiddenSection, Store};
use crate::lock::MutexExt;
use crate::stats::{Sitting, Title, store::Finish, store::Recorder};
use crate::{
    document::Position, document::pdf::PdfView, library::language::DetectedLanguage, platform::Waker,
    reader::speed::ReadingSpeed,
};
use anyhow::{Context, Result};
use std::sync::mpsc;
use std::thread::JoinHandle;

#[derive(Clone)]
pub struct Presented {
    pub position: Position,
    pub page: usize,
    pub progress: u32,
    /// Raw text progress when `progress` holds main progress that differs from it.
    pub raw_progress: Option<u32>,
    /// The book's left-out Contents entries, when ones that no longer
    /// resolve were dropped: they go with the next position save.
    pub hidden_sections: Option<Vec<HiddenSection>>,
    /// The book's reading speed, when it has samples.
    pub speed: Option<ReadingSpeed>,
    pub at: u64,
}
/// Something chosen for the book in the lookup card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// The dictionary set to look words up in.
    DictionarySet(String),
    /// The Wikipedia edition, by language code.
    WikipediaLanguage(String),
}
/// A change to the book's reading status made in the reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Reached the end: finished at this time (Unix seconds), ending a re-read.
    Finished(u64),
    /// *Undo* on the end-of-book sheet: unfinished at this time.
    Unfinished(u64),
    /// Reading a finished book again.
    Rereading,
    /// Resumed reading a "did not finish" book on a forward page turn.
    Resumed(u64),
}
enum Command {
    Save(Presented),
    ImportProgress(Box<crate::koreader::progress_import::WriteRequest>, mpsc::Sender<Result<bool>>),
    /// Saved in order with positions, so a page-turn save never writes back
    /// an older label.
    Status(Status),
    /// The global reading speed that seeds books opened for the first time.
    Seed(ReadingSpeed),
    /// The book's detected language, saved in order with its positions so
    /// neither write loses the other.
    Language(DetectedLanguage),
    /// The KOReader position offered, taken or recorded on open, saved in
    /// order with positions for the same reason.
    Seen(crate::koreader::Seen),
    /// The server position offered or answered (progress sync), in order
    /// with positions for the same reason.
    SyncAccepted(crate::sync::Seen, mpsc::Sender<Result<()>>),
    /// Reading statistics: snapshots of sittings, in order with positions
    /// so both update the same `BookState`.
    Stats(Vec<Sitting>),
    /// The book's name for the statistics.
    Title(Title),
    /// A PDF's view, crop and contrast, in order with positions.
    PdfView(PdfView),
    /// A lookup card choice, in order with positions; the sender gets the
    /// write's result, which the reader shows.
    Choice(Choice, mpsc::Sender<Result<()>>),
    /// Whether marked non-linear notes are left out of progress for this book,
    /// in order with positions.
    HideNotes(bool),
    /// The Contents entries left out of progress, in order with positions.
    HiddenSections(Vec<HiddenSection>),
    Flush(mpsc::Sender<Result<()>>),
    Stop,
    /// Explicitly confirmed exit only. Finish submitted commands without
    /// retrying the failed position/status on teardown.
    Discard,
}
trait Backend: Send + 'static {
    fn import_progress(&mut self, _request: &crate::koreader::progress_import::WriteRequest) -> Result<bool> {
        Ok(false)
    }
    fn save(&mut self, p: &Presented) -> Result<()>;
    fn flush_home(&mut self) {}
    fn seed(&mut self, _speed: &ReadingSpeed) -> Result<()> {
        Ok(())
    }
    fn language(&mut self, _detected: &DetectedLanguage) -> Result<()> {
        Ok(())
    }
    fn seen(&mut self, _seen: &crate::koreader::Seen) -> Result<()> {
        Ok(())
    }
    fn sync_seen(&mut self, _seen: &crate::sync::Seen) -> Result<()> {
        Ok(())
    }
    fn take_history(&mut self) -> Option<crate::stats::store::HistoryOutcome> {
        None
    }
    fn status(&mut self, _status: Status) -> Result<()> {
        Ok(())
    }
    fn stats(&mut self, _sittings: &[Sitting]) -> Result<()> {
        Ok(())
    }
    fn title(&mut self, _title: Title) {}
    /// Nothing is queued: deferred, derived writes may run.
    fn idle(&mut self) {}
    fn pdf_view(&mut self, _view: &PdfView) -> Result<()> {
        Ok(())
    }
    fn choice(&mut self, _choice: &Choice) -> Result<()> {
        Ok(())
    }
    fn hide_notes(&mut self, _hide: bool) -> Result<()> {
        Ok(())
    }
    fn hidden_sections(&mut self, _sections: &[HiddenSection]) -> Result<()> {
        Ok(())
    }
}
struct StoreBackend {
    store: Store,
    id: String,
    fresh_open: bool,
    home_dirty: bool,
    /// Last acknowledged state, retained to recognize deletion. Disk remains
    /// authoritative even when this handle's generation has not changed.
    cached: Option<(BookState, u64)>,
    /// Last position authorized by this Reader's Open or acknowledged save.
    expected_position: Option<Position>,
    revision: super::BookRevision,
    pending_status: Option<(Status, u64)>,
    history: Option<crate::stats::store::HistoryOutcome>,
    opened_book: Option<Box<crate::library::Book>>,
    source: Option<crate::library::files::ReaderSource>,
    source_verified: bool,
    /// `Store::book_saves` when the book opened: a removal after it (the
    /// book was deleted, from the web app say) is one to respect.
    opened_at: u64,
    /// The record was removed while the book was open: later writes would
    /// bring it back, so they stop.
    removed: bool,
    stats: Recorder,
}
impl StoreBackend {
    fn new(store: Store, id: String) -> Self {
        let stats = Recorder::new(store.root(), id.clone());

        let opened_at = store.book_saves();
        let revision = store.lock_books().revision(&store.book_path(&id));
        Self {
            store,
            id,
            fresh_open: true,
            home_dirty: false,
            cached: None,
            expected_position: None,
            revision,
            pending_status: None,
            history: None,
            opened_book: None,
            source: None,
            source_verified: false,
            opened_at,
            removed: false,
            stats,
        }
    }
    /// The book's state to change and write back while the returned lock is
    /// held, so no external write lands in between (`Store::lock_books`).
    /// None once the record was removed under this worker.
    fn take_state(&mut self) -> Result<Option<(BookState, u64, BookWrite)>> {
        if self.removed {
            return Ok(None);
        }
        let lock = self.store.lock_books();
        // An acknowledged Delete invalidates the old handle, including when
        // the physical source has disappeared or has already been replaced.
        let current = lock.revision(&self.store.book_path(&self.id));
        if current.removal != self.revision.removal {
            self.removed = true;
            return Ok(None);
        }
        if let Some(source) = &self.source {
            source.validate()?;
            if !self.source_verified {
                let book = self.opened_book.as_deref().context("Missing Reader enrollment")?;
                let index = self.store.library_to_edit()?;
                let row = crate::library::files::checked_source(&index, &self.id, &book.path)?;
                anyhow::ensure!(
                    row.available
                        && !row.fingerprint.is_empty()
                        && row.fingerprint == book.fingerprint
                        && crate::library::worker::fingerprint(&book.path, &|| false)? == row.fingerprint,
                    "Reader source changed. Reopen the original Library book."
                );
                source.validate()?;
                self.source_verified = true;
            }
        }
        let generation = self.store.book_saves();
        anyhow::ensure!(
            current.position == self.revision.position,
            "saved position revision changed; refusing stale Reader write"
        );
        // Re-read even when this handle's generation is unchanged: another
        // Store handle or an external repair need not share its counters.
        let cached = self.cached.as_ref();
        let state = match self.store.book_state_to_edit(&self.id)? {
            Some(state) => state,
            None if cached.is_some() || self.store.book_removed_since(&self.id, self.opened_at) => {
                log::info!("not saving the state of {}: it was removed", self.id);
                self.removed = true;
                return Ok(None);
            }
            None => BookState::default(),
        };
        if let Some(expected) = &self.expected_position {
            anyhow::ensure!(
                state.position == *expected,
                "saved position changed since Open; refusing stale Reader write"
            );
        }
        Ok(Some((state, generation, lock)))
    }
    /// Writes a state from `take_state` and lets go of the lock.
    fn write(&mut self, state: BookState, generation: u64, lock: BookWrite, presented: bool) -> Result<()> {
        self.write_with_history(state, generation, lock, presented, None)
    }
    fn write_with_history(
        &mut self,
        state: BookState,
        generation: u64,
        mut lock: BookWrite,
        presented: bool,
        finish: Option<Finish>,
    ) -> Result<()> {
        let result = self.store.write_book(&mut lock, &self.id, &state);
        if presented
            && (result.is_ok()
                || result.as_ref().is_err_and(|e| e.downcast_ref::<super::IndeterminateWrite>().is_some()))
        {
            // Even another presentation at the same anchor is a new owner revision.
            lock.presented(&self.store.book_path(&self.id));
        }
        if let Err(error) = result {
            // Publication may have happened. Keep the failure, but allow the
            // same pending position to retry its durability acknowledgement.
            if error.downcast_ref::<super::IndeterminateWrite>().is_some() {
                let path = self.store.book_path(&self.id);
                self.revision = lock.revision(&path);
                // The legacy writer has no persistent intent. Recover transient
                // acknowledgement loss while we still own both the exact effect
                // and BookWrite, before the seed pass can observe this change.
                // Never infer another history append from an unchanged Retry.
                if let Some(effect) = finish
                    && std::fs::File::open(&path).and_then(|f| f.sync_all()).is_ok()
                    && super::acknowledge_directory(path.parent().unwrap()).is_ok()
                {
                    self.history = Some(self.store.record_finished(&[(effect, self.stats.title().cloned())]));
                }
                if self.expected_position.is_some() {
                    self.expected_position = Some(state.position.clone());
                }
            }
            return Err(error);
        }
        self.revision = lock.revision(&self.store.book_path(&self.id));
        if let Some(finish) = finish {
            self.history = Some(self.store.record_finished(&[(finish, self.stats.title().cloned())]));
        }
        drop(lock);
        if self.expected_position.is_some() {
            self.expected_position = Some(state.position.clone());
        }
        self.cached = Some((state, generation));
        Ok(())
    }
}
impl Backend for StoreBackend {
    fn import_progress(&mut self, request: &crate::koreader::progress_import::WriteRequest) -> Result<bool> {
        use crate::koreader::progress_import::file_hash;
        anyhow::ensure!(request.id == self.id, "import book identity changed");
        let settings_guard = self.store.settings_write.lock_unpoisoned();
        let mut lock = self.store.lock_books();
        if self.store.reading_revision() != request.expected_book_saves
            || !lock.owns(&self.store.book_path(&self.id), request.expected_owner)
        {
            return Ok(false);
        }
        let mut state = self.store.book_checked(&self.id)?;
        if serde_json::to_value(&state)? != request.expected
            || state.finished
            || state.rereading
            || state.did_not_finish
        {
            return Ok(false);
        }
        if file_hash(&request.source_path)? != request.source_hash
            || file_hash(&request.history_path)? != request.history_hash
            || crate::library::worker::stamp(&std::fs::metadata(&request.book_path)?)? != request.book_stamp
        {
            return Ok(false);
        }
        if !state.position.0.is_empty() && request.source_read_at <= state.last_opened.max(state.status_at) {
            return Ok(false);
        }
        // Freeze preference scope through the atomic commit. The worker receipt is
        // checked after source hashing, immediately before claiming this write.
        if self.store.library_folders() != request.scope.roots
            || self.store.settings().text_files() != request.scope.text
            || request.scope.worker.progress_import_revision() != request.scope.revision
        {
            return Ok(false);
        }
        if lock.reading(&self.store.book_path(&self.id)) {
            return Ok(false);
        }
        state.position = request.position.clone();
        state.progress = request.progress;
        state.raw_progress = None;
        state.page = 0;
        state.koreader_seen = Some(request.source.clone());
        state.extra.insert("koreader_import_read_at".into(), request.source_read_at.into());
        self.store.write_book(&mut lock, &self.id, &state)?;
        self.store.book_saves.fetch_add(1, std::sync::atomic::Ordering::Release);
        drop(lock);
        drop(settings_guard);
        self.cached = None;
        // Import is not an open or a reading session. Only derived current progress changes.
        self.store.sync_home(&self.id, &state);
        Ok(true)
    }

    fn save(&mut self, p: &Presented) -> Result<()> {
        let Some((mut state, generation, lock)) = self.take_state()? else { return Ok(()) };
        state.presented(p, self.fresh_open);
        // `scripts/perf` reads this line.
        let started = std::time::Instant::now();
        let result = self.write(state, generation, lock, true);
        log::debug!("position write: {:?}, ok={}", started.elapsed(), result.is_ok());
        result?;
        // Update Home on the first presented save of an open session so this
        // book becomes the resume book; routine page turns defer Home until Flush.
        if self.fresh_open {
            if let Some((state, _)) = &self.cached {
                self.store.sync_home(&self.id, state);
            }
            self.fresh_open = false;
            self.home_dirty = false;
        } else {
            self.home_dirty = true;
        }
        Ok(())
    }
    fn flush_home(&mut self) {
        if !self.home_dirty {
            return;
        }
        self.home_dirty = false;
        // Re-read after any external write (another book's counts too, and
        // not every external write updates Home: `save_books`).
        match self.take_state() {
            Ok(Some((state, generation, lock))) => {
                drop(lock);
                self.store.sync_home(&self.id, &state);
                if self.expected_position.is_some() {
                    self.expected_position = Some(state.position.clone());
                }
                self.cached = Some((state, generation));
            }
            Ok(None) => {}
            Err(e) => log::warn!("updating Home summary: {e:#}"),
        }
    }
    fn seed(&mut self, speed: &ReadingSpeed) -> Result<()> {
        self.store.save_reading_speed(speed)
    }
    fn language(&mut self, detected: &DetectedLanguage) -> Result<()> {
        let Some((mut state, generation, lock)) = self.take_state()? else { return Ok(()) };
        state.language = Some(detected.clone());
        self.write(state, generation, lock, false)
    }
    fn seen(&mut self, seen: &crate::koreader::Seen) -> Result<()> {
        let Some((mut state, generation, lock)) = self.take_state()? else { return Ok(()) };
        state.koreader_seen = Some(seen.clone());
        self.write(state, generation, lock, false)
    }
    fn sync_seen(&mut self, seen: &crate::sync::Seen) -> Result<()> {
        let Some((mut state, generation, lock)) = self.take_state()? else { return Ok(()) };
        state.sync_seen = Some(seen.clone());
        self.write(state, generation, lock, false)
    }
    fn pdf_view(&mut self, view: &PdfView) -> Result<()> {
        let Some((mut state, generation, lock)) = self.take_state()? else { return Ok(()) };
        state.pdf = Some(view.clone());
        self.write(state, generation, lock, false)
    }
    fn choice(&mut self, choice: &Choice) -> Result<()> {
        let Some((mut state, generation, lock)) = self.take_state()? else { return Ok(()) };
        match choice {
            Choice::DictionarySet(set) => state.dictionary_set = Some(set.clone()),
            Choice::WikipediaLanguage(code) => state.wikipedia_language = Some(code.clone()),
        }
        self.write(state, generation, lock, false)
    }
    fn hide_notes(&mut self, hide: bool) -> Result<()> {
        let Some((mut state, generation, lock)) = self.take_state()? else { return Ok(()) };
        state.hide_notes = Some(hide);
        self.write(state, generation, lock, false)
    }
    fn hidden_sections(&mut self, sections: &[HiddenSection]) -> Result<()> {
        let Some((mut state, generation, lock)) = self.take_state()? else { return Ok(()) };
        state.hidden_sections = sections.to_vec();
        self.write(state, generation, lock, false)
    }
    fn take_history(&mut self) -> Option<crate::stats::store::HistoryOutcome> {
        self.history.take()
    }
    fn status(&mut self, status: Status) -> Result<()> {
        // Capture before checked I/O: a failed read still belongs to this
        // operation and must not acquire a newer status owner's authority.
        let retrying = self.pending_status.is_some_and(|(pending, _)| pending == status);
        if !retrying {
            let revision = self.store.lock_books().revision(&self.store.book_path(&self.id));
            self.pending_status = Some((status, revision.status));
        }
        let Some((mut state, generation, lock)) = self.take_state()? else { return Ok(()) };
        let status_revision = lock.revision(&self.store.book_path(&self.id)).status;
        let (_, expected) = self.pending_status.expect("status attempt owns a revision");
        anyhow::ensure!(
            status_revision == expected,
            "book status changed since failed {status:?}; refusing stale retry"
        );
        let old = state.clone();
        let changed = match status {
            Status::Finished(at) => state.mark_finished(true, at),
            Status::Unfinished(at) => state.mark_finished(false, at),
            Status::Rereading => {
                let start = state.finished && !state.rereading;
                state.rereading |= start;
                start
            }
            Status::Resumed(at) => state.mark_did_not_finish(false, at),
        };
        if !changed {
            if retrying {
                // A matching post-rename value isn't an acknowledgement.
                let path = self.store.book_path(&self.id);
                anyhow::ensure!(!super::frozen(&path), "Status storage is unavailable");
                std::fs::File::open(&path)?.sync_all()?;
                super::acknowledge_directory(path.parent().unwrap())?;
            }
            let mut lock = lock;
            lock.status_claim(&self.store.book_path(&self.id));
            self.pending_status = None;
            drop(lock);
            if self.expected_position.is_some() {
                self.expected_position = Some(state.position.clone());
            }
            self.cached = Some((state, generation));
            return Ok(());
        }
        let finish = Finish::between(&self.id, &old, &state, self.stats.zone());
        if let Err(error) = self.write_with_history(state, generation, lock, false, finish) {
            if error.downcast_ref::<super::IndeterminateWrite>().is_some() {
                self.pending_status = Some((status, self.revision.status));
            }
            return Err(error);
        }
        self.pending_status = None;
        // Home and Library show the new label on return.
        if let Some((state, _)) = &self.cached {
            self.store.sync_home(&self.id, state);
        }
        Ok(())
    }
    fn stats(&mut self, sittings: &[Sitting]) -> Result<()> {
        self.stats.write_sessions(sittings)?;
        let Some((mut state, generation, lock)) = self.take_state()? else { return Ok(()) };
        let mut stats = state.stats.take().unwrap_or_default();
        self.stats.apply(sittings, &mut stats);
        state.stats = Some(stats);
        let result = self.write(state, generation, lock, false);
        if result.is_ok() || result.as_ref().is_err_and(|e| e.downcast_ref::<super::IndeterminateWrite>().is_some()) {
            // This delta is in the published BookState, not necessarily durable.
            // Keep returning the failure so the FIFO retries acknowledgement.
            self.stats.state_saved(sittings);
        }
        result
    }
    fn title(&mut self, title: Title) {
        self.stats.set_title(title);
    }
    fn idle(&mut self) {
        if let Err(e) = self.stats.write_derived() {
            log::warn!("saving the statistics summary: {e:#}");
        }
    }
}
/// Writes statistics, keeping what failed (the latest snapshot of each
/// sitting) for the next try.
fn write_stats(backend: &mut impl Backend, failed: &mut Vec<Sitting>, sittings: Vec<Sitting>) {
    failed.retain(|f| !sittings.iter().any(|s| s.key == f.key));
    failed.extend(sittings);
    if failed.is_empty() {
        return;
    }
    match backend.stats(failed) {
        Ok(()) => failed.clear(),
        Err(e) => log::warn!("saving reading statistics: {e:#}"),
    }
}
type StatusQueue = std::collections::VecDeque<Status>;

/// Retry the retained legacy status with its original timestamp and revision fence.
fn drain_status(backend: &mut impl Backend, queue: &mut StatusQueue) -> Result<()> {
    while let Some(&status) = queue.front() {
        backend.status(status)?;
        queue.pop_front();
    }
    Ok(())
}

fn retry(backend: &mut impl Backend, failed: &mut Option<Presented>, failed_status: &mut StatusQueue) -> Result<()> {
    let saved = failed.as_ref().map_or(Ok(()), |p| backend.save(p));
    if saved.is_ok() {
        *failed = None;
    }
    saved.and(drain_status(backend, failed_status))
}
fn coalesce(mut c: Command, rx: &mpsc::Receiver<Command>, pending: &mut Option<Command>) -> Command {
    while matches!(c, Command::Save(_)) {
        match rx.try_recv() {
            // A dropped save's pruned Contents list goes with the one kept.
            Ok(Command::Save(mut next)) => {
                if let Command::Save(dropped) = &mut c
                    && next.hidden_sections.is_none()
                {
                    next.hidden_sections = dropped.hidden_sections.take();
                }
                c = Command::Save(next);
            }
            Ok(next) => {
                *pending = Some(next);
                break;
            }
            Err(_) => break,
        }
    }
    c
}
pub struct Writer {
    tx: mpsc::Sender<Command>,
    results: mpsc::Receiver<Result<()>>,
    history: mpsc::Receiver<crate::stats::store::HistoryOutcome>,
    join: Option<JoinHandle<()>>,
    reader_owner: Option<(Store, String)>,
}
impl Writer {
    #[cfg(test)]
    pub fn new(store: Store, id: String, waker: Waker) -> Self {
        Self::with_position(store, id, waker, None)
    }
    #[cfg(test)]
    pub(crate) fn at_open(
        store: Store,
        id: String,
        waker: Waker,
        position: Position,
        revision: super::BookRevision,
    ) -> Self {
        let receipt = store
            .selected_home_book()
            .filter(|b| b.id == id)
            .and_then(|b| crate::library::files::ReaderSource::open(&b.path).ok().map(|src| (b, src)));
        Self::with_source(store, id, waker, position, revision, receipt)
    }
    pub(crate) fn with_source(
        store: Store,
        id: String,
        waker: Waker,
        position: Position,
        revision: super::BookRevision,
        receipt: Option<(crate::library::Book, crate::library::files::ReaderSource)>,
    ) -> Self {
        let mut backend = StoreBackend::new(store.clone(), id.clone());
        if let Some((book, source)) = receipt {
            backend.opened_book = Some(Box::new(book));
            backend.source = Some(source);
        }
        backend.expected_position = Some(position);
        backend.revision = revision;
        store.lock_books().reader(&store.book_path(&id), true);
        let mut writer = Self::start_backend(waker, backend);
        writer.reader_owner = Some((store, id));
        writer
    }
    #[cfg(test)]
    fn with_position(store: Store, id: String, waker: Waker, position: Option<Position>) -> Self {
        store.lock_books().reader(&store.book_path(&id), true);
        let mut backend = StoreBackend::new(store.clone(), id.clone());
        backend.expected_position = position;
        let mut writer = Self::start_backend(waker, backend);
        writer.reader_owner = Some((store, id));
        writer
    }
    /// A conditional importer joins the same FIFO implementation without claiming a Reader.
    pub(crate) fn for_import(store: Store, id: String, waker: Waker) -> Self {
        Self::start_backend(waker, StoreBackend::new(store, id))
    }
    #[cfg(test)]
    fn start(waker: Waker, write: impl FnMut(&Presented) -> Result<()> + Send + 'static) -> Self {
        struct FnBackend<F>(F);
        impl<F: FnMut(&Presented) -> Result<()> + Send + 'static> Backend for FnBackend<F> {
            fn save(&mut self, p: &Presented) -> Result<()> {
                (self.0)(p)
            }
        }
        Self::start_backend(waker, FnBackend(write))
    }
    fn start_backend(waker: Waker, mut backend: impl Backend) -> Self {
        let (tx, commands) = mpsc::channel();
        let (results, rx) = mpsc::channel();
        let (history, history_rx) = mpsc::channel();
        let join = std::thread::Builder::new()
            .name("verso-position".into())
            .spawn(move || {
                let report_history = |backend: &mut _| {
                    if let Some(outcome) = Backend::take_history(backend) {
                        let _ = history.send(outcome);
                        waker.wake();
                    }
                };
                let mut failed = None;
                let mut failed_status = StatusQueue::new();
                let mut failed_stats = Vec::new();
                let mut was_error = false;
                let mut pending = None;
                // `clean`: nothing failed is left to retry, so a success
                // after an error is a recovery.
                let report = |result: Result<()>, was_error: &mut bool, clean: bool| match &result {
                    Err(e) => {
                        log::error!("saving position: {e:#}");
                        *was_error = true;
                        let _ = results.send(result);
                        waker.wake();
                    }
                    Ok(()) if *was_error && clean => {
                        *was_error = false;
                        let _ = results.send(result);
                        waker.wake();
                    }
                    Ok(()) => {}
                };
                loop {
                    let command = match pending.take() {
                        Some(command) => command,
                        None => match commands.try_recv() {
                            Ok(command) => command,
                            // After a barrier's acknowledgement rather than before it.
                            Err(mpsc::TryRecvError::Empty) => {
                                backend.idle();
                                match commands.recv() {
                                    Ok(command) => command,
                                    Err(_) => break,
                                }
                            }
                            Err(mpsc::TryRecvError::Disconnected) => break,
                        },
                    };
                    match coalesce(command, &commands, &mut pending) {
                        Command::ImportProgress(request, done) => {
                            let _ = done.send(backend.import_progress(&request));
                            waker.wake();
                        }
                        Command::Save(p) => {
                            let result = backend.save(&p);
                            failed = result.is_err().then_some(p);
                            report(result, &mut was_error, failed_status.is_empty());
                        }
                        Command::Status(status) => {
                            // Legacy status is a projection. An explicit later tap supersedes it.
                            failed_status.clear();
                            failed_status.push_back(status);
                            let result = drain_status(&mut backend, &mut failed_status);
                            report(result, &mut was_error, failed.is_none());
                        }
                        Command::Flush(done) => {
                            write_stats(&mut backend, &mut failed_stats, Vec::new());
                            let result = retry(&mut backend, &mut failed, &mut failed_status);
                            if result.is_ok() {
                                was_error = false;
                                backend.flush_home();
                            }
                            // The UI can consume failure/recovery notifications even
                            // while waiting at a barrier. Keep the acknowledgement separate.
                            if let Err(e) = &result {
                                report(Err(anyhow::anyhow!("{e:#}")), &mut was_error, false);
                            }
                            report_history(&mut backend);
                            let _ = done.send(result);
                        }
                        // Best effort: a missing seed only delays time left for a new book.
                        Command::Seed(speed) => {
                            if let Err(e) = backend.seed(&speed) {
                                log::warn!("saving reading speed: {e:#}");
                            }
                        }
                        // Best effort: without it the book is detected again on its next open.
                        Command::Language(detected) => {
                            if let Err(e) = backend.language(&detected) {
                                log::warn!("saving book language: {e:#}");
                            }
                        }
                        // Best effort: without it the same position is offered again.
                        Command::Seen(seen) => {
                            if let Err(e) = backend.seen(&seen) {
                                log::warn!("saving the KOReader position seen: {e:#}");
                            }
                        }
                        Command::SyncAccepted(seen, done) => {
                            let result = retry(&mut backend, &mut failed, &mut failed_status)
                                .and_then(|()| backend.sync_seen(&seen));
                            let _ = done.send(result);
                            waker.wake();
                        }
                        Command::Stats(sittings) => write_stats(&mut backend, &mut failed_stats, sittings),
                        Command::Title(title) => backend.title(title),
                        // Best effort: without it the book opens in its last saved view.
                        Command::PdfView(view) => {
                            if let Err(e) = backend.pdf_view(&view) {
                                log::warn!("saving the PDF view: {e:#}");
                            }
                        }
                        Command::Choice(choice, done) => {
                            let _ = done.send(backend.choice(&choice));
                        }
                        // Best effort: without it the book opens with its previous switch value.
                        Command::HideNotes(hide) => {
                            if let Err(e) = backend.hide_notes(hide) {
                                log::warn!("saving the hide-notes switch: {e:#}");
                            }
                        }
                        // Best effort: without it the book opens with its previous sections.
                        Command::HiddenSections(sections) => {
                            // A failed save's pruned list is older: its retry
                            // must not write it over this one.
                            if let Some(p) = &mut failed {
                                p.hidden_sections = None;
                            }
                            if let Err(e) = backend.hidden_sections(&sections) {
                                log::warn!("saving the sections left out of progress: {e:#}");
                            }
                        }
                        Command::Discard => break,
                        Command::Stop => {
                            write_stats(&mut backend, &mut failed_stats, Vec::new());
                            if let Err(e) = retry(&mut backend, &mut failed, &mut failed_status) {
                                log::error!("saving position: {e:#}");
                            }
                            if failed.is_none() {
                                backend.flush_home();
                            }
                            report_history(&mut backend);
                            break;
                        }
                    }
                    report_history(&mut backend);
                }
                backend.idle();
            })
            .expect("start position thread");
        Self { tx, results: rx, history: history_rx, join: Some(join), reader_owner: None }
    }
    /// One conditional import, acknowledged after its atomic write. Only a job worker waits.
    pub fn import_progress(
        &self,
        request: crate::koreader::progress_import::WriteRequest,
    ) -> Result<mpsc::Receiver<Result<bool>>> {
        let (done, result) = mpsc::channel();
        self.tx.send(Command::ImportProgress(Box::new(request), done)).context("position worker stopped")?;
        Ok(result)
    }
    pub fn save(&self, position: Presented) -> Result<()> {
        self.tx.send(Command::Save(position)).context("position worker stopped")
    }
    /// Queues the global reading speed; nothing waits for it.
    pub fn seed(&self, speed: ReadingSpeed) {
        let _ = self.tx.send(Command::Seed(speed));
    }
    /// Queues the book's detected language; nothing waits for it.
    pub fn save_language(&self, detected: DetectedLanguage) {
        let _ = self.tx.send(Command::Language(detected));
    }
    /// Queues a change to the finished label, after the positions before it.
    /// A failure shows like a failed position save and is retried at the
    /// next flush.
    pub fn status(&self, status: Status) {
        let _ = self.tx.send(Command::Status(status));
    }
    /// Queues sittings for the reading statistics; nothing waits for them.
    pub fn stats(&self, sittings: Vec<Sitting>) {
        let _ = self.tx.send(Command::Stats(sittings));
    }
    /// Names the book in the reading statistics.
    pub fn stats_title(&self, title: Title) {
        let _ = self.tx.send(Command::Title(title));
    }
    /// Queues the KOReader position dealt with on open; nothing waits for it.
    pub fn save_seen(&self, seen: crate::koreader::Seen) {
        let _ = self.tx.send(Command::Seen(seen));
    }
    /// A navigation decision becomes upload authorization only after preceding
    /// presented positions and this exact record have been durably saved.
    pub fn accept_sync(&self, seen: crate::sync::Seen) -> Result<mpsc::Receiver<Result<()>>> {
        let (done, result) = mpsc::channel();
        self.tx.send(Command::SyncAccepted(seen, done)).context("position worker stopped")?;
        Ok(result)
    }
    /// Queues a PDF's view; nothing waits for it.
    pub fn save_pdf_view(&self, view: PdfView) {
        let _ = self.tx.send(Command::PdfView(view));
    }
    /// Saves a lookup card choice after the positions before it, and waits
    /// for the write. A removed book stays removed.
    pub fn save_choice(&self, choice: Choice) -> Result<()> {
        let (done, result) = mpsc::channel();
        self.tx.send(Command::Choice(choice, done)).context("position worker stopped")?;
        result.recv().context("position worker stopped before saving")?
    }
    /// Queues the book's leave-notes-out-of-progress switch; nothing waits for it.
    pub fn save_hide_notes(&self, hide: bool) {
        let _ = self.tx.send(Command::HideNotes(hide));
    }
    /// Queues the book's left-out Contents entries; nothing waits for them.
    pub fn save_hidden_sections(&self, sections: Vec<HiddenSection>) {
        let _ = self.tx.send(Command::HiddenSections(sections));
    }
    pub fn drain(&self) -> impl Iterator<Item = Result<()>> + '_ {
        self.results.try_iter()
    }
    pub(crate) fn drain_history(&self) -> impl Iterator<Item = crate::stats::store::HistoryOutcome> + '_ {
        self.history.try_iter()
    }
    pub fn flush(&self) -> Result<()> {
        let (done, result) = mpsc::channel();
        self.tx.send(Command::Flush(done)).context("position worker stopped")?;
        result.recv().context("position worker stopped before completing saves")?
    }

    pub(crate) fn discard_unsaved(&mut self) {
        self.stop(Command::Discard);
    }
    fn stop(&mut self, command: Command) {
        if let Some(join) = self.join.take() {
            let _ = self.tx.send(command);
            let _ = join.join();
        }
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        // Also drain submitted saves during error unwinding / an unexpected close.
        self.stop(Command::Stop);
        if let Some((store, id)) = self.reader_owner.take() {
            store.lock_books().reader(&store.book_path(&id), false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    fn presented(page: usize) -> Presented {
        Presented {
            position: Position(format!("page-{page}")),
            page,
            progress: 1234,
            raw_progress: None,
            hidden_sections: None,
            speed: None,
            at: 42,
        }
    }
    #[test]
    fn a1_legacy_termination_gap_has_no_restart_replay() -> Result<()> {
        const CHILD_ROOT: &str = "VERSO_A1_TERMINATION_FIXTURE";
        if let Some(root) = std::env::var_os(CHILD_ROOT) {
            let store = Store::at(root.into());
            // The acknowledged BookState boundary, immediately before the
            // optional history call. Deliberately leave without that call.
            store.save_book("book", &BookState { finished: true, status_at: 1797552000, ..Default::default() })?;
            std::process::exit(0);
        }
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("stats/books.json");
        let seed = crate::stats::store::Books { version: 1, seeded: true, ..Default::default() };
        super::super::atomic(&path, &seed)?;
        let before = std::fs::read(&path)?;
        let status = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", "store::position::tests::a1_legacy_termination_gap_has_no_restart_replay", "--nocapture"])
            .env(CHILD_ROOT, dir.path())
            .status()?;
        assert!(status.success());
        let reopened = Store::at(dir.path().into());
        assert!(reopened.book_checked("book")?.finished);
        crate::stats::store::sync_books(&reopened, &crate::library::LibraryIndex::default(), &|| false)?;
        assert_eq!(std::fs::read(path)?, before, "the one-time seed is not history replay");
        Ok(())
    }

    #[test]
    fn a1_status_result_is_independent_of_optional_history_and_retry() -> Result<()> {
        use super::super::atomic::{Fault, inject_sequence};
        use crate::stats::store::HistoryOutcome;
        for (faults, expected) in [
            (vec![], HistoryOutcome::Saved),
            (vec![Fault::Write, Fault::Write], HistoryOutcome::Failed),
            (vec![Fault::PostRename, Fault::PostRename], HistoryOutcome::Uncertain),
        ] {
            let dir = tempfile::tempdir()?;
            let store = Store::at(dir.path().into());
            let mut backend = StoreBackend::new(store.clone(), "book".into());
            let path = dir.path().join("stats/books.json");
            inject_sequence(&faults.iter().map(|f| (path.clone(), *f)).collect::<Vec<_>>());
            backend.status(Status::Finished(1797552000))?;
            assert_eq!(backend.take_history(), Some(expected));
            assert!(store.book_checked("book")?.finished);
            assert!(backend.pending_status.is_none(), "history alone must never retry BookState");
            let before = std::fs::read(store.book_path("book"))?;
            retry(&mut backend, &mut None, &mut StatusQueue::new())?;
            assert_eq!(std::fs::read(store.book_path("book"))?, before);
            assert!(backend.take_history().is_none(), "Flush cannot claim history recovery");
            assert_eq!(
                crate::stats::store::read_books(dir.path()).books.get("book").map_or(0, |b| b.finished_dates.len()),
                usize::from(expected != HistoryOutcome::Failed)
            );
        }
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().into());
        let mut backend = StoreBackend::new(store.clone(), "book".into());
        super::super::inject_atomic_fault(store.book_path("book"), Fault::Write);
        assert!(backend.status(Status::Finished(1797552000)).is_err());
        assert!(!store.book_checked("book")?.finished);
        assert!(backend.take_history().is_none());
        assert!(!dir.path().join("stats/books.json").exists());
        Ok(())
    }

    #[test]
    fn published_book_totals_failure_retries_without_adding_the_sitting_again() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_owned());
        let mut backend = StoreBackend::new(store.clone(), "book".into());
        let sitting =
            Sitting { key: 1, dated: None, totals: crate::stats::Totals { secs: 60, pages: 2, ..Default::default() } };
        let path = store.book_path("book");
        super::super::inject_atomic_fault(path.clone(), super::super::AtomicFault::PostRename);
        assert!(backend.stats(std::slice::from_ref(&sitting)).is_err());
        let before = std::fs::read(&path)?;
        backend.stats(std::slice::from_ref(&sitting))?;
        super::super::preservation_evidence("r01-book-totals-published-retry", &before, &std::fs::read(&path)?);
        let stats = store.book_checked("book")?.stats.unwrap();
        assert_eq!(stats.totals(), sitting.totals);
        assert_eq!(stats.sessions, 1);
        Ok(())
    }

    #[test]
    fn matching_status_after_indeterminate_write_still_requires_directory_ack() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_owned());
        let mut backend = StoreBackend::new(store.clone(), "book".into());
        let path = store.book_path("book");
        super::super::inject_atomic_fault(path.clone(), super::super::AtomicFault::DirectorySync);
        let transition = Status::Finished(1797465600);
        assert!(backend.status(transition).is_err());
        let before = std::fs::read(&path)?;
        super::super::inject_atomic_fault(path.parent().unwrap().to_owned(), super::super::AtomicFault::DirectorySync);
        assert!(backend.status(transition).is_err());
        backend.status(transition)?;
        assert_eq!(crate::stats::store::read_books(&store.root()).books["book"].finished_dates.len(), 1);
        super::super::preservation_evidence("r04-status-reack", &before, &std::fs::read(path)?);
        Ok(())
    }
    #[test]
    fn failed_status_retry_cannot_supersede_a_newer_internal_transition() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_owned());
        store.save_book("book", &BookState::default())?;
        let other = Store::at(dir.path().join("./"));
        let mut reader = StoreBackend::new(store.clone(), "book".into());
        let path = store.book_path("book");
        let blocked = path.with_extension("json.tmp");
        std::fs::create_dir(&blocked)?;
        assert!(reader.status(Status::Finished(10)).is_err());
        std::fs::remove_dir(blocked)?;
        other.update_book_status("book", |s| {
            s.mark_finished(false, 15);
            Ok(())
        })?;
        assert!(
            reader.status(Status::Finished(10)).is_err(),
            "new explicit Unfinished no-op still supersedes old failed Finish"
        );
        let mut reader = StoreBackend::new(store.clone(), "book".into());
        let blocked = path.with_extension("json.tmp");
        std::fs::create_dir(&blocked)?;
        assert!(reader.status(Status::Finished(10)).is_err());
        std::fs::remove_dir(blocked)?;
        other.update_book_status("book", |s| {
            s.mark_finished(true, 20);
            Ok(())
        })?;
        other.update_book("book", |s| {
            s.mark_finished(false, 30);
            Ok(())
        })?;
        let before = std::fs::read(&path)?;
        assert!(reader.status(Status::Finished(10)).is_err(), "status ABA cannot revive failed intent");
        super::super::preservation_evidence("r01-status-retry-aba", &before, &std::fs::read(&path)?);
        reader.save(&presented(1))?; // positions still merge current status rather than failing on metadata.
        assert!(!store.book_checked("book")?.finished);
        reader.status(Status::Finished(40))?; // a new explicit operation supersedes failed intent.
        assert_eq!(store.book_checked("book")?.status_at, 40);
        let repair = std::fs::read(&path)?;
        std::fs::write(&path, b"{read-fault")?;
        assert!(reader.status(Status::Unfinished(50)).is_err());
        std::fs::write(&path, repair)?;
        other.update_book_status("book", |s| {
            s.mark_finished(false, 60);
            Ok(())
        })?;
        let before = std::fs::read(&path)?;
        assert!(reader.status(Status::Unfinished(50)).is_err(), "failed read cannot acquire newer status authority");
        super::super::preservation_evidence("r01-status-read-failure-retry", &before, &std::fs::read(&path)?);
        Ok(())
    }

    #[test]
    fn internal_handles_fence_same_anchor_aba_failed_retry_and_recreated_identity() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_owned());
        let other = Store::at(dir.path().join("./"));
        let original = BookState { position: presented(1).position, ..Default::default() };
        store.save_book("book", &original)?;
        let mut stale = StoreBackend::new(store.clone(), "book".into());
        stale.expected_position = Some(original.position.clone());
        let mut current = StoreBackend::new(other.clone(), "book".into());
        current.expected_position = Some(original.position.clone());
        current.save(&presented(2))?;
        current.save(&presented(1))?; // A -> B -> A: the bytes' anchor alone is insufficient.
        let path = store.book_path("book");
        let before = std::fs::read(&path)?;
        assert!(stale.save(&presented(3)).is_err());
        super::super::preservation_evidence("r01-internal-aba", &before, &std::fs::read(&path)?);

        let mut stale = StoreBackend::new(store.clone(), "book".into());
        current.save(&Presented { at: 99, progress: 9876, ..presented(1) })?;
        let before = std::fs::read(&path)?;
        assert!(stale.save(&presented(1)).is_err(), "same-anchor new presentation owns a newer revision");
        super::super::preservation_evidence("r01-same-anchor", &before, &std::fs::read(&path)?);

        let mut failed = StoreBackend::new(store.clone(), "book".into());
        super::super::inject_atomic_fault(path.clone(), super::super::AtomicFault::PostRename);
        assert!(failed.save(&presented(4)).is_err());
        let mut newer = StoreBackend::new(other.clone(), "book".into());
        newer.save(&presented(5))?;
        let before = std::fs::read(&path)?;
        assert!(failed.save(&presented(4)).is_err(), "retry cannot overwrite an intervening owner");
        super::super::preservation_evidence("r01-failed-retry-newer-owner", &before, &std::fs::read(&path)?);

        let mut never_saved = StoreBackend::new(store.clone(), "book".into());
        other.remove_book("book")?;
        never_saved.save(&presented(6))?;
        assert!(!path.exists(), "independent handle deletion must fence a first save");
        store.save_book("book", &original)?;
        let before = std::fs::read(&path)?;
        newer.save(&presented(7))?;
        super::super::preservation_evidence("r01-remove-recreate", &before, &std::fs::read(&path)?);
        Ok(())
    }

    #[test]
    fn changed_field_owners_merge_status_format_and_unknown_authority() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_owned());
        let other = Store::at(dir.path().to_owned());
        store.save_book("book", &BookState::default())?;
        // Reproduce the baseline snapshot API used by UI and bulk owners:
        // publication locking alone cannot protect an earlier read.
        let mut old_snapshot = store.book_checked("book")?;
        store.save_book("book", &BookState { position: presented(9).position, ..Default::default() })?;
        old_snapshot.finished = true;
        store.save_book("book", &old_snapshot)?; // test-only raw fixture writer
        assert!(store.book_checked("book")?.position.0.is_empty(), "baseline snapshot lost a newer position");
        store.save_book("book", &BookState::default())?;
        let stale_snapshot = store.book_checked("book")?;
        let mut reader = StoreBackend::new(store.clone(), "book".into());
        reader.save(&presented(1))?;
        other.update_book("book", |state| {
            state.mark_finished(true, 123);
            state.extra.insert("future".into(), serde_json::json!({"untouched": true}));
            state.pdf = Some(PdfView::default());
            Ok(())
        })?;
        // This handle's old snapshot is deliberately not a write operand.
        assert!(stale_snapshot.position.0.is_empty());
        reader.save(&presented(2))?;
        let saved = store.book_checked("book")?;
        assert_eq!(saved.position, presented(2).position);
        assert!(saved.finished);
        assert_eq!(saved.status_at, 123);
        assert!(saved.pdf.is_some());
        assert_eq!(saved.extra["future"], serde_json::json!({"untouched": true}));
        let path = store.book_path("book");
        for bytes in [b"{malformed".as_slice(), br#"{"version":99,"position":"page-2"}"#] {
            std::fs::write(&path, bytes)?;
            assert!(
                other
                    .update_book("book", |s| {
                        s.pinned_at = 42;
                        Ok(())
                    })
                    .is_err()
            );
            assert!(reader.save(&presented(3)).is_err());
            super::super::preservation_evidence("r01-unreadable-operation", bytes, &std::fs::read(&path)?);
        }
        // Repair while stopped, reconstruct the owner, and reopen at real authority.
        drop(reader);
        std::fs::write(&path, serde_json::to_vec(&saved)?)?;
        let mut reopened = StoreBackend::new(store.clone(), "book".into());
        reopened.expected_position = Some(saved.position);
        reopened.save(&presented(3))?;
        assert_eq!(store.book_checked("book")?.position, presented(3).position);
        Ok(())
    }

    #[test]
    fn independent_handle_import_observes_reader_registration_until_stop_join() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_owned());
        let other = Store::at(dir.path().join("./"));
        let (state, revision) = store.open_book_state("book")?;
        let writer = Writer::at_open(store.clone(), "book".into(), Waker::new(|| {}), state.position, revision);
        assert!(other.lock_books().reading(&other.book_path("book")));
        writer.save(presented(1))?;
        drop(writer); // Stop drains submitted work, joins, then releases registration.
        assert!(!other.lock_books().reading(&other.book_path("book")));
        assert_eq!(other.book_checked("book")?.position, presented(1).position);
        Ok(())
    }

    #[test]
    fn open_position_conflict_blocks_stale_save_and_indeterminate_retry_keeps_intent() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_owned());
        let original = BookState { position: Position("original".into()), ..Default::default() };
        store.save_book("book", &original)?;
        let mut backend = StoreBackend::new(store.clone(), "book".into());
        backend.expected_position = Some(original.position.clone());
        let path = dir.path().join("books/book.json");
        let newer = br#"{"position":"other-reader","future":7}"#;
        std::fs::write(&path, newer)?;
        assert!(backend.save(&presented(1)).is_err());
        super::super::preservation_evidence("conflicting-position", newer, &std::fs::read(&path)?);
        store.save_book("book", &original)?;
        assert!(backend.save(&presented(1)).is_err(), "internal reset cannot revive an old Reader revision");
        let mut backend = StoreBackend::new(store.clone(), "book".into());
        backend.expected_position = Some(original.position.clone());
        super::super::inject_atomic_fault(path.clone(), super::super::AtomicFault::PostRename);
        assert!(backend.save(&presented(1)).is_err());
        assert_eq!(store.book_checked("book")?.position, presented(1).position);
        backend.save(&presented(1))?;
        assert_eq!(store.book_checked("book")?.position, presented(1).position);
        Ok(())
    }

    #[test]
    fn reader_cached_state_never_overwrites_a_later_unreadable_record() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_owned());
        let mut backend = StoreBackend::new(store.clone(), "book".into());
        backend.save(&presented(1))?;
        let path = dir.path().join("books/book.json");
        let damaged = b"{broken-after-save";
        std::fs::write(&path, damaged)?;
        assert!(backend.save(&presented(2)).is_err());
        super::super::preservation_evidence("cached-malformed-state", damaged, &std::fs::read(&path)?);
        Ok(())
    }

    #[test]
    fn slow_writes_leave_submission_free_and_barrier_waits_for_every_save_in_order() {
        let (entered, started) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let saved = seen.clone();
        let writer = Writer::start(Waker::new(|| {}), move |p| {
            entered.send(p.page).unwrap();
            gate.recv().unwrap();
            saved.lock().unwrap().push(p.page);
            Ok(())
        });
        writer.save(presented(1)).unwrap();
        assert_eq!(started.recv().unwrap(), 1);
        writer.save(presented(2)).unwrap(); // Must return while save 1 is blocked.
        let (complete, completed) = mpsc::channel();
        let waiter = std::thread::spawn(move || {
            writer.flush().unwrap();
            complete.send(()).unwrap();
        });
        assert!(completed.try_recv().is_err());
        release.send(()).unwrap();
        assert_eq!(started.recv().unwrap(), 2);
        assert!(completed.try_recv().is_err());
        release.send(()).unwrap();
        completed.recv().unwrap();
        waiter.join().unwrap();
        assert_eq!(*seen.lock().unwrap(), vec![1, 2]);
    }
    #[test]
    fn failures_wake_ui_and_flush_retries_latest_without_replaying_an_old_position() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let saved = seen.clone();
        let (wake, wakes) = mpsc::channel();
        let mut attempt = 0;
        let writer = Writer::start(
            Waker::new(move || {
                let _ = wake.send(());
            }),
            move |p| {
                attempt += 1;
                saved.lock().unwrap().push(p.page);
                anyhow::ensure!(attempt > 2, "disk full");
                Ok(())
            },
        );
        writer.save(presented(1)).unwrap();
        wakes.recv().unwrap();
        assert!(writer.drain().next().unwrap().is_err());
        assert!(writer.flush().is_err()); // Still failing, must not acknowledge success.
        writer.save(presented(2)).unwrap();
        writer.flush().unwrap();
        assert_eq!(*seen.lock().unwrap(), vec![1, 1, 2]);
        assert!(writer.drain().last().unwrap().is_ok());
    }
    #[test]
    fn drop_completes_submitted_saves_and_retries_a_failed_one() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let saved = seen.clone();
        let writer = Writer::start(Waker::new(|| {}), move |p| {
            let mut seen = saved.lock().unwrap();
            seen.push(p.page);
            anyhow::ensure!(seen.len() > 1, "disk busy");
            Ok(())
        });
        writer.save(presented(7)).unwrap();
        drop(writer);
        assert_eq!(*seen.lock().unwrap(), vec![7, 7]);
    }
    #[test]
    fn initial_failure_keeps_fresh_open_flags_until_a_successful_write() -> Result<()> {
        let root = std::env::temp_dir().join(format!("verso-position-first-failure-{}", std::process::id()));
        let store = Store::at(root.clone());
        store.save_book(
            "book",
            &super::super::BookState { finished: true, hidden_from_continue: true, ..Default::default() },
        )?;
        let tmp = store.book_path("book").with_extension("json.tmp");
        std::fs::create_dir(&tmp)?;
        let writer = Writer::new(store.clone(), "book".into(), Waker::new(|| {}));
        writer.save(presented(1))?;
        assert!(writer.flush().is_err());
        assert!(store.book("book").finished);
        std::fs::remove_dir(&tmp)?;
        writer.save(presented(2))?;
        writer.flush()?;
        let saved = store.book("book");
        assert_eq!(saved.page, 2);
        assert!(saved.finished && !saved.hidden_from_continue, "opening unhides but keeps finished");
        drop(writer);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn coalesces_queued_saves_without_dropping_flush_or_metadata() {
        let (entered, started) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let events = Arc::new(Mutex::new(Vec::new()));
        struct Probe {
            entered: mpsc::Sender<usize>,
            gate: mpsc::Receiver<()>,
            events: Arc<Mutex<Vec<String>>>,
        }
        impl Backend for Probe {
            fn save(&mut self, p: &Presented) -> Result<()> {
                let _ = self.entered.send(p.page);
                self.gate.recv().unwrap();
                self.events.lock().unwrap().push(format!("save:{}", p.page));
                Ok(())
            }
            fn flush_home(&mut self) {
                self.events.lock().unwrap().push("flush_home".into());
            }
            fn language(&mut self, detected: &DetectedLanguage) -> Result<()> {
                self.events.lock().unwrap().push(format!("lang:{}", detected.code));
                Ok(())
            }
        }
        let writer = Writer::start_backend(Waker::new(|| {}), Probe { entered, gate, events: events.clone() });
        writer.save(presented(1)).unwrap();
        assert_eq!(started.recv().unwrap(), 1);
        // Queue rapid saves, a language update, more rapid saves, then Flush.
        writer.save(presented(2)).unwrap();
        writer.save(presented(3)).unwrap();
        writer.save(presented(4)).unwrap();
        writer.save_language(DetectedLanguage { code: "de".into(), reliable: true, version: 1 });
        writer.save(presented(5)).unwrap();
        writer.save(presented(6)).unwrap();
        let (complete, completed) = mpsc::channel();
        let waiter = std::thread::spawn(move || {
            writer.flush().unwrap();
            complete.send(()).unwrap();
            writer
        });
        // Release save 1 -> coalesces 2,3,4 into 4; runs lang:de; coalesces 5,6 into 6; flushes.
        release.send(()).unwrap();
        assert_eq!(started.recv().unwrap(), 4);
        release.send(()).unwrap();
        assert_eq!(started.recv().unwrap(), 6);
        release.send(()).unwrap();
        completed.recv().unwrap();
        let writer = waiter.join().unwrap();
        assert_eq!(*events.lock().unwrap(), vec!["save:1", "save:4", "lang:de", "save:6", "flush_home"]);
        drop(writer);
    }
    #[test]
    fn hide_notes_switch_keeps_its_order_between_page_saves() -> Result<()> {
        let (entered, started) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        struct Probe {
            entered: mpsc::Sender<usize>,
            gate: mpsc::Receiver<()>,
            events: Arc<Mutex<Vec<String>>>,
        }
        impl Backend for Probe {
            fn save(&mut self, p: &Presented) -> Result<()> {
                let _ = self.entered.send(p.page);
                self.gate.recv().unwrap();
                self.events.lock().unwrap().push(format!("save:{}", p.page));
                Ok(())
            }
            fn hide_notes(&mut self, hide: bool) -> Result<()> {
                self.events.lock().unwrap().push(format!("hide_notes:{hide}"));
                Ok(())
            }
        }
        let writer = Writer::start_backend(Waker::new(|| {}), Probe { entered, gate, events: events.clone() });
        writer.save(presented(1))?;
        assert_eq!(started.recv().unwrap(), 1);
        writer.save(presented(2))?;
        writer.save(presented(3))?;
        writer.save_hide_notes(true);
        writer.save(presented(4))?;
        writer.save(presented(5))?;
        let waiter = std::thread::spawn(move || {
            writer.flush().unwrap();
            writer
        });
        release.send(()).unwrap();
        assert_eq!(started.recv().unwrap(), 3);
        release.send(()).unwrap();
        assert_eq!(started.recv().unwrap(), 5);
        release.send(()).unwrap();
        let writer = waiter.join().unwrap();
        assert_eq!(*events.lock().unwrap(), vec!["save:1", "save:3", "hide_notes:true", "save:5"]);
        drop(writer);

        // Through StoreBackend, the switch and raw_progress survive a following page save.
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let writer = Writer::new(store.clone(), "book".into(), Waker::new(|| {}));
        writer.save(presented(1))?;
        writer.save_hide_notes(true);
        writer.save(Presented { progress: 5000, raw_progress: Some(4000), ..presented(2) })?;
        writer.flush()?;
        let saved = store.book("book");
        assert_eq!(
            (saved.page, saved.hide_notes, saved.progress, saved.raw_progress),
            (2, Some(true), 5000, Some(4000))
        );

        // The left-out sections too, and a pruned list riding on a save that
        // a later save replaces before it is written.
        let section = |position: &str| HiddenSection { position: position.into(), level: 1 };
        writer.save_hidden_sections(vec![section("a"), section("b")]);
        writer.save(presented(3))?;
        writer.flush()?;
        assert_eq!(
            (store.book("book").page, store.book("book").hidden_sections),
            (3, vec![section("a"), section("b")])
        );
        let (tx, commands) = mpsc::channel();
        tx.send(Command::Save(presented(5))).unwrap();
        let first = Presented { hidden_sections: Some(vec![section("a")]), ..presented(4) };
        let Command::Save(kept) = coalesce(Command::Save(first), &commands, &mut None) else { panic!("a save") };
        assert_eq!((kept.page, kept.hidden_sections), (5, Some(vec![section("a")])));

        // A failed save's pruned list, retried at Flush, doesn't overwrite a
        // list the reader saved after it.
        struct Flaky {
            fails: usize,
            sections: Arc<Mutex<Vec<HiddenSection>>>,
        }
        impl Backend for Flaky {
            fn save(&mut self, p: &Presented) -> Result<()> {
                if self.fails > 0 {
                    self.fails -= 1;
                    anyhow::bail!("disk full");
                }
                if let Some(sections) = &p.hidden_sections {
                    *self.sections.lock().unwrap() = sections.clone();
                }
                Ok(())
            }
            fn hidden_sections(&mut self, sections: &[HiddenSection]) -> Result<()> {
                *self.sections.lock().unwrap() = sections.to_vec();
                Ok(())
            }
        }
        let sections = Arc::new(Mutex::new(Vec::new()));
        let writer = Writer::start_backend(Waker::new(|| {}), Flaky { fails: 1, sections: sections.clone() });
        writer.save(Presented { hidden_sections: Some(vec![section("a")]), ..presented(1) })?;
        writer.save_hidden_sections(vec![section("a"), section("b")]);
        writer.flush()?;
        assert_eq!(*sections.lock().unwrap(), [section("a"), section("b")]);
        Ok(())
    }
    #[test]
    fn routine_ok_saves_do_not_wake_ui_while_error_and_recovery_do() {
        let wakes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let wakes_bg = wakes.clone();
        let writer = Writer::start(
            Waker::new(move || {
                wakes_bg.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }),
            move |p| {
                anyhow::ensure!(p.page != 3, "disk full");
                Ok(())
            },
        );
        // Two routine successful saves: no wakes, no queued results.
        writer.save(presented(1)).unwrap();
        writer.flush().unwrap();
        writer.save(presented(2)).unwrap();
        writer.flush().unwrap();
        assert_eq!(wakes.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert!(writer.drain().next().is_none());
        // Page 3 fails -> wakes once with Err.
        writer.save(presented(3)).unwrap();
        let mut drained = Vec::new();
        while drained.is_empty() {
            drained.extend(writer.drain());
            std::thread::yield_now();
        }
        assert_eq!(drained.len(), 1);
        assert!(drained[0].is_err());
        assert_eq!(wakes.load(std::sync::atomic::Ordering::SeqCst), 1);
        // Page 4 recovers -> wakes once more with Ok(()).
        writer.save(presented(4)).unwrap();
        writer.flush().unwrap();
        let recovery: Vec<_> = writer.drain().collect();
        assert_eq!(recovery.len(), 1);
        assert!(recovery[0].is_ok());
        assert_eq!(wakes.load(std::sync::atomic::Ordering::SeqCst), 2);
        // Subsequent routine save after recovery -> no further wakeups.
        writer.save(presented(5)).unwrap();
        writer.flush().unwrap();
        assert_eq!(wakes.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert!(writer.drain().next().is_none());
    }
    #[test]
    fn cached_state_preserves_language_and_reloads_on_external_save() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        store.save_book("book", &BookState { dictionary_set: Some("english".into()), ..Default::default() })?;
        let writer = Writer::new(store.clone(), "book".into(), Waker::new(|| {}));
        writer.save(presented(1))?;
        writer.save_language(DetectedLanguage { code: "fr".into(), reliable: true, version: 1 });
        let seen = crate::koreader::Seen { modified: 7, position: Position("/k".into()) };
        writer.save_seen(seen.clone());
        let sync_seen = crate::sync::Seen {
            record: None,
            account: String::new(),
            timestamp: 9,
            device_id: "PHONE".into(),
            position: None,
        };
        writer.accept_sync(sync_seen.clone())?.recv()??;
        let view = PdfView { view: crate::document::pdf::View::Columns, crop: false, ..PdfView::default() };
        writer.save_pdf_view(view.clone());
        writer.save(presented(2))?;
        writer.flush()?;
        let after_lang = store.book("book");
        assert_eq!(after_lang.page, 2);
        assert_eq!(after_lang.dictionary_set.as_deref(), Some("english"));
        assert_eq!(after_lang.language.as_ref().map(|l| l.code.as_str()), Some("fr"));
        assert_eq!(after_lang.koreader_seen, Some(seen.clone()), "kept by the position saved after it");
        assert_eq!(after_lang.sync_seen, Some(sync_seen.clone()), "the server's too");
        assert_eq!(after_lang.pdf, Some(view.clone()), "the PDF view too");
        // External dictionary_set save (via Store::save_book) invalidates cached BookState.
        let mut updated = after_lang;
        updated.dictionary_set = Some("french".into());
        store.save_book("book", &updated)?;
        writer.save(presented(3))?;
        writer.flush()?;
        let after_ext = store.book("book");
        assert_eq!(after_ext.page, 3);
        assert_eq!(after_ext.dictionary_set.as_deref(), Some("french"));
        assert_eq!(after_ext.language.as_ref().map(|l| l.code.as_str()), Some("fr"));
        assert_eq!(after_ext.koreader_seen, Some(seen));
        assert_eq!(after_ext.sync_seen, Some(sync_seen));
        assert_eq!(after_ext.pdf, Some(view));
        Ok(())
    }
    #[test]
    fn status_changes_keep_their_order_with_page_turn_saves() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let book = crate::library::selection_tests::book(5);
        store.select_home_book(&book);
        let writer = Writer::new(store.clone(), book.id.clone(), Waker::new(|| {}));
        // A turn onto the last page, the mark, and a save of the same page
        // queued right behind it: the later save keeps the mark.
        writer.save(presented(8))?;
        writer.save(presented(9))?;
        writer.status(Status::Finished(500));
        writer.save(presented(9))?;
        writer.flush()?;
        let state = store.book(&book.id);
        assert!(state.finished && !state.rereading && state.status_at == 500 && state.page == 9);
        let home = store.home_summary().unwrap();
        assert!(home.books.iter().any(|e| e.book.id == book.id && e.status.finished), "Home shows it");
        // Re-reading is only for a finished book, and doesn't move the date.
        writer.status(Status::Rereading);
        writer.save(presented(2))?;
        writer.flush()?;
        let state = store.book(&book.id);
        assert!(state.finished && state.rereading && state.status_at == 500 && state.page == 2);
        // Finishing again ends the re-read and moves the date; Undo clears it.
        writer.status(Status::Finished(600));
        writer.flush()?;
        let state = store.book(&book.id);
        assert!(state.finished && !state.rereading && state.status_at == 600);
        writer.status(Status::Unfinished(700));
        writer.status(Status::Rereading);
        writer.save(presented(9))?;
        writer.flush()?;
        let state = store.book(&book.id);
        assert!(!state.finished && !state.rereading && state.status_at == 700 && state.page == 9);
        Ok(())
    }
    #[test]
    fn statistics_ride_the_fifo_count_once_and_outlive_the_book() -> Result<()> {
        use crate::stats::{Dated, Day, Totals, store};
        let dir = tempfile::tempdir()?;
        let root = dir.path().to_path_buf();
        let book = crate::library::selection_tests::book(5);
        let s = Store::at(root.clone());
        s.select_home_book(&book);
        let writer = Writer::new(s.clone(), book.id.clone(), Waker::new(|| {}));
        writer.stats_title(Title { title: "Emma".into(), authors: "Jane Austen".into() });
        let day = Day::parse("2026-11-24").unwrap();
        let start = day.start(crate::clock::utc_offset(day.start(0)).unwrap_or(0)) + 3600;
        let sitting = |secs| Sitting {
            key: 0,
            dated: Some(Dated { day, start, end: start + secs, tz_offset_mins: 0 }),
            totals: Totals { secs, pages: secs / 60, chars: 0, timed_secs: 0 },
        };
        // A checkpoint, a page turn, the finished mark and the barrier's
        // snapshot of the same sitting.
        writer.stats(vec![sitting(600)]);
        writer.save(presented(9))?;
        writer.status(Status::Finished(start + 900));
        writer.stats(vec![sitting(900)]);
        writer.flush()?;
        let state = s.book(&book.id);
        let stats = state.stats.clone().unwrap();
        assert_eq!((state.page, state.finished), (9, true), "statistics keep the position and the mark");
        assert_eq!((stats.read_secs, stats.read_pages, stats.sessions, stats.days_read), (900, 15, 1, 1));
        assert_eq!(store::read_year(&root, 2026).sessions.iter().map(|s| s.secs).collect::<Vec<_>>(), [900]);
        drop(writer);
        // Deleting the book keeps its history, name and finished date.
        s.remove_book(&book.id)?;
        assert_eq!(store::read_year(&root, 2026).sessions.len(), 1);
        let record = &store::read_books(&root).books[&book.id];
        assert_eq!((record.title.as_str(), record.finished), ("Emma", true));
        assert_eq!(record.finished_dates, [Day::at(start + 900, crate::clock::utc_offset).unwrap().to_string()]);
        Ok(())
    }
    #[test]
    fn home_updates_on_first_save_and_flush_not_routine_turns() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let book = crate::library::selection_tests::book(5);
        store.select_home_book(&book);
        let writer = Writer::new(store.clone(), book.id.clone(), Waker::new(|| {}));
        let turn = |page, progress, at| Presented {
            position: Position(format!("page-{page}")),
            page,
            progress,
            raw_progress: None,
            hidden_sections: None,
            speed: None,
            at,
        };
        // First presented save of the session updates home.json so the book becomes resume.
        writer.save(turn(1, 1000, 100))?;
        writer.flush()?;
        assert_eq!(store.home_summary().unwrap().resume().unwrap().status.progress, 1000);
        // Routine subsequent turn writes books/<id>.json without rewriting home.json.
        writer.save(turn(2, 2000, 101))?;
        // Wait until the worker has written page 2 to books/<id>.json without calling flush().
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while store.book(&book.id).page != 2 {
            assert!(std::time::Instant::now() < deadline, "timed out waiting for page 2 save");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(store.book(&book.id).progress, 2000);
        assert_eq!(
            store.home_summary().unwrap().resume().unwrap().status.progress,
            1000,
            "routine page turn must not rewrite home.json"
        );
        // Flush (close/sleep/exit) brings home.json up to date, even after
        // a write about another book that doesn't update Home (an import).
        store.save_books(&[("other".into(), BookState::default())], &mut |_, _| {});
        writer.flush()?;
        assert_eq!(store.home_summary().unwrap().resume().unwrap().status.progress, 2000);
        // A lookup card choice keeps the position.
        writer.save_choice(Choice::DictionarySet("french".into()))?;
        let saved = store.book(&book.id);
        assert_eq!((saved.dictionary_set.as_deref(), saved.progress), (Some("french"), 2000));
        // A delete (from the web app) under an open book isn't undone by its
        // later saves.
        store.remove_book(&book.id)?;
        writer.save(turn(3, 3000, 102))?;
        writer.save_language(DetectedLanguage { code: "fr".into(), reliable: true, version: 1 });
        writer.save_choice(Choice::WikipediaLanguage("fr".into()))?;
        writer.flush()?;
        assert!(!store.book_path(&book.id).exists());
        // Also when the delete comes before the session's first save.
        let writer = Writer::new(store.clone(), "other".into(), Waker::new(|| {}));
        store.remove_book("other")?;
        writer.save(turn(1, 1000, 103))?;
        writer.flush()?;
        assert!(!store.book_path("other").exists());
        Ok(())
    }
}
