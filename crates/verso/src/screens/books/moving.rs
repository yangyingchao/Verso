//! Frozen cut selection and an ordered paste, suspended only for name clashes.
//! The scoped clash prompt measures its description; heading, toggle and footer
//! retain their reference spacing and 44 px controls in either orientation.
use super::*;
use crate::ui::widgets::Toggle;
use files::{ClashChoice, MoveItem, MoveOutcome};
use std::path::Path;

pub(super) struct Carry {
    items: Vec<MoveItem>,
    targets: Vec<Target>,
    identities: Vec<files::Identity>,
    roots: Vec<PathBuf>,
    destination: Option<(PathBuf, Option<Result<files::Identity, String>>)>,
    paste: Option<Paste>,
}
#[cfg(test)]
impl Carry {
    /// Rendering-only fixture. Filesystem workflows use the disposable native
    /// fixtures below and never use this unexecutable carry.
    pub(super) fn presentation(roots: Vec<PathBuf>) -> Self {
        Self { items: Vec::new(), targets: Vec::new(), identities: Vec::new(), roots, destination: None, paste: None }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CarryResume {
    items: Vec<MoveItem>,
    targets: Vec<Target>,
    identities: Vec<files::Identity>,
    roots: Vec<PathBuf>,
}
impl Carry {
    pub(super) fn resume(&self) -> CarryResume {
        CarryResume {
            items: self.items.clone(),
            targets: self.targets.clone(),
            identities: self.identities.clone(),
            roots: self.roots.clone(),
        }
    }
    pub(super) fn restore(resume: &CarryResume) -> Self {
        Self {
            items: resume.items.clone(),
            targets: resume.targets.clone(),
            identities: resume.identities.clone(),
            roots: resume.roots.clone(),
            destination: None,
            paste: None,
        }
    }
}
struct Paste {
    destination: PathBuf,
    identity: files::Identity,
    next: usize,
    waiting: bool,
    cancelled: bool,
    moved: usize,
    skipped: usize,
    choice: Option<ClashChoice>,
    changes: Vec<PathChange>,
    /// Moves `persist_paste` already handed to the library worker, with their
    /// revisions: `finish_paste` applies them to this view.
    sent: Vec<(u64, PathChange)>,
}
#[derive(Debug, PartialEq, Eq)]
pub(super) enum PasteEnd {
    Done,
    /// The clash sheet was closed: the remaining items stay where they are.
    Cancelled,
    Failed(String),
    SaveFailed(String),
}
pub(super) struct ClashSheet {
    sheet: Sheet,
    message: String,
    text: Rect,
    footer: i32,
    all: Toggle,
    all_label: Rect,
    skip: Button,
    keep: Button,
}
impl ClashSheet {
    fn new(t: &Theme, screen: Rect, item: &MoveItem, destination: &Path) -> Self {
        let t = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let landscape = screen.w > screen.h;
        let width = if landscape { t.px(288.) } else { screen.w };
        let message = match item {
            MoveItem::Book(path) => format!("“{}” or its KOReader data already exists here.", collections::name(path)),
            MoveItem::Folder(path) if path.file_name().is_some_and(|n| !destination.join(n).is_dir()) => {
                format!("“{}” already exists here.", collections::name(path))
            }
            MoveItem::Folder(path) => format!("A folder named “{}” already exists here.", collections::name(path)),
        };
        let style = t.text(crate::ui::theme::TypeRole::Body).size(t.px_f32(12.));
        let text_h =
            crate::gfx::TextRenderer::new().measure(&message, style, Some((width - 2 * t.px(16.)) as f32)).1.ceil()
                as i32;
        // Size from the actual wrapped description; no reserved blank body or
        // full-height landscape allocation. The footer owns its divider/gaps.
        let height = t.px(15.)
            + t.px(24.)
            + t.px(9.)
            + text_h
            + t.px(9.)
            + t.px(44.)
            + t.hairline
            + t.px(9.)
            + t.px(44.)
            + t.px(10.);
        let rect = Rect::new(screen.right() - width, screen.bottom() - height, width, height);
        let sheet = Sheet::contextual(rect, screen, true).unwrap();
        let c = rect.inset_xy(t.px(16.), 0);
        let text = Rect::new(c.x, rect.y + t.px(48.), c.w, text_h);
        let all_label = Rect::new(c.x, text.bottom() + t.px(9.), c.w - t.px(52.), t.px(44.));
        let mut all = Toggle::new(false);
        all.place(c.right(), all_label.center().y, &t);
        let footer = all_label.bottom();
        let y = footer + t.hairline + t.px(9.);
        let w = t.px(84.);
        let mut keep = Button::control("Keep both", ButtonKind::Primary);
        keep.content_padding(t.px(8.));
        keep.place(Rect::new(c.right() - w, y, w, t.px(44.)), &t);
        let mut skip = Button::control("Skip", ButtonKind::Secondary);
        skip.place(Rect::new(keep.rect().x - t.px(8.) - t.px(54.), y, t.px(54.), t.px(44.)), &t);
        Self { sheet, message, text, footer, all, all_label, skip, keep }
    }
    pub(super) fn draw(&self, cx: &mut DrawCx) {
        self.sheet.draw(cx);
        let title = Rect { y: self.sheet.rect().y + cx.theme.px(15.), h: cx.theme.px(24.), ..self.text };
        cx.line("Name already exists", cx.theme.text(crate::ui::theme::TypeRole::ScreenTitle), title, HAlign::Left);
        cx.paragraph(
            &self.message,
            cx.theme.text(crate::ui::theme::TypeRole::Body).size(cx.theme.px_f32(12.)),
            self.text,
            HAlign::Left,
        );
        cx.line("Apply to all conflicts", cx.theme.body, self.all_label, HAlign::Left);
        self.all.draw(cx);
        cx.hline(
            self.footer,
            self.sheet.rect().x,
            self.sheet.rect().right(),
            cx.theme.hairline,
            crate::ui::theme::DIVIDER,
        );
        self.skip.draw(cx);
        self.keep.draw(cx);
    }
    #[cfg(feature = "desktop")]
    pub(super) fn capture(&self) -> serde_json::Value {
        let rect = |r: Rect| [r.x, r.y, r.w, r.h];
        serde_json::json!({"panel":rect(self.sheet.rect()),"message":self.message,"text":rect(self.text),"footer":self.footer,"apply_all":self.all.on,"all":rect(self.all.rect()),"skip":rect(self.skip.rect()),"keep":rect(self.keep.rect())})
    }
    pub(super) fn visual_state(&self) -> [bool; 4] {
        [self.sheet.is_pressed(), self.all.on, self.skip.is_pressed(), self.keep.is_pressed()]
    }
    pub(super) fn on_gesture(&mut self, g: &Gesture) -> Option<Option<(ClashChoice, bool)>> {
        if self.sheet.on_gesture(g) {
            return Some(None);
        }
        self.all.on_gesture(g);
        if self.skip.on_gesture(g) {
            return Some(Some((ClashChoice::Skip, self.all.on)));
        }
        if self.keep.on_gesture(g) {
            return Some(Some((ClashChoice::KeepBoth, self.all.on)));
        }
        None
    }
}
impl Books {
    /// Saves the moves a paste waiting on a clash has done so far (they're
    /// renamed on disk already) before sleep, quit or a relayout, which may
    /// never return to it. The paste goes on; emptied source folders wait for
    /// `finish_paste` or the next scan.
    pub(super) fn persist_paste(&mut self) {
        if let Some(paste) = self.carry.as_mut().and_then(|c| c.paste.as_mut())
            && !paste.changes.is_empty()
        {
            let sent = self.library.change_paths(std::mem::take(&mut paste.changes));
            paste.sent.extend(sent);
        }
    }
    pub(super) fn carrying(&self) -> bool {
        self.carry.is_some()
    }
    pub(super) fn start_move(&mut self, targets: Vec<Target>, cx: &mut EventCx) {
        if targets.is_empty() || targets.iter().any(|t| matches!(t, Target::Folder(p) if self.folder_protected(p))) {
            return;
        }
        let targets = files::unique_items(
            targets,
            |t| match t {
                Target::Folder(p) => p.clone(),
                Target::Book(id) => self.book(id).map_or(PathBuf::new(), |b| b.path.clone()),
                Target::Group(..) => PathBuf::new(),
            },
            |t| matches!(t, Target::Folder(_)),
        );
        let items: Vec<_> = targets
            .iter()
            .filter_map(|target| match target {
                Target::Book(id) => self.book(id).map(|b| MoveItem::Book(b.path.clone())),
                Target::Folder(p) => Some(MoveItem::Folder(p.clone())),
                Target::Group(..) => None,
            })
            .collect();
        if items.len() != targets.len() {
            cx.contextual_toast("The selection has changed", None);
            return;
        }
        let roots = self.store.library_folders();
        let identities = items
            .iter()
            .map(|item| {
                files::watched_path(item.path(), &roots, true)?;
                files::Identity::read(item.path())
            })
            .collect::<anyhow::Result<Vec<_>>>();
        let identities = match identities {
            Ok(ids) => ids,
            Err(e) => {
                cx.contextual_toast(format!("Cannot move: {e:#}"), None);
                return;
            }
        };
        // Snapshot paths before switching away from search.
        self.start_selection(targets[0].clone(), cx);
        let Some(selection) = &mut self.selection else { return };
        selection.items = targets.iter().cloned().collect();
        selection.carrying = true;
        self.carry = Some(Carry { items, targets, identities, roots, destination: None, paste: None });
        if let Some(search) = self.search.take() {
            self.search_cache = search.cache;
        }
        self.search_action.icon = Icon::Search;
        self.home_active = false;
        self.prepare_browsing();
        // A paste goes into a folder: from Search over a view of groups, Folders.
        self.navigation.browse = crate::library::groups::Browse::Folders;
        self.navigation.folder = self.collections.restore_for(self.navigation.folder.as_deref(), &self.roots);
        self.pager.page = self.navigation.page();
        self.refresh(cx.theme);
        self.save_navigation();
        self.probe_destination();
        cx.refresh(self.screen, RefreshMode::Clean);
    }
    /// The existing Library queue probes destinations off the UI thread. Late
    /// replies for a folder that is no longer displayed cannot enable Paste.
    pub(super) fn probe_destination(&mut self) {
        let Some(carry) = &mut self.carry else { return };
        let Some(path) = self.navigation.folder.clone() else { return };
        if carry.destination.as_ref().is_some_and(|(p, _)| *p == path) {
            return;
        }
        carry.destination = Some((path.clone(), None));
        let roots = carry.roots.clone();
        self.request_delete(DeleteOperation::Destination { path, roots });
    }
    pub(super) fn apply_destination(
        &mut self,
        path: PathBuf,
        result: anyhow::Result<files::Identity>,
        cx: &mut EventCx,
    ) {
        if let Some(carry) = &mut self.carry
            && carry.destination.as_ref().is_some_and(|(p, _)| *p == path)
        {
            carry.destination = Some((path, Some(result.map_err(|e| format!("{e:#}")))));
            cx.redraw();
        }
    }
    pub(super) fn carry_processing(&self) -> Option<&'static str> {
        let paste = self.carry.as_ref()?.paste.as_ref()?;
        paste.waiting.then_some(if paste.cancelled { "Finishing the current move…" } else { "Moving…" })
    }
    pub(super) fn paste_reason(&self) -> Option<&'static str> {
        let carry = self.carry.as_ref()?;
        let Some(dest) = &self.navigation.folder else {
            return Some("Choose a destination folder");
        };
        if carry.items.iter().any(|item| item.path().parent() == Some(dest.as_path())) {
            return Some("Choose a different folder");
        }
        if carry.items.iter().any(|item| matches!(item, MoveItem::Folder(p) if dest.starts_with(p))) {
            return Some("Cannot paste inside a moving folder");
        }
        if self.store.library_folders() != carry.roots {
            return Some("Library roots changed; cancel and select again");
        }
        match &carry.destination {
            Some((path, Some(Ok(_)))) if path == dest => {}
            Some((path, Some(Err(_)))) if path == dest => {
                return Some("Destination is unavailable or outside Library roots");
            }
            _ => return Some("Checking destination…"),
        }
        None
    }
    pub(super) fn start_paste(&mut self, cx: &mut EventCx) {
        if self.pasting() || !self.carrying() || self.paste_reason().is_some() {
            return;
        }
        let destination = self.navigation.folder.clone().unwrap();
        let Some((_, Some(Ok(identity)))) = self.carry.as_ref().and_then(|c| c.destination.as_ref()) else { return };
        let identity = identity.clone();
        // Prevent a scan between a rename and its index edit, including while
        // the user is deciding a clash. Publications stay pending until done.
        self.library.pause(true);
        self.carry.as_mut().unwrap().paste = Some(Paste {
            destination,
            identity,
            next: 0,
            waiting: false,
            cancelled: false,
            moved: 0,
            skipped: 0,
            choice: None,
            changes: Vec::new(),
            sent: Vec::new(),
        });
        self.continue_paste(None, cx);
    }
    pub(super) fn continue_paste(&mut self, answer: Option<(ClashChoice, bool)>, cx: &mut EventCx) {
        let Some(carry) = &mut self.carry else { return };
        let Some(paste) = &mut carry.paste else { return };
        if let Some((choice, true)) = answer {
            paste.choice = Some(choice);
        }
        if paste.waiting {
            return;
        }
        let choice = answer.map(|(choice, _)| choice).or(paste.choice);
        let Some(item) = carry.items.get(paste.next) else {
            self.finish_paste(PasteEnd::Done, cx);
            return;
        };
        let request = DeleteOperation::Move {
            item: item.clone(),
            destination: paste.destination.clone(),
            source: carry.identities[paste.next].clone(),
            destination_identity: paste.identity.clone(),
            roots: carry.roots.clone(),
            choice,
        };
        paste.waiting = true;
        self.overlay = None;
        self.request_delete(request);
        cx.redraw();
    }
    pub(super) fn apply_move(
        &mut self,
        result: anyhow::Result<MoveOutcome>,
        changes: Vec<(u64, PathChange)>,
        save_error: Option<String>,
        cx: &mut EventCx,
    ) {
        let Some(carry) = &mut self.carry else { return };
        let Some(paste) = &mut carry.paste else { return };
        paste.waiting = false;
        paste.sent.extend(changes);
        match result {
            Ok(MoveOutcome::Clash) => {
                self.overlay = Some(Overlay::Clash(ClashSheet::new(
                    cx.theme,
                    self.screen,
                    &carry.items[paste.next],
                    &paste.destination,
                )));
                cx.redraw();
                return;
            }
            Ok(MoveOutcome::Skipped) => paste.skipped += 1,
            Ok(MoveOutcome::Moved(_)) => paste.moved += 1,
            Err(e) => {
                if e.downcast_ref::<files::IncompleteMove>().is_some() {
                    paste.moved += 1;
                    paste.next += 1;
                }
                let path = carry
                    .items
                    .get(paste.next)
                    .or_else(|| carry.items.last())
                    .map(|i| i.path().display().to_string())
                    .unwrap_or_default();
                let error = format!("{path}: {e:#}");
                self.finish_paste(PasteEnd::Failed(error), cx);
                return;
            }
        }
        paste.next += 1;
        if let Some(error) = save_error {
            self.finish_paste(PasteEnd::SaveFailed(error), cx);
        } else if paste.cancelled {
            self.finish_paste(PasteEnd::Cancelled, cx);
        } else {
            self.continue_paste(None, cx);
        }
    }
    /// A paste is underway, possibly waiting on a clash answer.
    pub(super) fn cancel_after_move(&mut self) {
        if let Some(paste) = self.carry.as_mut().and_then(|c| c.paste.as_mut()) {
            paste.cancelled = true;
        }
    }
    pub(super) fn mutation_waiting(&self) -> bool {
        self.carry.as_ref().and_then(|c| c.paste.as_ref()).is_some_and(|p| p.waiting)
    }
    pub(super) fn pasting(&self) -> bool {
        self.carry.as_ref().is_some_and(|c| c.paste.is_some())
    }
    /// The only way a paste ends: it saves the finished moves and resumes the
    /// library worker paused by `start_paste`.
    pub(super) fn finish_paste(&mut self, end: PasteEnd, cx: &mut EventCx) {
        self.overlay = None;
        let Some(carry) = self.carry.take() else { return };
        let Some(mut paste) = carry.paste else { return };
        self.selection = None;
        // Recheck source parents once the entire batch has finished.
        let parents: std::collections::BTreeSet<_> = carry.items.iter().filter_map(|i| i.path().parent()).collect();
        paste
            .changes
            .extend(parents.into_iter().filter(|p| files::is_empty(p)).map(|p| PathChange::AddEmpty(p.to_owned())));
        let mut changes = std::mem::take(&mut paste.sent);
        if !paste.changes.is_empty() {
            changes.extend(self.library.change_paths(std::mem::take(&mut paste.changes)));
        }
        if !changes.is_empty() {
            self.apply_changes(changes, cx);
        }
        self.library.pause(false);
        cx.refresh(self.screen, RefreshMode::Clean);
        let total = carry.items.len();
        let persistence_failed = matches!(end, PasteEnd::SaveFailed(_));
        if let PasteEnd::Failed(error) | PasteEnd::SaveFailed(error) = end {
            let failed = usize::from(!persistence_failed);
            let remaining = total - paste.next;
            let items: Vec<_> = carry.items.into_iter().skip(paste.next).collect();
            let identities = carry.identities.into_iter().skip(paste.next).collect();
            let targets: Vec<Target> = carry.targets.into_iter().skip(paste.next).collect();
            let t = self.library_theme(cx.theme);
            if let Some(item) = targets.first().cloned() {
                let mut selection = Selection::new(item);
                selection.items = targets.iter().cloned().collect();
                selection.carrying = true;
                selection.place(&t, self.screen, &self.browsing.main);
                self.selection = Some(selection);
                self.carry =
                    Some(Carry { items, targets, identities, roots: carry.roots, destination: None, paste: None });
            }

            // Also reconcile the very rare case where a sidecar error and its
            // rollback both failed. The error names the surviving book path.
            self.library.rescan();
            let continuation = if self.carry.is_some() {
                "Close this report, then Paste here to retry the remaining items or Cancel."
            } else if persistence_failed {
                "Close this report and Rescan Library to retry saving."
            } else {
                "No continuation is available. Review the reported surviving paths."
            };
            let report = format!(
                "Moved {} of {total} ({} skipped):\nFailed: {failed} · Remaining: {remaining}\n\n{error}\n\nCompleted moves stay in place. {continuation}",
                paste.moved, paste.skipped
            );
            self.overlay =
                Some(Overlay::Details(Details::from_text(cx.theme, self.screen, "Move incomplete", report).recovery()));
        } else if end == PasteEnd::Cancelled {
            cx.toast(
                format!(
                    "Moved {} · Skipped {} · Failed 0 · Remaining {}",
                    paste.moved,
                    paste.skipped,
                    total - paste.next
                ),
                None,
            );
        } else {
            cx.toast(format!("Moved {} · Skipped {} · Failed 0 · Remaining 0", paste.moved, paste.skipped), None);
        }
    }
}

/// The clash sheet with a long name, for `screens/fit_tests.rs`.
#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect, text: &mut crate::gfx::TextRenderer) -> Vec<crate::ui::fit::Parts> {
    let book = MoveItem::Book("/books/A rather long book title, with its subtitle too.epub".into());
    let clash = ClashSheet::new(t, screen, &book, Path::new("/books/Destination"));
    let t = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
    let needed = crate::ui::fit::text_h(
        text,
        &clash.message,
        t.text(crate::ui::theme::TypeRole::Body).size(t.px_f32(12.)),
        clash.text.w,
    );
    vec![
        crate::ui::fit::Parts::new(
            "ClashSheet",
            clash.sheet.rect(),
            [clash.all_label, clash.skip.rect(), clash.keep.rect()],
        )
        .reference(16., 16., 44.)
        .body(clash.text, needed),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::tests::{tap, wait_deleting, with_cx};
    use super::*;
    use crate::library::selection_tests::book;

    #[test]
    fn clash_wraps_content_without_blank_regions_or_toggle_layout_shifts() {
        let theme = Theme::for_dpi(300);
        let mut text = crate::gfx::TextRenderer::new();
        for (w, h) in [(360, 480), (480, 360), (1236, 1648), (1648, 1236)] {
            let screen = Rect::new(0, 0, w, h);
            let t = theme.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
            let short = ClashSheet::new(&theme, screen, &MoveItem::Book("A.epub".into()), Path::new("/missing"));
            let long_name = format!("{}.epub", "Wide title words ".repeat(15));
            let mut long = ClashSheet::new(&theme, screen, &MoveItem::Book(long_name.into()), Path::new("/missing"));
            assert!(long.sheet.rect().h > short.sheet.rect().h);
            for sheet in [&short, &long] {
                assert!(screen.contains_rect(&sheet.sheet.rect()));
                assert!(
                    text.measure(
                        &sheet.message,
                        t.text(crate::ui::theme::TypeRole::Body).size(t.px_f32(12.)),
                        Some(sheet.text.w as f32)
                    )
                    .1
                    .ceil() as i32
                        <= sheet.text.h
                );
                assert_eq!(sheet.all_label.y - sheet.text.bottom(), t.px(9.));
                assert_eq!(sheet.footer, sheet.all_label.bottom());
                assert_eq!(sheet.keep.rect().y - sheet.footer, t.hairline + t.px(9.));
                assert_eq!(sheet.sheet.rect().bottom() - sheet.keep.rect().bottom(), t.px(10.));
                assert_eq!(sheet.keep.rect().h, t.px(44.));
            }
            let before = (long.sheet.rect(), long.text, long.footer, long.keep.rect());
            assert!(!long.all.on);
            let point = long.all.rect().center();
            long.on_gesture(&Gesture::Down(point));
            long.on_gesture(&Gesture::Tap(point));
            assert!(long.all.on);
            assert_eq!(before, (long.sheet.rect(), long.text, long.footer, long.keep.rect()));
        }
    }

    fn fixture(label: &str) -> anyhow::Result<(Books, Store, PathBuf, Theme, Rect)> {
        let root = std::env::temp_dir().join(format!(
            "verso-move-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let library = root.join("Library");
        for folder in ["Source/Tree/Child", "Destination", "Other"] {
            std::fs::create_dir_all(library.join(folder))?;
        }
        let store = Store::at(root.join("state"));
        let mut settings = store.settings();
        settings.library_folders = Some(vec![library.clone()]);
        store.save_settings(&settings)?;
        let mut entries = Vec::new();
        for (i, name) in
            ["Source/A.epub", "Source/B.epub", "Source/C.epub", "Source/Tree/Nested.epub"].into_iter().enumerate()
        {
            let mut b = book(i);
            b.path = library.join(name);
            std::fs::copy(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/library3.epub"), &b.path)?;
            // The real stamp keeps the library worker's startup scan from
            // reading the copies as changed books and giving them new IDs,
            // which would orphan book 0's saved position.
            b.stamp = crate::library::worker::stamp(&std::fs::metadata(&b.path)?)?;
            entries.push(b);
        }
        std::fs::create_dir(library.join("Source/A.sdr"))?;
        std::fs::write(library.join("Source/A.sdr/metadata.epub.lua"), b"original metadata")?;
        store.save_library(&LibraryIndex {
            books: entries,
            empty_folders: vec![library.join("Destination"), library.join("Other"), library.join("Source/Tree/Child")],
            ..Default::default()
        })?;
        store.save_book(
            "0",
            &BookState {
                position: crate::document::Position("exact-anchor".into()),
                progress: 3700,
                last_opened: 1,
                ..Default::default()
            },
        )?;
        store.rebuild_home_summary(&store.library())?;
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1272, 1696);
        let mut books = Books::with_store(&t, screen, Rc::new(Worker::stub()), store.clone());
        books.home_active = false;
        books.navigation.folder = Some(library.join("Source"));
        books.refresh(&t);
        Ok((books, store, root, t, screen))
    }
    #[test]
    fn carrying_freezes_selection_but_allows_navigation_and_new_folder() -> anyhow::Result<()> {
        let (mut b, _, root, t, screen) = fixture("carrying")?;
        let library = root.join("Library");
        b.scanning = false;
        with_cx(&t, screen, |cx| {
            b.start_selection(Target::Book("0".into()), cx);
            assert!(!b.show_new_folder(), "New folder hides during multi-select");
            let p = b.selection.as_ref().unwrap().move_items.rect().center();
            tap(&mut b, p, cx);
            assert!(b.carrying());
            assert!(b.show_new_folder(), "New folder stays visible while carrying");
            assert_eq!(b.paste_reason(), Some("Choose a different folder"));
            assert_eq!(b.library_subtitle(), "Choose a different folder");
            // Even while scanning, paste_reason() takes precedence in the folder subtitle slot.
            b.scanning = true;
            assert_eq!(b.library_subtitle(), "Choose a different folder");
            b.scanning = false;
            // Home icon position cannot leave Library while carrying.
            assert!(!b.allows_top_drawer(), "contextual controls replace ordinary navigation");
            let frozen = b.selection.as_ref().unwrap().items.clone();
            let book_cell = b.grid.cells().into_iter().find(|(i, _)| b.grid_book(*i).is_some()).unwrap().1.center();
            tap(&mut b, book_cell, cx);
            assert!(b.reader.is_none());
            assert_eq!(b.selection.as_ref().unwrap().items, frozen);
            let back = b.back.rect().center();
            tap(&mut b, back, cx);
            assert_eq!(b.navigation.folder, Some(library.clone()));
            assert_eq!(b.selection.as_ref().unwrap().items, frozen);
            assert!(b.show_new_folder());
            let create = b.new_folder.rect().center();
            tap(&mut b, create, cx);
            let row = match &b.overlay {
                Some(Overlay::LibraryOptions(menu)) => {
                    let index = menu.items.iter().position(|(_, label)| label == "New folder…").unwrap();
                    menu.item_rects(&b.library_theme(&t))[index]
                }
                _ => panic!("carry overflow"),
            };
            tap(&mut b, row.center(), cx);
            b.on_text_input(&TextInput::Insert("New destination".into()), cx);
            b.on_text_input(&TextInput::Submit, cx);
            wait_deleting(&mut b, cx);
            assert!(library.join("New destination").is_dir());
            assert!(b.carrying());
            // Multi-root top level (`folder == None`) hides New folder and requires choosing a destination folder.
            b.navigation.folder = None;
            assert!(!b.show_new_folder());
            assert_eq!(b.paste_reason(), Some("Choose a destination folder"));
            assert_eq!(b.library_subtitle(), "Choose a destination folder");
            b.navigate(Some(library.join("New destination")), cx);
            b.probe_destination();
            wait_deleting(&mut b, cx);
            assert!(b.paste_reason().is_none());
            assert!(b.paste_reason().is_none(), "the worker confirmed the physical destination");
            assert!(b.show_new_folder());
            let cancel = b.selection.as_ref().unwrap().cancel.rect().center();
            tap(&mut b, cancel, cx);
            assert!(!b.carrying() && b.selection.is_none());
            assert!(library.join("Source/A.epub").exists());
            b.navigate(Some(library.join("Source")), cx);
            b.probe_destination();
            wait_deleting(&mut b, cx);
            b.start_move(vec![Target::Folder(library.join("Source/Tree"))], cx);
            b.navigate(Some(library.join("Source/Tree/Child")), cx);
            b.probe_destination();
            wait_deleting(&mut b, cx);
            assert_eq!(b.paste_reason(), Some("Cannot paste inside a moving folder"));
            assert_eq!(b.library_subtitle(), "Cannot paste inside a moving folder");
            b.start_paste(cx);
            wait_deleting(&mut b, cx);
            assert!(library.join("Source/Tree").is_dir());
            b.end_selection(cx);
            b.toggle_search(cx);
            b.on_text_input(&TextInput::Submit, cx);
            wait_deleting(&mut b, cx);
            b.change_search_scope(true, cx);
            assert_eq!(b.search_action.icon, Icon::Close);
            b.start_move(vec![Target::Book("0".into())], cx);
            assert!(b.search.is_none() && b.carrying());
            assert_eq!(b.search_action.icon, Icon::Search);
            assert!(!b.is_home());
        });
        drop(b);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn clash_choices_apply_to_all_and_next_free_names() -> anyhow::Result<()> {
        for (label, first, all) in [
            ("skip-one", ClashChoice::Skip, false),
            ("skip-all", ClashChoice::Skip, true),
            ("keep-one", ClashChoice::KeepBoth, false),
            ("keep-all", ClashChoice::KeepBoth, true),
        ] {
            let (mut b, store, root, t, screen) = fixture(label)?;
            let library = root.join("Library");
            let dest = library.join("Destination");
            for name in ["A.epub", "A (2).epub", "B.epub", "C.sdr"] {
                std::fs::write(dest.join(name), b"existing")?;
            }
            with_cx(&t, screen, |cx| {
                let original = b.index.clone();
                b.start_move(vec![Target::Book("0".into()), Target::Book("1".into()), Target::Book("2".into())], cx);
                b.navigate(Some(dest.clone()), cx);
                b.probe_destination();
                wait_deleting(&mut b, cx);
                b.start_paste(cx);
                wait_deleting(&mut b, cx);
                assert!(b.clash().is_some());
                let sheet = b.clash().unwrap();
                if all {
                    let p = sheet.all.rect().center();
                    tap(&mut b, p, cx);
                }
                let sheet = b.clash().unwrap();
                let p =
                    if first == ClashChoice::Skip { sheet.skip.rect().center() } else { sheet.keep.rect().center() };
                tap(&mut b, p, cx);
                wait_deleting(&mut b, cx);
                if all {
                    assert!(b.clash().is_none() && !b.carrying());
                } else {
                    assert!(b.clash().is_some(), "the second clash asks again");
                    let p = b.clash().unwrap().keep.rect().center();
                    tap(&mut b, p, cx);
                    wait_deleting(&mut b, cx);
                    assert!(b.clash().is_some(), "a sidecar-only clash also asks");
                    let p = b.clash().unwrap().skip.rect().center();
                    tap(&mut b, p, cx);
                    wait_deleting(&mut b, cx);
                }
                assert!(!b.carrying() && b.selection.is_none());
                assert_eq!(std::fs::read(dest.join("A.epub")).unwrap(), b"existing");
                let moved_a = first == ClashChoice::KeepBoth;
                assert_eq!(dest.join("A (3).epub").exists(), moved_a);
                assert_eq!(dest.join("A (3).sdr/metadata.epub.lua").exists(), moved_a);
                let moved_b = !all || first == ClashChoice::KeepBoth;
                assert_eq!(dest.join("B (2).epub").exists(), moved_b);
                assert_eq!(dest.join("C (2).epub").exists(), all && first == ClashChoice::KeepBoth);
                assert_eq!(store.book("0").progress, 3700);
                assert!(
                    b.index.books.iter().find(|e| e.id == "0").unwrap().path.is_file(),
                    "a rewritten book path must open as a file, without a trailing slash"
                );
                assert_eq!(store.book("0").position.0, "exact-anchor");
                assert_eq!(
                    b.index.books.iter().find(|e| e.id == "0").unwrap().path,
                    if moved_a { dest.join("A (3).epub") } else { library.join("Source/A.epub") }
                );
                // Replaying an older in-flight publication cannot undo paths.
                b.pending = Some(Snapshot { index: original, ..Default::default() });
                b.apply_pending(cx);
                assert_eq!(
                    b.index.books.iter().find(|e| e.id == "0").unwrap().path,
                    if moved_a { dest.join("A (3).epub") } else { library.join("Source/A.epub") }
                );
            });
            drop(b);
            let saved = store.library();
            if let Some(summary) = store.home_summary() {
                assert_eq!(summary.resume().unwrap().book.path, saved.books.iter().find(|e| e.id == "0").unwrap().path);
            }
            std::fs::remove_dir_all(root)?;
        }
        Ok(())
    }
    #[test]
    fn paste_stops_after_failure_and_keeps_finished_moves_and_progress() -> anyhow::Result<()> {
        let (mut b, store, root, t, screen) = fixture("partial")?;
        let dest = root.join("Library/Destination");
        with_cx(&t, screen, |cx| {
            b.start_move(vec![Target::Book("0".into()), Target::Book("1".into()), Target::Book("2".into())], cx);
            std::fs::remove_file(root.join("Library/Source/B.epub")).unwrap();
            b.navigate(Some(dest.clone()), cx);
            b.probe_destination();
            wait_deleting(&mut b, cx);
            b.start_paste(cx);
            wait_deleting(&mut b, cx);
            assert!(b.carrying(), "unresolved items remain available for retry");
            assert!(dest.join("A.epub").is_file() && dest.join("A.sdr").is_dir());
            assert!(root.join("Library/Source/C.epub").is_file());
            assert!(b.details().unwrap().content.contains("Moved 1 of 3"));
            assert_eq!(b.index.books.iter().find(|e| e.id == "0").unwrap().path, dest.join("A.epub"));
            assert_eq!(store.book("0").progress, 3700);
            assert!(cx.forced.iter().any(|update| update.mode == RefreshMode::Clean));
        });
        drop(b);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn closing_a_clash_or_ending_the_selection_keeps_finished_moves() -> anyhow::Result<()> {
        for end_selection in [false, true] {
            let (mut b, store, root, t, screen) = fixture(if end_selection { "end-mid-paste" } else { "close-clash" })?;
            let dest = root.join("Library/Destination");
            std::fs::create_dir(dest.join("Tree"))?;
            with_cx(&t, screen, |cx| {
                let tree = root.join("Library/Source/Tree");
                b.start_move(
                    vec![Target::Book("0".into()), Target::Folder(tree.clone()), Target::Book("2".into())],
                    cx,
                );
                b.navigate(Some(dest.clone()), cx);
                b.probe_destination();
                wait_deleting(&mut b, cx);
                b.start_paste(cx);
                wait_deleting(&mut b, cx);
                let clash = b.clash().expect("the folder clashes");
                assert_eq!(clash.message, "A folder named “Tree” already exists here.");
                if end_selection {
                    b.end_selection(cx);
                } else {
                    tap(&mut b, Point::new(screen.x + 4, screen.y + 4), cx);
                }
                assert!(b.clash().is_none() && !b.carrying() && b.selection.is_none());
                assert!(b.details().is_none(), "cancelling is not reported as a failure");
                assert_eq!(cx.toast.as_ref().unwrap().text, "Moved 1 · Skipped 0 · Failed 0 · Remaining 2");
                assert!(tree.is_dir() && root.join("Library/Source/C.epub").is_file());
                assert_eq!(b.index.books.iter().find(|e| e.id == "0").unwrap().path, dest.join("A.epub"));
            });
            drop(b);
            assert_eq!(store.library().books.iter().find(|e| e.id == "0").unwrap().path, dest.join("A.epub"));
            std::fs::remove_dir_all(root)?;
        }
        Ok(())
    }
    #[test]
    fn a_plain_file_clash_and_earlier_skips_are_reported() -> anyhow::Result<()> {
        let (mut b, _store, root, t, screen) = fixture("file-clash")?;
        let dest = root.join("Library/Destination");
        std::fs::write(dest.join("B.epub"), b"existing")?;
        std::fs::write(dest.join("Tree"), b"a file, not a folder")?;
        with_cx(&t, screen, |cx| {
            let tree = root.join("Library/Source/Tree");
            b.start_move(
                vec![
                    Target::Book("0".into()),
                    Target::Book("1".into()),
                    Target::Folder(tree),
                    Target::Book("2".into()),
                ],
                cx,
            );
            b.navigate(Some(dest.clone()), cx);
            b.probe_destination();
            wait_deleting(&mut b, cx);
            b.start_paste(cx);
            wait_deleting(&mut b, cx);
            assert!(b.clash().is_some(), "B.epub clashes");
            b.continue_paste(Some((ClashChoice::Skip, false)), cx);
            wait_deleting(&mut b, cx);
            assert_eq!(b.clash().expect("Tree clashes").message, "“Tree” already exists here.");
            tap(&mut b, Point::new(screen.x + 4, screen.y + 4), cx);
            assert_eq!(cx.toast.as_ref().unwrap().text, "Moved 1 · Skipped 1 · Failed 0 · Remaining 2");
        });
        drop(b);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn completed_moves_are_saved_if_quitting_or_sleeping_during_a_later_clash() -> anyhow::Result<()> {
        for sleep in [false, true] {
            let (mut b, store, root, t, screen) = fixture(if sleep { "sleep-clash" } else { "quit-clash" })?;
            let dest = root.join("Library/Destination");
            std::fs::write(dest.join("B.epub"), b"existing")?;
            let saved_path = || store.library().books.iter().find(|e| e.id == "0").map(|e| e.path.clone());
            with_cx(&t, screen, |cx| {
                b.start_move(vec![Target::Book("0".into()), Target::Book("1".into())], cx);
                b.navigate(Some(dest.clone()), cx);
                b.probe_destination();
                wait_deleting(&mut b, cx);
                b.start_paste(cx);
                wait_deleting(&mut b, cx);
                assert!(b.clash().is_some() && dest.join("A.epub").exists());
                if !sleep {
                    b.on_quit().unwrap();
                    return;
                }
                b.on_sleep();
                // Saved while the clash sheet still waits.
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
                while saved_path() != Some(dest.join("A.epub")) && std::time::Instant::now() < deadline {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                assert_eq!(saved_path(), Some(dest.join("A.epub")));
                // Ending the paste afterwards still shows the earlier move.
                b.continue_paste(Some((ClashChoice::Skip, false)), cx);
                wait_deleting(&mut b, cx);
                assert!(!b.carrying());
                assert_eq!(b.index.books.iter().find(|e| e.id == "0").unwrap().path, dest.join("A.epub"));
            });
            drop(b);
            assert_eq!(saved_path(), Some(dest.join("A.epub")));
            if let Some(summary) = store.home_summary() {
                assert_eq!(summary.resume().unwrap().book.path, dest.join("A.epub"));
            }
            std::fs::remove_dir_all(root)?;
        }
        Ok(())
    }
    #[test]
    fn execution_rejects_replaced_sources_and_changed_delete_previews() -> anyhow::Result<()> {
        let (mut b, _, root, t, screen) = fixture("revalidation")?;
        let source = root.join("Library/Source/A.epub");
        let destination = root.join("Library/Destination");
        with_cx(&t, screen, |cx| {
            b.start_move(vec![Target::Book("0".into())], cx);
            wait_deleting(&mut b, cx);
            b.navigate(Some(destination.clone()), cx);
            b.probe_destination();
            wait_deleting(&mut b, cx);
            std::fs::rename(&source, source.with_extension("original")).unwrap();
            std::fs::write(&source, b"external replacement").unwrap();
            b.start_paste(cx);
            wait_deleting(&mut b, cx);
            assert!(b.carrying() && b.details().unwrap().content.contains("selected entry has changed"));
            assert_eq!(std::fs::read(&source).unwrap(), b"external replacement");
            assert!(!destination.join("A.epub").exists());
            b.overlay = None;
            b.end_selection(cx);
            let folder = root.join("Library/Other");
            std::fs::write(folder.join("unsupported.bin"), b"visible").unwrap();
            b.ask_delete_folder(folder.clone(), cx);
            b.run_pending_work(cx);
            wait_deleting(&mut b, cx);
            assert_eq!(b.confirm().unwrap().impact, Some((0, 1, 1, true)));
            std::fs::write(folder.join(".new-hidden"), b"new hidden content").unwrap();
            let delete = b.confirm().unwrap().delete.rect().center();
            tap(&mut b, delete, cx);
            b.run_pending_work(cx);
            wait_deleting(&mut b, cx);
            assert!(folder.join("unsupported.bin").exists() && folder.join(".new-hidden").exists());
            let Some(Overlay::Details(report)) = &b.overlay else {
                panic!("rejected deletion retains an acknowledged report")
            };
            assert!(report.content.contains("confirm deletion again"));
            assert!(b.failure_report_active);
            b.acknowledge_failure_report();
            assert!(b.overlay.is_none(), "acknowledgement cannot restore invalid destructive consent");
        });
        drop(b);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn unreadable_enrollment_blocks_the_move_before_source_or_sidecar_changes() -> anyhow::Result<()> {
        let (mut b, store, root, t, screen) = fixture("admission-failure")?;
        let destination = root.join("Library/Destination");
        with_cx(&t, screen, |cx| {
            b.start_move(vec![Target::Book("0".into())], cx);
            wait_deleting(&mut b, cx);
            b.navigate(Some(destination.clone()), cx);
            b.probe_destination();
            wait_deleting(&mut b, cx);
            let index = store.root().join("library.json");
            let backup = store.root().join("library.saved");
            std::fs::rename(&index, &backup).unwrap();
            std::fs::create_dir(&index).unwrap();
            b.start_paste(cx);
            wait_deleting(&mut b, cx);
            assert!(root.join("Library/Source/A.epub").is_file());
            assert!(root.join("Library/Source/A.sdr/metadata.epub.lua").is_file());
            assert!(!destination.join("A.epub").exists());
            std::fs::remove_dir(&index).unwrap();
            std::fs::rename(&backup, &index).unwrap();
        });
        drop(b);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn move_persistence_failure_keeps_physical_result_and_blocks_quit_until_retry() -> anyhow::Result<()> {
        for cancelled in [false, true] {
            let (mut b, store, root, t, screen) =
                fixture(if cancelled { "cancel-save-failure" } else { "save-failure" })?;
            let destination = root.join("Library/Destination");
            with_cx(&t, screen, |cx| {
                b.start_move(vec![Target::Book("0".into())], cx);
                wait_deleting(&mut b, cx);
                b.navigate(Some(destination.clone()), cx);
                b.probe_destination();
                wait_deleting(&mut b, cx);
                // Keep enrollment readable and fail only the post-mutation publication.
                let index = store.root().join("library.json.tmp");
                std::fs::create_dir(&index).unwrap();
                b.start_paste(cx);
                if cancelled {
                    b.cancel_after_move();
                }
                wait_deleting(&mut b, cx);
                assert!(destination.join("A.epub").exists());
                assert!(b.details().unwrap().content.contains("not saved"));
                assert!(
                    !b.details().unwrap().content.contains("Paste here"),
                    "no unsupported item retry when only persistence remains"
                );
                assert!(b.library.check_mutations_saved().is_err());
                assert!(b.on_quit().is_err());
                std::fs::remove_dir(&index).unwrap();
                b.overlay = None;
                b.library.rescan();
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                while b.library.check_mutations_saved().is_err() {
                    assert!(std::time::Instant::now() < deadline);
                    b.on_background(cx);
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                assert_eq!(
                    store.library().books.iter().find(|b| b.id == "0").unwrap().path,
                    destination.join("A.epub")
                );
                assert_eq!(store.book("0").progress, 3700);
            });
            drop(b);
            let restarted = Store::at(root.join("state"));
            assert_eq!(restarted.book("0").position.0, "exact-anchor");
            std::fs::remove_dir_all(root)?;
        }
        Ok(())
    }
    #[test]
    fn both_panes_select_all_clear_and_orientation_keep_stable_items_and_density() -> anyhow::Result<()> {
        let (mut b, store, root, t, screen) = fixture("both-panes")?;
        let source = root.join("Library/Source");
        for n in 0..9 {
            std::fs::create_dir(source.join(format!("Empty {n}")))?;
        }
        for n in 0..20 {
            std::fs::copy(
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/library2.epub"),
                source.join(format!("Extra {n}.epub")),
            )?;
        }
        store.update_settings(|s| s.show_empty_folders = true)?;
        b.library.rescan();
        with_cx(&t, screen, |cx| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while b.browsing.empty_paths.len() < 9 || b.scanning {
                assert!(std::time::Instant::now() < deadline);
                b.on_background(cx);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let capacity = b.grid.paging().per_page;
            let body = b.grid.rect();
            let first = Target::Book(b.books[0].id.clone());
            b.start_selection(first, cx);
            assert_eq!(b.grid.paging().per_page, capacity);
            assert_eq!(b.grid.rect(), body);
            let all = b.selection.as_ref().unwrap().all.rect().center();
            tap(&mut b, all, cx);
            assert_eq!(b.selection.as_ref().unwrap().items.len(), b.selectable().len());
            assert!(b.selection.as_ref().unwrap().items.len() > capacity + 3);
            tap(&mut b, all, cx);
            assert!(b.selection.as_ref().unwrap().items.is_empty());
            let first_empty = b.browsing.empty_paths[0].clone();
            let r = b.browsing.empty_grid.cells()[0].1;
            tap(&mut b, r.center(), cx);
            assert!(b.selection.as_ref().unwrap().items.contains(&Target::Folder(first_empty)));
            b.go_to_page(1, cx);
            let main = b.pager.page;
            if let Some(ticket) =
                b.browsing.empty.collection.navigate(crate::ui::widgets::pager::collection::Navigation::Page(2))
            {
                b.browsing.empty.collection.accept(ticket);
            }
            b.apply_pane_pages(cx);
            assert_eq!(b.pager.page, main);
            let r = b.browsing.empty_grid.cells()[0].1;
            tap(&mut b, r.center(), cx);
            let selected = b.selection.as_ref().unwrap().items.clone();
            assert_eq!(selected.len(), 2);
            let resume = b.browsing_resume().unwrap();
            let wide = Rect::new(0, 0, screen.h, screen.w);
            let mut rebuilt = Books::with_store(&t, wide, Rc::new(Worker::stub()), store.clone());
            rebuilt.home_active = false;
            rebuilt.restore_browsing(&resume, &t);
            assert_eq!(rebuilt.selection.as_ref().unwrap().items, selected);
            assert_eq!(rebuilt.browsing.empty_paths.len(), 9);
            assert!(rebuilt.selection.as_ref().unwrap().move_items.rect().x > wide.w * 4 / 5);
        });
        drop(b);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn folder_save_failure_keeps_draft_and_retries_persistence_without_repeating_creation() -> anyhow::Result<()> {
        let (mut b, store, root, t, screen) = fixture("name-save-failure")?;
        let parent = root.join("Library/Source");
        with_cx(&t, screen, |cx| {
            b.start_move(vec![Target::Book("0".into())], cx);
            wait_deleting(&mut b, cx);
            b.end_selection(cx);
            // Keep enrollment readable and fail only the post-mutation publication.
            let index = store.root().join("library.json.tmp");
            std::fs::create_dir(&index).unwrap();
            b.start_name(NameOperation::Create(parent.clone()), &t);
            b.on_text_input(&TextInput::Insert("Retained draft".into()), cx);
            b.submit_name(cx);
            wait_deleting(&mut b, cx);
            assert!(parent.join("Retained draft").is_dir());
            let sheet = b.name_sheet().unwrap();
            assert_eq!(sheet.field.value(), "Retained draft");
            assert!(sheet.pending_save);
            assert!(b.on_quit().is_err());
            std::fs::remove_dir(&index).unwrap();
            b.submit_name(cx);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while b.name_sheet().is_some() {
                assert!(std::time::Instant::now() < deadline);
                b.on_background(cx);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert_eq!(
                std::fs::read_dir(&parent)
                    .unwrap()
                    .filter_map(Result::ok)
                    .filter(|e| e.file_name() == "Retained draft")
                    .count(),
                1
            );
        });
        drop(b);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
