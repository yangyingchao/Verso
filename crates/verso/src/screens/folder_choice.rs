//! The library folders as switches, for setup's Library page and Settings →
//! Library folders. A [`discovery`] walk fills the list in: the chosen
//! folders first (listed even without books), then the storage's top-level
//! folders with books and KOReader's home folder, each with its book count.
//! A chosen folder keeps its row inside a found one, so it can still be
//! switched off; switching off a row inside a chosen folder narrows that
//! folder to the other rows inside it. Each switch is saved at once, and the
//! last folder stays. With `tick_found` (a first setup, before any folder
//! list was saved) folders found with books start ticked, except one holding
//! ticked folders, and are saved when the walk ends.
//! Until a list is saved the library falls back to the device default
//! (`documents` on a Kindle), shown even when empty.
//!
//! The walk ends by counting books loose in the storage root, which the
//! library never shows unless the root itself was chosen; the status line
//! under the rows says how to reach them.
use std::path::{Path, PathBuf};

use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::library::discovery::{self, COUNT_CAP, Discovery, Folder};
use crate::platform::Waker;
use crate::screens::EventCx;
use crate::screens::folders::display_folder;
use crate::store::{Settings, Store, with_folder};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK2, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{List, ListEvent, Pager, PagerEvent, Row};

/// The status line under the rows: up to three lines of small text
/// ([`no_books_text`] and [`loose_text`] are the longest).
pub const STATUS_MM: f32 = 12.0;
pub const SETUP_EMPTY: &str = "No books found. Add books with Wi-Fi transfer.";
pub const SETUP_LOOSE: &str = "Books outside watched folders: add their folder to include them.";

pub fn no_books_text() -> String {
    format!(
        "No books on this {} yet. Verso opens EPUB, PDF, FB2, TXT, comics and Markdown, but not Amazon’s AZW3, KFX or MOBI books. Send some over Wi-Fi from a computer or phone.",
        crate::platform::device_name()
    )
}

/// A folder list was saved (or `VERSO_BOOKS` sets one).
fn saved(settings: &Settings) -> bool {
    settings.library_folders.is_some() || settings.library_folder.is_some() || Store::library_folders_overridden()
}

/// Saved selections (or VERSO_BOOKS), otherwise the device default under storage.
pub fn chosen_folders(store: &Store) -> Vec<PathBuf> {
    if saved(&store.settings()) {
        store.library_folders()
    } else {
        // The physical device default is a visible choice, even when empty.
        crate::store::storage_root().map_or_else(Vec::new, |root| {
            store.library_folders().into_iter().filter(|p| p.starts_with(&root)).collect()
        })
    }
}

/// The status line for books loose in the storage root.
pub fn loose_text(books: usize) -> String {
    let books = match books {
        1 => "1 book is".to_owned(),
        n if n >= COUNT_CAP => "1,000+ books are".to_owned(),
        n => format!("{n} books are"),
    };
    format!(
        "{books} loose at the top of the {}, outside any folder, where Verso doesn’t look. Move them into a folder over USB, or with Files in Wi-Fi transfer.",
        crate::platform::device_name()
    )
}

/// A row.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Listed {
    path: PathBuf,
    /// None until counted.
    books: Option<usize>,
    available: Option<bool>,
    failed: bool,
    koreader_home: bool,
}

pub struct FolderChoice {
    store: Store,
    waker: Waker,
    rows: Vec<Listed>,
    /// The ticked folders: the saved list, plus folders found with books
    /// while `auto_tick` holds, until `unsaved` is cleared.
    folders: Vec<PathBuf>,
    /// Folders found with books get ticked (a first setup).
    auto_tick: bool,
    retain_failed: bool,
    save_failed: bool,
    unsaved: bool,
    discovery: Option<Discovery>,
    /// Books loose in the storage root, as the last walk counted them.
    loose: usize,
    unavailable: bool,
    scan_failed: bool,
    /// Where the walk looks besides the chosen folders.
    root: Option<PathBuf>,
    koreader_settings: Option<PathBuf>,
    list: List,
    /// The rows and the status line under them.
    area: Rect,
    /// Kept free under the status line while there are no books (setup's
    /// Wi-Fi transfer button).
    no_books_room: i32,
    pager: Pager,
    status: Rect,
}

impl FolderChoice {
    /// Starts the walk; [`place`](Self::place) it before drawing.
    pub fn new(t: &Theme, store: Store, waker: Waker, tick_found: bool) -> Self {
        Self::build(t, store, waker, tick_found, true)
    }

    pub fn deferred(t: &Theme, store: Store, waker: Waker, tick_found: bool) -> Self {
        Self::build(t, store, waker, tick_found, false)
    }

    fn build(t: &Theme, store: Store, waker: Waker, tick_found: bool, start: bool) -> Self {
        let overridden = Store::library_folders_overridden();
        let mut this = Self {
            folders: chosen_folders(&store),
            retain_failed: tick_found,
            save_failed: false,
            auto_tick: tick_found && !saved(&store.settings()),
            root: if overridden { None } else { crate::store::storage_root() },
            koreader_settings: None,
            store,
            waker,
            rows: Vec::new(),
            unsaved: false,
            discovery: None,
            loose: 0,
            unavailable: false,
            scan_failed: false,
            list: List::new(Vec::new()),
            area: Rect::default(),
            no_books_room: 0,
            pager: {
                let mut p = Pager::new(1);
                p.reference = tick_found;
                p
            },
            status: Rect::default(),
        };
        if start {
            this.discover(t);
        }
        this
    }

    /// The rows and their status line go in `area`, the pager in `pager`;
    /// `no_books_room` stays free under the status while there are no books.
    pub fn place(&mut self, area: Rect, pager: Rect, no_books_room: i32, t: &Theme) {
        self.area = area;
        self.no_books_room = no_books_room;
        self.pager.place(pager, t);
        self.status =
            Rect::new(area.x, area.bottom(), area.w, if self.retain_failed { t.px(28.) } else { t.mm(STATUS_MM) });
        self.refresh(t);
    }

    /// Reads the saved folders and walks again (back from the folder
    /// picker or Wi-Fi transfer, or after a change elsewhere).
    pub fn reload(&mut self, t: &Theme) {
        if self.unsaved {
            return;
        }
        self.folders = chosen_folders(&self.store);
        if saved(&self.store.settings()) {
            self.auto_tick = false;
        }
        self.discover(t);
    }

    /// The chosen folders show at once; counts and found folders follow.
    fn discover(&mut self, t: &Theme) {
        let sources = discovery::Sources {
            fixed: chosen_folders(&self.store),
            root: self.root.clone(),
            koreader_settings: self.koreader_settings.clone(),
            text_files: self.store.settings().text_files(),
        };
        // A row holding a chosen folder would hide it: the folder this list
        // was just narrowed from (back from the picker). The walk lists it
        // again if it is found.
        self.rows.clear();
        self.unavailable = false;
        self.scan_failed = false;
        self.loose = 0;
        for path in &sources.fixed {
            self.merge(
                Folder {
                    path: path.clone(),
                    books: 0,
                    available: true,
                    failed: false,
                    koreader_home: false,
                    discovered: false,
                },
                false,
            );
        }
        self.discovery = Some(Discovery::start(sources, self.waker.clone()));
        self.refresh(t);
    }

    /// Adds or updates a row. A folder inside a row is left out; when a
    /// chosen folder holds existing rows, unchosen ones inside it go so the
    /// wider choice stands alone (a discovered wider folder keeps them so each
    /// subfolder can still be switched on or off). `counted` is false for a
    /// chosen folder shown before the walk reached it.
    fn merge(&mut self, folder: Folder, counted: bool) {
        let path = folder.path.clone();
        if let Some(row) = self.rows.iter_mut().find(|r| r.path == path) {
            if counted {
                row.books = Some(folder.books);
                row.available = Some(folder.available);
                row.failed = folder.failed;
                row.koreader_home |= folder.koreader_home;
            }
        } else if !self.rows.iter().any(|r| path.starts_with(&r.path)) {
            if !folder.discovered {
                let chosen = &self.folders;
                self.rows.retain(|r| !r.path.starts_with(&path) || chosen.contains(&r.path));
            }
            let books = counted.then_some(folder.books);
            self.rows.push(Listed {
                path: path.clone(),
                books,
                available: counted.then_some(folder.available),
                koreader_home: folder.koreader_home,
                failed: folder.failed,
            });
        } else {
            return;
        }
        // A found folder holding ticked ones (KOReader's home set to the
        // whole storage) is left off: ticking it would swallow them and
        // widen a first setup to the whole storage.
        if self.auto_tick
            && folder.discovered
            && folder.books > 0
            && !self.folders.iter().any(|f| f.starts_with(&path))
            && let Some(folders) = with_folder(&self.folders, &path)
        {
            self.folders = folders;
            self.unsaved = true;
        }
    }

    fn ticked(&self, path: &Path) -> bool {
        self.folders.iter().any(|f| path.starts_with(f))
    }

    /// The ticked folders, for the folder picker.
    pub fn folders(&self) -> &[PathBuf] {
        &self.folders
    }

    fn refresh(&mut self, t: &Theme) {
        let editable = !Store::library_folders_overridden();
        let rows = self
            .rows
            .iter()
            .map(|r| {
                let count = r.books.map(|n| match n {
                    0 => "No books".to_owned(),
                    1 => "1 book".to_owned(),
                    n if n >= COUNT_CAP => "1,000+ books".to_owned(),
                    n => format!("{n} books"),
                });
                let sub = if r.available == Some(false) {
                    "Folder unavailable · saved choice kept".into()
                } else if r.failed {
                    "Scan failed · saved choice kept".into()
                } else {
                    match (r.koreader_home, count) {
                        (true, Some(count)) => format!("KOReader’s home folder · {count}"),
                        (true, None) => "KOReader’s home folder".to_owned(),
                        (false, count) => count.unwrap_or_default(),
                    }
                };
                let mut row = Row::new(display_folder(&r.path)).sub(sub).toggle(self.ticked(&r.path));
                if self.retain_failed {
                    row = row.icon(crate::gfx::Icon::Folder);
                }
                row.enabled = editable;
                row
            })
            .collect();
        let page = self.list.page;
        self.list = List::new(rows);
        self.list.page = page;
        // Room for the status line, and what goes under it, when they show.
        let mut reserve = if self.status_text().is_some() { self.status_gap(t) + self.status.h } else { 0 };
        if self.no_books() {
            reserve += self.no_books_room;
        }
        let rect = Rect { h: self.area.h - reserve, ..self.area };
        self.list.place(rect, t.row2, 0);
        self.pager.set(self.list.page, self.list.paging().pages());
    }

    /// No books in any listed folder, once the walk is done.
    pub fn no_books(&self) -> bool {
        !self.unavailable
            && !self.scan_failed
            && self.discovery.is_none()
            && self.rows.iter().all(|r| r.available != Some(false) && !r.failed && r.books.unwrap_or(0) == 0)
    }

    /// Pending Setup folder intent must survive caller return and block rebuilding.
    pub fn unsaved(&self) -> bool {
        self.unsaved
    }

    /// The walk is running.
    pub fn busy(&self) -> bool {
        self.discovery.is_some()
    }

    /// The line under the rows: what the walk is doing, books it can't
    /// show, or why there is nothing to choose.
    fn status_text(&self) -> Option<String> {
        if self.save_failed {
            return Some("Library folders not saved. Tap here to retry saving these choices.".into());
        }
        if self.retain_failed {
            if self.discovery.is_some() {
                return Some("Looking for books…".into());
            }
            if self.unavailable {
                return Some("Discovery folder unavailable. Saved choices and data are kept.".into());
            }
            if self.rows.iter().any(|r| r.available == Some(false)) {
                return Some("A saved folder is unavailable. Choices and reading data are kept.".into());
            }
            if self.scan_failed || self.rows.iter().any(|r| r.failed) {
                return Some("Library scan failed. Reopen this step to retry; saved choices and data are kept.".into());
            }
            if self.no_books() {
                return Some(SETUP_EMPTY.into());
            }
            if self.loose > 0 && !self.root.as_ref().is_some_and(|root| self.ticked(root)) {
                return Some(format!("{} loose books. {SETUP_LOOSE}", self.loose));
            }
            return Store::library_folders_overridden().then(|| "Library folders are set by VERSO_BOOKS.".into());
        }
        let root_chosen = self.root.as_ref().is_some_and(|root| self.ticked(root));
        if Store::library_folders_overridden() {
            Some("Library folders are set by VERSO_BOOKS.".into())
        } else if self.discovery.is_some() {
            Some(format!("Looking for books on this {}…", crate::platform::device_name()))
        } else if self.unavailable {
            Some(
                "Storage unavailable. Saved folders and reading data are kept. Reconnect storage and reopen this step."
                    .into(),
            )
        } else if self.rows.iter().any(|r| r.available == Some(false)) {
            Some("A saved folder is unavailable. Its selection and reading data are kept. Add an accessible folder or reconnect storage.".into())
        } else if self.scan_failed || self.rows.iter().any(|r| r.failed) {
            Some("Library scan failed. Reopen this page to retry; saved choices and data are kept.".into())
        } else if self.loose > 0 && !root_chosen {
            Some(loose_text(self.loose))
        } else if self.no_books() {
            Some(no_books_text())
        } else {
            None
        }
    }

    fn status_gap(&self, t: &Theme) -> i32 {
        if self.retain_failed { t.px(6.) } else { t.mm(3.) }
    }

    /// The status line, under the last row on the page.
    pub fn status_rect(&self, t: &Theme) -> Rect {
        let shown = self.list.paging().range(self.list.page).len() as i32;
        Rect { y: self.area.y + shown * t.row2 + self.status_gap(t), ..self.status }
    }

    /// The bottom of what is drawn: the status line, or the last row.
    pub fn bottom(&self, t: &Theme) -> i32 {
        if self.status_text().is_some() { self.status_rect(t).bottom() } else { self.status_rect(t).y - t.mm(3.0) }
    }

    /// Saves the ticked folders if they changed. Failed intent stays retryable.
    pub fn save(&mut self, cx: &mut EventCx) -> bool {
        if !self.unsaved || Store::library_folders_overridden() {
            return true;
        }
        if let Err(e) = self.store.save_library_folders(self.folders.clone()) {
            log::error!("saving library folders: {e:#}");
            self.save_failed = self.retain_failed;
            if !self.retain_failed {
                cx.toast("Couldn't save library folders", None);
            }
            if !self.retain_failed {
                self.folders = chosen_folders(&self.store);
                self.unsaved = false;
            }
            return false;
        }
        self.unsaved = false;
        self.save_failed = false;
        true
    }

    fn toggle(&mut self, i: usize, cx: &mut EventCx) {
        let path = self.rows[i].path.clone();
        let folders = if let Some(outer) = self.folders.iter().find(|f| **f != path && path.starts_with(f)).cloned() {
            // Ticked as part of a wider chosen folder: narrow that one to
            // the other rows inside it, as the picker narrows.
            let mut left: Vec<PathBuf> = self.folders.iter().filter(|f| **f != outer).cloned().collect();
            for r in &self.rows {
                if r.path != outer
                    && r.path.starts_with(&outer)
                    && !r.path.starts_with(&path)
                    && !path.starts_with(&r.path)
                {
                    left = with_folder(&left, &r.path).unwrap_or(left);
                }
            }
            if !left.iter().any(|f| f.starts_with(&outer)) {
                cx.contextual_toast(format!("It’s inside {}, which is chosen", display_folder(&outer)), None);
                return;
            }
            left
        } else if self.ticked(&path) {
            let left: Vec<PathBuf> = self.folders.iter().filter(|f| !f.starts_with(&path)).cloned().collect();
            if left.is_empty() {
                cx.contextual_toast("Keep at least one folder", None);
                return;
            }
            left
        } else {
            with_folder(&self.folders, &path).unwrap_or_else(|| self.folders.clone())
        };
        // A choice of the user's own: the walk ticks nothing more.
        self.auto_tick = false;
        self.folders = folders;
        self.unsaved = true;
        self.save(cx);
        self.refresh(cx.theme);
    }

    /// Takes what the walk found, and saves the ticked folders when it
    /// ends. True when the list changed.
    pub fn on_background(&mut self, cx: &mut EventCx) -> bool {
        let Some(walk) = &self.discovery else { return false };
        let finished = walk.finished();
        let loose = walk.loose();
        let unavailable = walk.unavailable();
        let failed = walk.failed();
        let found = walk.take();
        let changed = !found.is_empty() || finished;
        for folder in found {
            self.merge(folder, true);
        }
        if finished {
            self.discovery = None;
            self.loose = loose;
            self.unavailable = unavailable;
            self.scan_failed = failed;
            self.save(cx);
        }
        if changed {
            self.refresh(cx.theme);
        }
        changed
    }

    /// Pages and switches; true when it took the gesture.
    pub fn on_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> bool {
        if self.save_failed && self.status.contains(g.pos()) {
            if matches!(g, Gesture::Tap(_)) {
                self.save(cx);
                self.refresh(cx.theme);
                cx.redraw();
            }
            return true;
        }
        if let Gesture::Swipe { dir, from, .. } = *g
            && self.area.contains(from)
            && let Some(page) = self.pager.on_swipe(dir)
        {
            self.list.page = page;
            return true;
        }
        if let Some(PagerEvent::Changed(page)) = self.pager.on_gesture(g) {
            self.list.page = page;
            return true;
        }
        if let Some(ListEvent::Tapped(i)) = self.list.on_gesture(g) {
            self.toggle(i, cx);
            return true;
        }
        false
    }

    /// A page button pages the list as a swipe would; true when it moved.
    pub fn on_key(&mut self, key: crate::platform::KeyAction) -> bool {
        let Some(page) = self.pager.on_key(key) else { return false };
        self.list.page = page;
        true
    }

    #[cfg(test)]
    pub fn row_rect(&self, i: usize) -> Rect {
        self.list.row_rect(i)
    }

    #[cfg(test)]
    pub fn pager(&self) -> &Pager {
        &self.pager
    }

    pub fn draw(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        self.list.draw(cx);
        if self.pager.pages > 1 {
            self.pager.draw(cx);
        }
        self.status = self.status_rect(t);
        if let Some(status) = self.status_text() {
            let style = if self.retain_failed { t.small.size(t.px_f32(11.)) } else { t.small };
            cx.paragraph(&status, style.gray(INK2), self.status, HAlign::Left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const SCREEN: Rect = Rect { x: 0, y: 0, w: 1272, h: 1696 };

    fn with_cx<R>(t: &Theme, f: impl FnOnce(&mut EventCx) -> R) -> R {
        let mut cx = EventCx {
            theme: t,
            screen: SCREEN,
            now: Instant::now(),
            battery: None,
            toast: &mut None,
            forced: &mut vec![],
            needs_redraw: &mut false,
            swipe: &mut None,
            dark: false,
        };
        f(&mut cx)
    }

    #[test]
    fn picker_return_keeps_explicit_selection_without_auto_adding_other_roots() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("storage");
        let selected = root.join("Selected");
        let other = root.join("Other");
        epubs(&selected, 1)?;
        epubs(&other, 1)?;
        let store = Store::at(dir.path().join("state"));
        let t = Theme::for_dpi(300);
        let mut c = FolderChoice::deferred(&t, store.clone(), Waker::new(|| {}), true);
        c.root = Some(root);
        store.save_library_folders(vec![selected.clone()])?;
        c.reload(&t);
        walk(&mut c, &t);
        assert_eq!(store.library_folders(), vec![selected.clone()]);
        assert!(c.rows.iter().any(|row| row.path == other));
        assert!(!c.ticked(&other));
        Ok(())
    }

    #[test]
    fn retry_clears_stale_unavailable_and_classifies_terminal_failure() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("storage");
        let folder = root.join("documents");
        let store = Store::at(dir.path().join("state"));
        store.save_library_folders(vec![folder.clone()])?;
        let t = Theme::for_dpi(300);
        let mut c = choice(&store, &t, &root, true);
        assert!(c.status_text().unwrap().contains("unavailable"));
        std::fs::create_dir_all(&folder)?;
        c.reload(&t);
        assert_eq!(c.status_text().as_deref(), Some("Looking for books…"));
        walk(&mut c, &t);
        assert!(c.no_books());
        assert_eq!(c.rows.len(), 1);
        c.scan_failed = true;
        assert!(!c.no_books());
        assert!(c.status_text().unwrap().contains("scan failed"));
        std::fs::write(folder.join("book.epub"), b"fixture")?;
        c.reload(&t);
        walk(&mut c, &t);
        assert!(!c.no_books());
        assert_eq!(c.rows[0].books, Some(1));
        assert!(c.status_text().is_none());
        Ok(())
    }

    #[test]
    fn failed_setup_folder_save_retains_exact_intent_for_retry_and_caller_return() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().join("data"));
        let first = dir.path().join("First");
        let second = dir.path().join("Second");
        std::fs::create_dir_all(&first)?;
        std::fs::create_dir_all(&second)?;
        store.save_library_folders(vec![first.clone()])?;
        let t = Theme::for_dpi(300);
        let mut choice = FolderChoice::new(&t, store.clone(), Waker::new(|| {}), true);
        choice.folders = vec![first.clone(), second.clone()];
        choice.unsaved = true;
        let blocked = dir.path().join("data/settings.json.tmp");
        std::fs::create_dir(&blocked)?;
        assert!(!with_cx(&t, |cx| choice.save(cx)));
        choice.reload(&t);
        assert!(choice.unsaved());
        assert_eq!(choice.folders(), &[first.clone(), second.clone()]);
        assert_eq!(store.library_folders(), vec![first.clone()]);
        std::fs::remove_dir(blocked)?;
        assert!(with_cx(&t, |cx| choice.save(cx)));
        assert!(!choice.unsaved());
        assert_eq!(store.library_folders(), vec![first, second]);
        Ok(())
    }

    #[test]
    fn missing_saved_folder_is_unavailable_and_never_removed_or_called_empty() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let missing = dir.path().join("Disconnected");
        let store = Store::at(dir.path().join("data"));
        store.save_library_folders(vec![missing.clone()])?;
        let t = Theme::for_dpi(300);
        let mut choice = FolderChoice::new(&t, store.clone(), Waker::new(|| {}), true);
        let started = Instant::now();
        while choice.busy() {
            assert!(started.elapsed().as_secs() < 10);
            with_cx(&t, |cx| {
                choice.on_background(cx);
            });
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!choice.no_books());
        assert!(choice.status_text().unwrap().contains("unavailable"));
        assert!(choice.rows.iter().any(|r| r.path == missing && r.available == Some(false)));
        assert_eq!(store.library_folders(), vec![missing]);
        Ok(())
    }

    fn epubs(dir: &Path, n: usize) -> anyhow::Result<()> {
        std::fs::create_dir_all(dir)?;
        for i in 0..n {
            std::fs::write(dir.join(format!("{i}.epub")), b"")?;
        }
        Ok(())
    }

    /// A choice walking `root` (and no KOReader), placed on the screen.
    fn choice(store: &Store, t: &Theme, root: &Path, tick_found: bool) -> FolderChoice {
        let mut c = FolderChoice::new(t, store.clone(), Waker::new(|| {}), tick_found);
        (c.root, c.koreader_settings) = (Some(root.to_path_buf()), None);
        c.reload(t);
        c.place(SCREEN, Rect::new(0, SCREEN.h, SCREEN.w, 100), 0, t);
        walk(&mut c, t);
        c
    }

    fn walk(c: &mut FolderChoice, t: &Theme) {
        while c.busy() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            with_cx(t, |cx| c.on_background(cx));
        }
    }

    fn rows(c: &FolderChoice) -> Vec<(PathBuf, Option<usize>, bool)> {
        c.rows.iter().map(|r| (r.path.clone(), r.books, c.ticked(&r.path))).collect()
    }

    fn toggle(c: &mut FolderChoice, t: &Theme, name: &str) -> Option<String> {
        let i = c.rows.iter().position(|r| r.path.ends_with(name)).unwrap();
        let mut toast = None;
        let mut cx = EventCx {
            theme: t,
            screen: SCREEN,
            now: Instant::now(),
            battery: None,
            toast: &mut toast,
            forced: &mut vec![],
            needs_redraw: &mut false,
            swipe: &mut None,
            dark: false,
        };
        c.toggle(i, &mut cx);
        toast.map(|t| t.text)
    }

    #[test]
    fn ticks_found_folders_once_and_saves_each_switch() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("us");
        // `documents` is no default: without books it isn't listed.
        std::fs::create_dir_all(root.join("documents"))?;
        epubs(&root.join("Books/Nested"), 1)?;
        epubs(&root.join("Books"), 2)?;
        epubs(&root.join("Comics"), 1)?;
        std::fs::create_dir_all(root.join("Empty"))?;
        let t = Theme::for_dpi(300);
        let store = Store::at(dir.path().join("data"));
        let (books, comics) = (root.join("Books"), root.join("Comics"));
        let saved = || store.settings().library_folders.unwrap_or_default();

        // Settings before any save: found folders stay off.
        let c = choice(&store, &t, &root, false);
        assert_eq!(rows(&c), [(books.clone(), Some(3), false), (comics.clone(), Some(1), false)]);
        assert!(store.settings().library_folders.is_none());

        // A first setup ticks them, and saves when the walk ends.
        let mut c = choice(&store, &t, &root, true);
        assert_eq!(rows(&c), [(books.clone(), Some(3), true), (comics.clone(), Some(1), true)]);
        assert_eq!(saved(), [books.clone(), comics.clone()]);
        // Each switch saves; the last folder stays.
        toggle(&mut c, &t, "Comics");
        assert_eq!(saved(), std::slice::from_ref(&books));
        assert_eq!(toggle(&mut c, &t, "Books").as_deref(), Some("Keep at least one folder"));
        assert_eq!(saved(), std::slice::from_ref(&books));

        // Once a list was saved, the walk ticks nothing new; a chosen
        // folder inside a found one keeps its row.
        epubs(&root.join("More/Inner"), 1)?;
        store.save_library_folders(vec![books.clone(), root.join("More/Inner")])?;
        let mut c = choice(&store, &t, &root, true);
        assert_eq!(
            rows(&c),
            [
                (books.clone(), Some(3), true),
                (root.join("More/Inner"), Some(1), true),
                (comics.clone(), Some(1), false),
                (root.join("More"), Some(1), false),
            ]
        );
        toggle(&mut c, &t, "More");
        assert_eq!(saved(), [books.clone(), root.join("More")]);
        assert!(c.ticked(&root.join("More/Inner")), "inside a ticked folder");
        assert_eq!(
            toggle(&mut c, &t, "More/Inner"),
            Some(format!("It’s inside {}, which is chosen", display_folder(&root.join("More"))))
        );
        assert_eq!(saved(), [books.clone(), root.join("More")]);
        Ok(())
    }

    #[test]
    fn a_wide_folder_never_swallows_rows_that_can_be_switched_off() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("us");
        epubs(&root.join("documents"), 1)?;
        epubs(&root.join("Books"), 1)?;
        // KOReader's home is the whole storage, found after its folders.
        let lua = dir.path().join("settings.reader.lua");
        std::fs::write(&lua, format!("return {{\n    [\"home_dir\"] = \"{}\",\n}}\n", root.display()))?;
        let t = Theme::for_dpi(300);
        let store = Store::at(dir.path().join("data"));
        let saved = || store.settings().library_folders.unwrap_or_default();
        let (docs, books) = (root.join("documents"), root.join("Books"));
        let mut c = FolderChoice::new(&t, store.clone(), Waker::new(|| {}), true);
        (c.root, c.koreader_settings) = (Some(root.clone()), Some(lua.clone()));
        c.reload(&t);
        c.place(SCREEN, Rect::new(0, SCREEN.h, SCREEN.w, 100), 0, &t);
        walk(&mut c, &t);

        // A first setup leaves the home off rather than swallow the rest.
        let mut sorted = saved();
        sorted.sort();
        assert_eq!(sorted, [books.clone(), docs.clone()]);
        assert!(!c.ticked(&root));
        // Ticked by hand it holds both; switching one off narrows it to the
        // other.
        toggle(&mut c, &t, "us");
        assert_eq!(saved(), std::slice::from_ref(&root));
        assert!(c.ticked(&docs) && c.ticked(&books));
        assert_eq!(toggle(&mut c, &t, "documents"), None);
        assert_eq!(saved(), std::slice::from_ref(&books));
        assert!(!c.ticked(&root) && !c.ticked(&docs));

        // Settings (tick_found = false): unchosen folders stay listed after
        // KOReader's home (/mnt/us) arrives, and widening + narrowing works.
        store.save_library_folders(vec![docs.clone()])?;
        let mut c = FolderChoice::new(&t, store.clone(), Waker::new(|| {}), false);
        (c.root, c.koreader_settings) = (Some(root.clone()), Some(lua.clone()));
        c.reload(&t);
        c.place(SCREEN, Rect::new(0, SCREEN.h, SCREEN.w, 100), 0, &t);
        walk(&mut c, &t);
        assert!(c.rows.iter().any(|r| r.path == books), "unchosen Books stays listed");
        toggle(&mut c, &t, "us");
        assert_eq!(toggle(&mut c, &t, "documents"), None);
        assert_eq!(saved(), std::slice::from_ref(&books));

        // Skipped setup (no saved folders, tick_found = false) also keeps all rows.
        let fresh_store = Store::at(dir.path().join("data-skipped"));
        let mut c = FolderChoice::new(&t, fresh_store.clone(), Waker::new(|| {}), false);
        (c.root, c.koreader_settings) = (Some(root.clone()), Some(lua.clone()));
        c.reload(&t);
        c.place(SCREEN, Rect::new(0, SCREEN.h, SCREEN.w, 100), 0, &t);
        walk(&mut c, &t);
        assert!(c.rows.iter().any(|r| r.path == docs) && c.rows.iter().any(|r| r.path == books));

        // 3 nested levels: root > More > More/Inner. Narrowing root by
        // switching More/Inner off must not re-add More (which would keep
        // More/Inner ticked).
        epubs(&root.join("More/Inner"), 1)?;
        store.save_library_folders(vec![books.clone(), root.join("More/Inner")])?;
        let mut c = FolderChoice::new(&t, store.clone(), Waker::new(|| {}), false);
        (c.root, c.koreader_settings) = (Some(root.clone()), Some(lua));
        c.reload(&t);
        c.place(SCREEN, Rect::new(0, SCREEN.h, SCREEN.w, 100), 0, &t);
        walk(&mut c, &t);
        toggle(&mut c, &t, "us");
        assert_eq!(toggle(&mut c, &t, "More/Inner"), None);
        assert!(!c.ticked(&root.join("More/Inner")));
        assert!(c.ticked(&books) && !c.ticked(&root.join("More")));

        // First setup with 0 user books and KOReader quickstart under koreader/:
        // storage root counts 0 books, isn't auto-ticked, and shows NO_BOOKS.
        let empty_dir = tempfile::tempdir()?;
        let empty_root = empty_dir.path().join("us");
        epubs(&empty_root.join("koreader/help"), 1)?;
        let empty_lua = empty_dir.path().join("settings.reader.lua");
        std::fs::write(&empty_lua, format!("return {{\n    [\"home_dir\"] = \"{}\",\n}}\n", empty_root.display()))?;
        let empty_store = Store::at(empty_dir.path().join("data"));
        let mut c = FolderChoice::new(&t, empty_store.clone(), Waker::new(|| {}), true);
        (c.root, c.koreader_settings) = (Some(empty_root.clone()), Some(empty_lua));
        c.reload(&t);
        c.place(SCREEN, Rect::new(0, SCREEN.h, SCREEN.w, 100), 0, &t);
        walk(&mut c, &t);
        assert!(empty_store.settings().library_folders.is_none());
        assert!(!c.ticked(&empty_root) && c.no_books());
        Ok(())
    }

    #[test]
    fn status_says_when_there_are_no_books_or_loose_ones() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("us");
        std::fs::create_dir_all(root.join("documents"))?;
        std::fs::create_dir_all(root.join("Other"))?;
        let t = Theme::for_dpi(300);
        let store = Store::at(dir.path().join("data"));
        let status = |c: &FolderChoice| c.status_text().unwrap_or_default();
        let c = choice(&store, &t, &root, true);
        assert!(c.no_books() && status(&c) == SETUP_EMPTY);
        let legacy = choice(&store, &t, &root, false);
        assert!(legacy.no_books() && status(&legacy) == no_books_text());
        // Markdown files count as books too.
        std::fs::write(root.join("Other/notes.md"), b"# Notes")?;
        let c = choice(&store, &t, &root, true);
        assert!(!c.no_books() && c.status_text().is_none());
        assert_eq!(c.rows[0].books, Some(1));

        // Books loose in the root: said, unless the root itself is chosen.
        std::fs::write(root.join("Loose.epub"), b"")?;
        std::fs::write(root.join("Other.pdf"), b"")?;
        let c = choice(&store, &t, &root, false);
        assert_eq!(status(&c), loose_text(2));
        assert!(loose_text(2).starts_with("2 books are loose"));
        store.save_library_folders(vec![root.clone()])?;
        let mut c = choice(&store, &t, &root, false);
        assert!(c.status_text().is_none());
        assert_eq!(rows(&c), [(root.clone(), Some(3), true)], "the root holds every folder");
        // Narrowed in the picker: back here, the root's row makes way.
        store.save_library_folders(vec![root.join("Other")])?;
        c.reload(&t);
        walk(&mut c, &t);
        assert_eq!(rows(&c), [(root.join("Other"), Some(1), true)]);
        Ok(())
    }
}
