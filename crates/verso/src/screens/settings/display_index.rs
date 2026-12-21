//! Display category reuses native preferences and the authoritative Settings registry.
use super::model::{Page, Row, RowEvent, RowId, Section};
use super::{Env, PageId};
use crate::geom::Rect;
use crate::gfx::{HAlign, Icon, TextRenderer};
use crate::screens::{Action, EventCx};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, INK2, PAPER, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind, Toggle};
pub(super) struct DisplayIndex {
    env: Env,
    dark_navigation: Button,
    dark_switch: Toggle,
}
impl DisplayIndex {
    pub fn new(env: Env) -> Self {
        Self {
            dark_switch: Toggle::control(env.store.settings().dark_mode),
            dark_navigation: Button::control("", ButtonKind::Text),
            env,
        }
    }
}
impl Page for DisplayIndex {
    fn id(&self) -> PageId {
        PageId::Display
    }
    fn sections(&self) -> Vec<Section> {
        let store = &self.env.store;
        vec![
            Section::new(vec![
                super::interface::link(store, "ui_font", PageId::InterfaceFont),
                Row::link("keyboard", "Keyboard layouts").opens(PageId::KeyboardLayouts),
                Row::link("top_drawer", "Top Drawer").keywords(PageId::TopDrawer.keywords()).opens(PageId::TopDrawer),
                Row::picker(
                    "pagination_swipe",
                    "Pagination swipe",
                    vec!["Horizontal", "Vertical", "Both"],
                    Some(match store.settings().pagination_swipe {
                        crate::store::PaginationSwipe::Horizontal => 0,
                        crate::store::PaginationSwipe::Vertical => 1,
                        crate::store::PaginationSwipe::Both => 2,
                    }),
                )
                .note("Lists and panels only; Reader page turns are unchanged."),
            ]),
            Section::labelled(
                "Screen & sleep",
                vec![
                    Row::custom("dark_mode", "Dark mode")
                        .current_value(PageId::DarkMode.summary(store))
                        .opens(PageId::DarkMode),
                    Row::link("orientation", "Orientation").opens(PageId::Orientation),
                    Row::link("flash", "Screen refresh").opens(PageId::ScreenControls),
                    Row::link("sleep", "Sleep screen").opens(PageId::SleepScreen),
                ],
            ),
        ]
    }
    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        if let ("pagination_swipe", RowEvent::Choose(i)) = (id, event) {
            if let Some(mode) = [
                crate::store::PaginationSwipe::Horizontal,
                crate::store::PaginationSwipe::Vertical,
                crate::store::PaginationSwipe::Both,
            ]
            .get(i)
            {
                super::save(&self.env.store, cx, "Pagination swipe", |s| s.pagination_swipe = *mode);
            }
            return Action::None;
        }
        if event != RowEvent::Tap {
            return Action::None;
        }
        let page = match id {
            "ui_font" => PageId::InterfaceFont,
            "keyboard" => PageId::KeyboardLayouts,
            "top_drawer" => PageId::TopDrawer,
            "dark_mode" => PageId::DarkMode,
            "orientation" => PageId::Orientation,
            "flash" => PageId::ScreenControls,
            "sleep" => PageId::SleepScreen,
            _ => return Action::None,
        };
        Action::Push(page.open_marked(
            cx.theme,
            cx.screen,
            &self.env,
            matches!(id, "orientation" | "flash").then_some(id),
        ))
    }
    fn custom_height(&self, _: RowId, _: i32, t: &Theme, _: &mut TextRenderer) -> i32 {
        t.px(44.)
    }
    fn draw_custom(&mut self, id: RowId, rect: Rect, cx: &mut DrawCx) {
        if id != "dark_mode" {
            return;
        }
        let t = cx.theme;
        let switch_hit = Rect::new(rect.right() - t.px(44.), rect.y, t.px(44.), rect.h);
        let navigation = Rect::new(rect.x, rect.y, rect.w - t.px(54.), rect.h);
        self.dark_navigation.place(navigation, t);
        self.dark_navigation.draw(cx);
        self.dark_switch.on = self.env.store.settings().dark_mode;
        self.dark_switch.place_with_hit(rect.right(), rect.center().y, t, switch_hit);
        let ink = if self.dark_navigation.is_pressed() { PAPER } else { INK };
        let muted = if self.dark_navigation.is_pressed() { PAPER } else { INK2 };
        let arrow = Rect::new(navigation.right() - t.px(18.), rect.y, t.px(18.), rect.h);
        let label = Rect::new(rect.x, rect.y, t.px(85.), rect.h);
        let value = Rect::new(label.right() + t.px(6.), rect.y, arrow.x - label.right() - t.px(12.), rect.h);
        cx.line("Dark mode", t.body.gray(ink), label, HAlign::Left);
        cx.line(&PageId::DarkMode.summary(&self.env.store), t.body.gray(muted), value, HAlign::Right);
        cx.icon(Icon::ChevronRight, arrow, t.px(15.), muted);
        self.dark_switch.draw(cx);
    }
    fn custom_pressed(&self) -> u32 {
        u32::from(self.dark_navigation.is_pressed())
    }
    fn custom_gesture(&mut self, id: RowId, _: Rect, gesture: &Gesture, cx: &mut EventCx) -> Action {
        if id != "dark_mode" {
            return Action::None;
        }
        if let Some(on) = self.dark_switch.on_gesture(gesture) {
            if super::save(&self.env.store, cx, "dark mode", |s| s.dark_mode = on) {
                return Action::DarkMode(on);
            }
            self.dark_switch.on = self.env.store.settings().dark_mode;
        }
        if self.dark_navigation.on_gesture(gesture) {
            return self.on_row(id, RowEvent::Tap, cx);
        }
        Action::None
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"dark_mode": {
            "navigation": super::shell::rect_json(self.dark_navigation.hit_rect()),
            "switch": super::shell::rect_json(self.dark_switch.hit_rect()),
            "switch_visual": super::shell::rect_json(self.dark_switch.rect()),
            "on": self.env.store.settings().dark_mode,
            "value": PageId::DarkMode.summary(&self.env.store)
        }})
    }
}

#[cfg(test)]
mod tests {
    use super::super::screen::SettingsPage;
    use super::super::screen::tests::{draw, env, tap};
    use super::*;

    #[test]
    fn dark_index_has_independent_native_navigation_and_switch_targets() {
        for screen in [Rect::new(0, 0, 600, 800), Rect::new(0, 0, 800, 600)] {
            let dir = tempfile::tempdir().unwrap();
            let store = crate::store::Store::at(dir.path().join("data"));
            store
                .update_settings(|s| {
                    s.dark_page_flash = Some(19);
                    s.dark_full_updates = true;
                })
                .unwrap();
            let t = Theme::for_dpi(167);
            let mut page = SettingsPage::new(&t, screen, store.clone(), DisplayIndex::new(env(&store)));
            page.restore_page(2);
            draw(&mut page, &t, screen);
            let navigation = page.page.dark_navigation.hit_rect();
            let switch = page.page.dark_switch.hit_rect();
            assert!(navigation.intersect(&switch).is_none());
            assert!(matches!(tap(&mut page, &t, screen, switch).0, Action::DarkMode(true)));
            assert_eq!((store.settings().dark_page_flash, store.settings().dark_full_updates), (Some(19), true));
            draw(&mut page, &t, screen);
            assert!(matches!(tap(&mut page, &t, screen, navigation).0, Action::Push(_)));
            assert!(store.settings().dark_mode, "navigation does not toggle");
            // Navigation left this host stale. Returning to it presents a new
            // frame before another touch; use that frame's actual target.
            draw(&mut page, &t, screen);
            let switch = page.page.dark_switch.hit_rect();
            let navigation = page.page.dark_navigation.hit_rect();
            assert!(navigation.intersect(&switch).is_none());
            assert!(page.control("dark_mode").contains_rect(&switch));
            let path = dir.path().join("data/settings.json");
            std::fs::remove_file(&path).unwrap();
            std::fs::create_dir_all(path.join("blocked")).unwrap();
            let (action, toast) = tap(&mut page, &t, screen, switch);
            assert!(
                matches!(action, Action::None),
                "failed switch must not emit an action; toast={toast:?}, switch={switch:?}, navigation={navigation:?}"
            );
            assert_eq!(toast.as_deref(), Some("Couldn't save dark mode"));
            assert!(store.settings().dark_mode);
            assert!(page.page.dark_switch.on, "failed save restores the actual value");
        }
    }
}
