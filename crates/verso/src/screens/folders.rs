//! Choosing a folder: browse subfolders from the user storage root and add
//! the one on screen (for the library, a folder inside a listed one
//! replaces it instead). What adding means (library or dictionary folders) is
//! up to a [`FolderTarget`]; Settings switches folders on and off.
use std::path::{Path, PathBuf};

use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::screens::dictionaries::confirm::Confirmation as ConfirmDelete;
use crate::screens::{Action, EventCx, Screen};
use crate::store::{Store, narrowed_to, with_folder};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK2, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind, List, ListEvent, Pager, PagerEvent, Row, TopBar};

const PARENT_OVERLAP: &str = "This parent contains folders already watched. Choose a separate folder.";

/// A folder as people know it: relative to the device's storage
/// ("documents/Tolkien"), or with `~` for the desktop home folder.
pub fn display_folder(path: &Path) -> String {
    // On the desktop, `VERSO_STORAGE` plays the device's storage.
    let storage = format!("{} storage", crate::platform::device_name());
    let base: Option<(PathBuf, &str)> = crate::store::storage_root().map(|root| (root, storage.as_str()));
    #[cfg(feature = "desktop")]
    let base = base.or_else(|| std::env::var_os("HOME").map(|home| (PathBuf::from(home), "~")));
    display_relative(path, base.as_ref().map(|(p, name)| (p.as_path(), *name)))
}

fn display_relative(path: &Path, base: Option<(&Path, &str)>) -> String {
    let Some((base, name)) = base else { return path.display().to_string() };
    match path.strip_prefix(base) {
        Ok(rest) if rest.as_os_str().is_empty() => name.to_owned(),
        Ok(rest) if name == "~" => format!("~/{}", rest.display()),
        Ok(rest) => rest.display().to_string(),
        Err(_) => path.display().to_string(),
    }
}

/// Visible subfolders, sorted by name. Hidden folders and symlinked
/// directories are left out, matching library and dictionary discovery.
fn subfolders(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut folders: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    folders.sort_by_cached_key(|p| p.file_name().unwrap_or_default().to_string_lossy().to_lowercase());
    Ok(folders)
}

/// What the picker does with the folder on screen.
pub trait FolderTarget {
    fn reference(&self) -> bool {
        false
    }
    /// Whether `folder` can be added, and the note shown above the button.
    fn check(&self, folder: &Path) -> (bool, String);
    /// Saves `folder`. `Ok` carries the toast and closes the picker; `Err`
    /// carries the toast and keeps it open.
    fn add(&mut self, folder: &Path) -> Result<String, String>;
    /// The button's label for `folder`.
    fn confirmation(&self, _folder: &Path) -> Option<String> {
        None
    }
    fn action(&self, _folder: &Path) -> &'static str {
        "Add this folder"
    }
}

/// Library folders, saved in `settings.json`.
pub struct LibraryFolders {
    pub store: Store,
    pub folders: Vec<PathBuf>,
}
/// What choosing a folder does to the library folders.
enum Change {
    /// A new folder (absorbing any listed inside it).
    Add(Vec<PathBuf>),
    /// A folder inside a listed one takes its place: the only way out of a
    /// library set to the whole storage, since every folder is inside it.
    Narrow { outer: PathBuf, folders: Vec<PathBuf> },
}
impl LibraryFolders {
    /// None when `folder` is listed already (or `VERSO_BOOKS` sets them).
    fn change(&self, folder: &Path) -> Option<Change> {
        if Store::library_folders_overridden() || self.folders.iter().any(|f| f != folder && f.starts_with(folder)) {
            return None;
        }
        if let Some(folders) = with_folder(&self.folders, folder) {
            return Some(Change::Add(folders));
        }
        let folders = narrowed_to(&self.folders, folder)?;
        let outer = self.folders.iter().find(|f| !folders.contains(f))?.clone();
        Some(Change::Narrow { outer, folders })
    }
}
impl FolderTarget for LibraryFolders {
    fn reference(&self) -> bool {
        true
    }
    fn check(&self, folder: &Path) -> (bool, String) {
        let reserved = folder.file_name().is_some_and(|name| {
            let name = name.to_string_lossy();
            name.starts_with('.') || name.to_ascii_lowercase().ends_with(".sdr")
        });
        let app = crate::store::storage_root()
            .and_then(|root| {
                folder
                    .strip_prefix(root)
                    .ok()
                    .and_then(|p| p.components().next())
                    .map(|c| crate::library::discovery::is_app_folder(&c.as_os_str().to_string_lossy()))
            })
            .unwrap_or(false);
        if reserved || app || folder.starts_with(self.store.root()) {
            return (false, "Choose a folder outside protected application and reading data.".into());
        }
        if !folder.is_absolute()
            || !std::fs::canonicalize(folder).is_ok_and(|p| p == folder)
            || std::fs::read_dir(folder).is_err()
        {
            return (false, "Choose an accessible physical folder.".into());
        }
        if self.folders.iter().any(|f| f != folder && f.starts_with(folder)) {
            return (false, PARENT_OVERLAP.into());
        }
        match self.change(folder) {
            _ if Store::library_folders_overridden() => (false, "Library folders are set by VERSO_BOOKS.".into()),
            Some(Change::Add(_)) => {
                (true, "Books in this folder and its subfolders will appear in your library.".into())
            }
            Some(Change::Narrow { outer, .. }) => {
                let outer = display_folder(&outer);
                (true, format!("Your library will show only this folder instead of {outer}."))
            }
            None => (false, "This folder is already in your library.".into()),
        }
    }
    fn confirmation(&self, folder: &Path) -> Option<String> {
        if let Some(Change::Narrow { outer, .. }) = self.change(folder) {
            Some(format!(
                "Watch {} instead of {}? Books outside {} will leave Library listings. Files and saved reading data stay on the device.",
                folder.display(),
                outer.display(),
                folder.display()
            ))
        } else {
            None
        }
    }
    fn action(&self, folder: &Path) -> &'static str {
        match self.change(folder) {
            Some(Change::Narrow { .. }) => "Replace…",
            _ => "Add this folder",
        }
    }
    fn add(&mut self, folder: &Path) -> Result<String, String> {
        if self.store.library_folders() != self.folders {
            return Err("Library folders changed. Reopen the picker.".into());
        }
        let (eligible, reason) = self.check(folder);
        if !eligible {
            return Err(reason);
        }
        let (folders, toast) = match self.change(folder) {
            Some(Change::Add(folders)) => (folders, format!("Added {}", display_folder(folder))),
            Some(Change::Narrow { folders, .. }) => (folders, format!("Library now uses {}", display_folder(folder))),
            None => return Err("This folder is already in your library.".into()),
        };
        match self.store.save_library_folders_checked(&self.folders, folders) {
            Ok(()) => Ok(toast),
            Err(e) => {
                log::error!("saving library folders: {e:#}");
                Err("Couldn’t save library folders".into())
            }
        }
    }
}

pub struct FolderPicker {
    top: TopBar,
    screen: Rect,
    reference_back: crate::ui::widgets::IconButton,
    target: Box<dyn FolderTarget>,
    note_text: String,
    root: PathBuf,
    current: PathBuf,
    /// The list's first row goes up a level (unless at the root).
    up: bool,
    entries: Vec<PathBuf>,
    error: Option<String>,
    path: Rect,
    list: List,
    list_rect: Rect,
    pager: Pager,
    note: Rect,
    add: Button,
    confirmation: Option<ConfirmDelete<(PathBuf, crate::library::files::Identity)>>,
    reference: Option<Theme>,
    up_button: Button,
    collection: crate::ui::widgets::pager::collection::Collection,
    pagination: crate::ui::widgets::pager::universal::UniversalPagination,
    gesture: crate::ui::widgets::pager::gesture::PaginationGesture,
}

impl FolderPicker {
    /// Adds a library folder.
    pub fn new(t: &Theme, screen: Rect, store: Store, folders: Vec<PathBuf>) -> Self {
        let paths = crate::platform::storage::paths();
        let root = paths.storage.clone().unwrap_or_else(|| paths.browse_root.clone());
        let start = paths.storage.clone().unwrap_or_else(|| paths.browse_start.clone());
        Self::at(t, screen, Box::new(LibraryFolders { store, folders }), root, start)
    }

    /// Adds the chosen folder through `target`.
    pub fn with_target(t: &Theme, screen: Rect, target: Box<dyn FolderTarget>) -> Self {
        let paths = crate::platform::storage::paths();
        Self::at(t, screen, target, paths.browse_root.clone(), paths.browse_start.clone())
    }

    pub(crate) fn at(t: &Theme, screen: Rect, target: Box<dyn FolderTarget>, root: PathBuf, start: PathBuf) -> Self {
        let reference = target.reference().then(|| {
            let mut t = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
            t.top_bar = t.px(44.);
            t.row = t.px(44.);
            t.button_h = t.px(44.);
            t.body = t.body.size(t.px_f32(13.));
            t.small = t.small.size(t.px_f32(11.));
            t.title = t.title.size(t.px_f32(20.));
            t
        });
        let t = reference.as_ref().unwrap_or(t);
        let mut top =
            TopBar::new(if reference.is_some() { "Add Library folder" } else { "Add folder" }, reference.is_none());
        if reference.is_some() {
            top.trailing = t.px(50.);
            top.border = false;
        }
        top.place(screen, t);
        let mut reference_back = crate::ui::widgets::IconButton::new(crate::gfx::Icon::ArrowLeft);
        reference_back.place(Rect::new(screen.right() - t.px(50.), screen.y, t.px(44.), t.px(44.)));
        let content = screen.split_top(t.top_bar).1.inset_xy(t.margin, 0);
        let path = Rect::new(content.x, content.y + t.mm(2.0), content.w, t.mm(8.0));
        let mut add = Button::new("Add this folder", ButtonKind::Primary);
        add.place(Rect::new(content.x, screen.bottom() - t.margin - t.button_h, content.w, t.button_h), t);
        let note = Rect::new(content.x, add.rect().y - t.mm(11.0), content.w, t.mm(9.0));
        let mut pager = Pager::new(1);
        pager.place(Rect::new(content.x, note.y - t.mm(12.0), content.w, t.mm(11.0)), t);
        // Rows span the screen; their text lines up with the margin.
        let list_rect = Rect::new(screen.x, path.bottom() + t.mm(1.0), screen.w, pager.rect().y - path.bottom());
        let start = if start.starts_with(&root) { start } else { root.clone() };
        let mut this = Self {
            top,
            screen,
            reference_back,
            target,
            note_text: String::new(),
            root,
            current: start,
            up: false,
            entries: Vec::new(),
            error: None,
            path,
            list: List::new(Vec::new()),
            list_rect,
            pager,
            note,
            add,
            confirmation: None,
            reference: reference.clone(),
            up_button: Button::control("Up", ButtonKind::Text).with_leading_icon(crate::gfx::Icon::ArrowLeft),
            collection: crate::ui::widgets::pager::collection::Collection::new(
                0x623B,
                1,
                crate::ui::widgets::pager::collection::Bounds::Known(1),
                1,
            ),
            pagination: crate::ui::widgets::pager::universal::UniversalPagination::new(
                crate::ui::widgets::pager::universal::Variant::Standard,
            ),
            gesture: Default::default(),
        };
        this.open(this.current.clone(), t);
        this
    }

    fn open(&mut self, dir: PathBuf, t: &Theme) {
        match subfolders(&dir) {
            Ok(entries) => {
                self.entries = entries;
                self.error = None;
            }
            Err(e) => {
                log::warn!("listing a folder: {e}");
                self.entries.clear();
                self.error = Some("Couldn’t open this folder.".into());
            }
        }
        self.current = dir;
        self.up = self.current != self.root;
        if let Some(theme) = &self.reference {
            let screen = self.screen;
            let width = screen.w;
            let bottom = screen.bottom();
            self.up_button.kind = ButtonKind::Secondary;
            self.up_button.label = self
                .current
                .parent()
                .map(|p| {
                    if p == self.root { "Up to device storage".into() } else { format!("Up to {}", display_folder(p)) }
                })
                .unwrap_or_default();
            self.up_button.place(
                Rect::new(screen.x + theme.margin, screen.y + theme.px(44.), width - 2 * theme.margin, theme.px(44.)),
                theme,
            );
            let y = screen.y + theme.px(44.) + if self.up { theme.px(44.) } else { 0 };
            // The path is static text. Reserve the 44 px minimum for the
            // folder rows, parent navigation and footer actions.
            self.path = Rect::new(screen.x + theme.margin, y, width - 2 * theme.margin, theme.px(24.));
            self.add = Button::control("Add this folder", ButtonKind::Primary);
            self.add.place(
                Rect::new(
                    screen.right() - theme.margin - theme.px(120.),
                    bottom - theme.px(48.),
                    theme.px(120.),
                    theme.px(38.),
                ),
                theme,
            );
            self.add.place_with_hit(
                self.add.rect(),
                Rect::new(self.add.rect().x, bottom - theme.px(54.), theme.px(120.), theme.px(44.)),
            );
            self.note = Rect::new(self.path.x, bottom - theme.px(94.), self.path.w, theme.px(34.));
            let mut end = bottom - theme.px(60.);
            let (eligible, reason) = self.target.check(&self.current);
            if (!eligible || self.error.is_some()) && reason != PARENT_OVERLAP {
                end = self.note.y;
            }
            let need_pager = self.entries.len() as i32 * theme.px(44.) > end - self.path.bottom();
            let pager = Rect::new(
                self.path.x,
                end - if need_pager { theme.px(44.) } else { 0 },
                self.path.w,
                if need_pager { theme.px(44.) } else { 0 },
            );
            self.pager.place(pager, theme);
            self.list_rect = Rect::new(screen.x, self.path.bottom(), width, (pager.y - self.path.bottom()).max(0));
        }
        let mut rows = Vec::new();
        if self.up && self.reference.is_none() {
            let parent = self.current.parent().unwrap_or(&self.root);
            rows.push(Row::new(format!("Up to {}", display_folder(parent))));
        }
        rows.extend(self.entries.iter().map(|p| {
            let mut row = Row::new(p.file_name().unwrap_or_default().to_string_lossy());
            if self.reference.is_some() {
                row.icon = Some(crate::gfx::Icon::Folder);
            } else {
                row = row.chevron();
            }
            row
        }));
        self.list = List::new(rows);
        let row_h = if self.reference.is_some() {
            let capacity = (self.list_rect.h / t.row).max(1);
            (self.list_rect.h / capacity).max(t.row)
        } else {
            t.row
        };
        self.list.place(self.list_rect, row_h, t.margin);
        let pages = self.list.paging().pages();
        self.pager.set(0, pages);
        self.collection.reconfigure(
            0x623B,
            self.collection.displayed as u64 + 1,
            self.list.paging().per_page,
            crate::ui::widgets::pager::collection::Bounds::Known(pages),
        );
        self.recheck();
    }
}

impl FolderPicker {
    /// The button and note for the folder on screen.
    fn recheck(&mut self) {
        (self.add.enabled, self.note_text) = self.target.check(&self.current);
        self.add.enabled &= self.error.is_none();
        self.add.label = self.target.action(&self.current).to_owned();
    }
}

impl FolderPicker {
    fn commit(&mut self, path: &Path, cx: &mut EventCx) -> Action {
        match self.target.add(path) {
            Ok(toast) => {
                cx.receipt(toast, None);
                Action::Pop
            }
            Err(error) => {
                cx.contextual_toast(error, None);
                self.recheck();
                Action::None
            }
        }
    }
}

impl Screen for FolderPicker {
    fn notice_context(&self) -> u64 {
        crate::ui::widgets::toast::context((&self.current, self.confirmation.is_some(), &self.error))
    }

    fn draw(&mut self, cx: &mut DrawCx) {
        let reference = self.reference.clone();
        let t = reference.as_ref().unwrap_or(cx.theme);
        let mut hints = Vec::new();
        let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, t, &mut hints);
        let cx = &mut local;
        self.top.draw(cx);
        if self.reference.is_some() {
            self.reference_back.draw(cx);
            cx.hline(
                self.top.rect().bottom(),
                self.screen.x,
                self.screen.right(),
                t.hairline,
                crate::ui::theme::DIVIDER,
            );
            if self.up {
                self.up_button.draw(cx);
            }
        }
        cx.line(
            &if self.reference.is_some() { self.current.display().to_string() } else { display_folder(&self.current) },
            if self.reference.is_some() {
                t.body.size(t.px_f32(12.)).weight(crate::gfx::Weight::SemiBold)
            } else {
                t.body
            },
            self.path,
            HAlign::Left,
        );
        if self.reference.is_some() {
            cx.hline(
                self.path.bottom() - t.hairline,
                self.screen.x,
                self.screen.right(),
                t.hairline,
                crate::ui::theme::DIVIDER,
            );
        }
        if let Some(error) = &self.error {
            let rect = Rect::new(self.path.x, self.list_rect.y + t.row, self.path.w, t.row);
            cx.line(error, t.body.gray(INK2), rect, HAlign::Left);
        } else if self.entries.is_empty() {
            let rect = Rect::new(self.path.x, self.list_rect.y + if self.up { t.row } else { 0 }, self.path.w, t.row);
            cx.line("No subfolders", t.body.gray(INK2), rect, HAlign::Left);
        }
        self.list.draw(cx);
        if self.reference.is_some() {
            self.pagination.place(
                crate::ui::widgets::pager::universal::Placement {
                    owner: self.pager.rect(),
                    parent: self.list_rect,
                    screen: self.screen,
                    centered: false,
                },
                &self.collection,
                t,
                cx.text,
            );
            self.pagination.draw(cx, &self.collection);
        } else {
            self.pager.draw(cx);
        }
        if self.reference.is_none() || (!self.add.enabled && self.note_text != PARENT_OVERLAP) {
            cx.paragraph(&self.note_text, t.small.gray(INK2), self.note, HAlign::Left);
        }
        if self.reference.is_some() {
            cx.hline(
                self.screen.bottom() - t.px(60.),
                self.screen.x,
                self.screen.right(),
                t.hairline,
                crate::ui::theme::DIVIDER,
            );
        }
        self.add.draw(cx);
        if let Some(confirm) = &mut self.confirmation {
            confirm.draw_reference(cx);
        }
    }

    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        let rect = |r: Rect| [r.x, r.y, r.w, r.h];
        serde_json::json!({"screen":"FolderPicker","path":self.current,"up":self.up,"up_label":self.up_button.label,"up_rect":rect(self.up_button.rect()),"path_rect":rect(self.path),"eligible":self.add.enabled,"note":self.note_text,"note_visible":self.reference.is_none()||(!self.add.enabled&&self.note_text!=PARENT_OVERLAP),"capacity":self.list.paging().per_page,"rows":self.list.visible().map(|(_,r)|rect(r)).collect::<Vec<_>>(),"footer":rect(self.pager.rect()),"pages":self.list.paging().pages(),"add":rect(self.add.rect()),"list":rect(self.list_rect),"page":self.list.page+1,"entries":self.entries,"confirmation":self.confirmation.as_ref().map(|c|serde_json::json!({"path":c.target.0,"confirm":rect(c.delete.rect()),"cancel":rect(c.cancel.rect())}))})
    }
    fn on_text_input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) -> bool {
        if let Some(v) = &mut self.confirmation {
            if v.input(input, cx) {
                self.confirmation = None;
                cx.redraw();
            }
            return true;
        }

        if self.reference.is_none() || !self.collection.expanded {
            return false;
        }
        if let Some(intent) = self.pagination.input(input, &self.collection) {
            match intent {
                crate::ui::widgets::pager::universal::Intent::Navigate(n) => {
                    if let Some(ticket) = self.collection.navigate(n) {
                        self.collection.accept(ticket);
                        self.list.page = self.collection.displayed - 1;
                        self.pager.set(self.list.page, self.list.paging().pages());
                    }
                }
                crate::ui::widgets::pager::universal::Intent::Collapse => self.collection.collapse(),
                crate::ui::widgets::pager::universal::Intent::Invalid(error) => cx.contextual_toast(error, None),
                _ => {}
            }
        }
        cx.redraw();
        true
    }
    fn deadline(&self) -> Option<std::time::Instant> {
        self.confirmation.as_ref().and_then(|v| v.deadline())
    }
    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if let Some(v) = &mut self.confirmation {
            v.tick(cx);
        }
        Action::None
    }
    fn on_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) -> Action {
        if let Some(v) = &mut self.confirmation {
            v.key(key, cx);
            return Action::None;
        }

        if let Some(page) = self.pager.on_key(key) {
            if self.reference.is_some()
                && let Some(ticket) =
                    self.collection.navigate(crate::ui::widgets::pager::collection::Navigation::Page(page + 1))
            {
                self.collection.accept(ticket);
            }
            self.list.page = page;
            cx.redraw();
        }
        Action::None
    }

    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        cx.redraw();
        if let Some(confirm) = &mut self.confirmation {
            if let Some(accepted) = confirm.reference_gesture(&g, cx, crate::store::PaginationSwipe::Both) {
                let confirm = self.confirmation.take().unwrap();
                if accepted {
                    if let Err(e) = confirm.target.1.validate() {
                        cx.contextual_toast(format!("Cannot replace: {e:#}"), None);
                    } else {
                        return self.commit(&confirm.target.0, cx);
                    }
                }
            }
            return Action::None;
        }
        if (self.reference.is_some() && self.reference_back.on_gesture(&g)) || self.top.on_gesture(&g) {
            return Action::Pop;
        }
        if let Some(theme) = self.reference.clone() {
            if self.up && self.up_button.on_gesture(&g) {
                let parent = self.current.parent().unwrap_or(&self.root).to_owned();
                self.open(parent, &theme);
                return Action::None;
            }
            let screen = self.screen;
            let intent = self.pagination.on_gesture(&g, &self.collection, screen, &theme);
            match intent {
                Some(crate::ui::widgets::pager::universal::Intent::Open) => {
                    self.collection.open();
                    return Action::None;
                }
                Some(crate::ui::widgets::pager::universal::Intent::Collapse) => {
                    self.collection.collapse();
                    return Action::None;
                }
                Some(crate::ui::widgets::pager::universal::Intent::Consumed) => return Action::None,
                _ => {}
            }
            let navigation = if let Some(crate::ui::widgets::pager::universal::Intent::Navigate(n)) = intent {
                Some(n)
            } else {
                match self.gesture.on_gesture(
                    &g,
                    self.collection.gesture_owner(self.list_rect),
                    crate::store::PaginationSwipe::Both,
                ) {
                    crate::ui::widgets::pager::gesture::Outcome::Navigate(s) => Some(s.into()),
                    _ => None,
                }
            };
            if let Some(n) = navigation {
                if let Some(ticket) = self.collection.navigate(n) {
                    self.collection.accept(ticket);
                    self.list.page = self.collection.displayed - 1;
                    self.pager.set(self.list.page, self.list.paging().pages());
                }
                return Action::None;
            }
        }
        if self.reference.is_none()
            && let Gesture::Swipe { dir, from, .. } = g
            && self.list_rect.contains(from)
            && let Some(page) = self.pager.on_swipe(dir)
        {
            self.list.page = page;
            return Action::None;
        }
        if self.reference.is_none()
            && let Some(PagerEvent::Changed(page)) = self.pager.on_gesture(&g)
        {
            self.list.page = page;
            return Action::None;
        }
        if let Some(ListEvent::Tapped(i)) = self.list.on_gesture(&g) {
            let next = match (self.up && self.reference.is_none(), i) {
                (true, 0) => self.current.parent().map_or_else(|| self.root.clone(), Path::to_path_buf),
                (up, i) => self.entries[i - usize::from(up)].clone(),
            };
            self.open(next, cx.theme);
            return Action::None;
        }
        if self.add.on_gesture(&g) {
            if let Some(message) = self.target.confirmation(&self.current) {
                match crate::library::files::Identity::read(&self.current) {
                    Ok(identity) => {
                        self.confirmation = Some(ConfirmDelete::new(
                            cx.theme,
                            cx.screen,
                            (self.current.clone(), identity),
                            "Replace watched folder",
                            message,
                        ))
                    }
                    Err(e) => cx.contextual_toast(format!("Cannot replace: {e:#}"), None),
                }
            } else {
                return self.commit(&self.current.clone(), cx);
            }
        }
        Action::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_qa_folder_capacity_uses_suppressed_note_space_with_fixed_footer() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?.join("storage");
        std::fs::create_dir(&root)?;
        let documents = root.join("documents");
        std::fs::create_dir(&documents)?;
        for i in 0..25 {
            std::fs::create_dir(root.join(format!("Folder {i:02}")))?;
        }
        let store = Store::at(root.join("state"));
        store.save_library_folders(vec![documents])?;
        for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
            let base = Theme::for_dpi(300);
            let mut picker = FolderPicker::at(
                &base,
                screen,
                Box::new(LibraryFolders { store: store.clone(), folders: store.library_folders() }),
                root.clone(),
                root.clone(),
            );
            let t = picker.reference.clone().unwrap();
            assert_eq!(picker.note_text, PARENT_OVERLAP);
            assert!(!picker.add.enabled);
            assert_eq!(picker.pager.rect().bottom(), screen.bottom() - t.px(60.));
            let capacity = picker.list.paging().per_page;
            assert!(capacity == if screen.w < screen.h { 7 } else { 4 });
            assert!(picker.list_rect.h >= capacity as i32 * t.px(44.));
            let short = root.join("Folder 00");
            picker.open(short, &t);
            assert_eq!(picker.list.paging().pages(), 1);
            assert!(picker.entries.is_empty());
            assert!(picker.up_button.hit_rect().h >= t.px(44.));
            assert!(picker.add.enabled);
        }
        Ok(())
    }

    #[test]
    fn folder_browser_arrows_parent_targets_and_page_ownership_fit_both_orientations() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let parent = root.join("Books");
        for i in 0..30 {
            std::fs::create_dir_all(parent.join(format!("Folder {i:02}")))?;
        }
        let store = Store::at(root.join("state"));
        store.save_library_folders(vec![parent.clone()])?;
        let t = Theme::for_dpi(300);
        for (w, h) in [(1236, 1648), (1648, 1236)] {
            let screen = Rect::new(0, 0, w, h);
            let mut picker = FolderPicker::at(
                &t,
                screen,
                Box::new(LibraryFolders { store: store.clone(), folders: store.library_folders() }),
                root.clone(),
                parent.clone(),
            );
            let mut canvas = crate::gfx::Canvas::new(w as u32, h as u32);
            let mut text = crate::gfx::TextRenderer::new();
            let mut icons = crate::gfx::IconRenderer::default();
            picker.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]));
            let theme = picker.reference.clone().unwrap();
            assert_eq!(picker.up_button.kind, ButtonKind::Secondary);
            assert!(picker.up_button.rect().h >= theme.px(44.));
            assert!(picker.pager.rect().bottom() <= picker.note.y);
            let geo = picker.pagination.geometry;
            assert!(!geo.previous.is_empty() && !geo.next.is_empty());
            assert!(geo.previous.h >= theme.px(44.));
            let before = picker.collection.displayed;
            let mut toast = None;
            let mut forced = vec![];
            let mut redraw = false;
            let mut swipe = None;
            let mut cx = EventCx {
                theme: &t,
                screen,
                now: std::time::Instant::now(),
                battery: None,
                dark: false,
                toast: &mut toast,
                forced: &mut forced,
                needs_redraw: &mut redraw,
                swipe: &mut swipe,
            };
            for target in [geo.previous, geo.next] {
                picker.on_gesture(Gesture::Down(target.center()), &mut cx);
                picker.on_gesture(Gesture::Tap(target.center()), &mut cx);
                if target == geo.previous {
                    assert_eq!(picker.collection.displayed, before, "disabled previous consumes without navigating");
                }
            }
            assert_eq!(picker.collection.displayed, 2);
            picker.on_key(crate::platform::KeyAction::PagePrev, &mut cx);
            assert_eq!(picker.collection.displayed, 1);
            assert_eq!(picker.list.page, 0);
            if let Ok(out) = std::env::var("VERSO_BATCH1_CAPTURE") {
                std::fs::create_dir_all(&out)?;
                crate::gfx::save_gray_png(
                    &Path::new(&out).join(format!("folder-browser-{w}x{h}.png")),
                    w as u32,
                    h as u32,
                    canvas.raw(),
                )?;
            }
        }
        Ok(())
    }

    #[test]
    fn folders_display_relative_to_storage_or_home() {
        let kindle = Some((Path::new("/mnt/us"), "Kindle storage"));
        assert_eq!(display_relative(Path::new("/mnt/us/documents/Tolkien"), kindle), "documents/Tolkien");
        assert_eq!(display_relative(Path::new("/mnt/us"), kindle), "Kindle storage");
        assert_eq!(display_relative(Path::new("/mnt/usb/books"), kindle), "/mnt/usb/books");
        let home = Some((Path::new("/home/reader"), "~"));
        assert_eq!(display_relative(Path::new("/home/reader/Books"), home), "~/Books");
        assert_eq!(display_relative(Path::new("/srv/books"), None), "/srv/books");
    }

    #[test]
    fn browsing_stays_inside_the_root_and_adds_or_narrows_folders() -> anyhow::Result<()> {
        let root = std::env::temp_dir().join(format!("verso-folders-{}", std::process::id()));
        for dir in ["documents/Tolkien", "books/b", "books/A", ".hidden"] {
            std::fs::create_dir_all(root.join(dir))?;
        }
        std::fs::write(root.join("file.epub"), b"")?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("books"), root.join("documents/linked"))?;
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1272, 1696);
        let store = Store::at(root.join(".data"));
        let folders = vec![root.join("documents")];
        store.save_library_folders(folders.clone())?;
        let target = LibraryFolders { store: store.clone(), folders: folders.clone() };
        let library = LibraryFolders { store, folders };
        let mut picker = FolderPicker::at(&t, screen, Box::new(target), root.clone(), PathBuf::from("/elsewhere"));
        assert_eq!(picker.current, root, "a start outside the root falls back to it");
        assert!(!picker.up);
        let names: Vec<_> = picker.list.rows.iter().map(|r| r.label.clone()).collect();
        assert_eq!(names, ["books", "documents"], "sorted, folders only, no hidden ones");
        assert!(!picker.add.enabled, "Add cannot silently absorb watched children");
        picker.open(root.join("documents"), &t);
        let doc_names: Vec<_> = picker.list.rows.iter().map(|r| r.label.clone()).collect();
        assert_eq!(doc_names.len(), 1, "Tolkien only; Up has its own full target: {doc_names:?}");
        assert_eq!(doc_names[0], "Tolkien");
        picker.open(root.join("documents"), &t);
        assert!(!picker.add.enabled, "a library folder");
        picker.open(root.join("documents/Tolkien"), &t);
        assert!(picker.add.enabled && picker.add.label == "Replace…", "inside a library folder");
        assert!(
            matches!(library.change(&picker.current), Some(Change::Narrow { folders, .. }) if folders == [root.join("documents/Tolkien")])
        );
        picker.open(root.join("books"), &t);
        let names: Vec<_> = picker.list.rows.iter().map(|r| r.label.clone()).collect();
        assert_eq!(names, ["A", "b"]);
        assert!(
            matches!(library.change(&picker.current), Some(Change::Add(f)) if f == [root.join("documents"), root.join("books")])
        );
        picker.open(root.join("missing"), &t);
        assert!(picker.error.is_some() && picker.entries.is_empty());
        let mut toast = None;
        let mut redraw = false;
        let action = picker.commit(
            &root.join("books"),
            &mut EventCx {
                theme: &t,
                screen,
                now: std::time::Instant::now(),
                battery: None,
                dark: false,
                toast: &mut toast,
                forced: &mut vec![],
                needs_redraw: &mut redraw,
                swipe: &mut None,
            },
        );
        assert!(matches!(action, Action::Pop));
        assert!(!toast.unwrap().contextual, "confirmed FolderPicker result deliberately survives Pop");
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn confirmed_root_narrowing_is_atomic_stale_safe_and_preserves_files_and_data() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = std::fs::canonicalize(temp.path())?;
        let parent = root.join("Books");
        let child = parent.join("Fiction");
        let other = root.join("Other");
        std::fs::create_dir_all(&child)?;
        std::fs::create_dir(&other)?;
        std::fs::write(parent.join("outside.epub"), b"physical sentinel")?;
        let store = Store::at(root.join("state"));
        store.save_library_folders(vec![parent.clone(), other.clone()])?;
        store.save_book("saved-id", &crate::store::BookState { progress: 6700, ..Default::default() })?;
        let mut target = LibraryFolders { store: store.clone(), folders: store.library_folders() };
        assert!(!target.check(&root).0);
        assert!(!target.check(&parent).0);
        assert!(target.check(&child).0);
        let confirmation = target.confirmation(&child).unwrap();
        assert!(
            confirmation.contains(&parent.display().to_string()) && confirmation.contains(&child.display().to_string())
        );
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1236, 1648));
        let mut picker = FolderPicker::at(
            &t,
            screen,
            Box::new(LibraryFolders { store: store.clone(), folders: target.folders.clone() }),
            root.clone(),
            child.clone(),
        );
        let mut toast = None;
        let mut forced = Vec::new();
        let mut redraw = false;
        let mut swipe = None;
        let cx = &mut EventCx {
            theme: &t,
            screen,
            now: std::time::Instant::now(),
            toast: &mut toast,
            forced: &mut forced,
            needs_redraw: &mut redraw,
            swipe: &mut swipe,
            battery: None,
            dark: false,
        };
        {
            let p = picker.add.rect().center();
            picker.on_gesture(Gesture::Down(p), cx);
            picker.on_gesture(Gesture::Tap(p), cx);
            assert!(picker.confirmation.is_some());
            assert_eq!(store.library_folders(), [parent.clone(), other.clone()]);
            let p = picker.confirmation.as_ref().unwrap().cancel.rect().center();
            picker.on_gesture(Gesture::Down(p), cx);
            picker.on_gesture(Gesture::Tap(p), cx);
            assert_eq!(store.library_folders(), [parent.clone(), other.clone()]);
        }
        // A watch-list revision invalidates the old confirmation's target.
        store.save_library_folders(vec![parent.clone()])?;
        assert!(target.add(&child).is_err());
        target.folders = store.library_folders();
        target.add(&child).map_err(anyhow::Error::msg)?;
        assert_eq!(store.library_folders().as_slice(), std::slice::from_ref(&child));
        assert!(parent.join("outside.epub").exists());
        assert_eq!(store.book("saved-id").progress, 6700);
        // Failure to persist keeps the old list and all physical data.
        std::fs::rename(store.root().join("settings.json"), store.root().join("settings.saved"))?;
        std::fs::create_dir(store.root().join("settings.json"))?;
        assert!(store.save_library_folders_checked(std::slice::from_ref(&child), vec![other]).is_err());
        assert_eq!(store.library_folders(), [child]);
        assert!(parent.join("outside.epub").exists());
        Ok(())
    }
}
