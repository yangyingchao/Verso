//! Small, versioned JSON records. Rename replaces a complete file atomically.
//!
//! `Store` owns paths under `<data>/` (`settings.json`, `library.json`,
//! `home.json`, `opened.json`, `library-navigation.json`, `reading-speed.json`,
//! `books/<id>.json`, `covers/`, `annotations/`, `dictionaries.json`,
//! `dictionary-folders.json`), caches normalized `Settings`, and coordinates
//! shared lazy handles (`dictionary_service`, `library_worker`, `updates`, `sync`, `wifi`).
//! Atomic counters (`settings_saves`, `book_saves`, `bulk_saves`) keep cached
//! readers/writers coherent without polling FUSE. Worker clones strip service
//! handles so threads never hold `Arc` cycles. `Store::freeze` silences all
//! writes before `EXIT_RESTART` after developer live-data edits.
mod atomic;
mod authority;
pub(crate) use authority::{legacy_book, read_authority};
#[cfg(test)]
mod compatibility;
pub mod credentials;
mod dictionary_folders;
mod drawer;
mod home;
pub mod navigation;
pub mod position;
mod settings;
use crate::document::Position;
use crate::library::LibraryIndex;
use crate::library::collections::{Navigation, distinct_roots, normalize};
use crate::lock::MutexExt;
pub use crate::online::translate::Provider as TranslateProvider;
pub use crate::platform::{DarkPictures, DarkRefresh, Orientation};
pub use crate::reader::TapZones;
use anyhow::{Context, Result};
use atomic::atomic_batch_with_progress;
#[cfg(test)]
pub(crate) use atomic::{Fault as AtomicFault, batch_sync_count, inject as inject_atomic_fault};
pub(crate) use atomic::{IndeterminateWrite, atomic, atomic_batch, atomic_bytes, read, read_checked, read_to_edit};
pub(crate) use atomic::{acknowledge_bytes, atomic_bytes_observed};
pub(crate) use atomic::{acknowledge_directory, acknowledge_removal, frozen};
#[cfg(test)]
pub(crate) use atomic::{inject_sequence as inject_atomic_sequence, take_injected_faults};
pub use dictionary_folders::{
    MAX_DICTIONARY_FOLDERS, default_dictionary_folders, find_dictionary_folder, koreader_dictionary_folder,
    with_dictionary_folder, without_dictionary_folder,
};
pub use drawer::DrawerConfiguration;
use serde::{Deserialize, Serialize};
pub use settings::{
    AutoRotate, DRAWER_TILES, FolderPreview, GridDensity, KeptLight, LibraryView, MAX_DAILY_GOAL_MINS,
    MAX_DRAWER_TILES, PaginationSwipe, ProgressStyle, Settings, SleepBackground, SleepFit, SleepOrder, SleepShow,
    UiFont,
};
#[cfg(test)]
pub(crate) use settings::{DEFAULT_PAGE_FLASH, LEGACY_DRAWER_TILES};
use settings::{normalize_settings, read_settings};
use std::path::{Path, PathBuf};

#[cfg(test)]
pub(crate) fn preservation_evidence(label: &str, before: &[u8], after: &[u8]) {
    use sha2::Digest;
    eprintln!(
        "I52B_BYTES {}",
        serde_json::json!({
            "label": label, "before": before, "after": after,
            "before_sha256": format!("{:x}", sha2::Sha256::digest(before)),
            "after_sha256": format!("{:x}", sha2::Sha256::digest(after)),
        })
    );
    assert_eq!(before, after);
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BookState {
    /// Preserve fields written by a newer reader when updating known records.
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
    pub position: Position,
    pub page: usize,
    pub progress: u32,
    pub last_opened: u64,
    /// I have read this book. Sticky: opening the book doesn't clear it, only
    /// *Mark unfinished*.
    pub finished: bool,
    /// When `finished` last changed, in either direction (Unix seconds, 0 =
    /// never). While finished, this is the finished date.
    pub status_at: u64,
    /// Finished, and being read again: back in Continue reading with its real
    /// progress. Meaningless unless `finished` is set.
    pub rereading: bool,
    /// Stopped reading without finishing. Sticky on open: only a forward page
    /// turn or changing the book's status clears it. Mutually exclusive with
    /// `finished`.
    pub did_not_finish: bool,
    pub hidden_from_continue: bool,
    /// Pinned to Home's Recent books row (Unix seconds, 0 = not pinned).
    #[serde(skip_serializing_if = "is_zero")]
    pub pinned_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dictionary_set: Option<String>,
    /// The Wikipedia chosen for this book, instead of its language's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wikipedia_language: Option<String>,
    /// Characters per second read in this book, for the time-left items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading_speed: Option<crate::reader::speed::ReadingSpeed>,
    /// The language detected from the book's text on its first open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<crate::library::language::DetectedLanguage>,
    /// The last KOReader position offered, taken or imported for this book.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub koreader_seen: Option<crate::koreader::Seen>,
    /// The last sync server position offered or answered for this book.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_seen: Option<crate::sync::Seen>,
    /// Reading time, pages and pace, kept by `verso-position` (`stats`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<crate::stats::BookStats>,
    /// How a PDF is shown, with its computed crop; None for books.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf: Option<crate::document::pdf::PdfView>,
    /// Leave marked non-linear notes out of progress for this book; `None`
    /// follows `Settings::hide_notes`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_notes: Option<bool>,
    /// Raw text progress (basis points) when `progress` holds main progress
    /// that differs from it; feeds `known_progress` on reopen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_progress: Option<u32>,
    /// The Contents entries left out of progress, at most one per entry.
    /// Ones that no longer resolve are ignored, and dropped at the next
    /// position save; a malformed list or item reads as nothing.
    #[serde(skip_serializing_if = "Vec::is_empty", deserialize_with = "lenient_sections")]
    pub hidden_sections: Vec<HiddenSection>,
}
/// A Contents entry left out of progress: its position and level, since a
/// part and its first chapter can share a position.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HiddenSection {
    pub position: String,
    pub level: usize,
}
/// `BookState::hidden_sections` as read: items that aren't a
/// `HiddenSection` (an older bare position, say) are dropped, and anything
/// but a list reads as none, so a bad value never fails the whole file.
fn lenient_sections<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<HiddenSection>, D::Error> {
    use serde::de::IgnoredAny;
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Item {
        Section(HiddenSection),
        Other(IgnoredAny),
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum List {
        Items(Vec<Item>),
        Other(IgnoredAny),
    }
    Ok(match List::deserialize(d)? {
        List::Items(items) => items
            .into_iter()
            .filter_map(|item| match item {
                Item::Section(section) => Some(section),
                Item::Other(_) => None,
            })
            .collect(),
        List::Other(_) => Vec::new(),
    })
}
/// Snapshot of the ids that have a `books/<id>.json` state file.
/// When the directory listing fails (`None`), every id is treated as possibly
/// present so callers fall back to per-book reads.
#[derive(Clone, Debug, Default)]
pub struct BookStateIds(Option<std::collections::HashSet<String>>);

impl BookStateIds {
    /// Whether `id` may have a saved reading state on disk.
    pub fn contains(&self, id: &str) -> bool {
        self.0.as_ref().is_none_or(|ids| ids.contains(id))
    }
    /// Reads `id`'s state, returning the default without touching disk when
    /// the listing proved no state file exists.
    pub fn book(&self, store: &Store, id: &str) -> BookState {
        if self.contains(id) { store.book(id) } else { BookState::default() }
    }
    /// The listed ids, or `None` when the directory listing failed.
    pub fn into_set(self) -> Option<std::collections::HashSet<String>> {
        self.0
    }
}

#[cfg(test)]
thread_local! {
    static BOOK_EDIT_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Reads on the current thread, so UI dispatch tests don't count worker I/O.
#[cfg(test)]
pub(crate) fn book_edit_reads() -> usize {
    BOOK_EDIT_READS.with(std::cell::Cell::get)
}

#[derive(Clone)]
pub struct Store {
    root: PathBuf,
    /// The user's sleep pictures and their prepared copies: the device's
    /// folders, or beside `root` when it is overridden (isolated state, tests).
    sleep_pictures: PathBuf,
    sleep_cache: PathBuf,
    /// Bundled word-form packs (`<lang>.vwf`), outside the user's data.
    wordforms: PathBuf,
    /// Downloaded dictionary packs (`/mnt/us/verso/dictionaries`), beside
    /// `root` when it is overridden.
    dictionary_downloads_dir: PathBuf,
    /// Dictionary downloads, made on first use.
    dictionary_downloads: std::sync::Arc<std::sync::OnceLock<std::sync::Arc<crate::dictionary::downloads::Downloads>>>,
    pub(crate) dictionary_service:
        std::sync::Arc<std::sync::OnceLock<std::sync::Arc<crate::dictionary::worker::Service>>>,
    pub(crate) dictionary_folder_revision: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// Shared library worker: screens and Wi-Fi transfer share one handle while
    /// any is open, and dropping the last handle stops and joins its thread.
    library_worker: std::sync::Arc<std::sync::Mutex<std::sync::Weak<crate::library::worker::WorkerInner>>>,
    selected_home: std::sync::Arc<std::sync::Mutex<Option<crate::library::Book>>>,
    /// The book known to lead `opened.json`, so its saves (page turns) skip
    /// reading the file. None when unknown.
    opened_leader: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    /// Counts settings saves through this store and its clones, so screens
    /// can notice a change without rereading the file.
    settings_saves: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// Cached normalized `Settings`, populated on first read and updated on
    /// `save_settings` so repeated lookups avoid FUSE reads and JSON parses.
    settings_cache: std::sync::Arc<std::sync::Mutex<Option<Settings>>>,
    /// Serializes `settings.json` writes (shared `.tmp` file) and
    /// read-modify-write updates so concurrent writers never clobber each other.
    settings_write: std::sync::Arc<std::sync::Mutex<()>>,
    /// Counts external book-state writes through this store and its clones, so
    /// the position writer knows when to re-read its cached `BookState`.
    book_saves: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// Query seqlock for authoritative writes, including the position FIFO.
    /// Odd means a write is in flight; even identifies a completed read generation.
    book_reads_revision: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// A Reader opened before removal must not bring the record back.
    removed_books: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, u64>>>,
    /// Counts bulk state writes (the KOReader import), so the library
    /// reloads every cached state when it comes back from Settings.
    bulk_saves: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// The update check, shared by startup and Settings; made on first use.
    updates: std::sync::Arc<std::sync::OnceLock<std::sync::Arc<crate::update::Updates>>>,
    /// Online lookups, made on first use; it holds no `Store`.
    online: std::sync::Arc<std::sync::OnceLock<std::sync::Arc<crate::online::Service>>>,
    /// Progress sync's `verso-sync` thread, made on first use. It holds a
    /// clone without the service handles (`dictionary_context`).
    sync: std::sync::Arc<std::sync::OnceLock<std::sync::Arc<crate::sync::service::Service>>>,
    /// Every Wi-Fi switch, made on first use; it holds no `Store`.
    wifi: std::sync::Arc<std::sync::OnceLock<std::sync::Arc<crate::platform::wifi::Keeper>>>,
    /// Set when the web app's Files tab wrote into Verso's live data
    /// (developer mode): Verso still holds the old values and would save
    /// over the edits, so they wait for Restart to apply.
    live_data_edited: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Display color mode for cover cache keys, thumbnails and sleep covers.
    color: crate::gfx::ColorMode,
    /// The panel's size held in portrait, which sleep pictures are prepared
    /// at; `(0, 0)` until the main loop sets it.
    panel: (u32, u32),
    /// The model as a value for the About page ("Paperwhite 2 (2013)"),
    /// plumbed from `platform.model()` at startup; empty off-device or when
    /// the backend doesn't say.
    model_name: String,
    /// The device has page-turn buttons, so Settings offers to swap them.
    page_buttons: bool,
    /// The panel has eclipse waveforms, so Settings offers dark mode's Updates row.
    eclipse_waveforms: bool,
    /// The device has a motion sensor, so Settings and the drawer offer
    /// Auto-rotate.
    accelerometer: bool,
    /// The display can animate page turns, so Settings offers Page turn
    /// animation and the reader asks for it.
    page_animation: bool,
    /// The light's levels are kept in `Settings::light` (`DeviceModel::keeps_light`).
    keeps_light: bool,
    /// A Bluetooth reading found the radio (`App::sync_drawer`), so the
    /// Top Drawer editor lists its tile. Shared by every clone.
    bluetooth: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// `Orientation::ALL` index of the way the screen is turned now, set by
    /// the main loop; out of range until then.
    shown: std::sync::Arc<std::sync::atomic::AtomicU8>,
    /// The saved interface font's file couldn't be loaded, so the interface
    /// is in Inter; set by the app when it applies the setting.
    ui_font_failed: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Book fonts registered by `verso-book`, attached by `main` (`with_fonts`).
    /// `None` outer means no book thread is attached (tests); `None` inner means
    /// registration is still running.
    fonts: Option<crate::document::thread::SharedFonts>,
}
impl Store {
    pub fn new() -> Self {
        let paths = crate::platform::storage::paths();
        let root = std::env::var_os("VERSO_DATA").map_or_else(|| paths.data.clone(), PathBuf::from);
        let (sleep_pictures, sleep_cache) = match std::env::var_os("VERSO_DATA") {
            Some(_) => beside(&root),
            None => (paths.sleep.clone(), paths.sleep_cache.clone()),
        };
        let wordforms = std::env::var_os("VERSO_WORDFORMS").map_or_else(|| paths.wordforms.clone(), PathBuf::from);
        let dictionary_downloads_dir = match std::env::var_os("VERSO_DATA") {
            Some(_) => root.parent().unwrap_or(&root).join("dictionaries"),
            None => paths.dictionary_downloads.clone(),
        };
        Self {
            root,
            sleep_pictures,
            sleep_cache,
            wordforms,
            dictionary_downloads_dir,
            dictionary_downloads: Default::default(),
            selected_home: Default::default(),
            opened_leader: Default::default(),
            settings_saves: Default::default(),
            settings_cache: Default::default(),
            settings_write: Default::default(),
            book_saves: Default::default(),
            book_reads_revision: Default::default(),
            removed_books: Default::default(),
            bulk_saves: Default::default(),
            dictionary_service: Default::default(),
            dictionary_folder_revision: Default::default(),
            library_worker: Default::default(),
            updates: Default::default(),
            online: Default::default(),
            sync: Default::default(),
            wifi: Default::default(),
            live_data_edited: Default::default(),
            color: crate::gfx::ColorMode::Gray8,
            panel: (0, 0),
            model_name: String::new(),
            page_buttons: false,
            eclipse_waveforms: false,
            accelerometer: false,
            page_animation: false,
            keeps_light: false,
            bluetooth: Default::default(),
            shown: std::sync::Arc::new(u8::MAX.into()),
            ui_font_failed: Default::default(),
            fonts: None,
        }
    }
    pub fn with_fonts(mut self, fonts: crate::document::thread::SharedFonts) -> Self {
        self.fonts = Some(fonts);
        self
    }
    /// The book fonts `verso-book` registered (empty before it finishes or in
    /// tests without a book thread).
    pub fn fonts(&self) -> Vec<crate::document::FontFace> {
        self.fonts.as_ref().and_then(|shared| shared.lock_unpoisoned().clone()).unwrap_or_default()
    }
    /// True while a book thread is attached and still registering fonts.
    pub fn fonts_pending(&self) -> bool {
        self.fonts.as_ref().is_some_and(|shared| shared.lock_unpoisoned().is_none())
    }
    pub fn with_color(mut self, color: crate::gfx::ColorMode) -> Self {
        self.color = color;
        self
    }
    pub fn with_panel(mut self, portrait: (u32, u32)) -> Self {
        self.panel = portrait;
        self
    }
    /// The panel's size held in portrait; `(0, 0)` when unknown.
    pub fn panel(&self) -> (u32, u32) {
        self.panel
    }
    /// The model name for the About page, from `platform.model()`.
    pub fn with_model_name(mut self, model_name: String) -> Self {
        self.model_name = model_name;
        self
    }
    /// The model as a value field, or `None` when the backend didn't say
    /// (see `platform::sysinfo::display_model_name`).
    pub fn model_name(&self) -> Option<String> {
        crate::platform::sysinfo::display_model_name(&self.model_name)
    }
    pub fn with_page_buttons(mut self, page_buttons: bool) -> Self {
        self.page_buttons = page_buttons;
        self
    }
    pub fn has_page_buttons(&self) -> bool {
        self.page_buttons
    }
    pub fn with_eclipse_waveforms(mut self, eclipse_waveforms: bool) -> Self {
        self.eclipse_waveforms = eclipse_waveforms;
        self
    }
    pub fn has_eclipse_waveforms(&self) -> bool {
        self.eclipse_waveforms
    }
    pub fn with_keeps_light(mut self, keeps_light: bool) -> Self {
        self.keeps_light = keeps_light;
        self
    }
    pub fn keeps_light(&self) -> bool {
        self.keeps_light
    }
    pub fn with_accelerometer(mut self, accelerometer: bool) -> Self {
        self.accelerometer = accelerometer;
        self
    }
    pub fn has_accelerometer(&self) -> bool {
        self.accelerometer
    }
    pub fn with_page_animation(mut self, page_animation: bool) -> Self {
        self.page_animation = page_animation;
        self
    }
    pub fn has_page_animation(&self) -> bool {
        self.page_animation
    }
    pub fn set_has_bluetooth(&self) {
        self.bluetooth.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    /// Whether a reading this session found Bluetooth (`set_has_bluetooth`).
    pub fn has_bluetooth(&self) -> bool {
        self.bluetooth.load(std::sync::atomic::Ordering::Relaxed)
    }
    /// The way the screen is turned now: where auto-rotate turned it, which
    /// isn't saved, or else the saved orientation.
    pub fn orientation(&self) -> Orientation {
        let shown = self.shown.load(std::sync::atomic::Ordering::Relaxed) as usize;
        Orientation::ALL.get(shown).copied().unwrap_or_else(|| self.settings().orientation)
    }
    pub fn set_orientation_shown(&self, orientation: Orientation) {
        let index = Orientation::ALL.iter().position(|&o| o == orientation).unwrap_or(0);
        self.shown.store(index as u8, std::sync::atomic::Ordering::Relaxed);
    }
    /// Whether the saved interface font failed to load (`set_ui_font_failed`).
    pub fn ui_font_failed(&self) -> bool {
        self.ui_font_failed.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn set_ui_font_failed(&self, failed: bool) {
        self.ui_font_failed.store(failed, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn color_mode(&self) -> crate::gfx::ColorMode {
        self.color
    }
    /// A worker keeps the data paths and counters, without owning its service registry.
    pub(crate) fn dictionary_context(&self) -> Self {
        Self {
            dictionary_service: Default::default(),
            dictionary_downloads: Default::default(),
            sync: Default::default(),
            wifi: Default::default(),
            ..self.clone()
        }
    }
    /// Returns the shared library worker, starting one if none is running.
    pub fn library_worker(&self, waker: crate::platform::Waker) -> crate::library::worker::Worker {
        let mut slot = self.library_worker.lock_unpoisoned();
        if let Some(inner) = slot.upgrade() {
            return crate::library::worker::Worker::from_inner(inner);
        }
        let context = Self {
            dictionary_service: Default::default(),
            library_worker: Default::default(),
            sync: Default::default(),
            wifi: Default::default(),
            ..self.clone()
        };
        let worker = crate::library::worker::Worker::new(context, self.library_folders(), waker);
        *slot = worker.weak();
        worker
    }
    /// Pauses background cover and fingerprint work on the shared library
    /// worker, if one is running. Does not start a worker when none exists.
    pub fn pause_library_covers(&self) -> Option<crate::library::worker::CoverPause> {
        Some(self.running_library_worker()?.pause_covers())
    }
    /// The shared library worker, if one is running; never starts one.
    pub fn running_library_worker(&self) -> Option<crate::library::worker::Worker> {
        let inner = self.library_worker.lock_unpoisoned().upgrade()?;
        Some(crate::library::worker::Worker::from_inner(inner))
    }
    /// The defaults while `settings.json` can't be read (see `read_settings`);
    /// they aren't cached, so the next call reads it again.
    pub fn settings(&self) -> Settings {
        self.settings_to_edit().unwrap_or_else(|e| {
            static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                log::error!("reading settings, using the defaults: {e:#}");
            }
            normalize_settings(Settings::default())
        })
    }
    /// The settings to change and save, or why they can't be read.
    fn settings_to_edit(&self) -> Result<Settings> {
        if let Some(confirmed) = credentials::quarantined(self) {
            return Ok(confirmed);
        }
        let mut slot = self.settings_cache.lock_unpoisoned();
        if let Some(cached) = slot.as_ref() {
            return Ok(cached.clone());
        }
        let s = normalize_settings(read_settings(&self.root.join("settings.json"))?);
        *slot = Some(s.clone());
        Ok(s)
    }
    /// Overwrites all settings. Tests only: elsewhere `update_settings`
    /// changes them, so concurrent edits of other fields aren't lost.
    #[cfg(test)]
    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        let _guard = self.settings_write.lock_unpoisoned();
        let before = self.settings_to_edit()?;
        self.write_settings_locked(&before, s).map(|_| ())
    }
    /// Keeps the name the mDNS responder won (`verso-2` if another device
    /// had `verso`), so the Kindle is found by the same name next time.
    pub fn remember_hostname(&self, name: Option<&str>) {
        let Some(name) = name else { return };
        if self.settings().hostname == name {
            return;
        }
        if let Err(e) = self.update_settings(|s| s.hostname = name.to_owned()) {
            log::error!("saving the device name: {e:#}");
        }
    }
    /// Serialized read-modify-write of `settings.json`, returning the
    /// `(before, after)` `settings_saves` counters for this write.
    pub fn update_settings(&self, edit: impl FnOnce(&mut Settings)) -> Result<(u64, u64)> {
        let _guard = self.settings_write.lock_unpoisoned();
        credentials::ensure_writable(self)?;
        let mut settings = self.settings_to_edit()?;
        let before = settings.clone();
        edit(&mut settings);
        #[cfg(not(test))]
        anyhow::ensure!(credentials::same_protected(&before, &settings), "Use the credential transaction owner");
        self.write_settings_locked(&before, &settings)
    }
    fn write_settings_locked(&self, before: &Settings, s: &Settings) -> Result<(u64, u64)> {
        self.write_settings_changes_locked(before, s, &[])
    }
    fn write_settings_changes_locked(&self, before: &Settings, s: &Settings, forced: &[&[&str]]) -> Result<(u64, u64)> {
        anyhow::ensure!(
            credentials::quarantined(self).is_none(),
            "Storage outcome is unknown. Restart before editing again."
        );
        let path = self.root.join("settings.json");
        let after = serde_json::to_value(s)?;
        let mut value = match read_checked::<serde_json::Value>(&path)? {
            Some(mut raw) => {
                anyhow::ensure!(raw.is_object(), "invalid stored settings object");
                if before.page_layout != s.page_layout
                    && let Some(layout) = raw.get("page_layout")
                {
                    // A slot enum failure projects the entire layout to defaults.
                    // Editing one slot must not replace unknown neighboring slots.
                    anyhow::ensure!(
                        serde_json::from_value::<crate::page_layout::PageLayout>(layout.clone()).is_ok(),
                        "Unsupported stored page layout; existing data preserved"
                    );
                }
                settings::merge_edit(&mut raw, &serde_json::to_value(before)?, &after);
                raw
            }
            None => after.clone(),
        };
        for fields in forced {
            let mut target = &mut value;
            let mut source = &after;
            for field in *fields {
                source = &source[*field];
                target = &mut target[*field];
            }
            *target = source.clone();
        }
        if let Err(error) = atomic(&path, &value) {
            if error.is::<atomic::IndeterminateWrite>() {
                credentials::quarantine(self, before.clone());
            }
            return Err(error);
        }
        if !credentials::same_protected(before, s)
            || before.progress_sync.on != s.progress_sync.on
            || !forced.is_empty()
        {
            credentials::invalidate(self);
        }
        *self.settings_cache.lock_unpoisoned() = Some(normalize_settings(s.clone()));
        let before = self.settings_saves.fetch_add(1, std::sync::atomic::Ordering::Release);
        Ok((before, before + 1))
    }
    /// Changes whenever settings were saved; compare to notice edits.
    pub fn settings_saves(&self) -> u64 {
        self.settings_saves.load(std::sync::atomic::Ordering::Acquire)
    }
    /// Lenient on purpose: a failed read opens Library at the top, and the
    /// next browse saves over it, as any move would.
    pub fn navigation(&self) -> Navigation {
        read(&self.root.join("library-navigation.json")).unwrap_or_default()
    }
    pub fn save_navigation(&self, navigation: &Navigation) -> Result<()> {
        let started = std::time::Instant::now();
        let result = atomic(&self.root.join("library-navigation.json"), navigation);
        log::debug!("navigation write: {:?}, ok={}", started.elapsed(), result.is_ok());
        result
    }
    /// The reading speed carried over from previous books. Lenient on
    /// purpose: it's an estimate, and a failed read only restarts it from
    /// this session's samples.
    pub fn reading_speed(&self) -> Option<crate::reader::speed::ReadingSpeed> {
        read(&self.root.join("reading-speed.json"))
    }
    pub fn save_reading_speed(&self, speed: &crate::reader::speed::ReadingSpeed) -> Result<()> {
        atomic(&self.root.join("reading-speed.json"), speed)
    }
    pub fn book(&self, id: &str) -> BookState {
        if !valid_record_id(id) {
            return BookState::default();
        }
        read(&self.book_path(id)).unwrap_or_default()
    }
    /// A book's state for a caller that decides a write from it outside the
    /// position writer (`read_checked`): a record that can't be read or parsed
    /// is an error rather than a fresh book, and is left in place.
    pub(crate) fn book_checked(&self, id: &str) -> Result<BookState> {
        Ok(self.book_state_to_edit(id)?.unwrap_or_default())
    }
    /// Bounded, non-mutating checked state read. None means genuinely absent;
    /// corrupt, unreadable, oversized or redirected records remain errors.
    pub(crate) fn recommendation_state(&self, id: &str) -> Result<Option<BookState>> {
        use std::io::Read;
        anyhow::ensure!(valid_record_id(id), "Unsafe Library record identity");
        let path = self.book_path(id);
        anyhow::ensure!(verso_update::identity::writable(&path), "redirected state record");
        let file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mut bytes = Vec::new();
        file.take(256 * 1024 + 1).read_to_end(&mut bytes)?;
        anyhow::ensure!(bytes.len() <= 256 * 1024, "state exceeds query budget");
        Ok(Some(serde_json::from_slice(&bytes)?))
    }
    pub(crate) fn reading_revision(&self) -> u64 {
        self.book_reads_revision.load(std::sync::atomic::Ordering::Acquire)
    }
    /// A book's state to change and save again (see `read_to_edit`).
    pub(crate) fn book_to_edit(&self, id: &str) -> Result<BookState> {
        #[cfg(test)]
        BOOK_EDIT_READS.with(|n| n.set(n.get() + 1));
        Ok(self.book_state_to_edit(id)?.unwrap_or_default())
    }
    /// Like `book_to_edit`, but None when the book has no record.
    pub(crate) fn book_state_to_edit(&self, id: &str) -> Result<Option<BookState>> {
        anyhow::ensure!(valid_record_id(id), "Unsafe Library record identity");
        read_authority(&self.book_path(id))?.map(legacy_book).transpose()
    }
    /// Changes whenever an external caller writes or removes a book record.
    pub(crate) fn book_saves(&self) -> u64 {
        self.book_saves.load(std::sync::atomic::Ordering::Acquire)
    }
    /// Read and change the current record under the same publication lock.
    /// Callers supply an operation, never a snapshot read before taking the lock.
    pub(crate) fn update_book(
        &self,
        id: &str,
        edit: impl FnOnce(&mut BookState) -> Result<()>,
    ) -> Result<(BookState, BookState)> {
        self.edit_book(id, false, None, edit).map(|(old, state, _)| (old, state))
    }
    #[cfg(test)]
    pub(crate) fn update_book_status(
        &self,
        id: &str,
        edit: impl FnOnce(&mut BookState) -> Result<()>,
    ) -> Result<(BookState, BookState)> {
        self.edit_book(id, true, None, edit).map(|(old, state, _)| (old, state))
    }
    pub(crate) fn library_status(
        &self,
        book: &crate::library::Book,
        history: bool,
        edit: impl FnOnce(&mut BookState) -> Result<()>,
    ) -> Result<(BookState, BookState, crate::stats::store::HistoryOutcome)> {
        self.edit_book(&book.id, true, Some((book, self.book_saves(), history)), edit)
    }
    fn edit_book(
        &self,
        id: &str,
        claim_status: bool,
        library: Option<(&crate::library::Book, u64, bool)>,
        edit: impl FnOnce(&mut BookState) -> Result<()>,
    ) -> Result<(BookState, BookState, crate::stats::store::HistoryOutcome)> {
        let lock = if library.is_some() { self.lock_sources() } else { self.lock_books() };
        if let Some((book, since, _)) = library {
            anyhow::ensure!(!self.book_removed_since(id, since), "Book was removed; select it again");
            if let Some(worker) = &lock.worker {
                let current = worker.status_index()?;
                let row = crate::library::files::checked_source(&current, id, &book.path)?;
                anyhow::ensure!(row.available && row.fingerprint == book.fingerprint, "Book changed; select it again");
                crate::library::files::check_status_source(row)?;
            }
        }
        self.edit_owned(lock, id, claim_status, library.and_then(|(book, _, history)| history.then_some(book)), edit)
    }

    // A Library worker already owns its index. Never upgrade the worker's
    // weak handle on that thread or recapture the queued removal baseline.
    pub(crate) fn edit_owned(
        &self,
        mut lock: BookWrite,
        id: &str,
        claim_status: bool,
        history: Option<&crate::library::Book>,
        edit: impl FnOnce(&mut BookState) -> Result<()>,
    ) -> Result<(BookState, BookState, crate::stats::store::HistoryOutcome)> {
        let old = self.book_checked(id)?;
        let mut state = old.clone();
        edit(&mut state)?;
        let result = self.write_book(&mut lock, id, &state);
        if claim_status
            && (result.is_ok() || result.as_ref().is_err_and(|e| e.downcast_ref::<IndeterminateWrite>().is_some()))
        {
            lock.status_claim(&self.book_path(id));
        }
        result?;
        self.book_saves.fetch_add(1, std::sync::atomic::Ordering::Release);
        let history = if let Some(book) = history
            && let Some(effect) = crate::stats::store::Finish::between(id, &old, &state, crate::clock::utc_offset)
        {
            self.record_finished(&[(effect, Some(crate::stats::Title::of(book)))])
        } else {
            crate::stats::store::HistoryOutcome::Saved
        };
        drop(lock);
        self.sync_home(id, &state);
        Ok((old, state, history))
    }
    /// Captures the checked Open projection and its process-local ownership
    /// together. No persistent revision or external-writer CAS is implied.
    pub(crate) fn open_book_state(&self, id: &str) -> Result<(BookState, BookRevision)> {
        let lock = self.lock_books();
        let state = self.book_checked(id)?;
        Ok((state, lock.revision(&self.book_path(id))))
    }
    /// Writes `books/<id>.json` and updates Home (an external write: the
    /// position writer re-reads the record before its next save).
    #[cfg(test)]
    pub fn save_book(&self, id: &str, s: &BookState) -> Result<()> {
        let mut lock = self.lock_books();
        self.write_book(&mut lock, id, s)?;
        self.book_saves.fetch_add(1, std::sync::atomic::Ordering::Release);
        drop(lock);
        self.sync_home(id, s);
        Ok(())
    }
    /// Serializes internal checked read/modify/publication, including independent
    /// Store handles. Its small in-memory position/removal epochs fence stale
    /// Reader handles even after A -> B -> A or remove/recreate.
    pub(crate) fn lock_books(&self) -> BookWrite {
        BookWrite { guard: book_writer().lock_unpoisoned(), worker: None }
    }
    /// Dropping the last Worker joins its thread, which can itself need
    /// BookWrite. Upgrade before locking and release it only after unlocking.
    pub(crate) fn lock_sources(&self) -> BookWrite {
        let worker = self.running_library_worker();
        BookWrite { guard: book_writer().lock_unpoisoned(), worker }
    }
    /// Writes authoritative state while the caller still owns its checked read.
    pub(crate) fn write_book(&self, lock: &mut BookWrite, id: &str, s: &BookState) -> Result<()> {
        let path = self.book_path(id);
        let before = self.book_checked(id)?;
        self.book_reads_revision.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let result = atomic(&path, s);
        self.book_reads_revision.fetch_add(1, std::sync::atomic::Ordering::Release);
        if result.is_ok() || result.as_ref().is_err_and(|e| e.downcast_ref::<IndeterminateWrite>().is_some()) {
            lock.published(&path, &before, s);
        }
        result
    }
    /// Updates derived `home.json` and `opened.json` for a book whose state is
    /// already durable. Failures only log: a rebuildable display cache must
    /// never make a durable position look failed, cause an old position to
    /// replay, or erase book state.
    pub(crate) fn sync_home(&self, id: &str, s: &BookState) {
        if let Err(error) = self.update_home_after_save(id, s) {
            log::warn!("updating Home summary: {error:#}");
        }
    }
    /// Sets the finished flag of many books, skipping those that already have
    /// it (see `BookState::mark_finished`). Home is updated once, for the books it shows, rather than per
    /// book, and so are the statistics' finished dates, naming books by `title`.
    /// Returns the saved states, and the error that stopped the rest.
    #[cfg(test)]
    pub fn set_finished(
        &self,
        ids: &[String],
        finished: bool,
        title: &dyn Fn(&str) -> Option<crate::stats::Title>,
    ) -> (Vec<(String, BookState)>, Option<anyhow::Error>) {
        let (changed, error, _) =
            self.set_finished_checked(ids, finished, title, crate::update::unix_now(), &|_| Ok(()));
        (changed, error)
    }

    pub(crate) fn set_finished_checked(
        &self,
        ids: &[String],
        finished: bool,
        title: &dyn Fn(&str) -> Option<crate::stats::Title>,
        now: u64,
        admit: &dyn Fn(&str) -> Result<()>,
    ) -> (Vec<(String, BookState)>, Option<anyhow::Error>, crate::stats::store::HistoryOutcome) {
        let mut changed = Vec::new();
        let mut files = Vec::new();
        let mut finishes = Vec::new();
        let mut previous = Vec::new();
        let mut error = None;
        let mut lock = self.lock_books();
        // Checked reads preserve unreadable authority rather than turning it
        // into a default record. Committed batch members also change provenance.
        self.book_reads_revision.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let saved = (!finished).then(|| self.saved_book_ids());
        for id in ids {
            if let Err(e) = admit(id) {
                error = Some(e);
                break;
            }
            if saved.as_ref().is_some_and(|saved| !saved.contains(id)) {
                // An explicit Unfinished operation also supersedes an older
                // failed Finish when no state has yet been published.
                lock.status_claim(&self.book_path(id));
                continue;
            }
            if !verso_update::identity::writable(&self.book_path(id)) {
                error = Some(anyhow::anyhow!("unsafe record path"));
                break;
            }
            #[cfg(test)]
            BOOK_EDIT_READS.with(|n| n.set(n.get() + 1));
            let mut state = match self.book_checked(id) {
                Ok(state) => state,
                Err(e) => {
                    error = Some(e);
                    break;
                }
            };
            let old = state.clone();
            if !state.mark_finished(finished, now) {
                lock.status_claim(&self.book_path(id));
                continue;
            }
            match serde_json::to_vec(&state) {
                Ok(bytes) => files.push((format!("{id}.json"), bytes)),
                Err(e) => {
                    error = Some(e.into());
                    break;
                }
            }
            finishes.push(
                crate::stats::store::Finish::between(id, &old, &state, crate::clock::utc_offset)
                    .map(|f| (f, title(id))),
            );
            previous.push(old);
            changed.push((id.clone(), state));
        }
        // One data sync for them all; a failure keeps those renamed before it.
        let (written, failed) = atomic_batch(&self.root.join("books"), &files);
        let uncertain =
            files.len() == 1 && failed.as_ref().is_some_and(|(_, e)| e.downcast_ref::<IndeterminateWrite>().is_some());
        if let Some((_, e)) = failed {
            error = Some(e);
        }
        for (i, ((id, state), old)) in changed.iter().zip(&previous).enumerate() {
            if i < written || uncertain {
                lock.published(&self.book_path(id), old, state);
            }
        }
        changed.truncate(written);
        finishes.truncate(written);
        if !changed.is_empty() {
            self.book_saves.fetch_add(1, std::sync::atomic::Ordering::Release);
        }
        self.book_reads_revision.fetch_add(1, std::sync::atomic::Ordering::Release);
        let history = self.record_finished(&finishes.into_iter().flatten().collect::<Vec<_>>());
        drop(lock);
        if let Err(e) = self.update_shown_after_saves(&changed) {
            log::warn!("updating Home summary: {e:#}");
        }
        (changed, error, history)
    }
    /// Writes many books' states in one pass (the KOReader import), stopping
    /// at the first failure. Home and the opened order aren't updated per
    /// book: the caller rebuilds them once. Returns how many were written,
    /// and the error that stopped the rest.
    /// `progress(written, total)` hears of each committed book, starting
    /// with `(0, total)` when `states` isn't empty.
    #[cfg(test)]
    pub fn save_books(
        &self,
        states: &[(String, BookState)],
        progress: &mut dyn FnMut(usize, usize),
    ) -> (usize, Option<anyhow::Error>) {
        let mut lock = self.lock_books();
        self.save_books_locked(&mut lock, states, progress)
    }
    pub(crate) fn save_books_locked(
        &self,
        lock: &mut BookWrite,
        states: &[(String, BookState)],
        progress: &mut dyn FnMut(usize, usize),
    ) -> (usize, Option<anyhow::Error>) {
        if states.is_empty() {
            return (0, None);
        }
        let total = states.len();
        progress(0, total);
        let mut files = Vec::with_capacity(total);
        let mut previous = Vec::with_capacity(total);
        for (id, state) in states {
            match self.book_checked(id) {
                Ok(old) => previous.push(old),
                Err(error) => return (0, Some(error)),
            }
            match serde_json::to_vec(state) {
                Ok(bytes) => files.push((format!("{id}.json"), bytes)),
                Err(e) => {
                    return (0, Some(anyhow::Error::from(e).context(format!("saving the reading state of {id}"))));
                }
            }
        }
        self.book_reads_revision.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let (written, error) = atomic_batch_with_progress(&self.root.join("books"), &files, progress);
        self.book_reads_revision.fetch_add(1, std::sync::atomic::Ordering::Release);
        let uncertain =
            states.len() == 1 && error.as_ref().is_some_and(|(_, e)| e.downcast_ref::<IndeterminateWrite>().is_some());
        for (i, ((id, state), old)) in states.iter().zip(&previous).enumerate() {
            if i < written || uncertain {
                lock.published(&self.book_path(id), old, state);
            }
        }
        let error = error.map(|(index, e)| match index.and_then(|i| states.get(i)) {
            Some((id, _)) => e.context(format!("saving the reading state of {id}")),
            None => e.context("saving reading states"),
        });
        if written > 0 {
            self.book_saves.fetch_add(1, std::sync::atomic::Ordering::Release);
            self.bulk_saves.fetch_add(1, std::sync::atomic::Ordering::Release);
        }
        (written, error)
    }
    /// Optional history, after required state publication. Its result must reach
    /// the producer's feedback; it never turns a saved status into a failed save.
    pub(crate) fn record_finished(
        &self,
        changes: &[(crate::stats::store::Finish, Option<crate::stats::Title>)],
    ) -> crate::stats::store::HistoryOutcome {
        crate::stats::store::record_finished_bounded(&self.root, changes)
    }
    /// Changes whenever `save_books` wrote something; compare to notice it.
    pub fn bulk_saves(&self) -> u64 {
        self.bulk_saves.load(std::sync::atomic::Ordering::Acquire)
    }
    /// Ids that have a reading-state record, from one directory listing, so
    /// books never opened cost no failed file open. None when listing fails.
    pub fn book_state_ids(&self) -> Option<std::collections::HashSet<String>> {
        let entries = match std::fs::read_dir(self.root.join("books")) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Default::default()),
            Err(e) => {
                log::warn!("listing reading states: {e}");
                return None;
            }
        };
        let mut ids = std::collections::HashSet::new();
        for entry in entries {
            let name = entry.ok()?.file_name();
            if let Some(id) = name.to_str().and_then(|name| name.strip_suffix(".json")) {
                ids.insert(id.to_owned());
            }
        }
        Some(ids)
    }
    /// One directory listing of `books/*.json`, falling back to per-book reads
    /// when listing fails.
    pub fn saved_book_ids(&self) -> BookStateIds {
        BookStateIds(self.book_state_ids())
    }
    /// Removes a deleted book's reading state. A missing record is fine. Its
    /// statistics stay, named, under `stats/`.
    #[cfg(test)]
    pub fn remove_book(&self, id: &str) -> Result<()> {
        if frozen(&self.book_path(id)) {
            return Ok(());
        }
        let mut lock = self.lock_books();
        self.remove_book_locked(&mut lock, id)
    }
    pub(crate) fn remove_book_locked(&self, lock: &mut BookWrite, id: &str) -> Result<()> {
        anyhow::ensure!(!frozen(&self.book_path(id)), "Application data is frozen; no source mutation admitted");
        self.book_checked(id)?;
        anyhow::ensure!(verso_update::identity::writable(&self.book_path(id)), "unsafe record path");
        self.book_reads_revision.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let result = match std::fs::remove_file(self.book_path(id)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => {
                lock.removed(&self.book_path(id));
                let saves = self.book_saves.fetch_add(1, std::sync::atomic::Ordering::Release) + 1;
                self.removed_books.lock_unpoisoned().insert(id.to_owned(), saves);
                atomic::acknowledge_removal(&self.book_path(id))
            }
        };
        self.book_reads_revision.fetch_add(1, std::sync::atomic::Ordering::Release);
        result
    }
    /// Whether `id`'s record was removed after `book_saves` read `since`.
    pub(crate) fn book_removed_since(&self, id: &str, since: u64) -> bool {
        self.removed_books.lock_unpoisoned().get(id).is_some_and(|&at| at > since)
    }
    /// The library index to show; anything but a readable current index is
    /// empty. The library worker, which saves over it, uses `library_to_edit`.
    pub fn library(&self) -> LibraryIndex {
        let started = std::time::Instant::now();
        let index = read::<LibraryIndex>(&self.root.join("library.json"))
            .filter(|index| index.version == LibraryIndex::VERSION)
            .map(normalized)
            .unwrap_or_default();
        log_cached_index(&index, started);
        index
    }
    /// The index the library worker scans from and saves over. A missing or
    /// older file is empty. Invalid records stay in place and block scanning.
    /// One that can't be read, or that a newer
    /// Verso wrote, is an error: the book ids a scan assigns without it would
    /// orphan renamed and edited books' reading state, so it must never be
    /// replaced by that scan.
    pub(crate) fn library_to_edit(&self) -> Result<LibraryIndex> {
        #[derive(Deserialize)]
        struct Version {
            version: u32,
        }
        let started = std::time::Instant::now();
        let path = self.root.join("library.json");
        let newer =
            |version: u32| anyhow::anyhow!("{} is from a newer Verso (index version {version})", path.display());
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(LibraryIndex::default()),
            Err(e) => return Err(anyhow::Error::from(e).context(format!("reading {}", path.display()))),
        };
        let index = match serde_json::from_slice::<LibraryIndex>(&bytes) {
            Ok(index) if index.version > LibraryIndex::VERSION => return Err(newer(index.version)),
            Ok(index) if index.version == LibraryIndex::VERSION => normalized(index),
            Ok(_) => LibraryIndex::default(),
            Err(e) => {
                // A newer index may not parse as this one.
                if let Ok(Version { version }) = serde_json::from_slice(&bytes)
                    && version > LibraryIndex::VERSION
                {
                    return Err(newer(version));
                }
                return Err(e.into());
            }
        };
        anyhow::ensure!(
            index.books.iter().all(|b| valid_record_id(&b.id) && valid_record_id(&b.annotation_id)),
            "Unsafe Library record identity"
        );
        log_cached_index(&index, started);
        Ok(index)
    }
    pub fn save_library(&self, index: &LibraryIndex) -> Result<()> {
        self.save_library_owned(index, None)
    }
    pub(crate) fn save_library_owned(&self, index: &LibraryIndex, _owner: Option<&BookWrite>) -> Result<()> {
        let started = std::time::Instant::now();
        let result = atomic(&self.root.join("library.json"), index);
        // Every batch of covers saves the index: only a slow or failed save
        // is worth a line in a problem report.
        let elapsed = started.elapsed();
        let notable = result.is_err() || elapsed >= std::time::Duration::from_millis(500);
        log::log!(
            if notable { log::Level::Warn } else { log::Level::Debug },
            "startup stage: index persistence books={} elapsed_us={} ok={}",
            index.books.len(),
            elapsed.as_micros(),
            result.is_ok()
        );
        result
    }
    /// `covers/`: `sizes.json` and the shard folders the thumbnails are in.
    pub fn covers_dir(&self) -> PathBuf {
        self.root.join("covers")
    }
    /// The shard folder of a cover key's thumbnails: `covers/<first two
    /// hex digits>`. One flat folder of a large library's thumbnails would
    /// pass FAT32's 65,534 entries a folder (long names take several).
    pub fn cover_shard(&self, key: &str) -> PathBuf {
        self.covers_dir().join(key.get(..2).unwrap_or("00"))
    }
    pub fn cover_path(&self, key: &str) -> PathBuf {
        self.cover_shard(key).join(format!("{key}.png"))
    }
    /// The quarter-size thumbnail for folder previews; same key as the full one.
    pub fn small_cover_path(&self, key: &str) -> PathBuf {
        self.cover_shard(key).join(format!("{key}-s.png"))
    }
    /// A thumbnail at a tile size the library draws covers at.
    pub fn tile_cover_path(&self, key: &str, width: u32, height: u32) -> PathBuf {
        self.cover_shard(key).join(format!("{key}-{width}x{height}.png"))
    }
    /// The tile sizes `tile_cover_path` files are kept for.
    pub fn tile_sizes_path(&self) -> PathBuf {
        self.covers_dir().join("sizes.json")
    }
    /// Full-resolution covers kept for Home's Continue reading card (at most
    /// one book at a time, separate from `covers/` shards).
    pub fn hero_cover_dir(&self) -> PathBuf {
        self.root.join("home-covers")
    }
    /// A high-resolution cover for Home's Continue reading slot at `width × height`.
    pub fn hero_cover_path(&self, key: &str, width: u32, height: u32) -> PathBuf {
        self.hero_cover_dir().join(format!("{key}-{width}x{height}.png"))
    }
    pub fn annotation_dir(&self) -> PathBuf {
        self.root.join("annotations")
    }
    /// Markdown exports of highlights and notes, reachable over USB.
    pub fn export_dir(&self) -> PathBuf {
        self.root.join("exports")
    }
    pub fn dictionary_dir(&self) -> PathBuf {
        self.root.join("dictionaries")
    }
    /// The user's sleep pictures (`/mnt/us/verso/sleep`).
    pub fn sleep_dir(&self) -> PathBuf {
        self.sleep_pictures.clone()
    }
    /// Sleep pictures prepared for the screen, rebuildable
    /// (`/mnt/us/verso/cache/sleep`).
    pub fn sleep_cache_dir(&self) -> PathBuf {
        self.sleep_cache.clone()
    }
    /// User-installed Hunspell dictionaries (`.aff`/`.dic` pairs) for base
    /// forms, next to the native dictionaries folder.
    pub fn hunspell_dir(&self) -> PathBuf {
        self.root.join("hunspell")
    }
    pub fn dictionary_cache(&self) -> PathBuf {
        self.root.join("dictionary-cache")
    }
    pub fn dictionary_preferences(&self) -> PathBuf {
        self.root.join("dictionaries.json")
    }
    /// Where downloaded dictionary packs are installed, one folder each.
    pub fn dictionary_downloads_dir(&self) -> PathBuf {
        self.dictionary_downloads_dir.clone()
    }
    /// The dictionary catalog and the `verso-dict-download` thread.
    pub fn dictionary_downloads(&self) -> std::sync::Arc<crate::dictionary::downloads::Downloads> {
        self.dictionary_downloads.get_or_init(|| crate::dictionary::downloads::Downloads::new(self)).clone()
    }
    pub fn updates(&self) -> std::sync::Arc<crate::update::Updates> {
        self.updates
            .get_or_init(|| {
                let paths = crate::update::Paths::for_device(&self.root);
                let source = crate::update::Source::configured();
                std::sync::Arc::new(crate::update::Updates::new(paths, source, self.wifi()))
            })
            .clone()
    }
    pub fn online(&self) -> &std::sync::Arc<crate::online::Service> {
        self.online.get_or_init(|| crate::online::Service::new(self.wifi(), self.dictionary_context()))
    }
    /// Progress sync. Its thread holds a clone without the service handles.
    pub fn sync(&self) -> &std::sync::Arc<crate::sync::service::Service> {
        self.sync.get_or_init(|| crate::sync::service::Service::new(self.dictionary_context(), self.wifi()))
    }
    /// Progress sync if it has started: Settings reads its status without
    /// starting it.
    pub fn sync_started(&self) -> Option<&std::sync::Arc<crate::sync::service::Service>> {
        self.sync.get()
    }
    /// The Wi-Fi keeper, in the mode the settings ask for.
    pub fn wifi(&self) -> std::sync::Arc<crate::platform::wifi::Keeper> {
        self.wifi
            .get_or_init(|| {
                let radio = std::sync::Arc::new(crate::platform::wifi::DeviceRadio);
                let marker = crate::platform::storage::paths().temp.join(crate::platform::wifi::RESTORE_MARKER);
                let keeper = crate::platform::wifi::Keeper::new(radio, self.settings().wifi_auto);
                let mut keeper = keeper.with_restore_marker(marker);
                let protocol = verso_update::launcher::protocol();
                if !crate::platform::wifi::auto_available(protocol) {
                    log::info!("Wi-Fi: no Automatic mode under launcher protocol {protocol}");
                    keeper = keeper.without_auto();
                }
                std::sync::Arc::new(keeper)
            })
            .clone()
    }
    /// Inject the same authoritative keeper at every owner boundary in tests.
    #[cfg(test)]
    pub fn with_wifi(self, keeper: std::sync::Arc<crate::platform::wifi::Keeper>) -> Self {
        Self { wifi: std::sync::Arc::new(std::sync::OnceLock::from(keeper)), ..self }
    }

    /// Syncs through `service` instead of the configured server.
    #[cfg(test)]
    pub fn with_sync(self, service: std::sync::Arc<crate::sync::service::Service>) -> Self {
        Self { sync: std::sync::Arc::new(std::sync::OnceLock::from(service)), ..self }
    }
    /// Looks things up through `service` instead of the internet.
    #[cfg(test)]
    pub fn with_online(self, service: std::sync::Arc<crate::online::Service>) -> Self {
        Self { online: std::sync::Arc::new(std::sync::OnceLock::from(service)), ..self }
    }
    /// Notes that the web app wrote into Verso's live data (`*.json`,
    /// `books`, `annotations`): see `live_data_edited`.
    pub fn note_live_data_edit(&self) {
        if !self.live_data_edited.swap(true, std::sync::atomic::Ordering::SeqCst) {
            log::info!("Verso's data was edited through the web app; it applies after a restart");
        }
    }
    /// True once the web app wrote into Verso's live data, until Verso
    /// starts again: Wi-Fi transfer offers Restart to apply and keeps its
    /// Books tab read-only.
    pub fn live_data_edited(&self) -> bool {
        self.live_data_edited.load(std::sync::atomic::Ordering::SeqCst)
    }
    /// Restart to apply: from now on nothing under the data folder is
    /// written, by this store, its clones or anything else that saves there
    /// (`atomic_bytes`). Verso is leaving so that it reads hand-edited data
    /// again, and its saves on the way out (screens, the library worker,
    /// the navigation and position writers, the dictionary service) would
    /// overwrite the edits. Never undone: the process exits.
    pub fn freeze(&self) {
        log::info!("not saving anything more in {}: restarting to apply edits", self.root.display());
        atomic::freeze(self.root.clone());
    }
    /// Verso's data folder (`/mnt/us/verso/data` on the Kindle).
    pub fn root(&self) -> PathBuf {
        self.root.clone()
    }
    pub fn wordforms_dir(&self) -> PathBuf {
        self.wordforms.clone()
    }
    pub(crate) fn admission_folders(&self) -> Vec<PathBuf> {
        let projection = settings::settings_snapshot(&self.root.join("settings.json")).unwrap_or_default();
        folder_paths(normalize_settings(projection), std::env::var_os("VERSO_BOOKS"))
    }
    pub fn library_folders(&self) -> Vec<PathBuf> {
        folder_paths(self.settings(), std::env::var_os("VERSO_BOOKS"))
    }
    /// A bad settings record must never expand a narrow selection to all documents.
    pub(crate) fn checked_library_folders(&self) -> Result<Vec<PathBuf>> {
        Ok(folder_paths(self.settings_to_edit()?, std::env::var_os("VERSO_BOOKS")))
    }
    /// `VERSO_BOOKS` replaces the saved folder list (for development).
    pub fn library_folders_overridden() -> bool {
        std::env::var_os("VERSO_BOOKS").is_some()
    }
    /// Add-picker/root-removal compare-and-save under the existing settings lock.
    /// Setup retains its own explicitly approved parent-absorption policy.
    pub fn save_library_folders_checked(&self, expected: &[PathBuf], folders: Vec<PathBuf>) -> Result<()> {
        let _guard = self.settings_write.lock_unpoisoned();
        let before = self.settings_to_edit()?;
        anyhow::ensure!(!Self::library_folders_overridden(), "Library folders are externally configured");
        anyhow::ensure!(folder_paths(before.clone(), None) == expected, "Library folders changed. Reopen the picker.");
        anyhow::ensure!(
            folders.iter().any(|p| std::fs::read_dir(p).is_ok()),
            "Keep at least one accessible Library folder"
        );
        let mut settings = before.clone();
        settings.library_folders = Some(folders);
        settings.library_folder = None;
        self.write_settings_locked(&before, &settings)?;
        if let Some(worker) = self.running_library_worker() {
            worker.set_roots(settings.library_folders.clone().unwrap());
        }
        Ok(())
    }
    /// Saves the folder list edited in Settings.
    pub fn save_library_folders(&self, folders: Vec<PathBuf>) -> Result<()> {
        self.update_settings(|settings| {
            settings.library_folders = Some(folders);
            settings.library_folder = None;
        })
        .map(|_| ())
    }
    #[cfg(test)]
    pub fn at(root: PathBuf) -> Self {
        Self {
            // Inside the test's own folder, not beside it: most tests root
            // the store directly in the temp folder, where `beside` would
            // share one `/tmp/cache/sleep` between tests running side by side.
            sleep_pictures: root.join("sleep"),
            sleep_cache: root.join("cache").join("sleep"),
            wordforms: root.join("wordforms"),
            // Inside the test's own folder: tests run side by side.
            dictionary_downloads_dir: root.join("dictionary-downloads"),
            dictionary_downloads: Default::default(),
            root,
            selected_home: Default::default(),
            opened_leader: Default::default(),
            settings_saves: Default::default(),
            settings_cache: Default::default(),
            settings_write: Default::default(),
            book_saves: Default::default(),
            book_reads_revision: Default::default(),
            removed_books: Default::default(),
            bulk_saves: Default::default(),
            dictionary_service: Default::default(),
            dictionary_folder_revision: Default::default(),
            library_worker: Default::default(),
            updates: Default::default(),
            online: Default::default(),
            sync: Default::default(),
            wifi: Default::default(),
            live_data_edited: Default::default(),
            color: crate::gfx::ColorMode::Gray8,
            panel: (0, 0),
            model_name: String::new(),
            page_buttons: false,
            eclipse_waveforms: false,
            accelerometer: false,
            page_animation: false,
            keeps_light: false,
            bluetooth: Default::default(),
            shown: std::sync::Arc::new(u8::MAX.into()),
            ui_font_failed: Default::default(),
            fonts: None,
        }
    }
    pub(crate) fn book_path(&self, id: &str) -> PathBuf {
        self.root.join("books").join(format!("{id}.json"))
    }
}
// Library and imported IDs name a single record inside the locked
// namespace. Never allow an absolute or nested path to become a record.
pub(crate) fn valid_record_id(id: &str) -> bool {
    !matches!(id, "" | "." | "..") && !id.contains(['/', '\\', '\0'])
}

fn book_writer() -> &'static std::sync::Mutex<std::collections::HashMap<PathBuf, BookRevision>> {
    static BOOK_WRITE: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<PathBuf, BookRevision>>> =
        std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    &BOOK_WRITE
}
/// Proof that `Store::lock_books` is held.
pub(crate) struct BookWrite {
    guard: std::sync::MutexGuard<'static, std::collections::HashMap<PathBuf, BookRevision>>,
    pub(crate) worker: Option<crate::library::worker::Worker>,
}
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BookRevision {
    position: u64,
    removal: u64,
    status: u64,
    readers: usize,
}
impl BookWrite {
    fn revision(&self, path: &Path) -> BookRevision {
        self.guard.get(&book_key(path)).copied().unwrap_or_default()
    }
    fn published(&mut self, path: &Path, old: &BookState, new: &BookState) {
        if old.finished != new.finished
            || old.rereading != new.rereading
            || old.did_not_finish != new.did_not_finish
            || old.status_at != new.status_at
        {
            self.guard.entry(book_key(path)).or_default().status += 1;
        }
        if old.position != new.position
            || old.page != new.page
            || old.progress != new.progress
            || old.raw_progress != new.raw_progress
            || old.last_opened != new.last_opened
            || old.hidden_sections != new.hidden_sections
            || old.reading_speed != new.reading_speed
        {
            self.guard.entry(book_key(path)).or_default().position += 1;
        }
    }
    fn owns(&self, path: &Path, expected: BookRevision) -> bool {
        let current = self.revision(path);
        current.position == expected.position
            && current.removal == expected.removal
            && current.status == expected.status
    }
    pub(crate) fn removal_epoch(&self, path: &Path) -> u64 {
        self.revision(path).removal
    }
    pub(crate) fn reading(&self, path: &Path) -> bool {
        self.revision(path).readers > 0
    }
    fn status_claim(&mut self, path: &Path) {
        self.guard.entry(book_key(path)).or_default().status += 1;
    }
    fn presented(&mut self, path: &Path) {
        self.guard.entry(book_key(path)).or_default().position += 1;
    }
    fn reader(&mut self, path: &Path, add: bool) {
        let count = &mut self.guard.entry(book_key(path)).or_default().readers;
        if add {
            *count += 1;
        } else {
            *count -= 1;
        }
    }
    fn removed(&mut self, path: &Path) {
        self.guard.entry(book_key(path)).or_default().removal += 1;
    }
}
fn book_key(path: &Path) -> PathBuf {
    normalize(&std::path::absolute(path).unwrap_or_else(|_| path.to_owned()))
}
/// Sleep picture folders beside a data folder, as on the Kindle
/// (`verso/data` → `verso/sleep`, `verso/cache/sleep`).
fn beside(root: &Path) -> (PathBuf, PathBuf) {
    let up = root.parent().unwrap_or(root);
    (up.join("sleep"), up.join("cache").join("sleep"))
}
/// A read index with its paths normalized. Older desktop defaults included
/// `crates/verso/../..`; normalizing cached paths too means a spelling change
/// in the scan roots can't be mistaken for a move or replacement.
fn normalized(mut index: LibraryIndex) -> LibraryIndex {
    for path in &mut index.uncertain_paths {
        *path = normalize(path);
    }
    if let Some(scope) = &mut index.scan_scope {
        scope.roots = scope.roots.iter().map(|p| normalize(p)).collect();
    }
    for folder in &mut index.empty_folders {
        *folder = normalize(folder);
    }
    for book in &mut index.books {
        book.path = normalize(&book.path);
        if book.annotation_id.is_empty() {
            book.annotation_id = book.id.clone();
        }
    }
    index
}
fn log_cached_index(index: &LibraryIndex, started: std::time::Instant) {
    log::info!("startup stage: cached index books={} elapsed_us={}", index.books.len(), started.elapsed().as_micros());
}
// Desktop Open requires Library authority; retain this legacy helper for fixtures
// and the unchanged non-desktop compatibility surface.
#[cfg(any(test, not(feature = "desktop")))]
pub fn book_id(path: &Path) -> Result<String> {
    book_id_with_size(path, std::fs::metadata(path)?.len())
}
pub fn book_id_with_size(path: &Path, size: u64) -> Result<String> {
    let mut hash = 0xcbf29ce484222325u64;
    let name = path.file_name().context("book has no filename")?.as_encoded_bytes();
    for &b in name.iter().chain([0].iter()).chain(size.to_le_bytes().iter()) {
        hash = (hash ^ b as u64).wrapping_mul(0x100000001b3);
    }
    Ok(format!("{hash:016x}"))
}
/// The user's storage (`platform::storage::DevicePaths::storage`).
pub fn storage_root() -> Option<PathBuf> {
    crate::platform::storage::paths().storage.clone()
}
/// The library before a folder list is saved (`documents` on a Kindle).
/// Setup doesn't offer it as a choice: it finds the folders with books.
pub fn default_library_folders() -> Vec<PathBuf> {
    crate::platform::storage::paths().library_folders.clone()
}

impl BookState {
    pub fn presented(&mut self, p: &position::Presented, fresh_open: bool) {
        self.position = p.position.clone();
        self.page = p.page;
        self.progress = p.progress;
        self.raw_progress = p.raw_progress.filter(|&raw| raw != p.progress);
        if let Some(sections) = &p.hidden_sections {
            self.hidden_sections = sections.clone();
        }
        self.last_opened = p.at;
        if p.speed.is_some() {
            self.reading_speed = p.speed;
        }
        // Finished is sticky: opening a finished book to look something up
        // keeps it.
        if fresh_open {
            self.hidden_from_continue = false;
        }
    }
    /// Raw text progress for `known_progress`, falling back to `progress` when
    /// nothing was hidden (including files written before `raw_progress`).
    pub fn raw_progress(&self) -> u32 {
        self.raw_progress.unwrap_or(self.progress)
    }
    /// Marks the book finished or unfinished at `now`, ending any re-read and
    /// clearing *did not finish*. False when nothing changed.
    pub fn mark_finished(&mut self, finished: bool, now: u64) -> bool {
        if self.finished == finished && !self.rereading && !self.did_not_finish {
            return false;
        }
        self.finished = finished;
        self.did_not_finish = false;
        self.status_at = now;
        self.rereading = false;
        true
    }
    /// Marks the book did not finish (or clears it) at `now`. Mutually
    /// exclusive with `finished`, and clears any Home pin. False when nothing changed.
    pub fn mark_did_not_finish(&mut self, did_not_finish: bool, now: u64) -> bool {
        if self.did_not_finish == did_not_finish && (!did_not_finish || (!self.finished && self.pinned_at == 0)) {
            return false;
        }
        self.did_not_finish = did_not_finish;
        if did_not_finish {
            self.finished = false;
            self.rereading = false;
            self.pinned_at = 0;
        }
        self.status_at = now;
        true
    }
    /// Whether the book is pinned to Home's Recent books row. Matches
    /// `home::Entry::is_pinned`: a stale pin on a hidden or did-not-finish
    /// book doesn't count.
    pub fn pinned(&self) -> bool {
        self.pinned_at > 0 && !self.did_not_finish && !self.hidden_from_continue
    }
    /// Whether the book belongs in Continue reading: it has a place, isn't
    /// hidden or did-not-finish, and is unfinished or being re-read.
    pub fn continues(&self) -> bool {
        !self.position.0.is_empty()
            && !self.hidden_from_continue
            && !self.did_not_finish
            && (!self.finished || self.rereading)
    }
    /// Finished and not being re-read: the solid 100% bar.
    pub fn done(&self) -> bool {
        self.finished && !self.rereading
    }
}

/// Adds `folder` to `folders`, replacing folders inside it. None when it is
/// already part of the library (listed, or inside a listed folder).
pub fn with_folder(folders: &[PathBuf], folder: &Path) -> Option<Vec<PathBuf>> {
    let folder = normalize(folder);
    if folders.iter().any(|f| folder.starts_with(normalize(f))) {
        return None;
    }
    let mut result: Vec<_> = folders.iter().filter(|f| !normalize(f).starts_with(&folder)).cloned().collect();
    result.push(folder);
    Some(result)
}

/// Swaps the listed folder holding `folder` for `folder` itself, so a
/// library set to a wide folder (even the whole storage) can be narrowed.
/// None unless `folder` is strictly inside a listed folder.
pub fn narrowed_to(folders: &[PathBuf], folder: &Path) -> Option<Vec<PathBuf>> {
    let folder = normalize(folder);
    let outer = folders.iter().position(|f| {
        let f = normalize(f);
        folder != f && folder.starts_with(f)
    })?;
    let mut result = folders.to_vec();
    result[outer] = folder;
    Some(result)
}

fn folder_paths(settings: Settings, override_folders: Option<std::ffi::OsString>) -> Vec<PathBuf> {
    let folders = override_folders
        .map(|value| std::env::split_paths(&value).collect())
        .or(settings.library_folders)
        .or_else(|| settings.library_folder.map(|p| vec![p]))
        .unwrap_or_else(default_library_folders);
    let mut resolved = Vec::new();
    for folder in folders {
        let folder =
            if folder.is_relative() { std::env::current_dir().unwrap_or_default().join(folder) } else { folder };
        if !resolved.contains(&folder) {
            resolved.push(folder);
        }
    }
    distinct_roots(&resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Typography;
    #[test]
    fn incompatible_page_layout_blocks_edits_without_replacing_unknown_neighbor_slots() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.json");
        let raw = br#"{"page_layout":{"top":{"on":true,"slots":["book_title",null,"future_clock"]}},"future":7}"#;
        std::fs::write(&path, raw)?;
        let store = Store::at(dir.path().to_owned());
        assert!(
            store.update_settings(|s| s.page_layout.top.slots[1] = Some(crate::page_layout::BarItem::Battery)).is_err()
        );
        preservation_evidence("incompatible-page-layout", raw, &std::fs::read(&path)?);
        store.update_settings(|s| s.page_flash = 3)?;
        let after: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
        assert_eq!(after["page_layout"]["top"]["slots"][2], "future_clock");
        Ok(())
    }

    #[test]
    fn finished_journal_failure_survives_restart_without_replay_authority() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_owned());
        let blocked = dir.path().join("stats/books.json.tmp");
        std::fs::create_dir_all(&blocked)?;
        let ids = vec!["book".into()];
        let (changed, error) = store.set_finished(&ids, true, &|_| None);
        assert!(error.is_none() && changed.len() == 1, "book save is independently acknowledged");
        assert!(store.book_checked("book")?.finished);
        assert!(!dir.path().join("stats/books.json").exists());
        std::fs::remove_dir(blocked)?;
        let book_path = dir.path().join("books/book.json");
        let retained = std::fs::read(&book_path)?;
        let restarted = Store::at(dir.path().to_owned());
        let (changed, error) = restarted.set_finished(&ids, true, &|_| None);
        assert!(changed.is_empty() && error.is_none());
        preservation_evidence("finished-restart-unreplayed", &retained, &std::fs::read(book_path)?);
        assert!(
            !dir.path().join("stats/books.json").exists(),
            "known unresolved replay gap; no event details may be invented"
        );
        Ok(())
    }

    #[test]
    fn malformed_record_identity_cannot_escape_namespace() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().join("data"));
        std::fs::create_dir_all(store.root().join("books"))?;
        let victim = store.root().join("other.json");
        std::fs::write(&victim, b"{}")?;
        for id in
            ["", ".", "..", "../other", "nested/other", r"..\other", dir.path().join("data/other").to_str().unwrap()]
        {
            assert!(store.book_checked(id).is_err());
            assert!(store.save_book(id, &BookState::default()).is_err());
            assert!(store.remove_book(id).is_err());
            assert!(store.set_finished(&[id.to_owned()], true, &|_| None).1.is_some());
        }
        preservation_evidence("r04-invalid-record-id", b"{}", &std::fs::read(victim)?);
        Ok(())
    }
    #[test]
    fn version_marked_book_state_is_not_an_unversioned_edit_authority() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_owned());
        let path = dir.path().join("books/book.json");
        std::fs::create_dir_all(path.parent().unwrap())?;
        let bytes = br#"{"version":99,"position":"retained","future_position":{"anchor":7}}"#;
        std::fs::write(&path, bytes)?;
        assert!(store.book_state_to_edit("book").is_err());
        assert!(store.book_checked("book").is_err());
        let (changed, error) = store.set_finished(&["book".into()], true, &|_| None);
        assert!(changed.is_empty() && error.is_some());
        preservation_evidence("newer-book-state", bytes, &std::fs::read(&path)?);
        Ok(())
    }

    #[test]
    fn removal_retry_requires_directory_ack_even_when_record_is_already_absent() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_owned());
        store.save_book("book", &BookState::default())?;
        let path = dir.path().join("books/book.json");
        let since = store.book_saves();
        inject_atomic_fault(path.clone(), AtomicFault::DirectorySync);
        assert!(store.remove_book("book").is_err());
        assert!(!path.exists());
        assert!(store.book_removed_since("book", since));
        inject_atomic_fault(path, AtomicFault::DirectorySync);
        assert!(store.remove_book("book").is_err(), "absence is not a durability acknowledgement");
        store.remove_book("book")?;
        Ok(())
    }

    #[test]
    fn koreader_seen_and_pdf_view_round_trip_and_are_left_out_when_unset() -> Result<()> {
        let plain = serde_json::to_string(&BookState::default())?;
        assert!(!plain.contains("koreader") && !plain.contains("pdf"), "{plain}");
        // Files written before PDFs load without a view.
        let old: BookState = serde_json::from_str(r#"{"position":"/body/p[1]","page":3}"#)?;
        assert_eq!((old.page, old.pdf), (3, None));
        let view = crate::document::pdf::PdfView { contrast: 2, ..Default::default() };
        let state = BookState { pdf: Some(view.clone()), ..Default::default() };
        let restored: BookState = serde_json::from_str(&serde_json::to_string(&state)?)?;
        assert_eq!(restored.pdf, Some(view));
        let seen = crate::koreader::Seen { modified: 1763800000, position: Position("/body/p[3]".into()) };
        let state = BookState { koreader_seen: Some(seen.clone()), ..Default::default() };
        let restored: BookState = serde_json::from_str(&serde_json::to_string(&state)?)?;
        assert_eq!(restored.koreader_seen, Some(seen));
        Ok(())
    }
    #[test]
    fn old_book_state_reads_as_raw_progress_and_writes_nothing_new() -> Result<()> {
        let old: BookState = serde_json::from_str(r#"{"position":"/body/p[1]","page":3,"progress":4200}"#)?;
        assert_eq!((old.hide_notes, old.raw_progress, old.raw_progress()), (None, None, 4200));
        assert!(old.hidden_sections.is_empty());
        let json = serde_json::to_string(&old)?;
        assert!(
            !json.contains("hide_notes") && !json.contains("raw_progress") && !json.contains("hidden_sections"),
            "{json}"
        );

        // Equal raw_progress is omitted; differing raw_progress is saved and read back.
        let mut state = old;
        state.presented(
            &position::Presented {
                position: Position("/body/p[2]".into()),
                page: 4,
                progress: 4200,
                raw_progress: Some(4200),
                hidden_sections: None,
                speed: None,
                at: 10,
            },
            false,
        );
        assert_eq!(state.raw_progress, None);
        assert!(!serde_json::to_string(&state)?.contains("raw_progress"));

        state.presented(
            &position::Presented {
                position: Position("/body/p[2]".into()),
                page: 4,
                progress: 5000,
                raw_progress: Some(4000),
                hidden_sections: None,
                speed: None,
                at: 11,
            },
            false,
        );
        state.hide_notes = Some(true);
        state.hidden_sections = vec![HiddenSection { position: "/body/DocFragment[9]".into(), level: 2 }];
        let round_trip: BookState = serde_json::from_str(&serde_json::to_string(&state)?)?;
        assert_eq!((round_trip.progress, round_trip.raw_progress, round_trip.raw_progress()), (5000, Some(4000), 4000));
        assert_eq!((round_trip.hide_notes, round_trip.hidden_sections), (Some(true), state.hidden_sections));

        // A bad list or item reads as nothing rather than failing the file.
        let mixed: BookState = serde_json::from_str(
            r#"{"page":3,"hidden_sections":["/body/p[1]",{"position":"/body/p[2]","level":1},{"level":"x"}]}"#,
        )?;
        assert_eq!(
            (mixed.page, mixed.hidden_sections),
            (3, vec![HiddenSection { position: "/body/p[2]".into(), level: 1 }])
        );
        let bad: BookState = serde_json::from_str(r#"{"page":3,"hidden_sections":"/body/p[1]"}"#)?;
        assert_eq!((bad.page, bad.hidden_sections), (3, vec![]));
        Ok(())
    }
    #[test]
    fn adding_folders_skips_covered_ones_and_absorbs_subfolders() {
        let folders = vec![PathBuf::from("/mnt/us/documents"), PathBuf::from("/mnt/us/books/Tolkien")];
        assert_eq!(with_folder(&folders, Path::new("/mnt/us/documents")), None);
        assert_eq!(with_folder(&folders, Path::new("/mnt/us/documents/Fiction")), None);
        assert_eq!(
            with_folder(&folders, Path::new("/mnt/us/books")),
            Some(vec![PathBuf::from("/mnt/us/documents"), PathBuf::from("/mnt/us/books")])
        );
        // A shared prefix that isn't a parent folder is a different folder.
        assert_eq!(with_folder(&folders, Path::new("/mnt/us/doc")).map(|f| f.len()), Some(3));
        // Narrowing swaps the folder holding it, and only a strict parent.
        assert_eq!(
            narrowed_to(&folders, Path::new("/mnt/us/documents/Fiction")),
            Some(vec![PathBuf::from("/mnt/us/documents/Fiction"), PathBuf::from("/mnt/us/books/Tolkien")])
        );
        assert_eq!(narrowed_to(&folders, Path::new("/mnt/us/documents")), None);
        assert_eq!(narrowed_to(&folders, Path::new("/mnt/us/books")), None);
    }
    #[test]
    fn freezing_stops_every_save_in_that_data_folder_only() -> Result<()> {
        let frozen = tempfile::tempdir()?;
        let other = tempfile::tempdir()?;
        let store = Store::at(frozen.path().to_path_buf());
        let elsewhere = Store::at(other.path().to_path_buf());
        store.save_book("kept", &BookState::default())?;
        assert!(!store.live_data_edited());
        store.clone().note_live_data_edit();
        assert!(store.live_data_edited(), "clones share it");
        store.clone().freeze();
        store.save_settings(&Settings::default())?;
        store.save_library(&LibraryIndex::default())?;
        store.save_navigation(&Navigation::default())?;
        store.save_book("new", &BookState::default())?;
        let (written, err) = store
            .save_books(&[("b1".into(), BookState::default()), ("b2".into(), BookState::default())], &mut |_, _| {});
        assert_eq!((written, err.is_none()), (2, true));
        store.remove_book("kept")?;
        store.save_dictionary_folders(&[])?;
        for name in [
            "settings.json",
            "library.json",
            "library-navigation.json",
            "books/new.json",
            "books/b1.json",
            "books/b2.json",
            "dictionary-folders.json",
        ] {
            assert!(!frozen.path().join(name).exists(), "{name} was written");
        }
        assert!(frozen.path().join("books/kept.json").exists(), "nor removed");
        elsewhere.save_settings(&Settings::default())?;
        assert!(other.path().join("settings.json").exists(), "another data folder still saves");
        assert!(!elsewhere.live_data_edited());
        Ok(())
    }
    #[test]
    fn edits_preserve_invalid_records_and_stop_at_unreadable_ones() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        std::fs::create_dir_all(dir.path().join("books"))?;
        assert!(store.book_to_edit("missing")?.position.0.is_empty());
        std::fs::write(dir.path().join("books/bad.json"), "{not json")?;
        assert!(store.book_to_edit("bad").is_err());
        assert_eq!(std::fs::read(dir.path().join("books/bad.json"))?, b"{not json");
        assert!(!dir.path().join("books/bad.json.bad").exists());
        // Not a passing failure to read as a new book, and overwrite.
        std::fs::create_dir(dir.path().join("books/locked.json"))?;
        assert!(store.book_to_edit("locked").is_err());
        // Settings too: an unreadable file shows the defaults and isn't
        // overwritten by them; an invalid one stays in place.
        std::fs::create_dir(dir.path().join("settings.json"))?;
        assert_eq!(store.settings().page_flash, Settings::default().page_flash);
        assert!(store.update_settings(|s| s.page_flash = 3).is_err());
        assert!(dir.path().join("settings.json").is_dir());
        std::fs::remove_dir(dir.path().join("settings.json"))?;
        std::fs::write(dir.path().join("settings.json"), "[1]")?;
        assert!(store.update_settings(|s| s.page_flash = 3).is_err());
        assert_eq!(std::fs::read(dir.path().join("settings.json"))?, b"[1]");
        assert!(!dir.path().join("settings.json.bad").exists());
        assert_eq!(store.settings().page_flash, Settings::default().page_flash);
        Ok(())
    }
    #[test]
    fn redirected_records_and_batch_temps_never_touch_foreign_data() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let foreign = dir.path().join("verso");
        std::fs::create_dir(&foreign)?;
        let record = foreign.join("record.json");
        std::fs::write(&record, b"authoritative")?;
        let data = dir.path().join("verso-redesign/data");
        std::fs::create_dir_all(&data)?;
        std::os::unix::fs::symlink(&foreign, data.join("books"))?;
        let store = Store::at(data.clone());
        assert!(store.save_book("record", &BookState::default()).is_err());
        std::os::unix::fs::symlink(&record, data.join("settings.json.tmp"))?;
        assert!(store.update_settings(|s| s.page_flash = 4).is_err());
        let files = vec![("first.json".into(), b"{}".to_vec()), ("settings.json".into(), b"{}".to_vec())];
        assert!(atomic_batch(&data, &files).1.is_some());
        assert!(!data.join("first.json").exists());
        // Invalid edit reads must leave source and recovery copies untouched.
        let invalid = data.join("broken.json");
        std::fs::write(&invalid, b"invalid")?;
        std::os::unix::fs::symlink(&record, data.join("broken.json.bad"))?;
        assert!(read_to_edit::<serde_json::Value>(&invalid).is_err());
        assert_eq!(std::fs::read(&invalid)?, b"invalid");
        assert!(read_to_edit::<serde_json::Value>(&record).is_err());
        assert_eq!(std::fs::read(record)?, b"authoritative");
        Ok(())
    }
    #[test]
    fn formatting_legacy_migration_memory_unknown_fields_and_failed_save() -> Result<()> {
        use crate::document::{Alignment, ParagraphChoices, Paragraphs};
        for alignment in ["book", "left", "justify"] {
            for (paragraphs, both) in [("book", false), ("indented", false), ("spaced", false), ("spaced", true)] {
                let dir = tempfile::tempdir()?;
                let path = dir.path().join("settings.json");
                let raw = serde_json::json!({"future":42,"typography":{
                    "font":"Literata", "size_pt":11.5,"weight":425,"line_spacing":137,
                    "alignment":alignment,"paragraphs":paragraphs,"spaced_indent":both,
                    "book_styles":false,"book_margins":false,"future":{"keep":true}
                },"page_layout":{"margins":{"sides":9,"top":7,"bottom":6}}});
                std::fs::write(&path, serde_json::to_vec(&raw)?)?;
                let store = Store::at(dir.path().to_path_buf());
                let initial = store.settings();
                let a = if alignment == "left" { Alignment::Left } else { Alignment::Justify };
                let choices =
                    ParagraphChoices { indent: paragraphs != "spaced" || both, spaced: paragraphs == "spaced" };
                assert_eq!(initial.typography.custom_alignment(), a);
                assert_eq!(initial.typography.custom_paragraphs(), choices);
                assert_eq!(initial.typography.paragraphs == Paragraphs::Book, paragraphs == "book");
                // An unrelated edit must not eagerly rewrite a migrated typography.
                store.update_settings(|s| s.page_flash = 3)?;
                let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
                assert_eq!(saved["typography"], raw["typography"]);
                store.update_settings(|s| {
                    s.typography.use_book_alignment(true);
                    s.typography.use_book_paragraphs(true);
                })?;
                let restart = Store::at(dir.path().to_path_buf());
                restart.update_settings(|s| {
                    s.typography.use_book_alignment(false);
                    s.typography.use_book_paragraphs(false);
                })?;
                let restored = restart.settings();
                assert_eq!(restored.typography.alignment, a);
                assert_eq!(restored.typography.custom_paragraphs(), choices);
                assert_eq!(restored.typography.size_pt, 11.5);
                assert_eq!(restored.typography.weight, 425);
                assert_eq!(restored.typography.line_spacing, 137);
                assert_eq!(restored.page_layout, initial.page_layout);
                let neither = ParagraphChoices { indent: false, spaced: false };
                restart.update_settings(|s| s.typography.set_custom_paragraphs(neither))?;
                restart.update_settings(|s| s.typography.use_book_paragraphs(true))?;
                // Reject an atomic save without changing raw authoritative data.
                let before = std::fs::read(&path)?;
                std::fs::create_dir(path.with_extension("json.tmp"))?;
                assert!(restart.update_settings(|s| s.typography.use_book_paragraphs(false)).is_err());
                assert_eq!(std::fs::read(&path)?, before);
                std::fs::remove_dir(path.with_extension("json.tmp"))?;
                restart.update_settings(|s| s.typography.use_book_paragraphs(false))?;
                let final_store = Store::at(dir.path().to_path_buf());
                assert_eq!(final_store.settings().typography.custom_paragraphs(), neither);
                assert_eq!(final_store.settings().typography.paragraph_mode(), 4);
                let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
                assert_eq!(saved["typography"]["future"], raw["typography"]["future"]);
                assert_eq!(saved["future"], 42);
                assert!(!saved["typography"]["book_styles"].as_bool().unwrap());
                assert!(!saved["typography"]["book_margins"].as_bool().unwrap());
            }
        }
        let fresh = Typography::default();
        assert_eq!(fresh.custom_alignment(), Alignment::Justify);
        assert_eq!(fresh.custom_paragraphs(), ParagraphChoices { indent: true, spaced: false });
        assert_eq!(fresh.paragraphs, Paragraphs::Book);
        assert_eq!(fresh.alignment, Alignment::Book);
        assert_eq!((fresh.size_pt, fresh.line_spacing, fresh.word_spacing), (10.0, 120, 100));
        assert!(fresh.hyphenate && fresh.book_styles && fresh.book_margins);
        Ok(())
    }
    #[test]
    fn pagination_swipe_defaults_round_trips_preserves_raw_and_rolls_back_on_failure() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        assert_eq!(store.settings().pagination_swipe, PaginationSwipe::Both);
        let path = dir.path().join("settings.json");
        std::fs::write(&path, br#"{"future":42,"pagination_swipe":"future_mode"}"#)?;
        store.update_settings(|s| s.page_flash = 3)?;
        let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        assert_eq!(raw["pagination_swipe"], "future_mode");
        for mode in [PaginationSwipe::Horizontal, PaginationSwipe::Vertical, PaginationSwipe::Both] {
            store.update_settings(|s| s.pagination_swipe = mode)?;
            assert_eq!(Store::at(dir.path().to_path_buf()).settings().pagination_swipe, mode);
        }
        let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        assert_eq!(raw["future"], 42);
        std::fs::remove_file(&path)?;
        std::fs::create_dir(&path)?;
        let saves = store.settings_saves();
        assert!(store.update_settings(|s| s.pagination_swipe = PaginationSwipe::Vertical).is_err());
        assert_eq!(store.settings_saves(), saves);
        assert_eq!(store.settings().pagination_swipe, PaginationSwipe::Both);
        Ok(())
    }

    #[test]
    fn reading_preferences_missing_fields_keep_native_defaults() -> Result<()> {
        use crate::annotations::{Color, Mark, Style};
        use crate::document::TextShaping;
        use crate::page_layout::PageNumbers;
        for raw in [None, Some("{}"), Some(r#"{"unrelated":"retained"}"#)] {
            let dir = tempfile::tempdir()?;
            if let Some(raw) = raw {
                std::fs::write(dir.path().join("settings.json"), raw)?;
            }
            let store = Store::at(dir.path().to_path_buf());
            let s = store.settings();
            assert_eq!(s.tap_zones, TapZones::Standard);
            assert!(s.bookmark_corner && s.rtl_page_turns && s.koreader_progress && s.hanging_punctuation);
            assert!(!s.swap_page_buttons);
            assert_eq!(s.page_numbers(), PageNumbers::Screen);
            assert_eq!(s.text_shaping, TextShaping::Light);
            assert_eq!(s.highlight, Mark { style: Style::Highlight, color: Color::Yellow });
            assert!(!s.progress_sync.on);
            // Reading defaults must not be materialized by merely opening Settings.
            assert_eq!(store.settings_saves(), 0);
            assert_eq!(std::fs::read_to_string(dir.path().join("settings.json")).ok().as_deref(), raw);
        }
        Ok(())
    }

    #[test]
    fn reading_preference_edits_round_trip_without_rewriting_legacy_or_unknown_values() -> Result<()> {
        use crate::annotations::{Color, Style};
        use crate::document::TextShaping;
        use crate::page_layout::PageNumbers;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.json");
        let raw = serde_json::json!({
            "tap_zones":"future_layout", "pagination_swipe":"future_axis",
            "folder_preview":"stack", "home_reading_stats":true, "home_progress_mode":17,
            "drawer_tiles":["wifi","future_tile","settings"], "keyboard_layouts":["en","future_layout"],
            "page_layout":{"bottom":{"on":true,"slots":["chapter_title","book_page","percent"]},"future":19},
            "typography":{"size_pt":11.5,"future":{"retained":true}},
            "progress_sync":{"on":false,"future":{"retained":true}},
            "highlight":{"style":"highlight","color":"blue","future":{"retained":true}},
            "future":{"retained":true}
        });
        std::fs::write(&path, serde_json::to_vec(&raw)?)?;
        let mut store = Store::at(dir.path().to_path_buf());
        assert_eq!(store.settings().tap_zones, TapZones::Standard);
        assert_eq!(store.settings().page_numbers(), PageNumbers::Book);
        type Edit = (&'static str, fn(&mut Settings), serde_json::Value);
        let edits: Vec<Edit> = vec![
            ("bookmark_corner", |s| s.bookmark_corner = false, false.into()),
            ("swap_page_buttons", |s| s.swap_page_buttons = true, true.into()),
            ("koreader_progress", |s| s.koreader_progress = false, false.into()),
            ("hanging_punctuation", |s| s.hanging_punctuation = false, false.into()),
            ("text_shaping", |s| s.text_shaping = TextShaping::Full, "full".into()),
            ("text_shaping", |s| s.text_shaping = TextShaping::FreeType, "freetype".into()),
            ("text_shaping", |s| s.text_shaping = TextShaping::Light, "light".into()),
            ("highlight", |s| s.highlight.style = Style::Underline, "underline".into()),
            ("highlight", |s| s.highlight.style = Style::Strikethrough, "strikethrough".into()),
            ("highlight", |s| s.highlight.style = Style::Highlight, "highlight".into()),
            ("page_numbers", |s| s.page_numbers = Some(PageNumbers::Screen), "screen".into()),
            ("page_numbers", |s| s.page_numbers = Some(PageNumbers::Book), "book".into()),
            ("tap_zones", |s| s.tap_zones = TapZones::Mirrored, "mirrored".into()),
            ("tap_zones", |s| s.tap_zones = TapZones::Halves, "halves".into()),
            ("tap_zones", |s| s.tap_zones = TapZones::Standard, "standard".into()),
        ];
        for (field, edit, expected) in edits {
            store.update_settings(edit)?;
            let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
            let actual = if field == "highlight" { &saved[field]["style"] } else { &saved[field] };
            assert_eq!(actual, &expected, "{field} must reach the authoritative record");
            for key in [
                "pagination_swipe",
                "folder_preview",
                "home_reading_stats",
                "home_progress_mode",
                "drawer_tiles",
                "keyboard_layouts",
                "page_layout",
                "typography",
                "progress_sync",
                "future",
            ] {
                assert_eq!(saved[key], raw[key], "unrelated {key} must retain its raw value");
            }
            assert_eq!(saved["highlight"]["color"], raw["highlight"]["color"]);
            assert_eq!(saved["highlight"]["future"], raw["highlight"]["future"]);
            if field == "bookmark_corner" {
                assert_eq!(saved["tap_zones"], "future_layout");
                assert!(saved.get("page_numbers").is_none(), "an unrelated save must not materialize R04 migration");
            }
            let restart = Store::at(dir.path().to_path_buf());
            assert_eq!(serde_json::to_value(restart.settings())?, serde_json::to_value(store.settings())?);
            assert_eq!(restart.settings().highlight.color, Color::Blue);
            assert!(!restart.settings().progress_sync.on);
            store = restart;
        }
        Ok(())
    }

    #[test]
    fn reading_preferences_failed_write_keeps_published_state_and_retries_durably() -> Result<()> {
        use crate::annotations::{Color, Style};
        use crate::document::TextShaping;
        use crate::page_layout::PageNumbers;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.json");
        std::fs::write(&path, br#"{"highlight":{"color":"pink"},"future":{"retained":true}}"#)?;
        let store = Store::at(dir.path().to_path_buf());
        let clone = store.clone();
        let before = serde_json::to_value(store.settings())?;
        let bytes = std::fs::read(&path)?;
        let saves = store.settings_saves();
        let edit = |s: &mut Settings| {
            s.tap_zones = TapZones::Mirrored;
            s.bookmark_corner = false;
            s.swap_page_buttons = true;
            s.koreader_progress = false;
            s.page_numbers = Some(PageNumbers::Book);
            s.text_shaping = TextShaping::Full;
            s.hanging_punctuation = false;
            s.highlight.style = Style::Strikethrough;
        };
        std::fs::create_dir(path.with_extension("json.tmp"))?;
        assert!(store.update_settings(edit).is_err());
        assert_eq!(store.settings_saves(), saves);
        assert_eq!(std::fs::read(&path)?, bytes);
        assert_eq!(serde_json::to_value(clone.settings())?, before);
        assert_eq!(serde_json::to_value(Store::at(dir.path().to_path_buf()).settings())?, before);
        std::fs::remove_dir(path.with_extension("json.tmp"))?;
        store.update_settings(edit)?;
        assert_eq!(store.settings_saves(), saves + 1);
        let restored = Store::at(dir.path().to_path_buf()).settings();
        assert_eq!(serde_json::to_value(&restored)?, serde_json::to_value(clone.settings())?);
        assert_eq!(restored.tap_zones, TapZones::Mirrored);
        assert_eq!(restored.page_numbers(), PageNumbers::Book);
        assert_eq!(restored.text_shaping, TextShaping::Full);
        assert!(!restored.bookmark_corner);
        assert!(restored.swap_page_buttons);
        assert!(!restored.koreader_progress && !restored.hanging_punctuation && !restored.progress_sync.on);
        assert_eq!(restored.highlight.style, Style::Strikethrough);
        assert_eq!(restored.highlight.color, Color::Pink);
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        assert_eq!(saved["future"], serde_json::json!({"retained":true}));
        Ok(())
    }

    #[test]
    fn copied_preferences_keep_unknown_and_untouched_raw_values() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let raw = serde_json::json!({
            "hostname": "legacy host!", "keyboard_layouts": ["en", "future"],
            "future": {"secret": "synthetic"}, "typography": {"font_size": 77, "future": 42}
        });
        std::fs::write(dir.path().join("settings.json"), serde_json::to_vec(&raw)?)?;
        store.update_settings(|s| s.page_flash = 3)?;
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.path().join("settings.json"))?)?;
        for key in ["hostname", "keyboard_layouts", "future", "typography"] {
            assert_eq!(saved[key], raw[key], "{key}");
        }
        assert_eq!(saved["page_flash"], 3);
        std::fs::create_dir_all(dir.path().join("books"))?;
        std::fs::write(dir.path().join("books/copy.json"), br#"{"page":2,"future":{"keep":true}}"#)?;
        let mut book = store.book_to_edit("copy")?;
        book.page = 3;
        store.save_book("copy", &book)?;
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.path().join("books/copy.json"))?)?;
        assert_eq!(saved["future"], serde_json::json!({"keep":true}));
        Ok(())
    }
    #[test]
    fn settings_are_cached_across_clones_and_updated_on_save() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let clone = store.clone();
        std::fs::write(dir.path().join("settings.json"), r#"{"page_flash":12,"hostname":"bad host!"}"#)?;
        let initial = store.settings();
        assert_eq!(initial.page_flash, 12);
        assert_eq!(initial.hostname, verso_mdns::DEFAULT_LABEL);
        // External edits on disk are not re-read once cached.
        std::fs::write(dir.path().join("settings.json"), r#"{"page_flash":3}"#)?;
        assert_eq!(clone.settings().page_flash, 12);
        // Saving updates the cache across clones and normalizes the hostname.
        let updated = Settings { page_flash: 4, hostname: "still bad!".into(), ..initial };
        store.save_settings(&updated)?;
        let read_back = clone.settings();
        assert_eq!(read_back.page_flash, 4);
        assert_eq!(read_back.hostname, verso_mdns::DEFAULT_LABEL);
        // A failed save leaves the cached settings untouched.
        std::fs::remove_file(dir.path().join("settings.json"))?;
        std::fs::create_dir_all(dir.path().join("settings.json"))?;
        let bad = Settings { page_flash: 99, ..read_back };
        assert!(store.save_settings(&bad).is_err());
        assert_eq!(clone.settings().page_flash, 4);
        Ok(())
    }
    #[test]
    fn saving_settings_is_noticed_by_clones() -> Result<()> {
        let root = std::env::temp_dir().join(format!("verso-store-saves-{}", std::process::id()));
        let store = Store::at(root.clone());
        let other = store.clone();
        let before = other.settings_saves();
        store.save_library_folders(vec!["/books".into()])?;
        assert_ne!(other.settings_saves(), before);
        assert_eq!(other.settings().library_folders, Some(vec![PathBuf::from("/books")]));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn concurrent_update_settings_never_corrupts_or_loses_fields() -> Result<()> {
        use crate::library::sort::Sort;
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let rounds = 20usize;
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
        let key = "12345678-1234-1234-1234-1234567890ab:fx";

        let s1 = store.clone();
        let b1 = barrier.clone();
        let t1 = std::thread::spawn(move || {
            b1.wait();
            (0..rounds)
                .map(|i| {
                    let sort = if i + 1 == rounds { Sort::Series } else { Sort::ALL[i % Sort::ALL.len()] };
                    s1.update_settings(|s| s.library_sort = sort).unwrap()
                })
                .collect::<Vec<_>>()
        });
        let s2 = store.clone();
        let b2 = barrier.clone();
        let t2 = std::thread::spawn(move || {
            b2.wait();
            (0..rounds).map(|_| s2.update_settings(|s| s.page_flash += 1).unwrap()).collect::<Vec<_>>()
        });
        let s3 = store.clone();
        let b3 = barrier.clone();
        let t3 = std::thread::spawn(move || {
            b3.wait();
            (0..rounds)
                .map(|i| {
                    let provider = if i + 1 == rounds { TranslateProvider::DeepL } else { TranslateProvider::Google };
                    s3.update_settings(|s| {
                        s.translate_provider = provider;
                        s.deepl_api_key = Some(key.to_owned());
                    })
                    .unwrap()
                })
                .collect::<Vec<_>>()
        });

        let mut pairs = Vec::new();
        for t in [t1, t2, t3] {
            pairs.extend(t.join().unwrap());
        }
        assert_eq!(pairs.len(), rounds * 3);
        let mut befores: Vec<u64> = pairs
            .iter()
            .map(|&(before, after)| {
                assert_eq!(after, before + 1);
                before
            })
            .collect();
        befores.sort_unstable();
        assert_eq!(befores, (0..(rounds * 3) as u64).collect::<Vec<_>>());
        assert_eq!(store.settings_saves(), (rounds * 3) as u64);

        // Both cached and freshly read settings on disk preserve every thread's edits.
        for settings in [store.settings(), Store::at(dir.path().to_path_buf()).settings()] {
            assert_eq!(settings.library_sort, Sort::Series);
            assert_eq!(settings.page_flash, DEFAULT_PAGE_FLASH + rounds as u32);
            assert_eq!(settings.translate_provider, TranslateProvider::DeepL);
            assert_eq!(settings.deepl_api_key.as_deref(), Some(key));
        }
        Ok(())
    }
    #[test]
    fn folder_lists_preserve_spaces_and_override_legacy_settings() {
        let mut settings = Settings { library_folder: Some("/old".into()), ..Default::default() };
        assert_eq!(folder_paths(settings.clone(), None), vec![PathBuf::from("/old")]);
        settings.library_folders =
            Some(vec!["/mnt/us/documents".into(), "/mnt/us/My Library".into(), "/mnt/us/My Library".into()]);
        assert_eq!(
            folder_paths(settings.clone(), None),
            vec![PathBuf::from("/mnt/us/documents"), PathBuf::from("/mnt/us/My Library")]
        );
        assert_eq!(
            folder_paths(settings, Some("/override one:/override two".into())),
            vec![PathBuf::from("/override one"), PathBuf::from("/override two")]
        );
    }
    #[test]
    fn records_survive_interrupted_writes_removed_folders_and_moves() -> Result<()> {
        let root = std::env::temp_dir().join(format!("verso-store-{}", std::process::id()));
        std::fs::create_dir_all(&root)?;
        let store = Store::at(root.join("data"));
        let s = BookState {
            position: Position("/body/p[5]/text().23".into()),
            page: 6,
            progress: 3210,
            last_opened: 42,
            ..BookState::default()
        };
        store.save_book("abc", &s)?;
        // Saves remember the folder; one removed since is made again.
        std::fs::remove_dir_all(store.book_path("abc").parent().unwrap())?;
        store.save_book("abc", &s)?;
        std::fs::write(store.book_path("abc").with_extension("json.tmp"), b"{broken")?;
        assert_eq!(store.book("abc").position, s.position);
        assert_eq!(store.book("absent").progress, 0);
        store.save_settings(&Settings::default())?;
        assert_eq!(store.settings().typography, Typography::default());
        let a = root.join("a.epub");
        std::fs::write(&a, b"book")?;
        let id = book_id(&a)?;
        std::fs::create_dir_all(root.join("moved"))?;
        let b = root.join("moved/a.epub");
        std::fs::rename(&a, &b)?;
        assert_eq!(id, book_id(&b)?);
        std::fs::write(&b, b"different edition")?;
        assert_ne!(id, book_id(&b)?);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn save_books_batches_cleans_up_tmp_files_and_uses_single_file_path_for_one() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let books_dir = dir.path().join("books");
        let tmp_files = || -> Vec<String> {
            std::fs::read_dir(&books_dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|name| name.ends_with(".tmp"))
                .collect()
        };
        let state = |pos: &str| BookState { position: Position(pos.into()), ..Default::default() };

        // Empty batch does nothing.
        let before_syncs = batch_sync_count();
        assert_eq!(store.save_books(&[], &mut |_, _| {}).0, 0);
        assert_eq!((batch_sync_count(), store.book_saves(), store.bulk_saves()), (before_syncs, 0, 0));

        // Single-file batch uses f.sync_all() rather than sync_batch_data().
        let (written, err) = store.save_books(&[("solo".into(), state("/solo"))], &mut |_, _| {});
        assert_eq!((written, err.is_none()), (1, true));
        assert_eq!(batch_sync_count(), before_syncs, "single file must not trigger a batch sync");
        assert_eq!(store.book("solo").position.0, "/solo");
        assert!(tmp_files().is_empty());

        // Multi-file batch uses one batch sync and recovers if the cached folder was removed.
        std::fs::remove_dir_all(&books_dir)?;
        let reading_before = store.reading_revision();
        let (written, err) = store.save_books(
            &[("a".into(), state("/a")), ("b".into(), state("/b")), ("c".into(), state("/c"))],
            &mut |written, _| {
                if written > 0 {
                    assert!(!store.reading_revision().is_multiple_of(2), "partial bulk state must be unverified");
                }
            },
        );
        assert!(store.reading_revision() > reading_before && store.reading_revision().is_multiple_of(2));
        assert_eq!((written, err.is_none()), (3, true));
        assert_eq!(batch_sync_count(), before_syncs + 1);
        assert_eq!((store.book("a").position.0.as_str(), store.book("c").position.0.as_str()), ("/a", "/c"));
        assert!(tmp_files().is_empty());

        // Phase 1 (.tmp create) failure writes nothing and cleans up earlier .tmp files.
        let blocked_tmp = books_dir.join("p1.json.tmp");
        std::fs::create_dir(&blocked_tmp)?;
        let (written, err) = store.save_books(
            &[("p0".into(), state("/p0")), ("p1".into(), state("/p1")), ("p2".into(), state("/p2"))],
            &mut |_, _| {},
        );
        assert_eq!(written, 0);
        assert!(err.unwrap().to_string().contains("p1"));
        assert!(store.book("p0").position.0.is_empty());
        assert!(!books_dir.join("p0.json.tmp").exists(), "staged .tmp removed");
        std::fs::remove_dir(&blocked_tmp)?;

        // Phase 3 (mid-batch rename) failure stops at first error and removes all unrenamed .tmp files.
        let blocked_dst = books_dir.join("m1.json");
        let (written, err) = store.save_books(
            &[("m0".into(), state("/m0")), ("m1".into(), state("/m1")), ("m2".into(), state("/m2"))],
            &mut |written, _| {
                if written == 1 {
                    // Inject after checked preflight, at the actual rename boundary.
                    std::fs::create_dir_all(blocked_dst.join("in-the-way")).unwrap();
                }
            },
        );
        assert_eq!(written, 1);
        assert!(err.unwrap().to_string().contains("m1"));
        assert_eq!(store.book("m0").position.0, "/m0");
        assert!(store.book("m2").position.0.is_empty(), "stopped on first rename failure");
        assert!(tmp_files().is_empty(), "unrenamed .tmp files removed");
        std::fs::remove_dir_all(&blocked_dst)?;

        // Retrying the remaining entries succeeds.
        let (written, err) =
            store.save_books(&[("m1".into(), state("/m1")), ("m2".into(), state("/m2"))], &mut |_, _| {});
        assert_eq!((written, err.is_none()), (2, true));
        assert_eq!((store.book("m1").position.0.as_str(), store.book("m2").position.0.as_str()), ("/m1", "/m2"));
        assert!(tmp_files().is_empty());
        Ok(())
    }

    #[test]
    fn library_finished_batch_preserves_unreadable_authority_and_reports_partial_commit() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let original = BookState { position: crate::document::Position("kept-anchor".into()), ..Default::default() };
        store.save_book("valid", &original)?;
        let damaged = store.book_path("damaged");
        let bytes = b"{broken authoritative position";
        std::fs::write(&damaged, bytes)?;
        let (changed, error) = store.set_finished(&["valid".into(), "damaged".into(), "later".into()], true, &|_| None);
        assert!(error.is_some());
        assert_eq!(changed.len(), 1, "only acknowledged members enter the result");
        assert!(store.book("valid").finished);
        assert_eq!(store.book("valid").position, original.position);
        assert_eq!(std::fs::read(&damaged)?, bytes);
        assert!(!damaged.with_extension("json.bad").exists());
        assert!(!store.book_path("later").exists());
        let (changed, error) = store.set_finished(&["damaged".into()], false, &|_| None);
        assert!(changed.is_empty() && error.is_some());
        assert_eq!(std::fs::read(&damaged)?, bytes);
        Ok(())
    }

    #[test]
    fn unfinishing_skips_books_with_no_state() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        store.save_book("saved", &BookState { finished: true, ..Default::default() })?;
        let ids: Vec<String> = ["missing-1", "saved", "missing-2", "missing-3"].map(str::to_owned).into();
        let before = BOOK_EDIT_READS.with(std::cell::Cell::get);
        let (changed, err) = store.set_finished(&ids, false, &|_| None);
        assert!(err.is_none());
        assert_eq!(BOOK_EDIT_READS.with(std::cell::Cell::get) - before, 1, "only saved book read");
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].0, "saved");
        assert!(!changed[0].1.finished);
        Ok(())
    }
}
