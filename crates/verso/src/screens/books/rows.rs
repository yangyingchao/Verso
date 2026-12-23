//! List view: Library and Search items as rows of text in the same `Grid`,
//! one column (two in landscape) of one row height per view. Views with
//! books use two-line rows (title, then author · series, status at the
//! right; book rows add their progress bar below, from `progress`); views
//! of only folders use one-line rows that touch, like the sort menu's. No covers or previews are drawn or requested, so pages refresh
//! with `Ui` instead of `Clean`.
use super::progress::{self, Fill};
use super::text::{counted, folder_subtitle, path_tail};
use super::{Books, Target};
use crate::geom::Rect;
use crate::gfx::{Family, HAlign, Icon, Weight};
use crate::library::{Book, collections};
use crate::platform::RefreshMode;
use crate::store::{GridDensity, LibraryView};
use crate::ui::theme::{INK, INK_FILL, INK2, LINE, PAPER, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::Grid;

/// Library and Search's grid of `count` items in `area`: cover tiles, or
/// rows of one height for the view in List. Shared by `refresh` and Home's
/// off-thread warm-up, so a warmed page is the page `refresh` shows.
pub(super) fn library_grid(
    screen: Rect,
    area: Rect,
    count: usize,
    view: LibraryView,
    density: GridDensity,
    t: &Theme,
) -> Grid {
    let t = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
    let landscape = screen.w > screen.h;
    let (cols, row_h, gap_x, gap_y) = match view {
        LibraryView::Tiles => {
            let hybrid = area.w < t.px(350.) && area.h < t.px(300.);
            let cols =
                crate::ui::layout::whole_capacity(area.w, t.px(if landscape { 70. } else { 76. }), t.px(8.)).max(1);
            (
                cols,
                t.px(if hybrid {
                    121.
                } else if landscape {
                    127.
                } else {
                    112.
                }),
                t.px(8.),
                t.px(if hybrid && !landscape {
                    6.
                } else if landscape {
                    8.
                } else {
                    2.
                }),
            )
        }
        LibraryView::List => {
            let compact = !landscape && area.h < t.px(270.);
            (if landscape { 2 } else { 1 }, t.px(if compact { 48. } else { 54. }), t.px(22.), 0)
        }
    };
    let rows = crate::ui::layout::whole_capacity(area.h, row_h, gap_y);
    if view == LibraryView::Tiles && rows > 0 {
        // Keep the existing compact grid as the reference. On physically
        // larger panels, spend the extra room on whole covers and captions.
        let auto_cols = cols.max((area.w as f32 / t.mm(24.) as f32).round() as usize);
        let auto_rows = rows.max((area.h as f32 / t.mm(35.) as f32).round() as usize);
        let (wanted_cols, wanted_rows) = match density {
            GridDensity::LargerCovers => {
                // A single landscape row can use a much wider 2:3 cover.
                let fewer = if landscape && auto_rows == 2 { 2 } else { 1 };
                (auto_cols.saturating_sub(fewer), auto_rows.saturating_sub(1))
            }
            GridDensity::Auto => (auto_cols, auto_rows),
            GridDensity::MoreBooks => (auto_cols + 1, auto_rows),
        };
        let min_cover = (7. * t.dpi / 25.4).ceil() as i32;
        let max_cols = crate::ui::layout::whole_capacity(area.w, min_cover + t.px(10.), gap_x);
        let max_rows = crate::ui::layout::whole_capacity(area.h, (min_cover * 3 + 1) / 2 + t.px(31.), gap_y);
        let chosen_cols = wanted_cols.clamp(1, max_cols.max(1));
        let chosen_rows = wanted_rows.clamp(1, max_rows.max(1));
        if (chosen_cols, chosen_rows) != (cols, rows) {
            let mut grid = Grid::new(count, chosen_cols, chosen_rows);
            let gap_y = gap_y.max(t.px(5.));
            grid.place(area, gap_x, gap_y);
            return grid;
        }
    }
    let mut grid = Grid::new(count, cols, rows.max(1));
    grid.place(
        if rows == 0 { Rect::default() } else { Rect { h: rows as i32 * row_h + (rows as i32 - 1) * gap_y, ..area } },
        gap_x,
        gap_y,
    );
    grid
}

/// The strip a book row keeps clear at its right for the widest status, so
/// bars by length compare across rows whatever their percent says.
pub(super) fn status_width(cx: &mut DrawCx) -> i32 {
    let t = cx.theme;
    (cx.text.width("100%", t.small).ceil() as i32 + 1).max(t.icon_small)
}

impl Books {
    /// Library and Search show rows (Home always shows covers).
    pub(super) fn list(&self) -> bool {
        self.view == LibraryView::List && !self.is_home()
    }

    /// Item `i` as a row in `cell`: a hairline below, inverted while pressed,
    /// the selection tick at the right. `status` is `status_width`, measured
    /// once per draw.
    pub(super) fn draw_row(&self, cx: &mut DrawCx, i: usize, cell: Rect, status: i32) {
        let t = cx.theme;
        let pressed = self.grid.pressed() == Some(i);
        let (fg, sub) = if pressed {
            cx.fill(cell, INK_FILL);
            cx.hint(cell, RefreshMode::Fast);
            (PAPER, PAPER)
        } else {
            cx.hline(cell.bottom() - t.hairline, cell.x, cell.right(), t.hairline, LINE);
            (INK, INK2)
        };
        let left = cell.x;
        let selectable = self.selecting() && self.folders.get(i).is_none_or(|p| !self.folder_protected(p));
        let inner =
            Rect::new(left, cell.y, (cell.right() - left - if selectable { t.mm(7.4) } else { 0 }).max(0), cell.h);
        let target = self
            .folders
            .get(i)
            .map(|p| Target::Folder(p.clone()))
            .or_else(|| self.grid_book(i).map(|b| Target::Book(b.id.clone())));
        if !pressed && target.as_ref().is_some_and(|target| self.selected_caption(target)) {
            let caption = if matches!(target, Some(Target::Folder(_))) {
                Rect::new(inner.x + t.px(24.), inner.y + t.px(6.), (inner.w - t.px(24.)).max(0), t.px(17.))
            } else {
                let (title, _, line) = book_lines(inner, self.search.is_some(), self.screen.w > self.screen.h, t);
                Rect::new(title.x, title.y, title.w, line.bottom() - title.y)
            };
            cx.fill(caption, crate::ui::theme::ROW);
        }
        let one_line = true;
        // Targets are built only while selecting, the only time ticks draw.
        let selecting = self.selection.is_some();
        let target = if let Some(path) = self.folders.get(i) {
            let parent_line = self.shared_names.contains(&collections::name(path));
            self.draw_folder_row(cx, path, inner, one_line, parent_line, fg, sub);
            selecting.then(|| Target::Folder(path.clone()))
        } else if let Some(tile) = self.tile(i) {
            // Groups aren't selected: no tick.
            self.draw_named_row(cx, &tile.name, &counted(tile.books.len(), "book"), inner, one_line, fg, sub);
            return;
        } else if let Some(book) = self.grid_book(i) {
            self.draw_book_row(cx, book, inner, pressed, status, fg, sub);
            selecting.then(|| Target::Book(book.id.clone()))
        } else {
            return;
        };
        let Some(target) = target else { return };
        self.draw_tick(cx, target, cell, cell);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_folder_row(
        &self,
        cx: &mut DrawCx,
        path: &std::path::Path,
        r: Rect,
        one_line: bool,
        parent_line: bool,
        fg: u8,
        sub: u8,
    ) {
        let Some(folder) = self.collections.folders.get(path) else { return };
        let name = collections::name(path);
        let (end, rest) = self.draw_named_row(cx, &name, &folder_subtitle(folder), r, one_line, fg, sub);
        // Two roots with one name: the parent tells them apart.
        let t = cx.theme;
        if one_line && parent_line && rest > t.mm(8.0) {
            let context = path.parent().map(|p| p.display().to_string()).unwrap_or_default();
            let context = path_tail(cx.text, &context, t.caption, rest);
            cx.line(&context, t.caption.gray(sub), Rect::new(end, r.y + t.px(6.), rest, t.px(17.)), HAlign::Left);
        }
    }

    /// A folder or group row: the folder icon, its name and count. One-line
    /// rows return where free room after the name starts, and its width.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_named_row(
        &self,
        cx: &mut DrawCx,
        name: &str,
        count: &str,
        r: Rect,
        one_line: bool,
        fg: u8,
        sub: u8,
    ) -> (i32, i32) {
        let t = cx.theme;
        let r = if one_line { Rect { y: r.y + t.px(6.), h: t.px(17.), ..r } } else { r };
        let icon = t.px(17.);
        cx.icon(Icon::Folder, Rect::new(r.x, r.y, icon, r.h), icon, fg);
        let x = r.x + icon + t.px(7.);
        let w = (r.right() - x).max(0);
        let name_style = t.body.size(t.px_f32(12.)).weight(Weight::Medium).gray(fg);
        let count_style = t.small.gray(sub);
        if one_line {
            let count_w = cx.text.width(count, count_style).ceil() as i32 + 1;
            cx.line(count, count_style, Rect::new(r.right() - count_w, r.y, count_w, r.h), HAlign::Right);
            let room = (r.right() - count_w - t.mm(3.0) - x).max(0);
            let name_w = (cx.text.width(name, name_style).ceil() as i32 + 1).min(room);
            cx.line(name, name_style, Rect::new(x, r.y, name_w, r.h), HAlign::Left);
            let gap = t.mm(2.0);
            return (x + name_w + gap, room - name_w - gap);
        }
        let (top, bottom) = two_lines(r, t);
        cx.line(name, name_style, Rect { x, w, ..top }, HAlign::Left);
        cx.line(count, count_style, Rect { x, w, ..bottom }, HAlign::Left);
        (r.right(), 0)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_book_row(&self, cx: &mut DrawCx, book: &Book, r: Rect, pressed: bool, status: i32, fg: u8, sub: u8) {
        let t = cx.theme;
        let state = self.states.get(&book.id);
        let landscape = self.screen.w > self.screen.h;
        let (title, meta, line) = book_lines(r, self.search.is_some(), landscape, t);
        let title_style = t
            .body
            .family(Family::SerifMedium)
            .size(t.px_f32(if landscape || self.search.is_some() { 13. } else { 14. }))
            .weight(Weight::Medium)
            .gray(fg);
        let name = super::captions::title(book);
        let title_style = super::captions::fit_inline(cx.text, &name, title_style, title.w);
        let caption = super::captions::Caption::for_line(book, cx.text, title_style, title.w);
        let style = t.small.gray(sub);
        let full = caption.full_byline();
        let fits = cx.text.width(&full, style) <= meta.w as f32;
        if fits && cx.text.width(&name, title_style) <= title.w as f32 {
            cx.line(&name, title_style, title, HAlign::Left);
            cx.line(&full, style, meta, HAlign::Left);
        } else {
            let area = Rect::new(r.x, r.y + t.px(2.), r.w, line.y - r.y - t.px(2.));
            caption.draw(cx, area, &name, title_style.leading(1.12), style.leading(1.14), Some(HAlign::Left));
        }
        if let Some(fill) = Fill::of(state, self.progress) {
            let bar = Rect::new(line.x, line.center().y, t.px(82.).min((r.w - status - t.px(8.)).max(0)), t.px(2.));
            progress::draw(cx, bar, book.metadata.length, fill, self.progress, pressed);
        }
        if self.selecting() {
            return;
        }
        let label = if state.is_some_and(|s| s.done()) {
            "Finished".into()
        } else if state.is_some_and(|s| s.did_not_finish) {
            "DNF".into()
        } else if let Some(s) = state.filter(|s| s.rereading) {
            if s.position.0.is_empty() { "Rereading".into() } else { format!("{}%", s.progress.min(10000) / 100) }
        } else if let Some(s) = state.filter(|s| !s.position.0.is_empty()) {
            format!("{}%", s.progress.min(10000) / 100)
        } else {
            String::new()
        };
        if state.is_some_and(|s| s.done()) {
            cx.icon(Icon::Check, Rect::new(line.right() - t.px(12.), line.y, t.px(12.), line.h), t.px(12.), fg);
        } else {
            let style = t.small.gray(sub).tabular_numbers();
            if state.is_some_and(|s| s.rereading) {
                let width = cx.text.width(&label, style).ceil() as i32;
                cx.icon(
                    Icon::Reread,
                    Rect::new(line.right() - width - t.px(14.), line.y, t.px(10.), line.h),
                    t.px(10.),
                    sub,
                );
            }
            cx.line(&label, style, line, HAlign::Right);
        }
    }
}

/// Editorial ink reservations fit the complete row, including compact Search.
fn book_lines(r: Rect, search: bool, landscape: bool, t: &Theme) -> (Rect, Rect, Rect) {
    let title_h = t.px(if landscape || search { 18. } else { 19. });
    let y = r.y + t.px(if search { 5. } else { 6. });
    let title = Rect::new(r.x, y, r.w, title_h);
    let meta = Rect::new(r.x, title.bottom(), r.w, t.px(13.));
    let line = Rect::new(r.x, meta.bottom(), r.w, t.px(10.));
    (title, meta, line)
}

/// A two-line row's title and second line, centred together in `r`.
fn two_lines(r: Rect, t: &Theme) -> (Rect, Rect) {
    let (title_h, sub_h) = (t.mm(4.6), t.mm(3.8));
    let y = r.y + (r.h - title_h - sub_h) / 2;
    (Rect::new(r.x, y, r.w, title_h), Rect::new(r.x, y + title_h, r.w, sub_h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editorial_content_fits_each_whole_row_reservation() {
        for (screen, search, row) in [
            (Rect::new(0, 0, 360, 480), false, 48.),
            (Rect::new(0, 0, 360, 480), true, 46.),
            (Rect::new(0, 0, 480, 360), false, 54.),
            (Rect::new(0, 0, 480, 360), true, 46.),
        ] {
            let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
            let r = Rect::new(0, 0, 200, t.px(row));
            let (title, meta, line) = book_lines(r, search, screen.w > screen.h, &t);
            assert!(r.contains_rect(&title) && r.contains_rect(&meta) && r.contains_rect(&line));
        }
    }

    #[test]
    fn bylines_join_author_series_and_number() {
        let mut text = crate::gfx::TextRenderer::new();
        let mut byline = |book: &Book| {
            super::super::captions::Caption::new(book, &book.metadata.title).byline(
                &mut text,
                Theme::for_dpi(167).small,
                900,
                false,
            )
        };
        let mut book = crate::library::selection_tests::book(0);
        let m = &mut book.metadata;
        (m.authors, m.series, m.series_index) = ("Brandon Sanderson".into(), "Mistborn".into(), "3".into());
        assert_eq!(byline(&book), "Brandon Sanderson · Mistborn · Book 3");
        book.metadata.series_index.clear();
        assert_eq!(byline(&book), "Brandon Sanderson · Mistborn");
        book.metadata.authors.clear();
        book.metadata.series.clear();
        book.metadata.series_index = "3".into();
        assert_eq!(byline(&book), "");
        (book.metadata.authors, book.metadata.series, book.metadata.series_index) =
            ("نجيب محفوظ".into(), "الثلاثية".into(), "1".into());
        assert_eq!(byline(&book), "\u{2068}نجيب محفوظ\u{2069} · \u{2068}الثلاثية\u{2069} · Book 1");
        book.metadata.authors.clear();
        book.metadata.series_index.clear();
        assert_eq!(byline(&book), "الثلاثية");
    }
}
