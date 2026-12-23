//! Library presentation over the existing index/navigation/Search owners. Each
//! pane owns its Collection, Universal Pagination and initial-contact gesture.
//! The legacy zero-based Pager is only a projection for existing book actions.
use super::*;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{DIVIDER, TypeRole};
use crate::ui::widgets::pager::{
    collection::{Bounds, Collection, Navigation as Page},
    gesture::{Outcome, PaginationGesture},
    universal::{Intent, Placement, UniversalPagination, Variant},
};
use std::hash::{Hash, Hasher};

pub(super) struct Pane {
    pub collection: Collection,
    pub pagination: UniversalPagination,
    gesture: PaginationGesture,
    pub body: Rect,
    pub slot: Rect,
}
impl Pane {
    fn new(key: u64) -> Self {
        Self {
            collection: Collection::new(key, 1, Bounds::Known(0), 1),
            pagination: UniversalPagination::new(Variant::Compact),
            gesture: PaginationGesture::default(),
            body: Rect::default(),
            slot: Rect::default(),
        }
    }
}
pub(super) struct Browsing {
    pub main: Pane,
    pub empty: Pane,
    pub empty_paths: Vec<PathBuf>,
    pub empty_grid: Grid,
    pub grid_anchor: Option<(u64, Target)>,
    pub empty_pages: std::collections::BTreeMap<Option<PathBuf>, usize>,
    pub publication: Option<Snapshot>,
    pub status: library::worker::Status,
    pub show_empty: bool,
    pub overflow: IconButton,
    pub close: IconButton,
    /// Detached reveal navigation is never sent to the preference writer.
    pub saved_navigation: Option<Navigation>,
    pub contextual_choices: Option<Choices>,
}
impl Browsing {
    pub fn new() -> Self {
        let mut main = Pane::new(20);
        main.pagination = UniversalPagination::new(Variant::Compact).with_trailing_dots().with_compact_wrap();
        Self {
            main,
            empty: Pane::new(21),
            empty_paths: Vec::new(),
            grid_anchor: None,
            empty_grid: Grid::new(0, 3, 1),
            empty_pages: std::collections::BTreeMap::new(),
            publication: None,
            status: Default::default(),
            show_empty: false,
            overflow: IconButton::new(Icon::Overflow),
            close: IconButton::new(Icon::Close),
            saved_navigation: None,
            contextual_choices: None,
        }
    }
}

/// Shared dock allocation; tab geometry never depends on indicator width.
/// Passive dots receive their intrinsic width at the content trailing inset.
pub(super) fn dock_slot(screen: Rect, pages: Option<usize>, t: &Theme) -> Rect {
    let v = ReferenceViewport::new(screen);
    if screen.w > screen.h {
        return v.rect(428., 315., 46., 44.);
    }
    let width = match pages {
        Some(n @ 2..=3) => 6. * n as f32 + 7. * (n - 1) as f32,
        _ => 94.,
    };
    let right = v.rect(345., 0., 0., 0.).x;
    Rect::new(right - t.px(width), v.rect(0., 435., 0., 0.).y, t.px(width), t.px(44.))
}

impl Books {
    pub(super) fn library_theme(&self, base: &Theme) -> Theme {
        let mut t = base.with_reference(ReferenceViewport::new(self.screen));
        t.small = t.text(TypeRole::Body).size(t.px_f32(10.));
        t.caption = t.text(TypeRole::Metadata).size(t.px_f32(9.));
        t.body = t.text(TypeRole::Body).size(t.px_f32(12.));
        t.heading = t.text(TypeRole::Heading).size(t.px_f32(14.));
        t.title = t.text(TypeRole::ScreenTitle).size(t.px_f32(20.));
        t
    }
    pub(super) fn partition_empty_folders(&mut self) {
        self.browsing.show_empty = self.store.settings().show_empty_folders || self.carrying();
        self.browsing.empty_paths.clear();
        if self.search.is_some() || self.in_groups() {
            return;
        }
        if self.browsing.show_empty
            && let Some(publication) = &self.browsing.publication
            && publication.revision == self.index_revision
        {
            self.browsing.empty_paths = publication.empty_children(
                self.navigation.folder.as_deref(),
                &self.roots,
                self.store.settings().text_files(),
                &self.browsing.status,
            );
        }
        // Uncertain zero-count nodes are withheld, never called empty.
        self.folders.retain(|p| self.collections.folders[p].count > 0);
    }
    /// An empty shelf can also mean hidden, incomplete or stale folder data.
    pub(super) fn no_empty_folders_here(&self) -> bool {
        self.browsing.show_empty
            && self.search.is_none()
            && !self.in_groups()
            && self.browsing.empty_paths.is_empty()
            && self.search_results_complete()
            && self
                .browsing
                .publication
                .as_ref()
                .and_then(|p| p.collections.as_ref())
                .is_some_and(|(roots, _)| roots == &self.roots)
    }
    pub(super) fn layout_browsing(&mut self, base: &Theme) {
        let v = ReferenceViewport::new(self.screen);
        let t = self.library_theme(base);
        let landscape = self.screen.w > self.screen.h;
        let shelf = !self.browsing.empty_paths.is_empty();
        let shelf_capacity = if landscape { 5 } else { 3 };
        let shelf_pages = self.browsing.empty_paths.len().div_ceil(shelf_capacity);
        let shelf_pager = shelf_pages > 1;
        self.browsing.empty_grid =
            Grid::new(self.browsing.empty_paths.len(), if landscape { 1 } else { 3 }, if landscape { 5 } else { 1 });
        self.browsing.empty.body = if !shelf {
            Rect::default()
        } else if landscape {
            v.rect(0., 92., 111., 267.)
        } else {
            v.rect(15., 92., 330., if shelf_pager { 88. } else { 44. })
        };
        self.browsing.empty_grid.place(
            if !shelf {
                Rect::default()
            } else if landscape {
                v.rect(9.75, 92., 91., 220.)
            } else {
                v.rect(15., 92., 330., 44.)
            },
            t.px(5.),
            0,
        );
        let empty_page = self.browsing.empty_pages.get(&self.navigation.folder).copied().unwrap_or(0);
        let key = self.collection_key();
        let mut empty_hash = std::collections::hash_map::DefaultHasher::new();
        self.browsing.empty_paths.hash(&mut empty_hash);
        self.index_revision.hash(&mut empty_hash);
        let empty_revision = empty_hash.finish();
        let mut main_hash = std::collections::hash_map::DefaultHasher::new();
        self.folders.hash(&mut main_hash);
        for tile in &self.tiles {
            tile.place.hash(&mut main_hash);
            tile.books.hash(&mut main_hash);
        }
        for book in &self.books {
            book.id.hash(&mut main_hash);
        }
        self.index_revision.hash(&mut main_hash);
        let revision = main_hash.finish();
        self.browsing.empty.collection.reconfigure(
            key ^ 0xE0,
            empty_revision,
            shelf_capacity,
            Bounds::Known(shelf_pages),
        );
        if empty_page + 1 != self.browsing.empty.collection.displayed
            && let Some(ticket) = self.browsing.empty.collection.navigate(Page::Page(empty_page + 1))
        {
            self.browsing.empty.collection.accept(ticket);
        }
        self.browsing.empty_grid.page = self.browsing.empty.collection.displayed - 1;
        self.browsing.empty.slot = if landscape { v.rect(23.25, 315., 64., 44.) } else { v.rect(281., 136., 64., 44.) };
        self.browsing.empty.pagination.variant = Variant::Compact;
        let area = if landscape {
            if shelf { v.rect(117., 92., 306., 267.) } else { v.rect(15., 92., 408., 267.) }
        } else {
            let y = if shelf { if shelf_pager { 180. } else { 136. } } else { 92. };
            v.rect(15., y, 330., 435. - y)
        };
        // Ordinary Library keeps its accepted dock/rail header geometry.
        // Temporary Search reclaims the full viewport in its own layout below.
        let end = if landscape { 423. } else { 345. };
        let close = self.show_browse_close();
        self.browsing.close.place(if close { v.rect(end - 44., 47., 44., 44.) } else { Rect::default() });
        if self.search.is_some() {
            self.grid = self.layout_library_search(&t);
        } else {
            // Multi-select hides the Close action but keeps the browsing header
            // anchored until selection ends. Carry mode has its own toolbar.
            let reserve_close = !self.is_top_level() && !self.carrying();
            let sort = end - if reserve_close { 132. } else { 88. };
            self.sort_button.place(v.rect(sort, 47., 44., 44.));
            self.browsing.overflow.place(v.rect(sort + 44., 47., 44., 44.));
            self.back.place(v.rect(15., 47., 44., 44.));
            self.new_folder.place(self.browsing.overflow.rect());
            let left = if self.is_top_level() { 15. } else { 59. };
            self.path_rect = v.rect(left, 47., sort - left, 44.);
            self.browse_rect = self.path_rect;
            self.header = Rect::default();
            let density = if self.in_groups() { crate::store::GridDensity::Auto } else { self.density };
            self.grid = library_grid(self.screen, area, self.lead() + self.books.len(), self.view, density, &t);
            if self.view == LibraryView::Tiles && !self.tiles.is_empty() {
                let opened = self.navigation.group.is_some();
                let dense = opened || self.tiles.len() > 8;
                let inset = t.px(if dense { 8. } else { 12. });
                let row_h = t.px(if opened {
                    118.
                } else if dense {
                    106.
                } else {
                    117.
                });
                let gap = t.px(if dense { 3. } else { 24. });
                let rows = crate::ui::layout::whole_capacity((area.h - inset).max(0), row_h, gap).min(if dense {
                    3
                } else {
                    2
                });
                let cols =
                    crate::ui::layout::whole_capacity(area.w, t.px(if landscape { 70. } else { 76. }), t.px(8.)).max(1);
                self.grid = Grid::new(self.lead() + self.books.len(), cols, rows.max(1));
                let h = rows as i32 * row_h + (rows.saturating_sub(1)) as i32 * gap;
                self.grid.place(
                    if rows == 0 { Rect::default() } else { Rect { y: area.y + inset, h, ..area } },
                    t.px(8.),
                    gap,
                );
            }
            self.browsing.main.slot =
                dock_slot(self.screen, if self.scanning { None } else { Some(self.grid.paging().pages()) }, &t);
        }
        let pages = self.grid.paging().pages();
        self.pager.set(self.pager.page, pages);
        self.grid.page = self.pager.page;
        if let Some(search) = &mut self.search {
            search.page = self.pager.page;
        }
        self.browsing.main.body = self.grid.rect();
        self.browsing.main.collection.reconfigure(
            key,
            revision,
            self.grid.paging().per_page,
            if self.scanning || (self.search.is_some() && !self.search_results_complete()) {
                Bounds::Unknown { available: pages }
            } else {
                Bounds::Known(pages)
            },
        );
        self.sync_main_page();
        self.browsing.main.pagination.set_trailing_dots(self.search.is_some() || !landscape);
        self.browsing.main.pagination.variant =
            if landscape && self.search.is_none() { Variant::Rail } else { Variant::Compact };
        self.pager.place(self.browsing.main.slot, &t);
        if let Some(selection) = &mut self.selection {
            selection.place(&t, self.screen);
            if self.browsing.main.collection.bounds.available() >= 4 {
                selection.reserve_pager(&t, self.screen, self.browsing.main.slot.x);
            }
        }
    }
    pub(super) fn collection_key(&self) -> u64 {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        self.navigation.folder.hash(&mut hash);
        self.navigation.group_place().hash(&mut hash);
        self.search.as_ref().map(|s| (&s.folded, format!("{:?}", s.scope))).hash(&mut hash);
        hash.finish()
    }
    pub(super) fn sync_main_page(&mut self) {
        if self.browsing.main.collection.requested == self.pager.page + 1
            && self.browsing.main.collection.displayed == self.pager.page + 1
            && self.browsing.main.collection.pending.is_none()
        {
            return;
        }
        if let Some(ticket) = self.browsing.main.collection.navigate(Page::Page(self.pager.page + 1)) {
            self.browsing.main.collection.accept(ticket);
        }
    }
    pub(super) fn visible_target(&self) -> Option<Target> {
        let i = self.grid.page * self.grid.paging().per_page;
        self.folders
            .get(i)
            .map(|p| Target::Folder(p.clone()))
            .or_else(|| self.tile(i).map(|g| Target::Group(g.group.clone(), g.series.clone())))
            .or_else(|| self.grid_book(i).map(|b| Target::Book(b.id.clone())))
    }
    /// The old first tile may now be in the middle of the page. Reuse it
    /// across further reflows while it still belongs to this visible page.
    pub(super) fn reflow_target(&self) -> Option<Target> {
        if let Some((key, target)) = &self.browsing.grid_anchor
            && *key == self.collection_key()
            && self.view == LibraryView::Tiles
            && self.search.is_none()
            && !self.in_groups()
            && self.grid.paging().range(self.grid.page).any(|i| match target {
                Target::Book(id) => self.grid_book(i).is_some_and(|book| &book.id == id),
                Target::Folder(path) => self.folders.get(i) == Some(path),
                Target::Group(..) => false,
            })
        {
            return Some(target.clone());
        }
        self.visible_target()
    }

    pub(super) fn restore_visible_target(&mut self, target: Option<Target>, t: &Theme) {
        let i = match &target {
            Some(Target::Folder(p)) => self.folders.iter().position(|f| f == p),
            Some(Target::Group(g, s)) => {
                self.tiles.iter().position(|x| &x.group == g && &x.series == s).map(|i| self.folders.len() + i)
            }
            Some(Target::Book(id)) => self.books.iter().position(|b| &b.id == id).map(|i| self.lead() + i),
            None => None,
        };
        self.browsing.grid_anchor = None;
        if let Some(i) = i {
            if self.view == LibraryView::Tiles && self.search.is_none() && !self.in_groups() {
                self.browsing.grid_anchor = target.map(|target| (self.collection_key(), target));
            }
            self.pager.set(i / self.grid.paging().per_page.max(1), self.pager.pages);
            self.grid.page = self.pager.page;
            self.sync_main_page();
            self.save_navigation();
            self.load_page_states();
            self.prioritize();
        }
        let _ = t;
    }
    pub(super) fn draw_browsing_panes(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        if !self.browsing.empty_paths.is_empty() {
            for (i, cell) in self.browsing.empty_grid.cells() {
                let r = if self.screen.w > self.screen.h { cell.inset_xy(0, t.px(1.)) } else { cell };
                let path = &self.browsing.empty_paths[i];
                let mark = self.selecting() && !self.folder_protected(path);
                let selected = mark && self.selected_caption(&Target::Folder(path.clone()));
                if self.browsing.empty_grid.pressed() == Some(i) || selected {
                    cx.fill(r, crate::ui::theme::ROW);
                }
                cx.canvas.stroke_rounded_rect(r, t.px_f32(3.), t.px_f32(1.), DIVIDER);
                cx.icon(Icon::Folder, Rect::new(r.x + t.px(6.), r.y, t.px(14.), r.h), t.px(14.), INK);
                let text_right = if mark {
                    let badge = selection::row_badge_rect(r, t);
                    selection::draw_checkbox(cx, badge, selected);
                    badge.x - t.px(3.)
                } else {
                    r.right() - t.px(6.)
                };
                let text_left = r.x + t.px(25.);
                cx.line(
                    &collections::name(path),
                    t.small.weight(Weight::Medium),
                    Rect::new(text_left, r.y, (text_right - text_left).max(0), r.h),
                    HAlign::Left,
                );
            }
            if self.screen.w > self.screen.h {
                let v = ReferenceViewport::new(self.screen);
                let r = v.rect(110., 92., 1., 220.);
                cx.fill(r, DIVIDER);
            }
        }
        let parent =
            Rect { y: self.browsing.main.body.y, h: self.screen.bottom() - self.browsing.main.body.y, ..self.screen };
        for pane in [&mut self.browsing.main, &mut self.browsing.empty] {
            if self.search.as_ref().is_some_and(|s| s.keyboard.visible) {
                pane.pagination.geometry = Default::default();
                continue;
            }
            pane.pagination.place(
                Placement {
                    owner: pane.slot,
                    parent,
                    screen: self.screen,
                    centered: self.screen.w > self.screen.h && self.search.is_none(),
                },
                &pane.collection,
                t,
                cx.text,
            );
            pane.pagination.draw(cx, &pane.collection);
        }
    }
    pub(super) fn browsing_pagination_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> bool {
        let t = self.library_theme(cx.theme);
        let mut handled = false;
        for empty in [false, true] {
            let pane = if empty { &mut self.browsing.empty } else { &mut self.browsing.main };
            if !self.search.as_ref().is_some_and(|s| s.keyboard.visible)
                && let Some(intent) = pane.pagination.on_gesture(g, &pane.collection, self.screen, &t)
            {
                handled = true;
                match intent {
                    Intent::Open => pane.collection.open(),
                    Intent::Collapse => pane.collection.collapse(),
                    Intent::Navigate(n) => {
                        if let Some(ticket) = pane.collection.navigate(n) {
                            pane.collection.accept(ticket);
                        }
                    }
                    Intent::Slide(n) => pane.collection.slide(n, cx.now),
                    Intent::Invalid(s) => cx.contextual_toast(s, None),
                    Intent::Consumed => {}
                }
                break;
            }
        }
        if handled {
            self.browsing.main.gesture.cancel();
            self.browsing.empty.gesture.cancel();
            self.apply_pane_pages(cx);
            return true;
        }
        for empty in [true, false] {
            let pane = if empty { &mut self.browsing.empty } else { &mut self.browsing.main };
            let result = pane.gesture.on_gesture(
                g,
                pane.collection.gesture_owner(pane.body),
                self.store.settings().pagination_swipe,
            );
            if result != Outcome::Ignored {
                if let Outcome::Navigate(step) = result
                    && let Some(ticket) = pane.collection.navigate(step.into())
                {
                    pane.collection.accept(ticket);
                }
                self.grid.on_gesture(&Gesture::Cancel(g.pos()));
                self.browsing.empty_grid.on_gesture(&Gesture::Cancel(g.pos()));
                self.apply_pane_pages(cx);
                return true;
            }
        }
        if let Some(event) = self.browsing.empty_grid.on_gesture(g) {
            let (i, long) = match event {
                GridEvent::Tapped(i) => (i, false),
                GridEvent::LongPressed(i) => (i, true),
            };
            let path = self.browsing.empty_paths[i].clone();
            if self.selection.is_some() && !self.carrying() {
                if !long {
                    self.toggle_target(Target::Folder(path));
                }
            } else if long && !self.carrying() {
                self.open_folder_menu(path, g.pos(), cx.theme);
            } else if !long {
                self.navigate(Some(path), cx);
            }
            return true;
        }
        false
    }
    pub(super) fn library_pager_active(&self) -> bool {
        self.browsing.main.collection.expanded || self.browsing.empty.collection.expanded
    }
    pub(super) fn cancel_browsing_gestures(&mut self) {
        self.browsing.main.gesture.cancel();
        self.browsing.empty.gesture.cancel();
    }
    pub(super) fn pagination_input(&mut self, input: &TextInput, cx: &mut EventCx) {
        let pane =
            if self.browsing.empty.collection.expanded { &mut self.browsing.empty } else { &mut self.browsing.main };
        if let Some(intent) = pane.pagination.input(input, &pane.collection) {
            match intent {
                Intent::Navigate(n) => {
                    if let Some(ticket) = pane.collection.navigate(n) {
                        pane.collection.accept(ticket);
                    }
                }
                Intent::Collapse => pane.collection.collapse(),
                Intent::Invalid(s) => cx.contextual_toast(s, None),
                _ => {}
            }
        }
        self.apply_pane_pages(cx);
    }
    pub(super) fn apply_pane_pages(&mut self, cx: &mut EventCx) {
        let main = self.browsing.main.collection.displayed - 1;
        if self.pager.page != main {
            self.go_to_page(main, cx);
        }
        let empty = self.browsing.empty.collection.displayed - 1;
        self.browsing.empty_grid.page = empty;
        if self.search.is_none() && !self.in_groups() {
            if empty == 0 {
                self.browsing.empty_pages.remove(&self.navigation.folder);
            } else {
                self.browsing.empty_pages.insert(self.navigation.folder.clone(), empty);
            }
        }
        cx.redraw();
    }
    pub(super) fn reset_empty_page(&mut self) {
        self.browsing.empty_pages.remove(&self.navigation.folder);
    }
    pub(super) fn browse_title(&self) -> String {
        if self.is_top_level() {
            self.navigation.browse.label().into()
        } else if self.in_groups() {
            self.breadcrumb().pop().unwrap_or_default()
        } else {
            self.navigation.folder.as_deref().map(collections::name).unwrap_or_default()
        }
    }
    pub(super) fn reveal_book(&mut self, id: &str, cx: &mut EventCx) -> bool {
        self.prepare_browsing();
        let Some(book) = self.index.books.iter().find(|b| b.id == id && b.available).cloned() else {
            return false;
        };
        if book.path.parent().is_none_or(|p| !self.collections.folders.contains_key(p)) {
            return false;
        }
        if self.browsing.saved_navigation.is_none() {
            self.browsing.saved_navigation = Some(self.navigation.clone());
        }
        self.home_active = false;
        self.navigation = Navigation {
            browse: Browse::Folders,
            folder: book.path.parent().map(|p| p.to_owned()),
            ..Default::default()
        };
        self.refresh(cx.theme);
        let Some(i) = self.books.iter().position(|b| b.id == id) else {
            return false;
        };
        self.go_to_page((self.lead() + i) / self.grid.paging().per_page, cx);
        true
    }
}
pub(super) fn search_grid(screen: Rect, area: Rect, count: usize, view: LibraryView, t: &Theme) -> Grid {
    let landscape = screen.w > screen.h;
    let (cols, row, gap) = if view == LibraryView::List {
        (if landscape { 2 } else { 1 }, t.px(if landscape && area.h >= t.px(100.) { 49. } else { 46. }), 0)
    } else {
        (4, t.px(139.), t.px(16.))
    };
    let rows = crate::ui::layout::whole_capacity(area.h, row, gap);
    let mut grid = Grid::new(count, cols, rows.max(1));
    grid.place(
        if rows == 0 { Rect::default() } else { Rect { h: rows as i32 * row + (rows as i32 - 1) * gap, ..area } },
        t.px(if view == LibraryView::List { 22. } else { 8. }),
        gap,
    );
    grid
}

/// The existing small provenance receipt travels with an orientation rebuild;
/// it contains no second metadata universe and never survives an application restart.
#[derive(Clone)]
struct EmptyProof(Snapshot);
impl std::fmt::Debug for EmptyProof {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("EmptyProof").field(&self.0.revision).field(&self.0.rescan).finish()
    }
}
impl PartialEq for EmptyProof {
    fn eq(&self, other: &Self) -> bool {
        self.0.revision == other.0.revision
            && self.0.rescan == other.0.rescan
            && self.0.partial == other.0.partial
            && self.0.cached == other.0.cached
            && self.0.index.scan_scope == other.0.index.scan_scope
            && self.0.index.scan_complete == other.0.index.scan_complete
            && self.0.index.uncertain_paths == other.0.index.uncertain_paths
    }
}
impl Eq for EmptyProof {}

/// Orientation-only presentation state; never serialized as Library preferences.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    empty_proof: Option<EmptyProof>,
    status: library::worker::Status,
    selection: Option<(HashSet<Target>, bool, bool)>,
    carry: Option<super::moving::CarryResume>,
    name: Option<super::sheets::NameResume>,
    navigation: Navigation,
    saved: Option<Navigation>,
    contextual_choices: Option<Choices>,
    active_choices: Choices,
    anchor: Option<Target>,
    empty_pages: Vec<(Option<PathBuf>, usize)>,
    search: Option<SearchResume>,
    main: Collection,
    empty: Collection,
    main_draft: Option<crate::ui::widgets::text_field::EditState>,
    empty_draft: Option<crate::ui::widgets::text_field::EditState>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct SearchResume {
    draft: crate::ui::widgets::text_field::EditState,
    folded: String,
    scope: Scope,
    here: Option<Scope>,
    keyboard: bool,
    page: usize,
}
impl Books {
    pub(super) fn browsing_resume(&self) -> Option<Resume> {
        if self.is_home() && self.search.is_none() {
            return None;
        }
        Some(Resume {
            empty_proof: self.browsing.publication.as_ref().map(|p| EmptyProof(p.collection_receipt())),
            status: self.browsing.status.clone(),
            selection: self.selection.as_ref().map(|s| (s.items.clone(), s.carrying, s.can_move)),
            carry: self.carry.as_ref().map(Carry::resume),
            name: match &self.overlay {
                Some(Overlay::Name(s)) => Some(s.resume()),
                _ => None,
            },
            navigation: self.navigation.clone(),
            saved: self.browsing.saved_navigation.clone(),
            contextual_choices: self.browsing.contextual_choices,
            active_choices: Choices { sort: self.sort, view: self.view },
            anchor: self.reflow_target(),
            empty_pages: self.browsing.empty_pages.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            main: self.browsing.main.collection.clone(),
            empty: self.browsing.empty.collection.clone(),
            main_draft: self.browsing.main.pagination.draft(),
            empty_draft: self.browsing.empty.pagination.draft(),
            search: self.search.as_ref().map(|s| SearchResume {
                draft: s.field.state(),
                folded: s.folded.clone(),
                scope: s.scope.clone(),
                here: s.here.clone(),
                keyboard: s.keyboard.visible,
                page: s.page,
            }),
        })
    }
    pub(super) fn restore_browsing(&mut self, resume: &Resume, t: &Theme) {
        self.navigation = resume.navigation.clone();
        self.browsing.saved_navigation = resume.saved.clone();
        self.browsing.contextual_choices = resume.contextual_choices;
        if resume.contextual_choices.is_some() {
            self.sort = resume.active_choices.sort;
            self.view = resume.active_choices.view;
        }
        self.browsing.empty_pages = resume.empty_pages.iter().cloned().collect();
        self.prepare_browsing();
        if let Some(proof) = &resume.empty_proof
            && self.library.receipt_current(proof.0.revision, proof.0.rescan)
            && self.index.scan_scope == proof.0.index.scan_scope
        {
            self.browsing.publication = Some(proof.0.collection_receipt());
            self.browsing.status = resume.status.clone();
            self.index_revision = proof.0.revision;
        }
        self.carry = resume.carry.as_ref().map(Carry::restore);
        if let Some((items, carrying, can_move)) = &resume.selection {
            let first = items.iter().next().cloned().unwrap_or(Target::Book(String::new()));
            let mut selection = Selection::new(&self.library_theme(t), self.screen, first);
            selection.items = items.clone();
            selection.carrying = *carrying;
            selection.can_move = *can_move;
            self.selection = Some(selection);
        }
        self.refresh(t);
        if let Some(s) = &resume.search {
            // Reuse the ordinary native Search constructor and its cache owner.
            with_event(t, self.screen, |cx| self.toggle_search(cx));
            if let Some(search) = &mut self.search {
                search.field.restore(&s.draft);
                search.folded = s.folded.clone();
                search.scope = s.scope.clone();
                search.here = s.here.clone();
                search.keyboard.visible = s.keyboard;
                search.field.focused = s.keyboard;
                search.page = s.page;
                if search::fold(search.field.value().trim()) != search.folded {
                    search.debounce_at = Some(std::time::Instant::now() + SEARCH_DEBOUNCE);
                }
            }
            self.pager.page = s.page;
            self.refresh(t);
        }
        self.browsing.main.collection = resume.main.clone();
        self.browsing.empty.collection = resume.empty.clone();
        self.refresh(t);
        self.restore_visible_target(resume.anchor.clone(), t);
        let theme = self.library_theme(t);
        self.browsing.main.pagination.restore_draft(
            &resume.main_draft,
            &self.browsing.main.collection,
            self.screen,
            &theme,
        );
        self.browsing.empty.pagination.restore_draft(
            &resume.empty_draft,
            &self.browsing.empty.collection,
            self.screen,
            &theme,
        );
        if let Some(name) = &resume.name {
            self.overlay =
                Some(Overlay::Name(NameSheet::restore(name, t, self.screen, &self.store.settings().keyboard_layouts)));
        }
    }
}
fn with_event(t: &Theme, screen: Rect, f: impl FnOnce(&mut EventCx)) {
    f(&mut EventCx {
        theme: t,
        screen,
        now: std::time::Instant::now(),
        toast: &mut None,
        forced: &mut Vec::new(),
        needs_redraw: &mut false,
        swipe: &mut None,
        battery: None,
        dark: false,
    });
}
