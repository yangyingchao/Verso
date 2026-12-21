//! A row of choices in a pill outline; the selected one is an inset dark pill.

use crate::geom::Rect;
use crate::gfx::{HAlign, Icon};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, INK_FILL, INK3, LINE, PAPER, Theme};
use crate::ui::widget::DrawCx;

/// Space each side of a segment's label.
const LABEL_PAD_MM: f32 = 1.0;
/// Inset of the selected dark pill inside its segment.
const PILL_INSET_MM: f32 = 0.7;
/// Labels shrink together down to this much of their size to fit.
const MIN_SHRINK: f32 = 0.8;
/// Single words may shrink further down to this much of their size so they
/// stay on one line rather than breaking mid-word.
#[cfg(test)]
const MIN_WORD_SHRINK: f32 = 0.65;

fn label_pad(t: &Theme) -> i32 {
    t.mm(LABEL_PAD_MM.max(PILL_INSET_MM)) + t.border / 2
}

pub enum Segment {
    Text(String),
    Icon(Icon),
    /// A frozen choice tile with an icon and a complete measured label.
    IconText(Icon, String),
    /// Draws its own picture in the segment, in the given gray.
    Glyph(fn(&mut DrawCx, Rect, u8)),
    /// A highlight colour's sample (`DrawCx::swatch`).
    Swatch(crate::gfx::Tint),
}

pub struct Segmented {
    pub items: Vec<Segment>,
    pub selected: usize,
    /// Optional dot indicator on an unselected segment (e.g. an available update).
    pub dot: Option<usize>,
    /// Segments drawn gray that ignore taps.
    pub disabled: Vec<usize>,
    /// Segments share the pill proportionally to label length rather than equally.
    proportional: bool,
    foundation: bool,
    control_gap: i32,
    vertical: bool,
    rect: Rect,
    /// The segment the current touch started on.
    down_on: Option<usize>,
}

fn draw_tab_icon(cx: &mut DrawCx, icon: Icon, r: Rect, size: i32, gray: u8) {
    if icon == Icon::TextSize {
        let style = cx
            .theme
            .text(crate::ui::theme::TypeRole::Value)
            .family(crate::gfx::Family::Serif)
            .size(cx.theme.px(10.0) as f32)
            .leading(1.0)
            .tracking(-0.03)
            .gray(gray);
        cx.line("Aa", style, r.center_box(size, size), HAlign::Center);
    } else {
        cx.icon(icon, r, size, gray);
    }
}

impl Segmented {
    pub fn new(items: Vec<Segment>, selected: usize) -> Self {
        Self {
            items,
            selected,
            dot: None,
            disabled: Vec::new(),
            proportional: false,
            foundation: false,
            control_gap: 0,
            vertical: false,
            rect: Rect::default(),
            down_on: None,
        }
    }

    pub fn texts(labels: &[&str], selected: usize) -> Self {
        Self::new(labels.iter().map(|s| Segment::Text((*s).to_owned())).collect(), selected)
    }

    pub fn control(labels: &[&str], selected: usize) -> Self {
        Self { foundation: true, ..Self::texts(labels, selected) }
    }

    /// Place only a whole measured group; a false result leaves no live targets.
    pub fn place_control(&mut self, rect: Rect, t: &Theme, text: &mut crate::gfx::TextRenderer) -> bool {
        self.down_on = None;
        if rect.w < self.measured_width(t, text) || rect.h < t.px(24.0) {
            self.rect = Rect::default();
            return false;
        }
        self.control_gap = t.px(8.0);
        self.place(rect);
        true
    }

    /// Measured equal-column width; the host wraps/recomposes the entire group.
    pub fn measured_width(&self, t: &Theme, text: &mut crate::gfx::TextRenderer) -> i32 {
        let widest = self
            .items
            .iter()
            .map(|item| match item {
                Segment::Text(s) | Segment::IconText(_, s) => {
                    text.width(s, t.text(crate::ui::theme::TypeRole::Label)).ceil() as i32
                        + if matches!(item, Segment::IconText(_, _)) {
                            match item {
                                Segment::IconText(icon, _) => super::button::control_icon_size(t, *icon) + t.px(8.0),
                                _ => 0,
                            }
                        } else {
                            0
                        }
                }
                _ => t.icon_small,
            })
            .max()
            .unwrap_or(0);
        let n = self.items.len() as i32;
        n * (widest + 2 * t.px(8.0)).max(t.px(24.0)) + (n - 1).max(0) * t.px(8.0)
    }

    /// Gives longer labels wider segments instead of equal columns.
    pub fn proportional(mut self) -> Self {
        self.proportional = true;
        self
    }

    pub fn is_proportional(&self) -> bool {
        self.proportional
    }

    pub fn place(&mut self, rect: Rect) {
        self.rect = rect;
    }

    /// Navigation tabs retain the same selection/input owner, with an edge
    /// indicator rather than a filled choice tile. The host reserves each target.
    pub fn place_tabs(&mut self, rect: Rect, vertical: bool) {
        self.vertical = vertical;
        self.rect = rect;
        self.control_gap = 0;
    }

    pub fn draw_tabs(&self, cx: &mut DrawCx) {
        use crate::ui::theme::{SECONDARY, TypeRole};
        let t = cx.theme;
        for (i, (r, item)) in self.segments().zip(&self.items).enumerate() {
            let selected = i == self.selected;
            let fg = if selected { INK } else { SECONDARY };
            let style = t.text(TypeRole::Label).gray(fg).leading(1.0).weight(if selected {
                crate::gfx::Weight::SemiBold
            } else {
                crate::gfx::Weight::Regular
            });
            match item {
                Segment::Text(label) => cx.line(label, style, r, HAlign::Center),
                Segment::IconText(icon, label) => {
                    let iw = t.px(16.0);
                    if self.vertical {
                        draw_tab_icon(cx, *icon, Rect { y: r.y + t.px(14.0), h: t.px(16.0), ..r }, iw, fg);
                        cx.line(label, style, Rect { y: r.y + t.px(36.0), h: t.px(14.0), ..r }, HAlign::Center);
                    } else {
                        let w = cx.text.width(label, style).ceil() as i32;
                        let x = r.center().x - (iw + t.px(8.0) + w) / 2;
                        draw_tab_icon(cx, *icon, Rect::new(x, r.y, iw, r.h), iw, fg);
                        cx.line(label, style, Rect::new(x + iw + t.px(8.0), r.y, w + 1, r.h), HAlign::Left);
                    }
                }
                _ => {}
            }
            if selected {
                let line = if self.vertical {
                    Rect::new(r.right() - t.px(2.0), r.y + t.px(10.0), t.px(2.0), r.h - t.px(20.0))
                } else {
                    Rect::new(r.x, r.bottom() - t.px(2.0), r.w, t.px(2.0))
                };
                cx.fill(line, INK);
            }
        }
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// Each segment's rect, in order.
    pub fn segments(&self) -> impl Iterator<Item = Rect> + Clone + '_ {
        let n = self.items.len();
        let weight = |item: &Segment| match item {
            Segment::Text(s) if self.proportional => s.chars().count() as i32 + 4,
            _ => 6,
        };
        let total: i32 = if self.proportional { self.items.iter().map(weight).sum() } else { 0 };
        let mut acc = 0;
        self.items.iter().enumerate().map(move |(i, item)| {
            if self.vertical {
                return Rect::new(
                    self.rect.x,
                    self.rect.y + self.rect.h * i as i32 / n as i32,
                    self.rect.w,
                    self.rect.h * (i as i32 + 1) / n as i32 - self.rect.h * i as i32 / n as i32,
                );
            }
            if !self.proportional {
                return self.rect.column(n, if self.foundation { self.control_gap } else { 0 }, i);
            }
            let x0 = self.rect.x + self.rect.w * acc / total;
            acc += weight(item);
            let x1 = self.rect.x + self.rect.w * acc / total;
            Rect::new(x0, self.rect.y, x1 - x0, self.rect.h)
        })
    }

    fn segment_at(&self, p: crate::geom::Point) -> Option<usize> {
        if self.rect.is_empty() {
            return None;
        }
        self.segments().position(|r| r.contains(p)).filter(|i| !self.disabled.contains(i))
    }

    /// Snapshot for hosts that invalidate only visible state changes.
    pub fn visual_state(&self) -> (usize, Option<usize>) {
        (self.selected, self.down_on)
    }

    /// Returns the newly selected index when a different segment is tapped.
    pub fn on_gesture(&mut self, g: &Gesture) -> Option<usize> {
        match *g {
            Gesture::Down(p) => self.down_on = self.segment_at(p),
            Gesture::Tap(p) | Gesture::End(p) => {
                let (start, end) = (self.down_on.take(), self.segment_at(p));
                if let Some(i) = start.filter(|&i| Some(i) == end && i != self.selected) {
                    self.selected = i;
                    return Some(i);
                }
            }
            Gesture::Move(_) | Gesture::Swipe { .. } | Gesture::Cancel(_) => self.down_on = None,
            Gesture::LongPress(_) => {}
        }
        None
    }

    /// Returns the segment a tap lands on, the selected one included,
    /// without selecting it: for choices that a second tap clears (pass
    /// `items.len()` as `selected` for none).
    pub fn tapped(&mut self, g: &Gesture) -> Option<usize> {
        match *g {
            Gesture::Down(p) => self.down_on = self.segment_at(p),
            Gesture::Tap(p) | Gesture::End(p) => {
                let (start, end) = (self.down_on.take(), self.segment_at(p));
                return start.filter(|&i| Some(i) == end);
            }
            Gesture::Move(_) | Gesture::Swipe { .. } | Gesture::Cancel(_) => self.down_on = None,
            Gesture::LongPress(_) => {}
        }
        None
    }

    /// Whether `label` shows whole in a segment of `size`, shrunk and
    /// wrapped as far as `draw` goes. For fit tests.
    #[cfg(test)]
    pub fn label_fits(t: &Theme, text: &mut crate::gfx::TextRenderer, label: &str, size: Rect) -> bool {
        let w = (size.w - 2 * label_pad(t)) as f32;
        let mut style = t.button;
        let min_size = (t.button.size * MIN_WORD_SHRINK).floor().max(1.0);
        let fit = w / text.width(label, style).max(1.0);
        let word_fit = label.split_whitespace().map(|word| w / text.width(word, style).max(1.0)).fold(1.0f32, f32::min);
        let scale = fit.max(MIN_SHRINK).min(word_fit);
        if scale < 1.0 {
            style.size = (style.size * scale).floor().max(min_size);
        }
        while style.size > min_size && label.split_whitespace().any(|word| text.width(word, style) > w) {
            style.size -= 1.0;
        }
        let (wrapped_w, h) = text.measure(label, style, Some(w));
        label.split_whitespace().all(|word| text.width(word, style) <= w) && wrapped_w <= w && h <= size.h as f32
    }

    /// Unified outlined single-choice group, using the foundation input owner.
    /// Internal segment edges stay square; only the shared outside has corners.
    pub fn draw_joined(&self, cx: &mut DrawCx) {
        self.draw_joined_group(cx, true);
    }

    /// Choices that share their popup's existing outer boundary.
    pub fn draw_joined_in_popup(&self, cx: &mut DrawCx) {
        self.draw_joined_group(cx, false);
    }

    fn draw_joined_group(&self, cx: &mut DrawCx, outer_border: bool) {
        let t = cx.theme;
        let radius = if outer_border { t.px_f32(3.) } else { 0. };
        cx.canvas.fill_rounded_rect(self.rect, radius, PAPER);
        for (i, (r, item)) in self.segments().zip(&self.items).enumerate() {
            let active = i == self.selected || self.down_on == Some(i);
            if active {
                cx.canvas.fill_rounded_rect(r, radius, INK_FILL);
                let edge = if i == 0 {
                    Rect::new(r.right() - t.px(3.), r.y, t.px(3.), r.h)
                } else {
                    Rect::new(r.x, r.y, t.px(3.), r.h)
                };
                cx.fill(edge, INK_FILL);
            }
            if i > 0 {
                cx.fill(Rect::new(r.x, r.y, t.hairline, r.h), INK);
            }
            if let Segment::Text(label) = item {
                cx.line(
                    label,
                    t.text(crate::ui::theme::TypeRole::Label)
                        .size(t.px_f32(12.))
                        .weight(if active { crate::gfx::Weight::SemiBold } else { crate::gfx::Weight::Regular })
                        .gray(if active { PAPER } else { INK }),
                    r,
                    HAlign::Center,
                );
            }
        }
        if outer_border {
            cx.canvas.stroke_rounded_rect(self.rect, radius, t.px_f32(1.), INK);
        }
    }

    pub fn draw(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        if self.foundation {
            if self.rect.is_empty() {
                return;
            }
            use crate::ui::theme::{DISABLED_BORDER, DISABLED_TEXT, ROW, RULE, TypeRole};
            for (i, (target, item)) in self.segments().zip(&self.items).enumerate() {
                let disabled = self.disabled.contains(&i);
                let selected = i == self.selected;
                let pressed = self.down_on == Some(i) && !disabled;
                let r = target;
                let fill = if disabled {
                    PAPER
                } else if selected || pressed {
                    INK_FILL
                } else {
                    ROW
                };
                let fg = if disabled {
                    DISABLED_TEXT
                } else if selected || pressed {
                    PAPER
                } else {
                    INK
                };
                cx.canvas.fill_rounded_rect(r, t.control_radius(), fill);
                cx.canvas.stroke_rounded_rect(
                    r,
                    t.control_radius(),
                    t.hairline as f32,
                    if disabled {
                        DISABLED_BORDER
                    } else if selected || pressed {
                        INK_FILL
                    } else {
                        RULE
                    },
                );
                if pressed {
                    cx.hint(r, crate::platform::RefreshMode::Fast);
                }
                match item {
                    Segment::Text(s) => {
                        cx.line(s, t.text(TypeRole::Label).gray(fg), r.inset_xy(t.px(8.0), 0), HAlign::Center)
                    }
                    Segment::IconText(icon, label) => {
                        let style = t.text(TypeRole::Label).gray(fg);
                        let w = cx.text.width(label, style).ceil() as i32;
                        let icon_size = super::button::control_icon_size(t, *icon);
                        let x = r.center().x - (icon_size + t.px(8.0) + w) / 2;
                        cx.icon(*icon, Rect::new(x, r.y, icon_size, r.h), icon_size, fg);
                        cx.line(label, style, Rect::new(x + icon_size + t.px(8.0), r.y, w + 1, r.h), HAlign::Left);
                    }
                    Segment::Icon(icon) => cx.icon(*icon, r, t.icon_small, fg),
                    Segment::Glyph(draw) => draw(cx, r, fg),
                    Segment::Swatch(tint) => cx.swatch(r.center_box(t.px(34.0), t.icon_small), *tint, fg),
                }
            }
            return;
        }
        let radius = self.rect.h as f32 / 2.0;
        cx.canvas.fill_rounded_rect(self.rect, radius, PAPER);
        let segs = self.segments();
        let n = self.items.len();
        // Labels shrink together, down to 80%, rather than being cut short
        // (five tabs on a 600 px wide screen). Past that they wrap at spaces
        // instead: five choices in a column on a 6" screen held sideways.
        // Single words shrink further if needed so they never break mid-word.
        let pad = label_pad(t);
        let inset = t.mm(PILL_INSET_MM);
        let div_inset = self.rect.h / 4;
        let mut style = t.button;
        let fit = segs
            .clone()
            .zip(&self.items)
            .filter_map(|(seg, item)| match item {
                Segment::Text(s) => Some((seg.w - 2 * pad) as f32 / cx.text.width(s, style).max(1.0)),
                _ => None,
            })
            .fold(1.0f32, f32::min);
        let word_fit = segs
            .clone()
            .zip(&self.items)
            .filter_map(|(seg, item)| match item {
                Segment::Text(s) => {
                    let w = (seg.w - 2 * pad) as f32;
                    s.split_whitespace().map(|word| w / cx.text.width(word, style).max(1.0)).reduce(f32::min)
                }
                _ => None,
            })
            .fold(1.0f32, f32::min);
        let scale = fit.max(MIN_SHRINK).min(word_fit);
        if scale < 1.0 {
            style.size = (style.size * scale).floor().max(1.0);
        }
        // Font metrics aren't strictly linear in size: step down if a word
        // still overflows after flooring.
        while style.size > 1.0
            && segs.clone().zip(&self.items).any(|(seg, item)| match item {
                Segment::Text(s) => {
                    let w = (seg.w - 2 * pad) as f32;
                    s.split_whitespace().any(|word| cx.text.width(word, style) > w)
                }
                _ => false,
            })
        {
            style.size -= 1.0;
        }
        for (i, (seg, item)) in segs.clone().zip(&self.items).enumerate() {
            let selected = i == self.selected;
            let fg = if selected {
                let pill = seg.inset(inset);
                cx.canvas.fill_rounded_rect(pill, pill.h as f32 / 2.0, INK_FILL);
                PAPER
            } else {
                // A divider, unless the neighbour on the left is selected.
                if i > 0 && i != self.selected + 1 {
                    cx.fill(
                        Rect::new(seg.x - t.hairline / 2, seg.y + div_inset, t.hairline, seg.h - 2 * div_inset),
                        LINE,
                    );
                }
                if self.disabled.contains(&i) { INK3 } else { INK }
            };
            match item {
                Segment::Text(s) => {
                    let inner = seg.inset_xy(pad, 0);
                    if cx.text.width(s, style) > inner.w as f32 {
                        cx.paragraph(s, style.gray(fg), inner, HAlign::Center);
                    } else {
                        cx.line(s, style.gray(fg), inner, HAlign::Center);
                    }
                }
                Segment::IconText(icon, label) => {
                    cx.icon(*icon, seg, t.icon_small, fg);
                    cx.line(label, style.gray(fg), seg, HAlign::Right);
                }
                Segment::Icon(icon) => cx.icon(*icon, seg, t.icon_small, fg),
                Segment::Glyph(draw) => draw(cx, seg, fg),
                Segment::Swatch(tint) => {
                    // A strip of the colour, like a short highlighted word:
                    // a small square read poorly where the colour is the
                    // only thing a segment shows.
                    let (w, h) = (t.mm(9.0).min(seg.w - 2 * pad), t.icon_small);
                    let c = seg.center();
                    cx.swatch(Rect::new(c.x - w / 2, c.y - h / 2, w, h), *tint, fg);
                }
            }
            if self.dot == Some(i) && !selected {
                let r = t.mm(0.8) as f32;
                let dot_inset = t.mm(2.0) as f32;
                let x_inset = if i + 1 == n { dot_inset.max(radius * 0.7) } else { dot_inset };
                cx.canvas.fill_circle(seg.right() as f32 - x_inset, seg.y as f32 + dot_inset, r, INK);
            }
        }
        cx.canvas.stroke_rounded_rect(self.rect, radius, t.border as f32, INK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;

    fn control() -> Segmented {
        let mut s = Segmented::texts(&["Recent", "Title", "Author"], 0);
        s.place(Rect::new(0, 0, 300, 100));
        s
    }

    #[test]
    fn tapping_a_segment_selects_it() {
        let mut s = control();
        let p = Point::new(150, 50);
        s.on_gesture(&Gesture::Down(p));
        assert_eq!(s.on_gesture(&Gesture::Tap(p)), Some(1));
        assert_eq!(s.selected, 1);
        // Tapping the selected one again reports nothing.
        s.on_gesture(&Gesture::Down(p));
        assert_eq!(s.on_gesture(&Gesture::Tap(p)), None);
    }

    #[test]
    fn hits_the_right_segment() {
        let mut s = control();
        for (x, want) in [(5, None), (120, Some(1)), (299, Some(2))] {
            let mut s2 = control();
            let p = Point::new(x, 50);
            s2.on_gesture(&Gesture::Down(p));
            assert_eq!(s2.on_gesture(&Gesture::Tap(p)), want, "x = {x}");
        }
        s.on_gesture(&Gesture::Down(Point::new(400, 50)));
        assert_eq!(s.on_gesture(&Gesture::Tap(Point::new(400, 50))), None, "outside");
    }

    #[test]
    fn pill_padding_fits_and_hits_across_screens() {
        let mut text = crate::gfx::TextRenderer::new();
        for (w, _, dpi) in crate::ui::fit::SCREENS {
            let t = Theme::for_dpi(dpi);
            // 5-option full-width row (Settings) plus disabled segment.
            let labels = ["Every", "6", "12", "24", "Never"];
            let mut s = Segmented::texts(&labels, 0);
            s.disabled = vec![3];
            let rect = Rect::new(t.margin, 0, w - 2 * t.margin, t.button_h);
            s.place(rect);
            let segs: Vec<_> = s.segments().collect();
            for (label, seg) in labels.iter().zip(&segs) {
                assert!(Segmented::label_fits(&t, &mut text, label, *seg), "{label:?} at {w}px/{dpi}dpi");
            }
            for (i, seg) in segs.iter().enumerate().skip(1) {
                let p = seg.center();
                s.on_gesture(&Gesture::Down(p));
                let want = if i == 3 { None } else { Some(i) };
                assert_eq!(s.on_gesture(&Gesture::Tap(p)), want, "seg {i} at {w}px/{dpi}dpi");
            }
            // Narrow 2-option choice (PopupMenu).
            let mut popup = Segmented::texts(&["Tiles", "List"], 0);
            popup.place(Rect::new(0, 0, t.mm(44.0), t.button_h));
            for (label, seg) in ["Tiles", "List"].iter().zip(popup.segments()) {
                assert!(Segmented::label_fits(&t, &mut text, label, seg), "popup {label:?} at {dpi}dpi");
            }
            let right = popup.segments().nth(1).unwrap().center();
            popup.on_gesture(&Gesture::Down(right));
            assert_eq!(popup.on_gesture(&Gesture::Tap(right)), Some(1));
        }
    }

    #[test]
    fn draws_inset_pill_and_line_dividers() {
        let t = Theme::for_dpi(300);
        let (mut canvas, mut text, mut icons) =
            (crate::gfx::Canvas::new(700, 200), crate::gfx::TextRenderer::new(), crate::gfx::IconRenderer::default());
        let mut s = Segmented::texts(&["A", "B", "C"], 0);
        s.dot = Some(2);
        let rect = Rect::new(20, 20, 600, t.button_h);
        s.place(rect);
        s.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));

        let at = |x: i32, y: i32| canvas.gray_data()[y as usize * 700 + x as usize];
        let segs: Vec<_> = s.segments().collect();
        let inset = t.mm(PILL_INSET_MM);
        // Outer border is INK, gap between border and selected pill is PAPER, pill body is INK_FILL.
        assert_eq!(at(rect.center().x, rect.y + 1), INK);
        assert_eq!(at(segs[0].center().x, segs[0].y + t.border + 1), PAPER);
        assert_eq!(at(segs[0].center().x, segs[0].y + inset + 4), INK_FILL);
        // Divider omitted next to selected segment 0, drawn in LINE at 25% inset between 1 and 2.
        assert_eq!(at(segs[1].x, rect.center().y), PAPER);
        assert_eq!(at(segs[2].x, rect.center().y), LINE);
        assert_eq!(at(segs[2].x, rect.y + rect.h / 4 - 2), PAPER);
        s.draw_joined(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
        let at = |x: i32, y: i32| canvas.gray_data()[y as usize * 700 + x as usize];
        assert_eq!(
            at(segs[0].center().x, rect.y + t.px(2.)),
            INK_FILL,
            "joined selected segment has no inset pill gap"
        );
        assert_eq!(
            at(segs[1].center().x, rect.y + t.px(2.)),
            PAPER,
            "unselected segment keeps the normal white surface"
        );
        assert_eq!(at(segs[1].x, rect.center().y), INK, "one shared divider");
    }

    #[test]
    fn proportional_segments_fit_auto_rotate_on_oasis1() {
        let t = Theme::for_dpi(300);
        let mut text = crate::gfx::TextRenderer::new();
        let labels = crate::store::AutoRotate::ALL.map(crate::store::AutoRotate::label);
        for (x, w) in [(59, 606), (300, 647)] {
            let mut s = Segmented::texts(&labels, 0).proportional();
            let rect = Rect::new(x, 100, w, t.target);
            s.place(rect);
            let segs: Vec<_> = s.segments().collect();
            assert_eq!(segs.len(), labels.len());
            assert_eq!(segs[0].x, rect.x);
            assert_eq!(segs.last().unwrap().right(), rect.right());
            for pair in segs.windows(2) {
                assert_eq!(pair[0].right(), pair[1].x);
            }
            for (label, seg) in labels.iter().zip(&segs) {
                assert!(Segmented::label_fits(&t, &mut text, label, *seg), "{label:?} in {}x{}", seg.w, seg.h);
            }
        }
    }

    #[test]
    fn single_word_shrinks_to_stay_on_one_line_and_rejects_unreadable_words() {
        let mut text = crate::gfx::TextRenderer::new();
        // 5-option row in one column of a 2-column 6" landscape Settings page
        // (800x600 @ 167 dpi and 1448x1072 @ 300 dpi).
        for (w, dpi) in [(800, 167), (1448, 300)] {
            let t = Theme::for_dpi(dpi);
            let col_w = (w - 2 * t.margin - t.mm(6.0)) / 2;
            let labels = ["Never", "10%+", "20%+", "30%+", "Always"];
            let mut s = Segmented::texts(&labels, 0);
            s.place(Rect::new(0, 0, col_w, t.button_h));
            for (label, seg) in labels.iter().zip(s.segments()) {
                assert!(Segmented::label_fits(&t, &mut text, label, seg), "{label:?} at {w}px/{dpi}dpi");
            }
            let seg = s.segments().next().unwrap();
            assert!(
                !Segmented::label_fits(&t, &mut text, "Automatically", seg),
                "overly long single word rejected at {w}px/{dpi}dpi"
            );
        }
    }
}
