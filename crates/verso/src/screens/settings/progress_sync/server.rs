//! Settings → Reading → Progress sync → Server: the preset, the address,
//! username and a blank obscured password draft, explicit atomic profile Save
//! and the native plain-HTTP warning. The password is
//! never stored: kosync takes its MD5 as the key, so only that is saved.
//! Save never starts transport or historical upload; online verification stays gated.
use crate::geom::Rect;
use crate::platform::TextInput;
use crate::screens::{Action, EventCx};
use crate::store::Settings;
use crate::sync::kosync::is_plain_http;
use crate::sync::{Preset, parse_address};
use crate::ui::gesture::Gesture;
use crate::ui::theme::Theme;
use crate::ui::widget::DrawCx;
use crate::ui::widgets::ButtonKind;

use super::super::input_panel::{InputPanel, PanelEvent};
use super::super::model::{Page, Row, RowEvent, RowId, Section};
use super::super::{Env, PageId};
use super::{PRESET_NAMES, PRESETS, index, preset_name};
use crate::store::credentials::{KeyChange, SyncProfileEdit};
use std::sync::mpsc::{self, Receiver};

/// Under an `http://` address.
pub(in crate::screens::settings) const HTTP_WARNING: &str =
    "This server isn’t encrypted: your login and positions can be read on the network.";

/// KOReader's server has no address to type: what to do instead.
const KOREADER_NOTE: &str = "KOReader’s public server. Create the account in KOReader first.";

/// The Server row's value: the server's name, and whether its login is
/// still missing.
pub(in crate::screens::settings) fn server_summary(s: &Settings) -> String {
    let sync = &s.progress_sync;
    match sync.has_login() {
        true => preset_name(sync).into(),
        false => format!("{} · login not set", preset_name(sync)),
    }
}

/// A login field the panel is typing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Address,
    Username,
    Password,
}

pub(in crate::screens::settings) struct SyncServerPage {
    env: Env,
    draft: crate::store::credentials::SyncProfileState,
    revision: u64,
    password: Option<String>,
    remove_password: bool,
    pending: Option<Receiver<Result<u64, String>>>,
    pub(super) failure: Option<super::super::save_failure::SaveFailure>,
    revoking: bool,
    revoke_attempt: Option<(u64, crate::store::credentials::Authorization, String)>,
    password_cleared: bool,
    profile_attempt: Option<(u64, SyncProfileEdit)>,
    screen: Rect,
    /// The field being typed, with its panel open (built only then).
    pub(super) editing: Option<(Field, InputPanel)>,
}

impl SyncServerPage {
    pub(in crate::screens::settings) fn new(screen: Rect, env: Env) -> Self {
        let draft = env.store.sync_profile_state();
        let revision = draft.revision;
        Self {
            env,
            draft,
            revision,
            password: None,
            remove_password: false,
            pending: None,
            failure: None,
            revoking: false,
            revoke_attempt: None,
            password_cleared: false,
            profile_attempt: None,
            screen,
            editing: None,
        }
    }

    /// Opens `field`'s panel with its saved value; the password's starts empty.
    fn edit(&mut self, field: Field, t: &Theme) {
        let s = self.env.store.settings();
        let sync = &self.draft;
        let (heading, placeholder, value, limit) = match field {
            Field::Address => ("Server address", "https://…", sync.address.clone(), 512),
            Field::Username => ("Username", "Username", sync.username.clone(), 256),
            Field::Password => ("Password", "Password", String::new(), 256),
        };
        let mut panel = InputPanel::new(t, self.screen, &s.keyboard_layouts, heading, placeholder);
        panel.save.label = "Done".into();
        panel.keyboard.set_submit("Done");
        if field == Field::Password {
            panel = panel.sensitive();
        }
        panel.open(t, &value, limit);
        self.editing = Some((field, panel));
    }

    fn close(&mut self) {
        self.editing = None;
    }

    /// Saves what was typed; a value that can't be one stays with a toast
    /// saying why.
    fn save_field(&mut self, cx: &mut EventCx) {
        let Some((field, panel)) = &self.editing else { return };
        let (field, typed) = (*field, panel.field.value().to_owned());
        match field {
            Field::Address => match parse_address(&typed) {
                Ok(address) => self.draft.address = address,
                Err(why) => return cx.contextual_toast(why, None),
            },
            Field::Username => {
                let username = typed.trim().to_owned();
                if username.chars().any(char::is_control) {
                    return cx.contextual_toast("Invalid username", None);
                }
                self.draft.username = username;
            }
            Field::Password if typed.is_empty() => return cx.contextual_toast("Enter a password", None),
            Field::Password => {
                self.password_cleared = false;
                self.password = Some(typed);
                self.remove_password = false;
            }
        }
        self.close();
    }

    fn has_changes(&self) -> bool {
        let saved = self.env.store.sync_profile_state();
        self.password.is_some()
            || self.remove_password
            || self.draft.preset != saved.preset
            || self.draft.address != saved.address
            || self.draft.username != saved.username
    }

    fn save_profile(&mut self, _cx: &mut EventCx) {
        if self.pending.is_some() {
            return;
        }
        self.revoking = false;
        let edit = SyncProfileEdit {
            preset: self.draft.preset,
            address: self.draft.address.clone(),
            username: self.draft.username.clone(),
            password: if self.remove_password {
                KeyChange::Remove
            } else {
                self.password.clone().map_or(KeyChange::Keep, KeyChange::Replace)
            },
        };
        let revision = self.revision;
        self.profile_attempt = Some((revision, edit.clone()));
        self.commit_profile(revision, edit);
    }

    fn commit_profile(&mut self, revision: u64, edit: SyncProfileEdit) {
        let store = self.env.store.clone();
        let waker = self.env.waker.clone();
        let (tx, rx) = mpsc::channel();
        if std::thread::Builder::new()
            .name("sync-profile-preferences".into())
            .spawn(move || {
                let result = store.save_sync_profile(revision, edit).map_err(|error| error.to_string());
                let _ = tx.send(result);
                waker.wake();
            })
            .is_err()
        {
            self.failure = Some(super::super::save_failure::SaveFailure::new("Couldn't start saving the profile"));
            return;
        }
        self.pending = Some(rx);
    }

    fn apply_input(&mut self, input: &TextInput, cx: &mut EventCx) {
        if matches!(input, TextInput::Submit) {
            self.save_field(cx);
        } else if let Some((_, panel)) = &mut self.editing {
            panel.field.edit(input);
        }
    }
}

impl Page for SyncServerPage {
    fn notice_area(&self, screen: Rect) -> Rect {
        self.editing.as_ref().map_or(screen, |(_, p)| p.notice_area(screen))
    }

    fn id(&self) -> PageId {
        PageId::SyncServer
    }

    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"saving":self.pending.is_some(),"editing":self.editing.is_some(),"save_failure":self.failure.as_ref().map(|f|f.capture())})
    }
    fn sections(&self) -> Vec<Section> {
        let sync = &self.draft;
        let preset = index(&PRESETS, &sync.preset);
        let mut preset_row = Row::picker("preset", "Server", PRESET_NAMES.to_vec(), Some(preset))
            .search("Sync server")
            .keywords(&["bookorbit", "koreader", "kosync"]);
        if sync.preset == Preset::Koreader {
            preset_row = preset_row.note(KOREADER_NOTE);
        }
        let mut rows = vec![preset_row];
        if sync.preset != Preset::Koreader {
            let unset = |value: &str| if value.is_empty() { "Not set".to_owned() } else { value.to_owned() };
            rows.push(
                Row::link("address", "Address")
                    .sub(unset(&sync.address))
                    .search("Sync server address")
                    .keywords(&["server", "url"]),
            );
            if is_plain_http(sync.address.trim()) {
                rows.push(Row::text("http_warning", HTTP_WARNING));
            }
        }
        if sync.address_needs_recovery {
            rows.push(Row::text("recovery", "Saved address needs recovery. Enter the server and a new password; the original profile is kept until you save the profile."));
        }
        let account = Section::new(vec![
            Row::link("username", "Username").value(if sync.username.is_empty() { "Not set" } else { &sync.username }),
            Row::link("password", "Password").value(if self.password.is_some() || sync.has_password {
                "••••••••"
            } else {
                "Not set"
            }),
        ]);
        let mut save = Row::button(
            "save_profile",
            if self.pending.is_some() { "Saving…" } else { "Save profile" },
            ButtonKind::Primary,
        )
        .trailing()
        .enabled(self.pending.is_none());
        if self.password_cleared && self.password.is_none() && !self.remove_password {
            save = save.note("Password cleared on sleep. Re-enter it.");
        } else if self.has_changes() {
            save = save.note("Unsaved changes");
        }
        let mut recovery = Vec::new();
        if !sync.redirect_origins.is_empty() {
            recovery.push(Row::button("revoke_redirects", "Forget trusted redirects", ButtonKind::Secondary)
                .note("Revokes every saved destination for this profile. Credential replacement or removal also revokes trust."));
            recovery.push(Row::text(
                "trusted_origins",
                format!("{} exact destinations trusted", sync.redirect_origins.len()),
            ));
        }
        if sync.has_password {
            recovery.push(Row::button("remove_password", "Remove saved password", ButtonKind::Secondary).note(
                "Requires Save profile. Removing the credential also revokes redirect trust; pending progress is retained.",
            ));
        }
        if self.pending.is_none()
            && let Some(f) = &self.failure
        {
            rows.insert(0, f.row());
        }
        let mut sections = vec![Section::new(rows), account];
        if !recovery.is_empty() {
            sections.push(Section::new(recovery));
        }
        sections.push(Section::new(vec![save]));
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
            ("preset", RowEvent::Choose(i)) if i < PRESETS.len() && self.pending.is_none() => {
                self.draft.preset = PRESETS[i];
            }
            ("save_profile", RowEvent::Tap) => self.save_profile(cx),
            ("address", RowEvent::Tap) => self.edit(Field::Address, cx.theme),
            ("username", RowEvent::Tap) => self.edit(Field::Username, cx.theme),
            ("password", RowEvent::Tap) => self.edit(Field::Password, cx.theme),
            ("remove_password", RowEvent::Tap) => {
                self.remove_password = true;
                self.password = None;
                self.draft.has_password = false;
                cx.contextual_toast("Password removal is staged. Save to confirm, or leave to cancel.", None);
                cx.redraw();
            }
            ("revoke_redirects", RowEvent::Tap) => {
                let (revision, auth, account) = if self.revoking {
                    self.revoke_attempt.clone().expect("retained revocation identity")
                } else {
                    let (config, auth, revision) = self.env.store.sync_authorized_snapshot();
                    (revision, auth, config.account_fingerprint())
                };
                self.revoking = true;
                self.revoke_attempt = Some((revision, auth.clone(), account.clone()));
                let store = self.env.store.clone();
                let waker = self.env.waker.clone();
                let (tx, rx) = mpsc::channel();
                self.pending = Some(rx);
                std::thread::spawn(move || {
                    let result =
                        store.save_sync_redirect_trust(revision, &auth, &account, None).map_err(|e| e.to_string());
                    let _ = tx.send(result);
                    waker.wake();
                });
            }
            _ => {}
        }
        Action::None
    }

    fn has_overlay(&self) -> bool {
        self.failure.as_ref().is_some_and(|f| f.active()) || self.editing.is_some()
    }

    fn draw_overlay(&mut self, cx: &mut DrawCx) {
        if let Some((_, panel)) = &mut self.editing {
            panel.draw(cx);
        }
        if let Some(f) = &mut self.failure {
            f.draw(cx);
        }
    }

    fn overlay_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Action {
        if self.pending.is_some() {
            return Action::None;
        }
        if self.owns_save_recovery() {
            match self.failure.as_mut().and_then(|f| f.gesture(g)) {
                Some(super::super::save_failure::Correction::Retry) => {
                    if self.revoking {
                        self.on_row("revoke_redirects", RowEvent::Tap, cx);
                    } else {
                        if let Some((revision, edit)) = self.profile_attempt.clone() {
                            self.commit_profile(revision, edit);
                        }
                    }
                }
                Some(super::super::save_failure::Correction::Edit) => {
                    let password =
                        self.failure.as_ref().is_some_and(|f| f.message.to_lowercase().contains("new password"));
                    self.failure = None;
                    self.profile_attempt = None;
                    if password {
                        self.edit(Field::Password, cx.theme);
                    }
                }
                Some(super::super::save_failure::Correction::Review) => {
                    self.failure = None;
                    self.revoking = false;
                    self.revoke_attempt = None;
                    self.profile_attempt = None;
                    self.draft = self.env.store.sync_profile_state();
                    self.revision = self.draft.revision;
                    self.password = None;
                    self.remove_password = false;
                    self.failure = None;
                }
                Some(super::super::save_failure::Correction::Restart) => return Action::Exit,
                None => {}
            }
            return Action::None;
        }
        let Some((_, panel)) = &mut self.editing else { return Action::None };
        match panel.on_gesture(g, cx.theme) {
            Some(PanelEvent::Input(input)) => self.apply_input(&input, cx),
            Some(PanelEvent::Cancel) => self.close(),
            Some(PanelEvent::Save) => self.save_field(cx),
            None => {}
        }
        Action::None
    }

    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if self.owns_save_recovery() {
            return true;
        }
        if self.editing.is_none() {
            return false;
        }
        cx.redraw();
        self.apply_input(input, cx);
        true
    }

    /// Takes the acknowledged profile transaction.
    fn on_background(&mut self, cx: &mut EventCx) {
        if let Some(pending) = &self.pending {
            let answer = match pending.try_recv() {
                Ok(answer) => answer,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => Err("Profile writer stopped before acknowledgement".into()),
            };
            self.pending = None;
            match answer {
                Ok(revision) if revision == self.env.store.settings_saves() => {
                    self.failure = None;
                    self.revoking = false;
                    self.revoke_attempt = None;
                    self.profile_attempt = None;
                    self.draft = self.env.store.sync_profile_state();
                    self.revision = self.draft.revision;
                    self.password = None;
                    self.remove_password = false;
                    self.password_cleared = false;
                    let message = if self.env.store.settings().progress_sync.has_login()
                        && super::transport_available(&self.env.store)
                    {
                        "Profile saved. Test connection to verify."
                    } else {
                        "Profile saved."
                    };
                    cx.toast(message, None);
                }
                Ok(_) => {
                    self.draft = self.env.store.sync_profile_state();
                    self.revision = self.draft.revision;
                    self.password = None;
                    self.remove_password = false;
                    self.failure = None;
                    cx.toast("Profile saved before a newer change. Review the current settings.", None);
                }
                Err(error) => {
                    let mut failure = super::super::save_failure::SaveFailure::new(error);
                    if self.password_cleared && failure.correction == super::super::save_failure::Correction::Retry {
                        failure = super::super::save_failure::SaveFailure::new("Draft changed on sleep");
                    }
                    self.failure = Some(failure);
                }
            }
            cx.redraw();
        }
    }

    fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// As on the Progress sync page: an answer arriving during a rebuild
    /// would go unshown.
    fn owns_save_recovery(&self) -> bool {
        self.failure.as_ref().is_some_and(|f| f.active())
    }
    fn can_leave(&self) -> bool {
        self.pending.is_none() && self.failure.is_none()
    }

    fn on_sleep(&mut self) {
        self.close();
        if self.profile_attempt.as_ref().is_some_and(|(_, edit)| matches!(edit.password, KeyChange::Replace(_))) {
            self.profile_attempt = None;
            self.password_cleared = true;
        }
        if self.password.take().is_some() {
            self.password_cleared = true;
        }
        if self.password_cleared
            && self.failure.as_ref().is_some_and(|f| f.correction == super::super::save_failure::Correction::Retry)
        {
            self.failure = Some(super::super::save_failure::SaveFailure::new(
                "Profile changed: password draft cleared on sleep. Review settings.",
            ));
        }
    }

    fn can_auto_turn(&self) -> bool {
        self.pending.is_none() && self.failure.is_none() && self.editing.is_none()
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use crate::screens::settings::screen::tests::{env, with_cx};
    fn wait(page: &mut SyncServerPage, t: &Theme, r: Rect) {
        for _ in 0..1000 {
            with_cx(t, r, &mut false, |cx| page.on_background(cx));
            if !page.busy() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("profile writer timed out");
    }
    #[test]
    fn exact_failed_profile_snapshot_survives_interactive_draft_changes() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::store::Store::at(dir.path().join("data"));
        store
            .update_settings(|s| {
                s.progress_sync = crate::sync::Config {
                    preset: crate::sync::Preset::Other,
                    address: "https://one.invalid".into(),
                    username: "first".into(),
                    key: "synthetic-key".into(),
                    ..Default::default()
                }
            })
            .unwrap();
        let t = Theme::for_dpi(300);
        let r = Rect::new(0, 0, 1236, 1648);
        let mut page = SyncServerPage::new(r, env(&store));
        let block = store.root().join("settings.json.tmp");
        std::fs::create_dir(&block).unwrap();
        with_cx(&t, r, &mut false, |cx| page.save_profile(cx));
        wait(&mut page, &t, r);
        assert!(page.failure.is_some());
        let (revision, attempt) = page.profile_attempt.clone().unwrap();
        page.draft.username = "second".into();
        std::fs::remove_dir(block).unwrap();
        page.commit_profile(revision, attempt);
        wait(&mut page, &t, r);
        assert_eq!(store.settings().progress_sync.username, "first");
        assert!(page.failure.is_none());
    }
}
