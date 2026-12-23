//! An on/off switch. Legacy geometry is a 9 × 5 mm pill; adopted geometry
//! follows the frozen 34 × 19 logical-pixel visual. Tap flips the value.
//! ToggleCell owns a separately reserved target around label and pill.

use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{DISABLED_BORDER, INK, INK_FILL, INK3, PAPER, Theme};
use crate::ui::widget::{DrawCx, Press};

pub struct Toggle {
    pub on: bool,
    pub enabled: bool,
    foundation: bool,
    rect: Rect,
    hit: Rect,
    press: Press,
}

impl Toggle {
    pub fn new(on: bool) -> Self {
        Self {
            on,
            enabled: true,
            foundation: false,
            rect: Rect::default(),
            hit: Rect::default(),
            press: Press::default(),
        }
    }

    pub fn control(on: bool) -> Self {
        Self { foundation: true, ..Self::new(on) }
    }

    pub fn hit_rect(&self) -> Rect {
        self.hit
    }

    /// The pill's size for a theme.
    pub fn size(theme: &Theme) -> (i32, i32) {
        (theme.mm(9.0), theme.mm(5.0))
    }

    /// Places the pill with its right edge at `right`, centred on `cy`.
    pub fn place(&mut self, right: i32, cy: i32, theme: &Theme) {
        let (w, h) = if self.foundation { (theme.px(34.0), theme.px(19.0)) } else { Self::size(theme) };
        self.rect = Rect::new(right - w, cy - h / 2, w, h);
        self.hit = if self.foundation { self.rect } else { self.rect.at_least(theme.target, theme.target) };
    }

    /// Place a shared control with a caller-reserved, disjoint interaction target.
    pub fn place_with_hit(&mut self, right: i32, cy: i32, theme: &Theme, hit: Rect) {
        self.place(right, cy, theme);
        self.hit = hit;
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// Returns the new value when tapped.
    pub fn on_gesture(&mut self, g: &Gesture) -> Option<bool> {
        self.press.clicked(g, self.hit, self.enabled).then(|| self.flip())
    }

    fn flip(&mut self) -> bool {
        self.on = !self.on;
        self.on
    }

    pub fn draw(&self, cx: &mut DrawCx) {
        self.draw_disabled_ink(cx, DISABLED_BORDER);
    }

    /// A host may mute a locked control using its own secondary text color.
    pub fn draw_disabled_ink(&self, cx: &mut DrawCx, disabled: u8) {
        self.draw_with_availability(cx, self.enabled, disabled);
    }

    /// Pending controls can retain a live reversal target while painting the
    /// last confirmed value neutrally. This never changes their action owner.
    pub fn draw_with_availability(&self, cx: &mut DrawCx, enabled: bool, disabled: u8) {
        if !self.foundation {
            draw_pill(cx, self.rect, self.on, enabled);
            return;
        }
        let r = self.rect;
        let ink = if enabled { INK } else { disabled };
        let radius = r.h as f32 / 2.0;
        if self.on {
            cx.canvas.fill_rounded_rect(r, radius, if enabled { INK_FILL } else { ink });
        } else {
            cx.canvas.stroke_rounded_rect(r, radius, cx.theme.px_f32(1.5), ink);
        }
        let radius = cx.theme.px_f32(5.5);
        let inset = cx.theme.px_f32(4.0);
        let x = if self.on { r.right() as f32 - inset - radius } else { r.x as f32 + inset + radius };
        cx.canvas.fill_circle(x, r.center().y as f32, radius, if self.on { PAPER } else { ink });
    }
}

/// Draws a toggle pill in `rect` (also used by list rows).
pub fn draw_pill(cx: &mut DrawCx, rect: Rect, on: bool, enabled: bool) {
    let ink = if enabled { INK } else { INK3 };
    let h = rect.h as f32;
    let knob = h - 2.0 * cx.theme.mm(0.8) as f32;
    let cy = rect.y as f32 + h / 2.0;
    if on {
        cx.canvas.fill_rounded_rect(rect, h / 2.0, if enabled { INK_FILL } else { INK3 });
        cx.canvas.fill_circle(rect.right() as f32 - h / 2.0, cy, knob / 2.0, PAPER);
    } else {
        cx.canvas.stroke_rounded_rect(rect, h / 2.0, cx.theme.border as f32, ink);
        cx.canvas.fill_circle(rect.x as f32 + h / 2.0, cy, knob / 2.0 - 2.0, ink);
    }
}

/// A labelled toggle cell where tapping anywhere in `cell` flips the toggle.
pub struct ToggleCell {
    pub label: &'static str,
    pub cell: Rect,
    pub toggle: Toggle,
    pub press: Press,
    visual: Rect,
}

impl ToggleCell {
    pub fn new(label: &'static str, on: bool, cell: Rect, t: &Theme) -> Self {
        Self::with_toggle(label, Toggle::new(on), cell, t)
    }

    fn with_toggle(label: &'static str, mut toggle: Toggle, cell: Rect, t: &Theme) -> Self {
        toggle.place(cell.right(), cell.center().y, t);
        Self { label, cell, toggle, press: Press::default(), visual: cell }
    }

    /// Adopt frozen typography and pill geometry. The entire cell is the sole
    /// touch target; do not also route gestures to its contained toggle.
    pub fn control(label: &'static str, on: bool, cell: Rect, t: &Theme) -> Self {
        Self::with_toggle(label, Toggle::control(on), cell, t)
    }

    /// Keep the visual row fixed while expanding its sole hit owner into a
    /// disjoint allocation. No pill/label moves to the expanded target center.
    pub fn control_with_hit(label: &'static str, on: bool, visual: Rect, hit: Rect, t: &Theme) -> Self {
        assert!(hit.contains_rect(&visual));
        let mut cell = Self::control(label, on, visual, t);
        cell.cell = hit;
        cell
    }

    pub fn visual_rect(&self) -> Rect {
        self.visual
    }

    pub fn measured_width(label: &str, t: &Theme, text: &mut crate::gfx::TextRenderer) -> i32 {
        text.width(label, t.text(crate::ui::theme::TypeRole::Label)).ceil() as i32 + t.px(8.0) + t.px(34.0)
    }

    pub fn on_gesture(&mut self, g: &Gesture) -> Option<bool> {
        self.press.clicked(g, self.cell, self.toggle.enabled).then(|| self.toggle.flip())
    }

    pub fn draw(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        let gap = if self.toggle.foundation { t.px(8.0) } else { t.mm(1.2) };
        let visual = if self.toggle.foundation { self.visual } else { self.cell };
        let label_w = (self.toggle.rect().x - visual.x - gap).max(0);
        let label_rect = Rect::new(visual.x, visual.y, label_w, visual.h);
        let style = if self.toggle.foundation {
            t.text(crate::ui::theme::TypeRole::Label).gray(if self.toggle.enabled {
                crate::ui::theme::LABEL
            } else {
                crate::ui::theme::DISABLED_TEXT
            })
        } else if cx.text.width(self.label, t.body) <= label_w as f32 {
            t.body
        } else {
            t.small
        };
        cx.line(self.label, style, label_rect, HAlign::Left);
        self.toggle.draw(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;

    #[test]
    fn tap_flips() {
        let theme = Theme::for_dpi(300);
        let mut t = Toggle::new(false);
        t.place(500, 300, &theme);
        let p = t.rect().center();
        t.on_gesture(&Gesture::Down(p));
        assert_eq!(t.on_gesture(&Gesture::Tap(p)), Some(true));
        t.on_gesture(&Gesture::Down(p));
        assert_eq!(t.on_gesture(&Gesture::Tap(p)), Some(false));
        // The touch area is bigger than the 5 mm tall pill.
        let near = Point::new(p.x, t.rect().y - 20);
        t.on_gesture(&Gesture::Down(near));
        assert_eq!(t.on_gesture(&Gesture::Tap(near)), Some(true));
    }
}

#[cfg(test)]
mod control_tests {
    use super::*;
    #[test]
    fn disabled_cell_drops_press_without_changing_saved_choice() {
        let t = Theme::for_dpi(300);
        let mut cell = ToggleCell::control("Use book", true, Rect::new(0, 0, 400, t.control_target()), &t);
        let p = cell.cell.center();
        cell.on_gesture(&Gesture::Down(p));
        cell.toggle.enabled = false;
        assert_eq!(cell.on_gesture(&Gesture::Tap(p)), None);
        assert!(cell.toggle.on);
        cell.toggle.enabled = true;
        assert_eq!(cell.on_gesture(&Gesture::Tap(p)), None, "a disabled press must not survive");
        cell.on_gesture(&Gesture::Down(p));
        assert_eq!(cell.on_gesture(&Gesture::Tap(p)), Some(false));
    }
}
