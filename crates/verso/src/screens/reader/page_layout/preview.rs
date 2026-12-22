//! Frozen contextual draft diagrams. Values come from the current book; schematic
//! text never requests a live engine preview or becomes a saved reading position.
use super::*;

pub(super) fn draw_preview(cx: &mut DrawCx, r: Rect, l: &PageLayout, data: &BarData, rtl: bool, reading: bool) {
    draw_content(cx, r, l, data, rtl, reading, true);
}

fn draw_content(cx: &mut DrawCx, r: Rect, l: &PageLayout, data: &BarData, rtl: bool, reading: bool, outline: bool) {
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
    let side = (r.w as f32 * 0.11).round() as i32;
    if reading {
        let prose = Rect::new(r.x + t.px(24.), text.y, r.w - t.px(48.), text.h);
        cx.paragraph("Call me Ishmael. Some years ago—never mind how long precisely—having little or no money in my purse, and nothing particular to interest me on shore, I thought I would sail about a little and see the watery part of the world.", t.text(TypeRole::Body).family(crate::gfx::Family::Serif).size(t.px_f32(12.)).leading(1.5), prose, HAlign::Left);
    } else {
        let inset = side;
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
                    if let Some(battery) = text.battery {
                        let size = cell.h.min(cell.w);
                        let x = [cell.x, cell.center().x - size / 2, cell.right() - size][s];
                        cx.battery_icon(Rect::new(x, cell.y, size, size), battery, INK);
                        continue;
                    }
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
    if outline {
        cx.canvas.stroke_rounded_rect(r, t.px_f32(2.), t.hairline as f32, INK);
    }
}
/// A fixed location guide, separate from the Bar/Progress preview. Numeric
/// margins and bar settings never participate in this illustration's geometry.
pub(super) struct GuideGeometry {
    pub text: Rect,
    pub markers: [Rect; 4], // top, bottom, left, right
    bands: [Rect; 4],
    boundaries: [Rect; 4],
}

pub(super) fn guide_geometry(r: Rect) -> GuideGeometry {
    let scale = r.w as f32 / 116.;
    let px = |v: f32| (v * scale).round() as i32;
    edge_geometry(r, scale, Rect::new(r.x + px(28.), r.y + px(25.5), r.w - px(56.), px(41.)))
}

pub(super) fn shared_guide_geometry(t: &Theme, r: Rect) -> GuideGeometry {
    // Reserve fixed edge bands around all Bar/Progress content, independent of
    // the selected category or numeric margins. Keep the large outer allocation.
    edge_geometry(r, t.px_f32(1.), r.inset(t.px(24.)))
}

fn edge_geometry(r: Rect, scale: f32, text: Rect) -> GuideGeometry {
    let px = |v: f32| (v * scale).round() as i32;
    let side = px(22.);
    let edge = px(22.);
    let head = px(8.);
    let stroke = px(1.).max(1);
    GuideGeometry {
        text,
        markers: [
            Rect::new(r.center().x - head / 2, r.y, head, edge),
            Rect::new(r.center().x - head / 2, r.bottom() - edge, head, edge),
            Rect::new(r.x, r.center().y - head / 2, side, head),
            Rect::new(r.right() - side, r.center().y - head / 2, side, head),
        ],
        bands: [
            Rect::new(r.x, r.y, r.w, edge),
            Rect::new(r.x, r.bottom() - edge, r.w, edge),
            Rect::new(r.x, r.y, side, r.h),
            Rect::new(r.right() - side, r.y, side, r.h),
        ],
        boundaries: [
            Rect::new(r.x, r.y + edge, r.w, stroke),
            Rect::new(r.x, r.bottom() - edge - stroke, r.w, stroke),
            Rect::new(r.x + side, r.y, stroke, r.h),
            Rect::new(r.right() - side - stroke, r.y, stroke, r.h),
        ],
    }
}

pub(super) fn draw_margin_diagram(cx: &mut DrawCx, r: Rect, selected: usize) {
    let g = guide_geometry(r);
    let scale = r.w as f32 / 116.;
    let px = |v: f32| (v * scale).round() as i32;
    cx.fill(r, PAPER);
    draw_active_margin(cx, &g, selected, scale);
    // Original seven asymmetric lines; neither category nor numbers recompose it.
    for (i, f) in [0.86, 1., 1., 0.72, 0.86, 1., 0.66].into_iter().enumerate() {
        let width = (g.text.w as f32 * f).round() as i32;
        let x = if i == 0 || i == 4 { g.text.right() - width } else { g.text.x };
        cx.fill(Rect::new(x, g.text.y + px(i as f32 * 6.5), width, px(2.).max(1)), 0x8e);
    }
    cx.canvas.stroke_rounded_rect(r, 2. * scale, scale.max(1.), INK);
}

pub(super) fn draw_shared_preview(
    cx: &mut DrawCx,
    r: Rect,
    l: &PageLayout,
    data: &BarData,
    selected: usize,
    rtl: bool,
) {
    let t = cx.theme;
    let g = shared_guide_geometry(t, r);
    cx.fill(r, PAPER);
    draw_active_margin(cx, &g, selected, t.px_f32(1.));
    draw_content(cx, g.text, l, data, rtl, false, false);
    cx.canvas.stroke_rounded_rect(r, t.px_f32(2.), t.hairline as f32, INK);
}

fn draw_active_margin(cx: &mut DrawCx, g: &GuideGeometry, selected: usize, scale: f32) {
    for i in 0..4 {
        if i == selected || selected == 2 && i == 3 {
            cx.fill(g.bands[i], 0xe6);
            cx.fill(g.boundaries[i], INK);
            solid_arrows(cx, g.markers[i], i < 2, scale);
        }
    }
}

fn solid_arrows(cx: &mut DrawCx, r: Rect, vertical: bool, scale: f32) {
    // Original opposing horizontal direction, with filled heads for e-ink.
    // Top/Bottom use the identical shape turned through a quarter turn.
    let length = if vertical { r.h } else { r.w } as f32;
    let inset = 3.5 * scale;
    let depth = 3. * scale;
    let half = 3. * scale;
    let point = |along: f32, across: f32| {
        if vertical {
            (r.center().x as f32 + across, r.y as f32 + along)
        } else {
            (r.x as f32 + along, r.center().y as f32 + across)
        }
    };
    let stroke = (1.2 * scale).round().max(1.) as i32;
    let (x, y) = point(inset, 0.);
    cx.fill(
        if vertical {
            Rect::new(x.round() as i32 - stroke / 2, y.round() as i32, stroke, (length - 2. * inset).round() as i32)
        } else {
            Rect::new(x.round() as i32, y.round() as i32 - stroke / 2, (length - 2. * inset).round() as i32, stroke)
        },
        INK,
    );
    cx.canvas.fill_polygon(&[point(inset, 0.), point(inset + depth, -half), point(inset + depth, half)], INK);
    cx.canvas.fill_polygon(
        &[point(length - inset, 0.), point(length - inset - depth, -half), point(length - inset - depth, half)],
        INK,
    );
}
