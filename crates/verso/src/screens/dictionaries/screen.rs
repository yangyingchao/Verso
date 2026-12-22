//! Fullscreen dictionary management, shared Universal Pagination and acknowledged edits.
use super::*;

impl Screen for Dictionaries {
    fn settings_layer(&self) -> crate::screens::SettingsLayer {
        if self.pending { crate::screens::SettingsLayer::Blocked } else { crate::screens::SettingsLayer::Page }
    }
    fn notice_context(&self) -> u64 {
        crate::ui::widgets::toast::context((
            format!("{:?}", self.view),
            self.request,
            self.editor.is_some(),
            (self.pager.page, self.pager.pages, self.navigation.notice_context()),
        ))
    }

    fn can_relayout(&self) -> bool {
        !self.pending
            && self.editor.is_none()
            && self.confirm.is_none()
            && self.details.is_none()
            && self.install.is_none()
            && !self.navigation.active()
    }
    fn can_auto_turn(&self) -> bool {
        self.can_relayout()
    }
    fn relayout_state(&self, state: &mut crate::screens::RelayoutState) {
        state.settings.push(crate::screens::settings::SettingsScreen::Dictionaries(self.resume()));
    }
    fn name(&self) -> &'static str {
        "Dictionaries"
    }
    fn notice_area(&self, screen: Rect, _theme: &Theme) -> Rect {
        self.editor.as_ref().map_or(screen, |e| Rect { h: e.input.rect().y - screen.y, ..screen })
    }
    fn draw(&mut self, original: &mut DrawCx) {
        let t = shell::theme(original.theme, self.screen);
        let mut hints = vec![];
        let mut cx = DrawCx::new(original.canvas, original.text, original.icons, &t, &mut hints);
        cx.battery = original.battery;
        self.measure(&t, cx.text);
        self.top.draw(&mut cx);
        if let Some(editor) = &mut self.editor {
            editor.save.enabled = !self.pending;
            editor.cancel.enabled = !self.pending;
            editor.save.label = if self.pending { "Saving…" } else { "Save" }.into();
            editor.input.draw(&mut cx);
            let hint = if matches!(editor.field, Field::Languages(_)) {
                "Language codes, separated by commas: en, ru, fr. Empty clears them. Transfers are reviewed before saving."
            } else if matches!(editor.field, Field::New) {
                "New sets start with every dictionary off. Turn them on in lookup order."
            } else {
                "Choose a name for this dictionary set."
            };
            cx.paragraph(
                if self.warnings.is_empty() {
                    hint
                } else {
                    "Dictionary changes need attention. Tap for full details."
                },
                t.small.gray(INK2),
                editor.hint,
                HAlign::Left,
            );
            editor.cancel.draw(&mut cx);
            editor.save.draw(&mut cx);
            editor.keyboard.draw(&mut cx);
        } else {
            self.draw_rows(&mut cx);
            for (i, button) in self.toolbar.iter().enumerate() {
                if matches!(self.view,View::Set(ref id)if id!=DEFAULT) && i == 1 {
                    let r = button.rect();
                    cx.line("Languages", t.body, Rect { w: t.px(92.), ..r }, HAlign::Left);
                    let value = self.language_summary();
                    cx.paragraph(
                        &value,
                        t.body.gray(INK2),
                        Rect::new(r.x + t.px(96.), r.y + t.px(8.), r.w - t.px(120.), r.h - t.px(16.)),
                        HAlign::Right,
                    );
                    cx.icon(
                        Icon::ChevronRight,
                        Rect::new(r.right() - t.px(16.), r.y, t.px(16.), r.h),
                        t.px(12.),
                        crate::ui::theme::INK,
                    );
                    cx.hline(r.bottom(), r.x, r.right(), t.hairline, crate::ui::theme::RULE);
                } else {
                    button.draw_with_style(&mut cx, t.body.weight(crate::gfx::Weight::SemiBold));
                }
            }
            if matches!(self.view, View::Set(_)) {
                shell::heading(
                    "Lookup order",
                    Rect::new(self.list_rect.x, self.list_rect.y - t.px(28.), self.list_rect.w, t.px(28.)),
                    &mut cx,
                );
            }
            if matches!(self.view, View::WordForms | View::Installed) {
                self.rescan.enabled = !self.pending;
                self.rescan.draw(&mut cx);
                self.folders.draw(&mut cx);
            }
            let note = if self.pending {
                "Checking dictionaries…"
            } else if !self.warnings.is_empty() {
                "Some folders or preferences need attention. Tap for details."
            } else {
                ""
            };
            cx.paragraph(note, t.small.gray(INK2), self.note, HAlign::Left);
            if !self.pending
                && self.warnings.is_empty()
                && self.dictionaries.is_empty()
                && matches!(self.view, View::Set(_) | View::Installed)
            {
                let guidance = "No dictionaries found. Use Folders to choose dictionary locations, or Get dictionaries from Dictionaries to add resources.";
                cx.paragraph(guidance, t.body, self.list_rect, HAlign::Left);
            }
            self.navigation.draw(&self.pager, self.pager.rect(), self.screen, &mut cx);
        }
        if let Some(details) = &mut self.details {
            details.draw(&mut cx);
        }
        if let Some(confirm) = &mut self.confirm {
            confirm.draw(&mut cx);
        }
        if let Some(install) = &mut self.install {
            install.draw(&mut cx);
        }
        for hint in hints {
            original.hint(hint.rect, hint.mode);
        }
    }
    fn on_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) -> Action {
        if let Some(confirm) = &mut self.confirm {
            confirm.key(key, cx);
            return Action::None;
        }
        if let Some(s) = &mut self.install {
            s.key(key, cx);
            return Action::None;
        }
        if self.editor.is_some() {
            return Action::None;
        }
        if let Some(details) = &mut self.details {
            details.on_key(key, cx);
        } else if let Some(page) = self.pager.on_key(key) {
            self.list.page = page;
            cx.redraw();
        }
        Action::None
    }
    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        cx.redraw();
        if let Some(install) = &mut self.install {
            match install.on_gesture(&g, cx, self.store.settings().pagination_swipe) {
                Some(true) => {
                    let job = install.job();
                    self.install = None;
                    return Action::Push(Box::new(UpdateScreen::new(
                        cx.theme,
                        self.screen,
                        self.store.updates(),
                        self.waker.clone(),
                        job,
                        cx,
                    )));
                }
                Some(false) => self.install = None,
                None => {}
            }
            return Action::None;
        }
        if let Some(details) = &mut self.details {
            if details.on_gesture(&g, cx) {
                self.details = None;
            }
            return Action::None;
        }
        if let Some(confirm) = &mut self.confirm {
            match confirm.gesture(&g, cx, self.store.settings().pagination_swipe) {
                Some(true) => {
                    let edit = self.confirm.take().unwrap().into_target();
                    if matches!(edit, Edit::Delete { .. }) {
                        self.view = View::Sets;
                        self.list.page = 0;
                    }
                    if matches!(edit, Edit::Forget { .. }) {
                        self.view =
                            if self.inventory_detail { View::Installed } else { View::Set(self.set_id().into()) };
                        self.inventory_detail = false;
                    }
                    self.awaiting_editor = self.editor.is_some();
                    self.edit(edit);
                    self.layout(cx.theme);
                }
                Some(false) => self.confirm = None,
                None => {}
            }
            return Action::None;
        }
        if let Some(editor) = &mut self.editor {
            if self.pending {
                return Action::None;
            }
            if editor.keyboard.visible
                && let Some(input) = editor.keyboard.on_gesture_inside(&g, &shell::theme(cx.theme, self.screen))
            {
                if let Some(input) = input {
                    self.on_text_input(&input, cx);
                }
                return Action::None;
            }
            let navigation = self.top.on_gesture(&g);
            if matches!(navigation, Some(Action::CloseSettings)) {
                return Action::CloseSettings;
            }
            if editor.cancel.on_gesture(&g) || navigation.is_some() {
                return self.back(cx.theme);
            }
            if !self.warnings.is_empty() && matches!(g, Gesture::Tap(p) if editor.hint.contains(p)) {
                self.details =
                    Some(Details::from_text(cx.theme, self.screen, "Dictionary problems", self.warnings.join("\n\n")));
                return Action::None;
            }
            if editor.save.on_gesture(&g) {
                self.save_editor(cx);
            } else if editor.input.on_gesture(&g) {
                editor.input.focused = true;
                editor.keyboard.visible = true;
            }
            return Action::None;
        }
        if let Some(action) = self.top.on_gesture(&g) {
            return if matches!(action, Action::Pop) { self.back(cx.theme) } else { action };
        }
        if let Gesture::Tap(p) = g
            && self.note.contains(p)
            && !self.warnings.is_empty()
        {
            self.details =
                Some(Details::from_text(cx.theme, self.screen, "Dictionary problems", self.warnings.join("\n\n")));
            return Action::None;
        }
        if self.navigation.gesture(
            &g,
            &mut self.pager,
            self.list_rect,
            self.screen,
            self.store.settings().pagination_swipe,
            cx,
        ) {
            self.list.page = self.pager.page;
            return Action::None;
        }
        if let Some(index) = self.toolbar.iter_mut().position(|b| b.on_gesture(&g)) {
            return self.toolbar(index, cx);
        }
        if matches!(self.view, View::WordForms | View::Installed) {
            if self.folders.on_gesture(&g) {
                self.returning = true;
                return Action::Push(Box::new(DictionaryFolders::new(
                    cx.theme,
                    self.screen,
                    self.store.clone(),
                    self.waker.clone(),
                )));
            }
            if !self.pending && self.rescan.on_gesture(&g) {
                self.catalog(true);
                self.layout(cx.theme);
                return Action::None;
            }
        }
        if self.fit_error {
            return Action::None;
        }
        if matches!(self.view, View::Set(_)) {
            let event = self.entries.iter_mut().find_map(|e| {
                if e.toggle.on_gesture(&g).is_some() {
                    Some(ListEvent::Lead(e.index))
                } else if !self.dictionaries[e.index].disabled() && e.up.on_gesture(&g) {
                    Some(ListEvent::Up(e.index))
                } else if !self.dictionaries[e.index].disabled() && e.down.on_gesture(&g) {
                    Some(ListEvent::Down(e.index))
                } else if e.details.on_gesture(&g) {
                    Some(ListEvent::Tapped(e.index))
                } else {
                    None
                }
            });
            match event {
                Some(ListEvent::Lead(i)) => self.toggle(i, cx),
                Some(ListEvent::Up(i)) => self.shift(i, true, cx),
                Some(ListEvent::Down(i)) => self.shift(i, false, cx),
                Some(ListEvent::Tapped(i)) => self.row(i, cx),
                _ => {}
            }
        } else if let Some(ListEvent::Tapped(i)) = self.list.on_gesture(&g) {
            if matches!(self.view, View::Sets) {
                match self.sets_rows().get(i) {
                    Some(SetsRow::Get) => {
                        self.returning = true;
                        return Action::Push(Box::new(GetDictionaries::new(
                            cx.theme,
                            self.screen,
                            self.store.clone(),
                            self.waker.clone(),
                        )));
                    }
                    Some(SetsRow::Folders) => {
                        self.returning = true;
                        return Action::Push(Box::new(DictionaryFolders::new(
                            cx.theme,
                            self.screen,
                            self.store.clone(),
                            self.waker.clone(),
                        )));
                    }
                    _ => {}
                }
            }
            self.row(i, cx);
        }
        Action::None
    }
    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if let Some(s) = &mut self.install {
            if s.input(input, cx) {
                self.install = None;
            }
            return true;
        }
        if self.details.is_some() {
            if *input == TextInput::Dismiss {
                self.details = None;
                cx.redraw();
            }
            return true;
        }
        if let Some(confirm) = &mut self.confirm {
            if confirm.input(input, cx) {
                self.confirm = None;
            }
            cx.redraw();
            return true;
        }
        if self.pending {
            return true;
        }
        if let Some(editor) = &mut self.editor {
            match input {
                TextInput::Submit => self.save_editor(cx),
                TextInput::Dismiss => {
                    editor.keyboard.visible = false;
                    editor.input.focused = false;
                }
                _ => {
                    editor.input.edit(input);
                }
            }
        } else {
            let (_, message) = self.navigation.text(input, &mut self.pager, cx.now);
            self.list.page = self.pager.page;
            if let Some(message) = message {
                cx.contextual_toast(message, None);
            }
        }
        cx.redraw();
        true
    }
    fn deadline(&self) -> Option<std::time::Instant> {
        [
            self.navigation.deadline(),
            self.confirm.as_ref().and_then(|c| c.deadline()),
            self.install.as_ref().and_then(|s| s.deadline()),
        ]
        .into_iter()
        .flatten()
        .min()
    }
    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if let Some(s) = &mut self.install {
            s.tick(cx);
        }
        if let Some(confirm) = &mut self.confirm {
            confirm.tick(cx);
        }
        if self.navigation.tick(&mut self.pager, cx.now) {
            self.list.page = self.pager.page;
            cx.redraw();
        }
        Action::None
    }
    fn busy(&self) -> bool {
        self.pending
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        let rect = shell::rect_json;
        serde_json::json!({"screen":"Dictionaries","view":match self.view{View::Sets=>"sets",View::Installed=>"installed",View::Set(_)=>"set",View::Languages(_)=>"languages",View::Dictionary(_,_)=>"dictionary",View::WordForms=>"word_forms"},"pending":self.pending,"page":self.pager.page+1,"pages":self.pager.pages,"fit_error":self.fit_error,"rows":self.list.visible().map(|(i,r)|serde_json::json!({"index":i,"label":self.list.rows[i].label,"sub":self.list.rows[i].sub,"rect":rect(r)})).collect::<Vec<_>>(),"entries":self.entries.iter().map(|e|serde_json::json!({"index":e.index,"rect":rect(e.rect),"details":rect(e.details.rect()),"details_available":e.details.enabled,"enabled":e.toggle.on,"name_muted":self.list.rows[e.index].dim,"toggle":rect(e.toggle.hit_rect()),"up":rect(e.up.rect()),"down":rect(e.down.rect())})).collect::<Vec<_>>(),"toolbar":self.toolbar.iter().map(|b|serde_json::json!({"label":b.label,"rect":rect(b.rect()),"hit":rect(b.hit_rect())})).collect::<Vec<_>>(),"confirmation":self.confirm.is_some(),"confirmation_details":self.confirm.as_ref().map(|c|c.capture()),"editor":self.editor.is_some(),"pagination":self.navigation.capture()})
    }
    fn on_background(&mut self, cx: &mut EventCx) {
        if self.returning {
            self.returning = false;
            self.catalog(false);
            self.layout(cx.theme);
        }
        if let Some(reply) = self.worker.receive()
            && reply.id == self.request
        {
            self.pending = false;
            self.sets = reply.sets;
            self.unprepared = reply.unprepared;
            // The worker applied the active set to the found dictionaries;
            // missing ones take their saved place and state.
            self.dictionaries = reply.dictionaries.into_iter().map(Item::Found).collect();
            if let Some(set) = self.sets.iter().find(|s| s.id == reply.active_set) {
                self.dictionaries.extend(reply.missing.into_iter().map(|id| Item::Missing {
                    disabled: set.dictionaries.iter().find(|p| p.id == id).is_none_or(|p| p.disabled),
                    id,
                }));
                self.order_items(&reply.active_set);
            }
            self.sources = reply.sources;
            self.warnings = reply.warnings;
            // Only catalog replies list word forms; a lookup reply never reaches here.
            self.word_forms = reply.word_forms;
            self.offer = wants_russian_forms(&self.sets, &self.word_forms)
                .then(|| self.store.updates().offer(RUSSIAN_FORMS))
                .flatten();
            let failed = reply.change_error.is_some() || reply.save_error.is_some();
            let errors = reply
                .change_error
                .into_iter()
                .chain(reply.save_error.map(|e| format!("Couldn’t save dictionary preferences: {e}")))
                .collect::<Vec<_>>();
            if !errors.is_empty() {
                // Keep both actual causes reachable in the existing contextual details entry.
                self.warnings.extend(errors);
                if self.editor.is_some() {
                    self.details = Some(Details::from_text(
                        cx.theme,
                        self.screen,
                        "Dictionary changes not saved",
                        self.warnings.join("\n\n"),
                    ));
                }
            }
            if self.awaiting_editor {
                self.awaiting_editor = false;
                if !failed {
                    self.editor = None;
                }
            }
            self.settle_view(cx);
            self.layout(cx.theme);
            cx.redraw();
        }
    }
    fn on_quit(&mut self) -> anyhow::Result<()> {
        self.worker.flush()
    }
}
