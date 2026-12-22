//! Shared navigation for full-screen tools. Back belongs to the parent, Close to the entry screen.
use super::Action;
use crate::geom::Rect;
use crate::gfx::Icon;
use crate::ui::gesture::Gesture;
use crate::ui::theme::Theme;
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{IconButton, TopBar};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Navigation {
    Back,
    Close,
}

pub(super) struct Header {
    top: TopBar,
    close: IconButton,
    root: bool,
    native: bool,
}
impl Header {
    pub fn new(title: &str, root: bool, screen: Rect, t: &Theme) -> Self {
        let mut top = TopBar::new(title, !root);
        top.border = false;
        top.trailing = t.px(if root { 94. } else { 50. });
        top.place(screen, t);
        let mut close = IconButton::new(Icon::Close);
        close.place(Rect::new(screen.right() - t.px(50.), screen.y, t.px(44.), t.px(44.)));
        Self { top, close, root, native: false }
    }
    /// Keep the battery and native row metrics on older Settings pages.
    pub fn with_battery(title: &str, screen: Rect, t: &Theme) -> Self {
        Self::native(title, screen, t, true)
    }
    pub fn native(title: &str, screen: Rect, t: &Theme, battery: bool) -> Self {
        let mut top = TopBar::new(title, true);
        top.show_battery = battery;
        top.border = false;
        top.place(screen.split_right(t.target).1, t);
        let mut close = IconButton::new(Icon::Close);
        close.place(Rect::new(screen.right() - t.target, screen.y, t.target, t.top_bar));
        Self { top, close, root: false, native: true }
    }
    pub fn draw(&self, cx: &mut DrawCx) {
        self.top.draw_fitted(cx, cx.theme.px_f32(16.));
        let r = self.top.rect();
        if self.native {
            cx.hline(r.bottom(), r.x, self.close.rect().right(), cx.theme.border, crate::ui::theme::INK);
        } else {
            cx.hline(r.bottom(), r.x, r.right(), cx.theme.hairline, crate::ui::theme::DIVIDER);
        }
        self.close.draw(cx);
    }
    pub fn navigation(&mut self, g: &Gesture) -> Option<Navigation> {
        if self.top.on_gesture(g) {
            Some(Navigation::Back)
        } else if self.close.on_gesture(g) {
            Some(Navigation::Close)
        } else {
            None
        }
    }
    /// Stack-backed destinations. In-place tools consume navigation() directly.
    pub fn on_gesture(&mut self, g: &Gesture) -> Option<Action> {
        self.navigation(g).map(|nav| match nav {
            Navigation::Close if !self.root => Action::CloseSettings,
            _ => Action::Pop,
        })
    }
    pub fn rect(&self) -> Rect {
        self.top.rect()
    }
    pub fn is_pressed(&self) -> bool {
        self.top.is_pressed() || self.close.is_pressed()
    }
}
