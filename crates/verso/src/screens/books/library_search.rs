//! Temporary Library Search composition. Scope filtering/cache/debounce remain
//! native-owned; Search header actions use the full viewport trailing inset while
//! ordinary Library retains its rail. The keyboard owns body
//! contacts. Scope overlays preserve the editing session and original caller.
use super::*;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{SECONDARY, TypeRole};

pub(super) fn scope_name(scope: &Scope) -> String {
    match scope {
        Scope::All => "All books".into(),
        Scope::Collection(path) => collections::name(path),
        Scope::Group(name, _) => name.clone(),
    }
}
impl Books {
    pub(super) fn search_results_complete(&self) -> bool {
        !self.scanning
            && self.browsing.publication.as_ref().is_some_and(|p| {
                p.revision == self.index_revision
                    && p.knowledge(&self.roots, self.store.settings().text_files(), &self.browsing.status)
                        == library::worker::Knowledge::Complete
            })
    }
    pub(super) fn layout_library_search(&mut self, t: &Theme) -> Grid {
        let v = ReferenceViewport::new(self.screen);
        let wide = self.screen.w > self.screen.h;
        let trailing = if wide { 465. } else { 345. };
        let end = trailing - 88.;
        self.sort_button.place(v.rect(end, 47., 44., 44.));
        self.browsing.overflow.place(v.rect(end + 44., 47., 44., 44.));
        let complete = self.search_results_complete();
        let search = self.search.as_mut().unwrap();
        let scoped = search.here.is_some();
        let selector = if scoped { 84. } else { 0. };
        search.field.place(v.rect(15., 47., end - 15. - selector, 44.));
        search.scope_button.place(if scoped { v.rect(end - selector, 47., selector, 44.) } else { Rect::default() }, t);
        search.scope_button.label = if search.scope == Scope::All {
            "All books"
        } else if matches!(search.here, Some(Scope::Collection(_))) {
            "Folder"
        } else {
            "Group"
        }
        .into();
        self.path_rect = Rect::default();
        let top = v.rect(0., 99., 0., 0.).y;
        let bottom = if search.keyboard.visible {
            search.keyboard.rect().y - t.px(5.)
        } else {
            v.rect(0., if wide { 315. } else { 435. }, 0., 0.).y
        };
        let area =
            Rect::new(v.rect(15., 0., 0., 0.).x, top, t.px(if wide { 450. } else { 330. }), (bottom - top).max(0));
        self.header = if search.keyboard.visible {
            Rect::default()
        } else {
            v.rect(15., if wide { 315. } else { 435. }, if wide { 450. } else { 330. }, 44.)
        };
        let grid = browsing::search_grid(self.screen, area, self.books.len(), self.view, t);
        let pages = grid.paging().pages();
        let width =
            if (2..=3).contains(&pages) && complete { 6. * pages as f32 + 7. * (pages - 1) as f32 } else { 94. };
        self.browsing.main.slot = if search.keyboard.visible {
            Rect::default()
        } else {
            v.rect(if wide { 465. } else { 345. } - width, if wide { 315. } else { 435. }, width, 44.)
        };
        if search.keyboard.visible {
            self.browsing.main.collection.collapse();
            self.browsing.main.pagination.geometry = Default::default();
        }
        grid
    }
    pub(super) fn draw_library_search(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let partial = !self.search_results_complete();
        let search = self.search.as_mut().unwrap();
        search.field.draw(cx);
        if search.here.is_some() {
            let r = search.scope_button.rect();
            if search.scope_button.is_pressed() {
                cx.fill(r, crate::ui::theme::ROW);
            }
            let style = t.text(TypeRole::Label).size(t.px_f32(12.));
            let label = &search.scope_button.label;
            let width = cx.text.width(label, style).ceil() as i32;
            let needed = width + t.px(10. + 4. + 12.);
            search.scope_fit_error =
                (needed > r.w).then(|| format!("Search scope selector needs {needed}px in {}px", r.w));
            let x = r.center().x - (width + t.px(14.)) / 2;
            cx.line(label, style, Rect::new(x, r.y, width, r.h), HAlign::Left);
            cx.icon(Icon::ChevronDown, Rect::new(x + width + t.px(4.), r.y, t.px(10.), r.h), t.px(10.), INK);
        }
        if !search.keyboard.visible {
            let count = if partial {
                format!("{} available results", self.books.len())
            } else {
                counted(self.books.len(), "result")
            };
            let style = t.caption.gray(SECONDARY);
            let end = if self.browsing.main.collection.bounds.total().is_some_and(|n| n < 2) {
                self.header.right()
            } else {
                self.browsing.main.slot.x - t.px(8.)
            };
            let count_w = cx.text.width(&format!(" · {count}"), style).ceil() as i32;
            let name = scope_name(&search.scope);
            let scope_rect =
                Rect::new(self.header.x, self.header.y, (end - self.header.x - count_w).max(0), self.header.h);
            cx.line(&name, style, scope_rect, HAlign::Left);
            let name_w = (cx.text.width(&name, style).ceil() as i32).min(scope_rect.w);
            cx.line(
                &format!(" · {count}"),
                style,
                Rect::new(scope_rect.x + name_w, self.header.y, count_w, self.header.h),
                HAlign::Left,
            );
        }
    }
    pub(super) fn open_search_scope(&mut self, base: &Theme) {
        let t = self.library_theme(base);
        let Some(s) = self.search.as_ref().filter(|s| s.here.is_some()) else { return };
        let local = s.here.as_ref().unwrap();
        let label = if matches!(local, Scope::Collection(_)) { "This folder" } else { "This group" };
        let mut menu = PopupMenu::search_scope(label, &scope_name(local), s.scope_button.rect(), self.screen, &t);
        menu.set_checked(Some(usize::from(s.scope == Scope::All)));
        self.overlay = Some(Overlay::SearchScope(menu));
    }
    pub(super) fn change_search_scope(&mut self, all: bool, cx: &mut EventCx) {
        let Some(search) = &mut self.search else { return };
        let Some(local) = search.here.clone() else { return };
        search.scope = if all { Scope::All } else { local };
        search.folded = search::fold(search.field.value().trim());
        search.debounce_at = None;
        self.selection = None;
        self.pager.page = 0;
        // SearchCache resolves synchronously against this exact scope; no old
        // result batch is ever relabelled as the new scope, nor a new worker added.
        self.refresh(cx.theme);
        self.apply_pending(cx);
    }
    pub(super) fn search_header_contact(&mut self, g: &Gesture) -> bool {
        let Some(search) = &mut self.search else { return false };
        if let Gesture::Down(p) = *g {
            search.header_touch = [
                search.field.rect(),
                search.scope_button.rect(),
                self.search_action.rect(),
                self.sort_button.rect(),
                self.browsing.overflow.rect(),
                self.home_view.stats_card,
                self.rescan_action.rect(),
                self.exit.rect(),
            ]
            .iter()
            .any(|r| r.contains(p));
        }
        let owned = search.header_touch;
        if g.ends_touch() {
            search.header_touch = false;
        }
        owned
    }
}
