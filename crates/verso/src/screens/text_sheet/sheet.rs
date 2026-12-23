//! The open Text sheet: tabs, touches, held steppers and drawing.

use super::*;

impl TextSheet {
    #[allow(clippy::too_many_arguments)]
    pub fn production(
        base: &Theme,
        screen: Rect,
        typography: &Typography,
        fonts: &[FontFace],
        publisher: bool,
        language: &str,
        more: Option<MoreFonts>,
        layouts: Vec<crate::ui::widgets::KeyboardLayout>,
    ) -> Self {
        let mut sheet = Self::new(base, screen, typography);
        let mut reader = Box::new(reader::ReaderText::new(base, screen, typography, fonts, publisher, language, more));
        reader.layouts = layouts;
        sheet.reader = Some(reader);
        sheet
    }
    pub fn reader_state(&self) -> Option<ReaderResume> {
        self.reader.as_ref().map(|r| r.state())
    }
    pub fn restore_reader(&mut self, state: &ReaderResume, t: &Typography) {
        if let Some(r) = &mut self.reader {
            r.restore(state, t);
        }
    }
    pub fn draw_status(&self, cx: &mut DrawCx, message: &str) -> bool {
        self.reader.as_ref().is_some_and(|r| r.draw_status(cx, message))
    }
    pub fn input(&mut self, input: &crate::platform::TextInput) -> (bool, Option<TextEvent>) {
        self.reader.as_mut().map_or((false, None), |r| r.input(input))
    }
    pub fn on_key(&mut self, key: crate::platform::KeyAction) -> bool {
        self.reader.as_mut().is_some_and(|r| r.on_key(key))
    }

    /// Top edge of the active tab's panel, so an enclosing screen knows the
    /// space above it.
    pub fn top(&self) -> i32 {
        self.reader.as_ref().map_or_else(|| self.sheets[self.tab].rect().y, |r| r.top())
    }

    /// Brings the controls in line with `typography` (e.g. after a background
    /// settings change or failed save).
    pub fn sync(&mut self, typography: &Typography) {
        if let Some(r) = &mut self.reader {
            r.sync(typography);
            return;
        }
        for (_, n) in &mut self.numbers {
            n.sync(typography);
        }
        self.hyphenate.toggle.on = typography.hyphenate;
        self.book_styles.toggle.on = typography.book_styles;
        self.book_margins.toggle.on = typography.book_margins;
        self.alignment.selected = Alignment::ALL.iter().position(|&a| a == typography.alignment).unwrap_or(0);
        let choice = (typography.paragraphs, typography.spaced_indent && typography.paragraphs == Paragraphs::Spaced);
        self.paragraphs.selected = PARAGRAPHS.iter().position(|&(_, p, indent)| (p, indent) == choice).unwrap_or(0);
    }

    pub(super) fn set_tab(&mut self, tab: usize) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        self.tabs.selected = tab;
        self.tabs.place(self.tabs_rects[tab]);
        self.close.place(self.close_rects[tab]);
        self.font_press = Press::default();
        self.hyphenate.press = Press::default();
        self.book_styles.press = Press::default();
        self.book_margins.press = Press::default();
        let cancel = Gesture::Cancel(Point::default());
        for (_, n) in &mut self.numbers {
            n.stepper.on_gesture(&cancel);
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        if let Some(r) = &self.reader {
            return r.deadline();
        }
        self.numbers.iter().filter(|(tab, _)| *tab == self.tab).filter_map(|(_, n)| n.stepper.deadline()).min()
    }

    pub fn on_tick(&mut self, now: Instant, t: &mut Typography) -> bool {
        if let Some(r) = &mut self.reader {
            return r.on_tick(now, t);
        }
        let mut stepped = false;
        for (tab, n) in &mut self.numbers {
            if *tab == self.tab
                && let Some(step) = n.stepper.on_tick(now)
            {
                n.step(step, t);
                stepped = true;
            }
        }
        stepped
    }

    #[allow(clippy::type_complexity)]
    pub fn visual_state(
        &self,
    ) -> (
        usize,
        bool,
        bool,
        Vec<Option<Step>>,
        Option<(u64, bool, Option<Step>, crate::ui::widgets::pager::universal::VisualState)>,
    ) {
        (
            self.tab,
            self.close.is_pressed(),
            self.font_press.is_down(),
            self.numbers.iter().map(|(_, n)| n.stepper.pressed()).collect(),
            self.reader.as_ref().map(|r| r.visual_state()),
        )
    }

    #[cfg(feature = "desktop")]
    pub fn capture_pagination(&self) -> Option<serde_json::Value> {
        self.reader.as_ref().map(|r| r.capture_pagination())
    }
    pub fn set_pagination_swipe(&mut self, mode: crate::store::PaginationSwipe) {
        if let Some(reader) = &mut self.reader {
            reader.pagination_swipe = mode;
        }
    }
    pub fn on_gesture(&mut self, g: &Gesture, t: &mut Typography) -> Option<TextEvent> {
        if let Some(r) = &mut self.reader {
            return r.on_gesture(g, t);
        }
        if !self.embedded && (self.sheets[self.tab].on_gesture(g) || self.close.on_gesture(g)) {
            return Some(TextEvent::Close);
        }
        if let Gesture::Swipe { dir, from, .. } = *g
            && self.sheets[self.tab].rect().contains(from)
        {
            match dir {
                Direction::Left if self.tab == TAB_TEXT => {
                    self.set_tab(TAB_FORMAT);
                    return None;
                }
                Direction::Right if self.tab == TAB_FORMAT => {
                    self.set_tab(TAB_TEXT);
                    return None;
                }
                _ => {}
            }
        }
        if let Some(tab) = self.tabs.on_gesture(g) {
            self.set_tab(tab);
            return None;
        }
        let tab = self.tab;
        if tab == TAB_TEXT
            && matches!(self.font_press.on_gesture(g, self.font_rect), Some(PressEvent::Tap | PressEvent::LongPressEnd))
        {
            return Some(TextEvent::Fonts);
        }
        let before = t.clone();
        for (p, n) in &mut self.numbers {
            if *p == tab
                && let Some(step) = n.stepper.on_gesture(g)
            {
                n.step(step, t);
            }
        }
        if tab == TAB_TEXT {
            if let Some(on) = self.hyphenate.on_gesture(g) {
                t.hyphenate = on;
            }
            if let Some(on) = self.book_styles.on_gesture(g) {
                t.book_styles = on;
            }
        } else {
            if let Some(i) = self.alignment.on_gesture(g) {
                if i == 0 {
                    t.use_book_alignment(true);
                } else {
                    t.set_custom_alignment(Alignment::ALL[i]);
                }
            }
            if let Some(i) = self.paragraphs.on_gesture(g) {
                if i == 0 {
                    t.use_book_paragraphs(true);
                } else {
                    t.set_custom_paragraphs(crate::document::ParagraphChoices {
                        indent: i == 1 || i == 3,
                        spaced: i >= 2,
                    });
                }
            }
            if let Some(on) = self.book_margins.on_gesture(g) {
                t.book_margins = on;
            }
        }
        (before != *t).then_some(TextEvent::Changed)
    }

    fn draw_font(&self, cx: &mut DrawCx, font_name: &str) {
        let t = cx.theme;
        let r = self.font_rect;
        let radius = r.h as f32 / 2.0;
        let pressed = self.font_press.is_down();
        let (fg, chev_fg) = if pressed {
            cx.canvas.fill_rounded_rect(r, radius, INK_FILL);
            cx.hint(r, RefreshMode::Fast);
            (PAPER, PAPER)
        } else {
            cx.canvas.fill_rounded_rect(r, radius, PAPER);
            cx.canvas.stroke_rounded_rect(r, radius, t.border as f32, INK);
            (INK, INK2)
        };
        let pad_l = t.mm(if self.wide { 3.0 } else { 3.4 });
        let pad_r = t.mm(if self.wide { 2.4 } else { 2.8 });
        let icon_gap = t.mm(1.2);
        let chev = Rect::new(r.right() - pad_r - t.icon_small, r.y, t.icon_small, r.h);
        cx.icon(Icon::ChevronRight, chev, t.icon_small, chev_fg);
        if self.wide {
            let val_rect = Rect::new(r.x + pad_l, r.y, (chev.x - icon_gap - (r.x + pad_l)).max(0), r.h);
            cx.line(font_name, t.button.gray(fg), val_rect, HAlign::Left);
        } else {
            let label_w = cx.text.width("Font", t.body).ceil() as i32;
            let label_rect = Rect::new(r.x + pad_l, r.y, label_w + 2, r.h);
            cx.line("Font", t.body.gray(fg), label_rect, HAlign::Left);
            let val_x = label_rect.right() + t.mm(2.0);
            let val_rect = Rect::new(val_x, r.y, (chev.x - icon_gap - val_x).max(0), r.h);
            cx.line(font_name, t.button.gray(fg), val_rect, HAlign::Right);
        }
    }

    pub fn draw(&mut self, cx: &mut DrawCx, t: &Typography) {
        if let Some(r) = &mut self.reader {
            r.draw(cx, t);
            return;
        }
        let tab = self.tab;
        self.sheets[tab].draw(cx);
        self.tabs.draw(cx);
        if !self.embedded {
            self.close.draw(cx);
        }
        let theme = cx.theme;
        for (_, r, label) in self.captions.iter().filter(|c| c.0 == tab) {
            cx.line(label, theme.section, *r, HAlign::Left);
        }
        for (_, r, label) in self.inline_labels.iter().filter(|l| l.0 == tab) {
            cx.line(label, theme.body, *r, HAlign::Left);
        }
        if tab == TAB_TEXT {
            self.draw_font(cx, &t.font);
        }
        for (_, n) in self.numbers.iter().filter(|(p, _)| *p == tab) {
            n.stepper.draw(cx);
        }
        if tab == TAB_TEXT {
            cx.fill(self.toggle_divider, LINE);
            self.hyphenate.draw(cx);
            self.book_styles.draw(cx);
        } else {
            self.alignment.draw(cx);
            self.paragraphs.draw(cx);
            cx.fill(self.margins_divider, LINE);
            self.book_margins.draw(cx);
        }
    }

    #[cfg(test)]
    pub(crate) fn selector_rect(&self, label: &str) -> Rect {
        self.reader.as_ref().expect("production Text").selector_rect(label)
    }
    #[cfg(test)]
    pub(crate) fn picker_open(&self) -> bool {
        self.reader.as_ref().is_some_and(|r| r.picker_open())
    }
    #[cfg(test)]
    pub(crate) fn font_row(&self, k: usize) -> Rect {
        self.reader.as_ref().expect("production Text").font_row(k)
    }
    pub(crate) fn sheet_rect(&self) -> Rect {
        if let Some(r) = &self.reader {
            return r.shell_rect();
        }
        self.sheets[self.tab].rect()
    }

    #[cfg(test)]
    pub(crate) fn active_tab(&self) -> usize {
        self.tab
    }

    #[cfg(test)]
    pub(crate) fn tab_rect(&self, tab: usize) -> Rect {
        self.tabs.rect().columns(2, 0)[tab]
    }

    #[cfg(test)]
    pub(crate) fn close_rect(&self) -> Rect {
        if let Some(r) = &self.reader {
            return r.outside_rect();
        }
        self.close.rect()
    }

    #[cfg(test)]
    pub(crate) fn font_rect(&self) -> Rect {
        if let Some(r) = &self.reader {
            return r.font_rect();
        }
        self.font_rect
    }

    #[cfg(test)]
    pub(crate) fn stepper_parts(&self, label: &str) -> (Rect, Rect, Rect) {
        if let Some(r) = &self.reader {
            return r.stepper_parts();
        }
        self.numbers
            .iter()
            .find(|(_, n)| n.label == label)
            .unwrap_or_else(|| panic!("unknown stepper {label:?}"))
            .1
            .stepper
            .parts()
    }

    #[cfg(test)]
    pub(crate) fn toggle_rect(&self, label: &str) -> Rect {
        match label {
            "Hyphenation" => self.hyphenate.cell,
            "Book styles" => self.book_styles.cell,
            "Book margins" => self.book_margins.cell,
            _ => panic!("unknown toggle {label:?}"),
        }
    }

    #[cfg(test)]
    pub(crate) fn segmented_rect(&self, label: &str) -> Rect {
        match label {
            "Alignment" => self.alignment.rect(),
            "Paragraphs" => self.paragraphs.rect(),
            _ => panic!("unknown segmented {label:?}"),
        }
    }
}
