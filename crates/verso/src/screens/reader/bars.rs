//! Draws the reader's top and bottom bars over the rendered page, and the
//! same bars in miniature for the Page layout sketch.
use crate::geom::Rect;
use crate::gfx::{HAlign, TextStyle};
use crate::page_layout::{Bar, LINE_MM, PageGeometry, PageLayout, ProgressLine, TICK_MM};
use crate::reader::bars::{BarData, ItemText, Need, fit};
use crate::ui::theme::{INK2, LINE, PAPER, Theme};
use crate::ui::widget::DrawCx;

/// Space kept between items in a bar.
const GAP_MM: f32 = 3.0;

/// Sizes for drawing a bar: the page's own, or the sketch's smaller ones.
#[derive(Clone, Copy, Debug)]
pub(super) struct BarStyle {
    pub text: TextStyle,
    pub gap: i32,
    pub line: i32,
    pub tick: i32,
    pub tick_w: i32,
}
impl BarStyle {
    pub fn page(t: &Theme) -> Self {
        Self {
            text: t.caption.gray(INK2),
            gap: t.mm(GAP_MM),
            line: t.mm(LINE_MM).max(2),
            tick: t.mm(TICK_MM),
            tick_w: t.hairline,
        }
    }
    /// The page's sizes scaled by `scale`, with text kept readable.
    pub fn scaled(t: &Theme, scale: f32, text: TextStyle) -> Self {
        let px = |mm: f32, min: i32| ((t.mm(mm) as f32 * scale).round() as i32).max(min);
        Self { text, gap: px(GAP_MM, 2), line: px(LINE_MM, 2), tick: px(TICK_MM, 4), tick_w: t.hairline.max(2) }
    }
}

/// Draws every bar that is on, and the progress line. Bars are part of the
/// page frame, so they cost no extra screen update.
pub fn draw(cx: &mut DrawCx, layout: &PageLayout, geometry: &PageGeometry, data: &BarData, rtl: bool) -> Option<Rect> {
    draw_status(cx, layout, geometry, data, rtl, "Not saved")
}

pub(super) fn draw_status(
    cx: &mut DrawCx,
    layout: &PageLayout,
    geometry: &PageGeometry,
    data: &BarData,
    rtl: bool,
    status: &str,
) -> Option<Rect> {
    let style = BarStyle::page(cx.theme);
    for rect in [geometry.top_bar, geometry.bottom_bar, geometry.progress_line].into_iter().flatten() {
        cx.fill(rect, PAPER);
    }
    let bars = [(&layout.top, geometry.top_bar), (&layout.bottom, geometry.bottom_bar)];
    let normal = BarData { unsaved: false, ..data.clone() };
    let slot = if data.unsaved || data.processing.is_some() {
        let available = || bars.iter().enumerate().rev().filter(|(_, (_, r))| r.is_some());
        available()
            .find_map(|(k, (bar, _))| {
                bar.slots.iter().position(|i| *i == Some(crate::page_layout::BarItem::PageTotal)).map(|i| (k, i))
            })
            .or_else(|| {
                available().find_map(|(k, (bar, _))| bar.slots.iter().position(Option::is_none).map(|i| (k, i)))
            })
            .or_else(|| available().next().map(|(k, _)| (k, 1)))
    } else {
        None
    };
    let mut unsaved = None;
    for (k, (bar, rect)) in bars.into_iter().enumerate() {
        let Some(rect) = rect else { continue };
        let mut labels = texts(bar, &normal, style.text.gray);
        if let Some((owner, i)) = slot
            && owner == k
        {
            labels[i] = Some((
                if data.unsaved {
                    ItemText::short(status.into())
                } else {
                    ItemText { processing: true, ..ItemText::short(data.processing.unwrap_or_default().into()) }
                },
                crate::ui::theme::INK,
            ));
        }
        let hit = slots(cx, &labels, rect, &style);
        if data.unsaved {
            unsaved = hit.or(unsaved);
        }
    }
    if let Some(rect) = geometry.progress_line.filter(|_| !data.pages_stale) {
        // In its strip, between the text and its bar.
        progress(cx, rect, layout.progress == ProgressLine::Bottom, layout.chapter_marks, rtl, data, &style);
    }
    unsaved
}

/// Each slot's text and gray: what the bar shows for its items.
fn texts(bar: &Bar, data: &BarData, gray: u8) -> [Option<(ItemText, u8)>; 3] {
    bar.slots.map(|slot| slot.and_then(|item| data.text(item)).map(|text| (text, gray)))
}

/// Draws three slot texts across `rect`, fitted as on the page. Text is
/// centred on `rect` vertically and clipped to it.
pub(super) fn slots(
    cx: &mut DrawCx,
    texts: &[Option<(ItemText, u8)>; 3],
    rect: Rect,
    style: &BarStyle,
) -> Option<Rect> {
    let mut widths = [(0, 0); 3];
    let icon = battery_icon_size(style);
    let lead = |text: &ItemText| match text.battery {
        Some(b) if b.charging => icon,
        Some(_) => icon + style.text.size.round() as i32 / 4,
        None => 0,
    };
    let needs: [Option<Need>; 3] = std::array::from_fn(|i| {
        let (text, _) = texts[i].as_ref()?;
        let mut width = |s: &str| if s.is_empty() { 0 } else { cx.text.width(s, style.text).ceil() as i32 };
        let (head, tail) = if text.processing {
            let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(cx.canvas.bounds()));
            (
                0,
                cx.text
                    .width(
                        &text.tail,
                        t.text(crate::ui::theme::TypeRole::Metadata)
                            .size(t.px_f32(11.))
                            .weight(crate::gfx::Weight::Medium),
                    )
                    .ceil() as i32
                    + t.px(16.),
            )
        } else if matches!(text.tail.as_str(), "Not saved" | "Layout failed") {
            let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(cx.canvas.bounds()));
            (
                0,
                (cx.text.width(&text.tail, t.text(crate::ui::theme::TypeRole::Label).size(t.px_f32(11.))).ceil()
                    as i32
                    + t.px(30.))
                .max(t.px(88.)),
            )
        } else {
            (width(&text.head), width(&text.tail) + lead(text))
        };
        widths[i] = (head, tail);
        Some(Need { min: tail, full: head + tail })
    });
    let given = fit(needs, rect.w, style.gap);
    let mut unsaved = None;
    for (i, slot) in texts.iter().enumerate() {
        let Some((text, gray)) = slot else { continue };
        let text_style = style.text.gray(*gray);
        let w = given[i];
        let x = match i {
            0 => rect.x,
            1 => rect.x + (rect.w - w) / 2,
            _ => rect.right() - w,
        };
        if text.processing {
            let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(cx.canvas.bounds()));
            let h = t.px(20.);
            // Preserve the bar allocation while containing the complete visual
            // at edge slots. Only presentation moves; document geometry stays fixed.
            let bounds = cx.canvas.bounds();
            let y = (rect.center().y - h / 2).clamp(bounds.y, (bounds.bottom() - h).max(bounds.y));
            crate::ui::widgets::feedback::processing(cx, &text.tail, Rect::new(x, y, w, h), false);
            continue;
        }
        if matches!(text.tail.as_str(), "Not saved" | "Layout failed") {
            unsaved = Some(crate::ui::widgets::recovery::persistent_label(
                cx,
                Rect::new(x, rect.y, w, rect.h),
                Some(&text.tail),
            ));
            continue;
        }
        let (head_w, tail_w) = widths[i];
        // Glyphs are clipped to the bar, not to their measured width.
        let from = |x: i32| Rect::new(x, rect.y, rect.right() - x, rect.h);
        let tail_x = if head_w + tail_w <= w {
            cx.line_measured(&text.head, text_style, from(x));
            x + head_w
        } else {
            cx.line(&text.head, text_style, Rect::new(x, rect.y, w - tail_w, rect.h), HAlign::Left);
            x + w - tail_w
        };
        if let Some(battery) = text.battery {
            cx.battery_icon(Rect::new(tail_x, rect.y + (rect.h - icon) / 2, icon, icon), battery, *gray);
        }
        cx.line_measured(&text.tail, text_style, from(tail_x + lead(text)));
    }
    unsaved
}

/// The battery icon's square: a little taller than the text.
fn battery_icon_size(style: &BarStyle) -> i32 {
    (style.text.size * 1.25).round() as i32
}

/// The progress line along one edge of `rect`, with chapter ticks if `marks`.
/// When `rtl` is true, the bar fills from the right edge and chapter ticks
/// are measured from the right edge. Ticks stay inside `rect`, which may be a
/// strip only about a tick tall.
pub(super) fn progress(
    cx: &mut DrawCx,
    rect: Rect,
    on_top_edge: bool,
    marks: bool,
    rtl: bool,
    data: &BarData,
    style: &BarStyle,
) {
    let thickness = style.line;
    let tick = style.tick.min(rect.h.max(thickness));
    let y = if on_top_edge { rect.y } else { rect.bottom() - thickness };
    cx.fill(Rect::new(rect.x, y, rect.w, thickness), LINE);
    let filled = (rect.w as f32 * data.fraction()).round() as i32;
    let fill_x = if rtl { rect.right() - filled } else { rect.x };
    cx.fill(Rect::new(fill_x, y, filled, thickness), INK2);
    let tick_y = if on_top_edge { rect.y } else { rect.bottom() - tick };
    let computed;
    let starts = match data.ticks {
        _ if !marks => &[][..],
        Some(ticks) => ticks,
        None => {
            computed = data.chapter_starts();
            &computed[..]
        }
    };
    for &start in starts {
        let offset = (rect.w as f32 * start).round() as i32;
        let x = if rtl { rect.right() - offset } else { rect.x + offset };
        cx.fill(Rect::new(x - style.tick_w / 2, tick_y, style.tick_w, tick), INK2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Position, TocEntry};
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    use crate::page_layout::BarItem;
    use crate::ui::theme::Theme;

    #[test]
    fn processing_replaces_one_measured_bar_slot_and_recovery_keeps_priority() {
        use crate::page_layout::Bar;
        for literata in [false, true] {
            let t = Theme::for_dpi(300);
            let mut text = TextRenderer::new();
            if literata {
                let p =
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Literata-Regular.ttf");
                assert!(text.set_ui_font(Some(("Literata", &p))));
            }
            let layout = PageLayout {
                bottom: Bar {
                    on: true,
                    slots: [Some(BarItem::BookTitle), Some(BarItem::PageTotal), Some(BarItem::Percent)],
                },
                ..PageLayout::default()
            };
            let geometry = layout.geometry(1236, 1648, t.dpi);
            let mut canvas = Canvas::new(1236, 1648);
            canvas.fill(PAPER);
            let (mut icons, mut hints) = (IconRenderer::default(), vec![]);
            let mut cx = DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints);
            let data = BarData {
                title: "A long title that must share its actual measured allocation",
                pages: 100,
                pages_stale: true,
                processing: Some("Updating layout…"),
                ..BarData::default()
            };
            assert_eq!(draw(&mut cx, &layout, &geometry, &data, false), None, "processing has no input target");
            let rt = t.with_reference(crate::ui::layout::ReferenceViewport::new(cx.canvas.bounds()));
            let top = (geometry.bottom_bar.unwrap().center().y - rt.px(20.) / 2).min(1648 - rt.px(20.));
            let center = geometry.bottom_bar.unwrap().center().x;
            assert!(
                (top - 2..=top + 2).any(|y| cx.canvas.gray_data()[(y * 1236 + center) as usize] < PAPER),
                "the complete processing top outline renders inside the viewport"
            );
            let bottom = top + rt.px(20.) - 1;
            assert!(bottom < 1648);
            assert!(
                (bottom - 1..=bottom).any(|y| cx.canvas.gray_data()[(y * 1236 + center) as usize] < PAPER),
                "the bottom outline is present, not clipped at the viewport edge"
            );
            if let Ok(dir) = std::env::var("VERSO_FEEDBACK_EVIDENCE") {
                crate::gfx::save_gray_png(
                    &std::path::Path::new(&dir).join(format!("bar-processing-{literata}.png")),
                    1236,
                    1648,
                    cx.canvas.gray_data(),
                )
                .unwrap();
            }
            assert!(
                draw(&mut cx, &layout, &geometry, &BarData { unsaved: true, ..data }, false).is_some(),
                "accepted unsaved entry owns the slot and its input"
            );
        }
    }

    /// Renders the bars on a blank 600 × 800 page at 150 dpi.
    fn render(layout: &PageLayout, title: &str) -> (Vec<u8>, PageGeometry) {
        render_dir(layout, title, false)
    }

    fn render_dir(layout: &PageLayout, title: &str, rtl: bool) -> (Vec<u8>, PageGeometry) {
        let t = Theme::for_dpi(150);
        let mut canvas = Canvas::new(600, 800);
        canvas.fill(PAPER);
        let toc: Vec<_> = [(title, 2), ("Two", 10)]
            .into_iter()
            .map(|(title, page)| TocEntry {
                title: title.into(),
                level: 1,
                page,
                position: Position("sample-destination".into()),
                y: None,
            })
            .collect();
        let data = BarData {
            toc: &toc,
            title: "Dune",
            author: "Frank Herbert",
            page: 4,
            pages: 20,
            progress: 2500,
            battery: Some(crate::platform::Battery { percent: 50, charging: false }),
            ..BarData::default()
        };
        let geometry = layout.geometry(600, 800, t.dpi);
        let (mut text, mut icons) = (TextRenderer::new(), IconRenderer::default());
        let _ =
            draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]), layout, &geometry, &data, rtl);
        (canvas.gray_data().to_vec(), geometry)
    }
    fn ink(pixels: &[u8], r: Rect) -> usize {
        (r.y..r.bottom())
            .flat_map(|y| (r.x..r.right()).map(move |x| pixels[y as usize * 600 + x as usize]))
            .filter(|&p| p < PAPER)
            .count()
    }

    #[test]
    fn bars_draw_only_inside_their_rects() {
        let mut layout = PageLayout::default();
        layout.top.on = true;
        layout.top.slots = [Some(BarItem::BookTitle), Some(BarItem::PageTotal), Some(BarItem::Author)];
        layout.progress = ProgressLine::Bottom;
        let (pixels, g) = render(&layout, "One");
        let (top, bottom, strip) = (g.top_bar.unwrap(), g.bottom_bar.unwrap(), g.progress_line.unwrap());
        let all = ink(&pixels, Rect::new(0, 0, 600, 800));
        assert!(ink(&pixels, top) > 0 && ink(&pixels, bottom) > 0);
        assert_eq!(all, ink(&pixels, top) + ink(&pixels, bottom) + ink(&pixels, strip), "nothing outside the bars");
        // The progress line runs along its strip's top edge, a quarter filled,
        // and its chapter ticks stay in the strip, above the bar's text.
        let line = |x| pixels[strip.y as usize * 600 + x as usize];
        assert_eq!(line(strip.x + strip.w / 8), INK2);
        assert_eq!(line(strip.x + strip.w * 3 / 4), LINE);
        assert_eq!(strip.bottom(), bottom.y);
        // A tick at the second chapter (page 10 of 20) fills the strip.
        let tick_y = (strip.bottom() - 1) as usize;
        assert_eq!(pixels[tick_y * 600 + (strip.x + strip.w / 2) as usize], INK2);
        // Without chapter marks the line is plain and its strip only the line.
        layout.chapter_marks = false;
        let (plain, g) = render(&layout, "One");
        let strip = g.progress_line.unwrap();
        assert_eq!(strip.bottom(), g.bottom_bar.unwrap().y);
        assert!((strip.y..strip.bottom()).all(|y| plain[y as usize * 600 + (strip.x + strip.w / 8) as usize] == INK2));
        assert_eq!(ink(&plain, strip), strip.w as usize * strip.h as usize, "no ticks, just the line");
    }

    /// Draws only a battery item in the bottom bar's right slot at 300 dpi.
    fn battery_bar(battery: Option<crate::platform::Battery>) -> (Vec<u8>, Rect) {
        let t = Theme::for_dpi(300);
        let (w, h) = (1272, 1696);
        let mut canvas = Canvas::new(w, h);
        canvas.fill(PAPER);
        let mut layout = PageLayout::default();
        layout.bottom.slots = [None, None, Some(BarItem::Battery)];
        layout.progress = ProgressLine::Off;
        let data = BarData { pages: 20, battery, ..BarData::default() };
        let geometry = layout.geometry(w as i32, h as i32, t.dpi);
        let (mut text, mut icons) = (TextRenderer::new(), IconRenderer::default());
        let _ = draw(
            &mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]),
            &layout,
            &geometry,
            &data,
            false,
        );
        (canvas.gray_data().to_vec(), geometry.bottom_bar.unwrap())
    }

    #[test]
    fn the_battery_shows_an_icon_filled_to_its_level_or_a_bolt() {
        use crate::platform::Battery;
        let ink = |pixels: &[u8], r: Rect| {
            (r.y..r.bottom())
                .flat_map(|y| (r.x..r.right()).map(move |x| pixels[y as usize * 1272 + x as usize]))
                .filter(|&p| p < PAPER)
                .count()
        };
        let (empty, bar) = battery_bar(None);
        assert_eq!(ink(&empty, bar), 0, "no battery reading, nothing drawn");
        let (low, _) = battery_bar(Some(Battery { percent: 10, charging: false }));
        let (full, _) = battery_bar(Some(Battery { percent: 100, charging: false }));
        let (charging, _) = battery_bar(Some(Battery { percent: 100, charging: true }));
        assert!(ink(&full, bar) > ink(&low, bar), "the fill follows the level");
        assert_eq!(charging, battery_bar(Some(Battery { percent: 17, charging: true })).0);
        assert_ne!(full, charging, "charging shows the bolt instead");
        // The icon sits before the text, inside the bar, right-aligned with it.
        let text_w = TextRenderer::new().width("100%", Theme::for_dpi(300).caption).ceil() as i32;
        let icon_area = Rect::new(bar.x, bar.y, bar.w - text_w, bar.h);
        assert!(ink(&full, icon_area) > 0);
        assert_eq!(ink(&full, bar), ink(&full, Rect::new(0, 0, 1272, 1696)), "nothing outside the bar");
    }

    #[test]
    fn a_long_chapter_title_keeps_its_pages_left_and_the_percent() {
        let mut layout = PageLayout::default();
        layout.bottom.slots = [Some(BarItem::ChapterPagesLeft), None, Some(BarItem::Percent)];
        layout.progress = ProgressLine::Off;
        let short = render(&layout, "One").0;
        let long = render(&layout, &"A very long chapter title ".repeat(8)).0;
        let g = layout.geometry(600, 800, 150.0);
        let bar = g.bottom_bar.unwrap();
        // The percent is untouched; the title is cut short rather than overflowing it.
        let percent = TextRenderer::new().width("25%", Theme::for_dpi(150).caption).ceil() as i32;
        let right = Rect::new(bar.right() - percent, bar.y, percent, bar.h);
        let column = |p: &[u8]| {
            (right.y..right.bottom())
                .flat_map(|y| (right.x..right.right()).map(move |x| p[(y * 600 + x) as usize]))
                .collect::<Vec<_>>()
        };
        assert_eq!(column(&short), column(&long));
        // The pages left stay whole, just before the percent.
        let gap = Theme::for_dpi(150).mm(GAP_MM);
        let before = Rect::new(bar.right() - percent - gap - 10, bar.y, 10, bar.h);
        assert!(ink(&long, before) > 0, "the tail ends one gap before the percent");
        // The middle of the bar is used by the long title only.
        let middle = Rect::new(bar.x + bar.w / 2, bar.y, bar.w / 8, bar.h);
        assert_eq!(ink(&short, middle), 0);
        assert!(ink(&long, middle) > 0);
        let off = PageLayout { bottom: Bar::default(), progress: ProgressLine::Off, ..PageLayout::default() };
        assert!(render(&off, "One").0.iter().all(|&p| p == PAPER), "no bars, no ink");
    }

    #[test]
    fn a_line_without_its_bar_draws_only_in_its_strip() {
        let layout = PageLayout { bottom: Bar::default(), ..PageLayout::default() };
        let (pixels, g) = render(&layout, "One");
        let strip = g.progress_line.unwrap();
        assert_eq!(ink(&pixels, strip), ink(&pixels, Rect::new(0, 0, 600, 800)), "nothing outside the strip");
        // The line on the strip's top edge, a tick at the second chapter hanging below it.
        assert_eq!(pixels[strip.y as usize * 600 + (strip.x + strip.w / 8) as usize], INK2);
        assert_eq!(pixels[(strip.bottom() - 1) as usize * 600 + (strip.x + strip.w / 2) as usize], INK2);
    }

    #[test]
    fn rtl_progress_fills_and_marks_chapters_from_the_right_edge() {
        let t = Theme::for_dpi(150);
        let mut canvas = Canvas::new(600, 800);
        canvas.fill(PAPER);
        let strip = Rect::new(40, 740, 520, 12);
        let ticks = [0.25];
        let data = BarData { page: 4, pages: 20, progress: 2500, ticks: Some(&ticks), ..BarData::default() };
        let style = BarStyle::page(&t);
        let (mut text, mut icons) = (TextRenderer::new(), IconRenderer::default());
        progress(
            &mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]),
            strip,
            true,
            true,
            true,
            &data,
            &style,
        );
        let pixels = canvas.gray_data();
        let line = |x: i32| pixels[strip.y as usize * 600 + x as usize];
        // Quarter filled from the right edge: right eighth is INK2, left eighth is LINE.
        assert_eq!(line(strip.right() - strip.w / 8), INK2);
        assert_eq!(line(strip.x + strip.w / 8), LINE);
        // Chapter tick at 25% sits 25% from the right edge, not from the left.
        let tick_y = (strip.y + style.line + 1) as usize;
        assert_eq!(pixels[tick_y * 600 + (strip.right() - strip.w / 4) as usize], INK2);
        assert_eq!(pixels[tick_y * 600 + (strip.x + strip.w / 4) as usize], PAPER);
    }
}
