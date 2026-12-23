//! Library cover slots: `grid_cover_rect`, `grid_folder_rect`, the badges
//! (`draw_finished_badge`, `draw_pinned_badge`, `draw_number_badge`), `cover_outline`, the title
//! styles, and `draw_cover`/`draw_cover_fit` (a title card when there is no image).
use super::*;

/// A finished book's title, a shade lighter than unread and in-progress ones.
pub(super) const FINISHED_TITLE: u8 = 0x30;

/// A solid check circle in the bottom-right corner of a finished book's
/// cover, with a paper ring so it shows on dark covers.
pub(super) fn draw_finished_badge(cx: &mut DrawCx, cover: Rect) {
    let t = cx.theme;
    let size = t.mm(4.0);
    let inset = t.mm(1.0);
    let badge = Rect::new(cover.right() - inset - size, cover.bottom() - inset - size, size, size);
    let r = size as f32 / 2.0;
    let (x, y) = (badge.x as f32 + r, badge.y as f32 + r);
    cx.canvas.fill_circle(x, y, r + (2 * t.border) as f32, PAPER);
    cx.canvas.fill_circle(x, y, r, INK_FILL);
    cx.icon(Icon::Check, badge, t.mm(2.4), PAPER);
}

/// Canonical contrast-backed Library status, using authoritative state only.
/// Home keeps its separately accepted original badge presentation.
pub(super) fn draw_library_state(cx: &mut DrawCx, cover: Rect, state: Option<&BookState>) {
    let Some(state) = state else {
        return;
    };
    let icon = if state.done() {
        Some(Icon::Check)
    } else if state.rereading {
        Some(Icon::Reread)
    } else {
        None
    };
    if icon.is_none() && !state.did_not_finish {
        return;
    }
    let t = cx.theme;
    let h = t.px(17.);
    let w = if icon.is_some() { h } else { t.px(22.) };
    let r = Rect::new(cover.right() - t.px(3.) - w, cover.bottom() - t.px(6.) - h, w, h);
    let radius = if icon.is_some() { h as f32 / 2. } else { t.px_f32(2.) };
    cx.canvas.fill_rounded_rect(r, radius, INK_FILL);
    cx.canvas.stroke_rounded_rect(r, radius, t.px_f32(1.), PAPER);
    if let Some(icon) = icon {
        cx.icon(icon, r, t.px(if state.done() { 11. } else { 10. }), PAPER);
    } else {
        cx.line("DNF", t.caption.size(t.px_f32(7.)).weight(Weight::SemiBold).gray(PAPER), r, HAlign::Center);
    }
}

/// A solid pin circle in the top-right corner of a pinned book's cover on Home,
/// with a paper ring so it shows on dark covers.
pub(super) fn draw_pinned_badge(cx: &mut DrawCx, cover: Rect) {
    let t = cx.theme;
    let size = t.mm(4.0);
    let inset = t.mm(1.0);
    let badge = Rect::new(cover.right() - inset - size, cover.y + inset, size, size);
    let r = size as f32 / 2.0;
    let (x, y) = (badge.x as f32 + r, badge.y as f32 + r);
    cx.canvas.fill_circle(x, y, r + (2 * t.border) as f32, PAPER);
    cx.canvas.fill_circle(x, y, r, INK_FILL);
    cx.icon(Icon::Pin, badge, t.mm(2.4), PAPER);
}

/// A series number in a bordered paper label at the cover's top-right, clear
/// of the finished badge (bottom-right) and hidden during multi-select.
pub(super) fn draw_number_badge(cx: &mut DrawCx, cover: Rect, number: &str) {
    let t = cx.theme;
    let style = t.caption.weight(Weight::SemiBold).tabular_numbers().gray(INK);
    let h = t.mm(4.0);
    let w = (cx.text.width(number, style).ceil() as i32 + t.mm(2.0)).max(h).min(cover.w - 2 * t.mm(1.0));
    let inset = t.mm(1.0);
    let badge = Rect::new(cover.right() - inset - w, cover.y + inset, w, h);
    let radius = t.mm(0.8) as f32;
    let halo = 2 * t.border;
    cx.canvas.fill_rounded_rect(badge.inset(-halo), radius + halo as f32, PAPER);
    cx.canvas.stroke_rounded_rect(badge, radius, cover_outline(t) as f32, INK);
    cx.line(number, style, badge, HAlign::Center);
}

/// Crisp 2 px cover outline at 300 dpi (1 px at 167 dpi).
pub(super) fn cover_outline(t: &Theme) -> i32 {
    t.mm(0.17).max(1)
}

/// Left-aligned 2:3 book cover in a Library or Search grid cell (`214 × 321`
/// on Paperwhite portrait 4 × 3), aligning with labels and folder front covers.
pub(super) fn grid_cover_rect(grid: &Grid, cell: Rect, t: &Theme) -> Rect {
    let (w, h) = grid.base_cell_size();
    let width = (w - t.px(10.)).min((h - t.px(31.)).max(1) * 2 / 3).max(1);
    let height = width * 3 / 2;
    Rect::new(cell.x, cell.y, width, height)
}

pub(super) fn grid_folder_rect(grid: &Grid, cell: Rect, _parent_line: bool, t: &Theme) -> Rect {
    let front = grid_cover_rect(grid, cell, t);
    Rect::new(cell.x, cell.y, front.w + t.px(10.), front.h + t.px(10.))
}

pub(super) fn folder_title_style(t: &Theme, _screen: Rect) -> TextStyle {
    t.text(crate::ui::theme::TypeRole::ScreenTitle).size(t.px_f32(20.))
}

/// The title style on a cover drawn without an image: 10 pt Literata, or
/// smaller on small covers (6" grids), so no word of the title breaks
/// mid-word. Never below 5.5 pt.
pub(super) fn cover_title_style(text: &mut crate::gfx::TextRenderer, title: &str, width: i32, t: &Theme) -> TextStyle {
    let mut style = TextStyle { family: Family::Serif, ..t.heading };
    let longest = text.longest_word(title, style);
    // A little slack for hinting at the smaller size.
    let room = width as f32 * 0.97;
    if longest > room {
        style.size = (style.size * room / longest).floor().max(t.pt(5.5));
    }
    style
}

pub(super) fn draw_cover(
    cx: &mut DrawCx,
    book: &Book,
    rect: Rect,
    store: &Store,
    cache: &mut Thumbnails,
    badges: Badges,
) {
    let fit = if cache.home { Fit::Cover } else { Fit::Contain };
    draw_slot(cx, book, rect, fit, store, cache, badges);
}
pub(super) fn draw_cover_fit(
    cx: &mut DrawCx,
    book: &Book,
    rect: Rect,
    fit: Fit,
    store: &Store,
    cache: &mut Thumbnails,
) {
    draw_slot(cx, book, rect, fit, store, cache, Badges::default());
}

#[derive(Default)]
pub(super) struct Badges {
    pub top: bool,
    pub bottom: bool,
}

fn draw_slot(
    cx: &mut DrawCx,
    book: &Book,
    rect: Rect,
    fit: Fit,
    store: &Store,
    cache: &mut Thumbnails,
    badges: Badges,
) {
    if let Some(cover) = cache.load(store, book, rect.w, rect.h, fit) {
        cover.blit(cx.canvas, rect);
        cx.canvas.stroke_rounded_rect(rect, 0.0, cover_outline(cx.theme) as f32, INK);
        return;
    }
    let t = cx.theme;
    cx.canvas.stroke_rounded_rect(rect, t.radius, t.border as f32, INK);
    let inset = t.mm(2.0).min(rect.w / 12);
    let top = if badges.top { (t.mm(5.4) + 2 * t.border).max(rect.h / 10) } else { rect.h / 10 };
    let bottom = if badges.bottom { t.px(24.).max(t.mm(5.)) } else { rect.h / 18 };
    let inner = Rect::new(rect.x + inset, rect.y + top, rect.w - 2 * inset, rect.h - top - bottom);
    let title = super::captions::title(book);
    let author = super::captions::authors(book);
    let gap = t.mm(1.).min(inner.h / 10);
    let style = cover_title_style(cx.text, &title, inner.w, t).leading(1.18);
    let author_style = t.caption.gray(INK2).leading(1.2);
    let author_room =
        (inner.h - style.line_height() as i32 - 2 * gap).min((inner.h / 3).max(author_style.line_height() as i32));
    let by = super::captions::Field::fit(cx.text, author.into_owned(), author_style, inner.w, author_room);
    let room = inner.h - by.h - if by.h > 0 { 2 * gap } else { 0 };
    let heading = super::captions::Field::fit(cx.text, title.into_owned(), style, inner.w, room);
    heading.draw(cx, Rect { y: inner.y + (room - heading.h) / 2, ..inner }, HAlign::Center);
    if by.h > 0 {
        cx.hline(inner.y + room + gap, rect.x + rect.w * 2 / 5, rect.x + rect.w * 3 / 5, t.hairline, INK);
        by.draw(cx, Rect { y: inner.bottom() - by.h, ..inner }, HAlign::Center);
    }
}
