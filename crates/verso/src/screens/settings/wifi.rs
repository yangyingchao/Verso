//! Settings → Wi-Fi & transfer: Wi-Fi and Automatic Wi-Fi, Wi-Fi transfer,
//! and the SSH server. Shares the app's `DrawerWorker` (`NetOps`) and
//! `SshRecheck` state machine with the Top Drawer, so SSH switches run off
//! the UI thread and both screens stay in step.
use std::time::Instant;

use crate::platform::ssh;
use crate::screens::top_drawer::{Connection, NetState, SshRecheck};
use crate::screens::{Action, EventCx};
use crate::store::{Settings, Store};

use super::model::{Page, Row, RowEvent, RowId, Section};
use super::{Env, PageId, join};

pub(super) fn summary(s: &Settings, store: &Store) -> String {
    let state = match store.wifi().confirmed_enabled() {
        Some(true) => Some("on".to_owned()),
        Some(false) => Some("off".to_owned()),
        None => None,
    };
    join(&[state, s.wifi_auto.then(|| "automatic".into())])
}

/// The shared UI intent owner retains the panel and shows Store-confirmed state
/// after either success or failure. No optimistic policy or radio intent.
pub(crate) fn select_automatic_wifi(
    store: &Store,
    net: &crate::screens::top_drawer::DrawerWorker,
    on: bool,
    cx: &mut EventCx,
) {
    if let Err(error) = net.set_automatic(store, on) {
        log::error!("saving Automatic Wi-Fi: {error:#}");
        cx.toast("Couldn't change Automatic Wi-Fi. Check availability, then try again.", None);
    }
    cx.redraw();
}

pub(super) struct WifiPage {
    env: Env,
    /// Latest Wi-Fi and SSH state from the shared `DrawerWorker`.
    net: NetState,
    /// Re-reads an incomplete SSH status while Wi-Fi connects, and on wake.
    ssh_recheck: SshRecheck,
}

impl WifiPage {
    /// The page as it shows before anything is read.
    pub(super) fn new(env: Env) -> Self {
        let now = Instant::now();
        let net = NetState {
            wifi: None,
            probing: false,
            wifi_pending: None,
            wifi_auto: false,
            wifi_operation: 0,
            wifi_failure: None,
            wifi_joined: None,
            wifi_recovery: None,
            bluetooth_reversible: true,
            bluetooth_restoring: false,
            bluetooth: None,
            bluetooth_pending: None,
            ssh: ssh::Status { running: false, known: false, unavailable: None, address: None, hostname: None },
            ssh_pending: None,
            finished: 0,
        };
        Self { env, net, ssh_recheck: SshRecheck::new(now) }
    }

    /// Reads Wi-Fi (a fresh reading comes in the background) and SSH.
    pub(super) fn opened(mut self) -> Self {
        self.env.net.probe();
        self.env.net.read_ssh();
        self.net = self.env.net.state();
        self.env.store.remember_hostname(self.net.ssh.hostname.as_deref());
        self.ssh_recheck.reset(Instant::now());
        self
    }

    /// The switches as they are, from the worker's current state, for search's
    /// values.
    pub(super) fn indexed(mut self) -> Self {
        self.net = self.env.net.state();
        self
    }

    /// SSH running, with an address and a name: its longest note.
    #[cfg(test)]
    pub(super) fn with_reachable_ssh(mut self) -> Self {
        let (address, hostname) = (Some("192.168.100.200".into()), Some("verso-2".into()));
        self.net.ssh = ssh::Status { running: true, known: true, unavailable: None, address, hostname };
        self.net.wifi = Some(true);
        self
    }

    /// Takes the worker's latest state. True if it changed.
    fn sync_net(&mut self, now: Instant) -> bool {
        let state = self.env.net.state();
        let changed = state != self.net;
        let wifi_changed = state.wifi != self.net.wifi;
        let finished = state.finished != self.net.finished;
        self.net = state;
        if wifi_changed {
            let ssh = self.env.net.read_ssh();
            if self.net.ssh_pending.is_none() && self.net.wifi_pending.is_none() {
                self.net.ssh = ssh;
            }
        }
        if wifi_changed || finished {
            self.env.store.remember_hostname(self.net.ssh.hostname.as_deref());
            self.ssh_recheck.reset(now);
        }
        changed || wifi_changed
    }

    /// Wi-Fi or SSH is switching: the switches and Wi-Fi transfer wait.
    fn switching(&self) -> bool {
        self.net.wifi_pending.is_some() || self.net.ssh_pending.is_some()
    }
}

impl Page for WifiPage {
    fn id(&self) -> PageId {
        PageId::Wifi
    }

    fn sections(&self) -> Vec<Section> {
        let keeper = self.env.store.wifi();
        let auto_note = if keeper.auto_available() {
            "Turns Wi-Fi on when something needs it and off 3 minutes later."
        } else {
            "Unavailable with this launcher · saved preference retained."
        };
        let mut services = Vec::new();
        for (connection, id) in
            [(Connection::Wifi, "wifi"), (Connection::Bluetooth, "bluetooth"), (Connection::Ssh, "ssh")]
        {
            if connection == Connection::Bluetooth && !self.env.store.has_bluetooth() && self.net.bluetooth.is_none() {
                continue;
            }
            let view = self.net.connection(connection);
            let mut row = Row::switch(id, connection.name(), view.confirmed.unwrap_or(false))
                .service_icon(connection.icon())
                .enabled(view.enabled);
            if !view.detail.is_empty() {
                row = row.note(view.detail);
            }
            if view.confirmed.is_none() {
                row = row.current_value("Unknown");
            }
            services.push(row);
        }
        services.push(
            Row::link("transfer", "File transfer")
                .service_icon(crate::gfx::Icon::Transfer)
                .enabled(!self.switching())
                .keywords(&["wi-fi transfer", "wifi transfer", "upload", "send", "computer", "browser"]),
        );
        // Progress Sync is an existing network service, secondary to the radio controls.
        services.push(
            Row::link("progress_sync", PageId::ProgressSync.title())
                .value(if self.env.store.settings().progress_sync.on { "On" } else { "Off" })
                .service_icon(crate::gfx::Icon::Sync)
                .keywords(&["bookorbit", "server", "position", "sync"])
                .opens(PageId::ProgressSync),
        );
        for failure in self.env.net.failures() {
            services.push(Row::text(
                match failure.connection {
                    Connection::Wifi => "wifi_failure",
                    Connection::Bluetooth => "bluetooth_failure",
                    Connection::Ssh => "ssh_failure",
                },
                format!(
                    "{}: {}. Check the service above and retry when available.",
                    failure.connection.name(),
                    failure.message
                ),
            ));
        }
        let mut policy = vec![
            Row::switch("wifi_auto", "Automatic Wi-Fi", self.env.store.settings().wifi_auto)
                .note(auto_note)
                .enabled(keeper.auto_available() && !self.switching() && !self.env.net.automatic_saving())
                .keywords(&["wireless", "network"]),
        ];
        if !keeper.auto_available() {
            policy.push(Row::text("wifi_auto_unavailable", auto_note));
        }
        vec![Section::labelled("Radios & services", services), Section::labelled("Wi-Fi policy", policy)]
    }

    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        match (id, event) {
            ("wifi", RowEvent::Switch(on)) if !self.switching() || self.net.wifi_recovery == Some(true) => {
                self.env.net.set_connection(
                    Connection::Wifi,
                    if self.net.wifi_recovery == Some(true) { false } else { on },
                    String::new(),
                );
                self.sync_net(cx.now);
            }
            ("bluetooth", RowEvent::Switch(on)) => {
                self.env.net.set_connection(Connection::Bluetooth, on, String::new());
                self.sync_net(cx.now);
            }
            ("wifi_auto", RowEvent::Switch(on)) if !self.switching() && self.env.store.wifi().auto_available() => {
                select_automatic_wifi(&self.env.store, &self.env.net, on, cx);
                self.sync_net(cx.now);
            }
            ("transfer", RowEvent::Tap) if !self.switching() => {
                return Action::OpenTransfer;
            }
            ("progress_sync", RowEvent::Tap) => {
                return Action::Push(PageId::ProgressSync.open(cx.theme, cx.screen, &self.env));
            }
            ("ssh", RowEvent::Switch(on)) if !self.switching() => {
                let hostname = self.env.store.settings().hostname;
                self.env.net.set_connection(Connection::Ssh, on, hostname);
                self.sync_net(cx.now);
            }
            _ => {}
        }
        Action::None
    }

    fn on_background(&mut self, cx: &mut EventCx) {
        if self.sync_net(cx.now) {
            cx.redraw();
        }
        // App presents one exact error; this page reads the same retained owner.
        if !self.env.net.failures().is_empty() {
            cx.redraw();
        }
    }

    /// Re-reads the SSH status while Wi-Fi is still connecting, and once
    /// after a wake. Nothing otherwise.
    fn deadline(&self) -> Option<Instant> {
        self.ssh_recheck.due(&self.net)
    }

    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        let was_active = self.ssh_recheck.active(&self.net);
        if !self.ssh_recheck.take_due(cx.now, &self.net) {
            return Action::None;
        }
        let before = self.net.ssh.clone();
        let ssh = self.env.net.read_ssh();
        if self.net.ssh_pending.is_none() && self.net.wifi_pending.is_none() {
            self.net.ssh = ssh;
        }
        self.env.store.remember_hostname(self.net.ssh.hostname.as_deref());
        if self.net.ssh != before || self.ssh_recheck.active(&self.net) != was_active {
            cx.redraw();
        }
        Action::None
    }

    fn on_sleep(&mut self) {
        self.ssh_recheck.on_sleep();
    }

    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        let snapshot = self.env.store.wifi().snapshot();
        serde_json::json!({"wifi_radio":self.net.wifi,"wifi_joined":self.net.wifi_joined,
            "wifi_auto":self.net.wifi_auto,"saved_wifi_auto":self.env.store.settings().wifi_auto,
            "automatic_available":self.env.store.wifi().auto_available(),"wifi_pending":self.net.wifi_pending,
            "wifi_operation":self.net.wifi_operation,"demands":snapshot.active_demands,
            "active_requests":snapshot.active_requests,"failure":self.net.wifi_failure,
            "services":Connection::ALL.iter().map(|connection| {
                let view=self.net.connection(*connection);
                serde_json::json!({"service":connection.name(),"confirmed":view.confirmed,"pending":view.pending,
                    "enabled":view.enabled,"detail":view.detail})
            }).collect::<Vec<_>>()})
    }

    fn busy(&self) -> bool {
        self.switching()
    }

    fn can_auto_turn(&self) -> bool {
        !self.switching()
    }
}

#[cfg(test)]
mod tests {
    use super::super::screen::SettingsPage;
    use super::super::screen::tests::{draw, env, tap};
    use super::*;
    use crate::geom::Rect;
    use crate::screens::Screen;
    use crate::ui::theme::Theme;

    #[test]
    fn progress_sync_is_an_existing_connections_service_without_changing_consent_or_values() {
        use super::super::{model::Page, reading::ReadingPage};
        for enabled in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::at(dir.path().join("state"));
            if enabled {
                store.update_settings(|s| s.progress_sync.on = true).unwrap();
            }
            let initial = serde_json::to_value(store.settings()).unwrap();
            let mut connections = WifiPage::new(env(&store));
            let sections = connections.sections();
            let sync = sections.iter().flat_map(|s| &s.rows).find(|r| r.id == "progress_sync").unwrap();
            assert_eq!(sync.opens, Some(PageId::ProgressSync));
            assert_eq!(sync.current().as_deref(), Some(if enabled { "On" } else { "Off" }));
            assert!(
                !ReadingPage::new(env(&store)).sections().iter().flat_map(|s| &s.rows).any(|r| r.id == "progress_sync")
            );
            assert_eq!(PageId::ProgressSync.parent(), Some(PageId::Wifi));
            let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1236, 1648));
            let mut redraw = false;
            super::super::screen::tests::with_cx(&t, screen, &mut redraw, |cx| {
                assert!(matches!(connections.on_row("progress_sync", RowEvent::Tap, cx), Action::Push(_)));
            });
            assert_eq!(serde_json::to_value(store.settings()).unwrap(), initial);
        }
    }

    /// Automatic Wi-Fi saves the mode and tells the keeper; a switch
    /// in progress holds a turn of the screen.
    #[test]
    fn automatic_wifi_switch_saves_the_mode_and_tells_the_keeper() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        let mut page = SettingsPage::new(&t, screen, store.clone(), WifiPage::new(env(&store)).opened());
        draw(&mut page, &t, screen);
        assert!(store.wifi().auto());
        for on in [false, true] {
            let switch = page.control("wifi_auto");
            tap(&mut page, &t, screen, switch);
            assert_eq!((store.settings().wifi_auto, store.wifi().auto(), page.page.net.wifi_auto), (on, on, on));
            draw(&mut page, &t, screen);
        }
        assert!(page.can_auto_turn());
        page.page.net.wifi_pending = Some(true);
        assert!(!page.can_auto_turn() && page.busy());
    }

    #[test]
    fn ssh_switch_runs_through_the_shared_worker() {
        use super::super::screen::tests::settle;
        use crate::platform::Waker;
        use crate::screens::top_drawer::DrawerWorker;
        use crate::screens::top_drawer::tests::FakeNet;
        use std::sync::Arc;

        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let ops = Arc::new(FakeNet::new(true, false));
        let waker = Waker::new(|| {});
        let keeper = ops.keeper();
        keeper.refresh();
        assert!(keeper.wait_idle(std::time::Duration::from_secs(5)), "authoritative initial radio read");
        let worker = Arc::new(DrawerWorker::new(ops.clone(), keeper, waker.clone()));
        let env = Env { store: store.clone(), waker, net: worker.clone(), open_book: None };
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        let mut page = SettingsPage::new(&t, screen, store.clone(), WifiPage::new(env).opened());
        settle(&mut page, &t, screen); // Wait for the real initial radio probe before tapping an enabled start.
        draw(&mut page, &t, screen);

        let hostname = store.settings().hostname;
        let gate = ops.gated();
        let switch = page.control("ssh");
        tap(&mut page, &t, screen, switch);
        // The tap returns immediately; the worker thread is blocked on the gate.
        assert_eq!(page.page.net.ssh_pending, Some(true));
        assert!(page.busy() && !page.can_auto_turn());
        assert!(ops.calls().is_empty(), "SSH start runs off the UI thread");

        gate.send(()).unwrap();
        settle(&mut page, &t, screen);
        assert!(!page.busy() && page.page.net.ssh.running && page.page.net.ssh_pending.is_none());
        assert_eq!(ops.calls(), [format!("ssh start {hostname}")]);
        assert_eq!(store.settings().hostname, "verso-2", "claimed hostname is remembered");

        draw(&mut page, &t, screen);
        let switch = page.control("ssh");
        tap(&mut page, &t, screen, switch);
        assert_eq!(page.page.net.ssh_pending, Some(false));
        gate.send(()).unwrap();
        settle(&mut page, &t, screen);
        assert!(!page.busy() && !page.page.net.ssh.running && page.page.net.ssh_pending.is_none());
        assert_eq!(ops.calls(), [format!("ssh start {hostname}"), "ssh stop".into()]);
    }
    #[test]
    fn unsupported_launcher_shows_saved_automatic_preference_and_visible_reason_without_mutating_it() {
        use super::super::model::Kind;
        use crate::platform::wifi::{Keeper, tests::FakeRadio};
        let dir = tempfile::tempdir().unwrap();
        let keeper = std::sync::Arc::new(Keeper::new(FakeRadio::new(true), true).without_auto());
        let store = Store::at(dir.path().join("data")).with_wifi(keeper.clone());
        store.save_settings(&store.settings()).unwrap();
        let ops = std::sync::Arc::new(crate::screens::top_drawer::tests::FakeNet::new(false, false));
        *ops.bluetooth.lock().unwrap() = Some(false);
        let waker = crate::platform::Waker::new(|| {});
        let net =
            std::sync::Arc::new(crate::screens::top_drawer::DrawerWorker::new(ops, keeper.clone(), waker.clone()));
        net.probe();
        let probe_deadline = Instant::now() + std::time::Duration::from_secs(5);
        while net.busy() {
            assert!(Instant::now() < probe_deadline);
            std::thread::yield_now();
        }
        let connection_env = Env { store: store.clone(), waker, net, open_book: None };
        let path = store.root().join("settings.json");
        let before = std::fs::read(&path).unwrap();
        assert!(store.settings().wifi_auto && !keeper.auto() && !keeper.auto_available());
        for (w, h) in [(1080, 1440), (1440, 1080)] {
            let theme = Theme::for_dpi(300);
            let screen = Rect::new(0, 0, w, h);
            let mut page = WifiPage::new(connection_env.clone()).opened();
            let sections = page.sections();
            let policy = &sections.iter().find(|section| section.label == Some("Wi-Fi policy")).unwrap().rows;
            assert!(matches!(policy[0].kind, Kind::Switch { on: true }));
            assert!(!policy[0].enabled);
            assert!(matches!(policy[1].kind, Kind::Note));
            assert_eq!(policy[1].note.as_deref(), Some("Unavailable with this launcher · saved preference retained."));
            let mut toast = None;
            let mut forced = vec![];
            let mut redraw = false;
            let mut swipe = None;
            let mut cx = EventCx {
                theme: &theme,
                screen,
                now: Instant::now(),
                toast: &mut toast,
                forced: &mut forced,
                needs_redraw: &mut redraw,
                swipe: &mut swipe,
                battery: None,
                dark: false,
            };
            page.on_row("wifi_auto", RowEvent::Switch(false), &mut cx);
            let shown = SettingsPage::new(&theme, screen, store.clone(), page);
            assert!(shown.fit_errors(&theme, screen).is_empty(), "complete native text metrics fit every page");
            assert_eq!(std::fs::read(&path).unwrap(), before);
        }
        assert!(store.settings().wifi_auto && !keeper.auto());
        assert_eq!(keeper.snapshot().active_demands, 0);
    }
}
