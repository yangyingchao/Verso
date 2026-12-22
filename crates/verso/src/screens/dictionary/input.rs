//! Touches, keys and typing: `on_gesture` (through `gesture` and
//! `word_gesture`), `on_key`, `on_text_input`, and their helpers
//! `start_editing` and `manage_event`.
use super::*;

impl Lookup {
    pub fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        let (handled, error) = if let Some((_, c)) = &mut self.chooser {
            let result = c.navigation.text(input, &mut c.pager, cx.now);
            c.sync_page();
            result
        } else if let Some(p) = &mut self.picker {
            let result = p.navigation.text(input, &mut p.pager, cx.now);
            p.list.page = p.pager.page;
            result
        } else {
            self.navigation.text(input, &mut self.pager, cx.now)
        };
        if handled {
            if let Some(error) = error {
                cx.contextual_toast(error, None);
            }
            cx.redraw();
            return true;
        }
        if !self.field.focused {
            return false;
        }
        match input {
            TextInput::Submit => {
                let length = self.field.value().chars().count();
                let limit = match self.tabs.current() {
                    Tab::Dictionary => None,
                    Tab::Wikipedia => Some(crate::online::QUERY_LIMIT),
                    Tab::Translate => Some(crate::online::translate::TEXT_LIMIT),
                };
                self.editor_error = if self.field.value().trim().is_empty() {
                    Some("Enter a query.".into())
                } else {
                    limit.filter(|n| length > *n).map(|n| format!("Enter up to {n} characters."))
                };
                if self.editor_error.is_none() {
                    self.submit(false);
                }
            }
            TextInput::Dismiss => self.stop_typing(),
            _ => {
                self.editor_error = None;
                self.field.edit_multiline(input);
            }
        }
        self.place(cx.theme);
        cx.redraw();
        true
    }
    pub(super) fn start_editing(&mut self) {
        self.navigation.cancel();
        self.editor_error = None;
        self.word_press = None;
        self.field.set_value(&self.query);
        self.field.focused = true;
        self.keyboard.visible = true;
    }
    fn manage_event(&mut self) -> LookupEvent {
        let sets = self.picker.as_ref().is_some_and(|p| p.sets);
        self.picker = None;
        self.returning = true;
        if !self.complete {
            self.worker.cancel();
        }
        LookupEvent::Manage((self.set_known && !sets).then(|| self.active_set.clone()))
    }
    /// Pages what a swipe on the card would: a chooser's or the picker's
    /// list, else the card's pages; not while typing.
    pub fn on_key(&mut self, key: crate::platform::KeyAction, t: &Theme) -> bool {
        if self.keyboard.visible || self.navigation.editing() {
            return false;
        }
        self.place(t);
        let moved = if let Some((_, chooser)) = &mut self.chooser {
            chooser.on_key(key)
        } else if let Some(picker) = &mut self.picker {
            picker.on_key(key)
        } else if let Some(page) = self.pager.on_key(key) {
            if let Some(list) = &mut self.list {
                list.page = page;
            }
            true
        } else {
            false
        };
        self.place(t);
        moved
    }
    /// All gestures are consumed by the reader while this overlay is open.
    pub fn on_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Option<LookupEvent> {
        let was_outside = !self.keyboard.visible && !self.sheet.rect().contains(g.pos());
        self.place(cx.theme);
        let event = self.gesture(g, cx);
        // Closing the picker or the keyboard, or expanding, moves the rows.
        self.place(cx.theme);
        if event.is_some() || !(was_outside && matches!(g, Gesture::Down(_) | Gesture::Move(_) | Gesture::LongPress(_)))
        {
            cx.redraw();
        }
        event
    }
    fn gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Option<LookupEvent> {
        let theme = self.reference_theme(cx.theme);
        let t = &theme;
        if self.keyboard.visible {
            if let Some(input) = self.keyboard.on_gesture_inside(g, t) {
                if let Some(input) = input {
                    self.on_text_input(&input, cx);
                }
                return None;
            }
            // Beside the keyboard: ×, Look up and the field; anything else
            // puts the keyboard away.
            if self.close.on_gesture(g) {
                return Some(LookupEvent::Close);
            }
            if self.back.on_gesture(g) {
                self.on_text_input(&TextInput::Dismiss, cx);
                return None;
            }
            if self.search.on_gesture(g) {
                self.on_text_input(&TextInput::Submit, cx);
                return None;
            }
            self.field.on_gesture(g);
            if matches!(g,Gesture::Tap(p) if !self.editor_bounds(t).contains(*p)) {
                self.on_text_input(&TextInput::Dismiss, cx);
            }
            return None;
        }
        // The style picker keeps every touch until a choice or one outside.
        if let Some(picker) = &mut self.style_picker {
            let picked = picker.on_gesture(g)?;
            self.style_picker = None;
            return match picked {
                Picked::Mark(mark) => Some(LookupEvent::HighlightAs(mark)),
                Picked::Close => None,
            };
        }
        if let Some(p) = &mut self.picker
            && p.navigation.active()
            && p.navigation.gesture(g, &mut p.pager, Rect::default(), self.screen, self.pagination_swipe, cx)
        {
            p.list.page = p.pager.page;
            return None;
        }
        if let Some((_, c)) = &mut self.chooser
            && c.navigation.active()
            && c.navigation.gesture(g, &mut c.pager, Rect::default(), self.screen, self.pagination_swipe, cx)
        {
            c.sync_page();
            return None;
        }
        if self.navigation.active()
            && !self.picking()
            && self.navigation.gesture(g, &mut self.pager, Rect::default(), self.screen, self.pagination_swipe, cx)
        {
            return None;
        }
        if self.close.on_gesture(g) {
            self.navigation.cancel();
            return Some(LookupEvent::Close);
        }
        if self.sheet.on_gesture(g) || self.back.on_gesture(g) {
            self.navigation.cancel();
            if let Some(p) = &mut self.picker {
                if p.sets {
                    p.return_to_matches();
                    self.refresh_picker(t);
                } else {
                    self.picker = None;
                }
                return None;
            }
            if self.chooser.take().is_some() {
                return None;
            }
            if self.on_wikipedia() {
                self.tabs.save_wikipedia_page(self.pager.page);
                if self.tabs.back_wikipedia_view() {
                    self.reset_online_layout();
                    self.restore_page = Some(self.tabs.wikipedia().page());
                    return None;
                }
            }
            if !self.history.is_empty() {
                self.go_back();
                return None;
            }
            return Some(LookupEvent::Close);
        }
        if self.expand.on_gesture(g) {
            if self.on_wikipedia() {
                // Only for now: its size isn't the card's.
                self.restore_page = Some(self.restore_page.unwrap_or(self.pager.page));
                self.folded = !self.folded;
                return None;
            }
            // The resized card lays out again as far as this page.
            self.restore_page = Some(self.restore_page.unwrap_or(self.pager.page));
            self.expanded = !self.expanded;
            return Some(LookupEvent::Resized(self.expanded));
        }
        if let Some(tab) = self.tabs.on_gesture(g) {
            self.show_tab(tab);
            return None;
        }
        if let Some((_, chooser)) = &mut self.chooser {
            let chosen = chooser.on_gesture(g, self.pagination_swipe, cx)?;
            let (choosing, _) = self.chooser.take()?;
            return match chosen {
                Chosen::Back => None,
                Chosen::Row(row) => self.chosen(choosing, row),
            };
        }
        if let Some(p) = &mut self.picker {
            match p.on_gesture(g, self.pagination_swipe, cx)? {
                PickerEvent::Manage => return Some(self.manage_event()),
                PickerEvent::Close => self.picker = None,
                PickerEvent::Rows => self.refresh_picker(t),
                PickerEvent::Set(index) => {
                    let id = self.sets[index].id.clone();
                    self.selection.book_set = Some(id.clone());
                    for visit in &mut self.history {
                        visit.snapshot = None;
                    }
                    self.picker = None;
                    let selected = self.selected.clone();
                    self.repeat(false);
                    if let Some(dictionary) = selected {
                        self.worker.open(&dictionary);
                        self.selected = Some(dictionary);
                    }
                    return Some(LookupEvent::Set(id));
                }
                PickerEvent::Match(index) => {
                    self.choose(index);
                    self.picker = None;
                }
            }
            return None;
        }
        let tapped = |press: &mut Press, area: Rect| {
            matches!(press.on_gesture(g, area), Some(PressEvent::Tap | PressEvent::LongPressEnd))
        };
        if tapped(&mut self.heading_press, self.heading) {
            self.start_editing();
            return None;
        }
        if self.on_dictionary() && self.switcher.on_gesture(g) {
            self.open_picker(t);
            return None;
        }
        if self.other_matches.on_gesture(g) {
            self.choose_match();
            return None;
        }
        if self.edition.on_gesture(g) {
            self.choose_edition();
            return None;
        }
        if self.source.on_gesture(g) {
            self.choose_source();
            return None;
        }
        if self.target.on_gesture(g) || self.another_language.on_gesture(g) {
            self.choose_target();
            return None;
        }
        if self.service.on_gesture(g) {
            self.choose_provider();
            return None;
        }
        if self.retry.on_gesture(g) {
            if self.on_dictionary() {
                self.repeat(true);
            } else {
                self.tabs.retry();
                self.show_new_reply();
            }
            return None;
        }
        if self.download.on_gesture(g) {
            if self.state == State::Missing {
                self.returning = true;
                return Some(LookupEvent::GetDictionaries);
            }
            if let Some(module) = &self.forms_offer {
                return Some(LookupEvent::Install(module.clone()));
            }
        }
        if self.manage.on_gesture(g) {
            return Some(self.manage_event());
        }
        if self.edit_row() && self.field.on_gesture(g) {
            self.start_editing();
            return None;
        }
        if self.search.on_gesture(g) {
            self.submit(false);
            return None;
        }
        if self.on_dictionary() {
            if self.previous.on_gesture(g) {
                self.cycle(-1);
            }
            if self.next.on_gesture(g) {
                self.cycle(1);
            }
        }
        let [highlight, note, search, extend] = &mut self.actions;
        match highlight.on_gesture_or_hold(g) {
            Some(PressEvent::LongPress) => return Some(LookupEvent::PickStyle),
            Some(_) => return Some(LookupEvent::Highlight),
            None => {}
        }
        if note.on_gesture(g) {
            return Some(LookupEvent::Note);
        }
        if search.on_gesture(g) {
            return Some(LookupEvent::Search(self.shown_query().to_owned()));
        }
        if extend.on_gesture(g) {
            return Some(LookupEvent::Extend);
        }
        if self.on_dictionary() {
            self.word_gesture(g, t);
        }
        let navigated = self.navigation.gesture(g, &mut self.pager, self.body, self.screen, self.pagination_swipe, cx);
        if navigated {
            self.word_press = None;
            if let Some(list) = &mut self.list {
                list.cancel_press();
            }
        }
        if let Some(list) = &mut self.list {
            list.page = self.pager.page;
            if let Some(ListEvent::Tapped(index)) = list.on_gesture(g) {
                if self.tabs.needs_target() {
                    return self.chosen(Choosing::Target(translate::targets(self.tabs.languages())), index);
                }
                self.open_match(index);
            }
        }
        None
    }
    pub fn deadline(&self) -> Option<std::time::Instant> {
        self.picker
            .as_ref()
            .and_then(|p| p.navigation.deadline())
            .or_else(|| self.chooser.as_ref().and_then(|(_, c)| c.navigation.deadline()))
            .or_else(|| self.navigation.deadline())
    }
    pub fn tick(&mut self, now: std::time::Instant) -> bool {
        if let Some(p) = &mut self.picker {
            let moved = p.navigation.tick(&mut p.pager, now);
            p.list.page = p.pager.page;
            return moved;
        }
        if let Some((_, c)) = &mut self.chooser {
            return c.tick(now);
        }
        let moved = self.navigation.tick(&mut self.pager, now);
        if let Some(l) = &mut self.list {
            l.page = self.pager.page;
        }
        moved
    }
    /// Touches on the definition: a tap, or a long press released in
    /// place, looks up the word under the finger, which shows inverted while
    /// it is down. Moving away or swiping (which turns pages) lets go.
    fn word_gesture(&mut self, g: &Gesture, t: &Theme) {
        match *g {
            Gesture::Down(p) => {
                let touchable = self.body.contains(p) && self.pages.is_some() && self.layout_error.is_none();
                self.word_press = touchable.then_some(WordPress { at: p, hit: None, long: false, released: false });
            }
            Gesture::LongPress(_) => {
                if let Some(press) = &mut self.word_press {
                    press.long = true;
                }
            }
            // Before a long press, Move means the finger left the tap slop.
            Gesture::Move(p) => {
                if self.word_press.as_ref().is_some_and(|w| !w.long || w.at.distance(p) > t.mm(3.0) as f32) {
                    self.word_press = None;
                }
            }
            Gesture::Tap(_) | Gesture::End(_) => {
                let Some(mut press) = self.word_press.take() else { return };
                if matches!(g, Gesture::End(_)) && !press.long {
                    return;
                }
                match press.hit {
                    Some(Some(hit)) => self.look_up_word(hit.query, hit.context),
                    Some(None) => {}
                    None => {
                        press.released = true;
                        self.word_press = Some(press);
                    }
                }
            }
            Gesture::Swipe { .. } | Gesture::Cancel(_) => self.word_press = None,
        }
    }
}
