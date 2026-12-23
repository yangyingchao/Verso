//! Settings keeps the existing PageId/app stack and Store preference owners.
//! Six editorial roots index actual page rows through one capability-filtered
//! Search registry. Reader-only and removed legacy editors are not indexed.
//! Reference pages use native measured whole-row/group layout and shared
//! Universal Pagination; later-slice detail owners retain their production paths.
//! PageState/SearchState preserve collection page and row focus across rotation.
//! App owns the invoking drawer session and required Reader save barrier.
mod about;
mod advanced;
mod dark_mode;
mod display;
mod display_index;
mod drawer;
mod help;
mod input_panel;
mod interface;
mod layout;
mod library;
mod library_management;
mod list;
mod lookup;
mod model;
mod page_layout;
pub(in crate::screens) mod pagination;
mod progress_import;
mod progress_sync;
mod reading;
pub(super) use reading::{ZONE_NAMES, zone_index};
mod report;
mod save_failure;
mod screen;
mod search;
pub(in crate::screens) mod shell;
mod sleep;
mod text;
mod text_files;
mod translate;
mod updates;
mod wifi;

use crate::geom::Rect;
use crate::gfx::Icon;
use crate::platform::Waker;
use crate::screens::{EventCx, Screen};
use crate::store::{Settings, Store};
use crate::ui::theme::Theme;

pub(crate) use display::{select_auto_rotate, select_orientation};
pub use drawer::DrawerResume;
use model::{Page, RowId, Section};
use screen::SettingsPage;
pub(crate) use wifi::select_automatic_wifi;

/// The six root categories and retained native child destinations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageId {
    Reading,
    Display,
    ScreenControls,
    Orientation,
    ProgressImport,
    Library,
    Lookup,
    Wifi,
    Updates,
    Help,
    Advanced,
    DarkMode,
    SleepScreen,
    Translate,
    LibraryFolders,
    Home,
    Covers,
    ProgressBars,
    TopDrawer,
    KeyboardLayouts,
    Text,
    PageLayout,
    Pages,
    TapZones,
    Highlights,
    TextFiles,
    Interface,
    InterfaceFont,
    ProgressSync,
    SyncServer,
    ProgressSyncOptions,
    About,
}

impl PageId {
    /// The list's rows, in order.
    pub const CATEGORIES: [PageId; 6] =
        [Self::Reading, Self::Library, Self::Display, Self::Lookup, Self::Wifi, Self::Help];

    /// The categories, then the deeper pages.
    pub const ALL: [PageId; 32] = [
        Self::Reading,
        Self::Display,
        Self::Library,
        Self::Lookup,
        Self::Wifi,
        Self::Updates,
        Self::Help,
        Self::Advanced,
        Self::ScreenControls,
        Self::Orientation,
        Self::ProgressImport,
        Self::DarkMode,
        Self::SleepScreen,
        Self::Translate,
        Self::LibraryFolders,
        Self::Home,
        Self::Covers,
        Self::ProgressBars,
        Self::TopDrawer,
        Self::KeyboardLayouts,
        Self::Text,
        Self::PageLayout,
        Self::Pages,
        Self::TapZones,
        Self::Highlights,
        Self::TextFiles,
        Self::Interface,
        Self::InterfaceFont,
        Self::ProgressSync,
        Self::SyncServer,
        Self::ProgressSyncOptions,
        Self::About,
    ];

    pub fn title(self) -> &'static str {
        match self {
            // A &'static str, so one arm per name rather than a format!.
            Self::About => match crate::platform::device_name() {
                "Kobo" => "About this Kobo",
                "Tolino" => "About this Tolino",
                _ => "About this Kindle",
            },
            Self::Reading => "Reading",
            Self::Display => "Display & interface",
            Self::ScreenControls => "Screen refresh",
            Self::Orientation => "Orientation",
            Self::ProgressImport => "Import KOReader reading progress",
            Self::Library => "Library & Home",
            Self::Lookup => "Dictionaries & translation",
            Self::Wifi => "Connections",
            Self::Updates => "Updates",
            Self::Help => "System & support",
            Self::Advanced => "Advanced",
            Self::DarkMode => "Dark mode",
            Self::SleepScreen => "Sleep screen",
            Self::Translate => "Translation",
            Self::LibraryFolders => "Library folders",
            Self::Home => "Home",
            Self::Covers => "Covers",
            Self::ProgressBars => "Progress bars",
            Self::TopDrawer => "Top Drawer",
            Self::KeyboardLayouts => "Keyboard layouts",
            Self::Text => "Text",
            Self::PageLayout => "Page layout",
            Self::Pages => "Page numbers",
            Self::TapZones => "Reading controls",
            Self::Highlights => "Highlight defaults",
            Self::TextFiles => "Text files",
            Self::Interface => "Interface",
            Self::InterfaceFont => "Interface font",
            Self::ProgressSync => "Progress sync",
            Self::SyncServer => "Server",
            Self::ProgressSyncOptions => "Sync options",
        }
    }

    /// The title in the top bar of a narrow screen, where the long ones
    /// don't fit beside the battery.
    fn short_title(self) -> &'static str {
        match self {
            Self::ProgressImport => "Import KOReader progress",
            Self::Lookup => "Dictionaries",
            Self::Updates => "Updates",
            Self::About => "About",
            other => other.title(),
        }
    }

    /// Its picture on the list (and in search results).
    pub fn icon(self) -> Icon {
        match self {
            Self::Reading => Icon::SettingsReading,
            Self::Pages | Self::TapZones => Icon::BookOpen,
            Self::Text | Self::InterfaceFont => Icon::TextSize,
            Self::PageLayout => Icon::Layout,
            Self::Orientation | Self::Display | Self::ScreenControls => Icon::SettingsMonitor,
            Self::Library => Icon::LibraryShelf,
            Self::LibraryFolders | Self::Covers | Self::ProgressBars | Self::TextFiles => Icon::Folder,
            Self::Home => Icon::Home,
            Self::Lookup => Icon::SettingsLanguages,
            Self::Wifi => Icon::SettingsConnections,
            Self::Updates => Icon::Refresh,
            Self::ProgressImport | Self::ProgressSync | Self::SyncServer | Self::ProgressSyncOptions => Icon::Sync,
            Self::Help => Icon::SettingsWrench,
            Self::Advanced => Icon::Settings,
            Self::DarkMode => Icon::Moon,
            Self::SleepScreen => Icon::Portrait,
            Self::Translate => Icon::Globe,
            Self::TopDrawer | Self::Interface | Self::KeyboardLayouts => Icon::Menu,
            Self::Highlights => Icon::Highlighter,
            Self::About => Icon::Info,
        }
    }

    /// The page with the link to this one; None for the list's categories.
    pub fn parent(self) -> Option<PageId> {
        match self {
            Self::ScreenControls
            | Self::Orientation
            | Self::SleepScreen
            | Self::Interface
            | Self::DarkMode
            | Self::TopDrawer
            | Self::InterfaceFont
            | Self::KeyboardLayouts => Some(Self::Display),
            Self::Updates => Some(Self::Help),
            Self::Translate => Some(Self::Lookup),
            Self::About => Some(Self::Help),
            Self::ProgressImport
            | Self::LibraryFolders
            | Self::Home
            | Self::Covers
            | Self::ProgressBars
            | Self::TextFiles => Some(Self::Library),
            Self::SyncServer | Self::ProgressSyncOptions => Some(Self::ProgressSync),
            Self::ProgressSync => Some(Self::Wifi),
            Self::Text | Self::PageLayout | Self::Pages | Self::TapZones | Self::Highlights => Some(Self::Reading),
            _ => None,
        }
    }

    /// The page and the pages above it, top first.
    fn path(self) -> Vec<PageId> {
        let mut path = vec![self];
        while let Some(parent) = path[0].parent() {
            path.insert(0, parent);
        }
        path
    }

    /// Words search finds the page by that its title doesn't use.
    fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::Orientation | Self::Display | Self::ScreenControls => &["screen", "rotate", "portrait", "landscape"],
            Self::Library | Self::LibraryFolders => &["books", "location"],
            Self::Lookup => &["lookup", "definitions"],
            Self::Wifi => &["wireless", "network"],
            Self::Updates => &["version", "upgrade"],
            Self::Help => &["support", "bug"],
            Self::DarkMode => &["night", "invert"],
            Self::SleepScreen => &["screensaver", "wallpaper"],
            Self::Translate => &["deepl", "google"],
            Self::TopDrawer => &["tiles", "widgets", "quick controls", "quick settings"],
            Self::Home => &["recent", "stats", "reading stats", "start reading"],
            Self::Covers => &["thumbnails", "badges", "stretch", "aspect ratio", "margins"],
            Self::ProgressBars => &["reading", "percent", "dots"],
            Self::KeyboardLayouts => &["typing", "language"],
            Self::Text => &[
                "font",
                "typeface",
                "size",
                "weight",
                "bold",
                "line spacing",
                "word spacing",
                "contrast",
                "alignment",
                "justify",
                "paragraphs",
                "indent",
                "hyphenation",
                "book styles",
                "css",
                "typography",
            ],
            Self::PageLayout => &[
                "margins",
                "bars",
                "top bar",
                "bottom bar",
                "header",
                "footer",
                "progress line",
                "chapter marks",
                "status bar",
            ],
            Self::Pages => &["page numbers", "book page", "publisher", "real pages", "numbering"],
            Self::TapZones => &[
                "touch",
                "turn pages",
                "left-handed",
                "halves",
                "bookmark",
                "rtl",
                "arabic",
                "hebrew",
                "right-to-left",
            ],
            Self::Highlights => &["underline", "strikethrough"],
            Self::TextFiles => &["txt", "plain text", "readme"],
            Self::ProgressImport => &["local", "koreader", "import", "reading progress"],
            Self::Interface => &["appearance"],
            Self::InterfaceFont => &["typeface", "ui", "menus", "inter"],
            Self::ProgressSync => &["sync", "bookorbit", "koreader", "server", "kosync", "position"],
            Self::SyncServer => &["sync", "bookorbit", "koreader", "kosync", "address", "login", "password"],
            Self::ProgressSyncOptions => &["sync", "open", "wake", "interval", "wi-fi", "battery"],
            Self::About => &[
                "device", "system", "model", "memory", "ram", "storage", "cpu", "firmware", "uptime", "monitor",
                "version",
            ],
            Self::Reading | Self::Advanced => &[],
        }
    }

    /// Its name for `--screen settings/<name>` in the simulator.
    fn slug(self) -> &'static str {
        match self {
            Self::Reading => "reading",
            Self::Display => "display",
            Self::ScreenControls => "screen-controls",
            Self::Orientation => "orientation",
            Self::ProgressImport => "progress-import",
            Self::Library => "library",
            Self::Lookup => "dictionaries",
            Self::Wifi => "wifi",
            Self::Updates => "updates",
            Self::Help => "help",
            Self::Advanced => "advanced",
            Self::DarkMode => "dark-mode",
            Self::SleepScreen => "sleep-screen",
            Self::Translate => "translate",
            Self::LibraryFolders => "library-folders",
            Self::Home => "home",
            Self::Covers => "covers",
            Self::ProgressBars => "progress-bars",
            Self::TopDrawer => "top-drawer",
            Self::KeyboardLayouts => "keyboard-layouts",
            Self::Text => "text",
            Self::PageLayout => "page-layout",
            Self::Pages => "page-numbers",
            Self::TapZones => "tap-zones",
            Self::Highlights => "highlights",
            Self::TextFiles => "text-files",
            Self::Interface => "interface",
            Self::InterfaceFont => "interface-font",
            Self::ProgressSync => "progress-sync",
            Self::SyncServer => "sync-server",
            Self::ProgressSyncOptions => "sync-options",
            Self::About => "about",
        }
    }

    /// The page's current values in a line, for the row that opens it.
    /// Reads the store's cached state only: no page is made.
    pub fn summary(self, store: &Store) -> String {
        let s = store.settings();
        match self {
            Self::Reading => reading::summary(&s),
            Self::Orientation | Self::Display | Self::ScreenControls => display::summary(&s, store),
            Self::Library => library::summary(&s, store),
            Self::Lookup => format!("Translation: {}", translate::translate_summary(&s)),
            Self::Wifi => wifi::summary(&s, store),
            Self::Updates => updates::summary(&s, store),
            Self::Help => "Updates, downloads, setup and problem reports".into(),
            Self::About => "Model, memory, storage and CPU".into(),
            Self::Advanced => advanced::summary(&s),
            Self::DarkMode if !s.dark_mode => "Off".into(),
            Self::DarkMode => dark_mode::dark_summary(&s, store.has_eclipse_waveforms()).into(),
            Self::SleepScreen => sleep::sleep_summary(&s).into(),
            Self::Translate => translate::translate_summary(&s),
            Self::LibraryFolders => library::folders_summary(store.library_folders().len()),
            Self::Home => library::home_summary(&s),
            Self::Covers => library::covers_summary(&s),
            Self::ProgressBars => library::progress_summary(&s),
            Self::TopDrawer => drawer::summary(store),
            Self::KeyboardLayouts => interface::keyboard_summary(&s),
            Self::Text => text::summary(&s),
            Self::PageLayout => page_layout::summary(&s),
            Self::Pages => reading::pages_summary(&s),
            Self::TapZones => reading::tap_zones_summary(&s),
            Self::Highlights => reading::highlights_summary(&s, reading::colour_screen(store)),
            Self::TextFiles => text_files::summary(&s),
            Self::ProgressImport => "One-way local import".into(),
            Self::Interface => interface::summary(&s),
            Self::InterfaceFont => interface::font_summary(&s),
            Self::ProgressSync => progress_sync::summary(&s),
            Self::SyncServer => progress_sync::server_summary(&s),
            Self::ProgressSyncOptions => progress_sync::options_summary(&s),
        }
    }

    /// The page as a screen to push.
    pub fn open(self, t: &Theme, screen: Rect, env: &Env) -> Box<dyn Screen> {
        self.open_marked(t, screen, env, None)
    }

    /// The page with a bar beside row `mark` until the next touch, for a
    /// search result.
    pub(super) fn open_marked(self, t: &Theme, screen: Rect, env: &Env, mark: Option<RowId>) -> Box<dyn Screen> {
        self.open_at(t, screen, env, 1, mark, None)
    }

    /// B3 content groups retain intrinsic rows, independently of the bottom pager.
    pub(super) fn compact_groups(self) -> bool {
        matches!(
            self,
            Self::Reading
                | Self::Display
                | Self::TapZones
                | Self::Orientation
                | Self::DarkMode
                | Self::ScreenControls
                | Self::Wifi
        )
    }

    pub(super) fn inline_guidance(self) -> bool {
        matches!(
            self,
            Self::Display
                | Self::TapZones
                | Self::DarkMode
                | Self::ScreenControls
                | Self::Orientation
                | Self::SleepScreen
                | Self::KeyboardLayouts
                | Self::TextFiles
                | Self::ProgressImport
                | Self::Translate
                | Self::ProgressSync
                | Self::SyncServer
                | Self::ProgressSyncOptions
                | Self::Updates
        )
    }
    pub(super) fn reference(self) -> bool {
        Self::CATEGORIES.contains(&self)
            || matches!(
                self,
                Self::About
                    | Self::TapZones
                    | Self::Highlights
                    | Self::Pages
                    | Self::DarkMode
                    | Self::ScreenControls
                    | Self::Orientation
                    | Self::SleepScreen
                    | Self::KeyboardLayouts
                    | Self::TextFiles
                    | Self::ProgressImport
                    | Self::ProgressSync
                    | Self::SyncServer
                    | Self::ProgressSyncOptions
                    | Self::TopDrawer
                    | Self::Translate
                    | Self::Updates
            )
    }

    pub(super) fn open_at(
        self,
        t: &Theme,
        screen: Rect,
        env: &Env,
        number: usize,
        mark: Option<RowId>,
        first: Option<usize>,
    ) -> Box<dyn Screen> {
        // A macro, not a closure: each page is its own type.
        macro_rules! page {
            ($page:expr) => {{
                let mut page = SettingsPage::new(t, screen, env.store.clone(), $page);
                page.mark = mark;
                page.restore_page(number);
                page.anchor = first;
                Box::new(page)
            }};
        }
        let store = env.store.clone();
        match self {
            Self::About => page!(about::AboutPage::new(env.clone()).opened()),
            Self::Reading => page!(reading::ReadingPage::new(env.clone())),
            Self::Display => page!(display_index::DisplayIndex::new(env.clone())),
            Self::ScreenControls => page!(display::DisplayPage::new(env.clone())),
            Self::Orientation => page!(display::OrientationPage::new(env.clone())),
            Self::Library => {
                let mut page = library_management::LibraryManagement::restore(t, screen, env.clone(), number, mark);
                if let Some(index) = first {
                    page.reveal(t, index);
                }
                Box::new(page)
            }
            Self::Lookup => page!(lookup::LookupPage::new(env.clone())),
            Self::Wifi => page!(wifi::WifiPage::new(env.clone()).opened()),
            Self::Updates => page!(updates::UpdatesPage::new(env.clone())),
            Self::Help => page!(help::HelpPage::new(env.clone())),
            Self::Advanced => page!(advanced::AdvancedPage::new(store)),
            Self::DarkMode => page!(dark_mode::DarkModePage::new(store)),
            Self::SleepScreen => page!(sleep::SleepPage::new(store)),
            Self::Translate => page!(translate::TranslatePage::new(t, screen, store, env.waker.clone())),
            Self::LibraryFolders => Box::new(library::FoldersScreen::new(t, screen, store, env.waker.clone())),
            Self::Home => page!(library::HomePage::new(store)),
            Self::Covers => page!(library::CoversPage::new(store)),
            Self::ProgressBars => page!(library::ProgressBarsPage::new(store)),
            Self::TopDrawer => {
                Box::new(drawer::DrawerScreen::restore(t, screen, env.clone(), number, mark == Some("available")))
            }
            Self::KeyboardLayouts => page!(interface::KeyboardLayoutsPage::new(store)),
            Self::Text => Box::new(text::TextScreen::new(t, screen, env.clone())),
            Self::PageLayout => Box::new(page_layout::PageLayoutScreen::new(t, screen, store)),
            Self::Pages => page!(reading::PagesPage::new(store)),
            Self::TapZones => page!(reading::TapZonesPage::new(screen, store)),
            Self::Highlights => page!(reading::HighlightsPage::new(store)),
            Self::TextFiles => page!(text_files::TextFilesPage::new(t, screen, env.clone())),
            Self::ProgressImport => page!(progress_import::ProgressImportPage::new(env.clone())),
            Self::Interface => page!(interface::InterfacePage::new(env.clone())),
            Self::InterfaceFont => {
                let mut page = interface::InterfaceFontScreen::restore(t, screen, env.clone(), number);
                if let Some(index) = first {
                    page.reveal(t, index);
                }
                Box::new(page)
            }
            Self::ProgressSync => page!(progress_sync::ProgressSyncPage::new(env.clone())),
            Self::SyncServer => page!(progress_sync::SyncServerPage::new(screen, env.clone())),
            Self::ProgressSyncOptions => page!(progress_sync::SyncOptionsPage::new(store)),
        }
    }

    /// The page's rows as it would show them now, for search. Builds the
    /// page without opening it; the Library folders and Top Drawer pages
    /// are lists, not settings, and have none.
    fn sections(self, t: &Theme, screen: Rect, env: &Env) -> Vec<Section> {
        let store = env.store.clone();
        match self {
            Self::About => about::AboutPage::new(env.clone()).sections(),
            Self::Reading => reading::ReadingPage::new(env.clone()).sections(),
            Self::Display => display_index::DisplayIndex::new(env.clone()).sections(),
            Self::ScreenControls => display::DisplayPage::new(env.clone()).sections(),
            Self::Orientation => display::OrientationPage::new(env.clone()).sections(),
            Self::Library => library_management::sections(&store),
            Self::Lookup => lookup::LookupPage::new(env.clone()).sections(),
            Self::Wifi => wifi::WifiPage::new(env.clone()).indexed().sections(),
            Self::Updates => updates::UpdatesPage::new(env.clone()).sections(),
            Self::Help => help::HelpPage::new(env.clone()).sections(),
            Self::Advanced => advanced::AdvancedPage::new(store).sections(),
            Self::DarkMode => dark_mode::DarkModePage::new(store).sections(),
            Self::SleepScreen => sleep::SleepPage::new(store).sections(),
            Self::Translate => translate::TranslatePage::new(t, screen, store, env.waker.clone()).sections(),
            Self::Home => library::HomePage::new(store).sections(),
            Self::Covers => library::CoversPage::new(store).sections(),
            Self::ProgressBars => library::ProgressBarsPage::new(store).sections(),
            Self::KeyboardLayouts => interface::KeyboardLayoutsPage::new(store).sections(),
            Self::Pages => reading::PagesPage::new(store).sections(),
            Self::TapZones => reading::TapZonesPage::new(screen, store).sections(),
            Self::Highlights => reading::HighlightsPage::new(store).sections(),
            Self::TextFiles => text_files::TextFilesPage::new(t, screen, env.clone()).sections(),
            Self::ProgressImport => progress_import::search_sections(),
            Self::Interface => interface::InterfacePage::new(env.clone()).sections(),
            Self::ProgressSync => progress_sync::ProgressSyncPage::new(env.clone()).sections(),
            Self::SyncServer => progress_sync::SyncServerPage::new(screen, env.clone()).sections(),
            Self::ProgressSyncOptions => progress_sync::SyncOptionsPage::new(store).sections(),
            Self::LibraryFolders | Self::TopDrawer | Self::Text | Self::PageLayout | Self::InterfaceFont => Vec::new(),
        }
    }
}

/// What every settings screen may need to open the next one.
#[derive(Clone)]
pub struct Env {
    pub store: Store,
    /// For the workers of the screens it opens (dictionaries, Wi-Fi
    /// transfer, the update check).
    pub waker: Waker,
    /// Shared Wi-Fi / Bluetooth / SSH worker owned by the app (shared with
    /// the Top Drawer).
    pub net: std::sync::Arc<crate::screens::top_drawer::DrawerWorker>,
    /// The book open under Settings, which the KOReader import leaves out
    /// and setup is told about.
    pub open_book: Option<String>,
}

/// One settings screen on the app stack, as `RelayoutState` remembers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsScreen {
    List,
    Page(PageId),
    Drawer(DrawerResume),
    Downloads(crate::screens::downloads::DownloadsResume),
    Dictionaries(crate::screens::dictionaries::Resume),
    DictionaryCatalog(Box<crate::screens::get_dictionaries::Resume>),
    /// Search, with what was typed.
    Search(String),
    PageState {
        id: PageId,
        page: usize,
        focus: Option<RowId>,
    },
    Rows {
        id: PageId,
        first: usize,
    },
    SearchState {
        query: String,
        first: usize,
    },
}

/// The list of categories, where Settings opens.
pub fn open_list(t: &Theme, screen: Rect, env: &Env) -> Box<dyn Screen> {
    Box::new(list::SettingsList::new(t, screen, env.clone()))
}

/// The settings screens as they were before the screen turned.
pub fn rebuild(stack: &[SettingsScreen], t: &Theme, screen: Rect, env: &Env) -> Vec<Box<dyn Screen>> {
    stack
        .iter()
        .map(|shown| match shown {
            SettingsScreen::List => open_list(t, screen, env),
            SettingsScreen::Page(id) => id.open(t, screen, env),
            SettingsScreen::Drawer(resume) => {
                Box::new(drawer::DrawerScreen::restore_resume(t, screen, env.clone(), resume.clone()))
            }
            SettingsScreen::Dictionaries(resume) => Box::new(crate::screens::dictionaries::Dictionaries::restore(
                t,
                screen,
                env.store.clone(),
                env.waker.clone(),
                resume.clone(),
            )),
            SettingsScreen::DictionaryCatalog(resume) => {
                Box::new(crate::screens::get_dictionaries::GetDictionaries::restore(
                    t,
                    screen,
                    env.store.clone(),
                    env.waker.clone(),
                    resume.as_ref().clone(),
                ))
            }
            SettingsScreen::Downloads(resume) => Box::new(crate::screens::downloads::DownloadsScreen::restore(
                t,
                screen,
                env.store.clone(),
                env.waker.clone(),
                resume.clone(),
            )),
            SettingsScreen::Search(query) => Box::new(search::SettingsSearch::new(t, screen, env.clone(), query)),
            SettingsScreen::PageState { id, page, focus } => id.open_at(t, screen, env, *page, *focus, None),
            SettingsScreen::Rows { id, first } => id.open_at(t, screen, env, 1, None, Some(*first)),
            SettingsScreen::SearchState { query, first } => {
                Box::new(search::SettingsSearch::at_result(t, screen, env.clone(), query, *first))
            }
        })
        .collect()
}

/// The simulator's `--screen settings` (the list), `settings/<page>` (the
/// page over the list and its parent pages) or `settings/search` (search
/// over the list, with the keyboard up); None for another name.
pub fn simulator_stack(name: &str) -> Option<Vec<SettingsScreen>> {
    let mut stack = vec![SettingsScreen::List];
    match name.strip_prefix("settings") {
        Some("") => {}
        Some("/search") => stack.push(SettingsScreen::Search(String::new())),
        Some(slug) => {
            let slug = slug.strip_prefix('/')?;
            let id = PageId::ALL.into_iter().find(|id| id.slug() == slug)?;
            stack.extend(id.path().into_iter().map(SettingsScreen::Page));
        }
        None => return None,
    }
    Some(stack)
}

/// The names `simulator_stack` knows, for its error.
pub fn simulator_names() -> String {
    let pages: Vec<_> = PageId::ALL.iter().map(|id| id.slug()).collect();
    format!("settings, settings/{{{},search}}", pages.join(","))
}

/// Saves a change to the settings. A failure is logged and shown in a
/// toast; the next draw shows the stored value again.
fn save(store: &Store, cx: &mut EventCx, what: &str, change: impl FnOnce(&mut Settings)) -> bool {
    match store.update_settings(change) {
        Ok(_) => true,
        Err(e) => {
            log::error!("saving {what}: {e:#}");
            cx.toast(format!("Couldn't save {what}"), None);
            false
        }
    }
}

/// When a label saying how long ago `at` was (Unix seconds, as is `now`)
/// can next change: at the next whole minute since `at`. A page showing
/// one ticks then, as its rows are built again only after a call into it.
fn relabel_due(at: u64, now: u64) -> std::time::Instant {
    std::time::Instant::now() + std::time::Duration::from_secs(60 - now.saturating_sub(at) % 60)
}

/// `parts` that are there, as one line: "Standard tap zones · bookmark
/// corner", starting with a capital.
fn join(parts: &[Option<String>]) -> String {
    let line = parts.iter().flatten().map(String::as_str).collect::<Vec<_>>().join(" · ");
    let mut chars = line.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The problem report sheet and the panels for typing a DeepL key and the
/// text files' minimum size, for
/// `screens/fit_tests.rs`. Pages have their own sweep
/// (`every_page_fits_every_screen`).
#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect, text: &mut crate::gfx::TextRenderer) -> Vec<crate::ui::fit::Parts> {
    let mut samples = report::fit_samples(t, screen, text);
    samples.extend(translate::fit_samples(t, screen));
    samples.extend(text_files::fit_samples(t, screen));
    samples
}

#[cfg(test)]
mod tests;

/// Shared approved tap-zone diagram with Setup's sketch-only feedback.
pub(super) fn setup_diagram(
    cx: &mut crate::ui::widget::DrawCx,
    r: Rect,
    zones: crate::store::TapZones,
    bookmark: bool,
    tried: Option<crate::reader::Zone>,
) {
    reading::diagram(cx, r, zones, bookmark);
    if let Some(zone) = tried {
        let region = match zone {
            crate::reader::Zone::Back => zones.back(r, false),
            crate::reader::Zone::Forward => {
                let back = zones.back(r, false);
                if back.x == r.x { r.split_left(back.w).1 } else { r.split_right(back.w).1 }
            }
            crate::reader::Zone::Menu => crate::store::TapZones::menu(r),
            crate::reader::Zone::TopDrawer => crate::store::TapZones::drawer(r),
            crate::reader::Zone::Bookmark => crate::reader::bookmark_corner(r, r.w * 12 / 100),
        };
        cx.canvas.stroke_rounded_rect(region, 0., cx.theme.px_f32(2.), crate::ui::theme::INK);
        cx.hint(r, crate::platform::RefreshMode::Fast);
    }
}
