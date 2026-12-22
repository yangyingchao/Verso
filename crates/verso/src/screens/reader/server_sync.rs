//! Progress sync's triggers in the reader. Opening the book and waking the
//! Kindle always send a pull with the next page shown, so the battery
//! reading in the bars is fresh; the service decides from its settings
//! whether it checks the server, sends what is pending (a wake's) or answers
//! from the record that stopped one of our sends. Close and sleep queue the page
//! when it moved since the open or the last send, and while reading one is
//! sent at most every `send_every` minutes (never at 0); a new interval
//! restarts the timer. Each new page that reaches the screen, moved or not,
//! is also handed to the service (`set_page`): *Sync now* from Settings or
//! the Top Drawer sends it, in Manual too. Nothing here waits: `verso-sync` does
//! the work, and its pull replies come back through the waker, dropped
//! unless they carry this open's generation and book. A new one goes to the
//! card (`offer`) while the reader is still on the page it opened at;
//! otherwise, and always after a wake, the newest waits in `State::pulled`
//! for the pill (`sync_pill`). An offer dealt with is recorded as `sync_seen` through the
//! position writer. The service also knows the open book, so *Sync now*
//! from Settings checks it too. Turning sync on or off in Settings starts
//! or forgets it for the open book. The reader's side: `start_sync`,
//! `sync_config_changed`, `sync_presented`,
//! `queue_sync`, `sync_closed`, `sync_on_wake`, `receive_sync`, `sync_later`,
//! `record_sync_seen`.
use super::{EventCx, Reader};
use crate::document::Position;
use crate::store::BookState;
use crate::sync::service::{Book, Job, Reply, Trigger};
use crate::sync::{Config, Local, Remote, Seen};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Default)]
pub(super) struct State {
    pub(super) authorization: Option<crate::store::credentials::Authorization>,
    pub cached: bool,
    accepting: Option<Acceptance>,
    cancellation_generation: Option<u64>,
    /// The open book, when sync isn't Off and its format syncs.
    book: Option<Book>,
    /// A pull to send with the next page shown.
    pull_due: Option<Trigger>,
    /// The position queued last, or the one the book opened at: an
    /// unchanged page isn't sent again.
    pub(super) sent: Option<Position>,
    /// The page last handed to the service for *Sync now*.
    handed: Option<Position>,
    /// When the next push while reading may go.
    next_push: Option<Instant>,
    /// The server's newer position from another device, with our last
    /// push's timestamp, waiting for the pill.
    pub pulled: Option<(Remote, u64)>,
    /// The Kindle woke since the open: no more cards, only the pill.
    pub woke: bool,
    /// `pulled` found in a layout, for the pill (`sync_pill`).
    pub pill: Option<super::sync_pill::Pill>,
    /// The book thread is finding this remote's page for the pill.
    pub lookup: Option<(crate::document::thread::LocateRequest, Remote)>,
    /// Where the pill was drawn last, and whether the current touch
    /// started on it.
    pub rect: crate::geom::Rect,
    pub touch: bool,
}

struct Acceptance {
    seen: Seen,
    frame: (u64, usize, usize, Position),
    result: std::sync::mpsc::Receiver<anyhow::Result<()>>,
}

impl Reader {
    pub(super) fn remote_equivalent(&self, remote: &Remote) -> bool {
        self.last_presented.as_ref().is_some_and(|p| {
            remote.position.as_ref() == Some(&p.position)
                || remote.position.is_none() && remote.percent == Some(f64::from(p.progress) / 10_000.)
        })
    }
    pub(super) fn fence_sync_navigation(&mut self) -> bool {
        let Some(old) = self.sync.authorization.as_ref() else { return false };
        let Some(fresh) = self.store.fence_sync_navigation(old, &self.settings.progress_sync.account_fingerprint())
        else {
            return false;
        };
        self.sync.authorization = Some(fresh);
        true
    }
    fn send_reading_job(&self, job: Job) -> bool {
        self.store.sync().send_for_reader(job, &self.settings.progress_sync, self.sync.authorization.as_ref())
    }
    pub(super) fn sync_authorized(&self) -> bool {
        self.settings.progress_sync.on
            && self.sync.book.is_some()
            && self.store.sync().cancellation_generation() == self.sync.cancellation_generation
            && self.sync.authorization.as_ref().is_none_or(|a| a.current())
    }
    /// The book opened with `saved`: a pull goes with its first page.
    pub(super) fn start_sync(&mut self, path: &std::path::Path, saved: &BookState) {
        let config = &self.settings.progress_sync;
        if !config.on || !crate::sync::syncable(path) {
            return;
        }
        let book = Book {
            id: self.id.clone(),
            path: path.to_path_buf(),
            seen: saved.sync_seen.clone().filter(|seen| seen.account == config.account_fingerprint()),
        };
        let sync = self.store.sync();
        let authorization = Some(self.store.credential_authorization());
        sync.set_open_for_reader(book.clone(), self.bars.opened, config, authorization.as_ref());
        self.sync = State {
            book: Some(book),
            pull_due: Some(Trigger::Open),
            authorization,
            cancellation_generation: sync.cancellation_generation(),
            ..State::default()
        };
        sync.set_waker(self.worker.waker());
    }

    /// Settings saved a new progress sync setup over the open book. Leaving
    /// Off starts sync for it as opening it would; going Off forgets it, so
    /// *Sync now* no longer checks it. A new reading interval starts again
    /// from the next page shown.
    pub(super) fn sync_config_changed(&mut self, config: &Config) {
        let old = std::mem::replace(&mut self.settings.progress_sync, config.clone());
        if old.send_every != config.send_every {
            self.sync.next_push = None;
        }
        if old.login() != config.login() || old.redirect_origins != config.redirect_origins {
            self.offer.invalidate_server();
            if self.sync.book.is_some() {
                self.store.sync().closed(self.bars.opened);
            }
            self.sync = State::default();
            // Register the book for a subsequent explicit action without creating demand.
            if config.on
                && let Some(path) = self.book_path.clone()
            {
                let saved = self.store.book(&self.id);
                self.start_sync(&path, &saved);
                self.sync.sent = self.last_presented.as_ref().map(|p| p.position.clone());
                self.sync.pull_due = None;
            }
            return;
        }
        let was = old.on;
        if !was && config.on {
            // Not open yet: `annotations` starts sync with these settings.
            let Some(path) = self.book_path.clone() else { return };
            let saved = self.store.book(&self.id);
            self.start_sync(&path, &saved);
            self.sync.sent = self.last_presented.as_ref().map(|p| p.position.clone());
        } else if was && !config.on {
            self.offer.invalidate_server();
            if self.sync.book.is_some() {
                self.store.sync().closed(self.bars.opened);
            }
            self.sync = State::default();
        }
    }

    /// A frame reached the screen: the due pull, and a push while reading.
    pub(super) fn sync_presented(&mut self, now: Instant) {
        // A newly presented reading event may establish fresh ownership after
        // cancellation, without renewing any earlier request or remote decision.
        if self.sync.authorization.as_ref().is_some_and(|a| !a.current())
            && self
                .last_presented
                .as_ref()
                .is_some_and(|p| self.sync.handed.as_ref().is_some_and(|old| old != &p.position))
        {
            let (current, authorization, _) = self.store.sync_authorized_snapshot();
            if authorization.current()
                && current.on
                && current.login() == self.settings.progress_sync.login()
                && current.redirect_origins == self.settings.progress_sync.redirect_origins
                && let Some(path) = self.book_path.clone()
            {
                let sent = self.sync.sent.clone();
                self.offer.invalidate_server();
                let saved = self.store.book(&self.id);
                self.start_sync(&path, &saved);
                self.sync.sent = sent;
                self.sync.pull_due = None;
            }
        }
        let (Some(book), Some(page)) = (&self.sync.book, &self.last_presented) else { return };
        let battery = self.bars.battery;
        if let Some(trigger) = self.sync.pull_due.take() {
            let job = Job::Pull { book: book.clone(), generation: self.bars.opened, trigger, battery };
            self.send_reading_job(job);
        }
        // The page the book opened at isn't sent back.
        self.sync.sent.get_or_insert_with(|| page.position.clone());
        if self.sync.handed.as_ref() != Some(&page.position) {
            self.sync.handed = Some(page.position.clone());
            self.store.sync().set_page(self.bars.opened, local(page));
        }
        self.store.sync().set_local_reference(
            self.bars.opened,
            page.position.clone(),
            format!(
                "{} · {}%",
                self.page_numbering().reference_label(page.number),
                crate::reader::bars::book_percent(
                    page.number,
                    self.bars.hidden.last_main_page(self.pages),
                    self.bars.main_progress(page.progress, None)
                )
            ),
        );
        let config = &self.settings.progress_sync;
        if config.send_every == 0 {
            return;
        }
        let every = Duration::from_secs(60 * u64::from(config.send_every));
        let next = *self.sync.next_push.get_or_insert(now + every);
        if config.sends_automatically() && now >= next && self.sync.sent.as_ref() != Some(&page.position) {
            self.sync.next_push = Some(now + every);
            self.queue_sync(Trigger::Reading);
        }
    }

    /// The book closes: sends the page if it moved, else flushes anything
    /// still waiting from an offline reading or sleep send, and tells the
    /// service *Sync now* no longer checks it.
    pub(super) fn sync_closed(&mut self) {
        if !self.queue_sync(Trigger::Close) && self.sync.book.is_some() {
            self.send_reading_job(Job::Flush { trigger: Trigger::Close, battery: self.bars.battery });
        }
        self.end_sync_session();
    }

    pub(super) fn end_sync_session(&self) {
        if self.sync.book.is_some() {
            self.store.sync().closed(self.bars.opened);
        }
    }

    /// Close, sleep and reading: queues the last actually presented page when it moved; returns
    /// true when a push was sent.
    pub(super) fn queue_sync(&mut self, trigger: Trigger) -> bool {
        let (Some(book), Some(page)) = (&self.sync.book, &self.last_presented) else { return false };
        if self.sync.sent.as_ref() == Some(&page.position) {
            return false;
        }
        let job = Job::Push { book: book.clone(), local: local(page), trigger, battery: self.bars.battery };
        if self.send_reading_job(job) {
            self.sync.sent = Some(page.position.clone());
            true
        } else {
            false
        }
    }

    /// The Kindle woke: a pull goes with the next page shown.
    pub(super) fn sync_on_wake(&mut self) {
        self.sync.woke = true;
        if self.sync.book.is_some() {
            self.sync.pull_due = Some(Trigger::Wake);
        }
    }

    #[cfg(test)]
    pub(crate) fn woke_for_sync(&self) -> bool {
        self.sync.woke
    }

    /// Takes the pull replies: a new position for this open is offered,
    /// the rest (an earlier open's, one already dealt with) dropped.
    pub(super) fn receive_sync(&mut self, cx: &mut EventCx) {
        if !self.store.settings().progress_sync.on
            && let Some(local) = self.store.sync_started().and_then(|s| s.take_legacy_recovery(&self.id))
        {
            self.offer.recover_at(self.last_presented.as_ref().map(|p| (p.generation, p.number)));
            self.offer.offer(super::offer::Source::Retained(local));
            self.offer_locate(cx);
            cx.redraw();
        }
        if !self.sync_authorized() {
            self.offer.invalidate_server();
            self.sync.pulled = None;
            self.sync.pill = None;
            self.sync.lookup = None;
        }
        if self.sync.book.is_none() || !self.settings.progress_sync.on {
            return;
        }
        for (reply, authorization, epoch) in self.store.sync().take_reader_pulls() {
            let Some(book) = &self.sync.book else { return };
            let Reply::Pulled { generation, id, remote, pushed, ours, cached, account } = reply else { continue };
            if generation != self.bars.opened
                || id != book.id
                || account != self.settings.progress_sync.account_fingerprint()
            {
                log::debug!("sync: dropping a reply for an earlier open");
                continue;
            }
            // take_pulls revalidates dispatch/profile/radio generation. Only this
            // admitted new reply can renew Reader ownership after cancellation.
            if let Some(authorization) = authorization {
                if !authorization.current() {
                    continue;
                }
                self.sync.authorization = Some(authorization);
            }
            self.sync.cancellation_generation = epoch;
            if !self.sync_authorized() {
                continue;
            }
            match remote {
                Some(mut remote) if crate::sync::fresh(&remote, &ours, book.seen.as_ref(), pushed) => {
                    log::info!("sync: the server has a newer position from another device");
                    remote.cached = cached;
                    self.sync.cached = cached;
                    self.offer_server(remote, pushed, cx);
                }
                _ => {}
            }
        }
    }

    /// A new position the card can't offer waits for the pill, unless a
    /// newer one already does.
    pub(super) fn sync_later(&mut self, remote: Remote, pushed: u64) {
        if self.sync.pulled.as_ref().is_none_or(|(r, _)| !crate::sync::same_record(r, &remote)) {
            self.sync.pulled = Some((remote, pushed));
        }
    }

    /// The server's position was offered and dealt with: later pulls and
    /// pushes for this open see it, and the next open reads it from
    /// `books/<id>.json`.
    pub(super) fn record_sync_seen(&mut self, remote: &Remote) -> bool {
        let mut seen = Seen::of(remote);
        seen.account = self.settings.progress_sync.account_fingerprint();
        let Some(page) = self.last_presented.as_ref() else {
            return false;
        };
        let frame = (page.generation, page.number, page.part, page.position.clone());
        if self.sync.accepting.as_ref().is_some_and(|a| a.seen != seen || a.frame != frame) {
            self.sync.accepting = None;
        }
        if self.sync.accepting.is_none() {
            if self.save_error.is_some() {
                return false;
            }
            self.save();
            match self.persistence.accept_sync(seen.clone()) {
                Ok(result) => self.sync.accepting = Some(Acceptance { seen: seen.clone(), frame, result }),
                Err(error) => {
                    self.save_error = Some(format!("{error:#}"));
                    self.worker.waker().wake();
                }
            }
            return false;
        }
        let result = match self.sync.accepting.as_ref().unwrap().result.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err(anyhow::anyhow!("Position worker stopped before saving sync decision")),
        };
        self.sync.accepting = None;
        if let Err(error) = result {
            self.save_error = Some(format!("{error:#}"));
            self.worker.waker().wake();
            return false;
        }
        if let Some(book) = &mut self.sync.book {
            book.seen = Some(seen.clone());
            self.store.sync().set_open_for_reader(
                book.clone(),
                self.bars.opened,
                &self.settings.progress_sync,
                self.sync.authorization.as_ref(),
            );
        }
        self.sync.pulled.take_if(|(r, _)| crate::sync::same_record(r, remote));
        true
    }
}

/// The page shown as a position to send, read now.
fn local(page: &super::Page) -> Local {
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    Local { position: page.position.clone(), progress: page.progress, at }
}
