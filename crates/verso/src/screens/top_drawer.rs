//! Shared adaptive Top Drawer over Reader, Home and Library. The App owns one
//! overlay and the existing device/service actions. Reference-scaled geometry
//! keeps a content-sized portrait stack and a full-height 288 px right stack
//! in landscape. Fixed Home/Settings never consume saved widget slots. Child
//! panels replace the tiles. Outside dismissal closes the entire drawer.
//! Hardware readings remain optional; capability projection never edits choices.

mod connections;
mod draw;
mod input;
mod layout;
mod ssh_recheck;
mod state;
mod tiles;
mod worker;

pub use connections::Connection;
use layout::row_parts;
pub use tiles::shown_tiles;

use crate::lock::MutexExt;
use std::borrow::Cow;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::geom::{Point, Rect};
use crate::gfx::{HAlign, Icon, Weight};
use crate::platform::{Edge, Frontlight, LightRange, Orientation, RefreshMode, Waker, bluetooth, ssh, wifi};
use crate::screens::TopDrawerBook;
use crate::store::AutoRotate;
use crate::ui::gesture::{Direction, Gesture};
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{DISABLED_BORDER, DISABLED_TEXT, DIVIDER, TypeRole};
use crate::ui::theme::{FILL, INK, INK_FILL, PAPER, Theme};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::{IconButton, Slider, Toggle};

/// While the server runs and Wi-Fi is on but the SSH address or name isn't
/// there yet (Wi-Fi still connecting), the status is read again this often,
/// for this long. Shared by the Top Drawer and Settings → Wi-Fi & transfer.
pub const SSH_RECHECK: Duration = Duration::from_secs(2);
pub const SSH_RECHECK_FOR: Duration = Duration::from_secs(90);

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
    Connections,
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
    Unknown,
    Unavailable,
}

/// What a touch on the drawer asks the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawerEvent {
    Sync,
    Close,
    /// Close the open book and return to Home/Library.
    CloseBook,
    /// Light or warmth moved: set the frontlight.
    Light(Frontlight),
    /// The Light icon was tapped: switch the frontlight off, or back on.
    LightToggle,
    /// Restore a vertical slider touch before dismissing the parent drawer.
    LightAndClose(Frontlight),
    /// Direct Wi-Fi radio intent, independent of Automatic policy.
    Wifi(bool),
    /// Turn Bluetooth on or off.
    Bluetooth(bool),
    /// Start or stop the SSH server.
    Ssh(bool),
    AutomaticWifi(bool),
    Transfer,
    /// Switch dark mode on or off.
    DarkMode(bool),
    /// Switch the page turn animation on or off.
    PageAnimation(bool),
    /// Swap the page buttons or put them back.
    SwapPageButtons(bool),
    /// Turn the screen.
    Orientation(Orientation),
    /// The rotation panel's Auto-rotate choice.
    AutoRotate(AutoRotate),
    /// Flash the whole screen to clear ghosting.
    Refresh,
    /// Open Settings.
    Settings,
    /// Put the Kindle to sleep, as the power button does.
    Sleep,
    /// Leave Verso for the Kindle's home.
    Exit,
    /// Save a problem report.
    Report,
    /// Open the About page over whatever is showing.
    About,
}

/// Where everything in the drawer goes, from the screen size alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawerLayout {
    /// The parent top/content-sized or right/full-height panel.
    pub panel: Rect,
    /// Shared fixed 44 px header.
    pub status: Rect,
    /// Retained empty layout slot for incumbent capture compatibility.
    pub ssh_note: Option<Rect>,
    /// No internal dividers in the approved parent composition.
    pub dividers: Vec<i32>,
    /// Whole slider rows (icon, label, slider, value): Light, then Warmth.
    pub sliders: Vec<Rect>,
    pub tiles: Vec<Rect>,
    /// Contextual Orientation child bounds.
    pub rotation: Rect,
    /// The pill above the bottom edge.
    pub handle: Rect,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DrawerPanel {
    Controls,
    Orientation,
    Connections,
}

// Relative to the current screen. The drawer puts All next to Off.
const ROTATION_EDGES: [Edge; 3] = [Edge::Left, Edge::Bottom, Edge::Right];
const ROTATION_POLICIES: [AutoRotate; 4] =
    [AutoRotate::Off, AutoRotate::All, AutoRotate::Portrait, AutoRotate::Landscape];

/// Three alternative reading directions and optional sensor policy.
struct RotationPanel {
    panel: Rect,
    title: Rect,
    choices: [Rect; ROTATION_EDGES.len()],
    presses: [Press; ROTATION_EDGES.len()],
    auto: Option<(Rect, [Rect; 4], [Press; 4])>,
}

struct ConnectionsPanel {
    panel: Rect,
    rows: Vec<(Connection, Rect, Toggle)>,
    transfer: (Rect, Press),
    policy_heading: Rect,
    policy_row: Rect,
    policy: Toggle,
    handle: Rect,
    content_bottom: i32,
    ssh_endpoint: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WifiPolicy {
    saved: bool,
    available: bool,
    saving: bool,
}

/// The parts of one slider row.
struct RowParts {
    icon: Rect,
    label: Rect,
    slider: Rect,
    value: Rect,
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
    /// Effective Automatic Wi-Fi policy, separate from Store's saved preference.
    pub wifi_auto: bool,
    pub wifi_operation: u64,
    pub wifi_failure: Option<&'static str>,
    pub wifi_joined: Option<bool>,
    pub wifi_recovery: Option<bool>,
    pub bluetooth_reversible: bool,
    pub bluetooth_restoring: bool,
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
    fn bluetooth_reversible(&self) -> bool {
        true
    }
    fn bluetooth_intent(&self) {}
    fn set_bluetooth(&self, on: bool) -> anyhow::Result<()>;
    fn ssh_status(&self) -> ssh::Status;
    fn ssh_start(&self, hostname: &str) -> anyhow::Result<()>;
    fn ssh_stop(&self) -> anyhow::Result<()>;
}

/// The real Wi-Fi and SSH controls.
pub struct DeviceNet;

enum Job {
    Recovery(wifi::RecoveryNotice),
    Probe,
    /// Direct Off: stop and acknowledge dependencies before actual radio Off.
    WifiOff {
        id: u64,
    },
    Ssh {
        on: bool,
        hostname: String,
        request: Option<wifi::Hold>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionFailure {
    pub id: u64,
    pub connection: Connection,
    pub message: &'static str,
    pub acknowledged: bool,
}

struct Shared {
    state: NetState,
    /// Failures to show as toasts.
    failures: Vec<ConnectionFailure>,
    failure_id: u64,
    wifi_error_operation: Option<(u64, &'static str)>,
    bluetooth_revision: u64,
    verify_restore: bool,
    saving_policy: bool,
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
    policy: WifiPolicy,
    connections_measured_font: Option<u32>,
    screen: Rect,
    orientation: Orientation,
    dark: bool,
    /// Open book context when pulled down inside a book; None on Home/Library.
    _book: Option<TopDrawerBook>,
    back: Option<IconButton>,
    settings: IconButton,
    layout: DrawerLayout,
    light: Option<Slider>,
    warmth: Option<Slider>,
    /// Where a tap switches the light off and back on: the Light icon, made
    /// big enough to hit. Empty without a frontlight.
    light_icon: Rect,
    /// The sliders' top step on this model.
    range: LightRange,
    /// The saved tiles (`Settings::drawer_tiles`); `tiles` is what shows.
    chosen: Vec<Tile>,
    quick_controls: bool,
    legacy_projection: bool,
    bluetooth_seen: bool,
    tiles: Vec<(Tile, Press)>,
    panel: DrawerPanel,
    rotation: RotationPanel,
    connections: ConnectionsPanel,
    /// Auto-rotate's mode; `None` without a motion sensor.
    auto_rotate: Option<AutoRotate>,
    /// Page turn animation on or off; `None` where the display can't.
    page_animation: Option<bool>,
    /// Swap page buttons on or off; `None` without page buttons.
    swap_page_buttons: Option<bool>,
    /// Progress sync isn't Off: the Sync tile shows.
    sync: bool,
    sync_busy: bool,
    net: NetState,
    clock: Option<String>,
    clock_due: Instant,
    /// The current touch started below the drawer.
    outside: bool,
    /// The network state when the current touch went down: a tile acts on
    /// what the finger saw, even if a switch finished while it was held.
    press_net: Option<NetState>,
    ssh_recheck: SshRecheck,
}

#[cfg(test)]
pub(crate) mod tests;

impl Shared {
    fn fail(&mut self, connection: Connection, message: &'static str) {
        self.failures.retain(|f| f.connection != connection);
        self.failure_id += 1;
        self.failures.push(ConnectionFailure { id: self.failure_id, connection, message, acknowledged: false });
    }
    fn resolved(&mut self, connection: Connection) {
        self.failures.retain(|f| f.connection != connection);
    }
}

impl ConnectionFailure {
    pub fn recovery_copy(&self) -> (String, String) {
        let title = if self.message.starts_with("Couldn't ") {
            self.message.trim_end_matches('.').to_owned()
        } else {
            format!("{} failed", self.connection.name())
        };
        let cause = self.message.trim().trim_end_matches('.');
        let actionable = ["retry", "restart", "wait", "stop ", "check "]
            .iter()
            .any(|word| cause.split('.').any(|sentence| sentence.trim().to_lowercase().starts_with(word)));
        let body = if actionable {
            format!("{cause}.")
        } else {
            format!(
                "{}Review {} in Connections and retry when available.",
                if title == cause { String::new() } else { format!("{cause}. ") },
                self.connection.name()
            )
        };
        (title, body)
    }
}

#[cfg(test)]
mod recovery_copy_tests {
    use super::*;
    #[test]
    fn cause_specific_correction_is_not_repeated_and_punctuation_is_normalized() {
        let f = ConnectionFailure {
            id: 1,
            connection: Connection::Ssh,
            message: "SSH didn't stop. Stop SSH, then retry Wi-Fi Off.",
            acknowledged: false,
        };
        let (title, body) = f.recovery_copy();
        assert_eq!(title, "SSH failed");
        assert_eq!(body, f.message);
        assert!(!body.contains(".."));
    }
}
