//! The bar shown while a selection is extended across pages.

use super::*;

impl ExtendBar {
    /// The bar's strip at the bottom of the screen.
    pub(in crate::screens::reader) fn strip(t: &Theme, screen: Rect) -> Rect {
        let t = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        Rect::new(screen.x, screen.bottom() - t.px(56.), screen.w, t.px(56.))
    }
    pub fn new(t: &Theme, screen: Rect) -> Self {
        let rect = Self::strip(t, screen);
        let t = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let counter = Rect::new(rect.center().x - t.px(38.), rect.y, t.px(76.), rect.h);
        let slots = [
            Rect::new(counter.x - t.px(44.), rect.y + t.px(6.), t.px(44.), t.px(44.)),
            Rect::new(counter.right(), rect.y + t.px(6.), t.px(44.), t.px(44.)),
            Rect::new(rect.right() - t.px(92.), rect.y + t.px(8.), t.px(76.), t.px(40.)),
            Rect::new(t.px(4.), rect.y + t.px(6.), t.px(72.), t.px(44.)),
        ];
        let buttons = ["", "", "Done", "Cancel"]
            .into_iter()
            .enumerate()
            .map(|(i, label)| {
                let mut b = Button::control(label, if i == 2 { ButtonKind::Primary } else { ButtonKind::Text });
                b.icon = match i {
                    0 => Some(Icon::PaginationPrevious),
                    1 => Some(Icon::PaginationNext),
                    _ => None,
                };
                b.place_with_hit(slots[i], slots[i].center_box(slots[i].w, t.px(44.)));
                b
            })
            .collect();
        Self { buttons, rect, owns: false, origin: None, counter }
    }
    #[cfg(test)]
    pub fn button_rect(&self, i: usize) -> Rect {
        self.buttons[i].rect()
    }

    pub fn draw(&mut self, cx: &mut DrawCx, page: usize, pages: usize, busy: bool) {
        cx.fill(self.rect, PAPER);
        let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(cx.canvas.bounds()));
        self.origin.get_or_insert(page);
        cx.fill(Rect::new(self.rect.x, self.rect.y, self.rect.w, t.hairline), crate::ui::theme::DIVIDER);
        cx.line(
            &format!("{} / {}", page + 1, pages),
            t.text(crate::ui::theme::TypeRole::Value).size(t.px_f32(12.)),
            Rect { h: self.counter.h / 2, ..self.counter },
            HAlign::Center,
        );
        cx.line(
            &format!("from p. {}", self.origin.unwrap_or(page) + 1),
            t.text(crate::ui::theme::TypeRole::Metadata).size(t.px_f32(10.5)),
            Rect::new(self.counter.x, self.counter.y + self.counter.h / 2, self.counter.w, self.counter.h / 2),
            HAlign::Center,
        );
        self.buttons[0].enabled = page > 0 && !busy;
        self.buttons[1].enabled = page + 1 < pages && !busy;
        // Done waits for the passage's text, which the passage bar acts on.
        self.buttons[2].enabled = !busy;
        for b in &self.buttons {
            b.draw(cx);
        }
    }
    /// Returns whether the bar owns this touch. Ownership is decided by where
    /// the touch starts, so a drag that began on a selection handle (which
    /// takes priority over the buttons under it) is never swallowed on its way
    /// through the strip, and a touch that began on the bar never reaches the
    /// selection.
    pub fn gesture(&mut self, g: &Gesture, on_handle: bool) -> (bool, Option<usize>) {
        if let Gesture::Down(p) = *g {
            self.owns = self.rect.contains(p) && !on_handle;
        }
        if !self.owns {
            return (false, None);
        }
        if g.ends_touch() {
            self.owns = false;
        }
        let e = self.buttons.iter_mut().position(|b| b.on_gesture(g));
        (true, e)
    }
}
