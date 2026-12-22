//! The six-root Settings inventory, in its approved editorial order.
use super::search::SettingsSearch;
use super::{Env, PageId, SettingsScreen, shell};
use crate::geom::Rect;
use crate::gfx::{HAlign, Icon, Weight};
use crate::screens::{Action, EventCx, RelayoutState, Screen};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, RULE, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind, IconButton};

pub(super) struct SettingsList {
    header: shell::Header,
    search: IconButton,
    env: Env,
    screen: Rect,
    rows: Vec<Button>,
}
impl SettingsList {
    pub(super) fn new(base: &Theme, screen: Rect, env: Env) -> Self {
        let t = shell::theme(base, screen);
        let header = shell::Header::new("Settings", true, screen, &t);
        let mut search = IconButton::new(Icon::Search);
        search.place(Rect::new(screen.right() - t.px(94.), screen.y, t.px(44.), t.px(44.)));
        let h = super::pagination::pack(&t, screen.h - t.px(44.), &[Default::default(); PageId::CATEGORIES.len()]).row;
        let rows = PageId::CATEGORIES
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let mut b = Button::control(id.title(), ButtonKind::Text);
                b.place(
                    Rect::new(screen.x + t.px(16.), screen.y + t.px(44.) + i as i32 * h, screen.w - t.px(32.), h),
                    &t,
                );
                b
            })
            .collect();
        Self { header, search, env, screen, rows }
    }
    fn pressed(&self) -> (bool, bool, Option<usize>) {
        (self.header.is_pressed(), self.search.is_pressed(), self.rows.iter().position(Button::is_pressed))
    }
    #[cfg(test)]
    pub(super) fn row_rect(&self, i: usize) -> Rect {
        self.rows[i].rect()
    }
    #[cfg(test)]
    pub(super) fn search_rect(&self) -> Rect {
        self.search.rect()
    }
    #[cfg(test)]
    pub(super) fn columns(&self) -> usize {
        1
    }
}
impl Screen for SettingsList {
    fn settings_layer(&self) -> crate::screens::SettingsLayer {
        crate::screens::SettingsLayer::Root
    }
    fn name(&self) -> &'static str {
        "Settings"
    }
    fn relayout_state(&self, state: &mut RelayoutState) {
        state.settings.push(SettingsScreen::List);
    }
    fn can_auto_turn(&self) -> bool {
        true
    }
    fn on_return(&mut self, cx: &mut EventCx) {
        cx.redraw();
    }
    fn draw(&mut self, cx: &mut DrawCx) {
        let t = shell::theme(cx.theme, self.screen);
        let mut cx = cx.with_theme(&t);
        self.header.draw(&mut cx);
        self.search.draw(&mut cx);
        for (id, b) in PageId::CATEGORIES.iter().zip(&self.rows) {
            let r = b.rect();
            if b.is_pressed() {
                shell::mark(r, &mut cx);
            }
            cx.icon(id.icon(), Rect::new(r.x, r.y, t.px(18.), r.h), t.px(18.), INK);
            let mut style = t.body;
            style.weight = Weight::Medium;
            cx.line(id.title(), style, Rect::new(r.x + t.px(30.), r.y, r.w - t.px(52.), r.h), HAlign::Left);
            cx.icon(Icon::ChevronRight, Rect::new(r.right() - t.px(13.), r.y, t.px(13.), r.h), t.px(13.), INK);
            cx.hline(r.bottom(), r.x, r.right(), t.hairline, RULE);
        }
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"screen":"settings-root","rows":PageId::CATEGORIES.iter().zip(&self.rows).map(|(id,b)|serde_json::json!({"id":id.slug(),"label":id.title(),"rect":shell::rect_json(b.rect())})).collect::<Vec<_>>(),"search":shell::rect_json(self.search.rect())})
    }
    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        let before = self.pressed();
        if let Some(action) = self.header.on_gesture(&g) {
            return action;
        }
        if self.search.on_gesture(&g) {
            return Action::Push(Box::new(SettingsSearch::new(cx.theme, cx.screen, self.env.clone(), "")));
        }
        for (id, b) in PageId::CATEGORIES.iter().zip(&mut self.rows) {
            if b.on_gesture(&g) {
                return Action::Push(id.open(cx.theme, cx.screen, &self.env));
            }
        }
        if self.pressed() != before {
            cx.redraw();
        }
        Action::None
    }
}
