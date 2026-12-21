//! Frozen contextual draft diagrams. Values come from the current book; schematic
//! text never requests a live engine preview or becomes a saved reading position.
use super::*;

pub(super) fn draw_preview(
    cx: &mut DrawCx,
    r: Rect,
    l: &PageLayout,
    data: &BarData,
    margin: Option<usize>,
    rtl: bool,
    reading: bool,
) {
    let t = cx.theme;
    let font = if r.w > r.h { if r.w > t.px(180.) { 7. } else { 6.5 } } else { 6. };
    let line_h = t.px(font + 2.);
    let pad = (r.w as f32 * 0.045).round() as i32;
    let prog_h = t.px(6.);
    let top_h =
        if l.top.on { line_h + t.px(4.5) } else { 0 } + if l.progress == ProgressLine::Top { prog_h } else { 0 };
    let bottom_h =
        if l.bottom.on { line_h + t.px(4.5) } else { 0 } + if l.progress == ProgressLine::Bottom { prog_h } else { 0 };
    let text = Rect::new(r.x, r.y + t.px(6.) + top_h, r.w, r.h - t.px(12.) - top_h - bottom_h);
    cx.canvas.fill_rect(r, PAPER);
    let side = if margin.is_some() { t.px(20.) } else { (r.w as f32 * 0.11).round() as i32 };
    if reading {
        let prose = Rect::new(r.x + t.px(24.), text.y, r.w - t.px(48.), text.h);
        cx.paragraph("Call me Ishmael. Some years ago—never mind how long precisely—having little or no money in my purse, and nothing particular to interest me on shore, I thought I would sail about a little and see the watery part of the world.", t.text(TypeRole::Body).family(crate::gfx::Family::Serif).size(t.px_f32(12.)).leading(1.5), prose, HAlign::Left);
    } else {
        for area in [Rect::new(text.x, text.y, side, text.h), Rect::new(text.right() - side, text.y, side, text.h)] {
            cx.canvas.fill_rect(area, if margin == Some(2) { 0xee } else { 0xf7 });
        }
        if matches!(margin, Some(0 | 1)) {
            let h = t.px(12.);
            cx.canvas.fill_rect(
                Rect::new(text.x, if margin == Some(0) { text.y } else { text.bottom() - h }, text.w, h),
                ROW,
            );
        }
        let inset = side + if margin.is_some() { t.px(4.) } else { 0 };
        let fractions: [&[f32]; 5] = [
            &[0.86, 1., 1., 1., 0.76],
            &[0.86, 1., 1., 1., 1., 0.64],
            &[0.86, 1., 1., 1., 0.7],
            &[0.86, 1., 1., 1., 1., 0.58],
            &[0.86, 1., 1., 0.8],
        ];
        let mut y = text.y + t.px(6.);
        for paragraph in fractions {
            for (i, f) in paragraph.iter().enumerate() {
                if y + t.px(2.) > text.bottom() {
                    break;
                }
                let w = text.w - 2 * inset;
                let indent = if i == 0 { w / 10 } else { 0 };
                cx.canvas.fill_rect(
                    Rect::new(text.x + inset + indent, y, ((w - indent) as f32 * f).round() as i32, t.px(2.)),
                    0x55,
                );
                y += t.px(6.);
            }
            y += t.px(4.);
        }
    }
    for (bar, y) in [(&l.top, r.y + t.px(6.)), (&l.bottom, r.bottom() - t.px(6.) - line_h)] {
        if bar.on {
            for (s, cell) in Rect::new(r.x + pad, y, r.w - 2 * pad, line_h).columns(3, t.px(2.)).into_iter().enumerate()
            {
                if let Some(text) = bar.slots[s].and_then(|item| data.text(item)) {
                    cx.line(
                        &format!("{}{}", text.head, text.tail),
                        t.text(TypeRole::Body).size(t.px_f32(font)),
                        cell,
                        [HAlign::Left, HAlign::Center, HAlign::Right][s],
                    );
                }
            }
        }
    }
    if l.progress != ProgressLine::Off {
        let y = if l.progress == ProgressLine::Top { text.y - t.px(3.) } else { text.bottom() + t.px(3.) };
        let line = Rect::new(r.x + pad, y, r.w - 2 * pad, t.px(1.5));
        cx.canvas.fill_rect(line, DIVIDER);
        let filled = line.w * data.progress.min(10000) as i32 / 10000;
        cx.canvas.fill_rect(Rect { x: if rtl { line.right() - filled } else { line.x }, w: filled, ..line }, INK);
        if l.chapter_marks {
            for entry in data.toc {
                if data.pages > 0 {
                    let offset = line.w * entry.page as i32 / data.pages as i32;
                    let x = if rtl { line.right() - offset } else { line.x + offset };
                    cx.canvas.fill_rect(Rect::new(x, y - t.px(2.), t.hairline, t.px(6.)), INK);
                }
            }
        }
    }
    if margin == Some(2) {
        for x in [r.x, r.right() - side] {
            arrows(cx, Rect::new(x, text.center().y - t.px(4.), side, t.px(8.)));
        }
    }
    cx.canvas.stroke_rounded_rect(r, t.px_f32(2.), t.hairline as f32, INK);
}
/// Static location guide: numeric margins intentionally do not participate.
/// Bars/progress retain their own schematic slots, clear of the markers.
pub(super) struct GuideGeometry {
    pub text: Rect,
    pub markers: [Rect; 4], // top, bottom, left, right
    pub bars: [Option<Rect>; 2],
    pub line: Option<Rect>,
    bands: [Rect; 4],
}

pub(super) fn guide_geometry(t: &Theme, r: Rect, layout: Option<&PageLayout>) -> GuideGeometry {
    let side = t.px(22.).min(r.w / 3);
    let edge = t.px(22.).min(r.h / 3);
    let x = r.x + side + t.px(6.);
    let width = r.w - 2 * (side + t.px(6.));
    let top = layout.is_some_and(|l| l.top.on);
    let bottom = layout.is_some_and(|l| l.bottom.on);
    let line_top = layout.is_some_and(|l| l.progress == ProgressLine::Top);
    let line_bottom = layout.is_some_and(|l| l.progress == ProgressLine::Bottom);
    let top_bar = if top { t.px(12.) } else { 0 };
    let bottom_bar = if bottom { t.px(12.) } else { 0 };
    let top_line = if line_top { t.px(6.) } else { 0 };
    let bottom_line = if line_bottom { t.px(6.) } else { 0 };
    let text = Rect::new(
        x,
        r.y + edge + top_bar + top_line + t.px(2.),
        width,
        r.h - 2 * edge - top_bar - bottom_bar - top_line - bottom_line - t.px(4.),
    );
    let head = t.px(9.);
    GuideGeometry {
        text,
        markers: [
            Rect::new(r.center().x - head / 2, r.y, head, edge),
            Rect::new(r.center().x - head / 2, r.bottom() - edge, head, edge),
            Rect::new(r.x, r.center().y - head / 2, side, head),
            Rect::new(r.right() - side, r.center().y - head / 2, side, head),
        ],
        bars: [
            top.then(|| Rect::new(x, r.y + edge + t.px(2.), width, t.px(10.))),
            bottom.then(|| Rect::new(x, r.bottom() - edge - bottom_bar, width, t.px(10.))),
        ],
        line: if line_top {
            Some(Rect::new(x, r.y + edge + top_bar + t.px(3.), width, t.hairline))
        } else if line_bottom {
            Some(Rect::new(x, r.bottom() - edge - bottom_bar - t.px(3.), width, t.hairline))
        } else {
            None
        },
        bands: [
            Rect::new(r.x, r.y, r.w, edge),
            Rect::new(r.x, r.bottom() - edge, r.w, edge),
            Rect::new(r.x, r.y, side, r.h),
            Rect::new(r.right() - side, r.y, side, r.h),
        ],
    }
}

pub(super) fn draw_margin_guide(
    cx: &mut DrawCx,
    r: Rect,
    selected: usize,
    bars: Option<(&PageLayout, &BarData, bool)>,
) {
    let t = cx.theme;
    let g = guide_geometry(t, r, bars.map(|(l, _, _)| l));
    cx.fill(r, PAPER);
    for band in g.bands {
        cx.fill(band, 0xf7);
    }
    for (i, band) in g.bands.into_iter().enumerate() {
        if i == selected || selected == 2 && i == 3 {
            cx.fill(band, ROW);
        }
    }
    let mut y = g.text.y;
    for (i, f) in [0.86, 1., 1., 0.72, 0.86, 1., 0.66].into_iter().cycle().enumerate() {
        if y + t.px(2.) > g.text.bottom() {
            break;
        }
        let indent = if i % 7 == 0 || i % 7 == 4 { t.px(6.) } else { 0 };
        cx.fill(Rect::new(g.text.x + indent, y, ((g.text.w - indent) as f32 * f).round() as i32, t.px(2.)), SECONDARY);
        y += t.px(6.5);
    }
    if let Some((layout, data, rtl)) = bars {
        for (bar, area) in [(&layout.top, g.bars[0]), (&layout.bottom, g.bars[1])] {
            if let Some(area) = area {
                for (i, cell) in area.columns(3, t.px(2.)).into_iter().enumerate() {
                    if let Some(value) = bar.slots[i].and_then(|item| data.text(item)) {
                        cx.line(
                            &format!("{}{}", value.head, value.tail),
                            t.text(TypeRole::Body).size(t.px_f32(6.)),
                            cell,
                            [HAlign::Left, HAlign::Center, HAlign::Right][i],
                        );
                    }
                }
            }
        }
        if let Some(line) = g.line {
            cx.fill(line, DIVIDER);
            let filled = line.w * data.progress.min(10000) as i32 / 10000;
            cx.fill(Rect { x: if rtl { line.right() - filled } else { line.x }, w: filled, ..line }, INK);
            if layout.chapter_marks && data.pages > 0 {
                for entry in data.toc {
                    let offset = (line.w - t.hairline).max(0) * entry.page.min(data.pages) as i32 / data.pages as i32;
                    let x = if rtl { line.right() - t.hairline - offset } else { line.x + offset };
                    cx.fill(Rect::new(x, line.y - t.px(2.), t.hairline, t.px(4.)), INK);
                }
            }
        }
    }
    for (i, marker) in g.markers.into_iter().enumerate() {
        marker_arrows(cx, marker, i < 2, if i == selected || selected == 2 && i == 3 { INK } else { SECONDARY });
    }
    cx.canvas.stroke_rounded_rect(r, t.px_f32(2.), t.hairline as f32, INK);
}

pub(super) fn draw_margin_diagram(cx: &mut DrawCx, r: Rect, margin: usize) {
    draw_margin_guide(cx, r, margin, None);
}

fn arrows(cx: &mut DrawCx, r: Rect) {
    marker_arrows(cx, r, false, INK);
}

fn marker_arrows(cx: &mut DrawCx, r: Rect, vertical: bool, ink: u8) {
    let t = cx.theme;
    let size = t.px(9.);
    let edge = t.px(3.);
    if vertical {
        cx.fill(Rect::new(r.center().x, r.y + edge, t.hairline, r.h - 2 * edge), ink);
        cx.icon(Icon::ChevronUp, Rect::new(r.x, r.y, r.w, size), size, ink);
        cx.icon(Icon::ChevronDown, Rect::new(r.x, r.bottom() - size, r.w, size), size, ink);
    } else {
        cx.hline(r.center().y, r.x + edge, r.right() - edge, t.hairline, ink);
        cx.icon(Icon::ArrowLeft, Rect::new(r.x, r.y, size, r.h), size, ink);
        cx.icon(Icon::ChevronRight, Rect::new(r.right() - size, r.y, size, r.h), size, ink);
    }
}
