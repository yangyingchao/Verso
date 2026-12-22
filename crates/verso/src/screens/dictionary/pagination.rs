//! Lookup adapter for the accepted shared collection pager and body gesture.
//! The host retains measured content and zero-based page state. Expanded bars,
//! exact entry, parent-width fallback and debounce use the shared I4.P owners.
use super::*;
use crate::ui::widgets::pager::{
    collection::{Bounds, Collection},
    gesture::{Outcome, PaginationGesture},
    universal::{Intent, Placement, UniversalPagination},
};

pub(in crate::screens) struct Navigation {
    collection: Collection,
    widget: UniversalPagination,
    swipe: PaginationGesture,
}
impl Default for Navigation {
    fn default() -> Self {
        Self {
            collection: Collection::new(1, 1, Bounds::Known(1), 1),
            widget: UniversalPagination::default(),
            swipe: PaginationGesture::default(),
        }
    }
}
impl Navigation {
    pub(in crate::screens) fn notice_context(&self) -> u64 {
        crate::ui::widgets::toast::context((
            self.collection.displayed,
            self.collection.expanded,
            self.collection.bounds.available(),
            self.collection.bounds.total(),
        ))
    }

    fn sync(&mut self, pager: &Pager) {
        let bounds =
            if pager.incomplete { Bounds::Unknown { available: pager.pages } } else { Bounds::Known(pager.pages) };
        self.collection.reconfigure(1, 0, 1, bounds);
        if self.collection.pending.is_none() && self.collection.deadline().is_none() {
            self.collection.displayed = pager.page + 1;
            self.collection.requested = pager.page + 1;
        }
    }
    fn intent(&mut self, intent: Intent, pager: &mut Pager, now: std::time::Instant) -> Option<String> {
        match intent {
            Intent::Open => {
                self.swipe.cancel();
                self.collection.open();
            }
            Intent::Collapse => {
                self.collection.collapse();
                self.widget.cancel_edit();
            }
            Intent::Navigate(action) => {
                if let Some(ticket) = self.collection.navigate(action) {
                    self.collection.accept(ticket);
                    pager.page = self.collection.displayed - 1;
                }
            }
            Intent::Slide(page) => self.collection.slide(page, now),
            Intent::Invalid(message) => return Some(message),
            Intent::Consumed => {}
        }
        None
    }
    pub fn gesture(
        &mut self,
        g: &Gesture,
        pager: &mut Pager,
        body: Rect,
        screen: Rect,
        mode: crate::store::PaginationSwipe,
        cx: &mut EventCx,
    ) -> bool {
        self.sync(pager);
        let theme = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        if let Some(intent) = self.widget.on_gesture(g, &self.collection, screen, &theme) {
            self.swipe.cancel();
            if let Some(message) = self.intent(intent, pager, cx.now) {
                cx.contextual_toast(message, None);
            }
            return true;
        }
        match self.swipe.on_gesture(g, self.collection.gesture_owner(body), mode) {
            Outcome::Navigate(step) => {
                self.intent(Intent::Navigate(step.into()), pager, cx.now);
                true
            }
            Outcome::Consumed => true,
            Outcome::Ignored => false,
        }
    }
    pub fn text(&mut self, input: &TextInput, pager: &mut Pager, now: std::time::Instant) -> (bool, Option<String>) {
        let Some(intent) = self.widget.input(input, &self.collection) else { return (false, None) };
        (true, self.intent(intent, pager, now))
    }
    pub fn draw(&mut self, pager: &Pager, owner: Rect, screen: Rect, cx: &mut DrawCx) {
        self.sync(pager);
        let parent = Rect { x: screen.x, w: screen.w, ..owner };
        self.widget.place(Placement { owner, parent, screen, centered: false }, &self.collection, cx.theme, cx.text);
        self.widget.draw(cx, &self.collection);
    }
    pub fn deadline(&self) -> Option<std::time::Instant> {
        self.collection.deadline()
    }
    pub fn tick(&mut self, pager: &mut Pager, now: std::time::Instant) -> bool {
        let Some(ticket) = self.collection.on_tick(now) else { return false };
        self.collection.accept(ticket);
        pager.page = self.collection.displayed - 1;
        true
    }
    #[cfg(feature = "desktop")]
    pub fn capture(&self) -> serde_json::Value {
        let g = self.widget.geometry;
        let r = |r: Rect| [r.x, r.y, r.w, r.h];
        serde_json::json!({"collapsed":r(g.collapsed),"counter":r(g.counter),"bar":r(g.bar),"field":r(g.field_hit),"expanded":self.collection.expanded,"fit_error":self.widget.fit_error})
    }
    #[cfg(test)]
    pub fn geometry(&self) -> crate::ui::widgets::pager::universal::Geometry {
        self.widget.geometry
    }
    pub fn active(&self) -> bool {
        self.collection.expanded || self.widget.editing()
    }
    pub fn editing(&self) -> bool {
        self.widget.editing()
    }
    pub fn cancel(&mut self) {
        *self = Self::default();
    }
}
