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
/// Map the same physical margin/bar model used by the Reader into this diagram.
/// Each axis uses the actual viewport extent, not an arbitrary fixed inset.
pub(super) fn configured_geometry(r: Rect, screen: Rect, dpi: f32, layout: &PageLayout) -> (Rect, [Rect; 4]) {
    let g = layout.geometry(screen.w, screen.h, dpi);
    let x = |v| r.x + (v as f64 * r.w as f64 / screen.w as f64).round() as i32;
    let y = |v| r.y + (v as f64 * r.h as f64 / screen.h as f64).round() as i32;
    let text = Rect::new(x(g.side), y(g.top), x(screen.w - g.side) - x(g.side), y(screen.h - g.bottom) - y(g.top));
    let bands = [
        Rect::new(r.x, r.y, r.w, text.y - r.y),
        Rect::new(r.x, text.bottom(), r.w, r.bottom() - text.bottom()),
        Rect::new(r.x, text.y, text.x - r.x, text.h),
        Rect::new(text.right(), text.y, r.right() - text.right(), text.h),
    ];
    (text, bands)
}

pub(super) fn draw_configured(
    cx: &mut DrawCx,
    r: Rect,
    screen: Rect,
    layout: &PageLayout,
    data: &BarData,
    selected: Option<usize>,
    rtl: bool,
) {
    let t = cx.theme;
    let (text, bands) = configured_geometry(r, screen, t.dpi, layout);
    cx.fill(r, PAPER);
    for (i, band) in bands.into_iter().enumerate() {
        cx.fill(band, if selected == Some(i.min(2)) { ROW } else { 0xf7 });
    }
    let mut y = text.y + t.px(2.);
    for (i, f) in [0.86, 1., 1., 0.72, 0.86, 1., 0.66].into_iter().cycle().enumerate() {
        if y + t.px(2.) > text.bottom() {
            break;
        }
        let indent = if i % 4 == 0 { text.w / 10 } else { 0 };
        cx.fill(Rect::new(text.x + indent, y, ((text.w - indent) as f32 * f) as i32, t.px(2.)), SECONDARY);
        y += t.px(6.);
    }
    let g = layout.geometry(screen.w, screen.h, t.dpi);
    let map = |a: Rect| {
        Rect::new(
            r.x + (a.x as f64 * r.w as f64 / screen.w as f64).round() as i32,
            r.y + (a.y as f64 * r.h as f64 / screen.h as f64).round() as i32,
            (a.w as f64 * r.w as f64 / screen.w as f64).round() as i32,
            (a.h as f64 * r.h as f64 / screen.h as f64).round() as i32,
        )
    };
    if let Some(which) = selected {
        for (i, band) in bands.into_iter().enumerate().filter(|(i, _)| *i == which || which == 2 && *i == 3) {
            if i >= 2 {
                arrows(cx, Rect::new(band.x, band.center().y - t.px(4.), band.w, t.px(8.)));
            } else {
                let x = band.center().x;
                cx.canvas.fill_rect(Rect::new(x, band.y, t.hairline, band.h), INK);
                let size = t.px(7.).min(band.h).max(1);
                for (y, icon) in [(band.y, Icon::ChevronUp), (band.bottom() - size, Icon::ChevronDown)] {
                    cx.icon(icon, Rect::new(x - size / 2, y, size, size), size, INK);
                }
            }
        }
    }
    for (bar, area) in [(&layout.top, g.top_bar), (&layout.bottom, g.bottom_bar)] {
        if let Some(area) = area {
            let area = map(area);
            // Bars/progress occupy their own model bands. Clear dimension
            // annotations behind them so page-count text stays readable.
            cx.fill(area, PAPER);
            for (i, cell) in area.columns(3, 0).into_iter().enumerate() {
                if let Some(value) = bar.slots[i].and_then(|item| data.text(item)) {
                    cx.line(
                        &format!("{}{}", value.head, value.tail),
                        // Bar bands shrink with the real page geometry too;
                        // fixed preview type would spill past the outline.
                        t.text(TypeRole::Body).size((cell.h as f32 * 0.65).min(t.px_f32(5.))),
                        cell,
                        [HAlign::Left, HAlign::Center, HAlign::Right][i],
                    );
                }
            }
        }
    }
    if let Some(area) = g.progress_line {
        let area = map(area);
        cx.fill(area, PAPER);
        let line = Rect::new(area.x, area.center().y, area.w, t.hairline);
        cx.fill(line, DIVIDER);
        let w = line.w * data.progress.min(10000) as i32 / 10000;
        cx.fill(Rect { x: if rtl { line.right() - w } else { line.x }, w, ..line }, INK);
        if layout.chapter_marks && data.pages > 0 {
            for entry in data.toc {
                let offset = (line.w - t.hairline).max(0) * entry.page.min(data.pages) as i32 / data.pages as i32;
                let x = if rtl { line.right() - t.hairline - offset } else { line.x + offset };
                cx.fill(Rect::new(x, area.y, t.hairline, area.h), INK);
            }
        }
    }
    cx.canvas.stroke_rounded_rect(r, t.px_f32(2.), t.hairline as f32, INK);
}

pub(super) fn draw_margin_diagram(
    cx: &mut DrawCx,
    r: Rect,
    screen: Rect,
    layout: &PageLayout,
    data: &BarData,
    margin: usize,
) {
    draw_configured(cx, page_frame(r, screen), screen, layout, data, Some(margin), false);
}

/// Keep the physical page ratio inside the existing illustration allocation.
/// In particular, the portrait margin inset is not itself a landscape page.
pub(super) fn page_frame(area: Rect, screen: Rect) -> Rect {
    let (w, h) = if area.w * screen.h <= area.h * screen.w {
        (area.w, area.w * screen.h / screen.w)
    } else {
        (area.h * screen.w / screen.h, area.h)
    };
    Rect::centered(area.center(), w, h)
}
fn arrows(cx: &mut DrawCx, r: Rect) {
    let t = cx.theme;
    let edge = (r.w / 4).min(t.px(3.)).max(1);
    let cy = r.center().y;
    cx.hline(cy, r.x, r.right(), t.hairline, INK);
    for offset in 0..edge {
        cx.canvas.fill_rect(Rect::new(r.x + offset, cy - offset, t.hairline, 2 * offset + 1), INK);
        cx.canvas.fill_rect(Rect::new(r.right() - 1 - offset, cy - offset, t.hairline, 2 * offset + 1), INK);
    }
}
