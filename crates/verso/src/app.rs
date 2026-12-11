//! The app: owns the canvas and the screen stack, turns gestures and timers
//! into redraws, and works out which parts of the display to refresh.
//!
//! App-wide overlays draw in fixed z-order over the active screen: `TopDrawer`,
//! queued startup `Notice`s (rollback, what's new, untested model), `UsbPrompt`,
//! `ExitPrompt` (only with Confirm before exiting on) and `Toast`. `fast_debt` queues areas last refreshed with
//! `RefreshMode::Fast` (1-bit DU) for an automatic `Ui` pass once the finger
//! lifts. Live orientation changes save screens via `prepare_orientation`, drop
//! the old stack so workers stop cleanly, and rebuild from `RelayoutState`.

use std::time::{Duration, Instant};

use crate::geom::Rect;
use crate::gfx::{Canvas, HAlign, IconRenderer, TextRenderer};
use crate::platform::{
    Battery, DarkRefresh, DeviceInfo, Frontlight, KeyAction, LightRange, Orientation, RefreshMode, SleepRefusal,
    TextInput, TurnDirection, Update,
};
use crate::screens::prompts::{ExitChoice, ExitPrompt};
use crate::screens::top_drawer::{DrawerWorker, TopDrawer};
use crate::screens::untested::UntestedSheet;
use crate::screens::update::{RollbackSheet, WhatsNewSheet};
use crate::screens::{Action, EventCx, RelayoutState, Screen, SleepArt};
use crate::store::{AutoRotate, SleepBackground};
use crate::ui::damage::{self, FrameDiff};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK2, PAPER, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::Toast;

mod drawer;
mod sync_conflict;
pub use drawer::Services;

const DARK_SWITCH_WAIT: Duration = Duration::from_millis(500);

/// A sheet shown once over whatever screen is open, until OK.
pub enum Notice {
    /// Why the launcher went back to this version.
    Rollback(Box<RollbackSheet>),
    /// What changed since the version before an update.
    WhatsNew(Box<WhatsNewSheet>),
    /// This Kindle model hasn't been tested yet.
    Untested(Box<UntestedSheet>),
}

impl Notice {
    fn draw(&mut self, cx: &mut DrawCx) {
        match self {
            Self::Rollback(sheet) => sheet.draw(cx),
            Self::WhatsNew(sheet) => sheet.draw(cx),
            Self::Untested(sheet) => sheet.draw(cx),
        }
    }

    fn deadline(&self) -> Option<Instant> {
        match self {
            Self::Rollback(s) => s.deadline(),
            Self::WhatsNew(s) => s.deadline(),
            _ => None,
        }
    }
    fn tick(&mut self, cx: &mut EventCx) {
        match self {
            Self::Rollback(s) => s.tick(cx),
            Self::WhatsNew(s) => s.tick(cx),
            _ => {}
        }
    }
    /// True when dismissed.
    fn on_gesture(&mut self, g: &Gesture, cx: &mut EventCx, mode: crate::store::PaginationSwipe) -> bool {
        match self {
            Self::Rollback(sheet) => sheet.on_gesture(g, cx, mode),
            Self::WhatsNew(sheet) => sheet.gesture(g, cx, mode),
            Self::Untested(sheet) => sheet.on_gesture(g),
        }
    }
}

pub struct App {
    canvas: Canvas,
    text: TextRenderer,
    icons: IconRenderer,
    theme: Theme,
    diff: FrameDiff,
    stack: Vec<Box<dyn Screen>>,
    toast: Option<Toast>,
    // Changes on ordinary screen input/navigation, not recovery acknowledgement.
    notice_epoch: u64,
    notice_suspended: bool,
    notice_fit_suspended: bool,
    terminal_notice: Option<(bool, Toast)>, // true: Sync; false: report. Existing terminal owners only.
    connection_recovery: Option<(u64, crate::ui::widgets::recovery::Recovery)>,
    /// Where the toast was drawn last.
    toast_rect: Rect,
    /// The current touch started on the toast.
    toast_touch: bool,
    /// Refreshes asked for regardless of what changed.
    forced: Vec<Update>,
    /// Areas last refreshed with `Fast` (black and white only). They get a
    /// clean `Ui` refresh once the finger lifts, even if nothing changed.
    fast_debt: Vec<Rect>,
    /// The canvas a screen keeps (`keeps_canvas`) was drawn over by an
    /// overlay or the sleep screen, so it no longer shows the kept frame.
    kept_dirty: bool,
    touch_down: bool,
    needs_redraw: bool,
    asleep: bool,
    exit: bool,
    exit_feedback: bool,
    exit_prompt: Option<ExitPrompt>,
    /// The exit code a screen asked for (`Action::ExitWith`).
    exit_code: Option<i32>,
    /// Startup notices, one at a time, over any screen.
    notices: std::collections::VecDeque<Notice>,
    stop_ssh_on_exit: bool,
    pub frontlight: Option<Frontlight>,
    light_request: Option<Frontlight>,
    /// The drawer changed the light since it opened: closing it saves the
    /// level where the store keeps it (`Store::keeps_light`).
    light_changed: bool,
    /// The light sliders' top step on this model.
    light_range: LightRange,
    pub battery: Option<Battery>,
    usb_prompt: Option<Box<dyn Screen>>,
    usb_connected: bool,
    wake_cleanup: Option<Instant>,
    dark_pending: Option<(bool, Instant)>,
    dark_refresh_request: Option<DarkRefresh>,
    /// The page turn animation a screen asked for (`EventCx::swipe`), for
    /// the platform before the next `present`.
    swipe: Option<TurnDirection>,
    /// Which turns auto-rotate follows (Off without the sensor).
    auto_rotate: AutoRotate,
    /// Auto-rotate switched on or off, for the platform.
    auto_rotate_request: Option<bool>,
    /// The way the sensor last said the device is held, a turn auto-rotate
    /// doesn't follow included; `None` while auto-rotate is off.
    held: Option<Orientation>,
    orientation: Orientation,
    /// A screen asked to turn the display; see `prepare_orientation`.
    orientation_request: Option<Orientation>,
    /// A saved interface font to apply; see `prepare_rebuild`.
    ui_font_request: Option<Option<crate::store::UiFont>>,
    /// Auto-rotate's latest turn, waiting while a finger is down or a book
    /// is being laid out.
    turn: Option<Orientation>,
    /// The save before the pending turn failed (and was shown): no retry
    /// until the next touch ends or a new turn is asked for.
    relayout_blocked: bool,
    services: Option<Services>,
    /// The quick-settings drawer while it's open, over the top screen and
    /// under the prompts and toasts.
    drawer: Option<TopDrawer>,
    drawer_manual_rotation: bool,
    drawer_rotation_before: Option<(Orientation, AutoRotate)>,
    drawer_restore_rotation: bool,
    /// Switches Wi-Fi, Bluetooth and SSH for the Top Drawer and Settings →
    /// Wi-Fi & transfer; made on first use and kept, so a switch finishes
    /// (and its result is kept) after either screen closes.
    net: Option<std::sync::Arc<DrawerWorker>>,
    /// `NetState::finished` when the claimed SSH name was last checked.
    net_seen: u64,
    /// The drawer's Sleep tile, for the platform (`take_sleep_request`).
    sleep_request: bool,
    /// A problem report the drawer's Report tile is building.
    report: Option<crate::report::Building>,
    /// The drawer's Sync tile sent *Sync now* and waits for the answer
    /// with this id.
    syncing: Option<u64>,
    sync_confirmation:
        Option<Box<crate::screens::dictionaries::confirm::Confirmation<crate::sync::service::LocalConflict>>>,
}

impl App {
    pub fn new(info: &DeviceInfo, theme: Theme, screen: Box<dyn Screen>) -> Self {
        let canvas = Canvas::with_mode(info.width, info.height, info.color);
        Self {
            diff: FrameDiff::new(&canvas),
            canvas,
            text: TextRenderer::new(),
            icons: IconRenderer::default(),
            theme,
            stack: vec![screen],
            toast: None,
            notice_epoch: 0,
            notice_suspended: false,
            notice_fit_suspended: false,
            terminal_notice: None,
            connection_recovery: None,
            toast_rect: Rect::default(),
            toast_touch: false,
            forced: Vec::new(),
            fast_debt: Vec::new(),
            kept_dirty: false,
            touch_down: false,
            needs_redraw: true,
            asleep: false,
            exit: false,
            exit_feedback: false,
            exit_prompt: None,
            exit_code: None,
            notices: Default::default(),
            stop_ssh_on_exit: false,
            frontlight: None,
            light_request: None,
            light_changed: false,
            light_range: LightRange::default(),
            battery: None,
            usb_prompt: None,
            usb_connected: false,
            wake_cleanup: None,
            dark_pending: None,
            dark_refresh_request: None,
            swipe: None,
            auto_rotate: AutoRotate::Off,
            auto_rotate_request: None,
            held: None,
            orientation: Orientation::Portrait,
            orientation_request: None,
            ui_font_request: None,
            turn: None,
            relayout_blocked: false,
            services: None,
            drawer: None,
            drawer_manual_rotation: false,
            drawer_rotation_before: None,
            drawer_restore_rotation: false,
            net: None,
            net_seen: 0,
            sleep_request: false,
            report: None,
            syncing: None,
            sync_confirmation: None,
        }
    }

    /// Gives the app what the Top Drawer needs. Without it the drawer stays closed.
    pub fn set_services(&mut self, services: Services) {
        self.services = Some(services);
    }

    /// The orientation the canvas is drawn in (set at startup or by `relayout`).
    pub fn set_orientation(&mut self, orientation: Orientation) {
        self.orientation = orientation;
        if let Some(services) = &self.services {
            services.store.set_orientation_shown(orientation);
        }
    }

    /// Draws the interface in `font` instead of Inter (`None`); false when
    /// its file can't be read and Inter stays, which the store notes for
    /// Settings → Display. Call before screens measure text: at startup
    /// (after `set_services`), before the first frame, or in `prepare_rebuild`.
    pub fn set_ui_font(&mut self, font: Option<&crate::store::UiFont>) -> bool {
        let loaded = self.text.set_ui_font(font.map(|f| (f.name.as_str(), f.file.as_path())));
        if let Some(services) = &self.services {
            services.store.set_ui_font_failed(!loaded);
        }
        loaded
    }

    /// Sets whether the canvas copies out inverted for dark mode.
    pub fn set_dark(&mut self, dark: bool) {
        self.dark_pending = None;
        self.canvas.set_dark(dark);
    }

    fn dark_mode(&self) -> bool {
        self.dark_pending.map_or(self.canvas.is_dark(), |(dark, _)| dark)
    }

    fn commit_dark_switch(&mut self, dark: bool) {
        self.dark_pending = None;
        self.canvas.set_dark(dark);
        self.refresh_all(RefreshMode::Full);
    }

    /// Tells every screen about a saved dark mode switch, and shows it once
    /// the top one has re-rendered.
    fn switch_dark(&mut self, dark: bool) {
        let mut cx = EventCx {
            theme: &self.theme,
            screen: self.canvas.bounds(),
            now: Instant::now(),
            battery: self.battery,
            toast: &mut self.toast,
            forced: &mut self.forced,
            needs_redraw: &mut self.needs_redraw,
            swipe: &mut self.swipe,
            dark,
        };
        for screen in &mut self.stack {
            screen.set_dark(dark, &mut cx);
        }
        if self.stack.last().is_some_and(|s| s.waiting_for_dark()) {
            self.dark_pending = Some((dark, Instant::now() + DARK_SWITCH_WAIT));
        } else {
            self.commit_dark_switch(dark);
        }
    }

    fn finish_dark_wait_if_ready(&mut self) {
        if let Some((dark, _)) = self.dark_pending
            && !self.stack.last().is_some_and(|s| s.waiting_for_dark())
        {
            self.commit_dark_switch(dark);
        }
    }

    /// Auto-rotate at startup (the platform was told already).
    pub fn set_auto_rotate(&mut self, mode: AutoRotate) {
        self.auto_rotate = mode;
    }

    /// The sensor says the device is held another way. Auto-rotate follows
    /// the turns its mode allows (portrait only keeps 180° turns). The turn
    /// waits while a finger is down, while a screen says no (see
    /// [`Screen::can_auto_turn`]) and while the exit prompt or a notice is
    /// up; the latest one wins, and turning back cancels it.
    pub fn on_turned(&mut self, orientation: Orientation) {
        if self.auto_rotate.is_on() {
            self.held = Some(orientation);
            self.follow_held();
        }
    }

    /// Turns where auto-rotate's mode puts the screen (`AutoRotate::pick`).
    fn follow_held(&mut self) {
        let to = self.auto_rotate.pick(self.held, self.orientation);
        self.relayout_blocked = false;
        self.turn = (to != self.orientation).then_some(to);
    }

    /// Saves the screens before handing the pending orientation to the
    /// platform, with what they showed so `relayout` can rebuild the same.
    /// A failed save leaves the request pending, and it's tried again only
    /// after the next touch or a new turn, not on every loop iteration.
    pub fn prepare_orientation(&mut self) -> Option<(Orientation, RelayoutState)> {
        if self.touch_down || self.connection_recovery.is_some() || self.stack.iter().any(|s| !s.can_relayout()) {
            return None;
        }
        if self.relayout_blocked {
            return None;
        }
        let orientation = match (self.orientation_request, self.turn) {
            (Some(o), _) => o,
            (None, Some(o)) if self.can_auto_turn() => o,
            _ => return None,
        };
        let state = self.relayout_state();
        if !self.prepare_relayout() {
            self.relayout_blocked = true;
            return None;
        }
        self.drawer_restore_rotation =
            !self.drawer_manual_rotation && self.drawer.as_ref().is_some_and(|d| d.rotation_is_open());
        (self.orientation_request, self.turn) = (None, None);
        Some((orientation, state))
    }

    /// Saves the screens and applies a saved interface font (a screen
    /// returned `Action::UiFont`), with what they showed so `rebuild` can
    /// build the same in the new font. A failed save leaves it pending like
    /// `prepare_orientation`.
    pub fn prepare_rebuild(&mut self) -> Option<RelayoutState> {
        if self.touch_down || self.connection_recovery.is_some() || self.stack.iter().any(|s| !s.can_relayout()) {
            return None;
        }
        if self.relayout_blocked || self.ui_font_request.is_none() {
            return None;
        }
        let state = self.relayout_state();
        if !self.prepare_relayout() {
            self.relayout_blocked = true;
            return None;
        }
        let font = self.ui_font_request.take()?;
        self.set_ui_font(font.as_ref());
        Some(state)
    }

    /// A held auto-rotate turn may happen now. The exit prompt and notices
    /// aren't rebuilt, so they'd keep the old layout; the USB prompt is.
    fn can_auto_turn(&self) -> bool {
        !self.touch_down
            && self.connection_recovery.is_none()
            && self.exit_prompt.is_none()
            && self.sync_confirmation.is_none()
            && self.notices.is_empty()
            && self.stack.iter().all(|s| s.can_auto_turn())
    }

    /// Auto-rotate's mode changed (saved already). Switching on starts the
    /// sensor, which reports the way the device is held; a change between
    /// modes turns the screen onto the newly kept side at once.
    fn auto_rotate_changed(&mut self, mode: AutoRotate) {
        let was = self.auto_rotate;
        self.auto_rotate = mode;
        if was != mode {
            log::info!("auto-rotate: {mode:?}");
        }
        if was.is_on() != mode.is_on() {
            self.auto_rotate_request = Some(mode.is_on());
        }
        if mode.is_on() {
            if !mode.allows(self.orientation) {
                // Explicit axis switch (e.g. Portrait <-> Landscape): turn
                // like a manual arrow rather than waiting on `can_auto_turn`.
                self.relayout_blocked = false;
                self.orientation_request = Some(mode.pick(self.held, self.orientation));
                self.turn = None;
            } else {
                self.follow_held();
            }
        } else {
            (self.held, self.turn) = (None, None);
        }
    }

    /// Seeds `held` from a synchronous sensor read when turning auto-rotate
    /// on, so an axis switch goes straight to the flipped side in one relayout.
    pub fn seed_held(&mut self, held: Option<Orientation>) {
        let Some(o) = held else { return };
        if !self.auto_rotate.is_on() || self.held.is_some() {
            return;
        }
        self.held = Some(o);
        if self.orientation_request.is_some() {
            let want = self.auto_rotate.pick(self.held, self.orientation);
            self.orientation_request = (want != self.orientation).then_some(want);
        } else {
            self.follow_held();
        }
    }

    /// An arrow chose this orientation (saved already, with auto-rotate
    /// off): auto-rotate stops, and the screen turns unless it's there.
    fn lock_orientation(&mut self, orientation: Orientation) {
        self.auto_rotate_changed(AutoRotate::Off);
        if orientation == self.orientation && self.drawer_manual_rotation {
            self.close_drawer();
        }
        if orientation != self.orientation {
            self.relayout_blocked = false;
            self.orientation_request = Some(orientation);
        }
    }

    /// What the screens show, bottom to top.
    pub fn relayout_state(&self) -> RelayoutState {
        let mut state = RelayoutState::default();
        for s in &self.stack {
            s.relayout_state(&mut state);
        }
        state
    }

    /// Saves every screen like a normal exit, before a relayout. On failure
    /// the error is shown and the screens stay as they are.
    fn prepare_relayout(&mut self) -> bool {
        if let Some((dark, _)) = self.dark_pending.take() {
            self.commit_dark_switch(dark);
        }
        self.on_gesture(Gesture::Cancel(crate::geom::Point::default()));
        for s in &mut self.stack {
            if let Err(e) = s.on_relayout() {
                log::error!("before turning the screen: {e:#}");
                if !s.owns_save_recovery() {
                    self.toast = Some(Toast::new(e.to_string(), None, Instant::now()));
                }
                self.needs_redraw = true;
                return false;
            }
        }
        true
    }

    /// Replaces the screens with ones built for a new screen size (after
    /// `prepare_orientation`, whose `RelayoutState` says what to rebuild).
    /// The old screens are dropped first, so their workers stop before the
    /// new ones start.
    pub fn relayout(
        &mut self,
        info: &DeviceInfo,
        orientation: Orientation,
        build: impl FnOnce(&Theme, Rect) -> Vec<Box<dyn Screen>>,
    ) {
        self.stack.clear();
        self.drawer = None;
        self.orientation = orientation;
        let dark = self.dark_mode();
        self.dark_pending = None;
        self.canvas = Canvas::with_mode(info.width, info.height, info.color);
        self.canvas.set_dark(dark);
        self.diff = FrameDiff::new(&self.canvas);
        let stack = build(&self.theme, self.canvas.bounds());
        self.replace_stack(stack);
        if self.drawer_restore_rotation {
            self.open_drawer();
            if let Some(drawer) = &mut self.drawer {
                drawer.open_rotation();
            }
        }
        self.drawer_restore_rotation = false;
        self.drawer_manual_rotation = false;
        self.drawer_rotation_before = None;
    }

    /// Failed physical application retains the current drawer and confirmed display.
    pub fn orientation_failed(&mut self) {
        if let (Some((orientation, auto)), Some(services)) = (self.drawer_rotation_before.take(), &self.services) {
            if let Err(error) = services.store.update_settings(|s| {
                s.orientation = orientation;
                s.auto_rotate = auto;
            }) {
                log::error!("restoring orientation preferences: {error:#}");
            } else {
                self.auto_rotate_changed(auto);
            }
        }
        self.drawer_manual_rotation = false;
        self.drawer_restore_rotation = false;
        self.toast = Some(Toast::new("Couldn't rotate the screen", None, Instant::now()));
        self.needs_redraw = true;
    }

    /// Replaces the screens with ones built at the same size in the new
    /// interface font (after `prepare_rebuild`). The open book's reader is
    /// taken from the old screens and handed to `build`, so the book isn't
    /// laid out again; the rest are dropped first, as in `relayout`.
    pub fn rebuild(
        &mut self,
        build: impl FnOnce(&Theme, Rect, Option<crate::screens::books::KeptReader>) -> Vec<Box<dyn Screen>>,
    ) {
        let kept = self.stack.iter_mut().find_map(|s| s.take_reader());
        self.stack.clear();
        self.drawer = None;
        let stack = build(&self.theme, self.canvas.bounds(), kept);
        self.replace_stack(stack);
    }

    /// The tail of `relayout` and `rebuild`: the new screens, a fresh USB
    /// prompt and a full refresh.
    fn replace_stack(&mut self, stack: Vec<Box<dyn Screen>>) {
        self.notice_epoch = self.notice_epoch.wrapping_add(1);
        self.sync_confirmation = None;
        if let Some(services) = &self.services {
            services.store.sync().dismiss_local_conflict();
        }
        self.stack = stack;
        assert!(!self.stack.is_empty(), "relayout needs at least one screen");
        if self.usb_prompt.is_some() {
            self.usb_prompt =
                Some(Box::new(crate::screens::prompts::UsbPrompt::new(&self.theme, self.canvas.bounds())));
        }
        self.toast_touch = false;
        self.touch_down = false;
        self.refresh_all(RefreshMode::Full);
    }

    /// What the last frame showed on top, for the log.
    pub fn screen_name(&self) -> &'static str {
        if self.exit_prompt.is_some() {
            "ExitPrompt"
        } else if let Some(prompt) = &self.usb_prompt {
            prompt.name()
        } else if let Some(notice) = self.notices.front() {
            match notice {
                Notice::Rollback(_) => "RollbackNotice",
                Notice::WhatsNew(_) => "WhatsNewNotice",
                Notice::Untested(_) => "UntestedNotice",
            }
        } else if self.drawer.is_some() {
            "TopDrawer"
        } else {
            self.stack.last().map_or("", |s| s.name())
        }
    }

    pub fn canvas(&self) -> &Canvas {
        &self.canvas
    }

    pub fn wants_exit(&self) -> bool {
        self.exit
    }

    /// Leaves without asking, with `code` for the launcher.
    pub fn exit_with(&mut self, code: i32) {
        self.apply(Action::ExitWith(code));
    }

    /// The process exit code: 0, or what a screen asked the launcher for.
    pub fn exit_code(&self) -> i32 {
        self.exit_code.unwrap_or(0)
    }

    /// Opens a screen over the current one (first-time setup at startup).
    pub fn push_screen(&mut self, screen: Box<dyn Screen>) {
        self.apply(Action::Push(screen));
    }

    /// Shows why the launcher went back to this version, over whatever
    /// screen is open, until OK.
    pub fn show_rollback(&mut self, sheet: RollbackSheet) {
        self.show_notice(Notice::Rollback(Box::new(sheet)));
    }

    /// Queues a sheet shown once over whatever screen is open, after the
    /// ones already queued.
    pub fn show_notice(&mut self, notice: Notice) {
        self.notices.push_back(notice);
        self.needs_redraw = true;
    }

    /// The model's light range, for the Top Drawer's sliders.
    pub fn set_light_range(&mut self, range: LightRange) {
        self.light_range = range;
    }

    /// User-requested exits ask first only with Confirm before exiting on:
    /// what to do with a running SSH server, or else just to confirm. System
    /// shutdown/recovery and headless capture completion bypass this prompt.
    pub fn request_exit(&mut self) {
        self.ask_exit(false);
    }

    /// `asked`: the reader already chose to exit (the USB prompt), so only a
    /// running SSH server is asked about.
    fn ask_exit(&mut self, asked: bool) {
        if self.exit || self.exit_prompt.is_some() {
            return;
        }
        let services = self.services.as_ref();
        let confirm = services.is_some_and(|s| s.store.settings().confirm_exit);
        let ssh = confirm && services.is_some_and(|s| s.net.ssh_status().running);
        if confirm && (ssh || !asked) {
            self.show_exit_prompt(ssh);
        } else {
            self.exit = true;
            self.exit_feedback = true;
            self.needs_redraw = true;
        }
    }

    fn show_exit_prompt(&mut self, ssh: bool) {
        self.on_gesture(Gesture::Cancel(crate::geom::Point::default()));
        self.toast = None;
        self.toast_touch = false;
        self.exit_prompt = Some(ExitPrompt::new(&self.theme, self.canvas.bounds(), ssh));
        self.needs_redraw = true;
    }

    /// Refreshes the whole display in the next frame (first frame, wake).
    pub fn refresh_all(&mut self, mode: RefreshMode) {
        if mode == RefreshMode::Full {
            // A full refresh also satisfies queued layout refreshes and press cleanup.
            self.forced.clear();
            self.fast_debt.clear();
        }
        self.forced.push(Update { rect: self.canvas.bounds(), mode });
        self.needs_redraw = true;
    }

    /// Draws a new frame if anything changed, and returns the display updates.
    pub fn frame(&mut self) -> Vec<Update> {
        if self.asleep || self.dark_pending.is_some() || !self.needs_redraw {
            return Vec::new();
        }
        self.validate_notice();
        self.needs_redraw = false;

        let mut forced = std::mem::take(&mut self.forced);
        if !self.touch_down {
            forced.extend(self.fast_debt.drain(..).map(|rect| Update { rect, mode: RefreshMode::Ui }));
        }
        let bounds = self.canvas.bounds();
        self.toast_rect = Rect::default();
        let presented =
            self.stack.iter().rposition(|s| s.owns_save_recovery()).unwrap_or(self.stack.len().saturating_sub(1));
        let keeps = self.stack.get(presented).is_some_and(|s| s.keeps_canvas());
        let overlays = self.exit_feedback
            || self.drawer.is_some()
            || !self.notices.is_empty()
            || self.sync_confirmation.is_some()
            || self.usb_prompt.is_some()
            || self.exit_prompt.is_some()
            || self.terminal_notice.is_some()
            || self.toast.is_some();
        // Nothing draws over a kept canvas, so diffing it would find nothing:
        // only forced refreshes (a pressed cover's cleanup) go out.
        if keeps && !overlays && !self.kept_dirty {
            let updates = damage::plan(&damage::Tiles::clean(bounds), bounds, &[], RefreshMode::Ui, &forced);
            self.remember_fast_debt(&updates);
            log::trace!("frame: canvas kept, {} update(s)", updates.len());
            return updates;
        }
        // Check before drawing whether forced refreshes already guarantee a
        // full-screen bypass. DrawCx::hint only emits Fast or Ui, so any
        // full-screen forced refresh >= Ui with no stronger local forced rect
        // skips diffing and does not need diff.prev materialized beforehand.
        let bypass_mode = forced
            .iter()
            .filter(|u| u.rect == bounds)
            .map(|u| u.mode)
            .max()
            .filter(|&mode| mode >= RefreshMode::Ui && forced.iter().all(|u| u.mode <= mode));
        let sync_time = if bypass_mode.is_none() {
            let sync_started = Instant::now();
            self.diff.sync_baseline(&self.canvas);
            sync_started.elapsed()
        } else {
            Duration::ZERO
        };

        let recovery = self.stack.iter().any(|s| s.owns_save_recovery());
        let draw_started = Instant::now();
        // A kept canvas an overlay or the sleep screen drew over can't show
        // the kept frame again: it goes blank until the screen draws.
        if !self.stack.get(presented).is_some_and(|s| s.fills_canvas()) || keeps && !overlays {
            self.canvas.fill(PAPER);
        }
        self.kept_dirty = keeps && overlays;
        let mut hints = Vec::new();
        self.text.trim_glyphs();
        {
            let mut cx = DrawCx::new(&mut self.canvas, &mut self.text, &mut self.icons, &self.theme, &mut hints);
            cx.battery = self.battery;
            if let Some(screen) = self.stack.get_mut(presented) {
                screen.draw(&mut cx);
            }
            // Layout may itself update a page/collection revision. Check again
            // at admission, after drawing the owner and before drawing feedback.
            if self.toast.as_ref().is_some_and(|toast| !Self::notice_relevant(toast, &self.stack, self.notice_epoch)) {
                self.toast = None;
                self.toast_touch = false;
            }
            if !recovery {
                if let Some(drawer) = &mut self.drawer {
                    drawer.draw(&mut cx);
                }
                if let Some(sheet) = &mut self.sync_confirmation {
                    sheet.draw_reference(&mut cx);
                }
                if let Some(notice) = self.notices.front_mut() {
                    notice.draw(&mut cx);
                }
                if let Some(prompt) = &mut self.usb_prompt {
                    prompt.draw(&mut cx);
                }
                if let Some(prompt) = &self.exit_prompt {
                    prompt.draw(&mut cx);
                }
                if self.exit_feedback {
                    let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(bounds));
                    let panel = bounds.center_box(t.px(232.), t.px(64.));
                    cx.fill(panel, PAPER);
                    cx.canvas.stroke_rounded_rect(panel, t.control_radius(), t.hairline as f32, crate::ui::theme::INK);
                    cx.line(
                        "Exiting Verso…",
                        t.text(crate::ui::theme::TypeRole::Label),
                        panel,
                        crate::gfx::HAlign::Center,
                    );
                    cx.hint(panel, RefreshMode::Ui);
                }
                if let Some((id, view)) = &mut self.connection_recovery {
                    let adapted = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(bounds));
                    let mut connection_hints = Vec::new();
                    {
                        let mut cx = DrawCx::new(cx.canvas, cx.text, cx.icons, &adapted, &mut connection_hints);
                        view.sheet.draw(&mut cx);
                        let message = self
                            .net
                            .as_ref()
                            .and_then(|net| net.failures().into_iter().find(|f| f.id == *id))
                            .map(|f| f.recovery_copy());
                        if let Some((title, body)) = message {
                            crate::ui::widgets::recovery::Recovery::body(
                                &mut cx,
                                &view.sheet,
                                view.areas,
                                &title,
                                &body,
                                &[],
                            );
                        }
                        for b in &view.buttons {
                            b.draw(&mut cx);
                        }
                        view.sheet.draw_border(&mut cx);
                    }
                    for hint in connection_hints {
                        cx.hint(hint.rect, hint.mode);
                    }
                } else if self.sync_confirmation.is_some()
                    || self.exit_prompt.is_some()
                    || self.usb_prompt.is_some()
                    || !self.notices.is_empty()
                {
                    // Deferred notice never covers a decision or recovery.
                } else if let Some((_, toast)) = &self.terminal_notice {
                    self.toast_rect = toast.draw_in(
                        &mut cx,
                        self.stack.get(presented).map_or(bounds, |s| s.notice_area(bounds, &self.theme)),
                    );
                } else if let Some(toast) = &self.toast {
                    self.toast_rect = toast.draw_in(
                        &mut cx,
                        self.stack.get(presented).map_or(bounds, |s| s.notice_area(bounds, &self.theme)),
                    );
                } else if self.report.is_some() || self.syncing.is_some() {
                    let t = self.theme.with_reference(crate::ui::layout::ReferenceViewport::new(bounds));
                    let area = self.stack.get(presented).map_or(bounds, |s| s.notice_area(bounds, &self.theme));
                    let slot = Rect::new(area.x + t.px(16.), area.bottom() - t.px(36.), area.w - t.px(32.), t.px(20.));
                    crate::ui::widgets::feedback::processing(
                        &mut cx,
                        if self.report.is_some() { "Creating problem report…" } else { "Syncing…" },
                        slot,
                        false,
                    );
                }
            }
        }
        let fit_suspended = (self.toast.is_some() || self.terminal_notice.is_some()) && self.toast_rect.is_empty();
        if self.notice_fit_suspended && !fit_suspended {
            if let Some((_, notice)) = &mut self.terminal_notice {
                notice.until = Instant::now() + crate::ui::widgets::toast::TOAST_TIME;
            }
            if let Some(notice) = &mut self.toast {
                notice.until = Instant::now() + crate::ui::widgets::toast::TOAST_TIME;
            }
        }
        self.notice_fit_suspended = fit_suspended;
        let drawn = draw_started.elapsed();

        let diff_started = Instant::now();
        // A known full-screen refresh already covers all changed pixels. Keep
        // its strongest mode (including wake/periodic flashes) and defer the
        // baseline copy until a partial frame actually needs to diff.
        let updates = if let Some(mode) = bypass_mode {
            let strongest = hints.iter().map(|u| u.mode).max().unwrap_or(mode).max(mode);
            self.diff.mark_canvas_as_baseline();
            vec![Update { rect: bounds, mode: strongest }]
        } else {
            // Pixels covered by a forced flash (Clean or Full) will be sent to the panel
            // with the strongest mode anyway: tile diffing neither reads them
            // (most of a grid-only library frame's diff time) nor emits a
            // redundant Ui update along unaligned edges of the forced rect.
            let flashed: Vec<Rect> = forced.iter().filter(|u| u.mode >= RefreshMode::Clean).map(|u| u.rect).collect();
            self.diff.present(&mut self.canvas, &flashed, &hints, RefreshMode::Ui, &forced)
        };
        let diffed = sync_time + diff_started.elapsed();
        self.remember_fast_debt(&updates);
        log::trace!("frame: drawn in {drawn:?}, diffed in {diffed:?}, {} update(s)", updates.len());
        updates
    }

    /// `Fast` updates leave debt that gets a `Ui` pass once the finger lifts.
    /// Overlapping debt (a dragged slider thumb) is kept as one area.
    fn remember_fast_debt(&mut self, updates: &[Update]) {
        for u in updates.iter().filter(|u| u.mode == RefreshMode::Fast) {
            let mut rect = u.rect;
            while let Some(i) = self.fast_debt.iter().position(|d| d.intersect(&rect).is_some()) {
                rect = rect.union(&self.fast_debt.swap_remove(i));
            }
            self.fast_debt.push(rect);
        }
    }

    pub fn begin_batch(&mut self) {
        if !self.asleep
            && let Some(screen) = self.stack.last_mut()
        {
            screen.begin_batch();
        }
    }

    pub fn finish_batch(&mut self) {
        if self.asleep {
            return;
        }
        self.with_screen(|screen, cx| {
            screen.finish_batch(cx);
            Action::None
        });
    }

    pub fn on_gesture(&mut self, g: Gesture) {
        if self.asleep || self.exit_feedback {
            return;
        }
        if matches!(g, Gesture::Down(_)) {
            self.touch_down = true;
            self.toast_touch =
                (self.toast.is_some() || self.terminal_notice.is_some()) && self.toast_rect.contains(g.pos());
        } else if g.ends_touch() {
            self.touch_down = false;
            self.relayout_blocked = false;
            // Fast pressed/drag feedback needs a grayscale cleanup even when
            // the release itself changes no pixels.
            self.needs_redraw |= !self.fast_debt.is_empty();
        }
        if self.stack.iter().any(|s| s.owns_save_recovery()) {
            self.toast_touch = false;
            let owner = self.stack.iter().rposition(|s| s.owns_save_recovery()).expect("recovery owner");
            self.with_screen_at(owner, |screen, cx| screen.on_gesture(g, cx));
            return;
        }
        if self.connection_gesture(&g) {
            return;
        }
        if let Some(mut prompt) = self.exit_prompt.take() {
            let choice = prompt.on_gesture(&g);
            self.needs_redraw = true;
            match choice {
                Some(ExitChoice::Cancel) => {}
                Some(ExitChoice::Exit) => {
                    self.exit = true;
                    self.exit_feedback = true;
                }
                Some(ExitChoice::StopSsh) => {
                    self.exit = true;
                    self.exit_feedback = true;
                    self.stop_ssh_on_exit = true;
                    prompt.set_stopping(true);
                    self.exit_prompt = Some(prompt);
                }
                None => self.exit_prompt = Some(prompt),
            }
            return;
        }
        if let Some(mut prompt) = self.usb_prompt.take() {
            let mut action = Action::None;
            self.with_screen(|_, cx| {
                action = prompt.on_gesture(g, cx);
                Action::None
            });
            match action {
                Action::Exit => self.ask_exit(true),
                Action::Pop => self.needs_redraw = true,
                _ => self.usb_prompt = Some(prompt),
            }
            return;
        }
        if let Some(mut notice) = self.notices.pop_front() {
            if g.ends_touch() || matches!(g, Gesture::Down(_)) {
                self.needs_redraw = true;
            }
            let mode = self.services.as_ref().map(|s| s.store.settings().pagination_swipe).unwrap_or_default();
            let mut closed = false;
            self.with_screen(|_, cx| {
                closed = notice.on_gesture(&g, cx, mode);
                Action::None
            });
            if closed {
                self.on_background();
            } else {
                self.notices.push_front(notice);
            }
            return;
        }
        if self.sync_conflict_gesture(&g) {
            return;
        }
        if self.toast_touch {
            // Touches on the toast only dismiss it.
            if g.ends_touch() {
                self.toast_touch = false;
                if matches!(g, Gesture::Tap(_)) {
                    if self.terminal_notice.take().is_none() {
                        self.toast = None;
                    }
                    self.needs_redraw = true;
                }
            }
            return;
        }
        if self.drawer_takes(g) {
            return;
        }
        if matches!(g, Gesture::Tap(_) | Gesture::LongPress(_) | Gesture::Swipe { .. } | Gesture::Move(_)) {
            self.notice_epoch = self.notice_epoch.wrapping_add(1);
        }
        self.with_screen(|screen, cx| screen.on_gesture(g, cx));
    }

    /// A page-turn button (`button`: the device's own, not a remote's).
    /// Prompts, notices and the Top Drawer ignore it; the screen below them
    /// decides what it means.
    pub fn on_key(&mut self, key: KeyAction, button: bool) {
        if !self.asleep
            && let Some(owner) = self.stack.iter().rposition(|s| s.owns_save_recovery())
        {
            self.with_screen_at(owner, |s, cx| s.on_key(key, cx));
            return;
        }
        if self.connection_recovery.is_some() {
            return;
        }
        if !self.asleep
            && self.exit_prompt.is_none()
            && self.usb_prompt.is_none()
            && let Some(mut sheet) = self.sync_confirmation.take()
        {
            self.with_screen(|_, cx| {
                sheet.key(key, cx);
                Action::None
            });
            self.sync_confirmation = Some(sheet);
            return;
        }

        if self.asleep
            || self.exit_prompt.is_some()
            || self.sync_confirmation.is_some()
            || self.usb_prompt.is_some()
            || !self.notices.is_empty()
            || self.drawer.is_some()
            || self.touch_down
        {
            return;
        }
        let swap = button && self.services.as_ref().is_some_and(|s| s.store.settings().swap_page_buttons);
        let key = if swap { key.reversed() } else { key };
        self.notice_epoch = self.notice_epoch.wrapping_add(1);
        self.with_screen(|screen, cx| screen.on_key(key, cx));
    }

    pub fn on_text_input(&mut self, input: &TextInput) -> bool {
        if self.asleep {
            return false;
        }
        if self.stack.iter().any(|s| s.owns_save_recovery()) {
            let owner = self.stack.iter().rposition(|s| s.owns_save_recovery()).expect("recovery owner");
            self.with_screen_at(owner, |s, cx| {
                s.on_text_input(input, cx);
                Action::None
            });
            return true;
        }
        if self.connection_recovery.is_some() {
            return true;
        }
        if self.exit_prompt.is_some() {
            if matches!(input, TextInput::Dismiss) {
                self.exit_prompt = None;
                self.needs_redraw = true;
            }
            return true;
        }
        if self.usb_prompt.is_some() {
            if matches!(input, TextInput::Dismiss) {
                self.usb_prompt = None;
                self.needs_redraw = true;
            }
            return true;
        }
        if let Some(mut sheet) = self.sync_confirmation.take() {
            let mut cancel = false;
            self.with_screen(|_, cx| {
                cancel = sheet.input(input, cx);
                Action::None
            });
            if cancel {
                if let Some(services) = &self.services {
                    services.store.sync().dismiss_local_conflict();
                }
            } else {
                self.sync_confirmation = Some(sheet);
            }
            self.needs_redraw = true;
            return true;
        }
        if let Some(mut notice) = self.notices.pop_front() {
            self.with_screen(|_, cx| {
                match &mut notice {
                    Notice::WhatsNew(sheet) => sheet.input(input, cx),
                    Notice::Rollback(sheet) => sheet.input(input, cx),
                    Notice::Untested(_) => {}
                }
                Action::None
            });
            self.notices.push_front(notice);
            return true;
        }
        if self.drawer.is_some() {
            if matches!(input, TextInput::Dismiss) {
                self.close_drawer();
            }
            return true;
        }
        self.notice_epoch = self.notice_epoch.wrapping_add(1);
        let mut consumed = false;
        self.with_screen(|screen, cx| {
            consumed = screen.on_text_input(input, cx);
            Action::None
        });
        self.needs_redraw |= consumed;
        consumed
    }

    /// The next time `on_tick` should run, if any.
    pub fn deadline(&self) -> Option<Instant> {
        if self.asleep {
            return None;
        }
        let screen = self.stack.last().and_then(|s| s.deadline());
        let idle = self.stack.last().filter(|s| s.has_idle_work()).map(|_| Instant::now());
        let drawer = self.drawer.as_ref().and_then(TopDrawer::deadline);
        let dark = self.dark_pending.map(|(_, due)| due);
        [
            screen,
            idle,
            drawer,
            self.toast.as_ref().filter(|_| !self.notice_suspended && !self.notice_fit_suspended).map(|t| t.until),
            self.terminal_notice
                .as_ref()
                .filter(|_| !self.notice_suspended && !self.notice_fit_suspended)
                .map(|(_, t)| t.until),
            self.wake_cleanup,
            dark,
            self.sync_confirmation.as_ref().and_then(|s| s.deadline()),
            self.notices.front().and_then(Notice::deadline),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    pub fn on_tick(&mut self, now: Instant) {
        if self.asleep {
            return;
        }
        if let Some(mut sheet) = self.sync_confirmation.take() {
            self.with_screen(|_, cx| {
                sheet.tick(cx);
                Action::None
            });
            self.sync_confirmation = Some(sheet);
        }
        if let Some(mut notice) = self.notices.pop_front() {
            self.with_screen(|_, cx| {
                notice.tick(cx);
                Action::None
            });
            self.notices.push_front(notice);
        }
        // A pending redraw (usually input) is presented before more layout.
        if !self.needs_redraw
            && let Some(screen) = self.stack.last_mut().filter(|s| s.has_idle_work())
        {
            self.needs_redraw |= screen.on_idle(&mut self.text);
        }
        if self.wake_cleanup.is_some_and(|due| now >= due) {
            self.wake_cleanup = None;
            // The panel's bottom tenth, wherever it is on the canvas.
            let (cw, ch) = (self.canvas.width() as i32, self.canvas.height() as i32);
            let (pw, ph) = self.orientation.screen_size(cw as u32, ch as u32);
            let height = (ph as i32).div_euclid(10) + 1;
            let strip = Rect::new(0, ph as i32 - height, pw as i32, height);
            let rect = self.orientation.panel_to_canvas(strip, cw, ch);
            self.forced.push(Update { rect, mode: RefreshMode::Ui });
            self.needs_redraw = true;
        }
        if !self.notice_suspended && !self.notice_fit_suspended && self.toast.as_ref().is_some_and(|t| now >= t.until) {
            self.toast = None;
            self.needs_redraw = true;
        }
        if !self.notice_suspended
            && !self.notice_fit_suspended
            && self.terminal_notice.as_ref().is_some_and(|(_, t)| now >= t.until)
        {
            self.terminal_notice = None;
            self.needs_redraw = true;
            self.on_background();
        }
        self.drawer_tick(now);
        if let Some((dark, due)) = self.dark_pending
            && (now >= due || !self.stack.last().is_some_and(|s| s.waiting_for_dark()))
        {
            self.commit_dark_switch(dark);
        }
        if self.stack.last().and_then(|s| s.deadline()).is_some_and(|d| now >= d) {
            self.with_screen(|screen, cx| screen.on_tick(cx));
        }
    }

    pub fn busy(&self) -> bool {
        self.dark_pending.is_some()
            || self.report.is_some()
            || self.stack.last().is_some_and(|s| s.busy())
            || self.net.as_ref().is_some_and(|n| n.busy())
    }

    pub fn has_pending_work(&self) -> bool {
        !self.asleep && self.stack.last().is_some_and(|s| s.has_pending_work())
    }

    pub fn run_pending_work(&mut self) {
        self.needs_redraw = true;
        self.with_screen(|screen, cx| screen.run_pending_work(cx));
    }

    pub fn on_background(&mut self) {
        // Asleep, nothing is picked up: a finished report's toast would run
        // out unseen. `on_wake` calls this right after clearing `asleep`, so
        // a report that finished meanwhile shows its toast on waking.
        if self.asleep {
            return;
        }
        self.sync_drawer();
        self.poll_sync_conflict();
        // A prompt can open before its first presentation. Result consumers
        // need current exposure now, not the preceding frame's coverage.
        let recovery = self.stack.iter().rposition(|s| s.owns_save_recovery());
        let covered = recovery.map_or_else(
            || {
                self.drawer.is_some()
                    || self.connection_recovery.is_some()
                    || self.sync_confirmation.is_some()
                    || self.exit_prompt.is_some()
                    || self.usb_prompt.is_some()
                    || !self.notices.is_empty()
            },
            |owner| owner + 1 != self.stack.len(),
        );
        if let Some(screen) = self.stack.last_mut() {
            screen.set_covered(covered);
        }
        self.with_screen(|screen, cx| {
            screen.on_background(cx);
            Action::None
        });
        self.poll_connection_failure();
        let suspended = self.stack.iter().any(|s| s.owns_save_recovery())
            || self.connection_recovery.is_some()
            || self.sync_confirmation.is_some()
            || self.exit_prompt.is_some()
            || self.usb_prompt.is_some()
            || !self.notices.is_empty();
        if !suspended {
            self.finish_report();
            self.finish_sync();
        }
        if self.notice_suspended
            && !suspended
            && let Some((_, toast)) = &mut self.terminal_notice
        {
            toast.until = Instant::now() + Duration::from_millis(2500);
        }
        if self.notice_suspended
            && !suspended
            && let Some(toast) = &mut self.toast
        {
            toast.until = Instant::now() + Duration::from_millis(2500);
        }
        self.notice_suspended = suspended;
        self.finish_dark_wait_if_ready();
    }
    /// True once after a frame that showed a page turn.
    pub fn take_page_turn(&mut self) -> bool {
        self.stack.last_mut().is_some_and(|s| s.take_page_turn())
    }

    #[cfg(feature = "desktop")]
    pub fn capture_state(&self) -> serde_json::Value {
        let index =
            self.stack.iter().rposition(|s| s.owns_save_recovery()).unwrap_or(self.stack.len().saturating_sub(1));
        let mut state = self.stack.get(index).map_or(serde_json::Value::Null, |s| s.capture_state());
        if let Some(object) = state.as_object_mut() {
            object.insert(
                "transient_notice".into(),
                serde_json::json!(
                    self.terminal_notice
                        .as_ref()
                        .map(|(_, t)| &t.text)
                        .or_else(|| self.toast.as_ref().map(|t| &t.text))
                ),
            );
            object.insert("notice_suspended".into(), serde_json::json!(self.notice_suspended));
            object.insert(
                "connection_recovery".into(),
                serde_json::json!(self.connection_recovery.as_ref().map(|(id, _)| id)),
            );
            object.insert(
                "sync_confirmation".into(),
                serde_json::json!(self.sync_confirmation.as_ref().map(|s| s.capture())),
            );
            object.insert("exit_feedback".into(), serde_json::json!(self.exit_feedback));
            object.insert("drawer".into(), serde_json::json!(self.drawer.as_ref().map(TopDrawer::capture_state)));
        }
        state
    }
    pub fn after_present(&mut self) {
        let covered = self.connection_recovery.is_some()
            || self.drawer.is_some()
            || self.exit_prompt.is_some()
            || self.sync_confirmation.is_some()
            || self.usb_prompt.is_some()
            || !self.notices.is_empty();
        let owner = self.stack.iter().rposition(|s| s.owns_save_recovery());
        let presented = owner.unwrap_or(self.stack.len().saturating_sub(1));
        if let Some(s) = self.stack.get_mut(presented) {
            s.set_covered(owner.is_none() && covered);
            s.after_present();
        }
    }
    /// Refuse a normal exit if durable saves failed, so the error remains
    /// visible and the reader can retry rather than silently losing its place.
    pub fn on_quit(&mut self) -> bool {
        // A pending owner can refuse Exit without leaving earlier screens
        // (notably the Reader below Settings) partially shut down.
        if let Some(e) = self.stack.iter().find_map(|s| s.check_quit().err()) {
            self.refuse_exit(e.to_string(), false);
            return false;
        }
        if let Some((e, recovery_owned)) =
            self.stack.iter_mut().find_map(|s| s.on_quit().err().map(|e| (e, s.owns_save_recovery())))
        {
            log::error!("exit: {e:#}");
            self.refuse_exit(e.to_string(), recovery_owned);
            return false;
        }
        // Save first: a failed save must keep both the app and SSH available.
        if std::mem::take(&mut self.stop_ssh_on_exit)
            && let Err(e) = crate::platform::ssh::stop()
        {
            log::error!("stopping SSH on exit: {e:#}");
            self.refuse_exit("Couldn't stop SSH. Try again or choose Exit.".into(), false);
            return false;
        }
        true
    }

    /// Best-effort flush before handing the screen to the Kindle's PIN dialog.
    /// Never refuses exit: the device is asleep (`app.asleep == true`), so a
    /// refused exit cannot draw a toast or accept input and would freeze wake.
    pub fn on_passcode_exit(&mut self, code: i32) {
        self.exit_with(code);
        for s in &mut self.stack {
            if let Err(e) = s.on_quit() {
                log::error!("passcode exit: {e:#}");
            }
        }
    }

    /// Undoes everything a confirmed exit set, whichever step refused it.
    fn refuse_exit(&mut self, message: String, recovery_owned: bool) {
        if recovery_owned {
            self.toast = None;
            self.toast_touch = false;
            self.exit_prompt = None;
            self.close_drawer();
        } else {
            self.toast = Some(Toast::new(message, None, Instant::now()));
        }
        self.exit = false;
        self.exit_feedback = false;
        // A launcher code left behind would turn a later plain exit into it.
        self.exit_code = None;
        self.stop_ssh_on_exit = false;
        // Screens that were waiting to exit stop waiting, so input is read again.
        self.stack.iter_mut().for_each(|s| s.exit_refused());
        if let Some(prompt) = &mut self.exit_prompt {
            prompt.set_stopping(false);
        }
        self.needs_redraw = true;
    }
    pub fn light_request(&mut self) -> Option<Frontlight> {
        self.light_request.take()
    }

    pub fn dark_refresh_request(&mut self) -> Option<DarkRefresh> {
        self.dark_refresh_request.take()
    }

    /// The page turn animation for the frame just made; taken every frame,
    /// so it never outlives it.
    pub fn take_swipe(&mut self) -> Option<TurnDirection> {
        self.swipe.take()
    }

    pub fn auto_rotate_request(&mut self) -> Option<bool> {
        self.auto_rotate_request.take()
    }

    /// True once after the Sleep tile: the platform should put the device
    /// to sleep (`Platform::request_sleep`).
    pub fn take_sleep_request(&mut self) -> bool {
        std::mem::take(&mut self.sleep_request)
    }

    /// The device didn't go to sleep when the Sleep tile asked.
    pub fn on_sleep_refused(&mut self, why: SleepRefusal) {
        let downloading = self.services.as_ref().is_some_and(|s| s.store.updates().keeping_awake());
        let message = match why {
            SleepRefusal::KeptAwake if downloading => "Can't sleep while an update downloads".into(),
            SleepRefusal::KeptAwake => "Can't sleep while Keep awake is on".into(),
            SleepRefusal::Failed => format!("Couldn't put the {} to sleep", crate::platform::device_name()),
        };
        self.toast = Some(Toast::new(message, None, Instant::now()));
        self.needs_redraw = true;
    }

    /// The drawer's problem report, once built: a toast names the file, in
    /// `verso/reports/` (the path doesn't fit a 6" toast).
    fn finish_report(&mut self) {
        if self.terminal_notice.is_some() {
            return;
        }
        let Some(result) = self.report.as_ref().and_then(crate::report::Building::finished) else { return };
        self.report = None;
        let message = match result {
            Ok(filename) => format!("Report saved: {filename}"),
            Err(e) => {
                log::error!("creating problem report: {e:#}");
                "Couldn't create problem report".to_owned()
            }
        };
        self.terminal_notice = Some((false, Toast::new(message, None, Instant::now())));
        self.needs_redraw = true;
    }

    pub fn on_sleep(&mut self) {
        self.sync_confirmation = None;
        if let Some(s) = &self.services {
            s.store.sync().dismiss_local_conflict();
        }
        // Cancel captures before dropping raw touch state, including overlays.
        self.on_gesture(Gesture::Cancel(crate::geom::Point::default()));
        self.drop_drawer();
        if let Some((dark, _)) = self.dark_pending.take() {
            self.canvas.set_dark(dark);
        }
        for s in &mut self.stack {
            s.on_sleep();
        }
        if let Some(services) = &self.services {
            services.wifi.sleep();
        }
        self.asleep = true;
        self.touch_down = false;
        // Waking reads the sensor again.
        (self.held, self.turn) = (None, None);
        self.wake_cleanup = None;
    }

    /// Draws the sleep screen. Verso always draws its own: handing the
    /// screen to Amazon's sleep screen showed Amazon's UI for a moment,
    /// which looked like Verso had crashed.
    pub fn draw_sleep_screen(&mut self) {
        // The cover stays portrait, like Amazon's sleep screen. On a portrait
        // canvas it stands up the way the device is held (upside down on the
        // panel in `PortraitFlipped`); on a landscape one it is turned back
        // against the canvas's quarter turn, so it stands upright on the panel.
        let (cover_w, cover_h) = self.orientation.screen_size(self.canvas.width(), self.canvas.height());
        let art = self.stack.iter_mut().rev().find_map(|s| s.sleep_art(cover_w, cover_h));
        let bounds = self.canvas.bounds();
        match art {
            Some(SleepArt::Picture(picture, background)) => {
                // White and black as the panel shows them. Transparent keeps
                // the awake frame, still on the canvas, under the picture.
                let flip = if self.canvas.is_dark() { 0xff } else { 0 };
                match background {
                    SleepBackground::Transparent => {}
                    SleepBackground::White => self.canvas.fill(0xff ^ flip),
                    SleepBackground::Black => self.canvas.fill(flip),
                }
                let picture = match self.orientation {
                    Orientation::Landscape => picture.rotate90(),
                    Orientation::LandscapeFlipped => picture.rotate270(),
                    Orientation::Portrait | Orientation::PortraitFlipped => picture,
                };
                picture.draw(&mut self.canvas, bounds);
            }
            Some(SleepArt::Cover(cover)) => {
                self.canvas.fill(PAPER);
                let cover = match self.orientation {
                    Orientation::Landscape => cover.rotate90(),
                    Orientation::LandscapeFlipped => cover.rotate270(),
                    Orientation::Portrait | Orientation::PortraitFlipped => cover,
                };
                cover.blit(&mut self.canvas, bounds);
            }
            Some(SleepArt::Title { title, authors }) => {
                self.canvas.fill(PAPER);
                self.draw_sleep_title(&title, &authors);
            }
            None => {
                self.canvas.fill(PAPER);
                self.draw_sleep_title("Verso", "");
            }
        }
        self.diff.mark_canvas_as_baseline();
        self.kept_dirty = true;
    }

    /// The sleep screen is on the panel.
    pub fn after_sleep_present(&mut self) {
        for s in &mut self.stack {
            s.after_sleep_present();
        }
    }

    /// The title and authors, centred on the page as it is held.
    fn draw_sleep_title(&mut self, title: &str, authors: &str) {
        let t = &self.theme;
        let bounds = self.canvas.bounds();
        let w = bounds.w - 2 * t.mm(12.0);
        let (title_style, authors_style) = (t.title, t.body.gray(INK2));
        use crate::screens::books::captions::Field;
        let gap = if authors.is_empty() { 0 } else { t.mm(4.0) };
        let room = bounds.h - 2 * t.mm(8.) - gap;
        let by = Field::fit(&mut self.text, authors.to_owned(), authors_style, w, room / 3);
        let heading = Field::fit(&mut self.text, title.to_owned(), title_style, w, room - by.h);
        let top = bounds.y + (bounds.h - heading.h - gap - by.h) / 2;
        let r = Rect::new(bounds.x + (bounds.w - w) / 2, top, w, heading.h);
        let mut hints = Vec::new();
        let mut cx = DrawCx::new(&mut self.canvas, &mut self.text, &mut self.icons, t, &mut hints);
        heading.draw(&mut cx, r, HAlign::Center);
        by.draw(&mut cx, Rect { y: r.bottom() + gap, ..r }, HAlign::Center);
    }

    /// Keeps the reading for the next frame, and redraws only when something
    /// on screen shows it: a frame that changes nothing still copies the
    /// diff baseline.
    pub fn set_battery(&mut self, battery: Option<Battery>) {
        if self.battery != battery {
            self.battery = battery;
            if self.drawer.is_some() || self.stack.last().is_none_or(|s| s.shows_live_battery()) {
                self.needs_redraw = true;
            }
        }
    }

    /// Delivers an asynchronous startup frontlight reading without overwriting
    /// a value already set by the user.
    pub fn set_initial_frontlight(&mut self, light: Option<Frontlight>) {
        if self.frontlight.is_none()
            && let Some(light) = light
        {
            self.frontlight = Some(light);
            if let Some(drawer) = &mut self.drawer
                && drawer.set_frontlight(&self.theme, light)
            {
                self.needs_redraw = true;
            }
            self.on_background();
        }
    }

    /// Returns true when connection state changes, so the caller can discard
    /// the raw gesture that may have started before this modal appeared/closed.
    pub fn on_usb(&mut self, connected: bool) -> bool {
        if connected == self.usb_connected {
            return false;
        }
        self.usb_connected = connected;
        if !self.asleep {
            self.on_gesture(Gesture::Cancel(crate::geom::Point::default()));
        }
        self.usb_prompt = connected.then(|| {
            Box::new(crate::screens::prompts::UsbPrompt::new(&self.theme, self.canvas.bounds())) as Box<dyn Screen>
        });
        self.needs_redraw = true;
        true
    }

    pub fn schedule_wake_cleanup(&mut self) {
        if !self.asleep {
            self.wake_cleanup = Some(Instant::now() + Duration::from_millis(1500));
        }
    }

    pub fn on_wake(&mut self) {
        self.asleep = false;
        if let Some(services) = &self.services {
            services.wifi.resume();
            if let Some(net) = &self.net {
                net.probe();
            }
        }
        let now = Instant::now();
        for s in &mut self.stack {
            s.on_wake(now);
        }
        self.on_background();
        // A sleep with Wi-Fi off can leave positions waiting. With a book open
        // the reader's wake pull sends them; otherwise this does.
        if let Some(services) = &self.services
            && services.store.settings().progress_sync.sends_automatically()
            && services.store.sync().open().is_none()
        {
            use crate::sync::service::{Job, Trigger};
            services.store.sync().send(Job::Flush { trigger: Trigger::Wake, battery: self.battery });
        }
        // Sleep turned Wi-Fi off and its holds stopped counting; a running SSH
        // server holds it again, so the Kindle can still be reached.
        if let Some(services) = &self.services {
            let ssh = services.net.ssh_status();
            if ssh.known {
                services.wifi.keep(crate::platform::ssh::SSH_HOLD, ssh.running);
            }
        }
        self.refresh_all(RefreshMode::Full);
        // Use a bounded cleanup on every wake; firmware hibernation detection is
        // inconsistent on PW6, and this avoids reading Amazon's private state.
        self.schedule_wake_cleanup();
    }

    /// A screen is about to go on top of the current one.
    fn cover_top(&mut self) {
        // A fresh activation also distinguishes zero-sized or recycled boxes.
        self.notice_epoch = self.notice_epoch.wrapping_add(1);
        if let Some(screen) = self.stack.last_mut() {
            screen.set_covered(true);
        }
    }

    /// Recheck before presentation, including fit/recovery resume. Receipts and
    /// protected terminal results deliberately do not participate in this test.
    fn notice_relevant(toast: &Toast, stack: &[Box<dyn Screen>], epoch: u64) -> bool {
        !toast.contextual
            || stack.last().is_some_and(|screen| {
                toast.origin
                    == Some((
                        screen.as_ref() as *const dyn Screen as *const () as usize,
                        epoch,
                        screen.notice_context(),
                    ))
            })
    }

    fn validate_notice(&mut self) {
        let relevant =
            self.toast.as_ref().is_none_or(|toast| Self::notice_relevant(toast, &self.stack, self.notice_epoch));
        if !relevant {
            self.toast = None;
            self.toast_touch = false;
            self.needs_redraw = true;
        }
    }

    fn with_screen(&mut self, f: impl FnOnce(&mut dyn Screen, &mut EventCx) -> Action) {
        let Some(index) = self.stack.len().checked_sub(1) else { return };
        self.with_screen_at(index, f);
    }
    fn with_screen_at(&mut self, index: usize, f: impl FnOnce(&mut dyn Screen, &mut EventCx) -> Action) {
        let dark = self.dark_mode();
        let Some(screen) = self.stack.get_mut(index) else { return };
        let mut cx = EventCx {
            theme: &self.theme,
            screen: self.canvas.bounds(),
            now: Instant::now(),
            battery: self.battery,
            toast: &mut self.toast,
            forced: &mut self.forced,
            needs_redraw: &mut self.needs_redraw,
            swipe: &mut self.swipe,
            dark,
        };
        let action = f(screen.as_mut(), &mut cx);
        if let Some(toast) = &mut self.toast
            && toast.contextual
            && toast.origin.is_none()
        {
            toast.origin = Some((
                screen.as_ref() as *const dyn Screen as *const () as usize,
                self.notice_epoch,
                screen.notice_context(),
            ));
        }
        self.apply(action);
        self.validate_notice();
    }

    // Preflight the whole Settings session before popping anything. A covered
    // page can still own recovery. A direct entry has no Settings list below it.
    fn settings_caller_depth(&self) -> Option<usize> {
        use crate::screens::SettingsLayer;
        let mut keep = self.stack.len();
        for screen in self.stack.iter().rev() {
            match screen.settings_layer() {
                SettingsLayer::Outside => break,
                SettingsLayer::Blocked => return None,
                SettingsLayer::Page => keep -= 1,
                SettingsLayer::Root => {
                    keep -= 1;
                    break;
                }
            }
        }
        (keep > 0 && keep < self.stack.len()).then_some(keep)
    }

    fn return_to(&mut self, depth: usize) {
        self.notice_epoch = self.notice_epoch.wrapping_add(1);
        self.needs_redraw = true;
        if depth == 0 {
            self.request_exit();
            return;
        }
        self.stack.truncate(depth);
        self.with_screen(|screen, cx| {
            screen.on_return(cx);
            Action::None
        });
        self.on_background();
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::None => {}
            Action::Push(screen) => {
                self.cover_top();
                self.stack.push(screen);
                self.needs_redraw = true;
            }
            Action::Pop => self.return_to(self.stack.len().saturating_sub(1)),
            Action::CloseSettings => {
                if let Some(depth) = self.settings_caller_depth() {
                    self.stack[depth - 1].close_origin_tool();
                    self.return_to(depth);
                } else {
                    self.needs_redraw = true;
                }
            }
            Action::Exit => self.request_exit(),
            Action::ExitWith(code) => {
                self.exit = true;
                self.exit_code = Some(code);
            }
            Action::Orientation(o) => self.lock_orientation(o),
            Action::DarkMode(dark) => self.switch_dark(dark),
            Action::DarkRefresh(dark) => {
                self.dark_refresh_request = Some(dark);
                if self.dark_mode() {
                    self.refresh_all(RefreshMode::Full);
                }
            }
            Action::AutoRotate(mode) => self.auto_rotate_changed(mode),
            Action::UiFont(font) => {
                if self.stack.len() > 1 && self.stack.last().is_some_and(|s| s.name() == "Interface font") {
                    self.stack.pop();
                    self.notice_epoch = self.notice_epoch.wrapping_add(1);
                    self.with_screen(|screen, cx| {
                        screen.on_return(cx);
                        Action::None
                    });
                }
                self.relayout_blocked = false;
                self.ui_font_request = Some(font);
            }
            Action::OpenTopDrawer => self.open_drawer(),
            Action::OpenSettings(page) => self.open_settings(page),
            Action::OpenTransfer => self.open_transfer(),
            Action::Brightness(delta) => {
                if let Some(light) = self.frontlight {
                    let top = self.light_range.brightness as i16;
                    let level = (light.brightness as i16 + delta as i16).clamp(0, top) as u8;
                    if level != light.brightness {
                        let light = Frontlight { brightness: level, warmth: light.warmth };
                        self.frontlight = Some(light);
                        self.light_request = Some(light);
                    }
                }
            }
            Action::AskExit => {
                let ssh = self.services.as_ref().is_some_and(|s| s.net.ssh_status().running);
                self.show_exit_prompt(ssh);
            }
        }
        self.validate_notice();
        self.finish_dark_wait_if_ready();
    }
}

#[cfg(test)]
mod tests;
