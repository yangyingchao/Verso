//! Settings → Advanced → Developer, in developer mode: keeping the device
//! awake.
//!
//! "Keep awake" shows the device's own setting (`platform::awake`, which
//! `scripts/kindle-awake.sh` sets too), so nothing is saved: it outlives
//! Verso and ends with a restart, or when developer mode goes off.
use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::platform::awake;
use crate::screens::settings::shell;
use crate::screens::{Action, EventCx, Screen};
use crate::ui::gesture::Gesture;
use crate::ui::theme::INK2;
use crate::ui::theme::Theme;
use crate::ui::widget::DrawCx;
use crate::ui::widgets::Toggle;

pub struct DeveloperScreen {
    top: crate::screens::navigation::Header,
    theme: Theme,
    content: Rect,
    keep_awake: Toggle,
}

impl DeveloperScreen {
    pub fn new(t: &Theme, screen: Rect) -> Self {
        let theme = shell::theme(t, screen);
        let top = shell::Header::new("Developer", false, screen, &theme);
        let content = screen.split_top(theme.top_bar).1.inset_xy(theme.margin, 0);
        let mut keep_awake = Toggle::control(false);
        let hit = Rect::new(content.right() - theme.target, content.y, theme.target, theme.target);
        keep_awake.place_with_hit(hit.right(), hit.center().y, &theme, hit);
        let mut this = Self { top, theme, content, keep_awake };
        this.read_keep_awake();
        this
    }

    fn read_keep_awake(&mut self) {
        let on = awake::kept_awake().inspect_err(|e| log::warn!("reading keep-awake: {e:#}"));
        self.keep_awake.enabled = on.is_ok();
        self.keep_awake.on = on.unwrap_or(false);
    }
}

impl Screen for DeveloperScreen {
    fn settings_layer(&self) -> crate::screens::SettingsLayer {
        crate::screens::SettingsLayer::Page
    }
    fn draw(&mut self, cx: &mut DrawCx) {
        let t = &self.theme;
        let cx = &mut cx.with_theme(t);
        self.top.draw(cx);
        let c = self.content;
        let note = format!(
            "No idle sleep until the {} restarts. The power button and a sleep cover don’t work meanwhile.",
            crate::platform::device_name()
        );
        let (row, body) = c.split_top(t.target);
        cx.line("Keep awake", t.body, Rect { w: row.w - t.target, ..row }, HAlign::Left);
        self.keep_awake.draw(cx);
        let style = t.small.gray(INK2);
        let h = cx.text.measure(&note, style, Some(body.w as f32)).1.ceil() as i32;
        cx.paragraph(&note, style, Rect { h, ..body }, HAlign::Left);
    }

    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        cx.redraw();
        if let Some(action) = self.top.on_gesture(&g) {
            return action;
        }
        if let Some(on) = self.keep_awake.on_gesture(&g)
            && let Err(e) = awake::keep_awake(on)
        {
            log::error!("setting keep-awake: {e:#}");
            cx.toast("Couldn't change Keep awake", None);
            self.read_keep_awake();
        }
        Action::None
    }
}
