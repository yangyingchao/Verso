//! Settings → Dictionaries & translation → Get dictionaries (also the
//! first row of Manage dictionaries): the packs of the signed dictionary
//! catalog (`dictionary::downloads`), searchable by English and native
//! language names and pair codes (`de-en`). Packs for the languages of the
//! library's books come first, most books first, then the others A–Z by
//! language. A row shows the pack's languages and size and its state:
//! Installed, Update, or how far an install got. Tapping one opens its
//! sheet: description, sizes, the large-download warning (from [`LARGE`]),
//! licence, attribution and source, and Install, Update, Remove or Stop.
//!
//! Opening the page fetches the catalog (Automatic Wi-Fi); the saved one
//! shows meanwhile, and offline with a line saying so. Jobs run on
//! `verso-dict-download`: the page only queues them and follows
//! `Status::revision`. Counting the books' languages reads every book's
//! state, so it runs on a short-lived thread.
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Instant;

use verso_update::Pack;

use crate::dictionary::downloads::{Downloads, InstallError, Status, Step};
use crate::dictionary::languages::{language_name, native_name, normalize_language};
use crate::dictionary::{
    sets::{DEFAULT, Set},
    worker::Worker,
};
use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::library::search::fold;
use crate::platform::{TextInput, Waker};
use crate::screens::update::release_date;
use crate::screens::{Action, EventCx, SEARCH_DEBOUNCE, Screen};
use crate::screens::{books::Details, dictionary::pagination::Navigation, settings::shell};
use crate::store::Store;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK2, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind, Keyboard, List, ListEvent, Pager, Row, TextField};
use crate::update::file_size;

/// Downloads of this many bytes or more warn first.
pub const LARGE: u64 = 100_000_000;
const BOOKS_HEADING: &str = "In your books’ languages";
const OTHERS_HEADING: &str = "Other languages";

/// Where a pack stands: from the catalog, `installed.json` and the queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowState {
    Available,
    Installed,
    /// Installed, and the catalog has another version.
    Update,
    /// Queued behind another pack's job.
    Waiting,
    /// Being installed, updated or removed.
    Working(Step),
}

/// Pack `id`'s state; `offered` is the catalog's entry for it.
pub fn row_state(id: &str, offered: Option<&Pack>, status: &Status) -> RowState {
    if let Some((working, step)) = &status.working
        && working == id
    {
        return RowState::Working(step.clone());
    }
    if status.queued.iter().any(|q| q.pack() == Some(id)) {
        return RowState::Waiting;
    }
    match status.installed.pack(id) {
        Some(installed) if offered.is_some_and(|p| p.version != installed.version) => RowState::Update,
        Some(_) => RowState::Installed,
        None => RowState::Available,
    }
}

/// The state on the right of a row; nothing for a pack that's only offered.
fn state_label(state: &RowState) -> Option<String> {
    Some(match state {
        RowState::Available => return None,
        RowState::Installed => "Installed".into(),
        RowState::Update => "Update".into(),
        RowState::Waiting => "Waiting".into(),
        RowState::Working(Step::Preparing) => "Preparing…".into(),
        RowState::Working(Step::Downloading { done, total }) => {
            format!("Downloading {}%", done * 100 / (*total).max(1))
        }
        RowState::Working(Step::Unpacking) => "Unpacking…".into(),
        RowState::Working(Step::Installing) => "Installing…".into(),
        RowState::Working(Step::Removing) => "Removing…".into(),
    })
}

pub fn is_large(pack: &Pack) -> bool {
    pack.download >= LARGE
}

/// `German → English`, `German` for a monolingual dictionary,
/// `English thesaurus`.
pub fn languages(pack: &Pack) -> String {
    let (from, to) = (&pack.languages.from, &pack.languages.to);
    match (from == to, pack.kind == "thesaurus") {
        (true, true) => format!("{} thesaurus", language_name(from)),
        (true, false) => language_name(from).to_owned(),
        _ => format!("{} → {}", language_name(from), language_name(to)),
    }
}

/// The words a pack is found by, folded: its name, the English and native
/// names of its languages, their codes and the pair code (`de-en`).
fn search_words(pack: &Pack) -> Vec<String> {
    let l = &pack.languages;
    let mut text = vec![pack.name.clone()];
    for code in [&l.from, &l.to] {
        text.push(language_name(code).to_owned());
        text.extend(native_name(code).map(str::to_owned));
        text.push(code.clone());
    }
    let mut words: Vec<String> = text
        .iter()
        .flat_map(|t| fold(t).split(|c: char| !c.is_alphanumeric()).map(str::to_owned).collect::<Vec<_>>())
        .filter(|w| !w.is_empty())
        .collect();
    words.push(format!("{}-{}", l.from, l.to));
    words
}

/// Every word typed starts one of the pack's words.
pub fn matches(pack: &Pack, query: &str) -> bool {
    let words = search_words(pack);
    fold(query)
        .split_whitespace()
        .map(|q| q.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|q| !q.is_empty())
        .all(|q| words.iter().any(|w| w.starts_with(q)))
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Heading(&'static str),
    /// An index into the packs.
    Pack(usize),
}

/// The packs `query` finds, in the page's order: those for
/// `book_languages` (most books first) under their heading, then the
/// others A–Z by language. Without packs for the books' languages there
/// are no headings.
pub fn arrange(packs: &[Pack], book_languages: &[String], query: &str) -> Vec<Item> {
    let rank = |p: &Pack| book_languages.iter().position(|l| *l == p.languages.from);
    // Within a language: its own dictionaries, then thesauri, then
    // translations, each by name.
    let key = |p: &Pack| {
        let l = &p.languages;
        (language_name(&l.from).to_owned(), l.from != l.to, language_name(&l.to).to_owned(), p.name.clone())
    };
    let (mut ours, mut others): (Vec<usize>, Vec<usize>) =
        (0..packs.len()).filter(|&i| matches(&packs[i], query)).partition(|&i| rank(&packs[i]).is_some());
    ours.sort_by_key(|&i| (rank(&packs[i]), key(&packs[i])));
    others.sort_by_key(|&i| key(&packs[i]));
    if ours.is_empty() {
        return others.into_iter().map(Item::Pack).collect();
    }
    let mut items = vec![Item::Heading(BOOKS_HEADING)];
    items.extend(ours.into_iter().map(Item::Pack));
    if !others.is_empty() {
        items.push(Item::Heading(OTHERS_HEADING));
        items.extend(others.into_iter().map(Item::Pack));
    }
    items
}

/// The catalog's packs, and installed packs it no longer lists (so they
/// can still be removed).
fn packs(status: &Status) -> Vec<Pack> {
    let mut packs: Vec<Pack> = status.catalog.as_ref().map_or_else(Vec::new, |c| c.packs.clone());
    for installed in &status.installed.packs {
        if !packs.iter().any(|p| p.id == installed.id) {
            packs.push(installed.clone());
        }
    }
    packs
}

/// The languages of the library's books, most books first: each book's
/// reliable detection, else its tag. Reads every book's state.
fn book_languages(store: &Store) -> Vec<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for book in store.library().books.iter().filter(|b| b.available) {
        let detected = store.book(&book.id).language;
        let code = normalize_language(&crate::library::language::resolve(&book.metadata.language, detected.as_ref()));
        if !code.is_empty() {
            *counts.entry(code).or_default() += 1;
        }
    }
    let mut languages: Vec<(String, usize)> = counts.into_iter().collect();
    languages.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    languages.into_iter().map(|(code, _)| code).collect()
}

/// A pack's licence, attribution and source, for its sheet and Manage
/// dictionaries' details.
pub fn credits(pack: &Pack) -> String {
    let attribution = pack.attribution.trim();
    let mut text = format!("Licence: {}.", pack.licence.trim_end_matches('.'));
    if !attribution.is_empty() {
        text.push(' ');
        text.push_str(attribution);
    }
    format!("{text} Source: {}", pack.source_url)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    query: String,
    first: usize,
    pack: Option<Pack>,
    detail_first: usize,
    destination: Option<(String, String)>,
    notice: Option<String>,
}
pub struct GetDictionaries {
    downloads: Arc<Downloads>,
    store: Store,
    worker: Worker,
    request: u64,
    sets: Vec<Set>,
    pending_install: Option<String>,
    navigation: Navigation,
    fit_error: bool,
    restore_first: Option<usize>,
    waker: Waker,
    screen: Rect,
    top: shell::Header,
    field: TextField,
    clear: crate::ui::widgets::IconButton,
    keyboard: Keyboard,
    status: Status,
    /// This Verso, for packs that need a newer one.
    app: verso_update::Version,
    packs: Vec<Pack>,
    book_languages: Vec<String>,
    /// The books' languages, while they're counted.
    counting: Option<Receiver<Vec<String>>>,
    /// What was typed when the list was arranged.
    query: String,
    items: Vec<Item>,
    /// When the list follows what's typed.
    debounce_at: Option<Instant>,
    list: List,
    list_rect: Rect,
    pager: Pager,
    note: Rect,
    sheet: Option<PackSheet>,
}

impl GetDictionaries {
    pub fn new(t: &Theme, screen: Rect, store: Store, waker: Waker) -> Self {
        let downloads = store.dictionary_downloads();
        downloads.fetch_catalog(&waker);
        let adapted = shell::theme(t, screen);
        let top = shell::Header::new("Get dictionaries", false, screen, &adapted);
        let worker = Worker::new(store.clone(), waker.clone());
        let request = worker.catalog(false);
        let mut keyboard = Keyboard::reference(&store.settings().keyboard_layouts, Some("Search"));
        keyboard.set_submit("Search");
        keyboard.place(screen, &adapted);
        keyboard.visible = false;
        let (tx, rx) = mpsc::channel();
        let (counter, wake) = (store.clone(), waker.clone());
        let spawned = std::thread::Builder::new().name("verso-book-languages".into()).spawn(move || {
            let _ = tx.send(book_languages(&counter));
            wake.wake();
        });
        if let Err(e) = &spawned {
            log::warn!("counting the books' languages: {e}");
        }
        let mut this = Self {
            status: downloads.status(),
            store: store.clone(),
            worker,
            request,
            sets: vec![],
            pending_install: None,
            navigation: Navigation::default(),
            fit_error: false,
            restore_first: None,
            app: crate::update::app_version(),
            downloads,
            waker,
            screen,
            top,
            field: TextField::contextual("Language or dictionary"),
            clear: crate::ui::widgets::IconButton::control(crate::gfx::Icon::Close),
            keyboard,
            packs: Vec::new(),
            book_languages: Vec::new(),
            counting: spawned.ok().map(|_| rx),
            query: String::new(),
            items: Vec::new(),
            debounce_at: None,
            list: List::new(Vec::new()),
            list_rect: Rect::default(),
            pager: Pager::new(1),
            note: Rect::default(),
            sheet: None,
        };
        this.reload(t);
        this
    }

    pub fn restore(t: &Theme, screen: Rect, store: Store, waker: Waker, resume: Resume) -> Self {
        let mut this = Self::new(t, screen, store, waker);
        this.query = resume.query.clone();
        this.field.edit(&TextInput::Insert(resume.query));
        this.items = arrange(&this.packs, &this.book_languages, &this.query);
        this.restore_first = Some(resume.first);
        if let Some(pack) = resume.pack {
            let mut details = this.pack_sheet(pack, t);
            details.rows.page = resume.detail_first;
            details.restore_first = Some(resume.detail_first);
            if let Some((id, name)) = resume.destination {
                details.destination_id = id;
                details.destination_name = name;
            }
            details.notice = resume.notice;
            this.sheet = Some(details);
        }
        this.place(t);
        this
    }
    fn resume(&self) -> Resume {
        Resume {
            query: self.query.clone(),
            first: self.list.first_index(),
            pack: self.sheet.as_ref().map(|s| s.pack.clone()),
            detail_first: self.sheet.as_ref().map_or(0, |s| s.rows.first_index()),
            destination: self.sheet.as_ref().map(|s| (s.destination_id.clone(), s.destination_name.clone())),
            notice: self.sheet.as_ref().and_then(|s| s.notice.clone()),
        }
    }
    /// The status again, and the list and an open sheet with it.
    fn reload(&mut self, t: &Theme) {
        self.status = self.downloads.status();
        self.packs = packs(&self.status);
        self.items = arrange(&self.packs, &self.book_languages, &self.query);
        if let Some(open) = &self.sheet {
            let id = open.pack.id.clone();
            let destination_id = open.destination_id.clone();
            let destination_name = open.destination_name.clone();
            let page = open.rows.page;
            let notice = open.notice.clone();
            self.sheet = self.packs.iter().find(|p| p.id == id).map(|pack| {
                let mut next = self.pack_sheet(pack.clone(), t);
                next.destination_id = destination_id;
                next.destination_name = destination_name;
                next.rows.page = page;
                next.notice = notice;
                next
            });
        }
        self.place(t);
    }

    fn state(&self, pack: &Pack) -> RowState {
        let offered = self.status.catalog.as_ref().and_then(|c| c.pack(&pack.id));
        row_state(&pack.id, offered, &self.status)
    }

    fn failure(&self, id: &str) -> Option<&InstallError> {
        self.status.failed.iter().find(|(f, _)| f == id).map(|(_, e)| e)
    }

    fn pack_sheet(&self, pack: Pack, t: &Theme) -> PackSheet {
        let state = self.state(&pack);
        let failure = self.failure(&pack.id).map(InstallError::plain);
        let too_new = self.too_new(&pack, &state);
        let mut details = PackSheet::new(t, self.screen, pack, state, failure, too_new);
        let (id, name) = destination(&self.sets, &details.pack.languages.from);
        details.destination_id = id;
        details.destination_name = if self.sets.is_empty() { "Checking…".into() } else { name };
        for (button, choice) in &mut details.buttons {
            if *choice == Choice::Install {
                button.enabled = !self.sets.is_empty() && self.downloads.available();
            } else if matches!(choice, Choice::Remove | Choice::Stop) {
                button.enabled = self.downloads.available();
            }
        }
        if !self.downloads.available() {
            details.notice = Some("Dictionary downloads are unavailable in this development build.".into());
        }
        details
    }

    /// The pack needs a newer Verso to install or update.
    fn too_new(&self, pack: &Pack, state: &RowState) -> bool {
        matches!(state, RowState::Available | RowState::Update) && pack.min_app > self.app
    }

    /// The field under the top bar, the list below it down to the keyboard
    /// or the pager, and the note at the bottom.
    fn place(&mut self, base: &Theme) {
        let adapted = shell::theme(base, self.screen);
        let t = &adapted;
        let s = self.screen;
        let c = Rect::new(s.x + t.px(16.), s.y + t.px(44.), s.w - t.px(32.), s.h - t.px(44.));
        shell::place_search(&mut self.field, &mut self.clear, s, t);
        let top = self.field_rect_bottom(t) + t.px(24.);
        let bottom = if self.keyboard.visible {
            self.keyboard.rect().y
        } else {
            self.note = Rect::new(c.x, s.bottom() - t.px(40.), c.w, t.px(40.));
            self.pager.place(Rect::new(c.x, self.note.y - t.px(44.), c.w, t.px(44.)), t);
            self.pager.rect().y
        };
        let rows: Vec<Row> = self
            .items
            .iter()
            .map(|item| match item {
                Item::Heading(label) => Row::new(*label).inert(),
                Item::Pack(i) => {
                    let pack = &self.packs[*i];
                    let row = Row::new(&pack.name)
                        .sub(format!("{} · {}", languages(pack), file_size(pack.download)))
                        .chevron();
                    let state = self.state(pack);
                    let failed = self.failure(&pack.id).is_some() && !matches!(state, RowState::Working(_));
                    match state_label(&state) {
                        _ if self.too_new(pack, &state) => row.value("Needs newer Verso"),
                        _ if failed => row.value("Failed"),
                        Some(label) => row.value(label),
                        None => row.value("Available"),
                    }
                }
            })
            .collect();
        // A held tap would open the sheet of whichever pack moved under it
        // when a background reply rearranges the list; a state label
        // changing in place (download progress) keeps it.
        let moved = rows.len() != self.list.rows.len()
            || rows.iter().zip(&self.list.rows).any(|(new, old)| new.label != old.label);
        if moved {
            self.list.cancel_press();
        }
        self.list.rows = rows;
        self.list_rect = Rect::new(c.x, top, c.w, (bottom - top).max(0));
        self.list.place(self.list_rect, t.px(76.), 0);
        self.pager.set(self.list.page, self.list.paging().pages());
        self.list.page = self.pager.page;
    }

    fn measure(&mut self, t: &Theme, text: &mut crate::gfx::TextRenderer) {
        let heights: Vec<_> = self
            .list
            .rows
            .iter()
            .zip(&self.items)
            .map(|(row, item)| {
                if matches!(item, Item::Heading(_)) {
                    return t.px(28.);
                }
                let w = self.list_rect.w - t.px(24.);
                let name = text.measure(&row.label, t.body, Some(w as f32)).1.ceil() as i32;
                let sub = row.sub.as_ref().map_or(0, |s| text.measure(s, t.small, Some(w as f32)).1.ceil() as i32);
                let status = row.value.as_ref().map_or(0, |s| text.measure(s, t.small, Some(w as f32)).1.ceil() as i32);
                (name + sub + status + t.px(16.)).max(t.px(76.))
            })
            .collect();
        self.fit_error = !self.list.place_lookup_rows(self.list_rect, heights);
        if !self.items.is_empty()
            && let Some(index) = self.restore_first.take()
        {
            self.list.page = self.list.page_of_index(index);
        }
        self.pager.set(self.list.page, self.list.page_count());
    }
    fn draw_rows(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        if self.fit_error {
            cx.paragraph("This catalog record is too tall to display here.", t.small, self.list_rect, HAlign::Left);
            return;
        }
        for (i, r) in self.list.visible() {
            let row = &self.list.rows[i];
            if matches!(self.items[i], Item::Heading(_)) {
                shell::heading(&row.label, r, cx);
                continue;
            }
            let w = r.w - t.px(24.);
            let mut y = r.y + t.px(8.);
            for (value, style) in std::iter::once((&row.label, t.body))
                .chain(row.sub.as_ref().map(|s| (s, t.small.gray(INK2))))
                .chain(row.value.as_ref().map(|s| (s, t.small.gray(INK2))))
            {
                let h = cx.text.measure(value, style, Some(w as f32)).1.ceil() as i32;
                cx.paragraph(value, style, Rect::new(r.x, y, w, h), HAlign::Left);
                y += h;
            }
            cx.icon(
                crate::gfx::Icon::ChevronRight,
                Rect::new(r.right() - t.px(16.), r.y, t.px(16.), r.h),
                t.px(12.),
                crate::ui::theme::INK,
            );
            cx.hline(r.bottom(), r.x, r.right(), t.hairline, crate::ui::theme::RULE);
        }
    }
    fn field_rect_bottom(&self, t: &Theme) -> i32 {
        self.screen.y + t.px(88.)
    }

    /// The list for what's typed now.
    fn apply(&mut self, t: &Theme) {
        self.debounce_at = None;
        if self.field.value() != self.query {
            self.query = self.field.value().to_owned();
            self.items = arrange(&self.packs, &self.book_languages, &self.query);
            self.list.page = 0;
            self.pager.page = 0;
            self.place(t);
        }
    }

    fn edit(&mut self, input: &TextInput, cx: &mut EventCx) {
        match input {
            TextInput::Submit | TextInput::Dismiss => {
                (self.keyboard.visible, self.field.focused) = (false, false);
                self.apply(cx.theme);
                self.place(cx.theme);
            }
            TextInput::Clear if self.field.edit(input) => self.apply(cx.theme),
            _ if self.field.edit(input) => self.debounce_at = Some(cx.now + SEARCH_DEBOUNCE),
            _ => {}
        }
        cx.redraw();
    }

    /// The line at the bottom: the catalog fetch, or what the page does.
    fn note_text(&self) -> String {
        if !self.downloads.available() {
            return "Dictionary downloads are unavailable in this development build.".into();
        }
        let s = &self.status;
        match (&s.catalog, &s.catalog_error) {
            (None, _) if s.fetching => "Getting the list of dictionaries…".into(),
            (None, Some(error)) => error.plain(),
            (Some(catalog), Some(error)) if !s.fresh => {
                format!("Showing the list from {}. {}", release_date(&catalog.generated), error.plain())
            }
            _ if s.fetching => "Checking for new dictionaries…".into(),
            _ => "Dictionaries install in the background and are ready at once. Tap one for details.".into(),
        }
    }

    /// Takes the books' languages once they're counted.
    fn receive_languages(&mut self, t: &Theme) -> bool {
        let Some(rx) = &self.counting else { return false };
        match rx.try_recv() {
            Ok(languages) => {
                self.counting = None;
                self.book_languages = languages;
                self.items = arrange(&self.packs, &self.book_languages, &self.query);
                self.place(t);
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.counting = None;
                false
            }
        }
    }

    /// A toast when a job this page shows ended well.
    fn finished(&self, before: &Status, cx: &mut EventCx) {
        let Some((id, step)) = &before.working else { return };
        if self.status.working.as_ref().is_some_and(|(w, _)| w == id) || self.failure(id).is_some() {
            return;
        }
        let Some(pack) = self.packs.iter().find(|p| &p.id == id).or_else(|| before.installed.pack(id)) else {
            return;
        };
        let installed = self.status.installed.pack(id).is_some();
        match step {
            Step::Removing if !installed => cx.toast(format!("Removed {}", pack.name), None),
            Step::Removing => {}
            _ if installed => cx.toast(format!("{} is ready", pack.name), None),
            _ => {}
        }
    }
}

impl Screen for GetDictionaries {
    fn settings_layer(&self) -> crate::screens::SettingsLayer {
        crate::screens::SettingsLayer::Page
    }
    fn notice_context(&self) -> u64 {
        crate::ui::widgets::toast::context((
            &self.query,
            self.request,
            self.pager.pages,
            self.navigation.notice_context(),
            self.status.revision,
            self.sheet
                .as_ref()
                .map(|s| (&s.pack.id, s.pager.page, s.pager.pages, s.navigation.notice_context(), s.remove.is_some())),
        ))
    }

    fn can_relayout(&self) -> bool {
        self.pending_install.is_none()
            && !self.keyboard.visible
            && !self.navigation.active()
            && self.sheet.as_ref().is_none_or(|s| s.details.is_none() && s.remove.is_none() && !s.navigation.active())
    }
    fn can_auto_turn(&self) -> bool {
        self.can_relayout()
    }
    fn relayout_state(&self, state: &mut crate::screens::RelayoutState) {
        state.settings.push(crate::screens::settings::SettingsScreen::DictionaryCatalog(Box::new(self.resume())));
    }
    fn name(&self) -> &'static str {
        "Get dictionaries"
    }

    fn draw(&mut self, original: &mut DrawCx) {
        let t = shell::theme(original.theme, self.screen);
        let mut hints = vec![];
        let mut cx = DrawCx::new(original.canvas, original.text, original.icons, &t, &mut hints);
        cx.battery = original.battery;
        if let Some(details) = &mut self.sheet {
            details.draw(&mut cx);
        } else {
            self.measure(&t, cx.text);
            self.top.draw(&mut cx);
            shell::draw_search(&self.field, &self.clear, self.screen, &mut cx);
            cx.line(
                &format!("{} results", self.items.iter().filter(|i| matches!(i, Item::Pack(_))).count()),
                t.small.gray(INK2),
                Rect::new(self.list_rect.x, self.field_rect_bottom(&t) + t.px(4.), self.list_rect.w, t.px(16.)),
                HAlign::Left,
            );
            self.draw_rows(&mut cx);
            if self.items.is_empty() {
                cx.paragraph(
                    if !self.query.trim().is_empty() && !self.packs.is_empty() {
                        "No dictionaries match"
                    } else if self.status.fetching {
                        "Loading dictionaries…"
                    } else {
                        "No dictionaries to show"
                    },
                    t.body.gray(INK2),
                    self.list_rect,
                    HAlign::Left,
                );
            }
            if self.keyboard.visible {
                self.keyboard.draw(&mut cx);
            } else {
                self.navigation.draw(&self.pager, self.pager.rect(), self.screen, &mut cx);
                cx.paragraph(&self.note_text(), t.small.gray(INK2), self.note, HAlign::Left);
            }
        }
        for hint in hints {
            original.hint(hint.rect, hint.mode);
        }
    }

    /// Swipes page under the keyboard too, so the buttons do.
    fn on_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) -> Action {
        if let Some(open) = &mut self.sheet {
            if let Some(confirm) = &mut open.remove {
                confirm.key(key, cx);
                return Action::None;
            }
            if let Some(details) = &mut open.details {
                details.on_key(key, cx);
            } else if open.remove.is_none()
                && let Some(page) = open.pager.on_key(key)
            {
                open.rows.page = page;
                cx.redraw();
            }
        } else if let Some(page) = self.pager.on_key(key) {
            self.list.page = page;
            cx.redraw();
        }
        Action::None
    }

    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        cx.redraw();
        let t = cx.theme;
        if let Some(open) = &mut self.sheet {
            let Some(choice) = open.on_gesture(&g, cx, self.store.settings().pagination_swipe) else {
                return Action::None;
            };
            let id = open.pack.id.clone();
            if choice == Choice::Install {
                self.pending_install = Some(id);
                self.request = self.worker.catalog(false);
                if let Some(open) = &mut self.sheet {
                    open.notice = Some("Checking destination set…".into());
                    for (button, choice) in &mut open.buttons {
                        if *choice == Choice::Install {
                            button.enabled = false;
                        }
                    }
                }
                return Action::None;
            }
            self.sheet = None;
            match choice {
                Choice::Close => {}
                Choice::CloseSettings => return Action::CloseSettings,
                Choice::Install => unreachable!(),
                Choice::Remove => self.downloads.remove(&id, &self.waker),
                Choice::Stop => self.downloads.cancel(&id),
            }
            self.reload(t);
            return Action::None;
        }
        if self.keyboard.visible
            && let Some(input) = self.keyboard.on_gesture_inside(&g, &shell::theme(t, self.screen))
        {
            if let Some(input) = input {
                self.edit(&input, cx);
            }
            self.place(t);
            return Action::None;
        }
        if let Some(action) = self.top.on_gesture(&g) {
            return action;
        }
        if !self.field.value().is_empty() && self.clear.on_gesture(&g) {
            self.edit(&TextInput::Clear, cx);
            (self.keyboard.visible, self.field.focused) = (true, true);
            self.place(t);
            return Action::None;
        }
        if self.field.on_gesture(&g) {
            (self.keyboard.visible, self.field.focused) = (true, true);
            self.place(t);
            return Action::None;
        }
        if self.navigation.gesture(
            &g,
            &mut self.pager,
            self.list_rect,
            self.screen,
            self.store.settings().pagination_swipe,
            cx,
        ) {
            self.list.page = self.pager.page;
            return Action::None;
        }
        if self.fit_error {
            return Action::None;
        }
        if let Some(ListEvent::Tapped(i)) = self.list.on_gesture(&g)
            && let Some(Item::Pack(p)) = self.items.get(i)
        {
            (self.keyboard.visible, self.field.focused) = (false, false);
            self.sheet = Some(self.pack_sheet(self.packs[*p].clone(), t));
            self.place(t);
        }
        Action::None
    }

    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if let Some(details) = &mut self.sheet {
            if let Some(confirm) = &mut details.remove {
                if confirm.input(input, cx) {
                    details.remove = None;
                }
                cx.redraw();
                return true;
            }
            let (handled, message) = details.navigation.text(input, &mut details.pager, cx.now);
            details.rows.page = details.pager.page;
            if let Some(message) = message {
                cx.contextual_toast(message, None);
            }
            if handled {
                cx.redraw();
            }
            return handled;
        }
        if !self.field.focused {
            let (handled, message) = self.navigation.text(input, &mut self.pager, cx.now);
            self.list.page = self.pager.page;
            if let Some(message) = message {
                cx.contextual_toast(message, None);
            }
            if handled {
                cx.redraw();
            }
            return handled;
        }
        self.edit(input, cx);
        true
    }

    fn deadline(&self) -> Option<Instant> {
        [
            self.debounce_at,
            self.navigation.deadline(),
            self.sheet.as_ref().and_then(|s| s.navigation.deadline()),
            self.sheet.as_ref().and_then(|s| s.remove.as_ref().and_then(|c| c.deadline())),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if let Some(details) = &mut self.sheet
            && let Some(confirm) = &mut details.remove
        {
            confirm.tick(cx);
        }
        if self.navigation.tick(&mut self.pager, cx.now) {
            self.list.page = self.pager.page;
            cx.redraw();
        }
        if let Some(details) = &mut self.sheet
            && details.navigation.tick(&mut details.pager, cx.now)
        {
            details.rows.page = details.pager.page;
            cx.redraw();
        }
        if self.debounce_at.is_some_and(|at| cx.now >= at) {
            self.apply(cx.theme);
            cx.redraw();
        }
        Action::None
    }

    fn on_background(&mut self, cx: &mut EventCx) {
        if let Some(reply) = self.worker.receive()
            && reply.id == self.request
        {
            self.sets = reply.sets;
            if let Some(id) = self.pending_install.take() {
                if let Some(open) = &mut self.sheet
                    && open.pack.id == id
                {
                    for (button, choice) in &mut open.buttons {
                        if *choice == Choice::Install {
                            button.enabled = self.downloads.available();
                        }
                    }
                    if open.review_destination(&self.sets) {
                        open.rows.page = 0;
                    } else if reply.save_error.is_some() || reply.change_error.is_some() {
                        open.notice = Some(
                            "Dictionary preferences need attention. Review Dictionaries before installing.".into(),
                        );
                    } else {
                        self.downloads.install(&id, cx.battery, &self.waker);
                        open.notice = None;
                    }
                }
            } else if let Some(open) = &mut self.sheet {
                let (id, name) = destination(&self.sets, &open.pack.languages.from);
                open.destination_id = id;
                open.destination_name = name;
                for (button, choice) in &mut open.buttons {
                    if *choice == Choice::Install {
                        button.enabled = self.downloads.available();
                    }
                }
            }
            cx.redraw();
        }
        if self.receive_languages(cx.theme) {
            cx.redraw();
        }
        if self.downloads.revision() != self.status.revision {
            let before = std::mem::take(&mut self.status);
            self.reload(cx.theme);
            self.finished(&before, cx);
            cx.redraw();
        }
    }

    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        let r = shell::rect_json;
        serde_json::json!({"screen":"Get dictionaries","service_available":self.downloads.available(),"query":self.query,"cached":self.status.catalog.is_some(),"fresh":self.status.fresh,"fetching":self.status.fetching,"note":self.note_text(),"page":self.pager.page+1,"pages":self.pager.pages,"fit_error":self.fit_error,"search":r(self.field.rect()),"clear":(!self.field.value().is_empty()).then(||r(self.clear.rect())),"keyboard":self.keyboard.visible,"focused":self.field.focused,"result_count":self.items.iter().filter(|i|matches!(i,Item::Pack(_))).count(),"rows":self.list.visible().map(|(i,rect)|serde_json::json!({"index":i,"label":self.list.rows[i].label,"status":self.list.rows[i].value,"rect":r(rect)})).collect::<Vec<_>>(),"details":self.sheet.as_ref().map(|s|serde_json::json!({"pack":s.pack.id,"destination":s.destination_name,"destination_rect":r(s.destination_rect),"notice":s.notice,"page":s.pager.page+1,"pages":s.pager.pages,"fit_error":s.fit_error,"rows":s.rows.visible().map(|(i,rect)|serde_json::json!({"index":i,"label":s.rows.rows[i].label,"sub":s.rows.rows[i].sub,"rect":r(rect)})).collect::<Vec<_>>(),"buttons":s.buttons.iter().map(|(b,_)|serde_json::json!({"label":b.label,"enabled":b.enabled,"rect":r(b.rect()),"hit":r(b.hit_rect())})).collect::<Vec<_>>()}))})
    }
    /// Scripted screenshots wait for the catalog, the books' languages and
    /// the list to follow what's typed.
    fn busy(&self) -> bool {
        self.status.fetching || self.counting.is_some() || self.debounce_at.is_some() || self.pending_install.is_some()
    }
}

/// What a sheet's button asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Close,
    CloseSettings,
    Install,
    Remove,
    /// Cancel a queued or running install.
    Stop,
}

/// Effective language routing comes from the authoritative dictionary preferences.
fn destination(sets: &[Set], language: &str) -> (String, String) {
    let language = normalize_language(language);
    sets.iter()
        .find(|s| s.id != DEFAULT && s.languages.contains(&language))
        .or_else(|| sets.iter().find(|s| s.id == DEFAULT))
        .map_or((DEFAULT.into(), "Default".into()), |s| (s.id.clone(), s.name.clone()))
}

#[derive(Clone, Copy)]
enum RecordKind {
    Title,
    Description,
    Fact,
    License,
}

/// Fullscreen pack details; leaving this view never cancels native background jobs.
pub struct PackSheet {
    header: shell::Header,
    screen: Rect,
    pack: Pack,
    message: String,
    credits: String,
    rows: List,
    record_kinds: Vec<RecordKind>,
    label_width: i32,
    pager: Pager,
    navigation: Navigation,
    buttons: Vec<(Button, Choice)>,
    destination_id: String,
    destination_name: String,
    destination_rect: Rect,
    notice_rect: Rect,
    notice: Option<String>,
    details: Option<Details>,
    remove: Option<crate::screens::dictionaries::confirm::Confirmation<()>>,
    fit_error: bool,
    restore_first: Option<usize>,
}
impl PackSheet {
    fn title_style(t: &Theme) -> crate::gfx::TextStyle {
        t.title.size(t.px_f32(17.)).leading(24. / 17.)
    }
    fn new(base: &Theme, screen: Rect, pack: Pack, state: RowState, failure: Option<String>, too_new: bool) -> Self {
        let t = shell::theme(base, screen);
        let mut message = String::new();
        if !pack.description.trim().is_empty() {
            message.push_str(pack.description.trim());
        }
        if is_large(&pack) {
            if !message.is_empty() {
                message.push_str("\n\n");
            }
            message.push_str(&format!(
                "A large download: {}, and {} once installed. Connect the charger first.",
                file_size(pack.download),
                file_size(pack.unpacked)
            ));
        }
        if too_new {
            message.push_str(&format!("\n\nIt needs Verso {} or newer. Open Updates before installing.", pack.min_app));
        }
        if let Some(failure) = failure.filter(|_| !matches!(state, RowState::Working(_))) {
            message.push_str("\n\n");
            message.push_str(&failure);
        }
        if let Some(label) = state_label(&state).filter(|_| matches!(state, RowState::Waiting | RowState::Working(_))) {
            if !message.is_empty() {
                message.push_str("\n\n");
            }
            message.push_str(&label);
        }
        let choices: &[(&str, ButtonKind, Choice)] = match state {
            RowState::Available if too_new => &[],
            RowState::Update if too_new => &[("Remove", ButtonKind::Secondary, Choice::Remove)],
            RowState::Available => &[("Install", ButtonKind::Primary, Choice::Install)],
            RowState::Installed => &[("Remove", ButtonKind::Secondary, Choice::Remove)],
            RowState::Update => {
                &[("Remove", ButtonKind::Secondary, Choice::Remove), ("Update", ButtonKind::Primary, Choice::Install)]
            }
            RowState::Waiting | RowState::Working(Step::Preparing | Step::Downloading { .. } | Step::Unpacking) => {
                &[("Stop", ButtonKind::Secondary, Choice::Stop)]
            }
            RowState::Working(Step::Installing | Step::Removing) => &[],
        };
        let w = screen.w - t.px(32.);
        let buttons = choices.iter().map(|(label, kind, choice)| (Button::control(*label, *kind), *choice)).collect();
        let mut pager = Pager::new(1);
        pager.place(Rect::new(screen.x + t.px(16.), screen.bottom() - t.px(88.), w, t.px(44.)), &t);
        Self {
            header: shell::Header::new("Dictionary pack details", false, screen, &t),
            screen,
            credits: credits(&pack),
            pack,
            message,
            rows: List::new(vec![]),
            record_kinds: vec![],
            label_width: 0,
            pager,
            navigation: Navigation::default(),
            buttons,
            destination_id: DEFAULT.into(),
            destination_name: "Default".into(),
            destination_rect: Rect::default(),
            notice_rect: Rect::default(),
            notice: None,
            details: None,
            remove: None,
            fit_error: false,
            restore_first: None,
        }
    }
    /// Revalidate a disclosed destination before a native job can be queued.
    fn review_destination(&mut self, sets: &[Set]) -> bool {
        let (id, name) = destination(sets, &self.pack.languages.from);
        let changed = id != self.destination_id || name != self.destination_name;
        self.destination_id = id;
        self.destination_name = name;
        if changed {
            self.notice = Some("Destination changed. Review the destination set, then choose Install again.".into());
        }
        changed
    }
    fn measure(&mut self, t: &Theme, text: &mut crate::gfx::TextRenderer) {
        let width = self.screen.w - t.px(32.);
        let x = self.screen.x + t.px(16.);
        let bottom = self.screen.bottom() - t.px(12.);
        let actions_h = if self.buttons.is_empty() { 0 } else { t.px(44.) };
        let mut action_x = x;
        for (button, _) in &mut self.buttons {
            action_x += shell::place_action(button, action_x, bottom - actions_h, t, text) + t.px(8.);
        }
        let notice_h =
            self.notice.as_ref().map_or(0, |s| text.measure(s, t.small, Some(width as f32)).1.ceil() as i32 + t.px(8.));
        self.notice_rect = Rect::new(x, bottom - actions_h - notice_h, width, notice_h);
        let destination_h = (text.measure(&self.destination_name, t.body, Some((width - t.px(120.)) as f32)).1.ceil()
            as i32
            + t.px(16.))
        .max(t.px(44.));
        self.destination_rect = Rect::new(x, self.notice_rect.y - destination_h, width, destination_h);
        self.pager.place(Rect::new(x, self.destination_rect.y - t.px(44.), width, t.px(44.)), t);
        let area = Rect::new(x, self.screen.y + t.px(44.), width, self.pager.rect().y - self.screen.y - t.px(44.));
        let capacity = area.h.max(t.px(44.));
        self.label_width = ["Language", "Download", "Installed size", "Version", "Compatibility"]
            .iter()
            .map(|label| text.width(label, t.body).ceil() as i32)
            .max()
            .unwrap_or(0)
            .min(width * 2 / 5);
        let mut rows = Vec::new();
        let mut kinds = Vec::new();
        // Narrative text can span measured pages; individual dictionary/resource
        // rows remain whole. Every title/description byte stays reviewable.
        for title in text.pages(&self.pack.name, Self::title_style(t), width, capacity - t.px(20.)) {
            rows.push(Row::new(title).inert());
            kinds.push(RecordKind::Title);
        }
        if !self.message.trim().is_empty() {
            for description in text.pages(self.message.trim(), t.body, width, capacity - t.px(12.)) {
                rows.push(Row::new("").sub(description).inert());
                kinds.push(RecordKind::Description);
            }
        }
        let known = |s: &str| if s.trim().is_empty() { "Not provided".to_owned() } else { s.to_owned() };
        let size = |n| if n == 0 { "Not provided".into() } else { file_size(n) };
        let language = languages(&self.pack);
        let codes = if self.pack.languages.from == self.pack.languages.to {
            self.pack.languages.from.clone()
        } else {
            format!("{}–{}", self.pack.languages.from, self.pack.languages.to)
        };
        let language = if language == codes { language } else { format!("{language} · {codes}") };
        let facts = [
            ("Language", language),
            ("Download", size(self.pack.download)),
            ("Installed size", size(self.pack.unpacked)),
            (
                "License & source",
                format!(
                    "{}\n{}\n{}",
                    known(&self.pack.licence),
                    known(&self.pack.attribution),
                    known(&self.pack.source_url)
                ),
            ),
            ("Version", known(&self.pack.version)),
            ("Compatibility", format!("Requires Verso {} or newer", self.pack.min_app)),
        ];
        for (label, value) in facts {
            let license = label == "License & source";
            let (value_width, value_height) = if license {
                (width - t.px(24.), capacity - t.px(36.))
            } else {
                (width - self.label_width - t.px(12.), capacity - t.px(16.))
            };
            for value in text.pages(&value, t.body, value_width, value_height) {
                let mut row = Row::new(label).sub(value);
                if license {
                    row = row.chevron();
                } else {
                    row = row.inert();
                }
                rows.push(row);
                kinds.push(if license { RecordKind::License } else { RecordKind::Fact });
            }
        }
        self.rows.rows = rows;
        self.record_kinds = kinds;
        let heights: Vec<_> = self
            .rows
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let h = |text: &mut crate::gfx::TextRenderer, value: &str, style, w| {
                    text.measure(value, style, Some(w as f32)).1.ceil() as i32
                };
                let value = row.sub.as_deref().unwrap_or("");
                match self.record_kinds[i] {
                    RecordKind::Title => h(text, &row.label, Self::title_style(t), width) + t.px(20.),
                    RecordKind::Description => h(text, value, t.body, width) + t.px(12.),
                    RecordKind::Fact => (h(text, &row.label, t.body, self.label_width).max(h(
                        text,
                        value,
                        t.body,
                        width - self.label_width - t.px(12.),
                    )) + t.px(16.))
                    .max(t.px(44.)),
                    RecordKind::License => {
                        h(text, &row.label, t.section, width - t.px(24.))
                            + h(text, value, t.body, width - t.px(24.))
                            + t.px(16.)
                    }
                }
            })
            .collect();
        let area = if heights.iter().sum::<i32>() <= area.h + t.px(44.) {
            Rect { h: area.h + t.px(44.), ..area }
        } else {
            area
        };
        self.fit_error = !self.rows.place_lookup_rows(area, heights);
        if let Some(index) = self.restore_first.take() {
            self.rows.page = self.rows.page_of_index(index);
        }
        self.pager.set(self.rows.page, self.rows.page_count());
    }
    fn record_parts<'a>(
        &'a self,
        i: usize,
        r: Rect,
        t: &Theme,
        text: &mut crate::gfx::TextRenderer,
    ) -> Vec<(&'a str, crate::gfx::TextStyle, Rect, HAlign)> {
        let row = &self.rows.rows[i];
        let value = row.sub.as_deref().unwrap_or("");
        match self.record_kinds[i] {
            RecordKind::Title => vec![(
                &row.label,
                Self::title_style(t),
                Rect::new(r.x, r.y + t.px(16.), r.w, r.h - t.px(20.)),
                HAlign::Left,
            )],
            RecordKind::Description => {
                vec![(value, t.body, Rect::new(r.x, r.y + t.px(4.), r.w, r.h - t.px(12.)), HAlign::Left)]
            }
            RecordKind::Fact => vec![
                (&row.label, t.body, Rect::new(r.x, r.y + t.px(8.), self.label_width, r.h - t.px(16.)), HAlign::Left),
                (
                    value,
                    t.body.gray(INK2),
                    Rect::new(
                        r.x + self.label_width + t.px(12.),
                        r.y + t.px(8.),
                        r.w - self.label_width - t.px(12.),
                        r.h - t.px(16.),
                    ),
                    HAlign::Right,
                ),
            ],
            RecordKind::License => {
                let width = r.w - t.px(24.);
                let h = text.measure(&row.label, t.section, Some(width as f32)).1.ceil() as i32;
                vec![
                    (&row.label, t.section, Rect::new(r.x, r.y + t.px(8.), width, h), HAlign::Left),
                    (value, t.body, Rect::new(r.x, r.y + t.px(8.) + h, width, r.h - h - t.px(16.)), HAlign::Left),
                ]
            }
        }
    }
    fn draw(&mut self, cx: &mut DrawCx) {
        self.measure(cx.theme, cx.text);
        let t = cx.theme;
        self.header.draw(cx);
        if self.fit_error {
            cx.paragraph("This pack record is too tall to display here.", t.small, self.rows.body_rect(), HAlign::Left);
        } else {
            for (i, r) in self.rows.visible() {
                for (value, style, rect, align) in self.record_parts(i, r, t, cx.text) {
                    cx.paragraph(value, style, rect, align);
                }
                if matches!(self.record_kinds[i], RecordKind::Fact | RecordKind::License) {
                    cx.hline(r.bottom(), r.x, r.right(), t.hairline, crate::ui::theme::RULE);
                }
                if matches!(self.record_kinds[i], RecordKind::License) {
                    cx.icon(
                        crate::gfx::Icon::ChevronRight,
                        Rect::new(r.right() - t.px(16.), r.y, t.px(16.), r.h),
                        t.px(12.),
                        crate::ui::theme::INK,
                    );
                }
            }
        }
        self.navigation.draw(&self.pager, self.pager.rect(), self.screen, cx);
        let r = self.destination_rect;
        cx.line("Destination set", t.body, Rect { w: t.px(108.), ..r }, HAlign::Left);
        cx.paragraph(
            &self.destination_name,
            t.body,
            Rect::new(r.x + t.px(112.), r.y + t.px(8.), r.w - t.px(120.), r.h - t.px(16.)),
            HAlign::Right,
        );
        if let Some(notice) = &self.notice {
            cx.paragraph(notice, t.small.gray(INK2), self.notice_rect, HAlign::Left);
        }
        for (button, _) in &self.buttons {
            button.draw_with_style(cx, t.body.weight(crate::gfx::Weight::SemiBold));
        }
        if let Some(details) = &mut self.details {
            details.draw(cx);
        }
        if let Some(confirm) = &mut self.remove {
            confirm.draw(cx);
        }
    }
    fn on_gesture(&mut self, g: &Gesture, cx: &mut EventCx, mode: crate::store::PaginationSwipe) -> Option<Choice> {
        if let Some(confirm) = &mut self.remove {
            return match confirm.gesture(g, cx, mode) {
                Some(true) => {
                    self.remove = None;
                    Some(Choice::Remove)
                }
                Some(false) => {
                    self.remove = None;
                    None
                }
                None => None,
            };
        }
        if let Some(details) = &mut self.details {
            if details.on_gesture(g, cx) {
                self.details = None;
            }
            return None;
        }
        if let Some(action) = self.header.on_gesture(g) {
            return Some(if matches!(action, Action::CloseSettings) { Choice::CloseSettings } else { Choice::Close });
        }
        if self.navigation.gesture(g, &mut self.pager, self.rows.body_rect(), self.screen, mode, cx) {
            self.rows.page = self.pager.page;
            return None;
        }
        if !self.fit_error
            && let Some(ListEvent::Tapped(i)) = self.rows.on_gesture(g)
            && matches!(self.record_kinds[i], RecordKind::License)
        {
            self.details = Some(Details::from_text(cx.theme, self.screen, "License & source", self.credits.clone()));
            return None;
        }
        let choice = self.buttons.iter_mut().find_map(|(b, c)| b.on_gesture(g).then_some(*c));
        if choice == Some(Choice::Remove) {
            self.remove = Some(crate::screens::dictionaries::confirm::Confirmation::new(
                cx.theme,
                self.screen,
                (),
                "Remove dictionary pack",
                format!(
                    "Remove {}? Dictionary preferences in every set are retained for a later reinstall.",
                    self.pack.name
                ),
            ));
            return None;
        }
        choice
    }
}

/// The fullscreen owner checks reference targets and every measured metadata record.
#[cfg(test)]
pub(super) fn fit_samples(
    base: &Theme,
    screen: Rect,
    text: &mut crate::gfx::TextRenderer,
) -> Vec<crate::ui::fit::Parts> {
    let t = shell::theme(base, screen);
    let pack = tests::pack("en-wiktionary", "en", "en", 180_000_000);
    let mut samples = vec![];
    for state in [RowState::Update, RowState::Installed] {
        let mut details = PackSheet::new(base, screen, pack.clone(), state, None, false);
        details.measure(&t, text);
        for page in 0..details.rows.page_count() {
            details.rows.page = page;
            let mut parts = crate::ui::fit::Parts::new(
                "Dictionary pack details",
                screen,
                details.buttons.iter().map(|(b, _)| b.hit_rect()),
            )
            .reference(16., 16., 44.);
            let r = details.destination_rect;
            let width = r.w - t.px(120.);
            parts = parts.body(
                Rect::new(r.x + t.px(112.), r.y + t.px(8.), width, r.h - t.px(16.)),
                text.measure(&details.destination_name, t.body, Some(width as f32)).1.ceil() as i32,
            );
            for (i, r) in details.rows.visible() {
                for (value, style, rect, _) in details.record_parts(i, r, &t, text) {
                    parts = parts.body(rect, text.measure(value, style, Some(rect.w as f32)).1.ceil() as i32);
                }
            }
            samples.push(parts);
        }
    }
    samples
}

#[cfg(test)]
mod tests;
