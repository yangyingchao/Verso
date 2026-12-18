//! Buttons with a label (and optional icon), and icon-only buttons.
//! Pressed means inverted, refreshed with `Fast`; it acts when the finger lifts.
//! Adopted controls use frozen reference geometry and explicit disjoint hit
//! allocations; legacy callers retain their physical metrics and fit behavior.

use crate::geom::Rect;
use crate::gfx::{HAlign, Icon, TextRenderer, TextStyle};
use crate::platform::RefreshMode;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{DISABLED_BORDER, DISABLED_TEXT, INK, INK_FILL, INK3, LINE, PAPER, Theme, TypeRole};
use crate::ui::widget::{DrawCx, Press, PressEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// Black fill, white text. The main action.
    Primary,
    /// Black outline.
    Secondary,
    /// Borderless action; keeps its full reserved touch target.
    Text,
}

/// The style and side padding for a button label in a button `width` wide.
/// A label that doesn't fit first gives up some padding, then shrinks to
/// 85% (four buttons on a 6" screen), before it's cut short.
pub fn fit_label(
    text: &mut TextRenderer,
    label: &str,
    mut style: TextStyle,
    width: i32,
    t: &Theme,
) -> (TextStyle, i32) {
    let w = text.width(label, style);
    let mut pad = t.mm(2.0);
    if w > (width - 2 * pad) as f32 {
        pad = t.mm(1.0);
        let fit = (width - 2 * pad) as f32 / w.max(1.0);
        if fit < 1.0 {
            style.size = (style.size * fit.max(0.85)).floor();
        }
    }
    (style, pad)
}

/// The frozen reader-format glyphs use a 24 px optical box, independently
/// of the smaller accessory icon and the control's touch target.
pub(crate) fn control_icon_size(t: &Theme, icon: Icon) -> i32 {
    match icon {
        Icon::PanelArrowRight => t.px(14.),
        Icon::ProgressTop | Icon::ProgressBottom => t.px(16.0),
        Icon::AlignLeft | Icon::AlignJustify | Icon::ParagraphIndent | Icon::ParagraphSpaced => t.px(24.0),
        _ => t.icon_small,
    }
}

pub struct Button {
    pub label: String,
    pub icon: Option<Icon>,
    pub kind: ButtonKind,
    pub enabled: bool,
    /// Persistent choice state; independent multiple choices may show a check.
    pub selected: bool,
    pub check: bool,
    choice: bool,
    foundation: bool,
    content_padding: Option<i32>,
    leading_icon: bool,
    rect: Rect,
    hit: Rect,
    press: Press,
}

impl Button {
    pub fn new(label: impl Into<String>, kind: ButtonKind) -> Self {
        Self {
            label: label.into(),
            icon: None,
            kind,
            enabled: true,
            selected: false,
            check: false,
            choice: false,
            foundation: false,
            content_padding: None,
            leading_icon: false,
            rect: Rect::default(),
            hit: Rect::default(),
            press: Press::default(),
        }
    }

    /// Frozen rectangular control, with measured labels at their semantic size.
    pub fn control(label: impl Into<String>, kind: ButtonKind) -> Self {
        Self { foundation: true, ..Self::new(label, kind) }
    }

    /// Local frozen text actions can reserve their own content inset while
    /// retaining independent visual and touch bounds.
    pub fn content_padding(&mut self, pixels: i32) {
        self.content_padding = Some(pixels);
    }

    /// Header Back uses a leading glyph; incumbent text actions keep theirs trailing.
    pub fn with_leading_icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self.leading_icon = true;
        self
    }

    pub fn choice(label: impl Into<String>, selected: bool) -> Self {
        Self { choice: true, selected, ..Self::control(label, ButtonKind::Secondary) }
    }

    pub fn with_icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    /// Adopted controls keep this exact allocation; use `place_with_hit` to
    /// reserve safe expansion separately. Legacy buttons retain the 9 mm floor.
    pub fn place(&mut self, rect: Rect, theme: &Theme) {
        self.rect = rect;
        let target = if self.foundation { theme.control_target() } else { theme.target };
        self.hit = if self.foundation { rect } else { rect.at_least(target, target) };
    }

    /// Expand only inside space already allocated by the host. A disjoint
    /// allocation is the host's responsibility; visual geometry never changes.
    pub fn place_with_hit(&mut self, visual: Rect, hit: Rect) -> bool {
        if visual.is_empty() || !hit.contains_rect(&visual) {
            return false;
        }
        self.rect = visual;
        self.hit = hit;
        true
    }

    pub fn measured_width(&self, text: &mut TextRenderer, theme: &Theme) -> i32 {
        let style = if self.foundation { theme.text(TypeRole::Label) } else { theme.button };
        text.width(&self.label, style).ceil() as i32
            + 2 * if self.foundation { theme.px(12.0) } else { theme.mm(3.0) }
            + self.icon.map_or(0, |icon| {
                (if self.foundation { control_icon_size(theme, icon) } else { theme.icon_small })
                    + if self.foundation { theme.px(8.0) } else { theme.mm(2.0) }
            })
            + if self.check { theme.px(32.0) } else { 0 }
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// Touch geometry is independent of the visible control. The caller
    /// must reserve it without overlapping a neighbouring target.
    pub fn hit_rect(&self) -> Rect {
        self.hit
    }

    pub fn is_pressed(&self) -> bool {
        self.press.is_down()
    }

    /// True when the button was tapped (or long-pressed and released).
    pub fn on_gesture(&mut self, g: &Gesture) -> bool {
        if !self.enabled {
            // A press that was under way must not outlive being disabled.
            self.press = Press::default();
            return false;
        }
        matches!(self.press.on_gesture(g, self.hit), Some(PressEvent::Tap | PressEvent::LongPressEnd))
    }

    /// `on_gesture` for a button with a second action on a long-press:
    /// `LongPress` as soon as the finger has been held still (the press
    /// ends there, so lifting it does nothing more), `Tap` for a tap.
    pub fn on_gesture_or_hold(&mut self, g: &Gesture) -> Option<PressEvent> {
        if !self.enabled {
            self.press = Press::default();
            return None;
        }
        match self.press.on_gesture(g, self.hit)? {
            PressEvent::LongPress => {
                self.press = Press::default();
                Some(PressEvent::LongPress)
            }
            _ => Some(PressEvent::Tap),
        }
    }

    pub fn draw(&self, cx: &mut DrawCx) {
        if self.foundation {
            self.draw_with_role(cx, TypeRole::Label);
        } else {
            self.draw_style(cx, cx.theme.button, INK3, LINE);
        }
    }

    /// Adopt a semantic Theme role without changing incumbent button callers.
    pub fn draw_with_role(&self, cx: &mut DrawCx, role: TypeRole) {
        self.draw_style(cx, cx.theme.text(role), DISABLED_TEXT, DISABLED_BORDER);
    }

    /// Font-preview actions can use an explicit document/serif style without
    /// changing interface roles or the configured interface font.
    pub fn draw_with_style(&self, cx: &mut DrawCx, style: TextStyle) {
        self.draw_style(cx, style, DISABLED_TEXT, DISABLED_BORDER);
    }

    fn draw_style(&self, cx: &mut DrawCx, style: TextStyle, disabled_text: u8, disabled_border: u8) {
        let t = cx.theme;
        let (r, radius, border) =
            (self.rect, if self.foundation { t.control_radius() } else { t.radius }, t.border as f32);
        let pressed = self.press.is_down();
        let fg = if !self.enabled {
            if self.kind != ButtonKind::Text {
                cx.canvas.stroke_rounded_rect(r, radius, border, disabled_border);
            }
            disabled_text
        } else if pressed {
            // Inverted: a primary button turns white with an outline.
            cx.hint(r, RefreshMode::Fast);
            match self.kind {
                ButtonKind::Primary => {
                    cx.canvas.stroke_rounded_rect(r, radius, border, INK);
                    INK
                }
                ButtonKind::Secondary | ButtonKind::Text => {
                    cx.canvas.fill_rounded_rect(r, radius, INK_FILL);
                    PAPER
                }
            }
        } else if self.foundation && self.selected {
            cx.canvas.fill_rounded_rect(r, radius, INK_FILL);
            PAPER
        } else if self.foundation && self.choice {
            cx.canvas.fill_rounded_rect(r, radius, crate::ui::theme::ROW);
            cx.canvas.stroke_rounded_rect(r, radius, t.hairline as f32, crate::ui::theme::RULE);
            INK
        } else {
            match self.kind {
                ButtonKind::Primary => {
                    cx.canvas.fill_rounded_rect(r, radius, INK_FILL);
                    PAPER
                }
                ButtonKind::Secondary => {
                    cx.canvas.stroke_rounded_rect(r, radius, border, INK);
                    INK
                }
                ButtonKind::Text => INK,
            }
        };
        if self.foundation && self.check && self.selected && self.enabled {
            cx.icon(Icon::Check, Rect::new(r.right() - t.px(24.0), r.y, t.px(12.0), r.h), t.px(12.0), fg);
        }
        let r = if self.foundation && self.check { Rect { w: r.w - t.px(32.0), ..r } } else { r };
        let style = style.gray(fg);
        let Some(icon) = self.icon else {
            let (style, pad) = if self.foundation {
                (style, self.content_padding.unwrap_or_else(|| t.px(12.0)))
            } else {
                fit_label(cx.text, &self.label, style, r.w, t)
            };
            cx.line(&self.label, style, r.inset_xy(pad, 0), HAlign::Center);
            return;
        };
        // Icon and label, centred together.
        let gap = if self.foundation {
            t.px(if self.leading_icon || icon == Icon::PanelArrowRight {
                6.0
            } else if self.kind == ButtonKind::Text {
                4.0
            } else {
                8.0
            })
        } else {
            t.mm(2.0)
        };
        let icon_size = if self.foundation { control_icon_size(t, icon) } else { t.icon_small };
        // Frozen centered Format tiles have no horizontal content padding.
        // Leading rows retain their 12 px inset and reserved checkmark slot.
        let pad = if self.foundation && self.choice && !self.check {
            0
        } else if self.foundation {
            t.px(12.0)
        } else {
            t.mm(2.0)
        };
        let max_text = (r.w - icon_size - gap - 2 * pad).max(0);
        let text_w = (cx.text.width(&self.label, style).ceil() as i32).min(max_text);
        let x = if self.foundation && self.check {
            r.x + t.px(12.0)
        } else {
            r.center().x - (icon_size + gap + text_w) / 2
        };
        if self.kind == ButtonKind::Text && !self.leading_icon {
            cx.icon(icon, Rect::new(r.right() - icon_size, r.y, icon_size, r.h), icon_size, fg);
            cx.line(&self.label, style, Rect::new(r.x, r.y, r.w - icon_size - gap, r.h), HAlign::Right);
            return;
        }
        let icon_rect = Rect::new(x, r.y, icon_size, r.h);
        cx.icon(icon, icon_rect, icon_size, fg);
        cx.line(&self.label, style, Rect::new(icon_rect.right() + gap, r.y, text_w + 2, r.h), HAlign::Left);
    }
}

/// Icon-only action. Legacy metrics are physical; adopted controls use the
/// reference Theme and a separately allocated target around the visible glyph.
pub struct IconButton {
    pub icon: Icon,
    pub enabled: bool,
    /// Drawn gray like a disabled button but still tappable, for a control
    /// that explains why it can't act yet.
    pub dimmed: bool,
    /// Icon size in pixels (defaults to the theme's icon size).
    pub size: Option<i32>,
    /// Circular press highlight (radius = height / 2) instead of `theme.radius`.
    pub round: bool,
    foundation: bool,
    rect: Rect,
    press: Press,
}

impl IconButton {
    pub fn new(icon: Icon) -> Self {
        Self {
            icon,
            enabled: true,
            dimmed: false,
            size: None,
            round: false,
            foundation: false,
            rect: Rect::default(),
            press: Press::default(),
        }
    }

    pub fn control(icon: Icon) -> Self {
        Self { foundation: true, ..Self::new(icon) }
    }

    /// `rect` is the touch target; the icon is centred in it.
    pub fn place(&mut self, rect: Rect) {
        self.rect = rect;
    }

    pub fn is_pressed(&self) -> bool {
        self.press.is_down()
    }

    /// Places a target-sized button centred on `center`.
    pub fn place_at(&mut self, center: crate::geom::Point, theme: &Theme) {
        let target = if self.foundation { theme.control_target() } else { theme.target };
        self.rect = Rect::centered(center, target, target);
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn on_gesture(&mut self, g: &Gesture) -> bool {
        if !self.enabled {
            self.press = Press::default();
            return false;
        }
        matches!(self.press.on_gesture(g, self.rect), Some(PressEvent::Tap | PressEvent::LongPressEnd))
    }

    pub fn draw(&self, cx: &mut DrawCx) {
        self.draw_in(cx, self.rect);
    }
    /// Visual placement may differ from the unchanged interactive target.
    pub fn draw_in(&self, cx: &mut DrawCx, visual: Rect) {
        let size = self.size.unwrap_or(cx.theme.icon);
        let fg = if !self.enabled || self.dimmed && !self.press.is_down() {
            if self.foundation { DISABLED_TEXT } else { INK3 }
        } else if self.press.is_down() {
            let radius = if self.round { self.rect.h as f32 / 2.0 } else { cx.theme.radius };
            cx.canvas.fill_rounded_rect(self.rect, radius, INK_FILL);
            cx.hint(self.rect, RefreshMode::Fast);
            PAPER
        } else {
            INK
        };
        cx.icon(self.icon, visual, size, fg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;

    #[test]
    fn button_clicks_on_lift_not_on_touch() {
        let theme = Theme::for_dpi(300);
        let mut b = Button::new("Continue", ButtonKind::Primary);
        b.place(Rect::new(0, 0, 400, 118), &theme);
        let p = Point::new(200, 50);
        assert!(!b.on_gesture(&Gesture::Down(p)));
        assert!(b.is_pressed());
        assert!(b.on_gesture(&Gesture::Tap(p)));
        assert!(!b.is_pressed());
    }

    #[test]
    fn swiping_off_a_button_doesnt_click() {
        let theme = Theme::for_dpi(300);
        let mut b = Button::new("Continue", ButtonKind::Primary);
        b.place(Rect::new(0, 0, 400, 118), &theme);
        b.on_gesture(&Gesture::Down(Point::new(200, 50)));
        b.on_gesture(&Gesture::Move(Point::new(600, 50)));
        assert!(!b.on_gesture(&Gesture::Cancel(Point::new(600, 50))));
    }

    #[test]
    fn disabled_buttons_ignore_touches() {
        let theme = Theme::for_dpi(300);
        let mut b = Button::new("Disabled", ButtonKind::Secondary).disabled();
        b.place(Rect::new(0, 0, 400, 118), &theme);
        b.on_gesture(&Gesture::Down(Point::new(200, 50)));
        assert!(!b.is_pressed());
        assert!(!b.on_gesture(&Gesture::Tap(Point::new(200, 50))));
    }

    #[test]
    fn disabling_mid_press_drops_the_press() {
        let theme = Theme::for_dpi(300);
        let mut b = Button::new("Go", ButtonKind::Primary);
        b.place(Rect::new(0, 0, 400, 118), &theme);
        let p = Point::new(200, 50);
        b.on_gesture(&Gesture::Down(p));
        assert!(b.is_pressed());
        b.enabled = false;
        // The next touch's Down arrives while disabled.
        b.on_gesture(&Gesture::Down(Point::new(900, 50)));
        assert!(!b.is_pressed());
        b.enabled = true;
        assert!(!b.on_gesture(&Gesture::Tap(Point::new(900, 50))), "no ghost tap");
    }

    #[test]
    fn small_buttons_get_a_full_size_touch_target() {
        let theme = Theme::for_dpi(300);
        let mut b = Button::new("Ok", ButtonKind::Secondary);
        b.place(Rect::new(100, 100, 60, 40), &theme);
        // 40 px tall, but a finger 30 px below the top edge still hits it.
        b.on_gesture(&Gesture::Down(Point::new(130, 70)));
        assert!(b.on_gesture(&Gesture::Tap(Point::new(130, 70))));
    }
}

#[cfg(test)]
mod control_tests {
    use super::*;
    use crate::gfx::{Canvas, IconRenderer};
    #[test]
    fn controls_keep_gray_states_and_tight_fast_hints() {
        let t = Theme::for_dpi(300);
        let (mut canvas, mut text, mut icons, mut hints) =
            (Canvas::new(800, 400), TextRenderer::new(), IconRenderer::default(), Vec::new());
        let mut b = Button::choice("Indent", true);
        let r = Rect::new(100, 100, 500, t.control_height());
        assert!(b.place_with_hit(r, r.at_least(t.control_target(), t.control_target())));
        let pixel = |c: &Canvas| c.gray_data()[(r.y + 20) as usize * 800 + (r.x + 40) as usize];
        b.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
        assert_eq!(pixel(&canvas), 0x00, "selected control uses pure black fill");
        b.selected = false;
        b.on_gesture(&Gesture::Down(b.hit_rect().center()));
        b.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
        assert!(hints.iter().any(|h| h.rect == r && h.mode == RefreshMode::Fast));
        b.enabled = false;
        assert!(!b.on_gesture(&Gesture::Tap(b.hit_rect().center())));
        assert!(!b.is_pressed());
        assert_eq!(b.hit_rect().h, t.control_target());
    }
}
