//! Selection and lookup glue: `selection_context`, `selected_rect`,
//! `handle_cover`, `selection_released` and `open_passage_actions` for the
//! selection; `lookup` opens the card and `fit_selection` resizes the
//! selection to its match, with `dictionary_service`,
//! `dictionary_selection`, `online_languages` and `save_choice`.
use super::*;

impl Reader {
    pub(super) fn dictionary_service(&mut self) -> &Rc<crate::dictionary::worker::Worker> {
        self.dictionary.get_or_insert_with(|| {
            Rc::new(crate::dictionary::worker::Worker::new(self.store.clone(), self.worker.waker()))
        })
    }
    /// The book's dictionary set choice and language, for lookups and the
    /// warm-up.
    pub(super) fn dictionary_selection(&self, state: &crate::store::BookState) -> crate::dictionary::sets::Selection {
        crate::dictionary::sets::Selection { book_set: state.dictionary_set.clone(), language: self.book_language() }
    }
    /// Saves something chosen in the lookup card with the book, through the
    /// position FIFO like every write about it, and waits so a failure can
    /// be shown and the next card reads it back.
    pub(super) fn save_choice(&mut self, choice: crate::store::position::Choice) -> anyhow::Result<()> {
        self.persistence.save_choice(choice)
    }
    /// The overlay drawn over the selection, which hides the handles of lines
    /// under it.
    pub(super) fn handle_cover(&self, t: &Theme) -> Option<Rect> {
        match &self.overlay {
            Overlay::Lookup(lookup) => Some(lookup.rect(t)),
            Overlay::SelectionActions(bar) => Some(bar.bounds(t)),
            _ => None,
        }
    }

    /// Where the selection is on the page: the box around its rectangles.
    fn selected_rect(&self) -> Option<Rect> {
        self.selection.selected.as_ref().and_then(|s| s.rects.iter().copied().reduce(|a, b| a.union(&b)))
    }
    /// What the lookup card's online tabs look things up in.
    pub(super) fn online_languages(&self, state: &crate::store::BookState, settings: &Settings) -> Languages {
        use crate::online::{translate, wikipedia::Edition};
        let chosen = state.wikipedia_language.as_deref();
        let language = self.book_language();
        let book = Edition::for_language(&language);
        let wikipedia = chosen.and_then(Edition::for_language).or(book);
        let credentials = self.store.translation_access();
        Languages {
            wikipedia: wikipedia.unwrap_or(Edition::ENGLISH),
            book,
            source: None,
            target: settings.translate_language.as_deref().and_then(translate::language),
            written: translate::language(&language),
            provider: credentials.provider(),
            deepl_api_key: credentials,
        }
    }
    fn lookup_obstacles(&self, t: &Theme) -> Vec<Rect> {
        let mut obstacles = self.selection.selected.as_ref().map_or_else(Vec::new, |s| s.rects.clone());
        if let Some(first) = obstacles.first().copied() {
            obstacles.push(Rect::centered(crate::geom::Point::new(first.x, first.y - t.px(4.5)), t.px(44.), t.px(44.)));
        }
        if let Some(last) = self.selection.selected.as_ref().and_then(|s| s.rects.last()) {
            obstacles.push(Rect::centered(
                crate::geom::Point::new(last.right(), last.bottom() + t.px(4.5)),
                t.px(44.),
                t.px(44.),
            ));
        }
        obstacles
    }
    pub fn lookup_resume(&self) -> Option<(crate::screens::dictionary::Resume, crate::document::Selection)> {
        let Overlay::Lookup(l) = &self.overlay else { return None };
        Some((l.resume(), self.selection.selected.clone()?))
    }
    pub fn restore_lookup(
        &mut self,
        resume: Option<(crate::screens::dictionary::Resume, crate::document::Selection)>,
        t: &Theme,
    ) {
        let Some((resume, selection)) = resume else {
            return;
        };
        let settings = self.store.settings();
        let state = self.store.book(&self.id);
        let resolved = self.dictionary_selection(&state);
        let languages = self.online_languages(&state, &settings);
        let tabs = Tabs::new(Tab::Dictionary, self.store.online(), self.worker.waker(), languages);
        let worker = self.dictionary_service().clone();
        let mut lookup = Lookup::restore(resume, worker, t, self.screen, resolved, tabs)
            .with_placement(settings.dictionary_at_bottom, vec![], t)
            .with_keyboard_layouts(&settings.keyboard_layouts, t)
            .with_forms_offer(self.store.updates().offer("wordforms-ru"), t);
        lookup.pagination_swipe = settings.pagination_swipe;
        self.selection.restore_selection(selection);
        self.overlay = Overlay::Lookup(Box::new(lookup));
    }
    pub(super) fn refresh_lookup_placement(&mut self, t: &Theme) {
        let theme = t.with_reference(crate::ui::layout::ReferenceViewport::new(self.screen));
        let obstacles = self.lookup_obstacles(&theme);
        if let Overlay::Lookup(l) = &mut self.overlay {
            l.placement_changed(self.store.settings().dictionary_at_bottom, obstacles, t);
        }
    }
    pub(in crate::screens) fn lookup(&mut self, query: &str, tab: Tab, cx: &mut EventCx) {
        self.dictionary_prepare_at = None;
        let service = self.dictionary_service().clone();
        let settings = self.store.settings();
        // Without the word, the card takes its place at the bottom.
        let word = self.selected_rect();
        let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(self.screen));
        let obstacles = self.lookup_obstacles(&t);
        let state = self.store.book(&self.id);
        let selection = self.dictionary_selection(&state);
        let languages = self.online_languages(&state, &settings);
        let tabs = Tabs::new(tab, self.store.online(), self.worker.waker(), languages);
        let offer = self.store.updates().offer("wordforms-ru");
        // A long-pressed word (not a drag) comes with the units around it.
        let context = self.selection.selected.as_ref().and_then(|s| s.context.as_ref()).map(Into::into);
        let mut lookup = Lookup::in_context(query, context, service, cx.theme, self.screen, word, selection, tabs)
            .with_placement(settings.dictionary_at_bottom, obstacles, cx.theme)
            .with_keyboard_layouts(&settings.keyboard_layouts, cx.theme)
            .with_forms_offer(offer, cx.theme);
        if settings.dictionary_expanded {
            lookup = lookup.expanded(cx.theme);
        }
        self.overlay = Overlay::Lookup(Box::new(lookup));
        cx.redraw();
    }
    /// Resizes the book's selection to the span the card's shown dictionary
    /// matched, which may be longer or shorter than the long-pressed word.
    pub(super) fn fit_selection(&mut self) {
        let Overlay::Lookup(lookup) = &self.overlay else { return };
        if let Some(units) = lookup.book_units()
            && let Some(context) = self.selection_context()
        {
            self.selection.fit(units, context, &self.worker);
        }
    }
    pub(super) fn selection_released(&mut self, cx: &mut EventCx) {
        if let Some((text, word)) = self.selection.take_released() {
            if self.selection.extending {
                return;
            }
            if word && text.split_whitespace().count() == 1 && text.trim().chars().count() <= LONGEST_WORD {
                self.lookup(&text, Tab::Dictionary, cx);
            } else {
                self.open_passage_actions(cx);
            }
        }
    }
    /// The floating bar beside the selected passage; centred when its
    /// rectangles are unknown.
    pub(super) fn open_passage_actions(&mut self, cx: &mut EventCx) {
        let lines = self.selection.selected.as_ref().map_or(&[][..], |s| s.rects.as_slice());
        let text = self.selection.selected.as_ref().map_or("", |s| s.text.as_str());
        let bar = SelectionActions::reader(cx.theme, self.screen, lines, text);
        self.overlay = Overlay::SelectionActions(Box::new(bar));
        cx.redraw();
    }
    /// The page text can be selected on; PDFs have no selection (or lookup).
    pub(super) fn selection_context(&self) -> Option<SelectionRequest> {
        if self.layout.busy() || self.pdf.is_some() {
            return None;
        }
        self.shown.as_ref().filter(|p| p.generation == self.cache.generation).map(|p| SelectionRequest {
            generation: p.generation,
            page: p.number,
            id: 0,
        })
    }
    /// The page-edge bands that turn pages during a selection drag: the top
    /// of the text column and, with the extension bar over the bottom, the
    /// strip just above the bar.
    pub(super) fn turn_edges(&self, t: &Theme) -> selection::TurnEdges {
        let geometry = self.page_geometry(t.dpi);
        let band = t.mm(selection::TURN_EDGE_MM);
        let text_top = self.screen.y + geometry.top;
        let text_bottom = self.screen.bottom() - geometry.bottom;
        let (bottom, bottom_limit) = if self.extension.is_some() {
            let bar_top = annotations::ExtendBar::strip(t, self.screen).y;
            (bar_top - band, bar_top)
        } else {
            (text_bottom - band, self.screen.bottom() + 1)
        };
        selection::TurnEdges { top: text_top + band, bottom, bottom_limit, text_top, text_bottom }
    }
}
