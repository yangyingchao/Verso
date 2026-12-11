//! Screens: what fills the display. One screen is active at a time (the top
//! of a stack); a screen owns its widgets and any sheet or pop-up it opens.
//! Toasts are app-wide.

pub mod books;
pub mod contents;
#[cfg(feature = "desktop")]
pub mod controls;
pub mod developer;
pub mod dictionaries;
pub mod dictionary;
pub mod dictionary_folders;
pub mod downloads;
#[cfg(test)]
mod fit_tests;
pub mod folder_choice;
pub mod folders;
pub mod footnote;
pub mod gallery;
pub mod get_dictionaries;
pub mod koreader_import;
mod navigation;
pub mod page_view;
pub mod paged_text;
#[cfg(feature = "desktop")]
pub mod pagination;
#[cfg(feature = "desktop")]
pub mod panels;
pub mod prompts;
pub mod reader;
pub mod reader_menu;
pub mod release_notes;
pub mod settings;
pub mod setup;
pub mod stats;
pub mod text_sheet;
pub mod top_drawer;
pub mod transfer;
#[cfg(feature = "desktop")]
pub mod typography;
pub mod untested;
pub mod update;

use std::time::Instant;

use crate::geom::Rect;
use crate::gfx::Icon;
use crate::platform::{Battery, DarkRefresh, KeyAction, Orientation, RefreshMode, TextInput, TurnDirection, Update};
use crate::ui::gesture::Gesture;
use crate::ui::theme::Theme;
use crate::ui::widget::DrawCx;
use crate::ui::widgets::Toast;

/// After the last key typed in a search, the wait before results update,
/// so each key redraws only the field.
pub const SEARCH_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(180);

/// Only contiguous Settings screens may be dismissed by the header close button.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsLayer {
    Outside,
    Root,
    Page,
    Blocked,
}

/// What a screen wants to happen next.
pub enum Action {
    None,
    /// Open another screen on top of this one.
    Push(Box<dyn Screen>),
    /// Close this screen and go back to the one below.
    Pop,
    /// Return to the screen that opened this Settings session.
    CloseSettings,
    /// Leave Verso.
    Exit,
    /// Leave Verso at once with this exit code, for the launcher: install
    /// the staged update or go back (`verso_update::launcher`). Saves like
    /// any exit, and leaves a running SSH server running.
    ExitWith(i32),
    /// Turn the screen. The app saves like on exit and rebuilds its screens
    /// at the new size as they were (see [`RelayoutState`]).
    Orientation(Orientation),
    /// Switch every screen and the panel to the saved dark mode setting.
    DarkMode(bool),
    /// Apply new dark-mode waveform settings (and flash if dark mode is on).
    DarkRefresh(DarkRefresh),
    /// Auto-rotate's mode changed (and was saved): start or stop following
    /// the sensor, or keep another side.
    AutoRotate(crate::store::AutoRotate),
    /// Open the Top Drawer (quick settings) over this screen.
    OpenTopDrawer,
    /// Open Settings (the list when `None`, or a specific page).
    OpenSettings(Option<settings::PageId>),
    OpenTransfer,
    /// Move the frontlight brightness this many steps, clamped to the
    /// model's range (edge swipes in the reader ask for it).
    Brightness(i8),
    /// Ask before leaving Verso, whatever "Confirm before exiting" says.
    AskExit,
    /// The interface font was saved: draw the interface in it (`None`:
    /// Inter). The app saves like on exit and rebuilds its screens as they
    /// were, keeping the open book's reader.
    UiFont(Option<crate::store::UiFont>),
}

/// What the screens were showing before the display turned, so the screens
/// rebuilt at the new size show the same: Home or the Library folder and
/// page (saved in `Navigation`), the open book at its saved position,
/// Reading Stats, the settings screens, and setup on top.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RelayoutState {
    #[cfg(feature = "desktop")]
    pub panels: Option<panels::Resume>,
    pub contents: Option<contents::Resume>,
    pub reader_notes: Option<reader::NotesResume>,
    pub reader_lookup: Option<(dictionary::Resume, crate::document::Selection)>,
    pub reader_image: Option<reader::ImageResume>,
    pub reader_search: Option<reader::search::Resume>,
    /// Presentation only: rebuild the headerless Reader Menu after rotation/font change.
    pub reader_menu: bool,
    pub reader_navigation: Option<reader_menu::Resume>,
    pub reader_sync_offer: Option<reader::SyncOfferResume>,
    pub reader_text: Option<text_sheet::ReaderResume>,
    /// Open-book snapshot: rotation is not a new book open for next-book preferences.
    pub reader_advanced_typography: Option<(crate::document::TextShaping, bool)>,
    pub reader_layout: Option<reader::page_layout::Resume>,
    pub reader_view: bool,
    pub reader_finished: bool,
    /// The open book's id.
    pub open_book: Option<String>,
    /// Already decoded loading art, carried only through this in-memory rebuild.
    /// Both identity and path must match the reopened book; never serialized.
    pub reader_cover: Option<(String, std::path::PathBuf, crate::library::covers::CoverImage)>,
    /// The open book's next-in-folder book, preserved across relayout.
    pub next_book: Option<crate::library::Book>,
    /// Library (its saved folder and page) rather than Home.
    pub library_open: bool,
    pub library_browsing: Option<books::browsing::Resume>,
    /// Transient Home carousel context across orientation changes only.
    pub home_carousel_book: Option<String>,
    pub home_reading: Option<reader::HomeReading>,
    pub book_menu: Option<(String, usize)>,
    /// The settings screens open over the other screens, bottom first.
    pub settings: Vec<settings::SettingsScreen>,
    /// Reading Stats was open over Home, showing this.
    pub in_stats: Option<stats::Resume>,
    /// First-time setup was open on top, on this page.
    pub setup: Option<setup::SetupResume>,
    /// The last book generation used, so the reopened book's replies never
    /// mix with ones still on their way to the old reader.
    pub book_generation: u64,
}

/// The open book shown in the Top Drawer's header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopDrawerBook {
    pub title: String,
    /// False for a comic, which has no text to search.
    pub searchable: bool,
}

/// Fixed Home dispatch, with the retained historical search test adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopDrawerBookAction {
    /// Close the book and return to Home/Library (saving position).
    CloseBook,
    /// Open in-book search.
    #[cfg(test)]
    Search,
}

pub trait Screen {
    fn settings_layer(&self) -> SettingsLayer {
        SettingsLayer::Outside
    }

    /// The screen's name in the log: the type's, or a fixed word. Never
    /// anything about a book or folder.
    fn name(&self) -> &'static str {
        let path = std::any::type_name::<Self>();
        path.rsplit("::").next().unwrap_or(path)
    }

    /// An existing Transfer destination owns its session across drawer re-entry.
    fn owns_transfer(&self) -> bool {
        false
    }

    /// True when drawing replaces every pixel, so the app can skip its clear.
    fn fills_canvas(&self) -> bool {
        false
    }

    /// True while drawing leaves the canvas as it is (the previous screen
    /// stays up while a book opens), so the app skips drawing and diffing.
    fn keeps_canvas(&self) -> bool {
        false
    }

    /// True while a drawing shows the current battery reading, so a battery
    /// change redraws. The Top Drawer shows it on its own.
    fn shows_live_battery(&self) -> bool {
        true
    }

    /// True in the states where a swipe down from the top edge opens the Top
    /// Drawer (no sheet, menu, keyboard or selection open). The app then
    /// cancels the touch this screen saw start.
    fn allows_top_drawer(&self) -> bool {
        false
    }

    /// The open book to show in the Top Drawer's header, if a book is open.
    fn top_drawer_book(&self) -> Option<TopDrawerBook> {
        None
    }

    /// Runs an action from the Top Drawer's in-book header.
    fn on_top_drawer_book(&mut self, _action: TopDrawerBookAction, _cx: &mut EventCx) -> Action {
        Action::None
    }

    /// The Top Drawer opened over this screen: close what it replaces (the
    /// Reader Menu).
    fn top_drawer_opened(&mut self) {}

    /// Close also dismisses the transient tool that opened a nested screen.
    /// Back skips this hook and resumes that tool with its state intact.
    fn close_origin_tool(&mut self) {}

    /// The screen pushed over this one closed; this one is on top again.
    fn on_return(&mut self, _cx: &mut EventCx) {}

    /// Whether the app shows something over this screen: the Top Drawer, a
    /// prompt or notice, or a screen pushed on top. Set before each
    /// `after_present` and when a screen is pushed, so the reader's timer
    /// pauses under them and frames drawn under them never restart it.
    fn set_covered(&mut self, _covered: bool) {}

    /// False while rebuilding would lose an unsnapshotted draft, selection or
    /// recovery operation. App defers rotation/font rebuild before on_quit.
    /// Prefer a feature-owned RelayoutState snapshot when one is available.
    fn can_relayout(&self) -> bool {
        true
    }

    /// Notes what this screen shows, before the display turns.
    fn relayout_state(&self, _state: &mut RelayoutState) {}

    /// Hands over the open book's reader before a rebuild that keeps the
    /// screen size (an interface font change), so the book isn't opened
    /// and laid out again.
    fn take_reader(&mut self) -> Option<books::KeptReader> {
        None
    }

    /// Semantic worker state that can obsolete a local notice without input.
    /// Ordinary input and screen instance changes are also checked by App.
    fn notice_context(&self) -> u64 {
        0
    }

    /// Available notice region after excluding active controls and keyboards.
    fn notice_area(&self, screen: Rect, _theme: &Theme) -> Rect {
        screen
    }

    /// Draws the whole screen. Called whenever anything may have changed;
    /// only what actually changed reaches the display.
    fn draw(&mut self, cx: &mut DrawCx);

    /// Request `cx.redraw()` for visual changes, including pressed controls.
    /// Stack actions, toasts and explicit refreshes invalidate automatically.
    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action;

    /// Called before draining a batch of already-queued events.
    fn begin_batch(&mut self) {}
    /// Called after draining a batch of already-queued events, before drawing.
    fn finish_batch(&mut self, _cx: &mut EventCx) {}

    /// A page-turn button was pressed: the reader turns a page, and screens
    /// with a `Pager` move to the next or previous page as a swipe would.
    fn on_key(&mut self, _key: KeyAction, _cx: &mut EventCx) -> Action {
        Action::None
    }

    /// True if a focused field or its text-entry overlay consumed the input.
    fn on_text_input(&mut self, _input: &TextInput, _cx: &mut EventCx) -> bool {
        false
    }

    /// When `on_tick` wants to be called (timers, e.g. a held stepper).
    fn deadline(&self) -> Option<Instant> {
        None
    }

    fn on_tick(&mut self, _cx: &mut EventCx) -> Action {
        Action::None
    }

    /// Bounded layout work after presentation, interleaved with input. Returns
    /// whether visible state changed; cache-only progress needs no redraw.
    fn has_idle_work(&self) -> bool {
        false
    }
    fn on_idle(&mut self, _text: &mut crate::gfx::TextRenderer) -> bool {
        false
    }

    /// Used by scripted screenshots to wait for asynchronous screen changes.
    fn busy(&self) -> bool {
        false
    }

    /// Slow work to do once the current frame is on screen (so a "please
    /// wait" message shows first).
    fn has_pending_work(&self) -> bool {
        false
    }

    fn run_pending_work(&mut self, _cx: &mut EventCx) -> Action {
        Action::None
    }

    /// A worker has new results. Request `cx.redraw()` only for visual changes;
    /// consuming cache-only or stale results does not invalidate the screen.
    fn on_background(&mut self, _cx: &mut EventCx) {}
    /// Called after pixels reach the platform, before waiting for input.
    fn after_present(&mut self) {}
    /// True once after a frame that showed a page turn (for the exit
    /// performance line).
    fn take_page_turn(&mut self) -> bool {
        false
    }
    /// The exit was refused (see `on_quit`): drop any pending exit intent, or
    /// the main loop would ask again before it reads another touch.
    fn exit_refused(&mut self) {}
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"screen":self.name()})
    }
    /// Save before an interface rebuild without applying feature-owned drafts.
    fn on_relayout(&mut self) -> anyhow::Result<()> {
        self.on_quit()
    }
    /// Complete required saves before Settings covers the caller, retaining its
    /// document position and any feature-owned editor state.
    fn before_settings(&mut self) -> anyhow::Result<()> {
        Ok(())
    }
    /// Read-only normal-exit preflight, before any screen starts shutdown.
    fn check_quit(&self) -> anyhow::Result<()> {
        Ok(())
    }
    /// Save before a normal shutdown.
    fn on_quit(&mut self) -> anyhow::Result<()> {
        self.on_sleep();
        Ok(())
    }
    /// A failed required save already has actionable feature-owned recovery.
    /// App must expose that recovery instead of layering a generic exit error.
    fn owns_save_recovery(&self) -> bool {
        false
    }

    /// The device is going to sleep.
    fn on_sleep(&mut self) {}
    /// The device woke up.
    fn on_wake(&mut self, _now: Instant) {}
    /// Switching dark mode live from the Top Drawer.
    fn set_dark(&mut self, _dark: bool, _cx: &mut EventCx) {}
    /// True when an auto-rotate turn may rebuild the screens now: nothing
    /// this one shows or does is lost, because [`RelayoutState`] brings it
    /// back. Any screen saying no holds the turn, which is why that's the
    /// default: a rebuild drops sheets and typed text, and quits whatever
    /// else is on the stack (it would stop a Wi-Fi transfer).
    fn can_auto_turn(&self) -> bool {
        false
    }
    /// True while re-rendering the current view for a new polarity.
    fn waiting_for_dark(&self) -> bool {
        false
    }
    /// What the sleep screen shows, with bounded cover decoding; `None`
    /// means Verso's own title page.
    fn sleep_art(&mut self, _width: u32, _height: u32) -> Option<SleepArt> {
        None
    }
    /// The sleep screen reached the panel.
    fn after_sleep_present(&mut self) {}
}

/// The sleep screen: the book's cover, a sleep picture over its background,
/// or the book's title and authors when it has no cover that decodes.
pub enum SleepArt {
    Cover(crate::library::covers::CoverImage),
    Picture(crate::library::sleep::Picture, crate::store::SleepBackground),
    Title { title: String, authors: String },
}

/// What a screen can use while handling an event.
pub struct EventCx<'a> {
    pub theme: &'a Theme,
    /// The whole screen.
    pub screen: Rect,
    pub now: Instant,
    /// The last battery reading (None: no battery, or unknown).
    pub battery: Option<Battery>,
    /// Dark mode, counting a switch still waiting to commit. Screens use it
    /// only for cadence (whether a cleanup flash is worth it); the waveform
    /// is `plan_refresh`'s choice.
    pub dark: bool,
    pub(crate) toast: &'a mut Option<Toast>,
    pub(crate) forced: &'a mut Vec<Update>,
    pub(crate) needs_redraw: &'a mut bool,
    /// The page turn animation the next frame asks for (`EventCx::swipe`).
    pub(crate) swipe: &'a mut Option<TurnDirection>,
}

impl EventCx<'_> {
    /// Use the same local measurements as the draw pass. Event effects still
    /// belong to the caller, including refresh requests and page turns.
    fn with_theme<'a>(&'a mut self, theme: &'a Theme) -> EventCx<'a> {
        EventCx {
            theme,
            screen: self.screen,
            now: self.now,
            battery: self.battery,
            dark: self.dark,
            toast: self.toast,
            forced: self.forced,
            needs_redraw: self.needs_redraw,
            swipe: self.swipe,
        }
    }

    /// Invalidate the screen after changing its visible state.
    pub fn redraw(&mut self) {
        *self.needs_redraw = true;
    }

    /// A short receipt whose meaning survives navigation (legacy callers).
    pub fn toast(&mut self, text: impl Into<String>, icon: Option<Icon>) {
        self.receipt(text, icon);
    }

    /// Local instruction/validation, relevant only to its originating instance,
    /// interaction and feature revision. App binds it after this event returns.
    pub fn contextual_toast(&mut self, text: impl Into<String>, icon: Option<Icon>) {
        let mut toast = Toast::new(text, icon, self.now);
        toast.contextual = true;
        *self.toast = Some(toast);
        self.redraw();
    }

    /// A confirmed outcome intentionally useful after leaving its producer.
    /// Still ordinary replacement/brief expiry; never a protected terminal job.
    pub fn receipt(&mut self, text: impl Into<String>, icon: Option<Icon>) {
        *self.toast = Some(Toast::new(text, icon, self.now));
        self.redraw();
    }

    /// Refreshes `rect` with `mode` in the next frame, even if nothing changed
    /// there (e.g. a full flash to clear ghosting).
    pub fn refresh(&mut self, rect: Rect, mode: RefreshMode) {
        self.forced.push(Update { rect, mode });
        self.redraw();
    }

    /// Asks the display to swipe the next frame's full-screen `Page`
    /// refresh in as a page turn going `dir` (`Platform::set_next_swipe`).
    /// The display decides whether it can.
    pub fn swipe(&mut self, dir: TurnDirection) {
        *self.swipe = Some(dir);
    }
}
