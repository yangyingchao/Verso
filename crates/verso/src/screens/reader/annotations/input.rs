//! Keyboard and editing own contacts before collection paging. Detail content
//! deliberately retains buttons-only navigation pending the owner's decision.
use super::*;
use crate::ui::widget::PressEvent;
use crate::ui::widgets::pager::{collection::Navigation, gesture::Outcome};
impl View {
    pub fn input(&mut self, input: &TextInput) -> (bool, Option<Event>) {
        if self.prompt.is_some() || self.recovery.is_some() {
            return (true, None);
        }
        if matches!(self.mode, Mode::List) && self.universal.editing() {
            if let Some(intent) = self.universal.input(input, &self.navigation) {
                self.intent(intent);
            }
            return (true, None);
        }
        match &self.mode {
            Mode::Import if self.field.focused => {
                match input {
                    TextInput::Submit => {}
                    TextInput::Dismiss => {
                        self.field.focused = false;
                        self.keyboard.visible = false;
                    }
                    _ => {
                        if self.field.edit(input) {
                            self.preview_stage = false;
                            return (true, Some(Event::CancelImport));
                        }
                    }
                }
                (true, None)
            }
            Mode::Note(_) if self.note.focused => {
                match input {
                    TextInput::Dismiss => {
                        self.note.focused = false;
                        self.keyboard.visible = false;
                    }
                    TextInput::Submit => {
                        self.note.edit_multiline(&TextInput::Insert("\n".into()));
                    }
                    _ => {
                        self.note.edit_multiline(input);
                    }
                }
                (true, None)
            }
            _ => (false, None),
        }
    }
    pub fn on_key(&mut self, key: crate::platform::KeyAction) -> bool {
        if self.keyboard.visible || !matches!(self.mode, Mode::List) {
            return false;
        }
        let n = match key {
            crate::platform::KeyAction::PageNext => Navigation::Next,
            crate::platform::KeyAction::PagePrev => Navigation::Previous,
        };
        if let Some(ticket) = self.navigation.navigate(n) {
            self.list_anchor = None;
            self.navigation.accept(ticket);
        }
        true
    }
    pub fn saved(&mut self, t: &Theme) -> bool {
        self.recovery = None;
        if self.editing_note() && self.editor_from_reader {
            return true;
        }
        match self.mode {
            Mode::Note(NoteTarget::New(_)) => true,
            Mode::Note(NoteTarget::Existing(_)) => {
                self.close_note(t);
                false
            }
            Mode::Import => {
                self.mode = Mode::List;
                false
            }
            _ => false,
        }
    }
    pub fn gesture(&mut self, g: &Gesture, state: &State, numbering: PageNumbering<'_>, t: &Theme) -> Option<Event> {
        if let Some(dialog) = &mut self.recovery {
            let choice = dialog.gesture(g);
            if let Some(choice) = choice {
                self.recovery = None;
                let saving_recovery = state.save_error.is_some() && !self.error_shown;
                self.error_shown = choice == 0;
                if saving_recovery {
                    if choice == 1 {
                        self.error_shown = false;
                        return Some(match &self.mode {
                            Mode::Note(target) if !self.note.value().trim().is_empty() => {
                                Event::SaveNote(target.clone(), self.note.value().into())
                            }
                            _ => Event::Retry,
                        });
                    }
                    return None;
                }
                if let Some(prompt) = self.prompt.take() {
                    if choice == 1 {
                        return match prompt {
                            Prompt::Discard(nav) => Some(Event::CancelNote(nav)),
                            Prompt::Remove(i) => Some(Event::Remove(i)),
                            Prompt::Blank(i) | Prompt::DeleteNote(i) => Some(Event::DeleteNote(i)),
                        };
                    }
                } else if choice == 1 {
                    return Some(Event::Retry);
                }
            }
            return None;
        }
        if self.unsaved_hit.is_some_and(|r| r.contains(g.pos())) {
            if matches!(g, Gesture::Tap(_)) {
                self.error_shown = false;
            }
            return None;
        }
        if self.subset && matches!(self.mode, Mode::List) {
            if let Gesture::Down(p) = g {
                self.outside = !self.picker.contains(*p);
            }
            if self.outside {
                return if matches!(g, Gesture::Tap(_)) { Some(Event::Close) } else { None };
            }
        }
        if state.pending {
            self.swipe.cancel();
            return None;
        }
        if let Some(menu) = &mut self.menu {
            let event = menu.on_gesture(g, &self.theme);
            if let Some(event) = event {
                self.menu = None;
                match event {
                    crate::ui::widgets::popup_menu::MenuEvent::Chosen(0) => {
                        self.mode = Mode::Import;
                        self.preview_stage = false;
                        self.keyboard = Keyboard::reference(&self.layouts, None);
                        self.keyboard.place(self.screen, &self.theme);
                    }
                    crate::ui::widgets::popup_menu::MenuEvent::Chosen(1) => {
                        self.mode = Mode::Export;
                        self.detail_pages.clear();
                        return Some(Event::Export);
                    }
                    _ => {}
                }
            }
            return None;
        }
        // The header and explicit actions remain usable above an open keyboard.
        let nav = if self.close.on_gesture(g) {
            Some(HeaderNav::Close)
        } else if self.has_parent() && self.back.on_gesture(g) {
            Some(HeaderNav::Back)
        } else {
            None
        };
        if let Some(nav) = nav {
            return match &self.mode {
                Mode::Note(_) => {
                    if self.note.value() != self.original {
                        self.prompt = Some(Prompt::Discard(nav));
                        None
                    } else {
                        Some(Event::CancelNote(nav))
                    }
                }
                _ if nav == HeaderNav::Close => Some(Event::Close),
                Mode::List => Some(Event::Close),
                Mode::Detail(_) if self.direct => Some(Event::Close),
                Mode::Detail(_) => {
                    self.mode = Mode::List;
                    if self.subset {
                        self.place_picker(&[]);
                    }
                    None
                }
                Mode::Import if self.preview_stage => {
                    self.preview_stage = false;
                    Some(Event::CancelImport)
                }
                Mode::Import | Mode::Export => {
                    self.mode = Mode::List;
                    Some(Event::CancelImport)
                }
            };
        }
        if let Mode::Note(target) = &self.mode
            && self.save_note.on_gesture(g)
        {
            if self.note.value().trim().is_empty() {
                if let NoteTarget::Existing(i) = target {
                    self.prompt = Some(Prompt::Blank(*i));
                }
                return None;
            }
            let target = target.clone();
            self.error_shown = false;
            return Some(Event::SaveNote(target, self.note.value().into()));
        }
        if matches!(self.mode, Mode::Import) && self.primary.on_gesture(g) {
            if self.preview_stage {
                return Some(Event::Confirm);
            }
            self.field.focused = false;
            self.keyboard.visible = false;
            self.preview_path = Some(self.field.value().into());
            self.preview_stage = true;
            return Some(Event::Preview(self.field.value().into()));
        }
        if self.keyboard.visible {
            self.swipe.cancel();
            if let Some(input) = self.keyboard.on_gesture(g, &self.theme) {
                return self.input(&input).1;
            }
            if let Gesture::Tap(p) = g
                && !self.keyboard.rect().contains(*p)
            {
                self.keyboard.visible = false;
                self.note.focused = false;
                self.field.focused = false;
            }
            return None;
        }
        match &self.mode {
            Mode::List => {
                if let Some(intent) = self.universal.on_gesture(g, &self.navigation, self.screen, &self.theme) {
                    self.swipe.cancel();
                    self.row_press = Default::default();
                    self.intent(intent);
                    return None;
                }
                if !self.subset {
                    if self.overflow.on_gesture(g) {
                        self.swipe.cancel();
                        self.row_down = None;
                        self.row_press = Default::default();
                        let mut menu = crate::ui::widgets::PopupMenu::reference(
                            vec![(None, "Import".into()), (None, "Export".into())],
                            self.overflow.rect(),
                            self.screen,
                            &self.theme,
                        );
                        menu.set_enabled(0, self.import.enabled);
                        menu.set_enabled(1, self.export.enabled);
                        self.menu = Some(menu);
                        return None;
                    }
                    if let Gesture::Down(p) = g {
                        self.tab_down = self.tabs.iter().position(|r| r.contains(*p));
                    }
                    if let Gesture::Tap(p) = g
                        && let Some(i) = self.tab_down.take()
                        && self.tabs[i].contains(*p)
                    {
                        self.filter.selected = i;
                        self.list_anchor = None;
                        self.rows.clear();
                        self.refresh(state, numbering, None);
                        self.show_here(state);
                        return None;
                    }
                }
                let owner = self.navigation.gesture_owner(self.list_rect);
                match self.swipe.on_gesture(g, owner, self.pagination_swipe) {
                    Outcome::Navigate(step) => {
                        self.row_press = Default::default();
                        self.row_down = None;
                        self.intent(crate::ui::widgets::pager::universal::Intent::Navigate(step.into()));
                        return None;
                    }
                    Outcome::Consumed => {
                        self.row_press = Default::default();
                        return None;
                    }
                    Outcome::Ignored => {}
                }
                if let Gesture::Down(p) = g {
                    self.row_down = self.rows.iter().find(|(_, r)| r.contains(*p)).map(|(i, _)| *i);
                }
                if let Some(i) = self.row_down
                    && let Some((_, r)) = self.rows.iter().find(|(j, _)| *j == i)
                    && matches!(self.row_press.on_gesture(g, *r), Some(PressEvent::Tap | PressEvent::LongPressEnd))
                {
                    self.row_down = None;
                    self.detail(i);
                }
            }
            &Mode::Detail(i) => {
                self.swipe.cancel();
                self.detail_pagination_gesture(g);
                if self.primary.on_gesture(g) {
                    return Some(Event::Jump(i));
                }
                if self.remove.on_gesture(g) {
                    if state.collection.records.get(i).is_some_and(|a| a.kind == Kind::Highlight || a.note.is_some()) {
                        self.prompt = Some(Prompt::Remove(i));
                    } else {
                        return Some(Event::Remove(i));
                    }
                }
                if self.edit_note.on_gesture(g) {
                    self.edit_note(NoteTarget::Existing(i), state, t);
                }
                if state.collection.records.get(i).is_some_and(|a| a.note.is_some()) && self.delete_note.on_gesture(g) {
                    self.prompt = Some(Prompt::DeleteNote(i));
                }
            }
            Mode::Note(_) => {
                if self.note.on_gesture(g) {
                    self.focus_note(true, t);
                }
            }
            Mode::Import => {
                if !self.preview_stage && self.field.on_gesture(g) {
                    self.field.focused = true;
                    self.keyboard.visible = true;
                }
            }
            Mode::Export => {
                self.detail_pagination_gesture(g);
                if self.primary.on_gesture(g) {
                    if matches!(state.export_result, Some(Err(_))) {
                        return Some(Event::Export);
                    }
                    self.mode = Mode::List;
                }
            }
        }
        None
    }
}
