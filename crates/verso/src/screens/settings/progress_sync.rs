//! Settings → Reading → Progress sync: Off or On, then checking the server
//! and sending the position, each Automatic or Manual (turning sync Off keeps
//! both for turning it On again), links to the server and options pages, and
//! *Sync now* with the last result. Syncs run on `verso-sync`; the page sends
//! the job and picks up the answer in `on_background`. Reading the last result
//! never starts the service. The server page (the preset, the address, the
//! login and atomic Save) is in `server.rs`; the options page is in
//! `options.rs`.
use std::cell::Cell;
use std::time::Instant;

use crate::clock::LocalDateTime;
#[cfg(test)]
use crate::geom::Rect;
use crate::screens::{Action, EventCx};
use crate::store::{Settings, Store};
use crate::sync::service::{Ask, Asker, Status, UNAVAILABLE_REASON};
use crate::sync::{Config, Direction, Preset};
use crate::ui::gesture::Gesture;
#[cfg(test)]
use crate::ui::theme::Theme;
use crate::ui::widget::DrawCx;
use crate::ui::widgets::ButtonKind;
use std::sync::mpsc;

use super::model::{Page, Row, RowEvent, RowId, Section};
use super::{Env, PageId, relabel_due, save};

mod options;
mod server;
mod trust;
pub(super) use options::{SyncOptionsPage, options_summary};
pub(super) use server::{SyncServerPage, server_summary};

/// A direction's choices, by index.
const DIRECTIONS: [Direction; 2] = [Direction::Automatic, Direction::Manual];
const DIRECTION_NAMES: [&str; 2] = ["Automatic", "Manual"];
const PRESETS: [Preset; 3] = [Preset::BookOrbit, Preset::Koreader, Preset::Other];
const PRESET_NAMES: [&str; 3] = ["BookOrbit", "KOReader", "Other"];

/// Under the Sync row while Off.
const OFF_NOTE: &str = "Set up a server to sync reading positions.";

/// Capability inspection never creates a service or network demand.
fn transport_available(store: &Store) -> bool {
    store.sync_started().is_none_or(|service| service.available())
}

fn index<T: PartialEq>(all: &[T], value: &T) -> usize {
    all.iter().position(|v| v == value).unwrap_or(0)
}

/// The server's name: "BookOrbit", "KOReader" or "Other".
fn preset_name(sync: &Config) -> &'static str {
    PRESET_NAMES[index(&PRESETS, &sync.preset)]
}

/// The Progress sync row's value: "Off", or the server, followed by the
/// directions unless both are Automatic.
pub(super) fn summary(s: &Settings) -> String {
    let sync = &s.progress_sync;
    if !sync.on {
        return "Off".into();
    }
    let server = preset_name(sync);
    match (sync.checks_automatically(), sync.sends_automatically()) {
        (true, true) => server.into(),
        (true, false) => format!("{server} · check only"),
        (false, true) => format!("{server} · send only"),
        (false, false) => format!("{server} · Manual"),
    }
}

/// How long ago `at` was, in Unix seconds: "just now", "5 min ago", "2 hours
/// ago", then by the day.
fn ago(at: u64, now: u64) -> String {
    match now.saturating_sub(at) {
        0..60 => "just now".into(),
        s @ 60..3600 => format!("{} min ago", s / 60),
        3600..7200 => "1 hour ago".into(),
        s @ 7200..86_400 => format!("{} hours ago", s / 3600),
        _ => {
            LocalDateTime::at(at).zip(LocalDateTime::at(now)).map_or_else(|| "earlier".into(), |(at, now)| at.ago(now))
        }
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The last request's outcome, under *Sync now*.
/// Another login's or server's result isn't shown: it says nothing about this one.
fn status_note(status: Option<&Status>, sync: &Config, now: u64) -> String {
    if status.is_some_and(|s| waits_for_login(s, sync)) {
        return "Wrong username or password. Automatic sync waits until you change the login.".into();
    }
    match status.and_then(|s| s.last_for(sync)) {
        Some((at, Ok(()))) => format!("Synced {}.", ago(*at, now)),
        Some((at, Err(crate::sync::SyncError::Network(_)))) => {
            format!("Couldn't reach the server. Tried {}.", ago(*at, now))
        }
        Some((at, Err(e))) => format!("{e}. Tried {}.", ago(*at, now)),
        None => "Sends positions not sent yet and checks the open book.".into(),
    }
}

/// Automatic sync stopped at a 401 for this login: the note says so
/// instead of when it last tried.
fn waits_for_login(status: &Status, sync: &Config) -> bool {
    (sync.checks_automatically() || sync.sends_automatically()) && status.stopped_for(sync)
}

/// What a page asked `verso-sync` and is waiting for: one kind of question
/// per page, so a page rebuilt for a turn takes back only its own.
struct Asking {
    kind: Ask,
    /// The question's id, until its answer comes.
    id: Option<u64>,
    authorization: crate::store::credentials::Authorization,
}

impl Asking {
    fn new(env: &Env, kind: Ask) -> Self {
        let waiting = env.store.sync_started().and_then(|sync| sync.waiting(Asker::Settings));
        Self {
            kind,
            id: waiting.filter(|&(_, ask)| ask == kind).map(|(id, _)| id),
            authorization: env.store.credential_authorization(),
        }
    }

    /// Sends the question; the answer comes back through the waker.
    fn ask(&mut self, env: &Env, cx: &mut EventCx) {
        self.authorization = env.store.credential_authorization();
        let sync = env.store.sync();
        sync.set_waker(env.waker.clone());
        self.id = Some(sync.ask(Asker::Settings, self.kind));
        cx.redraw();
    }

    /// The answer, once, when it has come.
    fn answer(&mut self, env: &Env) -> Option<Result<(), crate::sync::SyncError>> {
        let result = env.store.sync().answer(self.id?)?;
        self.id = None;
        Some(result)
    }
}

#[derive(PartialEq)]
enum Inspection {
    Idle,
    Reading,
    Reviewed,
    Failed,
}

pub(super) struct ProgressSyncPage {
    inspection: Inspection,
    env: Env,
    /// *Sync now*, until its answer comes.
    asking: Asking,
    testing: Asking,
    feedback: Option<(crate::store::credentials::Authorization, String)>,
    history: Option<(Config, crate::store::credentials::Authorization)>,
    trust: Option<trust::TrustSheet>,
    history_view: Option<crate::screens::dictionaries::confirm::Confirmation<()>>,
    trusting: Option<mpsc::Receiver<Result<u64, String>>>,
    trust_failure: Option<super::save_failure::SaveFailure>,
    /// When the request whose "… ago" the rows last showed was made.
    shown_at: Cell<Option<u64>>,
    /// When that "… ago" next changes. Stored, not worked out from now in
    /// `deadline`: a deadline recomputed on every call never comes due.
    relabel_at: Cell<Option<Instant>>,
}

impl ProgressSyncPage {
    pub(super) fn new(env: Env) -> Self {
        let asking = Asking::new(&env, Ask::SyncNow);
        Self {
            env: env.clone(),
            asking,
            inspection: Inspection::Idle,
            testing: Asking::new(&env, Ask::Check),
            feedback: None,
            history: None,
            history_view: None,
            trust: None,
            trusting: None,
            trust_failure: None,
            shown_at: Cell::new(None),
            relabel_at: Cell::new(None),
        }
    }

    /// Sets the next relabel from the time the rows show.
    fn schedule_relabel(&self) {
        self.relabel_at.set(self.shown_at.get().map(|at| relabel_due(at, unix_now())));
    }

    /// The login is complete and nothing is on its way.
    fn can_sync(&self) -> bool {
        transport_available(&self.env.store)
            && self.env.store.settings().progress_sync.on
            && self.env.store.settings().progress_sync.has_login()
            && self.asking.id.is_none()
            && self.testing.id.is_none()
            && self.history.is_none()
            && self.trusting.is_none()
    }
}

impl Page for ProgressSyncPage {
    fn id(&self) -> PageId {
        PageId::ProgressSync
    }

    fn sections(&self) -> Vec<Section> {
        let s = self.env.store.settings();
        let sync = &s.progress_sync;
        let sync_row = Row::switch("sync", "Progress sync", sync.on).search("Progress sync").keywords(&[
            "sync",
            "position",
            "bookorbit",
            "koreader",
            "server",
        ]);

        let direction = |id: RowId, label: &str, value: Direction| {
            Row::picker(id, label, DIRECTION_NAMES.to_vec(), Some(index(&DIRECTIONS, &value)))
        };
        let check_row =
            direction("check", "Check the server", sync.check).keywords(&["sync", "automatic", "manual", "pull"]);
        let send_row =
            direction("send", "Send my position", sync.send).keywords(&["sync", "automatic", "manual", "push"]);
        let server =
            Row::link("server", PageId::SyncServer.title()).value(server_summary(&s)).opens(PageId::SyncServer);
        let mut options = Row::link("options", PageId::ProgressSyncOptions.title()).opens(PageId::ProgressSyncOptions);
        let summary = options_summary(&s);
        if summary != "Default" {
            options = options.value(summary);
        }
        let status = self.asking.id.is_none().then(|| self.env.store.sync_started().map(|service| service.status()));
        let shown = status.as_ref().and_then(Option::as_ref).filter(|s| !waits_for_login(s, sync));
        self.shown_at.set(shown.and_then(|s| s.last_for(sync)).map(|(at, _)| *at));
        self.schedule_relabel();
        let note = if !sync.has_login() {
            format!(
                "Setup needed. {}",
                if transport_available(&self.env.store) {
                    "Save a complete server profile."
                } else {
                    UNAVAILABLE_REASON
                }
            )
        } else if !transport_available(&self.env.store) {
            UNAVAILABLE_REASON.to_owned()
        } else {
            match status {
                None => "Syncing…".to_owned(),
                Some(status) => status_note(status.as_ref(), sync, unix_now()),
            }
        };
        let test = Row::link("test", "Test connection")
            .service_icon(crate::gfx::Icon::Globe)
            .action()
            .enabled(
                transport_available(&self.env.store)
                    && sync.has_login()
                    && self.testing.id.is_none()
                    && self.asking.id.is_none(),
            )
            .note(if !transport_available(&self.env.store) {
                UNAVAILABLE_REASON.to_owned()
            } else if !sync.has_login() {
                "Save a complete server profile first.".to_owned()
            } else if self.testing.id.is_some() {
                "Testing…".to_owned()
            } else {
                self.feedback
                    .as_ref()
                    .filter(|(authorization, _)| authorization.current())
                    .map(|(_, text)| text.clone())
                    .unwrap_or_else(|| "Tests the saved profile without enabling sync or sending progress.".into())
            });
        let actions = Row::link("actions", "Sync now")
            .service_icon(crate::gfx::Icon::Sync)
            .action()
            .enabled(self.can_sync())
            .keywords(&["check", "send"])
            .note(note);
        let mut sections = if sync.on {
            vec![
                Section::new(vec![sync_row, check_row, send_row]),
                Section::labelled("Configuration", vec![server, options]),
                Section::new(vec![test, actions]),
            ]
        } else {
            vec![
                Section::new(vec![sync_row.note(if sync.has_login() {
                    "Sync is off. Your profile is saved."
                } else {
                    OFF_NOTE
                })]),
                Section::new(vec![server, options, test]),
            ]
        };
        if self.asking.id.is_some() || self.testing.id.is_some() {
            sections.push(Section::new(vec![
                Row::button("cancel_sync", "Cancel request", ButtonKind::Secondary)
                    .note("Completed uploads remain completed; unsent positions are retained."),
            ]));
        }
        let queue = self.env.store.sync_started().map(|service| {
            let mut q = service.queue_summary();
            // An unowned pending record is already counted in legacy_records.
            if q.account.is_empty() {
                q.pending = 0;
            } else if q.account != sync.account_fingerprint() {
                q.retained_accounts += q.pending;
                q.pending = 0;
            }
            q
        });
        let counts = |q: &crate::sync::service::QueueSummary| {
            format!(
                "Pending {} · Other accounts {} · Unknown owner {}",
                q.pending, q.retained_accounts, q.legacy_records
            )
        };
        let result = match self.inspection {
            Inspection::Idle => "On this device only.".to_owned(),
            Inspection::Reading => "Reading saved positions…".to_owned(),
            Inspection::Failed => "Couldn’t start the review. Try again.".to_owned(),
            Inspection::Reviewed => match &queue {
                Some(q) if q.durable => {
                    if q.pending + q.retained_accounts + q.legacy_records == 0 {
                        "No queued positions on this device.".to_owned()
                    } else {
                        counts(q)
                    }
                }
                _ => "Couldn’t verify saved positions. Try again.".to_owned(),
            },
        };
        sections.push(Section::new(vec![
            Row::link("inspect_retained", "Review saved positions")
                .keywords(&["retained", "queue"])
                .enabled(self.inspection != Inspection::Reading)
                .note(result),
        ]));
        if let Some(q) = queue {
            if q.legacy_records > 0 && !sync.on && self.env.open_book.is_some() {
                sections.push(Section::new(vec![
                    Row::link("recover_local", "Review positions for the open book")
                        .note("Unknown owner. Return to Reader to review locally with Sync off. Nothing is deleted, reassigned or uploaded."),
                ]));
            }
            if q.pending > 0 && !q.durable {
                sections.push(Section::new(vec![Row::text(
                    "queue_unsaved",
                    "Pending progress is not checkpointed. Sending waits for a successful Sync storage save.",
                )]));
            }
            let mut recovery = Vec::new();
            if (self.inspection != Inspection::Reviewed || !q.durable)
                && (q.pending > 0 || q.retained_accounts > 0 || q.legacy_records > 0)
            {
                recovery.push(Row::text("queue", counts(&q)));
            }
            if q.retained_accounts > 0 {
                recovery
                    .push(Row::text("queue_recovery", "Choose the same server and account to resume its saved queue."));
            }
            if q.legacy_records > 0 {
                recovery.push(Row::text("legacy_recovery",
                    "For positions with unknown owners, turn Sync off, open the book and return here to review it locally. Originals stay unchanged. You can also review sync-state.json offline over USB."));
                recovery.push(Row::text("fresh_history",
                    "Approved history sync reads current saved positions. It cannot recover, reassign or delete these records."));
            }
            if !recovery.is_empty() {
                sections.push(Section::labelled("Pending and recovery", recovery));
            }
        }
        if self.env.store.sync_started().and_then(|s| s.redirect_challenge()).is_some() {
            sections.push(Section::new(vec![
                Row::link("redirect", "Review redirect destination")
                    .note("No Sync credentials have been sent to the untrusted destination."),
            ]));
        }
        if self.trusting.is_some() {
            sections.insert(0, Section::new(vec![Row::text("trust_saving", "Saving redirect trust…")]));
        }
        if let Some(f) = &self.trust_failure {
            sections.insert(0, Section::new(vec![f.row()]));
        }
        sections
    }

    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        if id == "save_failure" {
            if let Some(f) = &mut self.trust_failure {
                f.reopen();
            }
            return Action::None;
        }
        if self.trusting.is_some() {
            return Action::None;
        }
        let store = &self.env.store;
        match (id, event) {
            // Off keeps the directions for turning sync on again.
            ("sync", RowEvent::Switch(on)) => {
                save(store, cx, "progress sync", |s| s.progress_sync.on = on);
                if on && store.settings().progress_sync.on && store.settings().progress_sync.has_login() {
                    let (config, auth, _) = store.sync_authorized_snapshot();
                    self.history_view = None;
                    self.history = Some((config, auth));
                    cx.redraw();
                }
            }
            ("check", RowEvent::Choose(i)) => {
                save(store, cx, "progress sync", |s| s.progress_sync.check = DIRECTIONS[i]);
            }
            ("send", RowEvent::Choose(i)) => {
                save(store, cx, "progress sync", |s| s.progress_sync.send = DIRECTIONS[i]);
            }
            ("actions", RowEvent::Tap) if self.can_sync() => self.asking.ask(&self.env, cx),
            ("inspect_retained", RowEvent::Tap) if self.inspection != Inspection::Reading => {
                store.sync().set_waker(self.env.waker.clone());
                self.inspection = if store.sync().send(crate::sync::service::Job::InspectRetained) {
                    Inspection::Reading
                } else {
                    Inspection::Failed
                };
                cx.redraw();
            }
            ("recover_local", RowEvent::Tap) if !store.settings().progress_sync.on => {
                if let Some(id) = &self.env.open_book {
                    let count = store.sync().request_legacy_recovery(id);
                    cx.contextual_toast(
                        if count > 0 {
                            "Return to the Reader to review retained local positions"
                        } else {
                            "No retained position for this book"
                        },
                        None,
                    );
                }
            }
            ("test", RowEvent::Tap) => self.testing.ask(&self.env, cx),
            ("redirect", RowEvent::Tap) => {
                if let Some(challenge) = store.sync().redirect_challenge() {
                    match trust::TrustSheet::new(challenge, cx.theme, cx.screen, store) {
                        Ok(sheet) => self.trust = Some(sheet),
                        Err(error) => self.trust_failure = Some(super::save_failure::SaveFailure::new(error)),
                    }
                }
                cx.redraw();
            }
            ("cancel_sync", RowEvent::Tap) => {
                store.sync().cancel();
                self.asking.id = None;
                self.testing.id = None;
                self.history_view = None;
                self.history = None;
                self.trust = None;
                cx.toast("Request cancelled. Pending work retained.", None);
                cx.redraw();
            }
            ("history_cancel", RowEvent::Tap) => {
                self.history_view = None;
                self.history_view = None;
                self.history = None;
                cx.redraw();
            }
            ("history_accept", RowEvent::Tap) => {
                self.history_view = None;
                if let Some((profile, authorization)) = self.history.take() {
                    self.asking.kind = Ask::History;
                    store.sync().set_waker(self.env.waker.clone());
                    self.asking.id = Some(store.sync().approve_history(profile, Some(authorization)));
                    cx.redraw();
                }
            }
            ("server", RowEvent::Tap) => return Action::Push(PageId::SyncServer.open(cx.theme, cx.screen, &self.env)),
            ("options", RowEvent::Tap) => {
                return Action::Push(PageId::ProgressSyncOptions.open(cx.theme, cx.screen, &self.env));
            }
            _ => {}
        }
        Action::None
    }

    /// Takes the answer to the sync sent, and no one else's.
    fn on_background(&mut self, cx: &mut EventCx) {
        if self.inspection == Inspection::Reading
            && !self.env.store.sync_started().is_some_and(|s| s.inspecting_retained())
        {
            self.inspection = Inspection::Reviewed;
            cx.redraw();
        }
        if let Some(rx) = &self.trusting {
            match rx.try_recv() {
                Ok(result) => {
                    self.trusting = None;
                    match result {
                        Ok(revision) => {
                            self.trust_failure = None;
                            self.env.store.sync().cancel_redirect();
                            cx.toast(
                                if revision == self.env.store.settings_saves() {
                                    "Redirect trust saved. Test connection or retry Sync now."
                                } else {
                                    "Trust was saved before the profile changed. Review the current profile."
                                },
                                None,
                            );
                        }
                        Err(error) => self.trust_failure = Some(super::save_failure::SaveFailure::new(error)),
                    }
                    cx.redraw();
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(_) => {
                    self.trusting = None;
                    self.trust_failure =
                        Some(super::save_failure::SaveFailure::new("Trust writer stopped before acknowledgement"));
                    cx.redraw();
                }
            }
        }
        if self.trust.as_ref().is_some_and(|sheet| !sheet.challenge.current(&self.env.store)) {
            self.trust = None;
            cx.redraw();
        }
        if let Some(result) = self.testing.answer(&self.env) {
            let message = match &result {
                Ok(()) => "Connection verified. No progress uploaded.".into(),
                Err(e) => e.to_string(),
            };
            if matches!(result, Err(crate::sync::SyncError::RedirectTrustRequired(_)))
                && let Some(challenge) = self.env.store.sync().redirect_challenge()
            {
                match trust::TrustSheet::new(challenge, cx.theme, cx.screen, &self.env.store) {
                    Ok(sheet) => self.trust = Some(sheet),
                    Err(error) => cx.toast(error, None),
                }
            }
            self.feedback = Some((self.testing.authorization.clone(), message.clone()));
            cx.redraw();
        }
        let kind = self.asking.kind;
        let Some(result) = self.asking.answer(&self.env) else { return };
        if kind == Ask::History {
            self.asking.kind = Ask::SyncNow;
            match result {
                Ok(()) => self.asking.ask(&self.env, cx),
                Err(e) => cx.toast(e.to_string(), None),
            }
            cx.redraw();
            return;
        }
        if result == Err(crate::sync::SyncError::ConsentRequired) {
            let (config, auth, _) = self.env.store.sync_authorized_snapshot();
            self.history_view = None;
            self.history = Some((config, auth));
            cx.redraw();
            return;
        }
        match result {
            Ok(()) => {}
            Err(e) => cx.toast(e.to_string(), None),
        }
        cx.redraw();
    }

    fn has_overlay(&self) -> bool {
        self.owns_save_recovery() || self.trust.is_some() || self.history.is_some()
    }
    fn draw_overlay(&mut self, cx: &mut DrawCx) {
        if let Some((profile, _)) = &self.history {
            if self.history_view.is_none() {
                self.history_view = Some(crate::screens::dictionaries::confirm::Confirmation::new(
                    cx.theme,
                    cx.canvas.bounds(),
                    (),
                    "Upload historical progress?",
                    format!(
                        "Upload the saved reading positions of previously opened eligible books to this account? Cancel keeps all local data and pending work. Completed uploads cannot be rolled back.\n\nAccount: {}\nDestination: {}",
                        profile.username,
                        crate::sync::kosync::base(profile)
                    ),
                ));
            }
            self.history_view.as_mut().unwrap().draw_reference(cx);
        } else {
            self.history_view = None;
        }
        if let Some(sheet) = &mut self.trust {
            sheet.draw(cx);
        }
        if let Some(f) = &mut self.trust_failure {
            f.draw(cx);
        }
    }
    fn overlay_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Action {
        if self.owns_save_recovery() {
            match self.trust_failure.as_mut().and_then(|f| f.gesture(g)) {
                Some(super::save_failure::Correction::Restart) => return Action::Exit,
                Some(_) => {
                    // Re-review exact current challenge; Store still revalidates revision/auth.
                    if let Some(c) = self.env.store.sync().redirect_challenge().filter(|c| c.current(&self.env.store)) {
                        match trust::TrustSheet::new(c, cx.theme, cx.screen, &self.env.store) {
                            Ok(sheet) => {
                                self.trust = Some(sheet);
                            }
                            Err(error) => self.trust_failure = Some(super::save_failure::SaveFailure::new(error)),
                        }
                    } else {
                        self.env.store.sync().cancel_redirect();
                        self.trust_failure = None;
                    }
                }
                None => {}
            }
            return Action::None;
        }
        if self.trust.is_none() && self.history.is_some() {
            let mode = self.env.store.settings().pagination_swipe;
            if let Some(choice) = self.history_view.as_mut().and_then(|v| v.reference_gesture(g, cx, mode)) {
                self.history_view = None;
                return self.on_row(if choice { "history_accept" } else { "history_cancel" }, RowEvent::Tap, cx);
            }
            return Action::None;
        }
        let decision = self.trust.as_mut().and_then(|sheet| sheet.gesture(g, cx));
        if let Some(accept) = decision {
            let sheet = self.trust.take().unwrap();
            if accept {
                let store = self.env.store.clone();
                let waker = self.env.waker.clone();
                let (tx, rx) = mpsc::channel();
                self.trusting = Some(rx);
                std::thread::spawn(move || {
                    let c = sheet.challenge;
                    let result = store
                        .save_sync_redirect_trust(
                            c.revision,
                            &c.authorization,
                            &c.config.account_fingerprint(),
                            Some(&c.origin),
                        )
                        .map_err(|e| e.to_string());
                    let _ = tx.send(result);
                    waker.wake();
                });
            } else {
                self.env.store.sync().cancel_redirect();
            }
            cx.redraw();
        }
        Action::None
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        self.trust.as_ref().map(|s| s.capture()).unwrap_or(serde_json::Value::Null)
    }

    fn on_sleep(&mut self) {
        self.history_view = None;
        self.history = None;
        self.trust = None;
    }

    /// "Synced 5 min ago" moves on with the clock.
    fn deadline(&self) -> Option<Instant> {
        [
            self.relabel_at.get(),
            self.trust.as_ref().and_then(|s| s.deadline()),
            self.history_view.as_ref().and_then(|v| v.deadline()),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        self.schedule_relabel();
        if let Some(s) = &mut self.trust {
            s.tick(cx);
        }
        if let Some(v) = &mut self.history_view {
            v.tick(cx);
        }
        cx.redraw();
        Action::None
    }

    fn overlay_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) {
        if let Some(s) = &mut self.trust {
            s.key(key, cx);
        } else if let Some(v) = &mut self.history_view {
            v.key(key, cx);
        }
    }
    fn owns_save_recovery(&self) -> bool {
        self.trust_failure.as_ref().is_some_and(|f| f.active())
    }
    fn can_leave(&self) -> bool {
        self.trusting.is_none() && self.trust_failure.is_none()
    }
    fn on_text_input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) -> bool {
        if let Some(s) = &mut self.trust {
            if s.input(input, cx) {
                self.trust = None;
                self.env.store.sync().cancel_redirect();
                cx.redraw();
            }
            return true;
        }
        if let Some(v) = &mut self.history_view {
            if v.input(input, cx) {
                self.history_view = None;
                self.history = None;
                self.history_view = None;
                cx.redraw();
            }
            return true;
        }
        self.owns_save_recovery()
    }
    fn busy(&self) -> bool {
        self.inspection == Inspection::Reading
            || self.trusting.is_some()
            || self.asking.id.is_some()
            || self.testing.id.is_some()
    }

    /// A rebuilt page waits on for the question (`Service::waiting`), but
    /// an answer arriving in between would go unshown.
    fn can_auto_turn(&self) -> bool {
        self.trusting.is_none()
            && self.trust_failure.is_none()
            && self.history.is_none()
            && self.testing.id.is_none()
            && self.asking.id.is_none()
    }
}

#[cfg(test)]
mod tests;
