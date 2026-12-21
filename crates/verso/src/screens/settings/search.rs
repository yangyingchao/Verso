//! Settings Search indexes actual visible page rows through the six-root registry.
//! Source-page capability gates are authoritative; there is no hidden-child or
//! PageId::ALL fallback. Reader-only and removed legacy editors are excluded.
//! Folded name/keyword prefix matches retain native ranking. A result opens its
//! actual owning page with a marked row; Back retains query and collection page.
//! The shared text keyboard and Universal Pagination own their respective touches;
//! visible results remain selectable while typing. Rotation snapshots query/page.
use std::time::Instant;

use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::library::search::fold;
use crate::platform::TextInput;
use crate::screens::{Action, EventCx, RelayoutState, SEARCH_DEBOUNCE, Screen};
use crate::store::Store;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK2, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Keyboard, List, ListEvent, TextField, list};

use super::model::RowId;
use super::{Env, PageId, SettingsScreen};

/// The keyboard in the settings' layouts, its submit key Done.
fn keyboard(t: &Theme, screen: Rect, env: &Env) -> Keyboard {
    let mut keyboard = Keyboard::reference(&env.store.settings().keyboard_layouts, Some("Search"));
    keyboard.set_submit("Search");
    keyboard.place(screen, t);
    keyboard
}

/// One thing search finds: a page, or a row on one.
pub(super) struct Entry {
    /// The page it opens.
    pub(super) page: PageId,
    /// The row marked there; None for the page itself.
    pub(super) row: Option<RowId>,
    pub(super) name: String,
    /// Its value now: a page's summary, a row's option, switch or link value.
    value: Option<String>,
    /// The name's words, folded.
    words: Vec<String>,
    keywords: Vec<String>,
}

impl Entry {
    fn new(page: PageId, row: Option<RowId>, name: &str, value: Option<String>, keywords: &[&str]) -> Self {
        Self {
            page,
            row,
            name: name.to_owned(),
            value,
            words: words(name),
            keywords: keywords.iter().flat_map(|k| words(k)).collect(),
        }
    }

    /// The line under its name: the pages it's on, and its value.
    pub(super) fn sub(&self) -> String {
        let mut path = self.page.path();
        if self.row.is_none() {
            path.pop();
        }
        let path = path.iter().map(|id| id.title()).collect::<Vec<_>>().join(" › ");
        [Some(path).filter(|p| !p.is_empty()), self.value.clone()].into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }

    /// 0 when every word of `query` starts a word of the name, 1 when it
    /// takes the keywords too, None when it doesn't match.
    fn rank(&self, query: &[&str]) -> Option<u8> {
        let starts = |words: &[String], q: &str| words.iter().any(|w| w.starts_with(q));
        if query.iter().all(|q| starts(&self.words, q)) {
            Some(0)
        } else if query.iter().all(|q| starts(&self.words, q) || starts(&self.keywords, q)) {
            Some(1)
        } else {
            None
        }
    }
}

/// `text`'s words, folded, split at anything but letters and digits; a
/// word with a hyphen is also there whole, so "wifi" finds "Wi-Fi".
fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in fold(text).split_whitespace() {
        let pieces: Vec<&str> = part.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
        if pieces.len() > 1 {
            out.push(pieces.concat());
        }
        out.extend(pieces.into_iter().map(str::to_owned));
    }
    out
}

/// Every category, page and named row, in page order.
pub(super) fn index(t: &Theme, screen: Rect, env: &Env) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut visited = Vec::new();
    for id in PageId::CATEGORIES {
        entries.push(page_entry(id, &env.store));
        add_rows(id, t, screen, env, &mut entries, &mut visited);
    }
    entries
}

fn page_entry(id: PageId, store: &Store) -> Entry {
    Entry::new(id, None, id.title(), Some(id.summary(store)), id.keywords())
}

/// Visible rows and linked native owners only. Hidden source links do not
/// authorize indexing their children.
fn add_rows(id: PageId, t: &Theme, screen: Rect, env: &Env, out: &mut Vec<Entry>, visited: &mut Vec<PageId>) {
    if visited.contains(&id) {
        return;
    }
    visited.push(id);
    for row in id.sections(t, screen, env).iter().flat_map(|s| &s.rows) {
        if let Some(page) = row.opens {
            if matches!(page, PageId::Text | PageId::PageLayout | PageId::About | PageId::Covers) {
                continue;
            }
            out.push(Entry::new(
                id,
                Some(row.id),
                row.search_name().unwrap_or(page.title()),
                row.current(),
                row.keywords,
            ));
            add_rows(page, t, screen, env, out, visited);
        } else if let Some(name) = row.search_name() {
            out.push(Entry::new(id, Some(row.id), name, row.current(), row.keywords));
        }
    }
}

/// The entries `query` finds, best first.
pub(super) fn find(index: &[Entry], query: &str) -> Vec<usize> {
    let folded = fold(query);
    let query: Vec<&str> = folded.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if query.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(u8, usize)> =
        index.iter().enumerate().filter_map(|(i, entry)| Some((entry.rank(&query)?, i))).collect();
    found.sort_unstable();
    found.into_iter().map(|(_, i)| i).collect()
}

pub(super) struct SettingsSearch {
    header: super::shell::Header,
    field: TextField,
    clear: crate::ui::widgets::IconButton,
    keyboard: Keyboard,
    env: Env,
    screen: Rect,
    index: Vec<Entry>,
    settings_seen: u64,
    query: String,
    results: Vec<usize>,
    debounce_at: Option<Instant>,
    columns: Vec<List>,
    per: usize,
    pages: super::pagination::Pages,
    restored: Option<usize>,
}
impl SettingsSearch {
    pub(super) fn new(t: &Theme, screen: Rect, env: Env, query: &str) -> Self {
        Self::restore(t, screen, env, query, 1)
    }
    pub(super) fn restore(base: &Theme, screen: Rect, env: Env, query: &str, page: usize) -> Self {
        let t = super::shell::theme(base, screen);
        let header = super::shell::Header::new("Search settings", false, screen, &t);
        let mut field = TextField::contextual("Find a setting");
        field.edit(&TextInput::Insert(query.into()));

        let mut clear = crate::ui::widgets::IconButton::new(crate::gfx::Icon::Close);
        super::shell::place_search(&mut field, &mut clear, screen, &t);
        let mut keyboard = keyboard(&t, screen, &env);
        keyboard.visible = query.is_empty();
        field.focused = keyboard.visible;
        let index = index(&t, screen, &env);
        let results = find(&index, query);
        let mut this = Self {
            header,
            field,
            clear,
            keyboard,
            settings_seen: env.store.settings_saves(),
            env,
            screen,
            index,
            query: query.into(),
            results,
            debounce_at: None,
            columns: vec![],
            per: 1,
            pages: super::pagination::Pages::new(0x68D),
            restored: Some(page),
        };
        this.place(&t);
        this
    }
    fn reindex(&mut self, t: &Theme) {
        let mut updated = keyboard(t, self.screen, &self.env);
        updated.visible = self.keyboard.visible;
        self.keyboard = updated;
        self.settings_seen = self.env.store.settings_saves();
        self.index = index(t, self.screen, &self.env);
        self.results = find(&self.index, &self.query);
        self.place(t);
    }
    fn apply(&mut self, t: &Theme) {
        self.debounce_at = None;
        if self.field.value() != self.query {
            self.query = self.field.value().into();
            self.results = find(&self.index, &self.query);
            self.restored = Some(1);
        }
        self.place(t);
    }
    fn edit(&mut self, input: &TextInput, cx: &mut EventCx) {
        match input {
            TextInput::Submit | TextInput::Dismiss => {
                self.keyboard.visible = false;
                self.field.focused = false;
                self.apply(cx.theme);
            }
            _ if self.field.edit(input) => self.debounce_at = Some(cx.now + SEARCH_DEBOUNCE),
            _ => {}
        }
        cx.redraw();
    }
    fn place(&mut self, base: &Theme) {
        let t = super::shell::theme(base, self.screen);
        let s = self.screen;
        let top = s.y + t.px(112.);
        let bottom = if self.keyboard.visible { self.keyboard.rect().y } else { s.bottom() };
        let columns = if s.w > s.h { 2 } else { 1 };
        let height = (bottom - top).max(t.px(44.));
        let mut per = (height / t.px(44.)).max(1) as usize;
        let paged = self.results.len() > per * columns;
        if paged {
            per = ((height - t.px(44.)) / t.px(44.)).max(1) as usize;
        }
        self.per = per;
        self.pages.count(
            Rect::new(s.x + t.px(16.), top, s.w - t.px(32.), height),
            self.results.len().div_ceil(per * columns).max(1),
            self.settings_seen,
            &t,
        );
        if let Some(n) = self.restored.take() {
            self.pages.show_first(n.saturating_sub(1));
        }
        let first = self.pages.collection.displayed.saturating_sub(1) * per * columns;
        let gap = if columns == 2 { t.px(24.) } else { 0 };
        let width = (s.w - t.px(32.) - gap) / columns as i32;
        self.columns = (0..columns)
            .map(|c| {
                let from = (first + c * per).min(self.results.len());
                let to = (from + per).min(self.results.len());
                let rows = self.results[from..to]
                    .iter()
                    .map(|&i| {
                        let e = &self.index[i];
                        list::Row::new(&e.name).sub(e.sub()).chevron()
                    })
                    .collect();
                let mut list = List::new(rows);
                list.place(
                    Rect::new(s.x + t.px(16.) + c as i32 * (width + gap), top, width, per as i32 * t.px(44.)),
                    t.px(44.),
                    0,
                );
                list
            })
            .collect();
    }
    fn first(&self) -> usize {
        self.pages.collection.displayed.saturating_sub(1) * self.per * self.columns.len().max(1)
    }
    fn open(&mut self, k: usize, cx: &mut EventCx) -> Action {
        let Some(&i) = self.results.get(k) else { return Action::None };
        let page = self.index[i].page;
        let row = self.index[i].row;
        self.keyboard.visible = false;
        self.field.focused = false;
        self.place(cx.theme);
        Action::Push(page.open_marked(cx.theme, cx.screen, &self.env, row))
    }
    #[cfg(test)]
    pub(super) fn result_rect(&self, k: usize) -> Rect {
        self.columns[k / self.per].row_rect(k % self.per)
    }
    #[cfg(test)]
    pub(super) fn shown(&self) -> Vec<String> {
        self.columns.iter().flat_map(|c| c.rows.iter().map(|r| r.label.clone())).collect()
    }
}
impl Screen for SettingsSearch {
    fn name(&self) -> &'static str {
        "Settings search"
    }
    fn relayout_state(&self, state: &mut RelayoutState) {
        state.settings.push(SettingsScreen::SearchState {
            query: self.field.value().into(),
            page: self.pages.collection.displayed,
        });
    }
    fn can_auto_turn(&self) -> bool {
        !self.keyboard.visible && self.debounce_at.is_none() && !self.pages.active()
    }
    fn on_return(&mut self, cx: &mut EventCx) {
        self.reindex(cx.theme);
        cx.redraw();
    }
    fn on_background(&mut self, cx: &mut EventCx) {
        if self.env.store.settings_saves() != self.settings_seen {
            self.reindex(cx.theme);
            cx.redraw();
        }
    }
    fn draw(&mut self, original: &mut DrawCx) {
        let t = super::shell::theme(original.theme, self.screen);
        let mut hints = vec![];
        let mut cx = DrawCx::new(original.canvas, original.text, original.icons, &t, &mut hints);
        self.header.draw(&mut cx);
        let s = self.screen;
        super::shell::draw_search(&self.field, &self.clear, s, &mut cx);
        let count = if self.query.trim().is_empty() {
            "Search by setting name or keyword".into()
        } else {
            format!("{} {}", self.results.len(), if self.results.len() == 1 { "result" } else { "results" })
        };
        cx.line(
            &count,
            t.small.size(t.px_f32(11.)).gray(INK2),
            Rect::new(s.x + t.px(16.), s.y + t.px(92.), s.w - t.px(32.), t.px(16.)),
            HAlign::Left,
        );
        let mut result_theme = t.clone();
        result_theme.body = t.body.size(t.px_f32(12.)).weight(crate::gfx::Weight::Medium);
        result_theme.small = t.small.size(t.px_f32(10.)).weight(crate::gfx::Weight::Regular);
        let mut row_hints = Vec::new();
        let mut rows_cx = DrawCx::new(cx.canvas, cx.text, cx.icons, &result_theme, &mut row_hints);
        for c in &self.columns {
            c.draw_with_rule(&mut rows_cx, crate::ui::theme::RULE);
        }
        if self.results.is_empty() && !self.query.trim().is_empty() {
            cx.line(
                "No settings found. Try another word.",
                t.body.gray(INK2),
                Rect::new(s.x + t.px(16.), s.y + t.px(124.), s.w - t.px(32.), t.px(44.)),
                HAlign::Left,
            );
        }
        self.pages.draw(s, &mut cx);
        if self.keyboard.visible {
            self.keyboard.draw(&mut cx);
        }
    }
    fn on_gesture(&mut self, g: Gesture, original: &mut EventCx) -> Action {
        let t = super::shell::theme(original.theme, self.screen);
        let mut local = EventCx {
            theme: &t,
            screen: original.screen,
            now: original.now,
            toast: original.toast,
            forced: original.forced,
            needs_redraw: original.needs_redraw,
            swipe: original.swipe,
            battery: original.battery,
            dark: original.dark,
        };
        let cx = &mut local;
        cx.redraw();
        if self.keyboard.visible
            && let Some(input) = self.keyboard.on_gesture_inside(&g, &t)
        {
            if let Some(input) = input {
                self.edit(&input, cx);
            }
            self.place(&t);
            return Action::None;
        }
        if self.header.on_gesture(&g) {
            if self.keyboard.visible {
                self.keyboard.visible = false;
                self.field.focused = false;
                self.apply(&t);
                return Action::None;
            }
            return Action::Pop;
        }
        if !self.field.value().is_empty() && self.clear.on_gesture(&g) {
            self.edit(&TextInput::Clear, cx);
            self.keyboard.visible = true;
            self.field.focused = true;
            self.apply(&t);
            return Action::None;
        }
        if self.field.on_gesture(&g) {
            self.keyboard.visible = true;
            self.field.focused = true;
            self.place(&t);
            return Action::None;
        }
        if self.pages.gesture(&g, self.screen, self.env.store.settings().pagination_swipe, cx) {
            if self.pages.active() {
                self.keyboard.visible = false;
                self.field.focused = false;
            }
            self.place(&t);
            for c in &mut self.columns {
                c.on_gesture(&Gesture::Cancel(g.pos()));
            }
            return Action::None;
        }
        let first = self.first();
        for c in 0..self.columns.len() {
            if let Some(ListEvent::Tapped(k)) = self.columns[c].on_gesture(&g) {
                return self.open(first + c * self.per + k, cx);
            }
        }
        Action::None
    }
    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if self.field.focused {
            self.edit(input, cx);
            true
        } else if self.pages.active() {
            self.pages.text(input, cx);
            self.place(cx.theme);
            true
        } else {
            false
        }
    }
    fn on_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) -> Action {
        if !self.keyboard.visible {
            self.pages.key(key);
            self.place(cx.theme);
            cx.redraw();
        }
        Action::None
    }
    fn deadline(&self) -> Option<Instant> {
        [self.debounce_at, self.pages.deadline()].into_iter().flatten().min()
    }
    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if self.debounce_at.is_some_and(|at| cx.now >= at) {
            self.apply(cx.theme);
            cx.redraw();
        }
        if self.pages.tick(cx.now) {
            self.place(cx.theme);
            cx.redraw();
        }
        Action::None
    }
    fn busy(&self) -> bool {
        self.debounce_at.is_some()
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"screen":"settings-search","query":self.query,"keyboard":self.keyboard.visible,"page":self.pages.collection.displayed,"pages":self.pages.collection.bounds.available(),"results":self.columns.iter().enumerate().flat_map(|(c,list)|list.rows.iter().enumerate().map(move |(k,_)|{let e=&self.index[self.results[self.first()+c*self.per+k]];serde_json::json!({"name":e.name,"page":e.page.slug(),"row":e.row,"rect":super::shell::rect_json(list.row_rect(k))})})).collect::<Vec<_>>()})
    }
}

#[cfg(test)]
mod tests {
    use super::super::screen::tests::{draw, env, tap, with_cx};
    use super::*;
    use crate::store::TranslateProvider;
    const SCREEN: Rect = Rect { x: 0, y: 0, w: 1272, h: 1696 };
    #[test]
    fn every_page_and_row_is_found_by_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"))
            .with_page_buttons(true)
            .with_accelerometer(true)
            .with_page_animation(true);
        store
            .update_settings(|s| {
                s.developer = true;
                s.translate_provider = TranslateProvider::DeepL;
            })
            .unwrap();
        let index = index(&Theme::for_dpi(300), SCREEN, &env(&store));
        for (i, e) in index.iter().enumerate() {
            assert!(find(&index, &e.name).contains(&i), "{}", e.name);
        }
        for id in PageId::CATEGORIES {
            assert!(index.iter().any(|e| e.page == id && e.row.is_none()), "{id:?}");
        }
        for id in [PageId::Text, PageId::PageLayout, PageId::About, PageId::Covers, PageId::Advanced, PageId::Interface]
        {
            assert!(!index.iter().any(|e| e.page == id), "legacy page {id:?} must not reappear through a fallback");
        }
        for name in ["Reading controls", "Highlight defaults", "Page numbers", "Text shaping", "Show empty folders"] {
            assert!(index.iter().any(|e| e.name == name), "{name}");
        }
        assert!(!index.iter().any(|e| e.name == "Rescan Library"));
    }
    #[test]
    fn keywords_find_rows_after_names_and_text_is_folded() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let index = index(&Theme::for_dpi(300), SCREEN, &env(&store));
        let names = |q| find(&index, q).into_iter().map(|i| index[i].name.as_str()).collect::<Vec<_>>();
        assert_eq!(names("stardict"), ["Dictionaries"]);
        for query in ["widgets", "quick controls"] {
            assert_eq!(names(query), ["Top Drawer"]);
        }
        assert!(names("underline").contains(&"Highlight defaults"));
        let wifi = names("wifi");
        assert!(wifi.contains(&"Automatic Wi-Fi") && wifi.contains(&"File transfer"));
        for alias in ["Wi-Fi transfer", "wifi transfer", "upload", "browser"] {
            assert!(names(alias).contains(&"File transfer"), "preserved Transfer search alias: {alias}");
        }
        for q in ["Wi-Fi", "wí fi", "WIFI"] {
            assert_eq!(names(q), wifi);
        }
        assert!(names("ifi").is_empty() && names("").is_empty());
        for q in ["Use book margins", "Page layout", "hyphenation", "folder preview", "home reading stats"] {
            assert!(names(q).is_empty(), "{q}");
        }
    }
    #[test]
    fn landscape_restore_uses_both_new_columns_for_the_result_page() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"))
            .with_page_buttons(true)
            .with_accelerometer(true)
            .with_page_animation(true);
        store.update_settings(|s| s.developer = true).unwrap();
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1648, 1236);
        let search = SettingsSearch::restore(&t, screen, env(&store), "s", 2);
        assert!(search.pages.collection.bounds.available() > 1);
        assert_eq!(search.pages.collection.displayed, 2);
        let expected: Vec<_> = search
            .results
            .iter()
            .skip(search.per * 2)
            .take(search.per * 2)
            .map(|&i| search.index[i].name.clone())
            .collect();
        assert_eq!(search.shown(), expected);
    }

    #[test]
    fn home_progress_aliases_keep_real_owner_current_context_and_result_page() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let t = Theme::for_dpi(300);
        for (mode, value) in ["Page position", "Pages left", "Time left"].iter().enumerate() {
            store.update_settings(|s| s.home_progress_mode = mode).unwrap();
            let entries = index(&t, SCREEN, &env(&store));
            for query in ["page", "page position", "pages left", "time left"] {
                let entry = find(&entries, query)
                    .into_iter()
                    .map(|i| &entries[i])
                    .find(|e| e.name == "Home progress")
                    .expect("semantic alias");
                assert_eq!((entry.page, entry.row), (PageId::Library, Some("progress")));
                assert!(entry.sub().contains(value));
            }
        }
        // A later result collection survives opening its real owner, return and rotation.
        // Category ownership changes may alter ranking. Keep exercising a real later
        // collection page without making an unrelated row ordering the contract.
        let (query, home, page) = ["p", "t", "l", "r"]
            .into_iter()
            .find_map(|query| {
                let initial = SettingsSearch::restore(&t, SCREEN, env(&store), query, 1);
                let home = initial.results.iter().position(|&i| initial.index[i].name == "Home progress")?;
                let page = home / (initial.per * initial.columns.len()) + 1;
                (page > 1).then_some((query, home, page))
            })
            .expect("a real semantic query keeps Home progress on a later result page");
        assert!(page > 1, "exercise a later result page");
        let mut search = SettingsSearch::restore(&t, SCREEN, env(&store), query, page);
        let before = search.shown();
        let target = search.result_rect(home - search.first());
        let (Action::Push(owner), _) = tap(&mut search, &t, SCREEN, target) else {
            panic!("visible result opens owner")
        };
        assert_eq!(owner.name(), "Library & Home");
        let mut redraw = false;
        with_cx(&t, SCREEN, &mut redraw, |cx| search.on_return(cx));
        assert_eq!(search.query, query);
        assert_eq!(search.pages.collection.displayed, page);
        assert_eq!(search.shown(), before);
        let mut state = RelayoutState::default();
        search.relayout_state(&mut state);
        assert_eq!(state.settings, [SettingsScreen::SearchState { query: query.into(), page }]);
    }

    #[test]
    fn hidden_rows_are_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let t = Theme::for_dpi(300);
        let rows = |q| {
            let index = index(&t, SCREEN, &env(&store));
            find(&index, q).into_iter().filter_map(|i| index[i].row).collect::<Vec<_>>()
        };
        assert!(!rows("developer").contains(&"developer"));
        assert!(!rows("deepl api key").contains(&"deepl_key"));
        assert!(!rows("swap page buttons").contains(&"swap_buttons"));
        store
            .update_settings(|s| {
                s.developer = true;
                s.translate_provider = TranslateProvider::DeepL;
            })
            .unwrap();
        assert!(rows("developer").contains(&"developer"));
        assert!(rows("deepl api key").contains(&"deepl_key"));
    }
    #[test]
    fn a_result_opens_its_row_and_back_keeps_the_query() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let t = Theme::for_dpi(300);
        let mut root = super::super::list::SettingsList::new(&t, SCREEN, env(&store));
        let search_target = root.search_rect();
        assert!(matches!(tap(&mut root, &t, SCREEN, search_target).0, Action::Push(_)));
        let mut search = SettingsSearch::new(&t, SCREEN, env(&store), "");
        let mut redraw = false;
        with_cx(&t, SCREEN, &mut redraw, |cx| {
            search.on_text_input(&TextInput::Insert("hanging".into()), cx);
            cx.now += SEARCH_DEBOUNCE;
            search.on_tick(cx);
        });
        draw(&mut search, &t, SCREEN);
        assert!(search.keyboard.visible);
        assert_eq!(search.shown(), ["Hanging punctuation"]);
        let r = search.result_rect(0);
        let (Action::Push(mut page), _) = tap(&mut search, &t, SCREEN, r) else {
            panic!("visible result opens while typing")
        };
        assert_eq!(page.name(), "Reading");
        draw(page.as_mut(), &t, SCREEN);
        assert!(!search.keyboard.visible);
        let mut state = RelayoutState::default();
        search.relayout_state(&mut state);
        assert_eq!(state.settings, [SettingsScreen::SearchState { query: "hanging".into(), page: 1 }]);
        with_cx(&t, SCREEN, &mut redraw, |cx| search.on_return(cx));
        assert_eq!(search.query, "hanging");
        let clear = search.clear.rect();
        tap(&mut search, &t, SCREEN, clear);
        assert!(search.query.is_empty() && search.results.is_empty());
        assert!(search.keyboard.visible && search.field.focused);
    }
}
