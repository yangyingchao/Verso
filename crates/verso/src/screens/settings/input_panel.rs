//! A panel for typing one value on a settings page: a heading, the field,
//! Cancel and Save, above the keyboard. The page owns what is typed: it
//! applies each input, checks the value and saves it.
use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::platform::TextInput;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, PAPER, Theme};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::{Button, ButtonKind, Keyboard, KeyboardLayout, TextField};

/// What a touch on the panel asks the page to do.
pub(super) enum PanelEvent {
    /// An editing key. The panel owns confirmation.
    Input(TextInput),
    Cancel,
    Save,
}

pub(super) struct InputPanel {
    screen: Rect,
    heading: &'static str,
    placeholder: &'static str,
    /// Opens on the symbols layer, whose first row is the digits.
    numbers: bool,
    sensitive: bool,
    outside: Press,
    pub(super) open: bool,
    pub(super) field: TextField,
    field_rect: Rect,
    panel_top: i32,
    keyboard: Keyboard,
    pub(super) cancel: Button,
    pub(super) save: Button,
}

impl InputPanel {
    pub(super) fn notice_area(&self, screen: Rect) -> Rect {
        if self.open { Rect { h: (self.panel_top - self.screen.y).max(0), ..screen } } else { screen }
    }

    pub(super) fn new(
        t: &Theme,
        screen: Rect,
        layouts: &[KeyboardLayout],
        heading: &'static str,
        placeholder: &'static str,
    ) -> Self {
        let t = &super::shell::theme(t, screen);
        let mut keyboard = Keyboard::reference(layouts, None);
        keyboard.place(screen, t);
        let mut this = Self {
            screen,
            heading,
            placeholder,
            numbers: false,
            sensitive: false,
            outside: Press::default(),
            open: false,
            field: TextField::new(placeholder),
            field_rect: Rect::default(),
            panel_top: 0,
            keyboard,
            cancel: Button::control("Cancel", ButtonKind::Secondary),
            save: Button::control("Save", ButtonKind::Primary),
        };
        this.place(t);
        this
    }

    pub(super) fn sensitive(mut self) -> Self {
        self.sensitive = true;
        self.field = self.field.sensitive();
        self
    }

    /// For a number: the keyboard opens on its digits.
    pub(super) fn numbers(mut self) -> Self {
        self.numbers = true;
        self
    }

    /// The field and buttons, above the keyboard.
    fn place(&mut self, t: &Theme) {
        // Keep the header clear even on a short landscape viewport.
        self.panel_top = self.keyboard.rect().y - t.px(162.);
        let column = super::shell::form_column(self.screen.inset_xy(t.margin, 0), t);
        self.field_rect = Rect::new(column.x, self.panel_top + t.px(52.), column.w, t.target);
        let actions = Rect { y: self.field_rect.bottom() + t.px(10.), ..self.field_rect };
        self.cancel.place(actions.column(2, t.px(10.), 0), t);
        self.save.place(actions.column(2, t.px(10.), 1), t);
    }

    pub(super) fn heading_rect(&self) -> Rect {
        Rect { y: self.panel_top, h: self.field_rect.y - self.panel_top, ..self.field_rect }
    }

    /// Opens with `value` typed, holding at most `limit` characters.
    pub(super) fn open(&mut self, t: &Theme, value: &str, limit: usize) {
        self.open = true;
        self.outside = Press::default();
        self.field = TextField::new(self.placeholder);
        if self.sensitive {
            self.field = std::mem::take(&mut self.field).sensitive();
        }
        self.field.limit = Some(limit);
        self.field.focused = true;
        self.field.place(self.field_rect);
        self.field.edit(&TextInput::Insert(value.into()));
        self.keyboard.set_symbols(self.numbers);
        self.keyboard.place(self.screen, &super::shell::theme(t, self.screen));
        self.keyboard.visible = true;
        self.save.enabled = true;
    }

    pub(super) fn close(&mut self) {
        self.open = false;
        self.field.focused = false;
        self.keyboard.visible = false;
        if self.sensitive {
            self.field.set_value("");
        }
    }

    pub(super) fn draw(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let kb = self.keyboard.rect();
        let top = self.panel_top;
        let panel = Rect::new(self.screen.x, top, self.screen.w, kb.y - top);
        cx.fill(panel, PAPER);
        cx.hline(panel.y, panel.x, panel.right(), t.border, INK);
        let heading = if self.field_rect.w < self.screen.w - 2 * t.margin { t.section } else { t.heading };
        cx.line(self.heading, heading, self.heading_rect(), HAlign::Left);
        self.field.draw(cx);
        self.cancel.draw(cx);
        self.save.draw(cx);
        self.keyboard.draw(cx);
    }

    pub(super) fn on_gesture(&mut self, g: &Gesture, t: &Theme) -> Option<PanelEvent> {
        if self.sensitive {
            let top = self.panel_top.max(self.screen.y);
            let outside = Rect::new(self.screen.x, self.screen.y, self.screen.w, top - self.screen.y);
            if self.outside.on_gesture(g, outside) == Some(PressEvent::Tap) {
                return Some(PanelEvent::Cancel);
            }
        }
        // Only touches on the keys: Cancel and Save are outside it.
        if let Some(input) = self.keyboard.on_gesture_inside(g, t) {
            return input.map(PanelEvent::Input);
        }
        if self.field.on_gesture(g) {
            None
        } else if self.cancel.on_gesture(g) {
            Some(PanelEvent::Cancel)
        } else if self.save.on_gesture(g) {
            Some(PanelEvent::Save)
        } else {
            None
        }
    }

    /// The panel's touch targets and keyboard, for `screens/fit_tests.rs`.
    #[cfg(test)]
    pub(super) fn fit_parts(&self, name: &'static str) -> crate::ui::fit::Parts {
        let targets = [self.field_rect, self.cancel.hit_rect(), self.save.hit_rect()];
        crate::ui::fit::Parts::new(name, self.screen, targets).reference(16., 16., 44.).keyboard(self.keyboard.rect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;

    #[test]
    fn panel_owns_confirmation_through_symbols_and_language_changes() {
        for (w, h, dpi) in crate::ui::fit::touch_screens() {
            let screen = Rect::new(0, 0, w, h);
            let t = super::super::shell::theme(&Theme::for_dpi(dpi), screen);
            for numbers in [false, true] {
                let mut panel = InputPanel::new(&t, screen, &KeyboardLayout::ALL, "Value", "Value");
                panel.numbers = numbers;
                panel.open(&t, "", 16);
                let kb = panel.keyboard.rect();
                assert_eq!(panel.field_rect.w, (screen.w - 2 * t.margin).min(t.mm(140.)));
                assert!((panel.field_rect.center().x - screen.center().x).abs() <= 1);
                assert!(panel.panel_top >= t.top_bar - 1);
                let save = panel.save.hit_rect();
                let cancel = panel.cancel.hit_rect();
                assert!(save.bottom() < kb.y && save.intersect(&cancel).is_none());
                assert!(save.h.min(cancel.h) >= (7. * t.dpi / 25.4).ceil() as i32);
                let mut tap = |p| {
                    assert!(panel.on_gesture(&Gesture::Down(p), &t).is_none());
                    panel.on_gesture(&Gesture::Tap(p), &t)
                };
                let at = |x| Point::new(t.px(x), kb.bottom() - t.px(20.));
                for p in [at(25.), at(if w > h { 95. } else { 75. })] {
                    assert!(tap(p).is_none());
                }
                assert!(matches!(
                    tap(Point::new(kb.right() - t.px(20.), kb.bottom() - t.px(20.))),
                    Some(PanelEvent::Input(TextInput::Right))
                ));
                assert!(matches!(tap(cancel.center()), Some(PanelEvent::Cancel)));
                assert!(matches!(tap(save.center()), Some(PanelEvent::Save)));
            }
        }
    }
}
