//! The dictionary switcher's drop-down button.
use crate::{
    geom::Rect,
    gfx::{HAlign, Icon},
    platform::RefreshMode,
    ui::{
        gesture::Gesture,
        theme::{INK, INK_FILL, INK2, PAPER},
        widget::{DrawCx, Press, PressEvent},
        widgets::button::fit_label,
    },
};

/// An outlined button with a label, a quiet note and a chevron.
#[derive(Default)]
pub struct DropDown {
    rect: Rect,
    press: Press,
}

impl DropDown {
    /// An empty rectangle hides it.
    pub fn place(&mut self, rect: Rect) {
        self.rect = rect;
    }

    #[cfg(test)]
    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// True when it was tapped (or long-pressed and released).
    pub fn on_gesture(&mut self, g: &Gesture) -> bool {
        matches!(self.press.on_gesture(g, self.rect), Some(PressEvent::Tap | PressEvent::LongPressEnd))
    }

    pub fn draw(&self, cx: &mut DrawCx, label: &str, note: &str) {
        let t = cx.theme;
        let r = self.rect;
        if r.is_empty() {
            return;
        }
        let (fg, quiet) = if self.press.is_down() {
            cx.canvas.fill_rounded_rect(r, t.radius, INK_FILL);
            cx.hint(r, RefreshMode::Fast);
            (PAPER, PAPER)
        } else {
            cx.canvas.stroke_rounded_rect(r, t.radius, t.border as f32, INK);
            (INK, INK2)
        };
        let (pad, icon) = (t.mm(2.2), t.icon_small);
        let chevron = Rect::new(r.right() - pad - icon, r.y, icon, r.h);
        cx.icon(Icon::ChevronDown, chevron, icon, quiet);
        let mut right = chevron.x - t.mm(1.0);
        if !note.is_empty() {
            let note_style = t.small.gray(quiet);
            let note_w = (cx.text.width(note, note_style).ceil() as i32).min(r.w / 2);
            let note_rect = Rect::new(right - note_w, r.y, note_w + 1, r.h);
            cx.line(note, note_style, note_rect, HAlign::Right);
            right = note_rect.x - t.mm(1.0);
        }
        let left = r.x + pad;
        let label_rect = Rect::new(left, r.y, (right - left).max(0), r.h);
        // The label shrinks a little before it's cut short.
        let (style, _) = fit_label(cx.text, label, t.button, label_rect.w + 2 * t.mm(1.0), t);
        cx.line(label, style.gray(fg), label_rect, HAlign::Left);
    }
}
