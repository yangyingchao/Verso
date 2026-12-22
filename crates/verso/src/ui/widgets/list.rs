//! A list of rows split into pages (no scrolling on e-ink). Rows span the
//! full width of the list; their text is inset by the screen margin.

use crate::geom::{Point, Rect};
use crate::gfx::{HAlign, Icon, Weight};
use crate::platform::RefreshMode;
use crate::ui::gesture::Gesture;
use crate::ui::layout::Paging;
use crate::ui::theme::{INK, INK_FILL, INK2, INK3, LINE, PAPER, Theme};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::toggle::{Toggle, draw_pill};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Accessory {
    None,
    Chevron,
    Check,
    Toggle(bool),
    /// Up and down buttons for reordering; a false side is drawn faint and
    /// ignores taps. Needs `List::slot`.
    Reorder {
        up: bool,
        down: bool,
    },
}

/// Something tappable before the label. Needs `List::slot`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lead {
    None,
    /// A filled circle with a 1-based position, or an empty circle for an
    /// item without one.
    Rank(Option<usize>),
    /// A rank circle with a position that can't change: drawn like
    /// `Rank`, it ignores taps.
    Pinned(usize),
    /// A small triangle for a row with rows under it: pointing down when
    /// they are shown (true), right when they are folded away.
    Disclosure(bool),
}

#[derive(Clone, Debug)]
pub struct Row {
    pub label: String,
    /// A second, smaller line under the label.
    pub sub: Option<String>,
    /// Shown on the right, in gray.
    pub value: Option<String>,
    pub accessory: Accessory,
    pub lead: Lead,
    /// A small picture before the label (not tappable), on the label's line.
    pub icon: Option<Icon>,
    /// A highlight colour's sample after the icon.
    pub swatch: Option<crate::gfx::Tint>,
    /// Grayer text for a row that is still tappable (unlike `enabled`).
    pub dim: bool,
    pub enabled: bool,
    /// A dot after the label: something new there (an available update).
    pub dot: bool,
    /// The row itself ignores taps (and shows no press); its lead and
    /// reorder buttons still work.
    pub inert: bool,
    /// Pixels the lead and label start right of the text inset (nesting).
    pub indent: i32,
    /// A SemiBold label.
    pub bold: bool,
    /// The current item: a bar at the row's left edge and a SemiBold label
    /// and value.
    pub mark: bool,
}

impl Row {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            sub: None,
            value: None,
            accessory: Accessory::None,
            lead: Lead::None,
            icon: None,
            swatch: None,
            dim: false,
            enabled: true,
            dot: false,
            inert: false,
            indent: 0,
            bold: false,
            mark: false,
        }
    }

    pub fn sub(mut self, sub: impl Into<String>) -> Self {
        self.sub = Some(sub.into());
        self
    }

    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn chevron(mut self) -> Self {
        self.accessory = Accessory::Chevron;
        self
    }

    pub fn check(mut self) -> Self {
        self.accessory = Accessory::Check;
        self
    }

    pub fn toggle(mut self, on: bool) -> Self {
        self.accessory = Accessory::Toggle(on);
        self
    }

    pub fn reorder(mut self, up: bool, down: bool) -> Self {
        self.accessory = Accessory::Reorder { up, down };
        self
    }

    pub fn rank(mut self, rank: Option<usize>) -> Self {
        self.lead = Lead::Rank(rank);
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn dim(mut self) -> Self {
        self.dim = true;
        self
    }

    pub fn pinned(mut self, rank: usize) -> Self {
        self.lead = Lead::Pinned(rank);
        self
    }

    pub fn inert(mut self) -> Self {
        self.inert = true;
        self
    }

    pub fn disclosure(mut self, open: bool) -> Self {
        self.lead = Lead::Disclosure(open);
        self
    }

    pub fn indent(mut self, px: i32) -> Self {
        self.indent = px;
        self
    }

    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub fn mark(mut self) -> Self {
        self.mark = true;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListEvent {
    Tapped(usize),
    LongPressed(usize),
    /// The row's lead (e.g. its rank circle) was tapped.
    Lead(usize),
    Up(usize),
    Down(usize),
}

/// The part of a row a touch started on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Row,
    Lead,
    Up,
    Down,
}

pub struct List {
    pub rows: Vec<Row>,
    pub page: usize,
    /// Touch width of a lead or of each reorder button, at least the touch
    /// target; the lead circle and button boxes are drawn inside it.
    pub slot: i32,
    rect: Rect,
    row_h: i32,
    measured: Option<(Vec<i32>, Vec<std::ops::Range<usize>>)>,
    /// Text inset from the list's left and right edge.
    pad: i32,
    pressed: Option<(usize, Part)>,
    press: Press,
}

impl List {
    pub fn body_rect(&self) -> Rect {
        self.rect
    }
    pub fn new(rows: Vec<Row>) -> Self {
        Self {
            rows,
            page: 0,
            slot: 0,
            rect: Rect::default(),
            row_h: 1,
            measured: None,
            pad: 0,
            pressed: None,
            press: Press::default(),
        }
    }

    pub fn place(&mut self, rect: Rect, row_h: i32, pad: i32) {
        self.measured = None;
        self.rect = rect;
        self.row_h = row_h.max(1);
        self.pad = pad;
        self.page = self.paging().clamp(self.page);
    }

    pub fn paging(&self) -> Paging {
        Paging::new(self.rows.len(), (self.rect.h / self.row_h).max(1) as usize)
    }

    /// Measure all complete label/value pairs before choosing columns.
    pub fn selector_width(&self, t: &Theme, text: &mut crate::gfx::TextRenderer) -> i32 {
        self.rows
            .iter()
            .map(|row| {
                text.width(&row.label, t.text(crate::ui::theme::TypeRole::Label)).ceil() as i32
                    + row.value.as_ref().map_or(0, |v| {
                        text.width(v, t.text(crate::ui::theme::TypeRole::Value)).ceil() as i32 + t.px(8.0)
                    })
                    + 2 * t.px(10.0)
            })
            .max()
            .unwrap_or(0)
    }

    /// Deliberate size/orientation change keeps the previously first item visible.
    pub fn place_measured(&mut self, rect: Rect, row_h: i32, pad: i32) -> bool {
        let anchor = self.paging().range(self.page).start;
        self.place(rect, row_h, pad);
        self.page = self.paging().page_of(anchor);
        self.press = Press::default();
        self.pressed = None;
        self.fits()
    }

    /// Lookup-only whole-row pagination. Existing fixed-height callers keep their geometry.
    pub fn place_lookup_rows(&mut self, rect: Rect, heights: Vec<i32>) -> bool {
        let Some(pages) = crate::ui::layout::group_pages(&heights, rect.h, 0) else { return false };
        self.place_ranges(rect, heights, pages)
    }

    pub(crate) fn place_ranges(&mut self, rect: Rect, heights: Vec<i32>, pages: Vec<std::ops::Range<usize>>) -> bool {
        if pages.iter().any(|r| heights[r.clone()].iter().sum::<i32>() > rect.h) {
            return false;
        }
        self.rect = rect;
        self.measured = Some((heights, pages));
        self.page = self.page.min(self.page_count().saturating_sub(1));
        true
    }
    pub fn page_count(&self) -> usize {
        self.measured.as_ref().map_or_else(|| self.paging().pages(), |(_, p)| p.len().max(1))
    }
    pub fn page_of_index(&self, index: usize) -> usize {
        self.measured.as_ref().map_or_else(
            || self.paging().page_of(index),
            |(_, p)| p.iter().position(|r| r.contains(&index)).unwrap_or(0),
        )
    }
    pub fn first_index(&self) -> usize {
        self.measured
            .as_ref()
            .map_or_else(|| self.paging().range(self.page).start, |(_, p)| p.get(self.page).map_or(0, |r| r.start))
    }
    /// The visible rows: (index, rect), retaining the same hit and draw owner.
    pub fn visible(&self) -> impl Iterator<Item = (usize, Rect)> + '_ {
        let range = self
            .measured
            .as_ref()
            .map_or_else(|| self.paging().range(self.page), |(_, p)| p.get(self.page).cloned().unwrap_or(0..0));
        let mut y = self.rect.y;
        range.filter(|_| self.fits()).map(move |i| {
            let h = self.measured.as_ref().map_or(self.row_h, |(h, _)| h[i]);
            let r = Rect::new(self.rect.x, y, self.rect.w, h);
            y += h;
            (i, r)
        })
    }
    pub fn fits(&self) -> bool {
        self.measured.as_ref().map_or(self.rect.h >= self.row_h, |(_, p)| !p.is_empty())
    }

    /// Where the visible row `i` is.
    #[cfg(any(test, feature = "desktop"))]
    pub fn row_rect(&self, i: usize) -> Rect {
        if self.measured.is_some() {
            return self.visible().nth(i).map_or(Rect::default(), |(_, r)| r);
        }
        Rect::new(self.rect.x, self.rect.y + i as i32 * self.row_h, self.rect.w, self.row_h)
    }

    /// Row `i`'s lead touch area: from the row's left edge to a slot past
    /// the text inset and the row's indent.
    fn lead_rect(&self, i: usize, r: Rect) -> Rect {
        Rect::new(r.x, r.y, self.pad + self.rows[i].indent + self.slot, r.h)
    }

    /// The up and down buttons' touch areas, at the row's right text edge.
    fn reorder_rects(&self, r: Rect) -> (Rect, Rect) {
        let right = r.right() - self.pad;
        (Rect::new(right - 2 * self.slot, r.y, self.slot, r.h), Rect::new(right - self.slot, r.y, self.slot, r.h))
    }

    /// The enabled row part under `p` and its touch area. A faint reorder
    /// button is inert, not part of the row.
    fn part_at(&self, p: Point) -> Option<(usize, Part, Rect)> {
        let (i, r) = self.visible().find(|(i, r)| r.contains(p) && self.rows[*i].enabled)?;
        let row = &self.rows[i];
        if matches!(row.lead, Lead::Rank(_) | Lead::Disclosure(_)) && self.lead_rect(i, r).contains(p) {
            return Some((i, Part::Lead, self.lead_rect(i, r)));
        }
        if let Accessory::Reorder { up, down } = row.accessory {
            let (up_rect, down_rect) = self.reorder_rects(r);
            if up_rect.contains(p) {
                return up.then_some((i, Part::Up, up_rect));
            }
            if down_rect.contains(p) {
                return down.then_some((i, Part::Down, down_rect));
            }
        }
        (!row.inert).then_some((i, Part::Row, r))
    }

    pub fn on_gesture(&mut self, g: &Gesture) -> Option<ListEvent> {
        if let Gesture::Down(p) = *g {
            self.pressed = self.part_at(p).map(|(i, part, _)| (i, part));
        }
        let (i, part) = self.pressed?;
        let area = self
            .visible()
            .find(|(j, _)| *j == i)
            .map(|(_, r)| match part {
                Part::Row => r,
                Part::Lead => self.lead_rect(i, r),
                Part::Up => self.reorder_rects(r).0,
                Part::Down => self.reorder_rects(r).1,
            })
            .unwrap_or_default();
        let event = match (self.press.on_gesture(g, area), part) {
            (Some(PressEvent::Tap), Part::Row) => Some(ListEvent::Tapped(i)),
            (Some(PressEvent::LongPress), Part::Row) => Some(ListEvent::LongPressed(i)),
            (Some(PressEvent::Tap | PressEvent::LongPressEnd), Part::Lead) => Some(ListEvent::Lead(i)),
            (Some(PressEvent::Tap | PressEvent::LongPressEnd), Part::Up) => Some(ListEvent::Up(i)),
            (Some(PressEvent::Tap | PressEvent::LongPressEnd), Part::Down) => Some(ListEvent::Down(i)),
            _ => None,
        };
        if !self.press.is_down() {
            self.pressed = None;
        }
        event
    }

    /// Drops an armed press. A caller that replaces the rows under it calls
    /// this, or the release would activate whatever row now has its index.
    pub fn cancel_press(&mut self) {
        self.pressed = None;
        self.press = Press::default();
    }

    pub fn is_pressed(&self, index: usize) -> bool {
        self.pressed.is_some_and(|(i, _)| i == index) && self.press.is_down()
    }

    /// Snapshot of visible state that gestures can change without emitting an event.
    pub fn visual_state(&self) -> (usize, Option<usize>, bool) {
        (self.page, self.pressed.map(|(i, _)| i), self.press.is_down())
    }

    fn pressed_part(&self, index: usize) -> Option<Part> {
        self.pressed.filter(|(i, _)| *i == index && self.press.is_down()).map(|(_, part)| part)
    }

    /// Frozen 32 px visual selectors in separately reserved 36 px row slots.
    /// Selected state uses fill alone, without a redundant checkmark.
    pub fn draw_selectors(&self, cx: &mut DrawCx, selected: Option<usize>) {
        use crate::ui::theme::{DISABLED_BORDER, DISABLED_TEXT, LABEL, ROW, RULE, TypeRole};
        let t = cx.theme;
        for (i, target) in self.visible() {
            let row = &self.rows[i];
            let r = target.center_box(target.w, t.px(32.0));
            let active = row.enabled && (selected == Some(i) || self.is_pressed(i));
            cx.canvas.fill_rounded_rect(
                r,
                t.control_radius(),
                if active {
                    INK_FILL
                } else if row.enabled {
                    ROW
                } else {
                    PAPER
                },
            );
            cx.canvas.stroke_rounded_rect(
                r,
                t.control_radius(),
                t.hairline as f32,
                if active {
                    INK_FILL
                } else if row.enabled {
                    RULE
                } else {
                    DISABLED_BORDER
                },
            );
            if self.is_pressed(i) && row.enabled {
                cx.hint(r, RefreshMode::Fast);
            }
            let fg = if !row.enabled {
                DISABLED_TEXT
            } else if active {
                PAPER
            } else {
                INK
            };
            let label_gray = if !row.enabled {
                DISABLED_TEXT
            } else if active {
                RULE
            } else {
                LABEL
            };
            let inner = r.inset_xy(t.px(10.0), 0);
            let value_w = row.value.as_ref().map_or(0, |v| cx.text.width(v, t.text(TypeRole::Value)).ceil() as i32);
            cx.line(
                &row.label,
                t.text(TypeRole::Label)
                    .gray(label_gray)
                    .weight(if active { Weight::Medium } else { Weight::Regular })
                    .leading(1.0),
                Rect { w: inner.w - value_w - t.px(8.0), ..inner },
                HAlign::Left,
            );
            if let Some(value) = &row.value {
                cx.line(value, t.text(TypeRole::Value).gray(fg), inner, HAlign::Right);
            }
        }
    }

    /// Frozen contextual lookup rows: selected gray fill, leading indicator,
    /// complete label allocation and optional secondary detail. Opt-in only.
    pub fn draw_lookup(&self, cx: &mut DrawCx) {
        use crate::ui::theme::{ROW, TypeRole};
        let t = cx.theme;
        for (i, r) in self.visible() {
            let row = &self.rows[i];
            let pressed = self.is_pressed(i);
            if pressed || row.mark {
                cx.fill(r, if pressed { INK_FILL } else { ROW });
            }
            let ink = if pressed {
                PAPER
            } else if row.enabled {
                INK
            } else {
                INK3
            };
            if row.mark {
                cx.fill(Rect::new(r.x, r.y, t.px(3.), r.h), INK_FILL);
            }
            let inner = r.inset_xy(t.px(16.), t.px(6.));
            let style = t
                .text(TypeRole::Body)
                .size(t.px_f32(13.))
                .leading(17. / 13.)
                .weight(if row.mark { Weight::SemiBold } else { Weight::Regular })
                .gray(ink);
            let label_h = cx.text.measure(&row.label, style, Some(inner.w as f32)).1.ceil() as i32;
            let label = if row.sub.is_some() { Rect { h: label_h, ..inner } } else { inner };
            cx.text.draw(cx.canvas, &row.label, style, label, HAlign::Left);
            if let Some(sub) = &row.sub {
                cx.text.draw(
                    cx.canvas,
                    sub,
                    t.text(TypeRole::Secondary).size(t.px_f32(11.)).leading(15. / 11.).gray(if pressed {
                        PAPER
                    } else {
                        INK2
                    }),
                    Rect::new(inner.x, label.bottom(), inner.w, (inner.bottom() - label.bottom()).max(1)),
                    HAlign::Left,
                );
            }
            cx.hline(r.bottom() - t.hairline, r.x, r.right(), t.hairline, crate::ui::theme::RULE);
            if pressed {
                cx.hint(r, RefreshMode::Fast);
            }
        }
    }

    /// Typography-led lookup result list; body membership and targets stay in List.
    pub fn draw_lookup_results(&self, cx: &mut DrawCx) {
        use crate::ui::theme::TypeRole;
        let t = cx.theme;
        for (i, r) in self.visible() {
            let pressed = self.is_pressed(i);
            let row = &self.rows[i];
            if pressed {
                cx.fill(r, INK_FILL);
                cx.hint(r, RefreshMode::Fast);
            }
            let ink = if pressed { PAPER } else { INK };
            let quiet = if pressed { PAPER } else { INK2 };
            let inner = r.inset_xy(t.px(16.), t.px(3.));
            let title = Rect { w: inner.w - t.px(18.), h: t.px(19.), ..inner };
            cx.line(
                &row.label,
                t.dictionary_body.size(t.px_f32(14.)).leading(19. / 14.).weight(Weight::SemiBold).gray(ink),
                title,
                HAlign::Left,
            );
            if let Some(sub) = &row.sub {
                cx.text.draw(
                    cx.canvas,
                    sub,
                    t.text(TypeRole::Secondary).size(t.px_f32(11.)).leading(15. / 11.).gray(quiet),
                    Rect::new(
                        inner.x,
                        title.bottom() + t.px(2.),
                        title.w,
                        (inner.bottom() - title.bottom() - t.px(2.)).max(1),
                    ),
                    HAlign::Left,
                );
            }
            cx.icon(Icon::ChevronRight, Rect::new(inner.right() - t.px(12.), r.y, t.px(12.), r.h), t.px(12.), quiet);
        }
    }

    pub fn draw(&self, cx: &mut DrawCx) {
        self.draw_with_rule(cx, LINE);
    }

    /// Reuse row layout/touch ownership with a host-approved separator token.
    pub fn draw_with_rule(&self, cx: &mut DrawCx, rule: u8) {
        let t = cx.theme;
        for (i, r) in self.visible() {
            let row = &self.rows[i];
            let pressed = self.pressed_part(i);
            let (fg, fg2) = if pressed == Some(Part::Row) {
                cx.fill(r, INK_FILL);
                cx.hint(r, RefreshMode::Fast);
                (PAPER, PAPER)
            } else if !row.enabled {
                (INK3, INK3)
            } else if row.dim {
                (INK2, INK3)
            } else {
                (INK, INK2)
            };
            let inner = r.inset_xy(self.pad, 0);
            let lead_x = inner.x + row.indent;
            let mut left = lead_x;
            if row.mark {
                cx.fill(Rect::new(r.x, r.y, t.mm(1.0), r.h), fg);
            }
            match row.lead {
                Lead::None => {}
                Lead::Rank(_) | Lead::Pinned(_) => {
                    let rank = match row.lead {
                        Lead::Pinned(n) => Some(n),
                        Lead::Rank(n) => n,
                        _ => None,
                    };
                    let d = t.mm(6.5);
                    let circle = Rect::new(lead_x, r.center().y - d / 2, d, d);
                    draw_rank(cx, circle, rank, row.enabled, pressed == Some(Part::Lead), pressed == Some(Part::Row));
                    left = lead_x + self.slot;
                }
                Lead::Disclosure(open) => {
                    let center = Point::new(lead_x + t.mm(1.2), r.center().y);
                    draw_disclosure(cx, center, open, fg, pressed == Some(Part::Lead));
                    left = lead_x + self.slot;
                }
            }
            let mut right = inner.right();
            match row.accessory {
                Accessory::None => {}
                Accessory::Chevron => {
                    let icon = Rect::new(right - t.icon_small + t.mm(0.6), r.y, t.icon_small, r.h);
                    cx.icon(Icon::ChevronRight, icon, t.icon_small, fg2);
                    right -= t.icon_small + t.mm(1.0);
                }
                Accessory::Check => {
                    let icon = Rect::new(right - t.icon_small, r.y, t.icon_small, r.h);
                    cx.icon(Icon::Check, icon, t.icon_small, fg);
                    right -= t.icon_small + t.mm(1.5);
                }
                Accessory::Toggle(on) => {
                    let (w, h) = Toggle::size(t);
                    let pill = Rect::new(right - w, r.center().y - h / 2, w, h);
                    if pressed == Some(Part::Row) {
                        cx.canvas.fill_rounded_rect(pill.inset(-2), h as f32 / 2.0 + 2.0, PAPER);
                    }
                    draw_pill(cx, pill, on, row.enabled);
                    right -= w + t.mm(2.0);
                }
                Accessory::Reorder { up, down } => {
                    let (up_rect, down_rect) = self.reorder_rects(r);
                    for (rect, icon, active, part) in
                        [(up_rect, Icon::ChevronUp, up, Part::Up), (down_rect, Icon::ChevronDown, down, Part::Down)]
                    {
                        let on_ink = pressed == Some(Part::Row);
                        draw_step(cx, rect, icon, active && row.enabled, pressed == Some(part), on_ink);
                    }
                    right = up_rect.x - t.mm(1.5);
                }
            }
            let strong = t.body.weight(Weight::SemiBold);
            let body = if row.bold || row.mark { strong } else { t.body };
            let mut label_right = right;
            if let Some(value) = &row.value {
                let style = if row.mark { strong.gray(fg) } else { t.body.gray(fg2) };
                let w = (cx.text.width(value, style).ceil() as i32).min(inner.w / 2);
                cx.line(value, style, Rect::new(right - w, r.y, w, r.h), HAlign::Right);
                label_right = right - w - t.mm(3.0);
            }
            let mut text = Rect::new(left, r.y, label_right - left, r.h);
            let (label_line, sub_line) = if row.sub.is_some() { two_lines(t, text) } else { (text, text) };
            if let Some(icon) = row.icon {
                cx.icon(icon, Rect::new(left, label_line.y, t.icon_small, label_line.h), t.icon_small, fg);
                let shift = t.icon_small + t.mm(2.0);
                text = Rect::new(text.x + shift, text.y, text.w - shift, text.h);
            }
            if let Some(tint) = row.swatch {
                let side = t.icon_small * 3 / 4;
                cx.swatch(Rect::new(text.x, label_line.center().y - side / 2, side, side), tint, fg);
                let shift = side + t.mm(2.0);
                text = Rect::new(text.x + shift, text.y, text.w - shift, text.h);
            }
            let label = match &row.sub {
                None => text,
                Some(sub) => {
                    cx.line(sub, t.small.gray(fg2), Rect { x: text.x, w: text.w, ..sub_line }, HAlign::Left);
                    Rect { x: text.x, w: text.w, ..label_line }
                }
            };
            if row.dot {
                // The dot right after the label, which gives way to it.
                let room = label.w - t.mm(1.5) - t.mm(1.6);
                let label_w = (cx.text.width(&row.label, body).ceil() as i32).min(room);
                cx.line(&row.label, body.gray(fg), Rect { w: room, ..label }, HAlign::Left);
                let r = t.mm(0.8) as f32;
                let x = (label.x + label_w + t.mm(1.5)) as f32 + r;
                cx.canvas.fill_circle(x, label.center().y as f32, r, fg);
            } else {
                cx.line(&row.label, body.gray(fg), label, HAlign::Left);
            }
            if pressed != Some(Part::Row) {
                cx.hline(r.bottom() - t.hairline / 2 - 1, inner.x, inner.right(), t.hairline, rule);
            }
        }
    }
}

/// A two-line row's label and sub-label lines in `text`. Rows lower than
/// `row2` (the Top Drawer editor's) center the pair, which would overlap
/// otherwise.
pub fn two_lines(t: &Theme, text: Rect) -> (Rect, Rect) {
    if text.h >= t.row2 {
        let (top, bottom) = text.split_top(text.h / 2 + t.mm(0.4));
        return (top.moved(0, t.mm(1.2)), bottom.moved(0, -t.mm(1.0)));
    }
    let (label_h, sub_h) = ((t.body.size * 1.2) as i32, (t.small.size * 1.2) as i32);
    let top = text.y + (text.h - label_h - sub_h) / 2;
    (Rect::new(text.x, top, text.w, label_h), Rect::new(text.x, top + label_h, text.w, sub_h))
}

/// A rank circle: filled with the number, or an empty outline. Pressed, it
/// sits on a black disc; on a pressed row it is drawn in paper.
fn draw_rank(cx: &mut DrawCx, circle: Rect, rank: Option<usize>, enabled: bool, pressed: bool, on_ink: bool) {
    let t = cx.theme;
    let (cxp, cyp, radius) = (circle.center().x as f32, circle.center().y as f32, circle.w as f32 / 2.0);
    let (ink, paper) = if pressed || on_ink {
        (PAPER, INK)
    } else if enabled {
        (INK, PAPER)
    } else {
        (INK3, PAPER)
    };
    if pressed {
        let halo = circle.inset(-t.mm(1.0));
        cx.canvas.fill_circle(cxp, cyp, halo.w as f32 / 2.0, INK_FILL);
        cx.hint(halo, RefreshMode::Fast);
    }
    match rank {
        Some(n) => {
            cx.canvas.fill_circle(cxp, cyp, radius, ink);
            cx.line(&n.to_string(), t.small.weight(Weight::SemiBold).gray(paper), circle, HAlign::Center);
        }
        None => {
            let outline = if pressed || on_ink || !enabled { ink } else { INK2 };
            cx.canvas.stroke_circle(cxp, cyp, radius - t.border as f32 / 2.0, t.border as f32, outline);
        }
    }
}

/// A disclosure triangle centered on `c`: ▾ when open, ▸ when folded.
/// Pressed, it sits on a black disc.
fn draw_disclosure(cx: &mut DrawCx, c: Point, open: bool, ink: u8, pressed: bool) {
    let t = cx.theme;
    let ink = if pressed {
        let d = t.mm(6.0);
        let halo = Rect::new(c.x - d / 2, c.y - d / 2, d, d);
        cx.canvas.fill_circle(c.x as f32, c.y as f32, d as f32 / 2.0, INK_FILL);
        cx.hint(halo, RefreshMode::Fast);
        PAPER
    } else {
        ink
    };
    // About 2 mm across and 1.7 mm along the point, nudged so it looks centered.
    let (x, y, long, half) = (c.x as f32, c.y as f32, t.mm(1.7) as f32, t.mm(1.0) as f32);
    let points = if open {
        [(x - half, y - long / 3.0), (x + half, y - long / 3.0), (x, y + 2.0 * long / 3.0)]
    } else {
        [(x - long / 3.0, y - half), (x + 2.0 * long / 3.0, y), (x - long / 3.0, y + half)]
    };
    cx.canvas.fill_polygon(&points, ink);
}

/// One reorder button: an outlined box with a chevron, faint when inactive
/// and inverted while pressed; on a pressed row it is drawn in paper.
fn draw_step(cx: &mut DrawCx, area: Rect, icon: Icon, active: bool, pressed: bool, on_ink: bool) {
    let t = cx.theme;
    let size = (area.w - t.mm(1.5)).min(area.h - t.mm(1.5));
    let rect = Rect::new(area.center().x - size / 2, area.center().y - size / 2, size, size);
    let icon_rect =
        Rect::new(rect.center().x - t.icon_small / 2, rect.center().y - t.icon_small / 2, t.icon_small, t.icon_small);
    if pressed {
        cx.canvas.fill_rounded_rect(rect, t.radius, INK_FILL);
        cx.hint(rect, RefreshMode::Fast);
        cx.icon(icon, icon_rect, t.icon_small, PAPER);
    } else {
        let (border, ink) = match (on_ink, active) {
            (true, true) => (PAPER, PAPER),
            (true, false) => (INK2, INK2),
            (false, true) => (INK, INK),
            (false, false) => (LINE, INK3),
        };
        cx.canvas.stroke_rounded_rect(rect, t.radius, t.border as f32, border);
        cx.icon(icon, icon_rect, t.icon_small, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> List {
        let rows = (0..7).map(|i| Row::new(format!("Row {i}"))).collect();
        let mut l = List::new(rows);
        l.place(Rect::new(0, 100, 600, 300), 100, 50);
        l
    }

    #[test]
    fn rows_are_paged() {
        let mut l = list();
        assert_eq!(l.paging().pages(), 3);
        l.page = 2;
        assert_eq!(l.visible().map(|(i, _)| i).collect::<Vec<_>>(), vec![6]);
    }

    #[test]
    fn tap_and_long_press_report_the_row_on_the_current_page() {
        let mut l = list();
        l.page = 1;
        let p = Point::new(300, 250); // second visible row → index 4
        l.on_gesture(&Gesture::Down(p));
        assert_eq!(l.on_gesture(&Gesture::Tap(p)), Some(ListEvent::Tapped(4)));
        l.on_gesture(&Gesture::Down(p));
        assert_eq!(l.on_gesture(&Gesture::LongPress(p)), Some(ListEvent::LongPressed(4)));
        assert_eq!(l.on_gesture(&Gesture::End(p)), None);
    }

    #[test]
    fn disabled_rows_and_gaps_dont_react() {
        let mut l = list();
        l.rows[0].enabled = false;
        let p = Point::new(300, 150);
        l.on_gesture(&Gesture::Down(p));
        assert_eq!(l.on_gesture(&Gesture::Tap(p)), None);
        l.page = 2;
        let below = Point::new(300, 250); // no row there on the last page
        l.on_gesture(&Gesture::Down(below));
        assert_eq!(l.on_gesture(&Gesture::Tap(below)), None);
    }

    #[test]
    fn lead_and_reorder_buttons_report_their_own_events() {
        let mut l = list();
        l.slot = 60;
        l.rows[0] = Row::new("First").rank(Some(1)).reorder(false, true);
        let tap = |l: &mut List, p: Point| {
            l.on_gesture(&Gesture::Down(p));
            l.on_gesture(&Gesture::Tap(p))
        };
        // Lead: the row's left edge to a slot past the text inset (50 + 60).
        assert_eq!(tap(&mut l, Point::new(5, 150)), Some(ListEvent::Lead(0)));
        assert_eq!(tap(&mut l, Point::new(105, 150)), Some(ListEvent::Lead(0)));
        assert_eq!(tap(&mut l, Point::new(115, 150)), Some(ListEvent::Tapped(0)));
        // Buttons end at the right text inset: up 430..490, down 490..550.
        assert_eq!(tap(&mut l, Point::new(520, 150)), Some(ListEvent::Down(0)));
        assert_eq!(tap(&mut l, Point::new(460, 150)), None, "a faint button is inert");
        assert_eq!(tap(&mut l, Point::new(580, 150)), Some(ListEvent::Tapped(0)));
        l.rows[0].accessory = Accessory::Reorder { up: true, down: false };
        assert_eq!(tap(&mut l, Point::new(460, 150)), Some(ListEvent::Up(0)));
        assert_eq!(tap(&mut l, Point::new(520, 150)), None);
        // Holding a part still taps it; dragging off it does not.
        let p = Point::new(460, 150);
        l.on_gesture(&Gesture::Down(p));
        assert_eq!(l.on_gesture(&Gesture::LongPress(p)), None);
        assert_eq!(l.on_gesture(&Gesture::End(p)), Some(ListEvent::Up(0)));
        l.on_gesture(&Gesture::Down(p));
        l.on_gesture(&Gesture::Move(Point::new(300, 150)));
        assert_eq!(l.on_gesture(&Gesture::Tap(Point::new(300, 150))), None);
        // An inert row ignores taps on itself, not on its parts; a pinned
        // rank ignores them too.
        l.rows[0] = Row::new("Inert").rank(Some(1)).reorder(true, true).inert();
        assert_eq!(tap(&mut l, Point::new(300, 150)), None);
        assert_eq!(tap(&mut l, Point::new(5, 150)), Some(ListEvent::Lead(0)));
        assert_eq!(tap(&mut l, Point::new(460, 150)), Some(ListEvent::Up(0)));
        l.rows[0] = Row::new("Pinned").pinned(2).inert();
        assert_eq!(tap(&mut l, Point::new(5, 150)), None);
        assert_eq!(tap(&mut l, Point::new(300, 150)), None);
        // A disclosure's touch area follows the row's indent (50 + 40 + 60).
        l.rows[0] = Row::new("Part").disclosure(false).indent(40);
        assert_eq!(tap(&mut l, Point::new(145, 150)), Some(ListEvent::Lead(0)));
        assert_eq!(tap(&mut l, Point::new(155, 150)), Some(ListEvent::Tapped(0)));
        // A disabled row ignores its parts too.
        l.rows[0] = Row::new("First").rank(Some(1)).reorder(true, true);
        l.rows[0].enabled = false;
        assert_eq!(tap(&mut l, Point::new(5, 150)), None);
        assert_eq!(tap(&mut l, Point::new(460, 150)), None);
    }
}

#[cfg(test)]
mod measured_tests {
    use super::*;
    #[test]
    fn short_area_is_inert_and_rotation_keeps_the_first_item_visible() {
        let mut l = List::new((0..20).map(|i| Row::new(i.to_string())).collect());
        assert!(l.place_measured(Rect::new(0, 0, 500, 400), 100, 0));
        l.page = 2;
        assert!(l.place_measured(Rect::new(0, 0, 400, 500), 100, 0));
        assert!(l.paging().range(l.page).contains(&8));
        assert!(!l.place_measured(Rect::new(0, 0, 500, 99), 100, 0));
        assert_eq!(l.visible().count(), 0);
        assert_eq!(l.on_gesture(&Gesture::Down(Point::new(20, 20))), None);
        assert_eq!(l.on_gesture(&Gesture::Tap(Point::new(20, 20))), None);
    }
}
