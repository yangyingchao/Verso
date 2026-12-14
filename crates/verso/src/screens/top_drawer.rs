//! The Top Drawer: quick settings pulled down from the top edge over Home,
//! Library and the reader.
//!
//! The app owns the drawer (`App`), drawn above the screen stack and below
//! its prompts and toasts. It shows the clock, battery, Light and Warmth (a
//! tap on a row's icon or label switches it between 0 and its on level,
//! `TopDrawer::switch_light`), and
//! a grid of up to 12 tiles the reader chooses in Settings → Display → Interface →
//! Top Drawer (`Settings::drawer_tiles`, read each time the drawer opens),
//! Settings always last. A Bluetooth tile shows
//! once a reading finds the device has it, a Page turn animation tile
//! where the display can animate, and a Swap page buttons tile on Kindles
//! with page buttons; a Sync tile while progress sync isn't Off
//! (`TileSupport`). The Orientation tile swaps the
//! grid for the rotation panel (`RotationPicker`) in place, growing the drawer only where the tiles are
//! shorter than the picker; on devices with a motion sensor a row below
//! the picker chooses Auto-rotate's mode, and the tile reads Locked, Auto,
//! Portrait or Landscape. Wi-Fi and SSH switch on [`DrawerWorker`]'s thread, so
//! opening the drawer or tapping a tile never waits on `lipc` or the mDNS
//! responder. Bluetooth switches on a thread of its own: it can take tens of
//! seconds, and mustn't hold up the others.
//!
//! A long press on a tile (finger still down) opens the settings page behind
//! it as `DrawerEvent::OpenSettings` (`Tile::settings_page`; Bluetooth, Screenshot,
//! Report, About, Exit and Settings have none) instead of switching it. The
//! page is pushed alone, so Back returns to the screen under the drawer, and
//! the movements and lift that follow reach the new page, which ignores them
//! because it saw no `Down`.

mod draw;
mod input;
mod layout;
mod ssh_recheck;
mod state;
mod tiles;
mod worker;

use layout::{row_parts, row_parts_auto};
pub use tiles::shown_tiles;

use crate::lock::MutexExt;
use std::borrow::Cow;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::geom::{Point, Rect};
use crate::gfx::{HAlign, Icon, Weight};
use crate::i18n::L10n;
use crate::platform::{Edge, Frontlight, LightRange, NetError, Orientation, RefreshMode, Waker, bluetooth, ssh, wifi};
use crate::screens::{TopDrawerBook, format};
use crate::store::{AutoRotate, KeptLight, MAX_DRAWER_TILES};
use crate::ui::gesture::{Direction, Gesture};
use crate::ui::theme::{FILL, INK, INK_FILL, INK2, LINE, PAPER, Theme};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::{IconButton, RotationPicker, Segmented, Slider, SliderEvent, rotation_picker};

/// While the server runs and Wi-Fi is on but the SSH address or name isn't
/// there yet (Wi-Fi still connecting), the status is read again this often,
/// for this long. Shared by the Top Drawer and Settings → Wi-Fi & transfer.
pub const SSH_RECHECK: Duration = Duration::from_secs(2);
pub const SSH_RECHECK_FOR: Duration = Duration::from_secs(90);
/// How long the Screenshot tile's tap waits before capturing.
pub const SCREENSHOT_DELAY: Duration = Duration::from_secs(3);

/// State machine for re-reading an incomplete SSH status (running with Wi-Fi
/// on, no switch pending, and missing address or hostname), plus a one-shot
/// re-read after sleep.
#[derive(Clone, Debug)]
pub struct SshRecheck {
    read_at: Instant,
    until: Instant,
    on_wake: bool,
}

/// A quick-settings tile. Saved by name in `Settings::drawer_tiles`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tile {
    Wifi,
    Bluetooth,
    Ssh,
    DarkMode,
    Orientation,
    Refresh,
    Transfer,
    Settings,
    Sleep,
    Exit,
    Report,
    PageAnimation,
    SwapPageButtons,
    Sync,
    Screenshot,
    /// Opens the About page. Saved as `system_info`, its first name, so
    /// drawers that already show it keep it.
    #[serde(rename = "system_info")]
    About,
}

/// The tiles only some Kindles can show: Bluetooth once a reading finds
/// it, Page turn animation where the display can (`Store::has_page_animation`),
/// Swap page buttons where there are some (`Store::has_page_buttons`),
/// and Sync while progress sync isn't Off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TileSupport {
    pub bluetooth: bool,
    pub page_animation: bool,
    pub page_buttons: bool,
    pub sync: bool,
}

/// How a tile looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileState {
    /// White, black outline: off, or an action.
    Off,
    /// Solid black: Wi-Fi or Bluetooth on, SSH running, Dark mode, Page
    /// turn animation or Swap page buttons on.
    On,
    /// Light gray with a dashed outline: switching; taps are ignored.
    Pending,
}

/// What a touch on the drawer asks the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawerEvent {
    Close,
    /// Close the open book and return to Home/Library.
    CloseBook,
    /// Open in-book search.
    Search,
    /// Light or warmth moved: set the frontlight.
    Light(Frontlight),
    /// The Light row's Auto button: follow the ambient light sensor on or off.
    AutoBrightness(bool),
    /// The Light icon was tapped: switch the frontlight off, or back on.
    LightToggle,
    /// Turn Wi-Fi on or off.
    Wifi(bool),
    /// Turn Bluetooth on or off.
    Bluetooth(bool),
    /// Read the Wi-Fi state again (it couldn't be read).
    Probe,
    /// Start or stop the SSH server.
    Ssh(bool),
    /// Switch dark mode on or off.
    DarkMode(bool),
    /// Switch the page turn animation on or off.
    PageAnimation(bool),
    /// Swap the page buttons or put them back.
    SwapPageButtons(bool),
    /// Progress sync's *Sync now*.
    Sync,
    /// A tap on Screenshot: save one after a short delay.
    Screenshot,
    /// Turn the screen.
    Orientation(Orientation),
    /// The rotation panel's Auto-rotate choice.
    AutoRotate(AutoRotate),
    /// Flash the whole screen to clear ghosting.
    Refresh,
    /// Open Wi-Fi transfer.
    Transfer,
    /// Open Settings.
    Settings,
    /// Put the Kindle to sleep, as the power button does.
    Sleep,
    /// Leave Verso for the Kindle's home.
    Exit,
    /// Save a problem report.
    Report,
    /// Open a settings page alone over whatever is showing: the About tile,
    /// or a long press on a tile with a page of its own
    /// (`Tile::settings_page`).
    OpenSettings(crate::screens::settings::PageId),
}

/// Where everything in the drawer goes, from the screen size alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawerLayout {
    /// The visible panel, flush with the top, left and right edges.
    pub panel: Rect,
    /// Status strip (Home/Library) or book header (in a book).
    pub status: Rect,
    /// Compact SSH address line below the book header while SSH runs.
    pub ssh_note: Option<Rect>,
    /// Top edges of the hairlines below the status strip and the sliders.
    pub dividers: Vec<i32>,
    /// Whole slider rows (icon, label, slider, value): Light, then Warmth.
    pub sliders: Vec<Rect>,
    pub tiles: Vec<Rect>,
    /// Where the rotation panel replaces the tiles: their area, made tall
    /// enough for the picker (`show_rotation` makes room for it).
    pub rotation: Rect,
    /// The pill above the bottom edge.
    pub handle: Rect,
    /// How far `show_rotation` moved the handle down.
    shifted: i32,
}

/// The rotation panel, in place of the tiles while open: a back arrow and
/// title, the hint below them, and the picker. With a motion sensor, a row
/// across the bottom has the Auto-rotate label and its four modes.
struct RotationPanel {
    back: IconButton,
    title: Rect,
    hint: Rect,
    picker: RotationPicker,
    /// The modes and their label, on devices with the sensor.
    auto: Option<(Segmented, Rect)>,
}

/// The parts of one slider row.
#[derive(Clone, Copy)]
struct RowParts {
    icon: Rect,
    label: Rect,
    slider: Rect,
    value: Rect,
    /// The Light row's Auto button; `None` on the Warmth row, and on Light
    /// without an ambient light sensor. The Warmth slider still ends where
    /// Light's does, so the rows line up.
    auto: Option<Rect>,
}

/// Wi-Fi, Bluetooth and SSH as the drawer shows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetState {
    /// Whether Wi-Fi is on. None until the first reading arrives, or when it
    /// couldn't be read.
    pub wifi: Option<bool>,
    /// A Wi-Fi reading is on its way ("Checking…" until the first one).
    pub probing: bool,
    /// Turning Wi-Fi on (true) or off.
    pub wifi_pending: Option<bool>,
    /// Automatic Wi-Fi mode, and whether the reader's manual hold is on in it.
    pub wifi_auto: bool,
    pub wifi_manual: bool,
    /// Whether Bluetooth is on. None until a reading succeeds, so for good on
    /// a device without it.
    pub bluetooth: Option<bool>,
    /// Turning Bluetooth on (true) or off.
    pub bluetooth_pending: Option<bool>,
    pub ssh: ssh::Status,
    /// Starting (true) or stopping the SSH server.
    pub ssh_pending: Option<bool>,
    /// Counts finished switches and readings.
    pub finished: u64,
}

/// What the worker calls: the device, or a fake in tests. Wi-Fi goes
/// through the `wifi::Keeper`.
pub trait NetOps: Send + Sync {
    fn bluetooth_enabled(&self) -> Option<bool>;
    fn set_bluetooth(&self, on: bool) -> anyhow::Result<()>;
    fn ssh_status(&self) -> ssh::Status;
    fn ssh_start(&self, hostname: &str) -> anyhow::Result<()>;
    fn ssh_stop(&self) -> anyhow::Result<()>;
}

/// The real Wi-Fi and SSH controls.
pub struct DeviceNet;

enum Job {
    Probe,
    /// Turns Wi-Fi off by hand with Automatic mode off, stopping SSH first.
    WifiOff,
    Ssh {
        on: bool,
        hostname: String,
    },
}

struct Shared {
    state: NetState,
    /// Failures to show as toasts.
    errors: Vec<NetError>,
}

struct WorkerThread {
    tx: mpsc::Sender<Job>,
    join: JoinHandle<()>,
}

/// Reads Bluetooth and switches SSH on one background thread, one job at a
/// time, so quick taps or closing the drawer or Wi-Fi page mid-switch can't
/// race. Wi-Fi switches go to the keeper, after stopping SSH on this thread
/// where that comes first. Owned by the app (shared by the Top Drawer and
/// Settings → Wi-Fi & transfer), so a switch carries on and its result is kept
/// after either screen closes. The thread starts with the first job.
pub struct DrawerWorker {
    ops: Arc<dyn NetOps>,
    wifi: Arc<wifi::Keeper>,
    shared: Arc<Mutex<Shared>>,
    waker: Waker,
    worker: Mutex<Option<WorkerThread>>,
}

/// The open drawer. Created when it opens and dropped when it closes.
pub struct TopDrawer {
    screen: Rect,
    orientation: Orientation,
    dark: bool,
    /// Open book context when pulled down inside a book; None on Home/Library.
    book: Option<TopDrawerBook>,
    back: Option<IconButton>,
    search: Option<IconButton>,
    /// Where the in-book search button sits, also without one (a comic):
    /// the clock and title keep their places.
    search_slot: Rect,
    layout: DrawerLayout,
    light: Option<Slider>,
    warmth: Option<Slider>,
    /// The Light row's Auto button: showing, pressed, and on or off.
    /// `None` without an ambient light sensor (or a frontlight reading).
    auto_button: Option<(bool, Press)>,
    /// Where the Auto button sits (its rect in `place`).
    auto_rect: Option<Rect>,
    /// Its tap rect: `auto_rect` grown to at least a target (like a slider's).
    auto_hit: Rect,
    /// Where a tap switches the light off and back on: the Light icon, made
    /// big enough to hit. Empty without a frontlight.
    light_icon: Rect,
    /// The sliders' top step on this model.
    range: LightRange,
    /// The levels a tap on the Light or Warmth label restores: the last
    /// nonzero level the reader left (or the drawer opened at). `None` until
    /// one is known; the tap then uses half the range.
    light_on: Option<u8>,
    warmth_on: Option<u8>,
    /// `Settings::light_on` as the drawer opened, so closing saves only a change.
    saved_on: Option<KeptLight>,
    /// The Light and Warmth rows' icon and label: taps there switch the row
    /// off and back on.
    switches: [Press; 2],
    switch_hits: [Rect; 2],
    /// The saved tiles (`Settings::drawer_tiles`); `tiles` is what shows.
    chosen: Vec<Tile>,
    tiles: Vec<(Tile, Press)>,
    /// The rotation panel, placed with the rest and shown in place of the
    /// tiles while `rotation_open`. The drawer always opens on the tiles.
    rotation: RotationPanel,
    rotation_open: bool,
    /// Auto-rotate's mode; `None` without a motion sensor.
    auto_rotate: Option<AutoRotate>,
    /// Page turn animation on or off; `None` where the display can't.
    page_animation: Option<bool>,
    /// Swap page buttons on or off; `None` without page buttons.
    swap_page_buttons: Option<bool>,
    /// Progress sync isn't Off: the Sync tile shows.
    sync: bool,
    net: NetState,
    clock: Option<String>,
    clock_due: Instant,
    /// The current touch started below the drawer.
    outside: bool,
    /// Active UI locale.
    l10n: L10n,
    /// The network state when the current touch went down: a tile acts on
    /// what the finger saw, even if a switch finished while it was held.
    press_net: Option<NetState>,
    ssh_recheck: SshRecheck,
    ssh_read_at: Instant,
    ssh_recheck_until: Instant,
}

impl TopDrawer {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        t: &Theme,
        screen: Rect,
        orientation: Orientation,
        dark: bool,
        light: Option<Frontlight>,
        range: LightRange,
        net: NetState,
        tiles: Vec<Tile>,
        book: Option<TopDrawerBook>,
        now: Instant,
    ) -> Self {
        let mut drawer = Self {
            range,
            chosen: tiles,
            screen,
            orientation,
            dark,
            book,
            back: None,
            search: None,
            search_slot: Rect::default(),
            layout: DrawerLayout::new(t, screen, 0, 7, false, false),
            light: None,
            warmth: None,
            light_icon: Rect::default(),
            tiles: Vec::new(),
            rotation: RotationPanel::new(t, Rect::default(), orientation, None),
            rotation_open: false,
            auto_rotate: None,
            page_animation: None,
            swap_page_buttons: None,
            sync: false,
            net,
            clock: None,
            clock_due: now,
            outside: false,
            ssh_read_at: now,
            ssh_recheck_until: now + SSH_RECHECK_FOR,
        };
        drawer.read_clock(now);
        if let Some(light) = light {
            drawer.make_sliders(light);
        }
        drawer.place(t);
        drawer
    }

    /// On devices with a motion sensor: auto-rotate's mode.
    pub fn with_auto_rotate(mut self, t: &Theme, auto_rotate: Option<AutoRotate>) -> Self {
        self.auto_rotate = auto_rotate;
        self.place(t);
        self
    }

    /// Where the display can: whether the page turn animation is on.
    pub fn with_page_animation(mut self, t: &Theme, page_animation: Option<bool>) -> Self {
        self.page_animation = page_animation;
        self.place(t);
        self
    }

    /// Puts the tile back after a failed save.
    pub fn set_page_animation(&mut self, on: bool) {
        if self.page_animation.is_some() {
            self.page_animation = Some(on);
        }
    }

    /// With page buttons: whether they are swapped.
    pub fn with_swap_page_buttons(mut self, t: &Theme, swapped: Option<bool>) -> Self {
        self.swap_page_buttons = swapped;
        self.place(t);
        self
    }

    /// Shows the Sync tile: progress sync isn't Off.
    pub fn with_sync(mut self, t: &Theme, sync: bool) -> Self {
        self.sync = sync;
        self.place(t);
        self
    }

    /// Puts the tile back after a failed save.
    pub fn set_swap_page_buttons(&mut self, on: bool) {
        if self.swap_page_buttons.is_some() {
            self.swap_page_buttons = Some(on);
        }
    }

    /// Puts the choice back after a failed save.
    pub fn set_auto_rotate(&mut self, mode: AutoRotate) {
        if self.auto_rotate.is_some() {
            self.auto_rotate = Some(mode);
            if let Some((modes, _)) = &mut self.rotation.auto {
                modes.selected = AutoRotate::ALL.iter().position(|&m| m == mode).unwrap_or(0);
            }
        }
    }

    /// The Auto-rotate mode's segment, while the panel is open.
    #[cfg(test)]
    pub fn auto_rotate_choice(&self, mode: AutoRotate) -> Option<Rect> {
        let i = AutoRotate::ALL.iter().position(|&m| m == mode)?;
        let (modes, _) = self.rotation.auto.as_ref().filter(|_| self.rotation_open)?;
        modes.segments().get(i).copied()
    }

    /// The visible panel.
    #[cfg(test)]
    pub fn rect(&self) -> Rect {
        self.layout.panel
    }

    pub fn net(&self) -> &NetState {
        &self.net
    }

    /// Snapshot of visible control state that `on_gesture` can change without
    /// emitting an event (pressed header buttons or non-pending tiles, and
    /// the rotation panel: open, its back arrow or an arrow pressed).
    pub(crate) fn visual_state(&self) -> (bool, bool, u32, Option<(bool, Option<Edge>)>) {
        let back = self.back.as_ref().is_some_and(IconButton::is_pressed);
        let search = self.search.as_ref().is_some_and(IconButton::is_pressed);
        let mut tiles = 0u32;
        for (i, (tile, press)) in self.tiles.iter().enumerate() {
            if press.is_down() && self.tile_view(*tile).0 != TileState::Pending {
                tiles |= 1 << i;
            }
        }
        let r = &self.rotation;
        let rotation = self.rotation_open.then(|| (r.back.is_pressed(), r.picker.pressed()));
        (back, search, tiles, rotation)
    }

    #[cfg(test)]
    pub fn rotation_arrow(&self, edge: Edge) -> Option<Rect> {
        self.rotation_open.then(|| self.rotation.picker.arrow_rect(edge))
    }

    #[cfg(test)]
    pub fn rotation_back(&self) -> Option<Rect> {
        self.rotation_open.then(|| self.rotation.back.rect())
    }

    #[cfg(test)]
    pub fn layout(&self) -> &DrawerLayout {
        &self.layout
    }

    #[cfg(test)]
    pub fn back_rect(&self) -> Option<Rect> {
        self.back.as_ref().map(IconButton::rect)
    }

    #[cfg(test)]
    pub fn search_rect(&self) -> Option<Rect> {
        self.search.as_ref().map(IconButton::rect)
    }

    /// The saved tiles in their order, without those the device can't use
    /// (Bluetooth until a reading finds it), as `shown_tiles`.
    pub fn tile_kinds(&self) -> Vec<Tile> {
        let support = TileSupport {
            bluetooth: self.net.bluetooth.is_some(),
            page_animation: self.page_animation.is_some(),
            page_buttons: self.swap_page_buttons.is_some(),
            sync: self.sync,
        };
        shown_tiles(&self.chosen, support)
    }

    /// One step per powerd step, like the Kindle's own sliders.
    fn make_sliders(&mut self, light: Frontlight) {
        let (b, w) = (self.range.brightness as f32, self.range.warmth as f32);
        self.light = Some(Slider::new(0.0, b, 1.0, (light.brightness as f32).min(b)));
        self.warmth = light.warmth.map(|v| Slider::new(0.0, w, 1.0, (v as f32).min(w)));
    }

    fn book_narrow(&self, t: &Theme) -> bool {
        self.screen.w < t.mm(100.0)
    }

    fn place(&mut self, t: &Theme) {
        let kinds = self.tile_kinds();
        let sliders = usize::from(self.light.is_some()) + usize::from(self.warmth.is_some());
        let in_book = self.book.is_some();
        let ssh_note = in_book && self.net_note().is_some();
        self.layout = DrawerLayout::new(t, self.screen, sliders, kinds.len(), in_book, ssh_note);
        if in_book {
            let s = self.layout.status;
            let mut back = IconButton::new(Icon::ArrowLeft);
            back.place_at(Point::new(self.screen.x + t.margin + t.target / 2 - t.mm(2.0), s.center().y), t);
            let bat_w = t.mm(13.0);
            let search_right = if self.book_narrow(t) {
                s.right() - bat_w - t.mm(1.0)
            } else {
                s.right() - bat_w - t.mm(2.2) - t.mm(8.5) - t.mm(0.5)
            };
            let mut search = IconButton::new(Icon::Search);
            search.place_at(Point::new(search_right - t.target / 2, s.center().y), t);
            self.back = Some(back);
            self.search_slot = search.rect();
            self.search = self.book.as_ref().is_some_and(|b| b.searchable).then_some(search);
        } else {
            self.back = None;
            self.search = None;
        }
        self.tiles = kinds.into_iter().map(|k| (k, Press::default())).collect();
        let need = RotationPanel::height(t, self.auto_rotate.is_some());
        self.layout.rotation.h = self.layout.rotation.h.max(need);
        self.layout.show_rotation(self.rotation_open, self.screen);
        self.rotation = RotationPanel::new(t, self.layout.rotation, self.orientation, self.auto_rotate);
        let wide = self.screen.w > self.screen.h;
        let rows = self.layout.sliders.clone();
        for (slider, row) in [&mut self.light, &mut self.warmth].into_iter().zip(rows) {
            if let Some(s) = slider {
                s.place(row_parts(t, row, wide).slider, t);
            }
        }
        self.light_icon = match self.layout.sliders.first() {
            Some(row) if self.light.is_some() => row_parts(t, *row, wide).icon.at_least(t.target, t.target),
            _ => Rect::default(),
        };
    }

    /// Moves the light slider to `brightness`, clamped to the model's top step.
    pub fn set_light_level(&mut self, brightness: u8) {
        if let Some(s) = &mut self.light {
            s.value = (brightness as f32).min(s.max);
        }
    }

    /// Adds the light controls if the drawer opened before the startup
    /// frontlight reading arrived. True if the drawer changed.
    pub fn set_frontlight(&mut self, t: &Theme, light: Frontlight) -> bool {
        if self.light.is_some() {
            return false;
        }
        self.make_sliders(light);
        self.place(t);
        true
    }

    /// New Wi-Fi/SSH state from the worker.
    pub fn set_net(&mut self, t: &Theme, net: NetState, now: Instant) {
        let finished = net.finished != self.net.finished;
        let before = self.tile_kinds();
        let had_note = self.layout.ssh_note.is_some();
        self.net = net;
        let wants_note = self.book.is_some() && self.net_note().is_some();
        if self.tile_kinds() != before || wants_note != had_note {
            self.place(t);
        }
        if finished {
            // A switch just finished: Wi-Fi may still be connecting.
            self.ssh_read_at = now;
            self.ssh_recheck_until = now + SSH_RECHECK_FOR;
        }
    }

    fn ssh_incomplete(&self) -> bool {
        let s = &self.net;
        s.ssh.running
            && s.ssh_pending.is_none()
            && s.wifi == Some(true)
            && (s.ssh.address.is_none() || s.ssh.hostname.is_none())
    }

    fn ssh_recheck_due(&self) -> Option<Instant> {
        (self.ssh_incomplete() && self.ssh_read_at < self.ssh_recheck_until)
            .then(|| (self.ssh_read_at + SSH_RECHECK).min(self.ssh_recheck_until))
    }

    fn read_clock(&mut self, now: Instant) {
        self.clock = crate::clock::LocalTime::now().map(|t| t.h24());
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        self.clock_due = now + Duration::from_secs(60 - unix % 60);
    }

    /// The next minute (for the clock), or the next SSH re-read.
    pub fn deadline(&self) -> Option<Instant> {
        Some(self.ssh_recheck_due().map_or(self.clock_due, |d| d.min(self.clock_due)))
    }

    /// Updates the clock and re-reads an incomplete SSH status when due.
    /// True if anything visible changed.
    pub fn on_tick(&mut self, now: Instant, worker: &DrawerWorker) -> bool {
        let mut changed = false;
        if now >= self.clock_due {
            let before = self.clock.clone();
            self.read_clock(now);
            changed |= self.clock != before;
        }
        if self.ssh_recheck_due().is_some_and(|d| now >= d) {
            self.ssh_read_at = now;
            let ssh = worker.read_ssh();
            if ssh != self.net.ssh {
                self.net.ssh = ssh;
                changed = true;
            }
        }
        changed
    }

    /// The look and labels of a tile. Transfer uses concise labels when tiles
    /// are narrow.
    pub fn tile_view(&self, tile: Tile) -> (TileState, Icon, &'static str, String) {
        let narrow = self.tiles.len() >= 6;
        match tile {
            Tile::Wifi => {
                let (state, sub) = match (self.net.wifi_pending, self.net.wifi) {
                    (Some(true), _) => (TileState::Pending, "Turning on…"),
                    (Some(false), _) => (TileState::Pending, "Turning off…"),
                    // Automatic mode: "On" only for the reader's own hold.
                    (None, Some(true)) if self.net.wifi_auto && !self.net.wifi_manual => (TileState::On, "Auto"),
                    (None, Some(true)) => (TileState::On, "On"),
                    (None, Some(false)) if self.net.wifi_auto => (TileState::Off, "Auto"),
                    (None, Some(false)) => (TileState::Off, "Off"),
                    (None, None) if self.net.probing => (TileState::Off, "Checking…"),
                    (None, None) => (TileState::Off, "Unknown"),
                };
                (state, tile.icon(), "Wi-Fi", sub.to_owned())
            }
            Tile::Bluetooth => {
                let (state, sub) = match (self.net.bluetooth_pending, self.net.bluetooth) {
                    (Some(true), _) => (TileState::Pending, "Turning on…"),
                    (None, Some(true)) => (TileState::On, "On"),
                    // Turning off shows as off at once: the firmware can take
                    // 20 s over it, and a failure turns the tile back on.
                    (Some(false), _) | (None, _) => (TileState::Off, "Off"),
                };
                (state, tile.icon(), "Bluetooth", sub.to_owned())
            }
            Tile::Ssh => {
                let (state, sub) = match self.net.ssh_pending {
                    Some(true) => (TileState::Pending, "Starting…".to_owned()),
                    Some(false) => (TileState::Pending, "Stopping…".to_owned()),
                    None if self.net.ssh.running => (TileState::On, format!("On · :{}", ssh::PORT)),
                    None if self.net.ssh.unavailable.is_some() => (TileState::Off, "Unavailable".to_owned()),
                    None => (TileState::Off, "Off".to_owned()),
                };
                (state, tile.icon(), "SSH", sub)
            }
            Tile::DarkMode => {
                let (state, sub) = if self.dark { (TileState::On, "On") } else { (TileState::Off, "Off") };
                (state, tile.icon(), "Dark mode", sub.to_owned())
            }
            Tile::Orientation => {
                let icon = if self.orientation.is_landscape() { Icon::Landscape } else { Icon::Portrait };
                let (state, sub) = match self.auto_rotate {
                    Some(AutoRotate::Off) => (TileState::Off, "Locked"),
                    Some(AutoRotate::All) => (TileState::On, "Auto"),
                    Some(mode) => (TileState::On, mode.label()),
                    None => (TileState::Off, orientation_name(self.orientation, false)),
                };
                (state, icon, "Orientation", sub.to_owned())
            }
            Tile::Refresh => (TileState::Off, tile.icon(), "Refresh", "Clear screen".to_owned()),
            Tile::Transfer if narrow => (TileState::Off, tile.icon(), "Transfer", "Web app".to_owned()),
            Tile::Transfer => (TileState::Off, tile.icon(), "Wi-Fi transfer", "Books & files".to_owned()),
            Tile::Settings => (TileState::Off, tile.icon(), "Settings", "All options".to_owned()),
            Tile::Sleep => (TileState::Off, tile.icon(), "Sleep", "Now".to_owned()),
            Tile::Exit => (TileState::Off, tile.icon(), "Exit", "To Kindle".to_owned()),
            Tile::Report => (TileState::Off, tile.icon(), "Report", "Problem report".to_owned()),
            Tile::PageAnimation => {
                let (state, sub) =
                    if self.page_animation == Some(true) { (TileState::On, "On") } else { (TileState::Off, "Off") };
                (state, tile.icon(), "Animation", sub.to_owned())
            }
            Tile::SwapPageButtons => {
                let (state, sub) =
                    if self.swap_page_buttons == Some(true) { (TileState::On, "On") } else { (TileState::Off, "Off") };
                (state, tile.icon(), "Swap keys", sub.to_owned())
            }
            Tile::Sync => (TileState::Off, tile.icon(), "Sync", "Now".to_owned()),
        }
    }

    pub fn on_gesture(&mut self, g: &Gesture) -> Option<DrawerEvent> {
        if let Gesture::Down(p) = *g {
            self.outside = !self.layout.panel.contains(p);
        }
        // A slider owns a drag that started on it, wherever it ends (a vertical
        // swipe across it isn't a drag: that closes the drawer). Their touch
        // areas can overlap a little: light takes the touch first.
        let mut moved = false;
        if let Some(s) = &mut self.light {
            moved |= s.on_gesture(g).is_some();
        }
        if !self.light.as_ref().is_some_and(Slider::is_dragging)
            && let Some(s) = &mut self.warmth
        {
            moved |= s.on_gesture(g).is_some();
        }
        if moved {
            return Some(DrawerEvent::Light(Frontlight {
                brightness: self.light.as_ref().map_or(0, |s| s.value as u8),
                warmth: self.warmth.as_ref().map(|s| s.value as u8),
            }));
        }
        if self.light.as_ref().is_some_and(Slider::is_dragging) || self.warmth.as_ref().is_some_and(Slider::is_dragging)
        {
            return None;
        }
        if self.outside {
            return matches!(g, Gesture::Tap(_) | Gesture::Swipe { dir: Direction::Up, .. })
                .then_some(DrawerEvent::Close);
        }
        // The Light icon switches the light off and back on; the row's slider
        // keeps its own touch.
        if let Gesture::Tap(p) = *g
            && self.light_icon.contains(p)
        {
            return Some(DrawerEvent::LightToggle);
        }
        if matches!(g, Gesture::Swipe { dir: Direction::Up, .. }) {
            return Some(DrawerEvent::Close);
        }
        if let Some(back) = &mut self.back
            && back.on_gesture(g)
        {
            return Some(DrawerEvent::CloseBook);
        }
        if let Some(search) = &mut self.search
            && search.on_gesture(g)
        {
            return Some(DrawerEvent::Search);
        }
        if self.rotation_open {
            if self.rotation.back.on_gesture(g) {
                self.rotation_open = false;
                self.layout.show_rotation(false, self.screen);
                return None;
            }
            if let Some((modes, _)) = &mut self.rotation.auto
                && let Some(i) = modes.on_gesture(g)
            {
                let mode = AutoRotate::ALL[i];
                self.auto_rotate = Some(mode);
                return Some(DrawerEvent::AutoRotate(mode));
            }
            return self.rotation.picker.on_gesture(g).map(DrawerEvent::Orientation);
        }
        let mut tapped = None;
        for (i, (tile, press)) in self.tiles.iter_mut().enumerate() {
            let area = self.layout.tiles.get(i).copied().unwrap_or_default();
            if press.on_gesture(g, area) == Some(PressEvent::Tap) {
                tapped = Some(*tile);
            }
        }
        self.activate(tapped?)
    }

    fn activate(&mut self, tile: Tile) -> Option<DrawerEvent> {
        let net = &self.net;
        match tile {
            Tile::Wifi if net.wifi_pending.is_some() => None,
            Tile::Wifi => match net.wifi {
                // Automatic mode: take the manual hold, or drop it (back to Auto).
                Some(_) if net.wifi_auto => Some(DrawerEvent::Wifi(!net.wifi_manual)),
                Some(on) => Some(DrawerEvent::Wifi(!on)),
                None if net.probing => None,
                None => Some(DrawerEvent::Probe),
            },
            Tile::Bluetooth => match net.bluetooth_pending {
                Some(true) => None,
                Some(false) => Some(DrawerEvent::Bluetooth(true)),
                None => net.bluetooth.map(|on| DrawerEvent::Bluetooth(!on)),
            },
            Tile::Ssh if net.ssh_pending.is_some() => None,
            Tile::Ssh if !net.ssh.running && net.ssh.unavailable.is_some() => None,
            Tile::Ssh => Some(DrawerEvent::Ssh(!net.ssh.running)),
            Tile::DarkMode => Some(DrawerEvent::DarkMode(!self.dark)),
            Tile::Orientation => {
                self.rotation_open = true;
                self.layout.show_rotation(true, self.screen);
                None
            }
            Tile::Refresh => Some(DrawerEvent::Refresh),
            Tile::Transfer => Some(DrawerEvent::Transfer),
            Tile::Settings => Some(DrawerEvent::Settings),
            Tile::Sleep => Some(DrawerEvent::Sleep),
            Tile::Exit => Some(DrawerEvent::Exit),
            Tile::Report => Some(DrawerEvent::Report),
            Tile::PageAnimation => {
                let on = !self.page_animation?;
                self.page_animation = Some(on);
                Some(DrawerEvent::PageAnimation(on))
            }
            Tile::SwapPageButtons => {
                let on = !self.swap_page_buttons?;
                self.swap_page_buttons = Some(on);
                Some(DrawerEvent::SwapPageButtons(on))
            }
            Tile::Sync => Some(DrawerEvent::Sync),
        }
    }

    pub fn draw(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let r = self.layout.panel;
        // Like a bottom sheet turned over: the top edge is off screen, and
        // the side borders just past the screen edges, so only the two
        // bottom corners show, rounded.
        let extra = t.radius_sheet as i32 * 2;
        let shape = Rect::new(r.x - t.border, r.y - extra, r.w + 2 * t.border, r.h + extra);
        cx.canvas.fill_rounded_rect(shape, t.radius_sheet, PAPER);
        cx.canvas.stroke_rounded_rect(shape, t.radius_sheet, t.border as f32, INK);
        self.draw_status(cx);
        for &y in &self.layout.dividers {
            cx.fill(Rect::new(self.layout.status.x, y, self.layout.status.w, t.hairline), LINE);
        }
        self.draw_sliders(cx);
        if self.rotation_open {
            self.draw_rotation(cx);
        } else {
            for i in 0..self.tiles.len() {
                self.draw_tile(cx, i);
            }
        }
        let h = self.layout.handle;
        cx.canvas.fill_rounded_rect(h, h.h as f32 / 2.0, LINE);
    }

    fn draw_status(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        let s = self.layout.status;
        if let Some(book) = &self.book {
            if let Some(back) = &self.back {
                back.draw(cx);
            }
            if let Some(search) = &self.search {
                search.draw(cx);
            }
            let mut right = s.right();
            if let Some(battery) = cx.battery {
                let label = format!("{}%", battery.percent.min(100));
                let w = t.mm(5.4) + t.mm(0.8) + cx.text.width(&label, t.small).ceil() as i32 + 2;
                let rect = Rect::new(s.right() - w, s.y, w, s.h);
                cx.battery_indicator(rect);
                right = rect.x - t.mm(2.2);
            }
            let search_right = self.search_slot.right();
            if !self.book_narrow(t)
                && let Some(clock) = &self.clock
            {
                let clock_x = search_right + t.mm(0.5);
                if right > clock_x {
                    cx.line(clock, t.small.gray(INK2), Rect::new(clock_x, s.y, right - clock_x, s.h), HAlign::Right);
                }
            }
            let title_x = self.screen.x + t.margin + t.target - t.mm(1.0);
            let title_right = self.search_slot.x - t.mm(1.0);
            if title_right > title_x {
                cx.line(&book.title, t.button, Rect::new(title_x, s.y, title_right - title_x, s.h), HAlign::Left);
            }
            if let (Some(note_rect), Some(note)) = (self.layout.ssh_note, self.net_note()) {
                cx.line(&format!("SSH · {note}"), t.caption.gray(INK2), note_rect, HAlign::Left);
            }
            return;
        }
        let mut right = s.right();
        if let Some(battery) = cx.battery {
            let label = format!("{}%", battery.percent.min(100));
            let w = t.mm(5.4) + t.mm(0.8) + cx.text.width(&label, t.small).ceil() as i32 + 2;
            let rect = Rect::new(s.right() - w, s.y, w, s.h);
            cx.battery_indicator(rect);
            right = rect.x - t.mm(3.0);
        }
        let mut x = s.x;
        if let Some(clock) = &self.clock {
            let style = t.heading;
            cx.line(clock, style, Rect::new(x, s.y, (right - x).max(0), s.h), HAlign::Left);
            x += cx.text.width(clock, style).ceil() as i32 + t.mm(2.4);
        }
        if let Some(net) = self.net_note()
            && x < right
        {
            cx.line(&net, t.caption.gray(INK2), Rect::new(x, s.y, right - x, s.h), HAlign::Left);
        }
    }

    /// The SSH address beside the clock, while the server runs.
    fn net_note(&self) -> Option<String> {
        let ssh = &self.net.ssh;
        if !ssh.running {
            return None;
        }
        Some(match (&ssh.hostname, &ssh.address) {
            (Some(host), Some(ip)) => format!("{host}.local · {ip}"),
            (None, Some(ip)) => ip.clone(),
            _ if self.net.wifi == Some(false) => "Wi-Fi is off".to_owned(),
            _ => "Waiting for Wi-Fi…".to_owned(),
        })
    }

    fn draw_sliders(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        let wide = self.screen.w > self.screen.h;
        let rows = [(Icon::Sun, "Light", &self.light), (Icon::Flame, "Warmth", &self.warmth)];
        for ((icon, label, slider), row) in rows.into_iter().zip(&self.layout.sliders) {
            let Some(slider) = slider else { continue };
            let parts = row_parts(t, *row, wide);
            cx.icon(icon, parts.icon, t.mm(3.7), INK);
            cx.line(label, t.body, parts.label, HAlign::Left);
            slider.draw(cx);
            let value = format!("{}", slider.value.round() as i32);
            cx.line(&value, t.small.weight(Weight::SemiBold).gray(INK2), parts.value, HAlign::Right);
        }
    }

    fn draw_rotation(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        let r = &self.rotation;
        r.back.draw(cx);
        cx.line("Rotation", t.button, r.title, HAlign::Left);
        let style = t.small.gray(INK2);
        let h = cx.text.measure(rotation_picker::HINT, style, Some(r.hint.w as f32)).1.ceil() as i32;
        cx.paragraph(rotation_picker::HINT, style, Rect { h, ..r.hint }, HAlign::Left);
        r.picker.draw(cx);
        if let Some((modes, label)) = &r.auto {
            cx.line(rotation_picker::AUTO, t.body, *label, HAlign::Left);
            modes.draw(cx);
        }
    }

    fn draw_tile(&self, cx: &mut DrawCx, i: usize) {
        let t = cx.theme;
        let (tile, press) = &self.tiles[i];
        let Some(&rect) = self.layout.tiles.get(i) else { return };
        let (state, icon, mut title, mut sub) = self.tile_view(*tile);
        let pressed = press.is_down() && state != TileState::Pending;
        // Pressed tiles invert, like buttons.
        let dark = (state == TileState::On) != pressed;
        let (fill, ink, sub_gray) = match state {
            TileState::Pending => (FILL, INK, INK2),
            _ if dark => (INK_FILL, PAPER, ON_SUB),
            _ => (PAPER, INK, INK2),
        };
        cx.canvas.fill_rounded_rect(rect, t.radius, fill);
        if state == TileState::Pending {
            cx.canvas.stroke_dashed_rounded_rect(rect, t.radius, t.border as f32, t.mm(1.2) as f32, INK2);
        } else {
            cx.canvas.stroke_rounded_rect(rect, t.radius, t.border as f32, INK);
        }
        let title_style = t.small.weight(Weight::SemiBold).gray(ink);
        let sub_style = t.caption.gray(sub_gray);
        let inner = rect.w - 2 * t.mm(1.2);
        if *tile == Tile::Transfer && cx.text.width(title, title_style) > inner as f32 {
            (title, sub) = ("Transfer", "Web app".to_owned());
        }
        if *tile == Tile::Report && cx.text.width(&sub, sub_style) > inner as f32 {
            sub = "Problems".to_owned();
        }
        if *tile == Tile::Orientation && self.auto_rotate.is_none() && cx.text.width(&sub, sub_style) > inner as f32 {
            sub = orientation_name(self.orientation, true).to_owned();
        }
        let icon_size = t.mm(3.9);
        let gap = t.mm(0.7);
        let title_h = title_style.line_height().ceil() as i32;
        let sub_h = sub_style.line_height().ceil() as i32;
        let total = icon_size + gap + title_h + sub_h;
        let mut y = rect.y + (rect.h - total) / 2;
        let x = rect.x + t.mm(1.2);
        cx.icon(icon, Rect::new(rect.x, y, rect.w, icon_size), icon_size, ink);
        y += icon_size + gap;
        cx.line(title, title_style, Rect::new(x, y, inner, title_h), HAlign::Center);
        y += title_h;
        cx.line(&sub, sub_style, Rect::new(x, y, inner, sub_h), HAlign::Center);
        if pressed {
            cx.hint(rect, RefreshMode::Fast);
        }
    }
}

/// The Orientation tile's subtitle; `short` for narrow tiles (6" portrait).
fn orientation_name(o: Orientation, short: bool) -> &'static str {
    match o {
        Orientation::Portrait => "Portrait",
        Orientation::Landscape => "Landscape",
        Orientation::PortraitFlipped if short => "Flipped",
        Orientation::PortraitFlipped => "Upside down",
        Orientation::LandscapeFlipped if short => "Left",
        Orientation::LandscapeFlipped => "Landscape left",
    }
}

#[cfg(test)]
pub(crate) mod tests;
