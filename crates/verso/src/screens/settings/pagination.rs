//! Settings collections adapt the shared Universal Pagination and I4.P owners.
use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::screens::EventCx;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK2, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::pager::{
    collection::{Bounds, Collection, Navigation},
    gesture::{Outcome, PaginationGesture},
    universal::{Intent, Placement, UniversalPagination},
};
use std::time::Instant;

pub(in crate::screens) struct Pages {
    pub collection: Collection,
    pub anchor: usize,
    widget: UniversalPagination,
    gesture: PaginationGesture,
    pub list: Rect,
    slot: Rect,
    pub ranges: Vec<std::ops::Range<usize>>,
    pub heights: Vec<i32>,
    key: u64,
    area: Rect,
    revision: u64,
}
// Preserve the same item through successive rotations, even if a new page starts earlier.
pub(super) fn visible_anchor(anchor: usize, range: std::ops::Range<usize>) -> usize {
    if range.contains(&anchor) { anchor } else { range.start }
}
impl Pages {
    pub fn new(key: u64) -> Self {
        Self {
            anchor: 0,
            collection: Collection::new(key, 1, Bounds::Known(1), 1),
            widget: UniversalPagination::default(),
            gesture: PaginationGesture::default(),
            list: Rect::default(),
            slot: Rect::default(),
            ranges: std::iter::once(0..0).collect(),
            heights: Vec::new(),
            key,
            area: Rect::default(),
            revision: 0,
        }
    }
    pub fn show_first(&mut self, first: usize) {
        if let Some(t) = self.collection.navigate(Navigation::Page(first + 1)) {
            self.collection.accept(t);
        }
    }
    /// A preference save changes values within the same owner, not the caller's page.
    pub fn count_keep_page(&mut self, area: Rect, count: usize, revision: u64, t: &Theme) {
        let shown = self.collection.displayed;
        self.count(area, count, revision, t);
        self.show_first(shown.min(count.max(1)).saturating_sub(1));
    }
    pub fn count(&mut self, area: Rect, count: usize, revision: u64, t: &Theme) {
        self.area = area;
        self.revision = revision;
        let footer = if count > 1 { t.px(44.) } else { 0 };
        self.list = Rect { h: area.h - footer, ..area };
        self.slot = Rect::new(area.x, area.bottom() - footer, area.w, footer);
        self.ranges = (0..count.max(1)).map(|i| i..i + 1).collect();
        self.heights = vec![self.list.h; count.max(1)];
        self.collection.reconfigure(self.key, revision, 1, Bounds::Known(count.max(1)));
    }
    fn intent(&mut self, intent: Intent, cx: &mut EventCx) {
        match intent {
            Intent::Open => self.collection.open(),
            Intent::Collapse => {
                self.collection.collapse();
                self.widget.cancel_edit();
            }
            Intent::Navigate(n) => {
                if let Some(ticket) = self.collection.navigate(n) {
                    self.collection.accept(ticket);
                }
            }
            Intent::Slide(p) => self.collection.slide(p, cx.now),
            Intent::Invalid(s) => cx.contextual_toast(s, None),
            Intent::Consumed => {}
        }
    }
    pub fn gesture(
        &mut self,
        g: &Gesture,
        screen: Rect,
        mode: crate::store::PaginationSwipe,
        cx: &mut EventCx,
    ) -> bool {
        if let Some(i) = self.widget.on_gesture(g, &self.collection, screen, cx.theme) {
            self.gesture.cancel();
            self.intent(i, cx);
            return true;
        }
        match self.gesture.on_gesture(g, self.collection.gesture_owner(self.list), mode) {
            Outcome::Navigate(step) => {
                self.intent(Intent::Navigate(step.into()), cx);
                true
            }
            Outcome::Consumed => true,
            Outcome::Ignored => false,
        }
    }
    pub fn text(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) {
        if *input == crate::platform::TextInput::Dismiss && !self.widget.editing() && self.collection.expanded {
            self.intent(Intent::Collapse, cx);
            cx.redraw();
            return;
        }
        if let Some(i) = self.widget.input(input, &self.collection) {
            self.intent(i, cx);
            cx.redraw();
        }
    }
    pub fn draw(&mut self, screen: Rect, cx: &mut DrawCx) {
        if self.row_fit_error() {
            cx.paragraph(
                "This record is too tall to display here.",
                cx.theme.small.gray(INK2),
                self.list,
                HAlign::Left,
            );
        }
        if self.ranges.len() < 2 {
            return;
        }
        self.widget.place(
            Placement { owner: self.slot, parent: self.slot, screen, centered: false },
            &self.collection,
            cx.theme,
            cx.text,
        );
        self.widget.draw(cx, &self.collection);
    }
    fn row_fit_error(&self) -> bool {
        self.ranges[self.collection.displayed - 1].clone().any(|i| self.heights[i] > self.list.h)
    }
    pub fn cancel_gesture(&mut self) {
        self.gesture.cancel();
    }

    pub fn active(&self) -> bool {
        self.collection.expanded || self.widget.editing()
    }
    pub fn deadline(&self) -> Option<Instant> {
        self.collection.deadline()
    }
    pub fn tick(&mut self, now: Instant) -> bool {
        if let Some(t) = self.collection.on_tick(now) {
            self.collection.accept(t);
            true
        } else {
            false
        }
    }
    pub fn key(&mut self, key: crate::platform::KeyAction) {
        if let Some(t) = self.collection.navigate(if key.step() > 0 { Navigation::Next } else { Navigation::Previous })
        {
            self.collection.accept(t);
        }
    }
    #[cfg(test)]
    pub(in crate::screens) fn editor_rect(&self) -> Rect {
        self.widget.geometry.field_hit
    }
    #[cfg(feature = "desktop")]
    pub fn capture(&self) -> serde_json::Value {
        serde_json::json!({"page":self.collection.displayed,"pages":self.ranges.len(),"first":self.collection.displayed.saturating_sub(1),"list":super::shell::rect_json(self.list),"expanded":self.collection.expanded,"counter":super::shell::rect_json(self.widget.geometry.counter),"previous":super::shell::rect_json(self.widget.geometry.previous),"next":super::shell::rect_json(self.widget.geometry.next),"fit_error":self.widget.fit_error,"row_fit_error":self.row_fit_error()})
    }
}

/// A title is charged once, attached to its first child. Gaps disappear at page starts.
#[derive(Clone, Copy, Default)]
pub(in crate::screens) struct Band {
    pub fixed: Option<i32>,
    pub title: i32,
    pub gap: i32,
}

pub(in crate::screens) struct Plan {
    pub row: i32,
    pub ranges: Vec<std::ops::Range<usize>>,
}

/// 44 is the control target, 48 the regular list rhythm and 56 the
/// spacious Settings category row. Fixed content never shares spare space.
pub(in crate::screens) fn pack(t: &Theme, height: i32, items: &[Band]) -> Plan {
    let (min, preferred, max) = (t.control_target(), t.px(48.), t.px(56.));
    let cost = |i: usize, start: usize, row: i32| {
        let item = items[i];
        item.fixed.unwrap_or(row) + item.title + if i == start { 0 } else { item.gap }
    };
    let minimum: i32 = (0..items.len()).map(|i| cost(i, 0, min)).sum();
    let paged = minimum > height;
    let budget = height - if paged { min } else { 0 };
    let mut fixed = 0;
    let mut flexible = 0;
    let mut row = preferred;
    for (i, item) in items.iter().enumerate() {
        let next_fixed = fixed + cost(i, 0, 0);
        let next_flexible = flexible + i32::from(item.fixed.is_none());
        if next_fixed + next_flexible * preferred > budget {
            let expanded = if flexible == 0 { preferred } else { ((budget - fixed) / flexible).min(max) };
            let shrunk = (budget - next_fixed) / next_flexible.max(1);
            row = if !paged {
                let n = items.iter().filter(|v| v.fixed.is_none()).count() as i32;
                min + (height - minimum) / n.max(1)
            } else if next_flexible > 0
                && shrunk >= min
                && (flexible == 0 || preferred - shrunk <= expanded - preferred)
            {
                shrunk
            } else {
                expanded
            };
            break;
        }
        fixed = next_fixed;
        flexible = next_flexible;
    }
    let mut ranges = vec![];
    let (mut start, mut used) = (0, 0);
    for i in 0..items.len() {
        if i > start && used + cost(i, start, row) > budget {
            ranges.push(start..i);
            start = i;
            used = 0;
        }
        used += cost(i, start, row);
    }
    ranges.push(start..items.len());
    Plan { row, ranges }
}

#[test]
fn preferred_fit_tie_breaks_and_complete_sections() {
    let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(Rect::new(0, 0, 360, 480)));
    let items = [Band::default(); 24];
    assert_eq!(pack(&t, 436, &items[..3]).row, 48);
    assert_eq!(pack(&t, 436, &items).row, 49);
    assert_eq!(pack(&t, 452, &items).row, 45);
    for h in [316, 436] {
        let mut items = items;
        items[5] = Band { title: 32, gap: 12, fixed: None };
        items[7].fixed = Some(65);
        let plan = pack(&t, h, &items);
        assert_eq!(plan.ranges.iter().cloned().flatten().collect::<Vec<_>>(), (0..24).collect::<Vec<_>>());
        for range in &plan.ranges {
            let used: i32 = range
                .clone()
                .map(|i| {
                    items[i].title + items[i].fixed.unwrap_or(plan.row) + if i > range.start { items[i].gap } else { 0 }
                })
                .sum();
            assert!(used <= h - 44);
        }
    }
}
