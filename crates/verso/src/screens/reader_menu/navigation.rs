//! Reader-owned document coordinates, contextual numeric entry and menu-only Return.
//! No collection controller or persisted draft: a changed identity invalidates input.
use super::*;
use crate::page_layout::PageNumbers;
use crate::platform::TextInput;
use crate::ui::theme::{DIVIDER, SECONDARY};
use crate::ui::widgets::{Keyboard, TextField};

const DEBOUNCE: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    pub book: String,
    pub session: u64,
    pub layout: u64,
    pub page_map: u64,
}
/// Transient App/Books rotation snapshot; never save an old numeric draft.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resume {
    pub book: String,
    pub origin: Option<crate::document::Position>,
    pub editing: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub struct VisualState {
    draft: String,
    error: String,
    editing: bool,
    dragging: bool,
    keyboard: Option<(bool, usize, bool, u8, Option<usize>)>,
    presses: [bool; 3],
}
#[derive(Default)]
pub(super) struct Navigation {
    identity: Option<Identity>,
    ready: bool,
    pages: usize,
    pub(super) now: Option<Instant>,
    field: TextField,
    keyboard: Option<Keyboard>,
    keyboard_touch: bool,
    error: String,
    pub slide: Option<(usize, Instant, Identity)>,
    number: Rect,
    number_hit: Rect,
    number_press: Press,
    return_hit: Rect,
    clear_hit: Rect,
    return_press: Press,
    clear_press: Press,
}
impl Navigation {
    pub(super) fn visual_state(&self, dragging: bool) -> VisualState {
        VisualState {
            draft: self.field.value().to_owned(),
            error: self.error.clone(),
            editing: self.keyboard.is_some(),
            dragging,
            keyboard: self.keyboard.as_ref().map(Keyboard::visual_state),
            presses: [self.number_press.is_down(), self.return_press.is_down(), self.clear_press.is_down()],
        }
    }
    pub(super) fn owns_keyboard(&mut self, g: &Gesture) -> bool {
        if matches!(g, Gesture::Down(_)) {
            self.keyboard_touch = self.keyboard.is_some();
        }
        let owned = self.keyboard_touch || self.keyboard.is_some();
        if g.ends_touch() {
            self.keyboard_touch = false;
        }
        owned
    }
    pub(super) fn slide(&mut self, page: usize, now: Option<Instant>) {
        if let (Some(identity), Some(now)) = (&self.identity, now) {
            // A lift at the same value must not restart the inactivity interval.
            if self.slide.as_ref().is_none_or(|(p, _, _)| *p != page) {
                self.slide = Some((page, now + DEBOUNCE, identity.clone()));
            }
        }
    }
}
impl ReaderMenu {
    #[cfg(any(test, feature = "desktop"))]
    pub(super) fn test_navigation_rects(&self) -> [Rect; 3] {
        [self.nav.number_hit, self.nav.return_hit, self.nav.clear_hit]
    }

    pub fn synchronize(&mut self, identity: Identity, pages: usize, ready: bool, now: Instant) {
        let changed = self.nav.identity.as_ref().is_some_and(|old| old != &identity);
        if changed {
            self.nav.slide = None;
            if self.editing() {
                self.nav.field.set_value("");
                self.nav.error = "Layout changed. Enter the page again.".into();
            }
        }
        if !ready {
            self.nav.slide = None;
        }
        self.nav.identity = Some(identity);
        self.nav.pages = pages;
        self.nav.ready = ready && pages > 0;
        self.nav.now = Some(now);
        self.progress.max = pages.saturating_sub(1) as f32;
        self.progress.enabled = self.nav.ready;
    }
    pub fn cancel_slide(&mut self) {
        self.nav.slide = None;
    }
    pub fn deadline(&self) -> Option<Instant> {
        self.nav.slide.as_ref().map(|(_, at, _)| *at)
    }
    pub fn on_tick(&mut self, now: Instant) -> Option<MenuEvent> {
        let due = self.nav.slide.as_ref().is_some_and(|(_, at, _)| now >= *at);
        if !due {
            return None;
        }
        let (page, _, identity) = self.nav.slide.take()?;
        (self.nav.ready && self.nav.identity.as_ref() == Some(&identity) && page < self.nav.pages)
            .then_some(MenuEvent::Page(page))
    }
    pub fn editing(&self) -> bool {
        self.nav.keyboard.is_some()
    }
    pub fn dismiss_editor(&mut self) -> bool {
        let was = self.nav.keyboard.take().is_some();
        self.nav.field.focused = false;
        was
    }
    pub fn restore_editor(&mut self) {
        self.open_editor();
        self.nav.field.set_value("");
        self.nav.error = "Layout changed. Enter the page again.".into();
    }
    fn open_editor(&mut self) {
        let mut keyboard = Keyboard::numeric();
        keyboard.visible = true;
        keyboard.place(self.screen, &self.theme);
        self.nav.keyboard = Some(keyboard);
        self.nav.field = TextField::contextual("");
        self.nav.field.set_value(&(self.progress.value as usize + 1).to_string());
        self.nav.field.focused = true;
        self.nav.error.clear();
        self.nav.slide = None;
    }
    pub fn input(&mut self, input: &TextInput) -> (bool, Option<MenuEvent>) {
        if !self.editing() {
            return (false, None);
        }
        match input {
            TextInput::Dismiss => {
                self.dismiss_editor();
            }
            TextInput::Submit => {
                if !self.nav.ready {
                    self.nav.error = "Updating layout…".into();
                } else if let Some(page) = self.nav.field.integer(1, self.nav.pages as u64) {
                    self.dismiss_editor();
                    self.progress.value = (page - 1) as f32;
                    return (true, Some(MenuEvent::Page(page as usize - 1)));
                } else {
                    self.nav.error = format!("Enter a number from 1 to {}.", self.nav.pages);
                }
            }
            _ => {
                self.nav.field.edit(input);
            }
        }
        (true, None)
    }
    pub(super) fn editor_gesture(&mut self, g: &Gesture) -> Option<MenuEvent> {
        let input = self.nav.keyboard.as_mut().and_then(|k| k.on_gesture(g, &self.theme));
        input.and_then(|i| self.input(&i).1)
    }
    pub(super) fn navigation_hits(&self) -> Vec<Rect> {
        let mut hits = vec![self.nav.number_hit];
        if !self.nav.return_hit.is_empty() {
            hits.extend([self.nav.return_hit, self.nav.clear_hit]);
        }
        hits
    }
    pub(super) fn navigation_gesture(&mut self, g: &Gesture, ready: bool) -> Option<MenuEvent> {
        if self.nav.number_press.on_gesture(g, self.nav.number_hit) == Some(PressEvent::Tap) && ready && self.nav.ready
        {
            self.open_editor();
        }
        if !self.nav.return_hit.is_empty() {
            if self.nav.return_press.on_gesture(g, self.nav.return_hit) == Some(PressEvent::Tap) {
                self.nav.slide = None;
                return Some(MenuEvent::Return);
            }
            if self.nav.clear_press.on_gesture(g, self.nav.clear_hit) == Some(PressEvent::Tap) {
                self.nav.slide = None;
                return Some(MenuEvent::ClearReturn);
            }
        }
        None
    }
    pub(super) fn prepare(&mut self, book: &MenuBook<'_>) {
        let book_mode = book.numbering.mode == PageNumbers::Book;
        if self.book_mode != book_mode && !self.progress.is_dragging() {
            let nav = std::mem::take(&mut self.nav);
            let progress = self.progress.value;
            let mut replacement =
                Self::compose(&self.theme, self.screen, book.page, book.pages, self.kind, self.rtl, book_mode);
            replacement.set_capabilities(self.capabilities[0], self.capabilities[1]);
            replacement.progress.value = progress;
            replacement.nav = nav;
            replacement.bookmark.icon = self.bookmark.icon;
            replacement.bookmark.dimmed = self.bookmark.dimmed;
            *self = replacement;
        }
        self.synchronize(
            book.identity.clone(),
            book.pages,
            book.pages_ready,
            self.nav.now.unwrap_or_else(Instant::now),
        );
    }
    pub(super) fn draw_navigation(&mut self, cx: &mut DrawCx, book: &MenuBook<'_>) {
        let right = self.draw_return(cx, book.return_reference);
        let t = &self.theme;
        let style = t.text(TypeRole::Secondary).size(t.px_f32(12.0)).tabular_numbers();

        if self.book_mode {
            let reference = if book.pages_stale || book.identity.page_map != book.identity.layout {
                "Updating…".into()
            } else if let Some(label) = book.numbering.map.format_page(book.page) {
                format!("Book p. {}", crate::gfx::isolate_bidi(&label))
            } else {
                format!("{} {}", if self.kind == BookKind::Text { "Screen p." } else { "Page" }, book.page + 1)
            };
            cx.line(&reference, style, Rect { y: self.meta.y - t.px(23.0), h: t.px(20.0), ..self.meta }, HAlign::Left);
        }
        let narrow = right - self.meta.x < t.px(86.0);
        let style = style.size(t.px_f32(if narrow {
            10.0
        } else if self.wide {
            11.0
        } else {
            12.0
        }));
        let prefix = match (self.kind, self.book_mode) {
            (BookKind::Text, false) => "",
            (BookKind::Text, true) => "Screen",
            _ => "Page",
        };
        let prefix_w = if prefix.is_empty() { 0 } else { cx.text.width(prefix, style).ceil() as i32 + t.px(4.0) };
        let number = (book.page + 1).to_string();
        let number_style = t.text(TypeRole::Value).size(t.px_f32(if narrow { 10.0 } else { 12.0 })).tabular_numbers();
        let number_w = (cx.text.width(&number, number_style).ceil() as i32 + t.px(if self.wide { 8.0 } else { 10.0 }))
            .max(t.px(20.0));
        let suffix = match book.percent {
            Some(p) if self.wide => format!("/{} {p}%", book.pages),
            Some(p) => format!("/ {} · {p}%", book.pages),
            None => format!("/ {}", book.pages),
        };
        let gap = t.px(if self.wide { 3.0 } else { 5.0 });
        let number_x = self.meta.x + prefix_w.min((right - self.meta.x - number_w).max(0));
        let suffix_x = number_x + number_w + gap;
        // Keep both pieces of progress visible even in the narrow side sheet.
        let stack = suffix_x + cx.text.width(&suffix, style).ceil() as i32 > right;
        let row_y = self.meta.center().y - t.px(if stack { 20.0 } else { 10.0 });
        self.nav.number = Rect::new(number_x, row_y, number_w, t.px(20.0));
        let hit_w = number_w.max(t.px(56.0));
        let hit_x = (self.nav.number.center().x - hit_w / 2).min(right - hit_w).max(self.shell.rect().x);
        self.nav.number_hit = Rect::new(hit_x, self.meta.y, hit_w, self.meta.h);
        if book.pages_stale || !book.pages_ready {
            cx.line("Updating…", style, Rect { w: right - self.meta.x, ..self.meta }, HAlign::Left);
        } else {
            if !prefix.is_empty() {
                cx.line(prefix, style, Rect::new(self.meta.x, row_y, number_x - self.meta.x, t.px(20.0)), HAlign::Left);
            }
            let fg = if self.nav.number_press.is_down() {
                cx.canvas.fill_rounded_rect(self.nav.number, t.px_f32(3.0), INK_FILL);
                cx.hint(self.nav.number, RefreshMode::Fast);
                PAPER
            } else {
                INK
            };
            cx.canvas.stroke_rounded_rect(self.nav.number, t.px_f32(3.0), t.px_f32(1.0), INK);
            cx.line(&number, number_style.gray(fg), self.nav.number, HAlign::Center);
            let (x, y) = if stack { (self.meta.x, self.meta.center().y) } else { (suffix_x, row_y) };
            cx.line(&suffix, style, Rect::new(x, y, (right - x).max(0), t.px(20.0)), HAlign::Left);
        }
        if book.pending {
            let area = Rect::new(
                self.screen.x + t.px(16.0),
                if self.wide { self.screen.bottom() - t.px(40.0) } else { self.shell.rect().y - t.px(32.0) },
                t.px(110.0),
                t.px(24.0),
            );
            cx.fill(area, PAPER);
            cx.line("Opening…", style, area, HAlign::Left);
        }
    }
    // Return the right edge available to the page number and percentage.
    fn draw_return(&mut self, cx: &mut DrawCx, reference: Option<&str>) -> i32 {
        let Some(reference) = reference else {
            self.nav.return_hit = Rect::default();
            self.nav.clear_hit = Rect::default();
            self.nav.return_press = Press::default();
            self.nav.clear_press = Press::default();
            return self.meta.right();
        };
        let t = &self.theme;
        let label = match reference {
            "Return" => std::borrow::Cow::Borrowed(""),
            s if s.starts_with("Page ") => format!("p. {}", &s[5..]).into(),
            s => s.strip_prefix("Book ").or_else(|| s.strip_prefix("Screen ")).unwrap_or(s).into(),
        };
        let mut style = t.text(TypeRole::Value).size(t.px_f32(if self.wide { 11.5 } else { 12.5 })).tabular_numbers();
        let inset = t.px(if self.wide { 25.0 } else { 31.0 });
        let tail = t.px(if self.wide { 32.0 } else { 39.0 });
        // Leave room for the Screen prefix and long page numbers in the side sheet.
        let max_width = self.meta.w - t.px(85.0);
        let mut width = cx.text.width(&label, style).ceil() as i32 + inset + tail;
        if width > max_width {
            style = style.size(t.px_f32(10.0));
            width = cx.text.width(&label, style).ceil() as i32 + inset + tail;
        }
        let width = width.clamp(t.px(74.0), max_width);
        let pill = Rect::new(self.meta.right() - width, self.meta.center().y - t.px(14.0), width, t.px(28.0));
        let divider = self.shell.rect().right() - t.px(44.0);
        self.nav.return_hit = Rect::new(pill.x, self.meta.y, divider - pill.x, self.meta.h);
        self.nav.clear_hit = Rect::new(divider, self.meta.y, t.px(44.0), self.meta.h);
        let pressed = self.nav.return_press.is_down() || self.nav.clear_press.is_down();
        let fg = if pressed {
            cx.canvas.fill_rounded_rect(pill, t.px_f32(14.0), INK_FILL);
            cx.hint(pill, RefreshMode::Fast);
            PAPER
        } else {
            INK
        };
        cx.canvas.stroke_rounded_rect(pill, t.px_f32(14.0), t.px_f32(1.25), INK);
        let icon_w = if label.is_empty() { divider - pill.x } else { inset };
        cx.icon(Icon::PaginationReturn, Rect::new(pill.x, pill.y, icon_w, pill.h), t.px(15.0), fg);
        cx.line(&label, style.gray(fg), Rect::new(pill.x + inset, pill.y, width - inset - tail, pill.h), HAlign::Left);
        cx.fill(Rect::new(divider, pill.center().y - t.px(7.0), t.px(1.0), t.px(14.0)), DIVIDER);
        cx.icon(Icon::Close, Rect::new(divider, pill.y, pill.right() - divider, pill.h), t.px(12.0), fg);
        pill.x - t.px(5.0)
    }
    pub(super) fn draw_editor(&mut self, cx: &mut DrawCx, book: &MenuBook<'_>) {
        let Some(keyboard) = &self.nav.keyboard else { return };
        let t = &self.theme;
        let tray = keyboard.rect();
        let height = t.px(if self.nav.error.is_empty() { 72.0 } else { 96.0 });
        let panel = Rect::new(tray.x, tray.y - height, tray.w, height);
        cx.fill(panel, PAPER);
        cx.fill(Rect { h: t.px(1.0), ..panel }, DIVIDER);
        let label = if self.kind == BookKind::Text { "Go to screen page" } else { "Go to page" };
        cx.line(
            label,
            t.text(TypeRole::Value).size(t.px_f32(12.0)),
            Rect::new(panel.x + t.px(16.0), panel.y + t.px(6.0), panel.w - t.px(32.0), t.px(20.0)),
            HAlign::Left,
        );
        self.nav.field.place(Rect::new(panel.x + t.px(16.0), panel.y + t.px(30.0), t.px(72.0), t.px(30.0)));
        self.nav.field.draw(cx);
        let range = if book.pages_ready { format!("1–{}", book.pages) } else { "Updating layout…".into() };
        cx.line(
            &range,
            t.text(TypeRole::Body).size(t.px_f32(12.0)).gray(SECONDARY),
            Rect::new(panel.x + t.px(98.0), panel.y + t.px(30.0), panel.w - t.px(114.0), t.px(30.0)),
            HAlign::Left,
        );
        cx.line(
            &self.nav.error,
            t.text(TypeRole::Body).size(t.px_f32(11.0)),
            Rect::new(panel.x + t.px(16.0), panel.y + t.px(66.0), panel.w - t.px(32.0), t.px(20.0)),
            HAlign::Left,
        );
        keyboard.draw(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slider_debounces_inactivity_replaces_old_destinations_and_rejects_stale_identity() {
        let t = Theme::for_dpi(300);
        let mut m = ReaderMenu::new(&t, Rect::new(0, 0, 1236, 1648), 3, 100, BookKind::Text, false);
        let identity = Identity { book: "book".into(), session: 1, layout: 4, page_map: 4 };
        let now = Instant::now();
        let p = m.progress.rect().center();
        m.synchronize(identity.clone(), 100, true, now);
        m.on_gesture(&Gesture::Down(p), true);
        assert_eq!(m.on_tick(now + Duration::from_millis(249)), None);
        m.synchronize(identity.clone(), 100, true, now + Duration::from_millis(200));
        let end = crate::geom::Point::new(m.progress.rect().right() - 1, p.y);
        m.on_gesture(&Gesture::Move(end), true);
        assert_eq!(m.on_tick(now + Duration::from_millis(250)), None);
        // A stationary held thumb dispatches without requiring release.
        assert_eq!(m.on_tick(now + Duration::from_millis(450)), Some(MenuEvent::Page(99)));
        m.on_gesture(&Gesture::Tap(end), true);
        m.synchronize(
            Identity { layout: 5, page_map: 4, ..identity.clone() },
            110,
            true,
            now + Duration::from_millis(500),
        );
        assert_eq!(m.on_tick(now + Duration::from_secs(1)), None);
        // Stale Book metadata alone still permits a freshly entered Screen coordinate.
        m.open_editor();
        m.input(&TextInput::Clear);
        m.input(&TextInput::Insert("110".into()));
        assert_eq!(m.input(&TextInput::Submit).1, Some(MenuEvent::Page(109)));
        m.synchronize(identity, 0, false, now + Duration::from_secs(2));
        assert!(!m.progress.enabled);
        assert_eq!(m.on_tick(now + Duration::from_secs(3)), None);
    }
}
