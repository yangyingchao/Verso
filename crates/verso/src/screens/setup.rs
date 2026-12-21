//! First-time setup: a few pages over Home on the first launch (Welcome,
//! Library, Turning pages, Your page, From KOReader, Ready), with Back /
//! Skip / Next and continuous bottom-edge progress. Every choice
//! is saved the moment it is made, through the same settings as Settings;
//! only Skip and Ready set `Settings::setup_done`, so quitting midway
//! shows setup again from Welcome with the choices in place. Settings →
//! Help → *Run setup again* pushes the same screen over Settings.
//!
//! Turning a page redraws the content area (a `Ui` refresh of what
//! changed); trying a zone on the sketch updates the sketch only.
//!
//! Your page is the Layout editor embedded with sample bar values; each
//! change is saved at once, and a reader open underneath picks it up.
//!
//! The Library page is a [`FolderChoice`] that ticks the folders it finds
//! with books on a first setup (the walk starts when setup opens), with
//! Wi-Fi transfer under it while there are no books.
//!
//! From KOReader shows only when KOReader is installed (decided when setup
//! opens, so the page count stays). Leaving the Library page hands the
//! chosen folders to the library worker; the page waits until a scan of
//! exactly those folders has finished (the bulk scan reads `library.json`),
//! then shows the bulk import's preview and *Import*. While a book is open
//! the worker is paused, so the page reads the saved index as it is.

use std::path::PathBuf;

use crate::document::TocEntry;
use crate::geom::Rect;
use crate::gfx::{HAlign, Icon, TextRenderer};
use crate::library::worker::Worker as LibraryWorker;
use crate::platform::{DeviceModel, Waker};
use crate::reader::{Zone, tap_zone};
use crate::screens::folder_choice::FolderChoice;
use crate::screens::folders::FolderPicker;
use crate::screens::koreader_import::Flow;
use crate::screens::reader::layout::{sample_data, sample_toc};
use crate::screens::reader::page_layout::ReaderLayout;
use crate::screens::settings::{pagination::Pages, setup_diagram};
use crate::screens::transfer::TransferScreen;
use crate::screens::{Action, EventCx, RelayoutState, Screen, untested};
use crate::store::{Settings, Store, TapZones};
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{INK, INK2, PAPER, RULE, Theme, TypeRole};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::recovery::Recovery;
use crate::ui::widgets::{Button, ButtonKind, Segmented, Toggle, TopBar};
use verso_update::check::CHECK_EVERY;

/// True until setup was finished or skipped once.
pub fn due(settings: &Settings) -> bool {
    !settings.setup_done
}

/// The untested-model line for Welcome, which replaces the notice: the
/// model counts as seen once setup shows it.
pub fn untested_note(store: &Store, model: &DeviceModel) -> Option<String> {
    if !untested::due(&store.settings(), model) {
        return None;
    }
    if let Err(e) = untested::mark_seen(store, &model.key) {
        log::warn!("couldn't remember the untested-model notice: {e:#}");
    }
    Some(untested::message(model))
}

/// The pages' content area: under the top bar, above Back and Next.
pub(crate) fn body_rect(_t: &Theme, screen: Rect) -> Rect {
    let v = ReferenceViewport::new(screen);
    v.rect(16., 62., v.logical_width as f32 - 32., v.logical_height as f32 - 126.)
}

/// Where setup was before the display turned.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SetupResume {
    pub page: usize,
    /// The untested-model line on Welcome.
    pub note: Option<String>,
    /// The From KOReader page is shown.
    pub koreader: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Welcome,
    Library,
    Turning,
    Layout,
    Koreader,
    Ready,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Welcome => "Welcome",
            Page::Library => "Library",
            Page::Turning => "Turning pages",
            Page::Layout => "Your page",
            Page::Koreader => "From KOReader",
            Page::Ready => "Ready",
        }
    }
}

const READY_EMPTY_GUIDANCE: &str = "You’re ready to read.\nBooks can be added later\nwith Wi-Fi transfer.";
const COMPLETION_TITLE: &str = "Couldn't finish setup";

const KOREADER_INTRO: &str = "Import reading progress, highlights, notes and bookmarks from KOReader.";

pub struct SetupScreen {
    store: Store,
    waker: Waker,
    screen: Rect,
    pages: Vec<Page>,
    page: usize,
    note: Option<String>,
    top: TopBar,
    skip: Button,
    back: Button,
    next: Button,
    /// Continuous current-step / stable conditional-total progress.
    progress: Rect,
    theme: Theme,
    completion_failed: bool,
    completion_detail: &'static str,
    completion_recovery: Option<Recovery>,
    /// Between the top bar and the buttons.
    body: Rect,
    // Welcome
    start: Button,
    skip_setup: Button,
    // Library: the folders as switches, filled in by a walk of the storage.
    folders: FolderChoice,
    intro: Rect,
    transfer: Button,
    add_folder: Button,
    // Turning pages: the zones, a sketch of a page with them drawn in, the
    // zone last tapped on it, and the corner switch.
    zones: Segmented,
    sketch: Rect,
    sketch_press: Press,
    tried: Option<Zone>,
    caption: Rect,
    corner: Toggle,
    /// The column of the switch rows (Turning pages and Ready).
    switches: Rect,
    // Your page, with sample bar values.
    layout: ReaderLayout,
    sample_toc: Vec<TocEntry>,
    // From KOReader: the library worker (only with the page), the import
    // once the library was scanned, and the folders it scanned.
    library: Option<LibraryWorker>,
    /// The book open in the reader under Settings: the import leaves it out.
    open: Option<String>,
    flow: Option<Flow>,
    flow_folders: Vec<PathBuf>,
    import: Button,
    import_pages: Pages,
    import_text: Vec<String>,
    import_message: String,
    // Ready
    auto_check: Toggle,
    finish: Button,
}

fn draw_skip(button: &Button, cx: &mut DrawCx) {
    let t = cx.theme;
    let style = t.small.size(t.px_f32(12.));
    button.draw_with_style(cx, style);
    let width = cx.text.width(&button.label, style).ceil() as i32;
    let r = button.rect();
    cx.hline(
        r.center().y + t.px(8.),
        r.center().x - width / 2,
        r.center().x + (width + 1) / 2,
        t.hairline,
        if button.enabled { INK } else { INK2 },
    );
}

impl SetupScreen {
    pub fn new(t: &Theme, screen: Rect, store: Store, waker: Waker, note: Option<String>) -> Self {
        let koreader = crate::koreader::bulk::koreader_dir().is_some_and(|k| k.is_dir());
        Self::build(t, screen, store, waker, note, koreader)
    }

    /// The book open in the reader underneath, which the import leaves out.
    /// A scan started before (setup resumed on From KOReader) starts again.
    pub fn with_open_book(mut self, open: Option<String>) -> Self {
        self.open = open;
        if !self.importing() {
            self.flow = None;
        }
        self.sync_koreader();
        self
    }

    fn build(t: &Theme, screen: Rect, store: Store, waker: Waker, note: Option<String>, koreader: bool) -> Self {
        let v = ReferenceViewport::new(screen);
        let mut theme = crate::screens::settings::shell::theme(t, screen);
        theme.top_bar = theme.px(56.);
        theme.button_h = theme.px(38.);
        theme.row2 = theme.px(64.);
        let t = &theme;
        let at = |x, y, w, h| v.rect(x, y, w, h);
        let (width, height) = (v.logical_width as f32, v.logical_height as f32);
        let settings = store.settings();
        let mut pages = vec![Page::Welcome, Page::Library, Page::Turning, Page::Layout, Page::Ready];
        if koreader {
            pages.insert(4, Page::Koreader);
        }
        let library = koreader.then(|| store.library_worker(waker.clone()));
        let mut top = TopBar::new("", false);
        top.border = false;
        top.place(screen, t);
        top.trailing = t.px(100.);
        let button = |label: &str, kind, r: Rect| {
            let mut b = Button::control(label, kind);
            b.place_with_hit(r, r.at_least(r.w, t.px(44.)));
            b
        };
        let skip = button("Skip setup", ButtonKind::Text, at(width - 112., 6., 100., 44.));
        let mut back = button("Back", ButtonKind::Text, at(16., height - 57., 84., 44.));
        back = back.with_leading_icon(Icon::ArrowLeft);
        let next = button("Next", ButtonKind::Primary, at(width - 116., height - 51., 100., 38.));
        let finish = button("Start reading", ButtonKind::Primary, at(width - 144., height - 51., 128., 38.));
        let progress = Rect::new(screen.x, screen.bottom() - t.px(3.), screen.w, t.px(3.));
        let body = body_rect(t, screen);
        let layout = ReaderLayout::embedded(t, screen, body, &settings.page_layout, &settings.typography);
        let skip_setup = button("Skip setup", ButtonKind::Text, at(38., height - 66., width - 76., 44.));
        let start = button("Start setup", ButtonKind::Primary, at(38., height - 108., width - 76., 38.));
        let landscape = screen.w > screen.h;
        let selected = TapZones::ALL.iter().position(|&z| z == settings.tap_zones).unwrap_or(0);
        let mut zones = Segmented::texts(&["Standard", "Left-handed", "Halves"], selected);
        let (sketch, switches, caption) = if landscape {
            zones.place_tabs(at(304., 78., width - 320., 132.), true);
            (at(16., 64., 272., 204.), at(304., 222., width - 320., 44.), at(16., 270., 272., 32.))
        } else {
            let options_y = height - 153.;
            zones.place(at(16., options_y, width - 32., 44.));
            let diagram_h = options_y - 76.;
            let diagram_w = diagram_h * 0.75;
            (
                at((width - diagram_w) / 2., 64., diagram_w, diagram_h),
                at(16., options_y + 52., width - 32., 44.),
                // Existing tap feedback uses the unused space between Back/Next.
                at(104., height - 61., width - 224., 48.),
            )
        };
        let mut corner = Toggle::control(settings.bookmark_corner);
        corner.place_with_hit(
            switches.right(),
            switches.center().y,
            t,
            Rect::new(switches.right() - t.px(44.), switches.y, t.px(44.), switches.h),
        );
        let mut auto_check = Toggle::control(settings.check_updates);
        auto_check.place(body.right(), body.bottom() - t.px(36.), t);
        let intro = at(16., 62., width - 32., 40.);
        let mut add_folder = button("Add another folder", ButtonKind::Text, at(16., height - 108., width - 32., 44.));
        add_folder = add_folder.with_leading_icon(Icon::Plus);
        let pager = at(16., height - 144., width - 32., 32.);
        let list_rect = Rect::new(body.x, intro.bottom() + t.px(16.), body.w, pager.y - intro.bottom() - t.px(16.));
        let mut folders = FolderChoice::deferred(t, store.clone(), waker.clone(), true);
        folders.place(list_rect, pager, 0, t);
        let transfer = Button::control("Wi-Fi transfer", ButtonKind::Primary).with_icon(Icon::Transfer);
        let import = button(
            "Import",
            ButtonKind::Primary,
            at(16., height - 108., if landscape { 140. } else { width - 32. }, 38.),
        );

        let mut this = Self {
            store,
            waker,
            screen,
            pages,
            page: 0,
            note,
            top,
            skip,
            back,
            next,
            progress,
            theme,
            completion_failed: false,
            completion_detail: "",
            completion_recovery: None,
            body,
            start,
            skip_setup,
            folders,
            intro,
            transfer,
            add_folder,
            zones,
            sketch,
            sketch_press: Press::default(),
            tried: None,
            caption,
            corner,
            switches,
            layout,
            sample_toc: sample_toc(),
            library,
            open: None,
            flow: None,
            flow_folders: Vec::new(),
            import,
            import_pages: Pages::new(0x7610),
            import_text: vec![],
            import_message: String::new(),
            auto_check,
            finish,
        };
        this.go(0);
        this
    }

    /// Setup rebuilt after the display turned, on the page it showed.
    pub fn resume(t: &Theme, screen: Rect, store: Store, waker: Waker, state: &SetupResume) -> Self {
        let mut this = Self::build(t, screen, store, waker, state.note.clone(), state.koreader);
        this.go(state.page);
        this
    }

    fn current(&self) -> Page {
        self.pages[self.page]
    }

    fn go(&mut self, page: usize) {
        self.page = page.min(self.pages.len() - 1);
        if self.current() == Page::Library {
            self.folders.reload(&self.theme);
        }
        self.top.title = self.current().title().into();
        self.tried = None;
        self.sync_koreader();
    }

    fn save(&self, cx: &mut EventCx, what: &str, change: impl FnOnce(&mut Settings)) -> bool {
        match self.store.update_settings(change) {
            Ok(_) => true,
            Err(e) => {
                log::error!("saving {what}: {e:#}");
                cx.toast(format!("Couldn't save {what}"), None);
                false
            }
        }
    }

    /// Skip, Skip setup or Start reading: setup is done.
    fn finish(&mut self, cx: &mut EventCx) -> Action {
        if !self.folders.save(cx) {
            // FolderChoice owns its save, but completion has one persistent 18.4 owner.
            *cx.toast = None;
            self.completion_failure(
                "Library folder choices couldn't be saved. Setup stays open. Previously saved preferences are kept.",
            );
            return Action::None;
        }
        if let Err(error) = self.store.update_settings(|s| s.setup_done = true) {
            log::error!("saving setup completion: {error:#}");
            self.completion_failure(
                "Setup completion couldn't be saved. Setup stays open. Previously saved preferences are kept.",
            );
            return Action::None;
        }
        self.completion_failed = false;
        self.completion_recovery = None;
        Action::Pop
    }

    fn completion_failure(&mut self, detail: &'static str) {
        self.completion_failed = true;
        self.completion_detail = detail;
        self.completion_recovery = None;
    }

    /// Approved Setup composition: visible inert Setup under shared docked Recovery.
    fn draw_completion_recovery(&mut self, cx: &mut DrawCx) {
        if self.completion_recovery.is_none() {
            self.completion_recovery = Recovery::new(
                self.screen,
                cx.theme,
                cx.text,
                COMPLETION_TITLE,
                self.completion_detail,
                0,
                "Back to setup",
            );
        }
        let view = self.completion_recovery.as_ref().expect("measured Setup recovery fits");
        view.sheet.draw(cx);
        let fits = Recovery::body(cx, &view.sheet, view.areas, COMPLETION_TITLE, self.completion_detail, &[]);
        debug_assert!(fits, "measured Setup recovery fits");
        for b in &view.buttons {
            b.draw(cx);
        }
        view.sheet.draw_border(cx);
    }

    fn corner_px(&self, _t: &Theme) -> Option<i32> {
        self.corner.on.then_some(self.sketch.w * 12 / 100)
    }

    fn draw_welcome(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let c = self.body;
        let h = if self.screen.w > self.screen.h { 46. } else { 90. };
        let title = Rect::new(c.x, c.y + (c.h - t.px(h + 94.)) / 2 - t.px(16.), c.w, t.px(h));
        let style = t
            .text(TypeRole::ScreenTitle)
            .size(t.px_f32(38.))
            .family(crate::gfx::Family::SerifMedium)
            .weight(crate::gfx::Weight::Medium)
            .leading(1.15);
        cx.paragraph(
            if self.screen.w > self.screen.h { "Welcome to Verso." } else { "Welcome\nto Verso." },
            style,
            title,
            HAlign::Center,
        );
        let r = Rect::new(c.x, title.bottom() + t.px(22.), c.w, t.px(46.));
        cx.paragraph(
            "A few choices before\nyour next chapter.",
            t.body.size(t.px_f32(15.)).leading(23. / 15.),
            r,
            HAlign::Center,
        );
        cx.line(
            "You can change them later.",
            t.small.gray(INK2),
            Rect { y: r.bottom() + t.px(14.), h: t.px(20.), ..r },
            HAlign::Center,
        );
        self.start.draw(cx);
        self.skip_setup.label = "Skip setup".into();
        draw_skip(&self.skip_setup, cx);
    }

    // ---- Library ----

    fn draw_library(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let intro = "Choose where Verso looks for books.\nSubfolders are included.";
        cx.paragraph(intro, t.body, self.intro, HAlign::Left);
        self.folders.draw(cx);
        let v = ReferenceViewport::new(self.screen);
        let width = v.logical_width as f32;
        let y = v.logical_height as f32 - 108.;
        if self.folders.no_books() {
            let action = v.rect(width - 152., y, 136., 38.);
            self.transfer.place_with_hit(action, action.at_least(action.w, t.px(44.)));
            self.transfer.draw(cx);
        }
        let add = v.rect(
            16.,
            y,
            if self.folders.no_books() { 176. } else { self.add_folder.measured_width(cx.text, t) as f32 / v.scale },
            44.,
        );
        self.add_folder.content_padding(0);
        self.add_folder.place_with_hit(add, add);
        self.add_folder.enabled = !Store::library_folders_overridden();
        self.add_folder.draw(cx);
    }

    fn library_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Action {
        if self.folders.on_gesture(g, cx) {
            return Action::None;
        }
        if self.folders.no_books() && self.transfer.on_gesture(g) {
            if !self.folders.save(cx) {
                return Action::None;
            }
            return Action::Push(Box::new(TransferScreen::new(
                cx.theme,
                self.screen,
                self.store.clone(),
                self.waker.clone(),
            )));
        }
        if self.add_folder.on_gesture(g) {
            if !self.folders.save(cx) {
                return Action::None;
            }
            return Action::Push(Box::new(FolderPicker::new(
                cx.theme,
                self.screen,
                self.store.clone(),
                self.store.library_folders(),
            )));
        }
        Action::None
    }

    fn draw_turning(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        for (i, r) in self.zones.segments().enumerate() {
            let mut segment = Button::choice(["Standard", "Left-handed", "Halves"][i], i == self.zones.selected);
            segment.place_with_hit(r, r);
            segment.content_padding(0);
            segment.draw_with_style(cx, t.body.size(t.px_f32(11.)));
        }
        let zones = TapZones::ALL[self.zones.selected];
        setup_diagram(cx, self.sketch, zones, self.corner.on, self.tried);
        if let Some(tried) = self.tried {
            let caption = match tried {
                Zone::Back => "Back: the previous page.",
                Zone::Forward => "Next: the next page.",
                Zone::TopDrawer => "Top Drawer: quick settings and reading tools.",
                Zone::Menu => "Menu: contents, notes, text size and more.",
                Zone::Bookmark => "Bookmark: marks the page, or removes its mark.",
            };
            cx.paragraph(caption, t.small.gray(INK2), self.caption, HAlign::Left);
        }
        let r = self.switches;
        cx.line("Bookmark corner", t.small.gray(INK), Rect { w: r.w - t.px(44.), ..r }, HAlign::Left);
        self.corner.draw(cx);
    }

    fn draw_ready(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let c = self.body;
        let empty = self.folders.no_books();
        let summary_h = if empty {
            cx.text.measure(READY_EMPTY_GUIDANCE, t.body.size(t.px_f32(14.)).leading(1.5), Some(c.w as f32)).1.ceil()
                as i32
        } else {
            0
        };
        let height = t.px(44. + 24. + 44. + 18.) + if empty { summary_h + t.px(16.) } else { 0 };
        let title = Rect::new(c.x, c.y + (c.h - height) / 2, c.w, t.px(44.));
        cx.line(
            "A page awaits.",
            t.text(TypeRole::ScreenTitle)
                .size(t.px_f32(32.))
                .family(crate::gfx::Family::SerifMedium)
                .weight(crate::gfx::Weight::Medium),
            title,
            HAlign::Center,
        );
        if empty {
            cx.paragraph(
                READY_EMPTY_GUIDANCE,
                t.body.size(t.px_f32(14.)).leading(1.5),
                Rect { y: title.bottom() + t.px(16.), h: summary_h, ..title },
                HAlign::Center,
            );
        }
        let r = Rect::new(
            c.x,
            title.bottom() + t.px(24.) + if empty { summary_h + t.px(16.) } else { 0 },
            c.w - t.px(46.),
            t.px(44.),
        );
        cx.line("Check for updates automatically", t.text(TypeRole::Label), r, HAlign::Left);
        self.auto_check.place_with_hit(
            c.right(),
            r.center().y,
            t,
            Rect::new(c.right() - t.px(44.), r.y, t.px(44.), r.h),
        );
        self.auto_check.draw(cx);
        let every = format!("Every {} hours, while Wi-Fi is already on.", CHECK_EVERY / 3600);
        cx.line(
            &every,
            t.small.size(t.px_f32(11.)).gray(INK2),
            Rect { y: r.bottom(), w: c.w, h: t.px(18.), ..r },
            HAlign::Left,
        );
    }

    // ---- From KOReader ----

    /// Hands the chosen folders to the library and, on the page, starts the
    /// KOReader scan once the library scanned them. A preview for other
    /// folders (the user went back and changed them) starts again.
    fn sync_koreader(&mut self) {
        let Some(library) = &self.library else { return };
        let folders = self.store.library_folders();
        library.set_roots(folders.clone());
        if self.current() != Page::Koreader {
            return;
        }
        if self.flow.as_ref().is_some_and(|f| !f.importing()) && self.flow_folders != folders {
            self.flow = None;
        }
        if self.flow.is_none() && (library.scanned().as_ref() == Some(&folders) || library.paused()) {
            self.flow = Some(Flow::scan(self.store.clone(), self.waker.clone(), self.open.clone()));
            self.flow_folders = folders;
        }
    }

    fn importing(&self) -> bool {
        self.flow.as_ref().is_some_and(Flow::importing)
    }

    fn sync_nav_enabled(&mut self) {
        let enabled = !self.importing();
        self.skip.enabled = enabled;
        self.back.enabled = enabled;
        self.next.enabled = enabled;
    }

    /// Balance one intrinsic intro/status/action group; only long statuses consume the body.
    fn koreader_areas(
        &self,
        text: &mut TextRenderer,
        t: &Theme,
        main: &str,
        note: &str,
        importable: bool,
    ) -> (Rect, Rect) {
        let c = self.body;
        let h = text.measure(KOREADER_INTRO, t.small.gray(INK2), Some(c.w as f32)).1.ceil() as i32;
        let main_h = text.measure(main, t.body, Some(c.w as f32)).1.ceil() as i32;
        let note_h =
            if note.is_empty() { 0 } else { text.measure(note, t.small, Some(c.w as f32)).1.ceil() as i32 + t.mm(3.) };
        let action_h = if importable { t.px(16. + 44.) } else { 0 };
        let status_h = (main_h + note_h).min((c.h - h - t.px(12.) - action_h).max(t.px(44.)));
        let group_h = h + t.px(12.) + status_h + action_h;
        let intro = Rect { y: c.y + (c.h - group_h) / 2, h, ..c };
        (intro, Rect::new(c.x, intro.bottom() + t.px(12.), c.w, status_h))
    }

    fn draw_koreader(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let (main, note) = self.flow.as_ref().map_or(("Waiting for the library scan…".into(), ""), Flow::text);
        let importable = self.flow.as_ref().is_some_and(Flow::importable);
        let (intro, text) = self.koreader_areas(cx.text, t, &main, note, importable);
        cx.paragraph(KOREADER_INTRO, t.small.gray(INK2), intro, HAlign::Left);
        let message = if note.is_empty() { main.clone() } else { format!("{main}\n\n{note}") };
        let main_h = cx.text.measure(&main, t.body, Some(text.w as f32)).1.ceil() as i32;
        let note_h = if note.is_empty() {
            0
        } else {
            cx.text.measure(note, t.small, Some(text.w as f32)).1.ceil() as i32 + t.mm(3.)
        };
        let fits = main_h + note_h <= text.h;
        let old_footer = if self.import_text.len() > 1 { t.px(44.) } else { 0 };
        if self.import_message != message
            || self.import_text.is_empty()
            || self.import_pages.list.w != text.w
            || self.import_pages.list.bottom() + old_footer != text.bottom()
        {
            self.import_message = message;
            self.import_text = if fits {
                vec![self.import_message.clone()]
            } else {
                cx.text.pages(&self.import_message, t.body, text.w, (text.h - t.px(44.)).max(t.px(20.)))
            };
            self.import_pages.count_keep_page(text, self.import_text.len(), 0, t);
        }
        if fits {
            crate::screens::koreader_import::draw_text(cx, &main, note, text);
        } else if let Some(page) = self.import_text.get(self.import_pages.collection.displayed - 1) {
            // A page boundary may retain its newline. Do not render a sixth blank
            // line in a five-line status area and ellipsize the last real line.
            let page = page.trim_end();
            let h = cx.text.measure(page, t.body, Some(text.w as f32)).1.ceil() as i32;
            cx.paragraph(
                page,
                t.body,
                Rect { h: h.min(self.import_pages.list.h), ..self.import_pages.list },
                HAlign::Left,
            );
        }
        self.import_pages.draw(self.screen, cx);
        if importable {
            let hit = Rect::new(text.x, text.bottom() + t.px(16.), self.import.rect().w, t.px(44.));
            self.import.place_with_hit(Rect { y: hit.y + t.px(3.), h: t.px(38.), ..hit }, hit);
            self.import.draw(cx);
        }
    }

    fn koreader_gesture(&mut self, g: &Gesture, cx: &mut EventCx) {
        if self.import_text.len() > 1
            && self.import_pages.gesture(g, self.screen, self.store.settings().pagination_swipe, cx)
        {
            return;
        }
        if let Some(flow) = &mut self.flow
            && flow.importable()
            && self.import.on_gesture(g)
        {
            flow.import();
            self.sync_nav_enabled();
        }
    }

    /// Your page: the editor takes the gesture; a change is saved at once.
    fn layout_gesture(&mut self, g: &Gesture, cx: &mut EventCx) {
        self.layout.on_gesture(g, cx.theme, &sample_data(&self.sample_toc));
        let layout = self.layout.layout.clone();
        let saved = self.store.settings().page_layout;
        if layout != saved && !self.save(cx, "the page layout", |s| s.page_layout = layout) {
            self.layout.reset(&saved);
        }
    }

    fn turning_gesture(&mut self, g: &Gesture, cx: &mut EventCx) {
        if let Some(i) = self.zones.on_gesture(g) {
            if self.save(cx, "tap zones", |s| s.tap_zones = TapZones::ALL[i]) {
                self.tried = None;
            } else {
                let current = self.store.settings().tap_zones;
                self.zones.selected = TapZones::ALL.iter().position(|&z| z == current).unwrap_or(0);
            }
        }
        if let Some(on) = self.corner.on_gesture(g)
            && !self.save(cx, "the corner tap", |s| s.bookmark_corner = on)
        {
            self.corner.on = !on;
        }
        if let Some(PressEvent::Tap) = self.sketch_press.on_gesture(g, self.sketch) {
            let inner = self.sketch.inset(cx.theme.border);
            let zones = TapZones::ALL[self.zones.selected];
            self.tried = Some(tap_zone(inner, g.pos(), zones, self.corner_px(cx.theme), false));
        }
    }
}

impl Screen for SetupScreen {
    fn notice_context(&self) -> u64 {
        crate::ui::widgets::toast::context((std::mem::discriminant(&self.current()), self.store.settings_saves()))
    }

    fn allows_top_drawer(&self) -> bool {
        !self.completion_failed
    }

    /// Takes the folders the walk found and saves the ticked ones when it
    /// ends; follows the library scan and the KOReader import.
    fn on_background(&mut self, outer: &mut EventCx) {
        let t = self.theme.clone();
        let cx = &mut EventCx {
            theme: &t,
            screen: outer.screen,
            now: outer.now,
            battery: outer.battery,
            dark: outer.dark,
            toast: outer.toast,
            forced: outer.forced,
            needs_redraw: outer.needs_redraw,
            swipe: outer.swipe,
        };
        let waiting = self.flow.is_none();
        self.sync_koreader();
        let (moved, _) = self.flow.as_mut().map_or((false, None), Flow::on_background);
        self.sync_nav_enabled();
        if self.current() == Page::Koreader && (moved || waiting != self.flow.is_none()) {
            cx.redraw();
        }
        let folders_changed = self.folders.on_background(cx);
        if self.completion_failed {
            *cx.toast = None;
        }
        if folders_changed && self.current() == Page::Library {
            cx.redraw();
        }
    }

    /// Back from the folder picker or Wi-Fi transfer: count again.
    fn on_return(&mut self, cx: &mut EventCx) {
        self.folders.reload(&self.theme);
        cx.redraw();
    }

    /// Scripted screenshots wait for the walk, and on From KOReader for the
    /// library scan and the KOReader scan.
    fn busy(&self) -> bool {
        let koreader = self.current() == Page::Koreader && self.flow.as_ref().is_none_or(Flow::busy);
        self.folders.busy() || koreader
    }

    fn relayout_state(&self, state: &mut RelayoutState) {
        let koreader = self.library.is_some();
        state.setup = Some(SetupResume { page: self.page, note: self.note.clone(), koreader });
    }

    /// Not during the KOReader import, which a rebuild would cancel, or
    /// with the slot picker open on Your page.
    fn can_relayout(&self) -> bool {
        !self.importing() && !self.layout.picker_open() && !self.completion_failed && !self.folders.unsaved()
    }

    fn can_auto_turn(&self) -> bool {
        self.can_relayout()
    }

    fn draw(&mut self, outer: &mut DrawCx) {
        let t = self.theme.clone();
        let mut hints = vec![];
        let mut cx = DrawCx::new(outer.canvas, outer.text, outer.icons, &t, &mut hints);
        self.draw_page(&mut cx);
        for hint in hints {
            outer.hint(hint.rect, hint.mode);
        }
    }

    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        let rect = |r: Rect| [r.x, r.y, r.w, r.h];
        serde_json::json!({"turning":(self.current()==Page::Turning).then(||serde_json::json!({"diagram":rect(self.sketch),"options":self.zones.segments().map(rect).collect::<Vec<_>>(),"bookmark":rect(self.switches),"feedback":rect(self.caption),"back":rect(self.back.hit_rect()),"next":rect(self.next.hit_rect())})),"screen":"SetupScreen","step":format!("{:?}",self.current()),"completion_failed":self.completion_failed,
            "recovery":self.completion_recovery.as_ref().map(|v| serde_json::json!({"panel": [v.sheet.rect().x,v.sheet.rect().y,v.sheet.rect().w,v.sheet.rect().h],
                "back":[v.buttons[0].rect().x,v.buttons[0].rect().y,v.buttons[0].rect().w,v.buttons[0].rect().h],
                "retry":[v.buttons[1].rect().x,v.buttons[1].rect().y,v.buttons[1].rect().w,v.buttons[1].rect().h]}))})
    }
    fn on_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) -> Action {
        if self.completion_failed {
            return Action::None;
        }
        if self.current() == Page::Koreader {
            self.import_pages.key(key);
            cx.redraw();
        }
        if self.current() == Page::Library && self.folders.on_key(key) {
            cx.redraw();
        }
        Action::None
    }

    fn on_text_input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) -> bool {
        if self.current() != Page::Koreader {
            return false;
        }
        self.import_pages.text(input, cx);
        true
    }
    fn deadline(&self) -> Option<std::time::Instant> {
        self.import_pages.deadline()
    }
    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if self.import_pages.tick(cx.now) {
            cx.redraw();
        }
        Action::None
    }

    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        let t = self.theme.clone();
        let mut local = EventCx {
            theme: &t,
            screen: cx.screen,
            now: cx.now,
            battery: cx.battery,
            dark: cx.dark,
            toast: cx.toast,
            forced: cx.forced,
            needs_redraw: cx.needs_redraw,
            swipe: cx.swipe,
        };
        self.gesture(g, &mut local)
    }
}

impl SetupScreen {
    fn draw_page(&mut self, cx: &mut DrawCx) {
        cx.fill(self.screen, PAPER);
        self.draw_setup_surface(cx);
        if self.completion_failed {
            self.draw_completion_recovery(cx);
        }
    }

    fn draw_setup_surface(&mut self, cx: &mut DrawCx) {
        cx.fill(self.progress, RULE);
        cx.fill(Rect { w: self.progress.w * (self.page + 1) as i32 / self.pages.len() as i32, ..self.progress }, INK);
        let page = self.current();
        if page == Page::Welcome {
            self.draw_welcome(cx);
            return;
        }
        self.sync_nav_enabled();
        if page != Page::Ready {
            self.top.draw(cx);
        }
        if page != Page::Ready {
            self.skip.label = "Skip setup".into();
            draw_skip(&self.skip, cx);
        }
        match page {
            Page::Welcome => {}
            Page::Library => self.draw_library(cx),
            Page::Turning => self.draw_turning(cx),
            // Below: its slot picker opens over the buttons.
            Page::Layout => {}
            Page::Koreader => self.draw_koreader(cx),
            Page::Ready => self.draw_ready(cx),
        }
        self.back.draw(cx);

        if page == Page::Ready {
            self.finish.label = "Start reading".into();
            self.finish.draw(cx)
        } else {
            self.next.draw(cx)
        }
        if page == Page::Layout {
            self.layout.draw(cx, &sample_data(&self.sample_toc));
        }
    }

    fn gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        cx.redraw();
        if self.completion_failed {
            let action = self.completion_recovery.as_mut().and_then(|v| v.gesture(&g));
            match action {
                Some(0) => {
                    self.completion_failed = false;
                    self.completion_recovery = None;
                }
                Some(1) => return self.finish(cx),
                _ => {}
            }
            return Action::None;
        }
        let page = self.current();
        if page == Page::Welcome {
            if self.start.on_gesture(&g) {
                self.go(self.page + 1);
            }
            if self.skip_setup.on_gesture(&g) {
                return self.finish(cx);
            }
            return Action::None;
        }
        // Nothing leaves the page while the import writes (it takes seconds).
        if self.importing() {
            return Action::None;
        }
        // An open slot picker takes every gesture, also over the buttons.
        if page == Page::Layout && self.layout.picker_open() {
            self.layout_gesture(&g, cx);
            return Action::None;
        }
        if page != Page::Ready && self.skip.on_gesture(&g) {
            return self.finish(cx);
        }
        if self.back.on_gesture(&g) {
            self.go(self.page.saturating_sub(1));
            return Action::None;
        }
        if page == Page::Ready {
            if self.finish.on_gesture(&g) {
                return self.finish(cx);
            }
            if let Some(on) = self.auto_check.on_gesture(&g)
                && !self.save(cx, "update checks", |s| s.check_updates = on)
            {
                self.auto_check.on = !on;
            }
            return Action::None;
        }
        if self.next.on_gesture(&g) {
            if page == Page::Library && !self.folders.save(cx) {
                return Action::None;
            }
            self.go(self.page + 1);
            return Action::None;
        }
        match page {
            Page::Library => return self.library_gesture(&g, cx),
            Page::Turning => self.turning_gesture(&g, cx),
            Page::Layout => self.layout_gesture(&g, cx),
            Page::Koreader => self.koreader_gesture(&g, cx),
            _ => {}
        }
        Action::None
    }
}

/// From KOReader with the fullest preview, for `screens/fit_tests.rs`.
#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect, text: &mut TextRenderer) -> Vec<crate::ui::fit::Parts> {
    use crate::screens::folder_choice;
    use crate::ui::fit::text_h;
    let store = Store::at(std::env::temp_dir().join("verso-setup-fit"));
    let s = SetupScreen::build(t, screen, store, Waker::new(|| {}), None, false);
    let t = &s.theme;
    let (main, note) = crate::screens::koreader_import::fullest_text();
    let (_, area) = s.koreader_areas(text, t, &main, note, true);
    let message = format!("{main}\n\n{note}");
    let pages = text.pages(&message, t.body, area.w, area.h - t.px(44.));
    let needed = pages.iter().map(|p| text_h(text, p.trim_end(), t.body, area.w)).max().unwrap_or(0);
    let buttons = [s.import.rect(), s.back.rect(), s.next.rect(), s.skip.rect()];
    // The longest statuses under the Library page's rows, from the top.
    let status = s.folders.status_rect(t);
    let status = Rect { y: status.y - t.mm(3.0), ..status };
    let loose = format!("1,000 loose books. {}", folder_choice::SETUP_LOOSE);
    vec![
        crate::ui::fit::Parts::new("Setup: From KOReader", screen, buttons).reference(12., 12., 38.).body(area, needed),
        crate::ui::fit::Parts::new("Setup: no books", screen, [])
            .body(status, text_h(text, folder_choice::SETUP_EMPTY, t.small.size(t.px_f32(11.)), status.w)),
        crate::ui::fit::Parts::new("Setup: loose books", screen, [])
            .body(status, text_h(text, &loose, t.small.size(t.px_f32(11.)), status.w)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;
    use std::path::Path;
    use std::time::Instant;

    const SCREEN: Rect = Rect { x: 0, y: 0, w: 1272, h: 1696 };

    fn setup(store: &Store) -> (SetupScreen, Theme) {
        let t = Theme::for_dpi(300);
        (SetupScreen::new(&t, SCREEN, store.clone(), Waker::new(|| {}), None), t)
    }

    fn draw(s: &mut SetupScreen, t: &Theme) {
        use crate::gfx::{Canvas, IconRenderer, TextRenderer};
        let (mut canvas, mut text, mut icons) =
            (Canvas::new(s.screen.w as u32, s.screen.h as u32), TextRenderer::new(), IconRenderer::default());
        s.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, t, &mut vec![]));
    }

    fn with_cx<R>(t: &Theme, f: impl FnOnce(&mut EventCx) -> R) -> R {
        let mut cx = EventCx {
            theme: t,
            screen: SCREEN,
            now: Instant::now(),
            battery: None,
            toast: &mut None,
            forced: &mut vec![],
            needs_redraw: &mut false,
            swipe: &mut None,
            dark: false,
        };
        f(&mut cx)
    }

    /// Draws (which places the switches), then taps the middle of \`rect\`.
    fn tap(s: &mut SetupScreen, t: &Theme, rect: impl Fn(&SetupScreen) -> Rect) -> Action {
        draw(s, t);
        let p = rect(s).center();
        let p = Point::new(p.x, p.y);
        let screen = s.screen;
        with_cx(t, |cx| {
            cx.screen = screen;
            s.on_gesture(Gesture::Down(p), cx);
            s.on_gesture(Gesture::Tap(p), cx)
        })
    }

    #[test]
    fn owner_layout_turning_controls_and_diagram_keep_mapping_and_navigation() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let store = Store::at(temp.path().join("state"));
        let base = Theme::for_dpi(300);
        for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
            let mut s = SetupScreen::build(&base, screen, store.clone(), Waker::new(|| {}), None, false);
            s.go(2);
            let t = &s.theme;
            let options: Vec<_> = s.zones.segments().collect();
            assert_eq!(options.len(), 3);
            assert!(options.iter().all(|r| r.h >= t.px(44.) && r.w >= t.px(44.) && screen.contains_rect(r)));
            if screen.w < screen.h {
                assert!(options.iter().all(|r| r.y == options[0].y));
                assert!(s.sketch.h > t.px(208.));
                assert!(s.sketch.bottom() < options[0].y);
                assert!(s.switches.y >= options[0].bottom());
                assert!((s.back.rect().y - s.switches.bottom()).abs() <= 1);
                assert!((4 * s.sketch.w - 3 * s.sketch.h).abs() <= 3);
            } else {
                assert!(options.iter().all(|r| r.x == options[0].x && r.x > s.sketch.right()));
                assert!(options.windows(2).all(|r| r[0].bottom() == r[1].y));
                assert!(s.switches.y > options[2].bottom());
                assert_eq!(s.switches.x, options[0].x);
                assert!(s.sketch.w > t.px(224.));
                assert!((3 * s.sketch.w - 4 * s.sketch.h).abs() <= 3);
            }
            assert!(s.sketch.bottom() < s.back.rect().y && s.switches.bottom() <= s.back.rect().y);
            for (i, r) in options.iter().enumerate() {
                with_cx(&base, |cx| {
                    s.on_gesture(Gesture::Down(r.center()), cx);
                    s.on_gesture(Gesture::Tap(r.center()), cx);
                });
                assert_eq!(store.settings().tap_zones, TapZones::ALL[i]);
            }
            assert!(s.corner.hit_rect().intersect(&s.back.hit_rect()).is_none());
            assert!(s.corner.hit_rect().intersect(&s.next.hit_rect()).is_none());
            let before = store.settings().bookmark_corner;
            let corner = s.corner.rect().center();
            with_cx(&base, |cx| {
                s.on_gesture(Gesture::Down(corner), cx);
                s.on_gesture(Gesture::Tap(corner), cx);
            });
            assert_eq!(store.settings().bookmark_corner, !before);
        }
        Ok(())
    }

    #[test]
    fn refined_pages_preserve_values_and_ready_toggle_saves_in_both_orientations() -> anyhow::Result<()> {
        for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
            let dir = tempfile::tempdir()?;
            let store = Store::at(dir.path().join("state"));
            let t = Theme::for_dpi(300);
            let mut s = SetupScreen::build(&t, screen, store.clone(), Waker::new(|| {}), None, true);
            let initial = serde_json::to_value(store.settings())?;
            for page in 2..s.pages.len() {
                s.go(page);
                draw(&mut s, &t);
                assert_eq!(serde_json::to_value(store.settings())?, initial, "visiting {:?}", s.current());
            }
            assert_eq!(s.current(), Page::Ready);
            assert!(s.body.contains_rect(&s.auto_check.hit_rect()));
            assert!(s.auto_check.hit_rect().h >= s.theme.px(44.));
            let previous = store.settings().check_updates;
            tap(&mut s, &t, |s| s.auto_check.hit_rect());
            assert_eq!(store.settings().check_updates, !previous);
            assert_eq!(Store::at(dir.path().join("state")).settings().check_updates, !previous);
            assert!(!store.settings().setup_done, "the toggle never completes setup");
        }
        Ok(())
    }

    #[test]
    fn welcome_defers_discovery_and_add_uses_effective_store_snapshot() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().join("state"));
        let (mut screen, t) = setup(&store);
        assert!(!screen.folders.busy(), "Welcome must not start and later join a discarded discovery pass");
        let mut canvas = crate::gfx::Canvas::new(SCREEN.w as u32, SCREEN.h as u32);
        let mut text = TextRenderer::new();
        let mut icons = crate::gfx::IconRenderer::default();
        screen.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]));
        let r = screen.start.rect();
        let ink = (r.y..r.bottom())
            .flat_map(|y| (r.x..r.right()).map(move |x| (x, y)))
            .filter(|(x, y)| canvas.raw()[(*y * SCREEN.w + *x) as usize] < 128)
            .count();
        assert!(ink > (r.w * r.h / 4) as usize, "Welcome must visibly paint its primary Start setup button");

        let folder = dir.path().canonicalize()?.join("books");
        std::fs::create_dir(&folder)?;
        // Before any saved choice, the screen's discovery selection is empty but Store has an effective default.
        let mut target =
            crate::screens::folders::LibraryFolders { store: store.clone(), folders: store.library_folders() };
        crate::screens::folders::FolderTarget::add(&mut target, &folder).map_err(anyhow::Error::msg)?;
        screen.go(1);
        with_cx(&t, |cx| screen.on_return(cx));
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while screen.folders.busy() && std::time::Instant::now() < until {
            with_cx(&t, |cx| screen.on_background(cx));
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(!screen.folders.busy());
        assert_eq!(screen.current(), Page::Library);
        assert!(screen.folders.folders().contains(&folder));
        assert!(store.library_folders().contains(&folder));
        Ok(())
    }

    #[test]
    fn choices_save_at_once_and_only_finishing_ends_setup() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        assert!(due(&store.settings()));
        let (mut s, t) = setup(&store);
        tap(&mut s, &t, |s| s.start.rect());
        assert_eq!(s.current(), Page::Library);
        tap(&mut s, &t, |s| s.next.rect());
        assert_eq!(s.current(), Page::Turning);
        tap(&mut s, &t, |s| s.zones.rect().columns(3, 0)[2]);
        tap(&mut s, &t, |s| s.corner.rect());
        tap(&mut s, &t, |s| s.next.rect());
        assert_eq!(s.current(), Page::Layout);
        tap(&mut s, &t, |s| s.next.rect());
        tap(&mut s, &t, |s| s.auto_check.rect());
        let settings = store.settings();
        assert_eq!(
            (settings.tap_zones, settings.bookmark_corner, settings.check_updates),
            (TapZones::Halves, false, false),
            "saved before setup ends"
        );
        // Quitting midway: setup shows again next time.
        s.on_quit()?;
        assert!(due(&store.settings()));
        assert!(matches!(tap(&mut s, &t, |s| s.finish.rect()), Action::Pop));
        assert!(!due(&store.settings()), "Ready ends setup");

        // Skip setup on Welcome, and Skip on a later page, end it too.
        for page in [0, 1] {
            let mut settings = store.settings();
            settings.setup_done = false;
            store.save_settings(&settings)?;
            let (mut s, t) = setup(&store);
            s.go(page);
            let action = tap(&mut s, &t, |s| if page == 0 { s.skip_setup.rect() } else { s.skip.rect() });
            assert!(matches!(action, Action::Pop) && !due(&store.settings()), "page {page}");
        }
        Ok(())
    }

    #[test]
    fn completion_failure_stays_open_retries_and_restart_keeps_saved_choices() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        store.update_settings(|s| {
            s.tap_zones = TapZones::Mirrored;
            s.bookmark_corner = false;
        })?;
        let (mut s, t) = setup(&store);
        s.go(s.pages.len() - 1);
        let blocked = dir.path().join("settings.json.tmp");
        std::fs::create_dir(&blocked)?;
        assert!(matches!(tap(&mut s, &t, |s| s.finish.rect()), Action::None));
        with_cx(&t, |cx| {
            assert!(matches!(s.finish(cx), Action::None));
            assert!(cx.toast.is_none(), "completion has no parallel transient notice");
        });
        assert!(due(&store.settings()));
        assert!(s.completion_failed && !s.can_auto_turn() && !s.can_relayout());
        draw(&mut s, &t);
        assert_eq!(s.completion_recovery.as_ref().unwrap().buttons[1].label, "Retry saving");
        assert!(!s.allows_top_drawer());
        let before = store.settings().check_updates;
        tap(&mut s, &t, |s| s.auto_check.rect());
        assert!(s.completion_failed);
        assert_eq!(store.settings().check_updates, before, "recovery owns hidden controls");
        assert!(matches!(tap(&mut s, &t, |s| s.completion_recovery.as_ref().unwrap().buttons[0].rect()), Action::None));
        assert!(!s.completion_failed && due(&store.settings()), "acknowledgment returns to setup, never completes it");
        assert!(matches!(tap(&mut s, &t, |s| s.finish.rect()), Action::None));
        draw(&mut s, &t);
        let (restarted, _) = setup(&store);
        assert_eq!(restarted.current(), Page::Welcome);
        assert_eq!((restarted.zones.selected, restarted.corner.on), (1, false));
        std::fs::remove_dir(blocked)?;
        assert!(matches!(tap(&mut s, &t, |s| s.completion_recovery.as_ref().unwrap().buttons[1].rect()), Action::Pop));
        let reopened = Store::at(dir.path().to_path_buf());
        assert!(!due(&reopened.settings()));
        assert_eq!(reopened.settings().tap_zones, TapZones::Mirrored);
        Ok(())
    }

    #[test]
    fn supported_fonts_fit_setup_actions_and_turning_guidance_in_both_orientations() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().join("data"));
        let font = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Literata-Regular.ttf");
        for serif in [false, true] {
            let mut text = TextRenderer::new();
            if serif {
                assert!(text.set_ui_font(Some(("Literata", &font))));
            }
            for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
                let mut s =
                    SetupScreen::build(&Theme::for_dpi(300), screen, store.clone(), Waker::new(|| {}), None, false);
                let base = Theme::for_dpi(300);
                let mut canvas = crate::gfx::Canvas::new(screen.w as u32, screen.h as u32);
                let mut icons = crate::gfx::IconRenderer::default();
                s.go(1);
                s.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &base, &mut vec![]));
                let t = &s.theme;
                let action = &s.add_folder;
                assert!(
                    text.width(&action.label, t.text(TypeRole::Label)) + t.px(44.) as f32 <= action.rect().w as f32
                );
                let segment = s.zones.segments().next().unwrap();
                for label in ["Standard", "Left-handed", "Halves"] {
                    assert!(text.width(label, t.body.size(t.px_f32(11.))) <= segment.w as f32);
                }
                for b in [&s.start, &s.next, &s.finish, &s.skip] {
                    assert!(text.width(&b.label, t.text(TypeRole::Label)) + t.px(24.) as f32 <= b.rect().w as f32);
                }
                assert!(s.switches.bottom() <= s.back.rect().y);
                assert!(s.sketch.bottom() <= s.back.rect().y);
                for message in [
                    "Back: the previous page.",
                    "Next: the next page.",
                    "Top Drawer: quick settings and reading tools.",
                    "Menu: contents, notes, text size and more.",
                    "Bookmark: marks the page, or removes its mark.",
                ] {
                    let h = text.measure(message, t.small, Some(s.caption.w as f32)).1.ceil() as i32;
                    assert!(h <= s.caption.h, "tap feedback must fit: {message}, height={h}, area={:?}", s.caption);
                }
                let wide = screen.w > screen.h;
                let ready_h = text
                    .measure(READY_EMPTY_GUIDANCE, t.body.size(t.px_f32(14.)).leading(1.5), Some(s.body.w as f32))
                    .1
                    .ceil() as i32;
                assert!(
                    ready_h <= t.px(if wide { 92. } else { 126. }),
                    "Ready guidance, serif={serif}, wide={wide}: {ready_h}"
                );
                let (intro, status) = s.koreader_areas(&mut text, t, "Waiting for the library scan…", "", false);
                assert_eq!(intro.w, status.w);
                assert!(intro.bottom() < status.y && status.bottom() <= s.body.bottom());
                let (main, note) = crate::screens::koreader_import::fullest_text();
                let (intro, area) = s.koreader_areas(&mut text, t, &main, note, true);
                assert!(s.body.contains_rect(&intro) && s.body.contains_rect(&area));
                assert!(area.bottom() + t.px(16. + 44.) <= s.body.bottom());
                let message = format!("{main}\n\n{note}");
                let page_h = area.h - t.px(44.);
                assert!(page_h > 0, "the existing status pager has a complete body above its footer");
                let pages = text.pages(&message, t.body, area.w, page_h);
                for page in &pages {
                    let h = text.measure(page.trim_end(), t.body, Some(area.w as f32)).1.ceil() as i32;
                    assert!(h <= page_h, "serif={serif}, wide={wide}, height={h}, budget={page_h}, page={page:?}");
                }
                assert_eq!(
                    pages.iter().flat_map(|page| page.split_whitespace()).collect::<Vec<_>>(),
                    message.split_whitespace().collect::<Vec<_>>(),
                    "long KOReader status/access notes remain fully reachable"
                );
                s.completion_failure(
                    "Setup completion couldn't be saved. Setup stays open. Previously saved preferences are kept.",
                );
                s.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &base, &mut vec![]));
                if let Ok(out) = std::env::var("I4FC_EVIDENCE") {
                    crate::gfx::save_gray_png(
                        &Path::new(&out).join(format!("setup-{}-{serif}.png", screen.w)),
                        screen.w as u32,
                        screen.h as u32,
                        canvas.gray_data(),
                    )?;
                }
                let v = s.completion_recovery.as_ref().unwrap();
                assert!(screen.contains_rect(&v.sheet.rect()));
                if wide {
                    assert_eq!(v.sheet.rect().w, s.theme.px(288.));
                    assert_eq!(v.sheet.rect().right(), screen.right());
                } else {
                    assert_eq!(v.sheet.rect().w, screen.w);
                    assert!(v.sheet.rect().y > screen.y);
                }
                assert!(v.areas[1].bottom() < v.buttons[0].rect().y);
                for b in &v.buttons {
                    assert!(
                        text.width(&b.label, s.theme.text(TypeRole::Label)) + s.theme.px(24.) as f32
                            <= b.rect().w as f32
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn conditional_steps_and_reference_progress_survive_rotation() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        for koreader in [false, true] {
            let t = Theme::for_dpi(300);
            let mut s = SetupScreen::build(&t, SCREEN, store.clone(), Waker::new(|| {}), None, koreader);
            let total = if koreader { 6 } else { 5 };
            assert_eq!(s.pages.len(), total);
            for page in 0..total {
                s.go(page);
                let mut state = RelayoutState::default();
                s.relayout_state(&mut state);
                let r = SetupScreen::resume(
                    &t,
                    Rect::new(0, 0, 1648, 1236),
                    store.clone(),
                    Waker::new(|| {}),
                    &state.setup.unwrap(),
                );
                assert_eq!((r.page, r.pages.len()), (page, total));
                assert_eq!(r.progress.bottom(), 1236);
                assert_eq!(r.progress.h, r.theme.px(3.));
            }
        }
        Ok(())
    }

    #[test]
    fn run_again_shows_current_values_and_stays_done() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let mut settings = store.settings();
        (settings.setup_done, settings.tap_zones, settings.bookmark_corner, settings.check_updates) =
            (true, TapZones::Mirrored, false, false);
        store.save_settings(&settings)?;
        let (mut s, t) = setup(&store);
        assert_eq!((s.zones.selected, s.corner.on, s.auto_check.on), (1, false, false));
        s.go(4);
        assert!(matches!(tap(&mut s, &t, |s| s.back.rect()), Action::None));
        assert!(matches!(tap(&mut s, &t, |s| s.skip.rect()), Action::Pop));
        assert!(store.settings().setup_done);
        Ok(())
    }

    #[test]
    fn your_page_saves_each_change_and_its_picker_takes_every_tap() -> anyhow::Result<()> {
        use crate::page_layout::BarItem;
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let (mut s, t) = setup(&store);
        s.go(3);
        assert_eq!(s.current(), Page::Layout);
        // Master and child use the shared Reader controls, saving each edit.
        let v = ReferenceViewport::new(SCREEN);
        let root_master = v.rect(302., 216., 42., 44.);
        tap(&mut s, &t, |_| root_master);
        assert!(!store.settings().page_layout.bottom.on);
        tap(&mut s, &t, |_| root_master);
        assert!(store.settings().page_layout.bottom.on);
        tap(&mut s, &t, |_| v.rect(16., 216., 200., 44.));
        assert!(s.layout.picker_open());
        tap(&mut s, &t, |_| v.rect(16., 217., 328., 28.));
        assert!(store.settings().page_layout.top.on, "child saves at once");
        assert_eq!(store.settings().page_layout.top.slots[0], Some(BarItem::BookTitle));
        Ok(())
    }

    #[test]
    fn from_koreader_shows_with_koreader_and_waits_for_the_chosen_folders() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let t = Theme::for_dpi(300);
        let store = Store::at(dir.path().join("data"));
        let without = SetupScreen::build(&t, SCREEN, store.clone(), Waker::new(|| {}), None, false);
        assert_eq!(without.pages.len(), 5, "no KOReader, no page");

        // A book in each folder; only the second has KOReader progress.
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let (first, second) = (dir.path().join("us/First"), dir.path().join("us/Second"));
        for (folder, name) in [(&first, "library2.epub"), (&second, "library3.epub")] {
            std::fs::create_dir_all(folder)?;
            std::fs::copy(fixtures.join(name), folder.join(name))?;
        }
        let sidecar = crate::koreader::metadata_path(&second.join("library3.epub")).unwrap();
        std::fs::create_dir_all(sidecar.parent().unwrap())?;
        std::fs::write(&sidecar, "return { last_xpointer = '/k', percent_finished = 0.5 }")?;
        store.save_library_folders(vec![first.clone()])?;

        let mut s = SetupScreen::build(&t, SCREEN, store.clone(), Waker::new(|| {}), None, true);
        assert_eq!(s.pages[4], Page::Koreader);
        // The Library page added the second folder.
        store.save_library_folders(vec![first, second])?;
        s.go(4);
        assert!(s.flow.is_none() && s.busy(), "waits for the library scan");
        let started = Instant::now();
        while s.flow.as_ref().is_none_or(|f| f.preview().is_none()) {
            assert!(started.elapsed().as_secs() < 20, "no preview");
            std::thread::sleep(std::time::Duration::from_millis(10));
            with_cx(&t, |cx| s.on_background(cx));
        }
        let preview = s.flow.as_ref().and_then(Flow::preview).unwrap();
        assert_eq!(preview.not_started, 1, "the second folder's book is in the scan");

        // Starting the import disables Skip, Back and Next until it finishes.
        assert!(s.skip.enabled && s.back.enabled && s.next.enabled);
        tap(&mut s, &t, |s| s.import.rect());
        assert!(s.importing());
        assert!(!s.skip.enabled && !s.back.enabled && !s.next.enabled);
        assert!(matches!(tap(&mut s, &t, |s| s.skip.rect()), Action::None));
        assert!(matches!(tap(&mut s, &t, |s| s.back.rect()), Action::None));
        assert!(matches!(tap(&mut s, &t, |s| s.next.rect()), Action::None));
        assert_eq!(s.current(), Page::Koreader);

        let started = Instant::now();
        while s.importing() {
            assert!(started.elapsed().as_secs() < 20, "import did not finish");
            std::thread::sleep(std::time::Duration::from_millis(10));
            with_cx(&t, |cx| s.on_background(cx));
        }
        assert!(s.skip.enabled && s.back.enabled && s.next.enabled);
        tap(&mut s, &t, |s| s.next.rect());
        assert_eq!(s.current(), Page::Ready);
        Ok(())
    }

    #[test]
    fn welcome_takes_the_untested_notice_and_marks_it_seen() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let model =
            DeviceModel { name: "Kindle X".into(), key: "Kindle X".into(), untested: true, ..Default::default() };
        let note = untested_note(&store, &model);
        assert_eq!(note, Some(untested::message(&model)));
        assert!(!untested::due(&store.settings(), &model), "no notice after setup");
        assert_eq!(untested_note(&store, &model), None);
        let tested = DeviceModel { untested: false, ..model };
        assert_eq!(untested_note(&store, &tested), None);
        Ok(())
    }
}
