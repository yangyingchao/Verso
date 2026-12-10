//! Top Drawer coordination: opens the drawer over the top screen, routes its
//! touches and events to the app, and keeps the Wi-Fi/SSH worker and the
//! drawer's tiles in step.

use std::sync::Arc;
use std::time::Instant;

use super::App;
use crate::platform::{Frontlight, RefreshMode, SleepRefusal, Update, Waker, wifi};
use crate::screens::TopDrawerBookAction;
use crate::screens::top_drawer::{self, DrawerEvent, DrawerWorker, NetOps, TopDrawer};
use crate::store::{AutoRotate, Store};
use crate::ui::gesture::{Direction, Gesture};
use crate::ui::widgets::Toast;

/// What the Top Drawer needs from the rest of Verso: settings, screens to
/// open, Wi-Fi, and a way to wake the UI when Wi-Fi or SSH finishes switching.
pub struct Services {
    pub store: Store,
    pub waker: Waker,
    pub net: Arc<dyn NetOps>,
    /// The store's keeper (`Store::wifi`); the app tells it about sleep.
    pub wifi: Arc<wifi::Keeper>,
}

impl Services {
    /// The device's controls. Wi-Fi is read now, in the background.
    pub fn device(store: Store, waker: Waker) -> Self {
        let wifi = store.wifi();
        wifi.set_waker(waker.clone());
        wifi.refresh();
        Self { store, waker, net: Arc::new(top_drawer::DeviceNet), wifi }
    }

    pub fn drawer_worker(&self) -> Arc<DrawerWorker> {
        Arc::new(DrawerWorker::new(self.net.clone(), self.wifi.clone(), self.waker.clone()))
    }
}

impl App {
    /// Routes a touch to the open drawer, or opens it on a swipe down from
    /// the top edge. False when the touch is the screen's.
    pub(super) fn drawer_takes(&mut self, g: Gesture) -> bool {
        if self.drawer.is_some() {
            self.drawer_gesture(g);
            return true;
        }
        if let Gesture::Swipe { dir: Direction::Down, from, .. } = g
            && from.y < self.theme.top_bar.max(self.canvas.bounds().h / 10)
            && self.stack.last().is_some_and(|s| s.allows_top_drawer())
        {
            // The screen saw this touch start: end it there without acting on it.
            self.with_screen(|screen, cx| screen.on_gesture(Gesture::Cancel(g.pos()), cx));
            self.open_drawer();
            return true;
        }
        false
    }

    /// Attaches a pre-built network/SSH worker (shared with screens created
    /// before `App` at startup).
    pub fn set_net(&mut self, net: Arc<DrawerWorker>) {
        self.net = Some(net);
    }

    /// Reads Wi-Fi and Bluetooth ahead of the first Top Drawer, so it opens
    /// with the tiles this device has.
    pub fn probe_net(&mut self) {
        let Some(services) = &self.services else { return };
        self.net.get_or_insert_with(|| services.drawer_worker()).probe();
    }

    /// Opens Settings (the list when `None`, or a specific page) with the
    /// app's shared network/SSH worker.
    pub(super) fn open_settings(&mut self, page: Option<crate::screens::settings::PageId>) {
        if let Some(caller) = self.stack.last_mut()
            && let Err(error) = caller.before_settings()
        {
            if !caller.owns_save_recovery() {
                self.toast = Some(Toast::new(error.to_string(), None, Instant::now()));
            }
            self.needs_redraw = true;
            return;
        }
        let Some(services) = &self.services else { return };
        let (store, waker) = (services.store.clone(), services.waker.clone());
        let net = self.net.get_or_insert_with(|| services.drawer_worker()).clone();
        // The KOReader import leaves out a book open under Settings.
        let open_book = self.relayout_state().open_book;
        let env = crate::screens::settings::Env { store, waker, net, open_book };
        let bounds = self.canvas.bounds();
        let screen = match page {
            None => crate::screens::settings::open_list(&self.theme, bounds, &env),
            Some(id) => id.open(&self.theme, bounds, &env),
        };
        self.cover_top();
        self.stack.push(screen);
        self.needs_redraw = true;
    }

    /// Reuse the existing Transfer owner from either Connections entry point.
    pub(super) fn open_transfer(&mut self) {
        self.drop_drawer();
        // Re-entry keeps the incumbent Session/server/code. Rendering
        // Connections never constructs a Transfer destination.
        if let Some(index) = self.stack.iter().rposition(|screen| screen.owns_transfer()) {
            self.stack.truncate(index + 1);
            self.with_screen(|screen, cx| {
                screen.on_return(cx);
                crate::screens::Action::None
            });
            return;
        }
        // As with Settings, caller-owned required-save recovery must be
        // visible if the transition is refused.
        if let Some(caller) = self.stack.last_mut()
            && let Err(error) = caller.before_settings()
        {
            if !caller.owns_save_recovery() {
                self.toast = Some(Toast::new(error.to_string(), None, Instant::now()));
            }
            self.needs_redraw = true;
            return;
        }
        let Some(services) = &self.services else {
            return;
        };
        let (store, waker) = (services.store.clone(), services.waker.clone());
        self.with_screen(|_, cx| {
            crate::screens::Action::Push(Box::new(crate::screens::transfer::TransferScreen::new(
                cx.theme, cx.screen, store, waker,
            )))
        });
    }

    /// Opens the Top Drawer over the top screen, unless a prompt is up.
    pub(super) fn open_drawer(&mut self) {
        if self.drawer.is_some()
            || self.asleep
            || self.exit_prompt.is_some()
            || self.usb_prompt.is_some()
            || !self.notices.is_empty()
        {
            return;
        }
        let Some(services) = &self.services else {
            log::warn!("Top Drawer: no services");
            return;
        };
        let net = self.net.get_or_insert_with(|| services.drawer_worker()).clone();
        // SSH is read here (no subprocess); Wi-Fi and Bluetooth in the background.
        net.read_ssh();
        net.probe();
        let net_state = net.state();
        let settings = services.store.settings();
        let configuration = services.store.drawer_configuration();
        let legacy = configuration.legacy_projection;
        let tiles = if legacy { settings.drawer_tiles.clone() } else { configuration.tiles };
        let book = self.stack.last().and_then(|s| s.top_drawer_book());
        if let Some(screen) = self.stack.last_mut() {
            screen.top_drawer_opened();
        }
        let now = Instant::now();
        self.drawer = Some(
            TopDrawer::new(
                &self.theme,
                self.canvas.bounds(),
                self.orientation,
                self.dark_mode(),
                self.frontlight,
                self.light_range,
                net_state,
                tiles,
                book,
                now,
            )
            .with_bluetooth_capability(&self.theme, services.store.has_bluetooth())
            .with_auto_rotate(&self.theme, services.store.has_accelerometer().then_some(self.auto_rotate))
            .with_page_animation(&self.theme, services.store.has_page_animation().then_some(settings.page_animation))
            .with_swap_page_buttons(
                &self.theme,
                services.store.has_page_buttons().then_some(settings.swap_page_buttons),
            )
            .with_sync(&self.theme, settings.progress_sync.on)
            .with_quick_controls(&self.theme, configuration.enabled)
            .with_legacy_projection(&self.theme, legacy),
        );
        if let Some(drawer) = &mut self.drawer {
            drawer.set_sync_busy(services.store.sync_started().is_some_and(|sync| {
                sync.waiting(crate::sync::service::Asker::Settings).is_some()
                    || sync.waiting(crate::sync::service::Asker::Drawer).is_some()
            }));
            drawer.set_wifi_policy(
                &self.theme,
                settings.wifi_auto,
                services.wifi.auto_available(),
                net.automatic_saving(),
            );
        }
        self.needs_redraw = true;
    }

    /// Closes the drawer back to the screen below and flashes the area it
    /// covered: the normal `Ui` pass leaves its ghost there, worst after
    /// `Fast` slider drags (#38).
    pub(super) fn close_drawer(&mut self) {
        if let Some(drawer) = self.drawer.take() {
            self.forced.push(Update { rect: drawer.rect(), mode: RefreshMode::Full });
            self.needs_redraw = true;
        }
        self.keep_light();
    }

    /// Closes the drawer without its flash, for a new screen, a full-screen
    /// refresh or sleep that repaints the whole screen anyway.
    pub(super) fn drop_drawer(&mut self) {
        if self.drawer.take().is_some() {
            self.needs_redraw = true;
        }
        self.keep_light();
    }

    /// Saves a light the drawer changed, once it closes (not on every
    /// slider step), where the hardware can't report it.
    fn keep_light(&mut self) {
        if !std::mem::take(&mut self.light_changed) {
            return;
        }
        let (Some(services), Some(light)) = (&self.services, self.frontlight) else { return };
        if !services.store.keeps_light() {
            return;
        }
        let kept = crate::store::KeptLight { brightness: light.brightness, warmth: light.warmth };
        if let Err(e) = services.store.update_settings(|s| s.light = Some(kept)) {
            log::error!("saving the light: {e:#}");
        }
    }

    fn drawer_gesture(&mut self, g: Gesture) {
        let Some(drawer) = &mut self.drawer else { return };
        let before = drawer.visual_state();
        let event = drawer.on_gesture(&g);
        if event.is_some() || drawer.visual_state() != before {
            self.needs_redraw = true;
        }
        let Some(event) = event else { return };
        match event {
            DrawerEvent::Sync => {
                self.close_drawer();
                self.sync_now();
            }
            DrawerEvent::Close => self.close_drawer(),
            DrawerEvent::CloseBook => {
                self.close_drawer();
                self.with_screen(|screen, cx| screen.on_top_drawer_book(TopDrawerBookAction::CloseBook, cx));
            }
            // The slider reports its value again on release: only a change
            // reaches powerd.
            DrawerEvent::Light(light) if self.frontlight != Some(light) => {
                self.frontlight = Some(light);
                self.light_request = Some(light);
                self.light_changed = true;
            }
            DrawerEvent::Light(_) => {}
            DrawerEvent::LightAndClose(light) => {
                // The same terminal vertical swipe restores the pre-touch command
                // before closing. Hardware acknowledgement remains platform-owned.
                if self.frontlight != Some(light) {
                    self.frontlight = Some(light);
                    self.light_request = Some(light);
                    self.light_changed = true;
                }
                self.close_drawer();
            }
            DrawerEvent::LightToggle => {
                let Some(light) = self.frontlight else { return };
                let level = if light.brightness > 0 {
                    // The icon switches it off: remember this level for it.
                    if let Some(services) = &self.services
                        && let Err(e) = services.store.update_settings(|s| s.frontlight_on = light.brightness)
                    {
                        log::error!("saving the light level: {e:#}");
                    }
                    0
                } else {
                    let saved = self.services.as_ref().map_or(0, |s| s.store.settings().frontlight_on);
                    let top = self.light_range.brightness;
                    if saved > 0 { saved.min(top) } else { top / 2 }
                };
                let light = Frontlight { brightness: level, warmth: light.warmth };
                self.frontlight = Some(light);
                self.light_request = Some(light);
                if let Some(drawer) = &mut self.drawer {
                    drawer.set_light_level(level);
                }
                self.needs_redraw = true;
            }
            DrawerEvent::Wifi(on) => {
                if let Some(net) = &mut self.net {
                    net.set_connection(top_drawer::Connection::Wifi, on, String::new());
                }
                self.sync_drawer();
            }
            DrawerEvent::Bluetooth(on) => {
                if let Some(net) = &mut self.net {
                    net.set_connection(top_drawer::Connection::Bluetooth, on, String::new());
                }
                self.sync_drawer();
            }
            DrawerEvent::Ssh(on) => {
                if let (Some(net), Some(services)) = (&mut self.net, &self.services) {
                    net.set_connection(top_drawer::Connection::Ssh, on, services.store.settings().hostname);
                }
                self.sync_drawer();
            }
            DrawerEvent::AutomaticWifi(on) => {
                if let (Some(net), Some(services)) = (&self.net, &self.services) {
                    let (net, store) = (net.clone(), services.store.clone());
                    self.with_screen(|_, cx| {
                        crate::screens::settings::select_automatic_wifi(&store, &net, on, cx);
                        crate::screens::Action::None
                    });
                }
                self.sync_drawer();
            }
            DrawerEvent::Transfer => {
                if self
                    .drawer
                    .as_ref()
                    .is_some_and(|drawer| drawer.net().wifi_pending.is_none() && drawer.net().ssh_pending.is_none())
                {
                    self.open_transfer();
                }
            }
            DrawerEvent::DarkMode(dark) => {
                self.drop_drawer();
                let Some(services) = &self.services else { return };
                if let Err(e) = services.store.update_settings(|s| s.dark_mode = dark) {
                    log::error!("saving dark mode: {e:#}");
                    self.toast = Some(Toast::new("Couldn't save dark mode", None, Instant::now()));
                    self.needs_redraw = true;
                    return;
                }
                self.switch_dark(dark);
            }
            DrawerEvent::PageAnimation(on) => {
                // The drawer stays open; an open book takes the setting
                // from the store (`Reader::sync_settings`).
                let Some(services) = &self.services else { return };
                if let Err(e) = services.store.update_settings(|s| s.page_animation = on) {
                    log::error!("saving page turn animation: {e:#}");
                    self.toast = Some(Toast::new("Couldn't save page turn animation", None, Instant::now()));
                    if let Some(drawer) = &mut self.drawer {
                        drawer.set_page_animation(!on);
                    }
                }
            }
            DrawerEvent::SwapPageButtons(on) => {
                // The drawer stays open; the next press reads the setting.
                let Some(services) = &self.services else { return };
                if let Err(e) = services.store.update_settings(|s| s.swap_page_buttons = on) {
                    log::error!("saving swap page buttons: {e:#}");
                    self.toast = Some(Toast::new("Couldn't save the page buttons", None, Instant::now()));
                    if let Some(drawer) = &mut self.drawer {
                        drawer.set_swap_page_buttons(!on);
                    }
                }
            }
            DrawerEvent::Orientation(orientation) => {
                let Some(services) = &self.services else { return };
                let store = services.store.clone();
                let previous = store.settings();
                self.with_screen(|_, cx| crate::screens::settings::select_orientation(&store, orientation, cx));
                if store.settings().orientation == orientation && store.settings().auto_rotate == AutoRotate::Off {
                    self.drawer_manual_rotation = true;
                    self.drawer_rotation_before = Some((previous.orientation, previous.auto_rotate));
                }
            }
            DrawerEvent::AutoRotate(mode) => {
                let Some(services) = &self.services else { return };
                let store = services.store.clone();
                self.with_screen(|_, cx| crate::screens::settings::select_auto_rotate(&store, mode, cx));
                if let Some(drawer) = &mut self.drawer {
                    drawer.set_auto_rotate(self.auto_rotate);
                }
            }
            DrawerEvent::Refresh => {
                self.drop_drawer();
                self.refresh_all(RefreshMode::Full);
            }
            DrawerEvent::Sleep => {
                self.drop_drawer();
                if self.services.as_ref().is_some_and(|s| s.store.updates().keeping_awake()) {
                    // powerd would ignore the request.
                    self.on_sleep_refused(SleepRefusal::KeptAwake);
                } else {
                    self.sleep_request = true;
                }
            }
            DrawerEvent::Exit => {
                self.drop_drawer();
                self.request_exit();
            }
            DrawerEvent::Report => {
                self.close_drawer();
                let Some(services) = &self.services else { return };
                if self.report.is_none() {
                    let data = services.store.root();
                    self.report = Some(crate::report::Building::start(data, services.waker.clone()));
                }
                self.needs_redraw = true;
            }
            DrawerEvent::Settings => {
                self.drop_drawer();
                self.open_settings(None);
            }
            DrawerEvent::About => {
                self.drop_drawer();
                // Straight over the open book, so the figures reflect it.
                self.open_settings(Some(crate::screens::settings::PageId::About));
            }
        }
    }

    /// Same Service action/deduplication and admitted authorization as Settings.
    fn sync_now(&mut self) {
        if self.terminal_notice.as_ref().is_some_and(|(sync, _)| *sync) {
            self.terminal_notice = None;
        }
        use crate::sync::service::{Ask, Asker};
        let Some(services) = &self.services else { return };
        let config = services.store.settings().progress_sync;
        let message = if !config.on {
            "Progress sync is Off"
        } else if !config.has_login() {
            "Set up progress sync in Settings first"
        } else {
            let sync = services.store.sync();
            if !sync.available() {
                "Progress sync is unavailable"
            } else {
                sync.set_waker(services.waker.clone());
                self.syncing = Some(sync.ask(Asker::Drawer, Ask::SyncNow));
                self.needs_redraw = true;
                return;
            }
        };
        self.toast = Some(Toast::new(message, None, Instant::now()));
        self.needs_redraw = true;
    }

    /// The Sync tile's result, as a toast; Settings' answers stay for it. A
    /// pull for the open book goes to the reader (`take_pulls`).
    pub(super) fn finish_sync(&mut self) {
        if self.terminal_notice.is_some() {
            return;
        }
        let (Some(id), Some(services)) = (self.syncing, &self.services) else { return };
        let Some(result) = services.store.sync().answer(id) else { return };
        self.syncing = None;
        let message = match result {
            Ok(()) => "Synced".to_owned(),
            Err(e) => e.to_string(),
        };
        self.terminal_notice = Some((true, Toast::new(message, None, Instant::now())));
        self.needs_redraw = true;
    }

    /// Takes the worker's latest Wi-Fi/SSH state: into the open drawer,
    /// failures as a toast, a newly claimed SSH name into the settings, and
    /// a Bluetooth radio found into the store (for the Top Drawer editor).
    pub(super) fn sync_drawer(&mut self) {
        let Some(net) = &self.net else { return };
        let now = Instant::now();
        net.poll_recovery();
        let state = net.state();
        if state.finished != self.net_seen {
            self.net_seen = state.finished;
            if let Some(services) = &self.services {
                services.store.remember_hostname(state.ssh.hostname.as_deref());
                if state.bluetooth.is_some() {
                    services.store.set_has_bluetooth();
                }
            }
        }
        if let Some(drawer) = &mut self.drawer {
            if let Some(services) = &self.services {
                let busy = services.store.sync_started().is_some_and(|sync| {
                    sync.waiting(crate::sync::service::Asker::Settings).is_some()
                        || sync.waiting(crate::sync::service::Asker::Drawer).is_some()
                });
                self.needs_redraw |= drawer.set_sync_busy(busy);
            }
            if let Some(services) = &self.services {
                self.needs_redraw |= drawer.set_wifi_policy(
                    &self.theme,
                    services.store.settings().wifi_auto,
                    services.wifi.auto_available(),
                    net.automatic_saving(),
                );
            }
            if drawer.net() != &state {
                drawer.set_net(&self.theme, state, now);
                self.needs_redraw = true;
            }
        }
    }

    /// Runs the drawer's timer: Wi-Fi and SSH states it polls while open.
    pub(super) fn drawer_tick(&mut self, now: Instant) {
        if let (Some(drawer), Some(net)) = (&mut self.drawer, &self.net)
            && drawer.deadline().is_some_and(|d| now >= d)
        {
            if drawer.on_tick(now, net) {
                self.needs_redraw = true;
            }
            if let Some(services) = &self.services {
                services.store.remember_hostname(drawer.net().ssh.hostname.as_deref());
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::tests::*;
    use super::*;
    use crate::platform::DeviceInfo;
    use crate::screens::{Action, EventCx};
    use crate::ui::theme::Theme;
    use crate::ui::widget::DrawCx;
    use std::time::Duration;
    use std::{cell::Cell, rc::Rc};

    /// A screen that counts what reaches it and can ask for the drawer.
    struct Under {
        allows: bool,
        taps: Rc<Cell<usize>>,
        cancels: Rc<Cell<usize>>,
        swipes: Rc<Cell<usize>>,
        open_on_tap: bool,
    }
    impl Screen for Under {
        fn draw(&mut self, cx: &mut DrawCx) {
            cx.canvas.fill(0xcc);
        }
        fn on_gesture(&mut self, g: Gesture, _: &mut EventCx) -> Action {
            match g {
                Gesture::Tap(_) if self.open_on_tap => return Action::OpenTopDrawer,
                Gesture::Tap(_) => self.taps.set(self.taps.get() + 1),
                Gesture::Cancel(_) => self.cancels.set(self.cancels.get() + 1),
                Gesture::Swipe { .. } => self.swipes.set(self.swipes.get() + 1),
                _ => {}
            }
            Action::None
        }
        fn allows_top_drawer(&self) -> bool {
            self.allows
        }
        fn can_auto_turn(&self) -> bool {
            true
        }
    }
    pub(in crate::app) struct DrawerApp {
        pub app: App,
        taps: Rc<Cell<usize>>,
        cancels: Rc<Cell<usize>>,
        swipes: Rc<Cell<usize>>,
        ops: Arc<top_drawer::tests::FakeNet>,
        pub store: Store,
        _dir: tempfile::TempDir,
    }
    pub(in crate::app) fn drawer_app(allows: bool, open_on_tap: bool) -> DrawerApp {
        let (taps, cancels, swipes) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let info =
            DeviceInfo { name: "test".into(), width: 600, height: 800, dpi: 150, color: crate::gfx::ColorMode::Gray8 };
        let under = Under { allows, taps: taps.clone(), cancels: cancels.clone(), swipes: swipes.clone(), open_on_tap };
        let mut app = App::new(&info, Theme::for_dpi(150), Box::new(under));
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        let ops = Arc::new(top_drawer::tests::FakeNet::new(false, false));
        app.set_services(Services {
            store: store.clone(),
            waker: Waker::new(|| {}),
            net: ops.clone(),
            wifi: ops.keeper(),
        });
        app.frame();
        DrawerApp { app, taps, cancels, swipes, ops, store, _dir: dir }
    }
    fn swipe(app: &mut App, from: crate::geom::Point, to: crate::geom::Point) {
        app.on_gesture(Gesture::Down(from));
        app.on_gesture(Gesture::Move(to));
        let dir = if to.y > from.y { Direction::Down } else { Direction::Up };
        app.on_gesture(Gesture::Swipe { dir, from, to });
    }
    fn tile(app: &App, kind: top_drawer::Tile) -> crate::geom::Point {
        let drawer = app.drawer.as_ref().expect("drawer open");
        if kind == top_drawer::Tile::Settings {
            return drawer.settings_rect().unwrap().center();
        }
        let i = drawer.tile_kinds().iter().position(|&k| k == kind).unwrap();
        drawer.layout().tiles[i].center()
    }
    fn settle(app: &mut App) {
        let started = Instant::now();
        while app.net.as_ref().is_some_and(|n| n.busy()) {
            assert!(started.elapsed() < Duration::from_secs(10), "worker finishes");
            std::thread::sleep(Duration::from_millis(5));
        }
        app.on_background();
    }
    use crate::geom::Point;

    #[test]
    fn top_edge_swipe_down_opens_the_drawer_and_cancels_the_touch_below() {
        let mut d = drawer_app(true, false);
        // The zone is the larger of the top bar and a tenth of the screen.
        let zone = d.app.theme.top_bar.max(80);
        swipe(&mut d.app, Point::new(300, zone + 5), Point::new(300, 500));
        assert!(d.app.drawer.is_none(), "below the top edge it's an ordinary swipe");
        assert_eq!(d.swipes.get(), 1);
        swipe(&mut d.app, Point::new(300, zone - 5), Point::new(300, 500));
        assert!(d.app.drawer.is_some());
        assert_eq!((d.cancels.get(), d.swipes.get()), (1, 1), "the screen sees its touch cancelled");
        let updates = d.app.frame();
        let panel = d.app.drawer.as_ref().unwrap().rect();
        assert!(!updates.is_empty() && updates.iter().all(|u| u.mode == RefreshMode::Ui), "{updates:?}");
        assert!(updates.iter().all(|u| u.rect.y < panel.bottom() + 32), "only the drawer area changes");
        // Touches on the drawer stay there; a tap below closes it without reaching the screen.
        let status = d.app.drawer.as_ref().unwrap().layout().status.center().y;
        tap(&mut d.app, Point::new(300, status));
        assert!(d.app.drawer.is_some());
        tap(&mut d.app, Point::new(300, 780));
        assert!(d.app.drawer.is_none());
        assert_eq!(d.taps.get(), 0);
        assert_eq!(
            d.app.frame(),
            vec![Update { rect: panel, mode: RefreshMode::Full }],
            "closing flashes only the drawer's area"
        );
        tap(&mut d.app, Point::new(300, 780));
        assert_eq!(d.taps.get(), 1);
        // Swipe up on the drawer closes it too.
        swipe(&mut d.app, Point::new(300, 10), Point::new(300, 400));
        swipe(&mut d.app, Point::new(300, 200), Point::new(300, 10));
        assert!(d.app.drawer.is_none());
    }

    #[test]
    fn screens_and_prompts_can_keep_the_drawer_closed() {
        let mut d = drawer_app(false, false);
        swipe(&mut d.app, Point::new(300, 10), Point::new(300, 500));
        assert!(d.app.drawer.is_none(), "this screen's state doesn't allow it");
        assert_eq!(d.swipes.get(), 1);
        let mut d = drawer_app(true, true);
        d.app.on_usb(true);
        swipe(&mut d.app, Point::new(300, 10), Point::new(300, 500));
        assert!(d.app.drawer.is_none(), "the USB prompt comes first");
        d.app.on_usb(false);
        // A screen can ask for the drawer (the battery tap).
        tap(&mut d.app, Point::new(300, 600));
        assert!(d.app.drawer.is_some());
        // Prompts that appear draw and take touches above it.
        d.app.on_usb(true);
        tap(&mut d.app, Point::new(300, 100));
        assert!(d.app.usb_prompt.is_none(), "the tap dismissed the USB prompt");
        assert!(d.app.drawer.is_some(), "and didn't reach the drawer");
        assert!(d.app.on_text_input(&TextInput::Insert("q".into())), "typing doesn't reach the screen below");
        assert!(d.app.on_text_input(&TextInput::Dismiss));
        assert!(d.app.drawer.is_none());
    }

    #[test]
    fn sleep_closes_the_drawer_and_a_late_frontlight_reading_fills_it() {
        let mut d = drawer_app(true, true);
        tap(&mut d.app, Point::new(300, 600));
        assert!(d.app.drawer.as_ref().unwrap().layout().sliders.is_empty(), "no reading yet");
        d.app.set_initial_frontlight(Some(Frontlight { brightness: 9, warmth: Some(4) }));
        assert_eq!(d.app.drawer.as_ref().unwrap().layout().sliders.len(), 2);
        // Dragging light reaches the hardware.
        let row = d.app.drawer.as_ref().unwrap().layout().sliders[0];
        let viewport = crate::ui::layout::ReferenceViewport::new(d.app.canvas.bounds());
        let reference = d.app.theme.with_reference(viewport);
        let target = row.right() - reference.px(32.);
        let p = Point::new(target - reference.px(16.), row.center().y);
        d.app.on_gesture(Gesture::Down(p));
        let light = d.app.light_request().expect("light changed");
        assert!(light.brightness > 9 && light.warmth == Some(4), "{light:?}");
        assert_eq!(d.app.frontlight, Some(light));
        d.app.on_gesture(Gesture::Tap(p));
        assert_eq!(d.app.light_request(), None, "the same level on release isn't sent again");
        d.app.on_sleep();
        assert!(d.app.drawer.is_none());
        d.app.on_wake();
        assert!(d.app.drawer.is_none());
        assert_eq!(d.store.settings().light, None, "a light the hardware reports isn't kept");
    }

    #[test]
    fn vertical_slider_rollback_queues_the_original_device_command_before_dismissal() {
        let mut d = drawer_app(true, true);
        let original = Frontlight { brightness: 9, warmth: Some(4) };
        d.app.set_initial_frontlight(Some(original));
        tap(&mut d.app, Point::new(300, 600));
        let row = d.app.drawer.as_ref().unwrap().layout().sliders[0];
        let t = d.app.theme.with_reference(crate::ui::layout::ReferenceViewport::new(d.app.canvas.bounds()));
        let p = Point::new(row.right() - t.px(48.), row.center().y);
        d.app.on_gesture(Gesture::Down(p));
        assert_ne!(d.app.light_request(), Some(original));
        d.app.on_gesture(Gesture::Swipe { dir: Direction::Up, from: p, to: Point::new(p.x, 0) });
        assert!(d.app.drawer.is_none());
        assert_eq!(d.app.frontlight, Some(original));
        assert_eq!(
            d.app.light_request(),
            Some(original),
            "the existing platform owner receives rollback, not a simulated acknowledgement"
        );
        assert_eq!((d.taps.get(), d.swipes.get()), (0, 0));
    }

    #[test]
    fn closing_the_drawer_keeps_the_light_where_the_hardware_cant_report_it() {
        let mut d = drawer_app(true, true);
        let store = d.store.clone().with_keeps_light(true);
        d.app.set_services(Services {
            store: store.clone(),
            waker: Waker::new(|| {}),
            net: d.ops.clone(),
            wifi: d.ops.keeper(),
        });
        d.app.set_initial_frontlight(Some(Frontlight { brightness: 9, warmth: Some(4) }));
        tap(&mut d.app, Point::new(300, 600));
        let row = d.app.drawer.as_ref().unwrap().layout().sliders[0];
        let viewport = crate::ui::layout::ReferenceViewport::new(d.app.canvas.bounds());
        let reference = d.app.theme.with_reference(viewport);
        let target = row.right() - reference.px(32.);
        let p = Point::new(target - reference.px(16.), row.center().y);
        d.app.on_gesture(Gesture::Down(p));
        d.app.on_gesture(Gesture::Tap(p));
        assert_eq!(store.settings().light, None, "not saved while the drawer is open");
        let light = d.app.frontlight.unwrap();
        d.app.on_sleep();
        let kept = crate::store::KeptLight { brightness: light.brightness, warmth: Some(4) };
        assert_eq!(store.settings().light, Some(kept));
    }

    #[test]
    fn auto_rotate_waits_for_lift_off_keeps_its_side_and_locks_from_the_drawer() {
        use crate::platform::Edge;
        use top_drawer::{Tile, TileState};
        let mut d = drawer_app(true, true);
        let store = d.store.clone().with_accelerometer(true);
        d.app.services.as_mut().unwrap().store = store.clone();
        store.update_settings(|s| s.auto_rotate = AutoRotate::All).unwrap();
        d.app.set_auto_rotate(AutoRotate::All);
        // A turn during a touch is applied after lift-off, and isn't saved.
        let p = Point::new(10, 10);
        d.app.on_gesture(Gesture::Down(p));
        d.app.on_turned(Orientation::Landscape);
        assert!(d.app.prepare_orientation().is_none());
        d.app.on_gesture(Gesture::End(p));
        assert_eq!(d.app.prepare_orientation().map(|(o, _)| o), Some(Orientation::Landscape));
        d.app.set_orientation(Orientation::Landscape);
        assert_eq!(store.settings().orientation, Orientation::Portrait);
        // The tile reads Auto and is on; Off in the panel saves where the
        // screen is.
        tap(&mut d.app, Point::new(300, 600));
        let view = |d: &DrawerApp| {
            let (state, _, _, sub) = d.app.drawer.as_ref().unwrap().tile_view(Tile::Orientation);
            (state, sub.into_owned())
        };
        assert_eq!(view(&d), (TileState::On, "Auto".to_owned()));
        let p = tile(&d.app, Tile::Orientation);
        tap(&mut d.app, p);
        let open_panel = |d: &mut DrawerApp| {
            tap(&mut d.app, Point::new(300, 600));
            let p = tile(&d.app, Tile::Orientation);
            tap(&mut d.app, p);
        };
        let pick = |d: &mut DrawerApp, mode| {
            let at = d.app.drawer.as_ref().unwrap().auto_rotate_choice(mode).unwrap().center();
            tap(&mut d.app, at);
        };
        pick(&mut d, AutoRotate::Off);
        let settings = store.settings();
        assert_eq!((settings.auto_rotate, settings.orientation), (AutoRotate::Off, Orientation::Landscape));
        assert_eq!(d.app.auto_rotate_request(), Some(false));
        assert_eq!(view(&d), (TileState::Off, String::new()));
        d.app.on_turned(Orientation::Portrait);
        assert!(d.app.prepare_orientation().is_none(), "off: turns are ignored");
        // Portrait turns a landscape screen upright at once, and seeding a
        // flipped held orientation goes straight there in a single relayout.
        pick(&mut d, AutoRotate::Portrait);
        assert_eq!((store.settings().auto_rotate, d.app.auto_rotate_request()), (AutoRotate::Portrait, Some(true)));
        assert_eq!(view(&d), (TileState::On, "Auto".to_owned()));
        assert_eq!(d.app.orientation_request, Some(Orientation::Portrait));
        d.app.seed_held(Some(Orientation::PortraitFlipped));
        assert_eq!(d.app.prepare_orientation().map(|(o, _)| o), Some(Orientation::PortraitFlipped));
        d.app.set_orientation(Orientation::PortraitFlipped);
        d.app.on_turned(Orientation::Landscape);
        assert!(d.app.prepare_orientation().is_none(), "lying on one side stays portrait");
        // Sleep drops `held`, so switching Portrait -> All after waking
        // doesn't rotate from a stale pre-sleep reading.
        d.app.on_sleep();
        d.app.on_wake();
        open_panel(&mut d);
        pick(&mut d, AutoRotate::All);
        assert!(d.app.prepare_orientation().is_none(), "sleep cleared held");
        // Switching back to Portrait, then Landscape turns sideways at once
        // and ignores portrait sensor turns.
        pick(&mut d, AutoRotate::Portrait);
        d.app.on_turned(Orientation::Portrait);
        assert_eq!(d.app.prepare_orientation().map(|(o, _)| o), Some(Orientation::Portrait));
        d.app.set_orientation(Orientation::Portrait);
        assert!(d.app.drawer.as_ref().unwrap().rotation_is_open());
        pick(&mut d, AutoRotate::Landscape);
        assert_eq!(view(&d), (TileState::On, "Auto".to_owned()));
        assert_eq!(d.app.prepare_orientation().map(|(o, _)| o), Some(Orientation::Landscape));
        d.app.set_orientation(Orientation::Landscape);
        d.app.on_turned(Orientation::PortraitFlipped);
        assert!(d.app.prepare_orientation().is_none(), "landscape ignores portrait turns");
        // A sensor turn keeps the panel open. All follows the way it's held
        // now, without restarting the sensor.
        d.app.on_turned(Orientation::Portrait);
        assert!(d.app.drawer.as_ref().unwrap().rotation_is_open());
        pick(&mut d, AutoRotate::All);
        assert_eq!(d.app.auto_rotate_request(), None);
        assert_eq!(d.app.prepare_orientation().map(|(o, _)| o), Some(Orientation::Portrait));
        d.app.set_orientation(Orientation::Portrait);
        // A manual choice turns it off and saves that orientation.
        assert!(d.app.drawer.as_ref().unwrap().rotation_is_open());
        let left = d.app.drawer.as_ref().unwrap().rotation_arrow(Edge::Left).unwrap();
        tap(&mut d.app, left.center());
        let settings = store.settings();
        assert_eq!((settings.auto_rotate, settings.orientation), (AutoRotate::Off, Orientation::LandscapeFlipped));
        assert_eq!(d.app.auto_rotate_request(), Some(false));
        assert_eq!(d.app.orientation_request, Some(Orientation::LandscapeFlipped));
    }

    #[test]
    fn drawer_actions_refresh_lock_orientation_close_settings_and_switch_direct_wifi() {
        use top_drawer::Tile;
        let mut d = drawer_app(true, true);
        tap(&mut d.app, Point::new(300, 600));
        settle(&mut d.app);
        assert_eq!(d.app.drawer.as_ref().unwrap().net().wifi, Some(false), "Wi-Fi read in the background");
        assert!(!d.store.has_bluetooth(), "no radio");
        let p = tile(&d.app, Tile::Refresh);
        tap(&mut d.app, p);
        assert!(d.app.drawer.is_none());
        assert_eq!(d.app.frame(), vec![Update { rect: Rect::new(0, 0, 600, 800), mode: RefreshMode::Full }]);
        // A configured individual Wi-Fi emits direct radio intent through the
        // shared worker, without rewriting the Automatic preference.
        d.store.update_settings(|s| s.drawer_tiles = vec![Tile::Wifi, Tile::Orientation, Tile::Refresh]).unwrap();
        tap(&mut d.app, Point::new(300, 600));
        settle(&mut d.app);
        let p = tile(&d.app, Tile::Wifi);
        let automatic = d.store.settings().wifi_auto;
        tap(&mut d.app, p);
        settle(&mut d.app);
        assert_eq!(d.ops.calls(), ["wifi true"]);
        assert_eq!(d.app.drawer.as_ref().unwrap().net().wifi, Some(true));
        assert_eq!(d.store.settings().wifi_auto, automatic);
        assert_eq!(d.app.drawer.as_ref().unwrap().net().wifi_pending, None);
        // Orientation opens the rotation panel; an arrow saves the choice
        // and asks for the turn. ▲ only closes the drawer.
        let p = tile(&d.app, Tile::Orientation);
        tap(&mut d.app, p);
        assert!(d.app.drawer.is_some());
        assert!(d.app.drawer.as_ref().unwrap().auto_rotate_choice(AutoRotate::Off).is_none(), "no sensor, no choice");
        let up = d.app.drawer.as_ref().unwrap().rotation_arrow(crate::platform::Edge::Bottom).unwrap();
        tap(&mut d.app, up.center());
        assert!(d.app.drawer.is_some());
        d.app.close_drawer();
        assert_eq!(d.app.orientation_request, Some(Orientation::PortraitFlipped));
        d.app.orientation_request = None;
        tap(&mut d.app, Point::new(300, 600));
        tap(&mut d.app, p);
        let left = d.app.drawer.as_ref().unwrap().rotation_arrow(crate::platform::Edge::Left).unwrap();
        tap(&mut d.app, left.center());
        assert!(d.app.drawer.is_some());
        d.app.close_drawer();
        assert_eq!(d.app.orientation_request, Some(Orientation::Landscape));
        assert_eq!(d.store.settings().orientation, Orientation::Landscape);
        d.app.orientation_request = None;
        // Settings opens over the screen.
        tap(&mut d.app, Point::new(300, 600));
        let p = tile(&d.app, Tile::Settings);
        tap(&mut d.app, p);
        assert!(d.app.drawer.is_none());
        assert_eq!(d.app.stack.len(), 2);
        d.app.apply(crate::screens::Action::Pop);
        assert!(d.app.drawer.is_none(), "root Close returns directly to the original screen");
        // A reading that finds Bluetooth tells the store, for the editor.
        *d.ops.bluetooth.lock().unwrap() = Some(false);
        d.app.probe_net();
        settle(&mut d.app);
        assert!(d.store.has_bluetooth());
    }

    #[test]
    fn ssh_tile_starts_the_server_with_the_saved_name_and_failures_show() {
        use top_drawer::Tile;
        let mut d = drawer_app(true, true);
        let mut settings = d.store.settings();
        settings.developer = true;
        settings.hostname = "reader".into();
        // The drawer shows the saved tiles, in their order.
        settings.drawer_tiles = vec![Tile::Refresh, Tile::Ssh, Tile::Settings];
        // A preceding eligible feature establishes actual radio On.
        d.app.services.as_ref().unwrap().wifi.turn_on();
        settle(&mut d.app);
        d.store.save_settings(&settings).unwrap();
        *d.ops.calls.lock().unwrap() = Vec::new();
        tap(&mut d.app, Point::new(300, 600));
        settle(&mut d.app);
        assert_eq!(d.app.drawer.as_ref().unwrap().tile_kinds(), [Tile::Refresh, Tile::Ssh]);
        let p = tile(&d.app, Tile::Ssh);
        tap(&mut d.app, p);
        settle(&mut d.app);
        assert!(d.ops.calls().iter().any(|call| call == "ssh start reader"));
        assert!(d.app.drawer.as_ref().unwrap().net().ssh.running);
        d.ops.fail_stop.store(true, std::sync::atomic::Ordering::SeqCst);
        tap(&mut d.app, p);
        settle(&mut d.app);
        assert!(d.app.connection_recovery.is_some(), "a failed stop has persistent actionable recovery");
        assert!(
            d.app
                .net
                .as_ref()
                .unwrap()
                .failures()
                .iter()
                .any(|f| f.connection == crate::screens::top_drawer::Connection::Ssh
                    && f.message == "Couldn't stop SSH"
                    && !f.acknowledged)
        );
        assert!(d.app.drawer.as_ref().unwrap().net().ssh.running);
    }

    #[test]
    fn sleep_exit_and_report_tiles_close_the_drawer_and_ask_for_their_actions() {
        use top_drawer::Tile;
        let mut d = drawer_app(true, true);
        let mut settings = d.store.settings();
        settings.drawer_tiles = vec![Tile::Sleep, Tile::Exit, Tile::Report, Tile::Settings];
        d.store.save_settings(&settings).unwrap();
        let open_and_tap = |d: &mut DrawerApp, kind: Tile| {
            tap(&mut d.app, Point::new(300, 600));
            let p = tile(&d.app, kind);
            tap(&mut d.app, p);
            assert!(d.app.drawer.is_none(), "{kind:?} closes the drawer");
        };
        // Sleep asks the platform once, after the frame that closed the drawer.
        open_and_tap(&mut d, Tile::Sleep);
        assert!(d.app.take_sleep_request());
        assert!(!d.app.take_sleep_request());
        // While a download keeps the Kindle awake powerd would ignore it.
        let updates = d.store.updates();
        updates.set_keeping_awake(true);
        open_and_tap(&mut d, Tile::Sleep);
        assert!(!d.app.take_sleep_request());
        assert_eq!(d.app.toast.take().unwrap().text, "Can't sleep while an update downloads");
        updates.set_keeping_awake(false);
        d.app.on_sleep_refused(SleepRefusal::KeptAwake);
        assert_eq!(d.app.toast.take().unwrap().text, "Can't sleep while Keep awake is on");
        // Exit asks nothing by default, even with SSH running.
        d.app.services.as_mut().unwrap().net = Arc::new(top_drawer::tests::FakeNet::new(false, true));
        open_and_tap(&mut d, Tile::Exit);
        assert!(d.app.exit_prompt.is_none() && d.app.wants_exit());
        assert!(d.app.exit_feedback);
        d.app.exit = false;
        d.app.exit_feedback = false;
        // With Confirm before exiting on it asks about a running SSH server…
        d.store.save_settings(&crate::store::Settings { confirm_exit: true, ..d.store.settings() }).unwrap();
        open_and_tap(&mut d, Tile::Exit);
        assert!(d.app.exit_prompt.as_ref().is_some_and(|p| p.ssh) && !d.app.wants_exit());
        assert!(d.app.on_text_input(&TextInput::Dismiss));
        // …or else just to confirm, whose first button exits.
        d.app.services.as_mut().unwrap().net = d.ops.clone();
        open_and_tap(&mut d, Tile::Exit);
        assert!(d.app.exit_prompt.as_ref().is_some_and(|p| !p.ssh) && !d.app.wants_exit());
        let exit = Point::new(300, 800 - d.app.theme.mm(24.0) + d.app.theme.button_h / 2);
        tap(&mut d.app, exit);
        assert!(d.app.wants_exit() && !d.app.stop_ssh_on_exit);
        d.app.exit = false;
        d.app.exit_feedback = false;
        // A finished report says where it went.
        d.app.report = Some(crate::report::Building::done(Ok("report-20261201-120000.txt".into())));
        assert!(d.app.busy());
        d.app.on_background();
        assert!(d.app.report.is_none());
        assert_eq!(d.app.terminal_notice.take().unwrap().1.text, "Report saved: report-20261201-120000.txt");
        // One that finishes during sleep waits for the wake, so its toast is seen.
        d.app.report = Some(crate::report::Building::done(Ok("report-20261201-120100.txt".into())));
        d.app.on_sleep();
        d.app.on_background();
        assert!(d.app.report.is_some() && d.app.toast.is_none());
        d.app.on_wake();
        assert!(d.app.report.is_none());
        assert_eq!(d.app.terminal_notice.take().unwrap().1.text, "Report saved: report-20261201-120100.txt");
    }

    #[test]
    fn popping_tells_the_screen_below_and_the_drawer_tells_the_screen_it_covers() {
        struct Lower {
            returns: Rc<Cell<usize>>,
            covered: Rc<Cell<usize>>,
            /// What `set_covered` heard last.
            under: Rc<Cell<Option<bool>>>,
        }
        impl Screen for Lower {
            fn draw(&mut self, _: &mut DrawCx) {}
            fn on_gesture(&mut self, g: Gesture, _: &mut EventCx) -> Action {
                if matches!(g, Gesture::Tap(_)) { Action::Push(Box::new(Upper)) } else { Action::None }
            }
            fn allows_top_drawer(&self) -> bool {
                true
            }
            fn top_drawer_opened(&mut self) {
                self.covered.set(self.covered.get() + 1);
            }
            fn on_return(&mut self, _: &mut EventCx) {
                self.returns.set(self.returns.get() + 1);
            }
            fn set_covered(&mut self, covered: bool) {
                self.under.set(Some(covered));
            }
        }
        struct Upper;
        impl Screen for Upper {
            fn draw(&mut self, _: &mut DrawCx) {}
            fn on_gesture(&mut self, g: Gesture, _: &mut EventCx) -> Action {
                if matches!(g, Gesture::Tap(_)) { Action::Pop } else { Action::None }
            }
        }
        let (returns, covered) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let info =
            DeviceInfo { name: "test".into(), width: 600, height: 800, dpi: 150, color: crate::gfx::ColorMode::Gray8 };
        let under = Rc::new(Cell::new(None));
        let lower = Lower { returns: returns.clone(), covered: covered.clone(), under: under.clone() };
        let mut app = App::new(&info, Theme::for_dpi(150), Box::new(lower));
        let dir = tempfile::tempdir().unwrap();
        let ops = Arc::new(top_drawer::tests::FakeNet::new(false, false));
        let store = Store::at(dir.path().to_path_buf());
        // The drawer reads its tiles as it opens, so the opt-in About tile
        // has to be chosen before the swipe below.
        store
            .save_settings(&crate::store::Settings {
                drawer_tiles: vec![top_drawer::Tile::About, top_drawer::Tile::Settings],
                ..store.settings()
            })
            .unwrap();
        app.set_services(Services {
            store: store.clone(),
            waker: Waker::new(|| {}),
            net: ops.clone(),
            wifi: ops.keeper(),
        });
        tap(&mut app, Point::new(300, 400));
        assert_eq!((app.stack.len(), returns.get(), under.get()), (2, 0, Some(true)));
        tap(&mut app, Point::new(300, 400));
        assert_eq!((app.stack.len(), returns.get()), (1, 1));
        app.after_present();
        assert_eq!((covered.get(), under.get()), (0, Some(false)));
        swipe(&mut app, Point::new(300, 5), Point::new(300, 500));
        assert!(app.drawer.is_some());
        assert_eq!(covered.get(), 1);
        // Frames drawn under the drawer say so.
        app.after_present();
        assert_eq!(under.get(), Some(true));
        // The About tile goes straight over the screen below rather than
        // replacing it: the drawer closes, the screen underneath hears it is
        // covered, and the About page opens on its own, without the list.
        under.set(None);
        let p = tile(&app, top_drawer::Tile::About);
        tap(&mut app, p);
        assert!(app.drawer.is_none(), "the About tile closes the drawer");
        assert_eq!((app.stack.len(), under.get()), (2, Some(true)), "over the covered screen");
        let about = crate::screens::settings::PageId::About;
        assert_eq!(app.stack.last().unwrap().name(), about.title());
        assert_eq!(app.relayout_state().settings, [crate::screens::settings::SettingsScreen::Page(about)]);
        // And Back from it returns to that screen, with nothing in between.
        let back = {
            let t = &app.theme;
            Point::new(t.margin + t.target / 2 - t.mm(2.0), t.top_bar / 2)
        };
        tap(&mut app, back);
        assert_eq!((app.stack.len(), returns.get()), (1, 2));
        app.after_present();
        assert_eq!(under.get(), Some(false), "which is showing again");
        // Close from a nested page resumes only the entry screen, once.
        app.open_settings(None);
        app.open_settings(Some(crate::screens::settings::PageId::Reading));
        app.open_settings(Some(crate::screens::settings::PageId::TapZones));
        app.frame();
        tap(&mut app, Point::new(553, 37));
        assert_eq!((app.stack.len(), returns.get()), (1, 3));
        assert!(app.drawer.is_none() && !app.wants_exit());
    }

    #[test]
    fn fixed_home_header_dispatches_book_navigation_without_search() {
        use crate::screens::TopDrawerBook;
        struct InBook {
            closed: Rc<Cell<usize>>,
            searched: Rc<Cell<usize>>,
        }
        impl Screen for InBook {
            fn draw(&mut self, _: &mut DrawCx) {}
            fn on_gesture(&mut self, _: Gesture, _: &mut EventCx) -> Action {
                Action::None
            }
            fn allows_top_drawer(&self) -> bool {
                true
            }
            fn top_drawer_book(&self) -> Option<TopDrawerBook> {
                Some(TopDrawerBook { title: "Ender's Game".into(), searchable: true })
            }
            fn on_top_drawer_book(&mut self, action: TopDrawerBookAction, _: &mut EventCx) -> Action {
                match action {
                    TopDrawerBookAction::CloseBook => self.closed.set(self.closed.get() + 1),
                    TopDrawerBookAction::Search => self.searched.set(self.searched.get() + 1),
                }
                Action::None
            }
        }
        let (closed, searched) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let info = DeviceInfo {
            name: "test".into(),
            width: 1272,
            height: 1696,
            dpi: 300,
            color: crate::gfx::ColorMode::Gray8,
        };
        let screen = InBook { closed: closed.clone(), searched: searched.clone() };
        let mut app = App::new(&info, Theme::for_dpi(300), Box::new(screen));
        let dir = tempfile::tempdir().unwrap();
        let ops = Arc::new(top_drawer::tests::FakeNet::new(false, false));
        app.set_services(Services {
            store: Store::at(dir.path().to_path_buf()),
            waker: Waker::new(|| {}),
            net: ops.clone(),
            wifi: ops.keeper(),
        });
        // The header is identical for every caller. Search remains in Reader
        // Menu; Home dispatches the required-save navigation owner.
        swipe(&mut app, Point::new(636, 20), Point::new(636, 900));
        assert_eq!(app.drawer.as_ref().unwrap().tile_kinds(), crate::store::DRAWER_TILES);
        let back = app.drawer.as_ref().unwrap().back_rect().expect("in-book back button").center();
        tap(&mut app, back);
        assert!(app.drawer.is_none());
        assert_eq!((closed.get(), searched.get()), (1, 0));
    }

    #[test]
    fn dark_mode_tile_saves_relayouts_and_ignores_failed_save() {
        use top_drawer::Tile;
        let mut d = drawer_app(true, true);
        tap(&mut d.app, Point::new(300, 600));
        let p = tile(&d.app, Tile::DarkMode);
        tap(&mut d.app, p);
        assert!(d.app.drawer.is_none());
        assert!(d.store.settings().dark_mode);
        assert!(d.app.canvas.is_dark());
        assert_eq!(d.app.frame(), vec![Update { rect: Rect::new(0, 0, 600, 800), mode: RefreshMode::Full }]);
        let landscape =
            DeviceInfo { name: "test".into(), width: 800, height: 600, dpi: 150, color: crate::gfx::ColorMode::Gray8 };
        d.app.relayout(&landscape, Orientation::Landscape, |_, _| {
            vec![Box::new(Under {
                allows: true,
                taps: d.taps.clone(),
                cancels: d.cancels.clone(),
                swipes: d.swipes.clone(),
                open_on_tap: true,
            })]
        });
        assert!(d.app.canvas.is_dark(), "dark polarity survives relayout");

        // A failed settings save leaves polarity unchanged and shows a toast.
        let settings_path = d._dir.path().join("settings.json");
        std::fs::remove_file(&settings_path).unwrap();
        std::fs::create_dir_all(settings_path.join("block-rename")).unwrap();
        tap(&mut d.app, Point::new(300, 600));
        let p = tile(&d.app, Tile::DarkMode);
        tap(&mut d.app, p);
        assert!(d.app.canvas.is_dark(), "failed save leaves dark mode on");
        assert!(d.app.toast.is_some(), "failed save reports toast");
    }

    #[test]
    fn setting_tiles_save_and_keep_the_drawer_open() {
        use top_drawer::Tile;
        let mut d = drawer_app(true, true);
        let store = d.store.clone().with_page_animation(true).with_page_buttons(true);
        store
            .update_settings(|s| s.drawer_tiles = vec![Tile::PageAnimation, Tile::SwapPageButtons, Tile::Settings])
            .unwrap();
        d.app.set_services(Services {
            store: store.clone(),
            waker: Waker::new(|| {}),
            net: d.ops.clone(),
            wifi: d.ops.keeper(),
        });
        tap(&mut d.app, Point::new(300, 600));
        let p = tile(&d.app, Tile::PageAnimation);
        tap(&mut d.app, p);
        assert!(d.app.drawer.is_some() && store.settings().page_animation);
        tap(&mut d.app, p);
        assert!(!store.settings().page_animation);
        let p = tile(&d.app, Tile::SwapPageButtons);
        tap(&mut d.app, p);
        assert!(d.app.drawer.is_some() && store.settings().swap_page_buttons);
    }

    /// Conditional Sync is kept in configuration without dispatching a future
    /// remote lifecycle from the redesigned drawer.
    #[test]
    fn archive_recovery_notice_preserves_all_nine_valid_runtime_widgets() {
        use top_drawer::Tile;
        let mut d = drawer_app(true, true);
        let tiles = vec![
            Tile::DarkMode,
            Tile::Orientation,
            Tile::Connections,
            Tile::Refresh,
            Tile::Wifi,
            Tile::Ssh,
            Tile::Sleep,
            Tile::Exit,
            Tile::Report,
        ];
        d.store.update_settings(|s| s.drawer_tiles = tiles.clone()).unwrap();
        std::fs::create_dir(d.store.root().join("settings.drawer-v1.original.json")).unwrap();
        let before = std::fs::read(d.store.root().join("settings.json")).unwrap();
        let configuration = d.store.drawer_configuration();
        assert!(configuration.compatibility.is_some());
        assert!(!configuration.legacy_projection);
        tap(&mut d.app, Point::new(300, 600));
        assert_eq!(d.app.drawer.as_ref().unwrap().tile_kinds(), tiles);
        assert_eq!(std::fs::read(d.store.root().join("settings.json")).unwrap(), before);
    }

    #[test]
    fn conditional_sync_retains_configuration_and_restores_the_manual_action() {
        use top_drawer::{Tile, TileState};
        let mut d = drawer_app(true, true);
        d.store.update_settings(|s| s.drawer_tiles = vec![Tile::Sync, Tile::Refresh, Tile::Orientation]).unwrap();
        tap(&mut d.app, Point::new(300, 600));
        assert!(!d.app.drawer.as_ref().unwrap().tile_kinds().contains(&Tile::Sync));
        d.app.close_drawer();
        d.store.update_settings(|s| s.progress_sync.on = true).unwrap();
        tap(&mut d.app, Point::new(300, 600));
        assert_ne!(d.app.drawer.as_ref().unwrap().tile_view(Tile::Sync).0, TileState::Unavailable);
        let p = tile(&d.app, Tile::Sync);
        tap(&mut d.app, p);
        assert!(d.app.drawer.is_none());
        assert!(d.app.syncing.is_none());
        assert!(d.app.toast.as_ref().unwrap().text.contains("Set up"));
        assert!(d.store.settings().drawer_tiles.contains(&Tile::Sync));
    }

    #[test]
    fn dark_mode_wait_freezes_canvas_and_commits_on_reply_timeout_sleep_or_relayout() {
        use top_drawer::Tile;
        struct WaitingScreen {
            waiting: Rc<Cell<bool>>,
            calls: Rc<std::cell::RefCell<Vec<bool>>>,
        }
        impl Screen for WaitingScreen {
            fn draw(&mut self, cx: &mut DrawCx) {
                cx.canvas.fill(0xcc);
            }
            fn on_gesture(&mut self, _: Gesture, _: &mut EventCx) -> Action {
                Action::None
            }
            fn allows_top_drawer(&self) -> bool {
                true
            }
            fn set_dark(&mut self, dark: bool, _: &mut EventCx) {
                self.calls.borrow_mut().push(dark);
            }
            fn waiting_for_dark(&self) -> bool {
                self.waiting.get()
            }
        }
        let info =
            DeviceInfo { name: "test".into(), width: 600, height: 800, dpi: 150, color: crate::gfx::ColorMode::Gray8 };
        let waiting = Rc::new(Cell::new(true));
        let calls = Rc::new(std::cell::RefCell::new(Vec::new()));
        let mut app = App::new(
            &info,
            Theme::for_dpi(150),
            Box::new(WaitingScreen { waiting: waiting.clone(), calls: calls.clone() }),
        );
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        let ops = Arc::new(top_drawer::tests::FakeNet::new(false, false));
        app.set_services(Services {
            store: store.clone(),
            waker: Waker::new(|| {}),
            net: ops.clone(),
            wifi: ops.keeper(),
        });
        app.frame();
        let light_pixels = app.canvas.raw().to_vec();

        // 1. Reply arriving within 500 ms commits cleanly.
        swipe(&mut app, Point::new(300, 5), Point::new(300, 500));
        settle(&mut app);
        let p = tile(&app, Tile::DarkMode);
        tap(&mut app, p);
        assert_eq!(*calls.borrow(), [true]);
        assert!(app.busy() && app.deadline().is_some());
        assert!(!app.canvas.is_dark(), "canvas stays light while waiting");
        assert!(app.frame().is_empty(), "closing the drawer must not draw a light frame during the wait");
        assert_eq!(app.canvas.raw(), light_pixels.as_slice(), "canvas pixels stay untouched during wait");
        waiting.set(false);
        app.on_background();
        assert!(app.canvas.is_dark() && !app.busy());
        assert_eq!(app.frame(), vec![Update { rect: Rect::new(0, 0, 600, 800), mode: RefreshMode::Full }]);

        // 2. Timeout (500 ms) commits canvas.dark even while screen still waits.
        waiting.set(true);
        swipe(&mut app, Point::new(300, 5), Point::new(300, 500));
        let p = tile(&app, Tile::DarkMode);
        tap(&mut app, p);
        let due = app.dark_pending.expect("wait started").1;
        assert!(app.canvas.is_dark()); // still dark while switching back to light
        app.on_tick(due);
        assert!(app.dark_pending.is_none() && !app.canvas.is_dark());
        assert_eq!(app.frame(), vec![Update { rect: Rect::new(0, 0, 600, 800), mode: RefreshMode::Full }]);

        // 3. Sleep mid-wait cancels wait and commits canvas.dark immediately.
        swipe(&mut app, Point::new(300, 5), Point::new(300, 500));
        let p = tile(&app, Tile::DarkMode);
        tap(&mut app, p);
        assert!(app.dark_pending.is_some());
        app.on_sleep();
        assert!(app.dark_pending.is_none() && app.canvas.is_dark());
        app.on_wake();

        // 4. Orientation preparation mid-wait cancels wait and commits canvas.dark immediately.
        swipe(&mut app, Point::new(300, 5), Point::new(300, 500));
        let p = tile(&app, Tile::DarkMode);
        tap(&mut app, p);
        assert!(app.dark_pending.is_some());
        app.orientation_request = Some(Orientation::Landscape);
        assert_eq!(app.prepare_orientation(), Some((Orientation::Landscape, RelayoutState::default())));
        assert!(app.dark_pending.is_none() && !app.canvas.is_dark());
    }

    #[test]
    fn dark_mode_broadcasts_across_stack_without_waiting_on_buried_screens() {
        use top_drawer::Tile;
        struct Stacked {
            calls: Rc<std::cell::RefCell<Vec<bool>>>,
            waiting: bool,
            allows: bool,
        }
        impl Screen for Stacked {
            fn draw(&mut self, _: &mut DrawCx) {}
            fn on_gesture(&mut self, _: Gesture, _: &mut EventCx) -> Action {
                Action::None
            }
            fn allows_top_drawer(&self) -> bool {
                self.allows
            }
            fn set_dark(&mut self, dark: bool, _: &mut EventCx) {
                self.calls.borrow_mut().push(dark);
            }
            fn waiting_for_dark(&self) -> bool {
                self.waiting
            }
        }
        let info =
            DeviceInfo { name: "test".into(), width: 600, height: 800, dpi: 150, color: crate::gfx::ColorMode::Gray8 };
        let buried = Rc::new(std::cell::RefCell::new(Vec::new()));
        let top = Rc::new(std::cell::RefCell::new(Vec::new()));
        let mut app = App::new(
            &info,
            Theme::for_dpi(150),
            Box::new(Stacked { calls: buried.clone(), waiting: true, allows: false }),
        );
        app.push_screen(Box::new(Stacked { calls: top.clone(), waiting: false, allows: true }));
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        let ops = Arc::new(top_drawer::tests::FakeNet::new(false, false));
        app.set_services(Services { store, waker: Waker::new(|| {}), net: ops.clone(), wifi: ops.keeper() });
        app.frame();
        swipe(&mut app, Point::new(300, 5), Point::new(300, 500));
        let p = tile(&app, Tile::DarkMode);
        tap(&mut app, p);
        assert_eq!(*buried.borrow(), [true], "buried screen receives set_dark");
        assert_eq!(*top.borrow(), [true]);
        assert!(app.dark_pending.is_none() && app.canvas.is_dark(), "does not wait on buried screen");
    }

    #[test]
    fn a_battery_change_redraws_only_a_screen_or_drawer_that_shows_it() {
        /// Like the Reader with no overlay: its bars keep their reading.
        struct Bare;
        impl Screen for Bare {
            fn draw(&mut self, _: &mut DrawCx) {}
            fn on_gesture(&mut self, _: Gesture, _: &mut EventCx) -> Action {
                Action::None
            }
            fn allows_top_drawer(&self) -> bool {
                true
            }
            fn shows_live_battery(&self) -> bool {
                false
            }
        }
        let battery = |percent| Some(crate::platform::Battery { percent, charging: false });
        // The Library header and the other screens show it by default.
        let mut d = drawer_app(true, true);
        d.app.set_battery(battery(80));
        assert!(d.app.needs_redraw);
        d.app.frame();
        d.app.set_battery(battery(80));
        assert!(!d.app.needs_redraw, "an unchanged reading");
        d.app.push_screen(Box::new(Bare));
        d.app.frame();
        d.app.set_battery(battery(79));
        assert!(!d.app.needs_redraw);
        assert_eq!(d.app.battery, battery(79), "kept for the next frame");
        swipe(&mut d.app, Point::new(300, 5), Point::new(300, 500));
        assert!(d.app.drawer.is_some());
        d.app.frame();
        d.app.set_battery(battery(78));
        assert!(d.app.needs_redraw, "the Top Drawer shows it");
    }

    #[test]
    fn drawer_ignores_noop_gestures_but_keeps_press_and_cancel_feedback() {
        use top_drawer::Tile;
        let mut d = drawer_app(true, true);
        tap(&mut d.app, Point::new(300, 600));
        d.app.frame();
        // Down outside the drawer changes nothing visually.
        d.app.on_gesture(Gesture::Down(Point::new(300, 780)));
        assert!(!d.app.needs_redraw);
        assert!(d.app.frame().is_empty());
        // Down on a tile shows immediate Fast pressed feedback; Cancel clears it.
        let p = tile(&d.app, Tile::Refresh);
        d.app.on_gesture(Gesture::Down(p));
        assert!(d.app.needs_redraw);
        assert!(d.app.frame().iter().any(|u| u.mode == RefreshMode::Fast));
        d.app.on_gesture(Gesture::Cancel(p));
        assert!(d.app.needs_redraw);
        assert!(d.app.frame().iter().any(|u| u.mode == RefreshMode::Ui));
    }

    #[test]
    fn open_settings_covers_underneath_and_marks_redraw() {
        struct Covered(Rc<Cell<bool>>, Rc<Cell<usize>>, Rc<Cell<bool>>);
        impl Screen for Covered {
            fn draw(&mut self, cx: &mut DrawCx) {
                cx.canvas.fill(0xff);
            }
            fn on_gesture(&mut self, g: Gesture, _: &mut EventCx) -> Action {
                if matches!(g, Gesture::Tap(_)) { Action::OpenSettings(None) } else { Action::None }
            }
            fn set_covered(&mut self, covered: bool) {
                self.0.set(covered);
            }
            fn before_settings(&mut self) -> anyhow::Result<()> {
                self.1.set(self.1.get() + 1);
                anyhow::ensure!(!self.2.get(), "Required caller save failed");
                Ok(())
            }
        }
        let covered = Rc::new(Cell::new(false));
        let barriers = Rc::new(Cell::new(0));
        let blocked = Rc::new(Cell::new(true));
        let mut d = drawer_app(true, false);
        d.app.push_screen(Box::new(Covered(covered.clone(), barriers.clone(), blocked.clone())));
        d.app.frame();
        assert!(!d.app.needs_redraw && !covered.get());
        d.app.on_gesture(Gesture::Tap(Point::new(300, 400)));
        assert_eq!(d.app.stack.len(), 2, "failed required save retains the caller");
        assert!(!covered.get());
        assert_eq!(barriers.get(), 1);
        blocked.set(false);
        d.app.on_gesture(Gesture::Tap(Point::new(300, 400)));
        assert_eq!(barriers.get(), 2);
        assert!(covered.get(), "opening Settings covers the screen underneath");
        assert!(d.app.needs_redraw, "opening Settings schedules a redraw");
        assert_eq!(d.app.stack.len(), 3);
    }
    #[test]
    fn drawer_settings_pending_request_is_shared_and_repeat_taps_are_inert() {
        use crate::sync::{
            Direction as SyncDirection,
            service::{Ask, Asker, tests::setup_with},
        };
        let gate = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
        let blocked = gate.clone();
        let t = setup_with(
            Some(SyncDirection::Manual),
            Box::new(move |_, _, _| {
                let (lock, wake) = &*blocked;
                let mut ready = lock.lock().unwrap();
                while !*ready {
                    ready = wake.wait(ready).unwrap();
                }
                Ok(None)
            }),
        );
        let mut d = drawer_app(true, true);
        let store = d.store.clone().with_sync(t.service.clone());
        store
            .update_settings(|s| {
                s.progress_sync = t.config.lock().unwrap().clone();
                s.drawer_tiles = vec![top_drawer::Tile::Sync, top_drawer::Tile::Refresh, top_drawer::Tile::Orientation];
            })
            .unwrap();
        d.app.set_services(Services { store, waker: Waker::new(|| {}), net: d.ops.clone(), wifi: d.ops.keeper() });
        let settings_id = t.service.ask(Asker::Settings, Ask::SyncNow);
        d.app.sync_now();
        assert_eq!(d.app.syncing, Some(settings_id), "one shared request");
        d.app.open_drawer();
        assert_eq!(d.app.drawer.as_ref().unwrap().tile_view(top_drawer::Tile::Sync).0, top_drawer::TileState::Pending);
        let point = tile(&d.app, top_drawer::Tile::Sync);
        tap(&mut d.app, point);
        assert!(d.app.drawer.is_some(), "pending tap cannot dispatch");
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        t.service.wait_idle();
        d.app.finish_sync();
        assert_eq!(t.service.answer(settings_id), Some(Ok(())), "Drawer consumption keeps Settings result");
    }

    use crate::sync::{
        Direction as SyncDirection, SyncError,
        service::{Ask, Asker, tests::setup_with},
    };
    #[test]
    fn drawer_sync_uses_settings_service_for_manual_automatic_failures_and_cancel() {
        for direction in [SyncDirection::Manual, SyncDirection::Automatic] {
            let mut d = drawer_app(true, true);
            let t = setup_with(Some(direction), Box::new(|_, _, _| Ok(None)));
            let store = d.store.clone().with_sync(t.service.clone());
            store.update_settings(|s| s.progress_sync = t.config.lock().unwrap().clone()).unwrap();
            d.app.set_services(Services { store, waker: Waker::new(|| {}), net: d.ops.clone(), wifi: d.ops.keeper() });
            d.app.sync_now();
            t.service.wait_idle();
            d.app.finish_sync();
            assert_eq!(d.app.terminal_notice.as_ref().unwrap().1.text, "Synced");
            t.fake.set_error(Some(SyncError::Unauthorized));
            d.app.sync_now();
            t.service.wait_idle();
            d.app.finish_sync();
            assert!(d.app.terminal_notice.as_ref().unwrap().1.text.to_lowercase().contains("password"));
            t.fake.set_error(Some(SyncError::Network("synthetic offline".into())));
            d.app.sync_now();
            t.service.wait_idle();
            d.app.finish_sync();
            assert!(d.app.terminal_notice.as_ref().unwrap().1.text.contains("synthetic offline"));
            t.fake.set_error(None);
            t.service.cancel();
            d.app.sync_now();
            t.service.wait_idle();
            d.app.finish_sync();
            assert_eq!(d.app.terminal_notice.as_ref().unwrap().1.text, "Synced");
            assert!(t.service.waiting(Asker::Drawer).is_none());
            assert!(t.service.waiting(Asker::Settings).is_none());
            let _ = Ask::SyncNow;
        }
    }
}

#[cfg(test)]
mod refinement_tests {
    use super::*;
    use crate::geom::Point;
    use crate::platform::{Edge, Orientation};
    #[test]
    fn dismissing_a_child_consumes_the_tap_and_closes_the_whole_drawer() {
        let mut d = super::tests::drawer_app(true, true);
        for rotation in [true, false] {
            d.app.open_drawer();
            let drawer = d.app.drawer.as_mut().unwrap();
            if rotation {
                drawer.open_rotation();
            } else {
                drawer.open_connections();
            }
            let p = Point::new(300, 780);
            assert!(!drawer.rect().contains(p));
            // The underlying screen opens a drawer on any tap.
            d.app.on_gesture(Gesture::Down(p));
            d.app.on_gesture(Gesture::Tap(p));
            assert!(d.app.drawer.is_none());
            d.app.on_gesture(Gesture::Down(p));
            d.app.on_gesture(Gesture::Tap(p));
            assert!(d.app.drawer.is_some());
            d.app.drawer.as_mut().unwrap().open_connections();
            assert!(d.app.on_text_input(&crate::platform::TextInput::Dismiss));
            assert!(d.app.drawer.is_none());
        }
    }
    #[test]
    fn manual_direction_keeps_panel_until_application_and_recovers_failures() {
        let mut d = super::tests::drawer_app(true, true);
        d.app.open_drawer();
        d.app.drawer.as_mut().unwrap().open_rotation();
        let hit = d.app.drawer.as_ref().unwrap().rotation_arrow(Edge::Left).unwrap().center();
        d.app.on_gesture(Gesture::Down(hit));
        d.app.on_gesture(Gesture::Tap(hit));
        assert!(d.app.drawer.as_ref().unwrap().rotation_is_open());
        assert_eq!(d.app.prepare_orientation().map(|x| x.0), Some(Orientation::Landscape));
        d.app.orientation_failed();
        assert!(d.app.drawer.as_ref().unwrap().rotation_is_open());
        assert_eq!(d.store.settings().orientation, Orientation::Portrait);
        assert_eq!(d.app.orientation, Orientation::Portrait);
        let path = d.store.root().join("settings.json.tmp");
        std::fs::create_dir(&path).unwrap();
        d.app.on_gesture(Gesture::Down(hit));
        d.app.on_gesture(Gesture::Tap(hit));
        assert!(d.app.prepare_orientation().is_none());
        assert!(d.app.drawer.as_ref().unwrap().rotation_is_open());
        std::fs::remove_dir(path).unwrap();
        d.app.on_gesture(Gesture::Cancel(Point::default()));
    }
}

#[cfg(test)]
mod transfer_reentry_tests {
    use super::*;
    use crate::screens::{Action, EventCx, Screen};
    struct Owned(bool);
    impl Screen for Owned {
        fn owns_transfer(&self) -> bool {
            self.0
        }
        fn draw(&mut self, _: &mut crate::ui::widget::DrawCx) {}
        fn on_gesture(&mut self, _: Gesture, _: &mut EventCx) -> Action {
            Action::None
        }
    }
    #[test]
    fn transfer_reentry_reuses_existing_session_owner_without_restoring_drawer() {
        let info = crate::platform::DeviceInfo {
            name: "test".into(),
            width: 600,
            height: 800,
            dpi: 150,
            color: crate::gfx::ColorMode::Gray8,
        };
        let mut app = App::new(&info, crate::ui::theme::Theme::for_dpi(150), Box::new(Owned(false)));
        app.stack.push(Box::new(Owned(true)));
        let depth = app.stack.len();
        app.stack.push(Box::new(Owned(false)));
        app.open_transfer();
        assert_eq!(app.stack.len(), depth);
        assert!(app.stack.last().unwrap().owns_transfer());
        app.apply(crate::screens::Action::Pop);
        assert!(app.drawer.is_none());
        assert_eq!(app.stack.len(), depth - 1);
    }
}

#[cfg(test)]
mod transfer_save_barrier_tests {
    use super::*;
    use crate::screens::{Action, EventCx, Screen};
    struct RequiredRecovery;
    impl Screen for RequiredRecovery {
        fn settings_layer(&self) -> crate::screens::SettingsLayer {
            crate::screens::SettingsLayer::Blocked
        }
        fn draw(&mut self, _: &mut crate::ui::widget::DrawCx) {}
        fn on_gesture(&mut self, _: Gesture, _: &mut EventCx) -> Action {
            Action::None
        }
        fn before_settings(&mut self) -> anyhow::Result<()> {
            anyhow::bail!("required save failed")
        }
        fn owns_save_recovery(&self) -> bool {
            true
        }
    }
    #[test]
    fn close_settings_checks_covered_layers_before_unwinding() {
        let mut d = super::tests::drawer_app(true, true);
        d.app.open_settings(None);
        d.app.open_settings(Some(crate::screens::settings::PageId::Reading));
        d.app.open_settings(None);
        d.app.open_settings(Some(crate::screens::settings::PageId::Reading));
        d.app.apply(Action::CloseSettings);
        assert_eq!(d.app.stack.len(), 3, "stop at the nearest settings entry");
        d.app.stack.insert(2, Box::new(RequiredRecovery));
        d.app.apply(Action::CloseSettings);
        assert_eq!(d.app.stack.len(), 4, "no partial pop across a blocked page");
    }
    #[test]
    fn grouped_transfer_required_save_failure_exposes_incumbent_reader_recovery() {
        let mut d = super::tests::drawer_app(true, true);
        d.app.push_screen(Box::new(RequiredRecovery));
        d.app.open_drawer();
        d.app.drawer.as_mut().unwrap().open_connections();
        let depth = d.app.stack.len();
        d.app.open_transfer();
        assert!(d.app.drawer.is_none(), "required-save recovery is not covered by Connections");
        assert_eq!(d.app.stack.len(), depth, "no Transfer/session starts before required save");
        assert!(d.app.toast.is_none(), "caller retains its existing recovery UI");
    }
}

impl App {
    pub(super) fn poll_connection_failure(&mut self) {
        let Some(net) = &self.net else { return };
        let failures = net.failures();
        if self
            .connection_recovery
            .as_ref()
            .is_some_and(|(id, _)| !failures.iter().any(|f| f.id == *id && !f.acknowledged))
        {
            self.connection_recovery = None;
            self.needs_redraw = true;
        }
        if self.stack.iter().any(|s| s.owns_save_recovery())
            || self.exit_prompt.is_some()
            || self.usb_prompt.is_some()
            || !self.notices.is_empty()
            || self.connection_recovery.is_some()
        {
            return;
        }
        if let Some(failure) = failures.iter().find(|f| !f.acknowledged) {
            let (title, body) = failure.recovery_copy();
            if let Some(mut view) = crate::ui::widgets::recovery::Recovery::new(
                self.canvas.bounds(),
                &self.theme,
                &mut self.text,
                &title,
                &body,
                0,
                "Later",
            ) {
                view.buttons[1].label = "Connections".into();
                self.connection_recovery = Some((failure.id, view));
                self.needs_redraw = true;
            }
        }
    }
    pub(super) fn connection_gesture(&mut self, g: &Gesture) -> bool {
        let Some((id, view)) = &mut self.connection_recovery else { return false };
        if let Some(choice) = view.gesture(g) {
            if let Some(net) = &self.net {
                net.acknowledge_failure(*id);
            }
            self.connection_recovery = None;
            if choice == 1 {
                self.open_settings(Some(crate::screens::settings::PageId::Wifi));
            }
        }
        self.needs_redraw = true;
        true
    }
}

#[cfg(test)]
mod terminal_priority_tests {
    use super::*;
    #[test]
    fn independent_report_and_sync_failures_are_delivered_one_at_a_time() {
        let mut d = super::tests::drawer_app(true, true);
        let fixture =
            crate::sync::service::tests::setup_with(Some(crate::sync::Direction::Manual), Box::new(|_, _, _| Ok(None)));
        let store = d.store.clone().with_sync(fixture.service.clone());
        store.update_settings(|s| s.progress_sync = fixture.config.lock().unwrap().clone()).unwrap();
        d.app.services.as_mut().unwrap().store = store;
        fixture.fake.set_error(Some(crate::sync::SyncError::Network("synthetic offline".into())));
        d.app.sync_now();
        fixture.service.wait_idle();
        let waiting = d.app.syncing;
        d.app.report = Some(crate::report::Building::done(Err(anyhow::anyhow!("synthetic report failure"))));
        d.app.on_background();
        assert!(d.app.terminal_notice.as_ref().unwrap().1.text.contains("problem report"));
        assert_eq!(d.app.syncing, waiting);
        d.app.toast = Some(Toast::new("unrelated screen result", None, Instant::now()));
        assert!(d.app.terminal_notice.as_ref().unwrap().1.text.contains("problem report"));
        d.app.terminal_notice = None;
        d.app.on_background();
        assert!(d.app.terminal_notice.as_ref().unwrap().1.text.contains("synthetic offline"));
        assert!(d.app.syncing.is_none());
    }
}

#[cfg(test)]
mod connection_evidence_tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn actual_connectivity_owner_retains_two_services_and_presents_sequential_recovery() {
        use crate::screens::top_drawer::{Connection, tests::FakeNet};
        use std::sync::{Arc, atomic::Ordering};
        let mut d = super::tests::drawer_app(true, false);
        let ops = Arc::new(FakeNet::new(true, true));
        ops.fail_stop.store(true, Ordering::SeqCst);
        let keeper = ops.keeper();
        keeper.refresh();
        assert!(keeper.wait_idle(Duration::from_secs(5)));
        d.app.set_services(Services {
            store: d.store.clone(),
            waker: Waker::new(|| {}),
            net: ops,
            wifi: keeper.clone(),
        });
        d.app.set_net(d.app.services.as_ref().unwrap().drawer_worker());
        assert!(d.app.net.as_ref().unwrap().set_connection(Connection::Ssh, false, String::new()));
        let deadline = Instant::now() + Duration::from_secs(5);
        while d.app.net.as_ref().unwrap().busy() {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        keeper.service_failure("File transfer cleanup failed. Retry cleanup there; restart Verso if blocked.");
        d.app.on_background();
        assert_eq!(d.app.net.as_ref().unwrap().failures().len(), 2);
        for index in 0..2 {
            d.app.refresh_all(RefreshMode::Ui);
            d.app.frame();
            d.app.after_present();
            let heading = d.app.connection_recovery.as_ref().unwrap().1.areas[0];
            let pixels = d.app.canvas.gray_data();
            let ink = (heading.y..heading.bottom())
                .flat_map(|y| (heading.x..heading.right()).map(move |x| pixels[(y * 600 + x) as usize]))
                .filter(|&p| p < 128)
                .count();
            assert!(
                ink > 10,
                "actual App recovery must paint its heading, not silently reject the reference-scaled typography"
            );
            if let Some(out) = std::env::var_os("VERSO_I4FA_EVIDENCE") {
                let out = std::path::PathBuf::from(out);
                std::fs::create_dir_all(&out).unwrap();
                crate::gfx::save_gray_png(
                    &out.join(format!("connectivity-{index}.png")),
                    600,
                    800,
                    d.app.canvas.gray_data(),
                )
                .unwrap();
                let failures=d.app.net.as_ref().unwrap().failures().into_iter().map(|f|serde_json::json!({"id":f.id,"service":f.connection.name(),"cause":f.message,"acknowledged":f.acknowledged})).collect::<Vec<_>>();
                std::fs::write(
                    out.join(format!("connectivity-{index}.json")),
                    serde_json::to_vec_pretty(&failures).unwrap(),
                )
                .unwrap();
            }
            let (id, view) = d.app.connection_recovery.as_ref().expect("one actionable failure");
            let id = *id;
            let later = view.buttons[0].hit_rect().center();
            d.app.on_gesture(Gesture::Down(later));
            d.app.on_gesture(Gesture::Tap(later));
            d.app.on_background();
            assert!(d.app.net.as_ref().unwrap().failures().iter().any(|f| f.id == id && f.acknowledged));
        }
        assert!(d.app.connection_recovery.is_none());
        assert_eq!(
            d.app.net.as_ref().unwrap().failures().len(),
            2,
            "acknowledgement never clears unresolved service state"
        );
    }
}
