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
impl Pages {
    pub fn new(key: u64) -> Self {
        Self {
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
    pub fn compact_footer(&mut self, bottom: i32, t: &Theme) {
        if self.ranges.len() > 1 {
            self.slot.y = (bottom + t.px(8.)).min(self.area.bottom() - t.px(44.));
        }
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
