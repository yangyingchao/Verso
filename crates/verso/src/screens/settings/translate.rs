//! Shared translation preferences and explicit, blank sensitive credential drafts.
//! Only the incumbent Store commits provider/key values. No validation request is
//! made here; saved means stored. Drafts never enter navigation or capture state.
use std::sync::mpsc::{self, Receiver};

use crate::geom::Rect;
use crate::gfx::{HAlign, TextRenderer};
use crate::online::translate::{DeepLTier, parse_deepl_key};
use crate::platform::{TextInput, Waker};
use crate::screens::transfer::TransferScreen;
use crate::screens::{Action, EventCx};
use crate::store::credentials::KeyChange;
use crate::store::{Settings, Store, TranslateProvider};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK2, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind};

use super::PageId;
use super::input_panel::{InputPanel, PanelEvent};
use super::model::{Page, Row, RowEvent, RowId, Section};

pub(super) fn translate_summary(settings: &Settings) -> String {
    match settings.translate_provider {
        TranslateProvider::Google => "Google".into(),
        TranslateProvider::DeepL => match settings.deepl_key_tier() {
            Some(tier) => format!("DeepL ({})", tier.label()),
            None => "DeepL (no key)".into(),
        },
    }
}
fn message(deepl: bool, key: Option<DeepLTier>) -> &'static str {
    match (deepl, key.is_some()) {
        (false, false) => "Google Translate needs no API key.",
        (false, true) => "Your DeepL key is kept for switching back. Saved means stored, not verified.",
        (true, true) => "Saved means stored, not verified. Unsupported DeepL languages use Google Translate.",
        (true, false) => "Google Translate is used until you add a DeepL key.",
    }
}
struct Removal {
    view: crate::screens::dictionaries::confirm::Confirmation<()>,
    revision: u64,
}
impl Removal {
    fn new(t: &Theme, screen: Rect, revision: u64) -> Self {
        Self {
            revision,
            view: crate::screens::dictionaries::confirm::Confirmation::new(
                t,
                screen,
                (),
                "Remove saved DeepL key?",
                "Your selected provider stays unchanged. DeepL without a key temporarily uses Google Translate.".into(),
            ),
        }
    }
    fn draw(&mut self, cx: &mut DrawCx) {
        self.view.draw_reference(cx);
    }
    fn gesture(&mut self, g: &Gesture, cx: &mut EventCx, mode: crate::store::PaginationSwipe) -> Option<bool> {
        self.view.reference_gesture(g, cx, mode)
    }
}
struct Pending {
    result: Receiver<Result<u64, String>>,
    key: bool,
}
pub(super) struct TranslatePage {
    store: Store,
    waker: Waker,
    panel: InputPanel,
    draft_revision: u64,
    removal: Option<Removal>,
    pending: Option<Pending>,
    failure: Option<super::save_failure::SaveFailure>,
    attempt: Option<(u64, bool, Option<TranslateProvider>, KeyChange)>,
    key_action: Button,
    remove_action: Button,
}
impl TranslatePage {
    pub(super) fn new(t: &Theme, screen: Rect, store: Store, waker: Waker) -> Self {
        let panel =
            InputPanel::new(t, screen, &store.settings().keyboard_layouts, "DeepL API key", "Enter key").sensitive();
        Self {
            store,
            waker,
            panel,
            draft_revision: 0,
            removal: None,
            pending: None,
            failure: None,
            attempt: None,
            key_action: Button::control("Add key", ButtonKind::Secondary),
            remove_action: Button::control("Remove key", ButtonKind::Secondary),
        }
    }
    /// The approved key actions share one row but retain disjoint 44px targets.
    fn place_key_actions(&mut self, rect: Rect, t: &Theme, text: &mut TextRenderer) {
        let saved = self.store.settings().has_deepl_key();
        self.key_action.label = if saved { "Replace key" } else { "Add key" }.into();
        self.key_action.enabled = self.pending.is_none();
        self.remove_action.enabled = self.pending.is_none();
        let deepl = self.store.settings().translate_provider == TranslateProvider::DeepL;
        let x = if deepl {
            rect.x + super::shell::place_action(&mut self.key_action, rect.x, rect.y, t, text) + t.px(8.)
        } else {
            rect.x
        };
        super::shell::place_action(&mut self.remove_action, x, rect.y, t, text);
    }
    fn commit(
        &mut self,
        revision: u64,
        key: bool,
        provider: Option<TranslateProvider>,
        change: KeyChange,
        _cx: &mut EventCx,
    ) {
        if self.pending.is_some() {
            return;
        }
        if self.store.live_data_edited() {
            self.failure = Some(super::save_failure::SaveFailure::new(
                "Restart Verso to apply data edits before changing translation settings",
            ));
            return;
        }
        self.attempt = Some((revision, key, provider, change.clone()));
        let store = self.store.clone();
        let waker = self.waker.clone();
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new().name("translation-preferences".into()).spawn(move || {
            let answer = store.save_translation(revision, provider, change).map_err(|error| {
                let message = error.to_string();
                if message.contains("indeterminate") || message.contains("unknown") {
                    "Save outcome is unknown. Restart before editing again.".to_owned()
                } else if message.contains("Settings changed") {
                    "Settings changed. Reopen the key editor and try again.".to_owned()
                } else {
                    "Save failed. Check storage and retry.".to_owned()
                }
            });
            let _ = tx.send(answer);
            waker.wake();
        });
        if spawned.is_err() {
            self.failure = Some(super::save_failure::SaveFailure::new("Couldn't start saving translation settings"));
            return;
        }
        self.pending = Some(Pending { result: rx, key });
        self.panel.save.enabled = false;
        self.panel.field.disabled = true;
    }
    fn save_key(&mut self, cx: &mut EventCx) {
        if self.pending.is_some() {
            return;
        }
        match parse_deepl_key(self.panel.field.value()) {
            Ok(Some(value)) => {
                self.commit(self.draft_revision, true, Some(TranslateProvider::DeepL), KeyChange::Replace(value), cx)
            }
            Ok(None) => cx.contextual_toast("Enter an API key", None),
            Err(msg) => cx.contextual_toast(msg, None),
        }
    }
    fn apply_input(&mut self, input: &TextInput, cx: &mut EventCx) {
        if self.pending.is_some() {
            return;
        }
        match input {
            TextInput::Submit => self.save_key(cx),
            TextInput::Dismiss => self.panel.close(),
            _ => {
                self.panel.field.edit(input);
            }
        }
    }
}
impl Page for TranslatePage {
    fn notice_area(&self, screen: Rect) -> Rect {
        self.panel.notice_area(screen)
    }

    fn id(&self) -> PageId {
        PageId::Translate
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        let s = self.store.settings();
        serde_json::json!({"save_failure":self.failure.as_ref().map(|f|f.capture()),"provider":s.translate_provider,"has_key":s.has_deepl_key(),"tier":s.deepl_key_tier().map(|t|t.as_str()),"editing":self.panel.open,"removing":self.removal.is_some(),"saving":self.pending.is_some(),"key_action":(s.translate_provider==TranslateProvider::DeepL).then(||super::shell::rect_json(self.key_action.rect())),"remove_action":s.has_deepl_key().then(||super::shell::rect_json(self.remove_action.rect())),"key_hit":(s.translate_provider==TranslateProvider::DeepL).then(||super::shell::rect_json(self.key_action.hit_rect())),"remove_hit":s.has_deepl_key().then(||super::shell::rect_json(self.remove_action.hit_rect()))})
    }
    fn sections(&self) -> Vec<Section> {
        let s = self.store.settings();
        let deepl = s.translate_provider == TranslateProvider::DeepL;
        let key = s.deepl_key_tier();
        let can = self.pending.is_none();
        let provider = Row::picker(
            "provider",
            "Provider",
            vec!["Google", "DeepL"],
            TranslateProvider::ALL.iter().position(|p| *p == s.translate_provider),
        )
        .search("Translation provider")
        .keywords(&["deepl", "google"])
        .enabled(can);
        let mut rows = vec![
            provider,
            Row::text("provider_note", message(deepl, key)),
            Row::text("shared", "Shared with Translate in Reader."),
        ];
        if self.pending.is_some() {
            rows.push(Row::text("saving", "Saving translation settings…"));
        }
        if self.pending.is_none()
            && let Some(failure) = &self.failure
        {
            rows.insert(0, failure.row());
        }
        let mut sections = vec![Section::new(rows)];
        if deepl || key.is_some() {
            let status = key.map_or_else(|| "Not added".to_owned(), |t| format!("Saved · {}", t.label()));
            let mut rows = vec![Row::custom("key_status", "").current_value(status)];
            if deepl {
                rows.push(
                    Row::custom("deepl_key", "DeepL API key")
                        .search("DeepL API key")
                        .keywords(&["token", "add", "replace", "remove", "remove key"])
                        .enabled(can),
                );
            } else if key.is_some() {
                rows.push(Row::custom("remove_key", "Remove DeepL key").search("Remove key").enabled(can));
            }
            if deepl {
                rows.push(Row::link("transfer", "Wi-Fi transfer").enabled(can).keywords(&["paste", "key"]));
            }
            if deepl {
                rows.push(Row::text("transfer_note", "HTTP blocks computer key entry."));
            }
            sections.push(Section::labelled("DeepL", rows));
        }
        sections
    }
    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        if self.pending.is_some() {
            return Action::None;
        }
        if id == "save_failure" {
            if let Some(f) = &mut self.failure {
                f.reopen();
            }
            return Action::None;
        }
        match (id, event) {
            ("provider", RowEvent::Choose(i)) if i < TranslateProvider::ALL.len() => {
                self.commit(self.store.settings_saves(), false, Some(TranslateProvider::ALL[i]), KeyChange::Keep, cx);
            }
            ("deepl_key", RowEvent::Tap) => {
                self.draft_revision = self.store.settings_saves();
                self.panel.open(cx.theme, "", 256);
            }
            ("remove_key", RowEvent::Tap) => {
                self.removal = Some(Removal::new(cx.theme, cx.screen, self.store.settings_saves()))
            }
            ("transfer", RowEvent::Tap) => {
                return Action::Push(Box::new(TransferScreen::new(
                    cx.theme,
                    cx.screen,
                    self.store.clone(),
                    self.waker.clone(),
                )));
            }
            _ => {}
        }
        Action::None
    }
    fn custom_height(&self, _id: RowId, _w: i32, t: &Theme, _text: &mut TextRenderer) -> i32 {
        t.px(44.)
    }
    fn draw_custom(&mut self, id: RowId, rect: Rect, cx: &mut DrawCx) {
        if matches!(id, "deepl_key" | "remove_key") {
            self.place_key_actions(rect, cx.theme, cx.text);
            if self.store.settings().translate_provider == TranslateProvider::DeepL {
                self.key_action.draw_with_style(cx, cx.theme.body.weight(crate::gfx::Weight::SemiBold));
            }
            if self.store.settings().has_deepl_key() {
                self.remove_action.draw_with_style(cx, cx.theme.body.weight(crate::gfx::Weight::SemiBold));
            }
            return;
        }
        if id != "key_status" {
            return;
        }
        let s = self.store.settings();
        let value = s.deepl_key_tier().map_or_else(|| "Not added".into(), |tier| format!("Saved · {}", tier.label()));
        cx.line("API key", cx.theme.body, rect, HAlign::Left);
        cx.line(&value, cx.theme.body.gray(INK2), rect, HAlign::Right);
        cx.hline(rect.bottom(), rect.x, rect.right(), cx.theme.hairline, crate::ui::theme::RULE);
    }
    fn custom_gesture(&mut self, id: RowId, rect: Rect, g: &Gesture, cx: &mut EventCx) -> Action {
        if !matches!(id, "deepl_key" | "remove_key") || self.pending.is_some() {
            return Action::None;
        }
        // Drawing owns measured intrinsic geometry; retain its exact targets through a press.
        let _ = rect;
        let key = self.store.settings().translate_provider == TranslateProvider::DeepL && self.key_action.on_gesture(g);
        let remove = self.store.settings().has_deepl_key() && self.remove_action.on_gesture(g);
        if key {
            self.on_row("deepl_key", RowEvent::Tap, cx)
        } else if remove {
            self.on_row("remove_key", RowEvent::Tap, cx)
        } else {
            Action::None
        }
    }
    fn custom_pressed(&self) -> u32 {
        u32::from(self.key_action.is_pressed()) | u32::from(self.remove_action.is_pressed()) << 1
    }
    fn has_overlay(&self) -> bool {
        self.failure.as_ref().is_some_and(|f| f.active()) || self.panel.open || self.removal.is_some()
    }
    fn draw_overlay(&mut self, cx: &mut DrawCx) {
        if self.panel.open {
            self.panel.draw(cx);
        }
        if let Some(removal) = &mut self.removal {
            removal.draw(cx);
        }
        if let Some(f) = &mut self.failure {
            f.draw(cx);
        }
    }
    fn overlay_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Action {
        if self.pending.is_some() {
            return Action::None;
        }
        if self.failure.as_ref().is_some_and(|f| f.active()) {
            let correction = self.failure.as_mut().and_then(|f| f.gesture(g));
            match correction {
                Some(super::save_failure::Correction::Retry) => {
                    if let Some((r, k, p, c)) = self.attempt.clone() {
                        self.commit(r, k, p, c, cx);
                    }
                }
                Some(super::save_failure::Correction::Edit) => {
                    self.failure = None;
                    self.attempt = None;
                }
                Some(super::save_failure::Correction::Review) => {
                    self.draft_revision = self.store.settings_saves();
                    self.failure = None;
                    self.attempt = None;
                }
                Some(super::save_failure::Correction::Restart) => return super::save_failure::exit(),
                None => {}
            }
            return Action::None;
        }
        if let Some(removal) = &mut self.removal {
            if let Some(confirmed) = removal.gesture(g, cx, self.store.settings().pagination_swipe) {
                let revision = removal.revision;
                self.removal = None;
                if confirmed {
                    self.commit(revision, true, None, KeyChange::Remove, cx);
                }
            }
        } else {
            match self.panel.on_gesture(g, cx.theme) {
                Some(PanelEvent::Input(input)) => self.apply_input(&input, cx),
                Some(PanelEvent::Cancel) => self.panel.close(),
                Some(PanelEvent::Save) => self.save_key(cx),
                None => {}
            }
        }
        Action::None
    }
    fn deadline(&self) -> Option<std::time::Instant> {
        self.removal.as_ref().and_then(|r| r.view.deadline())
    }
    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if let Some(r) = &mut self.removal {
            r.view.tick(cx);
        }
        Action::None
    }
    fn overlay_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) {
        if let Some(r) = &mut self.removal {
            r.view.key(key, cx);
        }
    }
    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if let Some(r) = &mut self.removal {
            if r.view.input(input, cx) {
                self.removal = None;
                cx.redraw();
            }
            return true;
        }

        if self.owns_save_recovery() {
            return true;
        }
        if !self.panel.open {
            return false;
        }
        cx.redraw();
        self.apply_input(input, cx);
        true
    }
    fn on_background(&mut self, cx: &mut EventCx) {
        self.on_background_visible(cx, &[]);
    }
    fn on_background_visible(&mut self, cx: &mut EventCx, rows: &[super::model::RowId]) {
        let Some(pending) = self.pending.as_ref() else { return };
        let result = match pending.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("Translation writer stopped before acknowledgement".into()),
        };
        let pending = self.pending.take().expect("pending");
        self.panel.save.enabled = true;
        self.panel.field.disabled = false;
        match result {
            Ok(revision) if revision == self.store.settings_saves() => {
                self.failure = None;
                self.attempt = None;
                self.panel.close();
                if pending.key || !rows.contains(&"provider") {
                    cx.receipt(
                        if pending.key { "DeepL key settings saved" } else { "Translation provider saved" },
                        None,
                    );
                }
            }
            Ok(_) => {
                self.panel.close();
                self.failure = None;
                self.attempt = None;
                cx.toast("Translation settings saved before a newer change. Review current settings.", None);
            }
            Err(error) => {
                let mut failure = super::save_failure::SaveFailure::new(error);
                if self.attempt.is_none() && failure.correction == super::save_failure::Correction::Retry {
                    failure = super::save_failure::SaveFailure::new("Draft changed on sleep");
                }
                self.failure = Some(failure);
            }
        }
        cx.redraw();
    }
    fn on_sleep(&mut self) {
        self.panel.close();
        self.removal = None;
        if self.attempt.as_ref().is_some_and(|(_, key, _, _)| *key) {
            self.attempt = None;
            if self.failure.as_ref().is_some_and(|f| f.correction == super::save_failure::Correction::Retry) {
                self.failure = Some(super::save_failure::SaveFailure::new(
                    "Settings changed: sensitive draft cleared on sleep. Reopen the editor.",
                ));
            }
        }
    }
    fn can_auto_turn(&self) -> bool {
        !self.panel.open && self.pending.is_none() && self.failure.is_none()
    }
    fn owns_save_recovery(&self) -> bool {
        self.failure.as_ref().is_some_and(|f| f.active())
    }
    fn can_leave(&self) -> bool {
        self.pending.is_none() && self.failure.is_none()
    }
    fn busy(&self) -> bool {
        self.pending.is_some()
    }
}
#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect) -> Vec<crate::ui::fit::Parts> {
    let dir = tempfile::tempdir().unwrap();
    let page = TranslatePage::new(t, screen, Store::at(dir.path().join("data")), Waker::new(|| {}));
    vec![page.panel.fit_parts("Translate key panel")]
}

#[cfg(test)]
mod tests {
    use super::super::screen::SettingsPage;
    use super::super::screen::tests::{settle, with_cx};
    use super::*;
    use crate::screens::Screen;
    fn run(page: &mut TranslatePage, t: &Theme, r: Rect, f: impl FnOnce(&mut TranslatePage, &mut EventCx)) {
        with_cx(t, r, &mut false, |cx| f(page, cx));
    }
    fn finish(page: &mut TranslatePage, t: &Theme, r: Rect) {
        for _ in 0..1000 {
            run(page, t, r, |p, cx| p.on_background(cx));
            if !page.busy() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("writer did not acknowledge");
    }
    #[test]
    fn provider_acknowledgement_uses_visible_authoritative_row_or_cross_screen_receipt() {
        use super::super::screen::tests::draw;
        for exposure in ["visible", "covered", "undrawn"] {
            let exposed = exposure == "visible";
            let dir = tempfile::tempdir().unwrap();
            let store = Store::at(dir.path().join("data"));
            let t = Theme::for_dpi(300);
            let r = Rect::new(0, 0, 1236, 1648);
            let page = TranslatePage::new(&t, r, store.clone(), Waker::new(|| {}));
            let mut host = SettingsPage::new(&t, r, store.clone(), page);
            if exposure != "undrawn" {
                draw(&mut host, &t, r);
            }
            host.set_covered(exposure == "covered");
            let revision = store
                .save_translation(store.settings_saves(), Some(TranslateProvider::DeepL), KeyChange::Keep)
                .unwrap();
            let (tx, rx) = mpsc::channel();
            tx.send(Ok(revision)).unwrap();
            host.page.pending = Some(Pending { result: rx, key: false });
            with_cx(&t, r, &mut false, |cx| {
                host.on_background(cx);
                assert_eq!(cx.toast.is_none(), exposed);
                if !exposed {
                    assert!(!cx.toast.as_ref().unwrap().contextual);
                }
            });
            let sections = host.page.sections();
            let row = sections.iter().flat_map(|s| &s.rows).find(|r| r.id == "provider").unwrap();
            assert!(matches!(row.kind, super::super::model::Kind::Picker { selected: Some(1), .. }));
            assert!(host.page.pending.is_none() && host.page.attempt.is_none());
            assert!(!host.page.panel.open);
            assert_eq!(store.settings().translate_provider, TranslateProvider::DeepL);
        }
    }

    #[test]
    fn saved_deepl_actions_share_the_first_landscape_page_with_provider_and_status() {
        use super::super::screen::tests::{draw, tap};
        for r in [Rect::new(0, 0, 480, 360), Rect::new(0, 0, 1448, 1072)] {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::at(dir.path().join("data"));
            store
                .update_settings(|s| {
                    s.translate_provider = TranslateProvider::DeepL;
                    s.deepl_api_key = Some("synthetic-layout:fx".into());
                })
                .unwrap();
            let base = Theme::for_dpi(300);
            let t = super::super::shell::theme(&base, r);
            let mut page =
                SettingsPage::new(&base, r, store.clone(), TranslatePage::new(&t, r, store.clone(), Waker::new(|| {})));
            draw(&mut page, &base, r);
            let controls = ["provider", "key_status", "deepl_key", "transfer"].map(|id| page.control(id));
            for control in controls {
                assert!(
                    control.y >= t.px(44.) && control.bottom() <= r.bottom(),
                    "the complete saved-key page stays visible"
                );
            }
            let replace = page.page.key_action.rect();
            let remove = page.page.remove_action.rect();
            assert_eq!(replace.y, remove.y);
            assert_eq!(page.page.key_action.hit_rect().h, t.px(44.));
            assert_eq!(page.page.remove_action.hit_rect().h, t.px(44.));
            assert_eq!(replace.h, t.px(38.));
            assert_eq!(remove.h, t.px(38.));
            assert!(remove.right() < r.right() - t.px(16.), "actions retain intrinsic widths");
            assert!(replace.right() < remove.x, "independent targets have a safe gap");
            let mut text = TextRenderer::new();
            for action in [&page.page.key_action, &page.page.remove_action] {
                assert!(
                    text.width(&action.label, t.text(crate::ui::theme::TypeRole::Label))
                        <= (action.rect().w - t.px(16.)) as f32,
                    "native labels fit without shrinking"
                );
            }
            #[cfg(feature = "desktop")]
            {
                let capture = page.capture_state();
                assert_eq!(capture["page"], 1);
                assert_eq!(capture["pages"], 1);
                assert!(!capture.to_string().contains("synthetic-layout"));
            }
            // Each independent action reaches the existing transactional owner.
            tap(&mut page, &base, r, replace);
            assert!(page.page.panel.open && page.page.panel.field.value().is_empty());
            page.page.panel.close();
            tap(&mut page, &base, r, remove);
            assert!(page.page.removal.is_some());
            assert_eq!(store.settings().deepl_api_key.as_deref(), Some("synthetic-layout:fx"));
        }
    }

    #[test]
    fn provider_and_key_transactions_preserve_retention_and_sensitive_drafts() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let t = super::super::shell::theme(&Theme::for_dpi(300), Rect::new(0, 0, 1072, 1448));
        let r = Rect::new(0, 0, 1072, 1448);
        let mut p = TranslatePage::new(&t, r, store.clone(), Waker::new(|| {}));
        assert_eq!(store.settings().translate_provider, TranslateProvider::Google);
        assert!(!p.sections().iter().flat_map(|s| &s.rows).any(|r| r.id == "deepl_key"));
        run(&mut p, &t, r, |p, cx| {
            p.on_row("provider", RowEvent::Choose(1), cx);
        });
        finish(&mut p, &t, r);
        assert_eq!(store.settings().translate_provider, TranslateProvider::DeepL);
        run(&mut p, &t, r, |p, cx| {
            p.on_row("deepl_key", RowEvent::Tap, cx);
            p.apply_input(&TextInput::Insert("synthetic-old:fx".into()), cx);
            p.save_key(cx);
        });
        finish(&mut p, &t, r);
        assert_eq!(store.settings().deepl_api_key.as_deref(), Some("synthetic-old:fx"));
        run(&mut p, &t, r, |p, cx| {
            p.on_row("provider", RowEvent::Choose(0), cx);
        });
        finish(&mut p, &t, r);
        assert!(p.sections().iter().flat_map(|s| &s.rows).any(|r| r.id == "remove_key"));
        assert_eq!(store.settings().deepl_api_key.as_deref(), Some("synthetic-old:fx"));
        run(&mut p, &t, r, |p, cx| {
            p.on_row("provider", RowEvent::Choose(1), cx);
        });
        finish(&mut p, &t, r);
        run(&mut p, &t, r, |p, cx| {
            p.on_row("deepl_key", RowEvent::Tap, cx);
        });
        assert!(p.panel.field.value().is_empty());
        run(&mut p, &t, r, |p, cx| p.apply_input(&TextInput::Insert("synthetic-new".into()), cx));
        assert_eq!(p.panel.field.state().value, "");
        #[cfg(feature = "desktop")]
        assert!(!p.capture_state().to_string().contains("synthetic"));
        p.on_sleep();
        assert!(!p.panel.open);
        assert!(p.panel.field.value().is_empty());
        assert_eq!(store.settings().deepl_api_key.as_deref(), Some("synthetic-old:fx"));
        run(&mut p, &t, r, |p, cx| {
            p.on_row("deepl_key", RowEvent::Tap, cx);
            p.apply_input(&TextInput::Insert("synthetic-discard".into()), cx);
            let at = crate::geom::Point::new(1, 1);
            p.overlay_gesture(&Gesture::Down(at), cx);
            p.overlay_gesture(&Gesture::Tap(at), cx);
        });
        assert!(!p.panel.open && p.panel.field.value().is_empty());
        assert_eq!(store.settings().deepl_api_key.as_deref(), Some("synthetic-old:fx"));
        run(&mut p, &t, r, |p, cx| {
            p.on_row("remove_key", RowEvent::Tap, cx);
        });
        p.removal = None;
        assert!(store.settings().has_deepl_key());
        run(&mut p, &t, r, |p, cx| p.commit(p.store.settings_saves(), true, None, KeyChange::Remove, cx));
        finish(&mut p, &t, r);
        assert!(store.settings().deepl_api_key.is_none());
        assert_eq!(store.settings().translate_provider, TranslateProvider::DeepL);
    }
    #[test]
    fn failed_and_stale_replacement_retain_committed_key_and_provider() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        store.update_settings(|s| s.deepl_api_key = Some("synthetic-old:fx".into())).unwrap();
        let t = Theme::for_dpi(300);
        let r = Rect::new(0, 0, 1072, 1448);
        let mut p = TranslatePage::new(&t, r, store.clone(), Waker::new(|| {}));
        run(&mut p, &t, r, |p, cx| {
            p.on_row("deepl_key", RowEvent::Tap, cx);
            p.apply_input(&TextInput::Insert("synthetic-new".into()), cx);
        });
        store.update_settings(|s| s.check_updates = false).unwrap();
        run(&mut p, &t, r, |p, cx| p.save_key(cx));
        finish(&mut p, &t, r);
        assert_eq!(store.settings().deepl_api_key.as_deref(), Some("synthetic-old:fx"));
        assert_eq!(store.settings().translate_provider, TranslateProvider::Google);
        assert!(p.panel.open);
        p.draft_revision = store.settings_saves();
        std::fs::create_dir(store.root().join("settings.json.tmp")).unwrap();
        run(&mut p, &t, r, |p, cx| p.save_key(cx));
        finish(&mut p, &t, r);
        assert_eq!(Store::at(store.root()).settings().deepl_api_key.as_deref(), Some("synthetic-old:fx"));
        assert!(p.panel.open);
        assert!(!p.panel.field.value().is_empty());
        std::fs::remove_dir(store.root().join("settings.json.tmp")).unwrap();
        run(&mut p, &t, r, |p, cx| p.save_key(cx));
        finish(&mut p, &t, r);
        assert_eq!(store.settings().deepl_api_key.as_deref(), Some("synthetic-new"));
        assert_eq!(store.settings().translate_provider, TranslateProvider::DeepL);
        let mut hosted = SettingsPage::new(&t, r, store.clone(), p);
        assert!(!hosted.busy());
        settle(&mut hosted, &t, r);
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::super::{save_failure::Correction, screen::tests::with_cx};
    use super::*;
    #[test]
    fn indeterminate_credential_save_keeps_restart_guidance_and_quarantine_after_acknowledgement() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        store.update_settings(|s| s.deepl_api_key = Some("synthetic-old:fx".into())).unwrap();
        crate::store::inject_atomic_fault(store.root().join("settings.json"), crate::store::AtomicFault::PostRename);
        let result = store
            .save_translation(
                store.settings_saves(),
                Some(TranslateProvider::DeepL),
                KeyChange::Replace("synthetic-new:fx".into()),
            )
            .map_err(|e| e.to_string());
        assert!(result.is_err());
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1236, 1648);
        let mut page = TranslatePage::new(&t, screen, store.clone(), Waker::new(|| {}));
        let (tx, rx) = mpsc::channel();
        tx.send(result).unwrap();
        page.pending = Some(Pending { result: rx, key: true });
        with_cx(&t, screen, &mut false, |cx| {
            page.on_background(cx);
            assert!(cx.toast.is_none());
        });
        assert!(page.owns_save_recovery() && !page.can_leave() && !page.can_auto_turn());
        let failure = page.failure.as_ref().unwrap();
        assert!(failure.correction == Correction::Restart);
        assert!(failure.message.contains("restart"));
        page.on_sleep();
        assert!(page.failure.is_some());
        assert_eq!(store.settings().deepl_api_key.as_deref(), Some("synthetic-old:fx"));
        assert!(
            store.update_settings(|s| s.check_updates = false).is_err(),
            "readable settings never bypass quarantine"
        );
    }
    #[test]
    fn disconnected_writer_and_sleep_cleared_draft_never_retry_another_operation() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let t = Theme::for_dpi(300);
        let r = Rect::new(0, 0, 1236, 1648);
        for disconnected in [false, true] {
            let mut p = TranslatePage::new(&t, r, store.clone(), Waker::new(|| {}));
            let (tx, rx) = mpsc::channel();
            p.pending = Some(Pending { result: rx, key: true });
            p.attempt = Some((0, true, Some(TranslateProvider::DeepL), KeyChange::Replace("synthetic:fx".into())));
            p.on_sleep();
            assert!(p.attempt.is_none());
            if !disconnected {
                tx.send(Err("write rejected".into())).unwrap();
            }
            drop(tx);
            with_cx(&t, r, &mut false, |cx| p.on_background(cx));
            assert!(
                p.failure.as_ref().unwrap().correction
                    == if disconnected { Correction::Restart } else { Correction::Review }
            );
            assert!(!p.can_leave());
        }
    }
}
