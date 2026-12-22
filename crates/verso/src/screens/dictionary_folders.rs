//! Settings → Dictionary folders: where Verso looks for StarDict
//! dictionaries. Verso's own folder and Downloads (where Get dictionaries
//! installs) are always searched; other folders can be added (through the
//! folder picker) and removed. Saves are immediate, and the
//! screen always shows what is on disk.
use std::path::{Path, PathBuf};

use crate::dictionary::worker::Worker;
use crate::dictionary::{Dictionary, Source, SourceStatus};
use crate::geom::Rect;
use crate::gfx::{HAlign, Icon};
use crate::library::collections::normalize;
use crate::platform::{TextInput, Waker};
use crate::screens::books::Details;
use crate::screens::folders::{FolderPicker, FolderTarget, display_folder};
use crate::screens::{Action, EventCx, Screen};
use crate::screens::{dictionary::pagination::Navigation, settings::shell};
use crate::store::{
    MAX_DICTIONARY_FOLDERS, Store, find_dictionary_folder, koreader_dictionary_folder, with_dictionary_folder,
    without_dictionary_folder,
};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, INK_FILL, INK2, LINE, PAPER, Theme};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::{Button, ButtonKind, IconButton, Pager};

/// The rows always shown, before the configured folders.
const VERSO: usize = 0;
const DOWNLOADS: usize = 1;
const FIXED: usize = 2;

/// A short name for a configured folder: **KOReader** for its standard
/// folder (`preset`), otherwise the folder's own name (rows show the path
/// below it).
fn folder_label(folder: &Path, preset: Option<&Path>) -> String {
    if preset == Some(folder) {
        "KOReader".into()
    } else {
        folder.file_name().map_or_else(|| display_folder(folder), |n| n.to_string_lossy().into_owned())
    }
}

/// Same folder by spelling, or by real directory when both exist.
fn same_folder(a: &Path, b: &Path) -> bool {
    normalize(a) == normalize(b)
        || std::fs::canonicalize(a).is_ok_and(|a| std::fs::canonicalize(b).is_ok_and(|b| a == b))
}

/// Adds a dictionary folder from the picker. Starts from the list the screen
/// shows and rereads the file before saving.
struct DictionaryTarget {
    store: Store,
    folders: Vec<PathBuf>,
    preset: Option<PathBuf>,
}
impl DictionaryTarget {
    /// Why `folder` can't be added, if it can't.
    fn refusal(&self, folder: &Path) -> Option<String> {
        if same_folder(folder, &self.store.dictionary_dir()) {
            return Some("This is Verso’s dictionary folder, which is always included.".into());
        }
        if let Some(i) = find_dictionary_folder(&self.folders, folder) {
            return Some(format!(
                "Already in your dictionary folders as “{}”.",
                folder_label(&self.folders[i], self.preset.as_deref())
            ));
        }
        (self.folders.len() >= MAX_DICTIONARY_FOLDERS)
            .then(|| format!("Verso can search at most {MAX_DICTIONARY_FOLDERS} folders. Remove one first."))
    }
}
impl FolderTarget for DictionaryTarget {
    fn title(&self) -> &'static str {
        "Add dictionary folder"
    }
    fn check(&self, folder: &Path) -> (bool, String) {
        match self.refusal(folder) {
            Some(why) => (false, why),
            None => (true, "Verso will search this folder and its subfolders for StarDict dictionaries.".into()),
        }
    }
    fn add(&mut self, folder: &Path) -> Result<String, String> {
        // Build on what is on disk, not on what the picker opened with.
        self.folders = self.store.dictionary_folders().folders;
        if let Some(why) = self.refusal(folder) {
            return Err(why);
        }
        let Ok(folders) = with_dictionary_folder(&self.folders, folder) else {
            return Err("Already in your dictionary folders.".into());
        };
        match self.store.save_dictionary_folders(&folders) {
            Ok(()) => {
                self.folders = folders;
                Ok(format!("Added {}", folder_label(folder, self.preset.as_deref())))
            }
            Err(e) => {
                log::error!("saving dictionary folders: {e:#}");
                Err("Couldn’t save dictionary folders".into())
            }
        }
    }
}

pub struct DictionaryFolders {
    top: crate::screens::navigation::Header,
    store: Store,
    screen: Rect,
    theme: Theme,
    content: Rect,
    worker: Worker,
    request: u64,
    pending: bool,
    /// External folders as saved on disk.
    folders: Vec<PathBuf>,
    config_error: Option<String>,
    /// `Store::dictionary_folder_saves` when `folders` was read.
    saves_seen: u64,
    /// The folder offered as **Add KOReader folder** when it isn't configured.
    preset: Option<PathBuf>,
    /// From the last catalog, until the next one arrives.
    sources: Vec<Source>,
    dictionaries: Vec<Dictionary>,
    // Row 0 is Verso's folder; row i + 1 is `folders[i]`.
    removes: Vec<IconButton>,
    press: Press,
    pressed: Option<usize>,
    row_h: i32,
    list: Rect,
    pager: Pager,
    navigation: Navigation,
    note: Rect,
    add: Button,
    add_preset: Button,
    rescan: Button,
    details: Option<Details>,
}

impl DictionaryFolders {
    pub fn new(t: &Theme, screen: Rect, store: Store, waker: Waker) -> Self {
        let theme = shell::theme(t, screen);
        let t = &theme;
        let top = shell::Header::new("Dictionary folders", false, screen, t);
        let content = screen.split_top(t.top_bar).1.inset_xy(t.margin, 0);
        let worker = Worker::new(store.clone(), waker);
        let mut this = Self {
            top,
            store,
            screen,
            content,
            worker,
            request: 0,
            pending: false,
            folders: Vec::new(),
            config_error: None,
            saves_seen: 0,
            preset: koreader_dictionary_folder().filter(|p| p.is_dir()),
            sources: Vec::new(),
            dictionaries: Vec::new(),
            removes: Vec::new(),
            press: Press::default(),
            pressed: None,
            row_h: t.px(54.),
            theme,
            navigation: Navigation::default(),
            list: Rect::default(),
            pager: Pager::new(1),
            note: Rect::default(),
            add: Button::control("Add folder", ButtonKind::Primary).with_icon(Icon::Folder),
            add_preset: Button::control("Add KOReader folder", ButtonKind::Secondary),
            rescan: Button::control("Rescan", ButtonKind::Secondary),
            details: None,
        };
        this.reload();
        // Lists dictionaries without a book or a lookup.
        this.request = this.worker.catalog(false);
        this.pending = true;
        this
    }

    /// Rereads the folder list from disk and lays out the rows.
    fn reload(&mut self) {
        self.saves_seen = Store::dictionary_folder_saves();
        let config = self.store.dictionary_folders();
        self.folders = config.folders;
        self.config_error = config.error;
        self.removes = self
            .folders
            .iter()
            .map(|_| {
                let mut b = IconButton::control(Icon::FolderMinus);
                b.size = Some(self.theme.px(20.));
                b
            })
            .collect();
        self.layout();
    }

    fn preset_offered(&self) -> bool {
        self.preset.as_ref().is_some_and(|p| find_dictionary_folder(&self.folders, p).is_none())
            && self.folders.len() < MAX_DICTIONARY_FOLDERS
    }

    fn layout(&mut self) {
        let c = self.content;
        let t = &self.theme;
        self.navigation.cancel();
        self.pressed = None;
        let gap = t.px(10.);
        let buttons = c.bottom() - gap - t.target;
        let half = (c.w - gap) / 2;
        self.rescan.place(Rect::new(c.x, buttons, half, t.target), t);
        self.add.place(Rect::new(c.right() - half, buttons, half, t.target), t);
        let mut above = buttons;
        if self.preset_offered() {
            // Leave rounding room for three complete rows with the optional shortcut.
            above -= t.px(6.) + t.target;
            self.add_preset.place(Rect::new(c.x, above, c.w, t.target), t);
        }
        let note_h = t.px(if self.config_error.is_some() { 80. } else { 40. });
        self.note = Rect::new(c.x, above - t.px(4.) - note_h, c.w, note_h);
        let end = self.note.y - t.px(4.);
        let ph = if self.rows() as i32 * self.row_h > end - c.y { t.target } else { 0 };
        self.pager.reference = true;
        self.pager.place(Rect::new(c.x, end - ph, c.w, ph), t);
        self.list = Rect::new(c.x, c.y, c.w, end - ph - c.y);
        let per = self.per_page();
        let page = self.pager.page;
        self.pager.set(page, self.rows().div_ceil(per));
        self.place_removes();
    }

    fn rows(&self) -> usize {
        self.folders.len() + FIXED
    }

    /// The configured folder a row shows; None for the fixed rows.
    fn folder(&self, row: usize) -> Option<usize> {
        row.checked_sub(FIXED)
    }

    fn per_page(&self) -> usize {
        (self.list.h / self.row_h).max(1) as usize
    }

    fn visible(&self) -> std::ops::Range<usize> {
        let per = self.per_page();
        let start = (self.pager.page * per).min(self.rows());
        start..(start + per).min(self.rows())
    }

    fn row_rect(&self, row: usize) -> Rect {
        let k = (row - self.visible().start) as i32;
        Rect::new(self.list.x, self.list.y + k * self.row_h, self.list.w, self.row_h)
    }

    fn place_removes(&mut self) {
        let t = &self.theme;
        for row in self.visible().filter(|&r| r >= FIXED) {
            let r = self.row_rect(row);
            self.removes[row - FIXED].place(Rect::new(r.right() - t.target, r.y, t.target, r.h));
        }
    }

    /// The configured path of a row.
    fn path(&self, row: usize) -> PathBuf {
        match self.folder(row) {
            Some(i) => self.folders[i].clone(),
            None if row == VERSO => self.store.dictionary_dir(),
            None => self.store.dictionary_downloads_dir(),
        }
    }

    fn label(&self, row: usize) -> String {
        match self.folder(row) {
            Some(i) => folder_label(&self.folders[i], self.preset.as_deref()),
            None if row == VERSO => "Verso".into(),
            None => "Downloads".into(),
        }
    }

    /// The catalog's source for a row, once a catalog for this list arrived.
    fn source(&self, row: usize) -> Option<(usize, &Source)> {
        let Some(i) = self.folder(row) else {
            return self.sources.iter().enumerate().find(|(_, s)| if row == VERSO { s.native } else { s.downloads });
        };
        let folder = normalize(&self.folders[i]);
        self.sources.iter().enumerate().find(|(_, s)| !s.native && !s.downloads && normalize(&s.root) == folder)
    }

    /// Dictionaries in a row's folder, also those an overlapping folder found.
    fn found(&self, row: usize) -> Vec<&Dictionary> {
        let Some((index, source)) = self.source(row) else { return Vec::new() };
        self.dictionaries
            .iter()
            .filter(|d| {
                if d.source == index || d.path.starts_with(&source.root) {
                    return true;
                }
                let Some(real_root) = &source.real_root else { return false };
                if d.path.starts_with(real_root) {
                    return true;
                }
                // Native dictionaries can retain a symlinked configured path
                // even though the covered source was compared by real path.
                self.sources.get(d.source).is_some_and(|origin| {
                    origin.real_root.as_ref().is_some_and(|origin_real| {
                        d.path
                            .strip_prefix(&origin.root)
                            .is_ok_and(|relative| origin_real.join(relative).starts_with(real_root))
                    })
                })
            })
            .collect()
    }

    /// One line under the label: the state, then the path of added folders.
    fn status(&self, row: usize) -> String {
        match self.folder(row) {
            Some(i) => format!("{} · {}", self.state(row), display_folder(&self.folders[i])),
            None => self.state(row),
        }
    }

    /// Availability and the number of dictionaries.
    fn state(&self, row: usize) -> String {
        let status = match self.source(row) {
            None => "Checking…".into(),
            Some((_, source)) => {
                let count = match self.found(row).len() {
                    0 => "No dictionaries".into(),
                    1 => "1 dictionary".into(),
                    n => format!("{n} dictionaries"),
                };
                match &source.status {
                    SourceStatus::Available => count,
                    SourceStatus::Absent if source.native || source.downloads => "No dictionaries".into(),
                    SourceStatus::Absent if self.preset.as_deref() == Some(source.root.as_path()) => {
                        "Not installed".into()
                    }
                    SourceStatus::Absent => "Not found".into(),
                    SourceStatus::Unreadable(_) => format!("Couldn’t read everything · {count}"),
                    SourceStatus::LimitReached => format!("Too many files · {count}"),
                }
            }
        };
        if self.folder(row).is_none() { format!("Always included · {status}") } else { status }
    }

    /// The full path, status and dictionaries, for the details sheet.
    fn details_text(&self, row: usize) -> String {
        let mut text = format!("{}\n\n{}", self.path(row).display(), self.state(row));
        match self.source(row).map(|(_, s)| &s.status) {
            Some(SourceStatus::Unreadable(e)) => text += &format!("\n\n{e}"),
            Some(SourceStatus::LimitReached) => {
                text += "\n\nVerso stopped scanning here, so some dictionaries may be missing."
            }
            _ => {}
        }
        if row == VERSO {
            text += "\n\nVerso always searches its own folder. Copy StarDict dictionaries here, in any subfolder.";
        } else if row == DOWNLOADS {
            text += "\n\nDictionaries from Get dictionaries are installed here. Remove them there.";
        }
        let found = self.found(row);
        if !found.is_empty() {
            text += "\n\nDictionaries:";
            for d in found {
                text += &format!(
                    "\n• {} ({})",
                    crate::gfx::isolate_bidi(&d.name),
                    crate::gfx::isolate_bidi(&d.relative.display().to_string())
                );
            }
        }
        text
    }

    fn note_text(&self) -> String {
        match &self.config_error {
            Some(e) => format!(
                "Dictionary folder settings couldn’t be read, so only Verso’s folder is searched. Adding a folder replaces them. {e}"
            ),
            None => "Searches subfolders for StarDict dictionaries. Removing a folder keeps its files.".into(),
        }
    }

    /// Saves `folders`, then shows what is on disk and refreshes the catalog.
    fn save(&mut self, folders: Vec<PathBuf>, done: String, cx: &mut EventCx) {
        match self.store.save_dictionary_folders(&folders) {
            Ok(()) => cx.toast(done, None),
            Err(e) => {
                log::error!("saving dictionary folders: {e:#}");
                cx.toast("Couldn’t save dictionary folders", None);
            }
        }
        self.changed();
    }

    /// The folder list may have changed on disk: reread it and, if it did,
    /// rediscover with the new configuration.
    fn changed(&mut self) {
        let before = (self.folders.clone(), self.config_error.clone());
        self.reload();
        if (self.folders.clone(), self.config_error.clone()) != before {
            self.request = self.worker.catalog(true);
            self.pending = true;
        }
    }

    fn remove(&mut self, index: usize, cx: &mut EventCx) {
        let folder = self.folders[index].clone();
        let folders = without_dictionary_folder(&self.folders, &folder);
        self.save(folders, format!("Removed {}", folder_label(&folder, self.preset.as_deref())), cx);
    }

    fn restore_preset(&mut self, cx: &mut EventCx) {
        let Some(preset) = self.preset.clone() else { return };
        if let Ok(folders) = with_dictionary_folder(&self.folders, &preset) {
            self.save(folders, "Added KOReader".into(), cx);
        }
    }

    fn picker(&self, t: &Theme) -> FolderPicker {
        FolderPicker::with_target(t, self.screen, self.target())
    }

    fn target(&self) -> Box<dyn FolderTarget> {
        Box::new(DictionaryTarget {
            store: self.store.clone(),
            folders: self.folders.clone(),
            preset: self.preset.clone(),
        })
    }

    fn rescan(&mut self) {
        self.request = self.worker.catalog(true);
        self.pending = true;
    }

    fn receive(&mut self) -> bool {
        let Some(reply) = self.worker.receive() else { return false };
        if reply.id != self.request {
            return false;
        }
        self.pending = false;
        self.sources = reply.sources;
        self.dictionaries = reply.dictionaries;
        true
    }
}

impl Screen for DictionaryFolders {
    fn settings_layer(&self) -> crate::screens::SettingsLayer {
        crate::screens::SettingsLayer::Page
    }
    fn draw(&mut self, original: &mut DrawCx) {
        let cx = &mut original.with_theme(&self.theme);
        let t = cx.theme;
        self.top.draw(cx);
        for row in self.visible() {
            let r = self.row_rect(row);
            let pressed = self.pressed == Some(row) && self.press.is_down();
            let (fg, fg2) = if pressed { (PAPER, PAPER) } else { (INK, INK2) };
            if pressed {
                cx.fill(r, INK_FILL);
            }
            let text = Rect { w: r.w - t.target, ..r };
            let (top, bottom) = text.split_top(r.h / 2);
            cx.line(&self.label(row), t.body.gray(fg), top.moved(0, t.px(4.)), HAlign::Left);
            cx.line(&self.status(row), t.small.gray(fg2), bottom.moved(0, -t.px(4.)), HAlign::Left);
            if let Some(i) = self.folder(row)
                && !pressed
            {
                self.removes[i].draw(cx);
            }
            cx.hline(r.bottom() - t.hairline / 2 - 1, r.x, r.right(), t.hairline, LINE);
        }
        cx.paragraph(&self.note_text(), t.small.gray(INK2), self.note, HAlign::Left);
        if self.preset_offered() {
            self.add_preset.draw(cx);
        }
        self.add.draw(cx);
        self.rescan.enabled = !self.pending;
        self.rescan.draw(cx);
        self.navigation.draw(&self.pager, self.pager.rect(), self.screen, cx);
        if let Some(details) = &mut self.details {
            details.draw(original);
        }
    }

    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if !self.navigation.editing() {
            return false;
        }
        let (used, msg) = self.navigation.text(input, &mut self.pager, cx.now);
        if let Some(message) = msg {
            cx.contextual_toast(message, None);
        }
        self.place_removes();
        cx.redraw();
        used
    }
    fn deadline(&self) -> Option<std::time::Instant> {
        self.navigation.deadline()
    }
    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if self.navigation.tick(&mut self.pager, cx.now) {
            self.place_removes();
            cx.redraw();
        }
        Action::None
    }
    fn on_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) -> Action {
        if let Some(details) = &mut self.details {
            details.on_key(key, cx);
        } else if !self.navigation.active() && self.pager.on_key(key).is_some() {
            self.place_removes();
            cx.redraw();
        }
        Action::None
    }

    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        cx.redraw();
        if let Some(details) = &mut self.details {
            if details.on_gesture(&g, cx) {
                self.details = None;
            }
            return Action::None;
        }
        if self.navigation.gesture(
            &g,
            &mut self.pager,
            self.list,
            self.screen,
            self.store.settings().pagination_swipe,
            cx,
        ) {
            self.pressed = None;
            self.place_removes();
            return Action::None;
        }
        if let Some(action) = self.top.on_gesture(&g) {
            return action;
        }
        if let Some(i) = self.visible().filter_map(|r| r.checked_sub(FIXED)).find(|&i| self.removes[i].on_gesture(&g)) {
            self.remove(i, cx);
            return Action::None;
        }
        // Rows open their details; the remove button's area belongs to it.
        if let Gesture::Down(p) = g {
            self.pressed = self.visible().find(|&row| {
                let r = self.row_rect(row);
                r.contains(p) && self.folder(row).is_none_or(|i| !self.removes[i].rect().contains(p))
            });
        }
        if let Some(row) = self.pressed {
            let event = self.press.on_gesture(&g, self.row_rect(row));
            if !self.press.is_down() {
                self.pressed = None;
            }
            if let Some(PressEvent::Tap) = event {
                let text = self.details_text(row);
                self.details = Some(Details::from_text(cx.theme, self.screen, &self.label(row), text));
            }
            return Action::None;
        }
        if self.preset_offered() && self.add_preset.on_gesture(&g) {
            self.restore_preset(cx);
            return Action::None;
        }
        if self.add.on_gesture(&g) {
            return Action::Push(Box::new(self.picker(cx.theme)));
        }
        if !self.pending && self.rescan.on_gesture(&g) {
            self.rescan();
        }
        Action::None
    }

    fn busy(&self) -> bool {
        self.pending
    }

    /// The picker closed (it may have saved) or the catalog arrived.
    fn on_background(&mut self, cx: &mut EventCx) {
        if Store::dictionary_folder_saves() != self.saves_seen {
            self.changed();
            cx.redraw();
        }
        if self.receive() {
            cx.redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    /// KOReader's folder on a Kindle, as the preset.
    const KOREADER: &str = "/mnt/us/koreader/data/dict";

    struct Fixture {
        root: PathBuf,
        store: Store,
        theme: Theme,
        screen: Rect,
    }
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "verso-dictionary-folders-screen-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&root).unwrap();
            let root = std::fs::canonicalize(root).unwrap();
            let store = Store::at(root.join("data"));
            Self { root, store, theme: Theme::for_dpi(300), screen: Rect::new(0, 0, 1272, 1696) }
        }
        fn screen(&self) -> DictionaryFolders {
            let mut s = DictionaryFolders::new(&self.theme, self.screen, self.store.clone(), Waker::new(|| {}));
            s.preset = Some(PathBuf::from(KOREADER));
            s.layout();
            s
        }
        fn on_disk(&self) -> Vec<PathBuf> {
            self.store.dictionary_folders().folders
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
    fn with_cx<R>(theme: &Theme, f: impl FnOnce(&mut EventCx) -> R) -> (R, Option<String>) {
        let mut toast = None;
        let mut cx = EventCx {
            theme,
            screen: Rect::new(0, 0, 1272, 1696),
            now: Instant::now(),
            toast: &mut toast,
            forced: &mut Vec::new(),
            needs_redraw: &mut false,
            swipe: &mut None,
            battery: None,
            dark: false,
        };
        let result = f(&mut cx);
        (result, toast.map(|t| t.text))
    }
    fn wait(s: &mut DictionaryFolders) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !s.receive() || s.pending {
            assert!(Instant::now() < deadline, "no catalog");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn left_rescans_once_and_right_opens_picker_during_scan() {
        let mut f = Fixture::new();
        let file = f.root.join("unreadable");
        std::fs::write(&file, b"preserve").unwrap();
        f.store.save_dictionary_folders(std::slice::from_ref(&file)).unwrap();
        for (w, h) in [(600, 800), (800, 600)] {
            f.screen = Rect::new(0, 0, w, h);
            f.theme = Theme::for_dpi(167);
            let mut s = f.screen();
            wait(&mut s);
            assert!(s.status(FIXED).starts_with("Couldn’t read everything"));
            with_cx(&f.theme, |cx| {
                cx.screen = f.screen;
                let tap = |s: &mut DictionaryFolders, p, cx: &mut EventCx| {
                    s.on_gesture(Gesture::Down(p), cx);
                    s.on_gesture(Gesture::Tap(p), cx)
                };
                let left = s.rescan.hit_rect().center();
                assert!(left.x < w / 2);
                assert!(matches!(tap(&mut s, left, cx), Action::None));
                assert!(s.pending);
                let id = s.request;
                assert!(matches!(tap(&mut s, left, cx), Action::None));
                for p in crate::ui::fit::sample_points(s.add.hit_rect()) {
                    assert!(p.x > w / 2);
                    assert!(matches!(tap(&mut s, p, cx), Action::Push(_)));
                }
                assert_eq!(id, s.request);
            });
            wait(&mut s);
            assert_eq!(std::fs::read(&file).unwrap(), b"preserve");
            assert_eq!(f.on_disk(), std::slice::from_ref(&file));
        }
    }

    #[test]
    fn folders_keep_rows_and_actions_clear_of_pagination() {
        let mut f = Fixture::new();
        for (w, h, dpi) in [(600, 800, 167), (758, 1024, 212), (1236, 1648, 300), (1860, 2480, 300)] {
            for (w, h) in [(w, h), (h, w)] {
                f.theme = Theme::for_dpi(dpi);
                f.screen = Rect::new(0, 0, w, h);
                let minimum = (7. * f.theme.dpi / 25.4).ceil() as i32;
                for count in [1, 14] {
                    let paths = (0..count).map(|i| f.root.join(format!("dictionary-{i}"))).collect::<Vec<_>>();
                    f.store.save_dictionary_folders(&paths).unwrap();
                    let mut s = f.screen();
                    wait(&mut s);
                    assert_eq!(s.pager.pages == 1, count == 1, "{w}x{h} {count} {:?} {}", s.list, s.row_h);
                    let pager = s.pager.rect();
                    assert_eq!(pager.y, s.list.bottom());
                    assert!(pager.bottom() <= s.note.y);
                    assert!(count == 1 || pager.h >= minimum);
                    assert!(s.rescan.hit_rect().right() < s.add.hit_rect().x);
                    let controls = [s.add.hit_rect(), s.rescan.hit_rect(), s.add_preset.hit_rect()];
                    for (i, r) in controls.iter().enumerate() {
                        assert!(r.y >= s.note.bottom() && f.screen.contains_rect(r));
                        assert!(r.w.min(r.h) >= minimum);
                        assert!(controls[i + 1..].iter().all(|other| r.intersect(other).is_none()));
                    }
                    for page in 0..s.pager.pages {
                        s.pager.page = page;
                        s.place_removes();
                        for row in s.visible() {
                            let r = s.row_rect(row);
                            assert!(s.list.contains_rect(&r));
                            if let Some(index) = s.folder(row) {
                                let remove = s.removes[index].rect();
                                assert!(r.contains_rect(&remove) && remove.w.min(remove.h) >= minimum);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn verso_row_is_fixed_and_folders_are_added_removed_and_listed() {
        let f = Fixture::new();
        f.store.save_dictionary_folders(&[]).unwrap();
        let parent = f.root.join("dicts");
        let child = parent.join("en");
        std::fs::create_dir_all(&child).unwrap();
        let mut s = f.screen();
        assert_eq!(s.rows(), 2);
        assert_eq!((s.label(0).as_str(), s.label(1).as_str()), ("Verso", "Downloads"));
        assert!(s.removes.is_empty(), "no Remove action on Verso's folder or Downloads");
        wait(&mut s);
        assert_eq!(s.status(0), "Always included · No dictionaries");
        assert_eq!(s.status(1), "Always included · No dictionaries");
        assert!(s.details_text(1).contains(&f.store.dictionary_downloads_dir().display().to_string()));
        assert!(s.details_text(0).contains(&f.store.dictionary_dir().display().to_string()), "full path");

        // Add through the picker's target, then the screen notices on return.
        let mut target = s.target();
        assert!(target.check(&parent).0);
        assert!(target.add(&parent).is_ok());
        assert_eq!(f.on_disk(), vec![parent.clone()]);
        let mut target = s.target();
        assert!(target.add(&child).is_ok());
        with_cx(&f.theme, |cx| s.on_background(cx));
        assert_eq!(s.folders, vec![parent.clone(), child.clone()]);
        // A fast catalog reply can clear `pending` within that same
        // on_background call, so the flag may already be down. Either the
        // refresh is still running (the new row is unchecked) or its reply
        // has arrived; both prove the change triggered a refresh.
        if s.pending {
            assert!(s.state(3).starts_with("Checking"), "a refresh in flight leaves the new folder unchecked");
            wait(&mut s);
        }
        assert!(s.status(2).starts_with("No dictionaries · "));
        assert_eq!(s.label(3), "en");
        assert_eq!(s.details_text(3).lines().next(), Some(child.display().to_string().as_str()), "full path");

        // Removing the parent keeps the explicitly added child.
        let (_, toast) = with_cx(&f.theme, |cx| s.remove(0, cx));
        assert!(toast.unwrap().starts_with("Removed"));
        assert_eq!(f.on_disk(), vec![child.clone()]);
        assert_eq!(s.folders, vec![child]);
    }

    #[test]
    fn duplicates_point_to_the_existing_row_and_cancel_changes_nothing() {
        let f = Fixture::new();
        let real = f.root.join("real");
        std::fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, f.root.join("alias")).unwrap();
        f.store.save_dictionary_folders(std::slice::from_ref(&real)).unwrap();
        let s = f.screen();
        let mut target = s.target();
        for same in [real.clone(), f.root.join("real/./"), f.root.join("alias")] {
            let (ok, note) = target.check(&same);
            assert!(!ok && note.contains("Already in your dictionary folders"), "{note}");
            assert!(target.add(&same).is_err());
        }
        let (ok, note) = target.check(&f.store.dictionary_dir());
        assert!(!ok && note.contains("always included"), "{note}");
        assert_eq!(f.on_disk(), vec![real.clone()]);

        // Cancel: the picker closes without saving.
        let mut picker = FolderPicker::at(&f.theme, f.screen, s.target(), f.root.clone(), f.root.clone());
        let t = &f.theme;
        let back = crate::geom::Point::new(t.margin + t.target / 2 - t.mm(2.0), t.top_bar / 2);
        let (action, _) = with_cx(&f.theme, |cx| {
            picker.on_gesture(Gesture::Down(back), cx);
            picker.on_gesture(Gesture::Tap(back), cx)
        });
        assert!(matches!(action, Action::Pop));
        assert_eq!(f.on_disk(), vec![real]);
    }

    #[test]
    fn symlinked_child_covered_by_parent_reports_its_dictionaries() {
        let f = Fixture::new();
        let real = f.root.join("real");
        let child = real.join("child");
        std::fs::create_dir_all(&child).unwrap();
        let ifo = child.join("words.ifo");
        std::fs::write(&ifo, "StarDict's dict ifo file\nversion=3.0.0\nbookname=Words\nwordcount=1\nidxfilesize=13\nsametypesequence=m\n").unwrap();
        let mut idx = b"word\0".to_vec();
        idx.extend_from_slice(&0u32.to_be_bytes());
        idx.extend_from_slice(&4u32.to_be_bytes());
        std::fs::write(child.join("words.idx"), idx).unwrap();
        std::fs::write(child.join("words.dict"), b"text").unwrap();
        let sibling = real.join("sibling");
        std::fs::create_dir_all(&sibling).unwrap();
        for name in ["words.ifo", "words.idx", "words.dict"] {
            std::fs::copy(child.join(name), sibling.join(name)).unwrap();
        }
        std::os::unix::fs::symlink(&real, f.root.join("alias")).unwrap();
        let alias_child = f.root.join("alias/child");
        f.store.save_dictionary_folders(&[real, alias_child]).unwrap();
        let mut s = f.screen();
        wait(&mut s);
        assert_eq!(s.sources[3].status, SourceStatus::Available);
        assert_eq!(s.found(2).len(), 2);
        assert_eq!(s.found(3).len(), 1);
        assert!(s.state(3).starts_with("1 dictionary"));
        assert!(s.details_text(3).contains("Words"));
    }

    #[test]
    fn koreader_preset_is_offered_until_configured_even_when_absent() {
        let f = Fixture::new();
        f.store.save_dictionary_folders(&[]).unwrap();
        let mut s = f.screen();
        assert!(s.preset_offered());
        let (_, toast) = with_cx(&f.theme, |cx| s.restore_preset(cx));
        assert_eq!(toast.as_deref(), Some("Added KOReader"));
        assert_eq!(f.on_disk(), vec![PathBuf::from(KOREADER)]);
        assert!(!s.preset_offered());
        assert_eq!(s.label(2), "KOReader");
        wait(&mut s);
        if !Path::new(KOREADER).exists() {
            assert!(s.status(2).starts_with("Not installed · "));
        }
        with_cx(&f.theme, |cx| s.remove(0, cx));
        assert!(f.on_disk().is_empty(), "removed KOReader stays removed");
        assert!(s.preset_offered());
    }

    #[test]
    fn failed_saves_report_and_keep_what_is_on_disk() {
        let f = Fixture::new();
        let kept = f.root.join("kept");
        f.store.save_dictionary_folders(std::slice::from_ref(&kept)).unwrap();
        let mut s = f.screen();
        // A directory where the temporary file goes makes every save fail.
        std::fs::create_dir_all(f.root.join("data/dictionary-folders.json.tmp")).unwrap();
        let (_, toast) = with_cx(&f.theme, |cx| s.remove(0, cx));
        assert_eq!(toast.as_deref(), Some("Couldn’t save dictionary folders"));
        assert_eq!(s.folders, vec![kept.clone()], "still shows what is on disk");
        assert_eq!(f.on_disk(), vec![kept.clone()]);
        let (_, toast) = with_cx(&f.theme, |cx| s.restore_preset(cx));
        assert_eq!(toast.as_deref(), Some("Couldn’t save dictionary folders"));
        assert_eq!(s.folders, vec![kept.clone()]);
        let other = f.root.join("other");
        std::fs::create_dir_all(&other).unwrap();
        let mut target = s.target();
        assert_eq!(target.add(&other), Err("Couldn’t save dictionary folders".into()));
        assert_eq!(f.on_disk(), vec![kept]);
    }

    #[test]
    fn a_damaged_file_is_shown_and_only_replaced_by_an_add() {
        let f = Fixture::new();
        std::fs::create_dir_all(f.root.join("data")).unwrap();
        std::fs::write(f.root.join("data/dictionary-folders.json"), "{broken").unwrap();
        let s = f.screen();
        assert!(s.folders.is_empty());
        assert!(s.note_text().contains("couldn’t be read"));
        assert_eq!(std::fs::read_to_string(f.root.join("data/dictionary-folders.json")).unwrap(), "{broken");
    }
}
