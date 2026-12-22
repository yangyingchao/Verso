//! Notes sessions retain their filter, collection page and caller while the
//! durable annotation worker owns edits. No page label is an annotation ID.
use super::*;
use crate::ui::layout::ReferenceViewport;
use crate::ui::widgets::pager::{
    collection::{Bounds, Collection},
    universal::UniversalPagination,
};

pub(super) fn bookmark_label(opening: &str) -> String {
    let words = opening.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() { "A page without text".into() } else { format!("{words}…") }
}
pub(super) fn format_page_status(page: usize, numbering: PageNumbering<'_>) -> String {
    match numbering.mode {
        PageNumbers::Book => numbering.reference_label(page),
        PageNumbers::Screen => numbering
            .map
            .format_page(page)
            .map_or_else(|| format!("p. {}", page + 1), |s| format!("p. {} (book {s})", page + 1)),
    }
}
impl View {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        t: &Theme,
        screen: Rect,
        state: &State,
        numbering: PageNumbering<'_>,
        ids: Option<Vec<usize>>,
        here: Option<usize>,
        layouts: &[KeyboardLayout],
        _color: bool,
    ) -> Self {
        let theme = t.with_reference(ReferenceViewport::new(screen));
        let t = &theme;
        let mut back = crate::ui::widgets::IconButton::control(Icon::ArrowLeft);
        back.place(Rect::new(screen.x + t.px(6.), screen.y, t.px(44.), t.px(44.)));
        let mut close = crate::ui::widgets::IconButton::control(Icon::Close);
        close.place(Rect::new(screen.right() - t.px(46.), screen.y, t.px(44.), t.px(44.)));
        let mut overflow = crate::ui::widgets::IconButton::control(Icon::Overflow);
        overflow.place(Rect::new(screen.right() - t.px(90.), screen.y, t.px(44.), t.px(44.)));
        let mut pager = Pager::new(1);
        pager.place(Rect::new(t.px(16.), screen.bottom() - t.px(44.), screen.w - t.px(32.), t.px(44.)), t);
        let button = |label, kind| Button::control(label, kind);
        let mut field = TextField::contextual("KOReader metadata path");
        if let Some(w) = &state.service {
            field.edit(&TextInput::Insert(
                w.book.path.with_extension("sdr").join("metadata.epub.lua").display().to_string(),
            ));
        }
        let subset = ids.is_some();
        let direct = ids.as_ref().is_some_and(|ids| ids.len() == 1);
        let mut v = Self {
            back,
            close,
            overflow,
            menu: None,
            list: List::new(vec![]),
            pager,
            detail_pagination: UniversalPagination::new(crate::ui::widgets::pager::universal::Variant::PassiveNumeric),
            filter: Segmented::texts(&FILTERS, 0),
            ids: vec![],
            subset,
            picker: Rect::default(),
            outside: false,
            direct,
            editor_from_reader: false,
            mode: Mode::List,
            import: button("Import", ButtonKind::Text),
            export: button("Export", ButtonKind::Text),
            primary: button("Go to passage", ButtonKind::Primary),
            remove: button("Remove", ButtonKind::Text),
            edit_note: button("Add note", ButtonKind::Secondary),
            delete_note: button("Delete note", ButtonKind::Text),
            save_note: button("Save", ButtonKind::Primary),
            field,
            note: TextArea::new("Write a note", NOTE_LIMIT),
            original: String::new(),
            keyboard: Keyboard::reference_action(layouts, Some(("Return", TextInput::Insert("\n".into())))),
            layouts: layouts.to_vec(),
            screen,
            body: Rect::default(),
            list_rect: Rect::default(),
            here,
            detail_body: Rect::default(),
            detail_pages: vec![],
            detail_segments: vec![],
            preview_path: None,
            preview_stage: false,
            theme: theme.clone(),
            tabs: [Rect::default(); 3],
            tab_down: None,
            rows: vec![],
            row_pages: vec![],
            row_press: Default::default(),
            row_down: None,
            list_anchor: None,
            measured: false,
            revision: 0,
            universal: UniversalPagination::new(if subset {
                crate::ui::widgets::pager::universal::Variant::Standard
            } else {
                crate::ui::widgets::pager::universal::Variant::Compact
            })
            .with_compact_wrap()
            .with_collapsed_arrows(),
            navigation: Collection::new(44, 1, Bounds::Known(1), 1),
            swipe: Default::default(),
            pagination_swipe: Default::default(),
            prompt: None,
            recovery: None,
            error_shown: false,
            unsaved_hit: None,
        };
        for b in [&mut v.import, &mut v.export, &mut v.remove, &mut v.delete_note] {
            b.content_padding(t.px(8.));
        }
        v.remove.content_padding(0);
        v.place_list(t);
        if subset && !direct {
            v.place_picker(&[]);
        }
        v.keyboard.place(screen, t);
        v.refresh(state, numbering, ids);
        v.show_here(state);
        if direct && let Some(&i) = v.ids.first() {
            v.detail(i);
        }
        v
    }
    pub fn place_picker(&mut self, avoid: &[Rect]) {
        if !self.subset || self.direct {
            return;
        }
        let t = &self.theme;
        let s = self.screen;
        let h = ((self.ids.len() as i32 * t.px(94.) + t.px(88.)).min((s.h as f32 * 0.55) as i32)).max(t.px(144.));
        let bottom = Rect::new(s.x, s.bottom() - h, s.w, h);
        let right = Rect::new(s.right() - t.px(264.), s.y, t.px(264.), s.h);
        let covered = |r: Rect| avoid.iter().any(|a| a.intersect(&r).is_some());
        self.picker = if s.w > s.h {
            if covered(right) { Rect::new(s.x, s.y, right.w, s.h) } else { right }
        } else if covered(bottom) {
            Rect::new(s.x, s.y, s.w, h)
        } else {
            bottom
        };
        let p = self.picker;
        self.list_rect = Rect::new(p.x, p.y + t.px(44.), p.w, p.h - t.px(88.));
        self.close.place(Rect::new(p.right() - t.px(46.), p.y, t.px(44.), t.px(44.)));
        self.measured = false;
    }
    fn place_list(&mut self, t: &Theme) {
        self.list_rect = Rect::new(
            self.screen.x,
            self.screen.y + t.px(44.),
            self.screen.w - if !self.subset && self.screen.w > self.screen.h { t.px(88.) } else { 0 },
            self.screen.h - t.px(if !self.subset && self.screen.w > self.screen.h { 44. } else { 88. }),
        );
        self.body = self.list_rect;
        self.detail_body = Rect::new(t.px(16.), t.px(60.), self.screen.w - t.px(32.), self.screen.h - t.px(136.));
        let y = self.screen.bottom() - t.px(44.);
        self.import.place_with_hit(Rect::new(t.px(8.), y, t.px(60.), t.px(44.)), Rect::new(0, y, t.px(68.), t.px(44.)));
        self.export.place_with_hit(
            Rect::new(t.px(76.), y, t.px(60.), t.px(44.)),
            Rect::new(t.px(68.), y, t.px(76.), t.px(44.)),
        );
        self.filter.place(Rect::new(0, t.px(44.), self.screen.w, t.px(44.)));
        let footer = self.screen.bottom() - t.px(60.);
        self.remove.place_with_hit(
            Rect::new(t.px(8.), footer + t.px(8.), t.px(64.), t.px(44.)),
            Rect::new(0, footer, t.px(80.), t.px(60.)),
        );
        let w = t.px(104.);
        let edit = t.px(88.);
        let x = self.screen.right() - t.px(16.) - w;
        self.primary.place_with_hit(
            Rect::new(x, footer + t.px(12.), w, t.px(36.)),
            Rect::new(x, footer + t.px(8.), w, t.px(44.)),
        );
        self.edit_note.place_with_hit(
            Rect::new(x - t.px(8.) - edit, footer + t.px(12.), edit, t.px(36.)),
            Rect::new(x - t.px(8.) - edit, footer + t.px(8.), edit, t.px(44.)),
        );
        self.field.place(Rect::new(t.px(16.), t.px(60.), self.screen.w - t.px(32.), t.px(44.)));
        self.list.place(self.list_rect, t.px(72.), 0);
    }
    pub(super) fn show_here(&mut self, state: &State) {
        let pages = state.pages();
        let row = self
            .here
            .and_then(|here| {
                self.ids.iter().rev().find(|&&i| pages.get(i).copied().flatten().is_some_and(|p| p <= here))
            })
            .copied();
        if let Some(index) = row {
            self.row_down = Some(index);
        }
    }
    pub fn after_remove(&mut self, state: &State, numbering: PageNumbering<'_>, _t: &Theme) {
        self.subset = false;
        self.direct = false;
        self.mode = Mode::List;
        self.refresh(state, numbering, None);
    }
    pub fn detail(&mut self, index: usize) {
        self.close.place(Rect::new(
            self.screen.right() - self.theme.px(46.),
            self.screen.y,
            self.theme.px(44.),
            self.theme.px(44.),
        ));
        self.mode = Mode::Detail(index);
        self.detail_pages.clear();
        self.pager.set(0, 1);
        self.swipe.cancel();
    }
    pub fn edit_note(&mut self, target: NoteTarget, state: &State, _t: &Theme) {
        self.editor_from_reader = false;
        self.original = match &target {
            NoteTarget::New(a) => a.note.clone(),
            NoteTarget::Existing(i) => state.visible_records().get(*i).and_then(|a| a.note.clone()),
        }
        .unwrap_or_default();
        self.note.set_value(&self.original);
        self.mode = Mode::Note(target);
        self.field.focused = false;
        self.focus_note(true, &self.theme.clone());
    }
    pub fn return_to_reader(&mut self, page: Option<usize>) {
        self.editor_from_reader = true;
        self.here = page;
    }
    pub(super) fn focus_note(&mut self, focused: bool, _t: &Theme) {
        self.note.focused = focused;
        self.keyboard = Keyboard::reference_action(&self.layouts, Some(("Return", TextInput::Insert("\n".into()))));
        self.keyboard.place(self.screen, &self.theme);
        self.keyboard.visible = focused;
    }
    pub(super) fn has_parent(&self) -> bool {
        match self.mode {
            Mode::List | Mode::Note(NoteTarget::New(_)) => false,
            Mode::Detail(_) => !self.direct,
            Mode::Note(_) => !self.editor_from_reader,
            Mode::Import | Mode::Export => true,
        }
    }
    pub fn editing_note(&self) -> bool {
        matches!(self.mode, Mode::Note(_))
    }
    pub fn close_note(&mut self, t: &Theme) {
        if let Mode::Note(NoteTarget::Existing(i)) = self.mode {
            self.focus_note(false, t);
            self.detail(i);
        }
    }
    pub fn records_removed(&mut self, removed: &[usize], t: &Theme) {
        let shift = |i: usize| (!removed.contains(&i)).then(|| i - removed.iter().filter(|&&r| r < i).count());
        self.ids = self.ids.iter().filter_map(|&i| shift(i)).collect();
        if let Mode::Detail(i) | Mode::Note(NoteTarget::Existing(i)) = &mut self.mode {
            if let Some(j) = shift(*i) {
                *i = j;
            } else {
                self.focus_note(false, t);
                self.mode = Mode::List;
            }
        }
    }
    pub fn refresh_keep(&mut self, state: &State, numbering: PageNumbering<'_>) {
        let ids =
            self.subset.then(|| self.ids.iter().copied().filter(|i| *i < state.collection.records.len()).collect());
        self.refresh(state, numbering, ids);
    }
    pub fn refresh(&mut self, state: &State, numbering: PageNumbering<'_>, ids: Option<Vec<usize>>) {
        let old = self.ids.clone();
        let kind = match self.filter.selected {
            1 => Some(Kind::Highlight),
            2 => Some(Kind::Bookmark),
            _ => None,
        };
        self.ids = ids.unwrap_or_else(|| {
            state
                .ordered()
                .into_iter()
                .filter(|&i| state.visible_records().get(i).is_some_and(|a| kind.is_none_or(|k| a.kind == k)))
                .collect()
        });
        if self.ids != old {
            self.row_press = Default::default();
            self.row_down = None;
            self.swipe.cancel();
            self.revision += 1;
        }
        let pages = state.pages();
        self.list.rows = self
            .ids
            .iter()
            .filter_map(|&i| {
                state.visible_records().get(i).map(|a| {
                    let status = if state.resolving {
                        "Locating…".into()
                    } else {
                        pages
                            .get(i)
                            .copied()
                            .flatten()
                            .map_or_else(|| "Unresolved".into(), |p| format_page_status(p, numbering))
                    };
                    let sub = [a.chapter.trim().to_string(), status]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ");
                    Row::new(if a.kind == Kind::Bookmark { bookmark_label(&a.quotation) } else { a.quotation.clone() })
                        .sub(sub)
                })
            })
            .collect();
        self.measured = false;
        self.detail_pages.clear();
    }
    #[cfg(test)]
    pub fn row_subs(&self) -> Vec<Option<&str>> {
        self.list.rows.iter().map(|r| r.sub.as_deref()).collect()
    }
    pub(super) fn note_layout(&self, _t: &Theme) -> (Option<Rect>, Rect) {
        let t = &self.theme;
        let show = !self.keyboard.visible || self.screen.h >= self.screen.w;
        let y = t.px(if show { 128. } else { 52. });
        let bottom = if self.keyboard.visible { self.keyboard.rect().y } else { self.screen.bottom() };
        let action = t.px(if self.keyboard.visible && self.screen.w > self.screen.h { 48. } else { 52. });
        (
            show.then(|| Rect::new(t.px(28.), t.px(75.), self.screen.w - t.px(44.), t.px(36.))),
            Rect::new(t.px(16.), y, self.screen.w - t.px(32.), (bottom - action - y).max(t.px(22.))),
        )
    }
}

impl View {
    pub fn resume_state(&self, state: &State) -> Option<Resume> {
        if !matches!(self.mode, Mode::List | Mode::Detail(_)) {
            return None;
        }
        let records = state.visible_records();
        Some(Resume {
            filter: self.filter.selected,
            page: self.navigation.displayed,
            list_anchor: self
                .list_anchor
                .clone()
                .filter(|id| self.rows.iter().any(|(i, _)| records.get(*i).is_some_and(|a| &a.id == id)))
                .or_else(|| self.rows.first().and_then(|(i, _)| records.get(*i)).map(|a| a.id.clone())),
            detail: match self.mode {
                Mode::Detail(i) => records.get(i).map(|a| a.id.clone()),
                _ => None,
            },
            subset: self
                .subset
                .then(|| self.ids.iter().filter_map(|&i| records.get(i).map(|a| a.id.clone())).collect()),
            direct: self.direct,
        })
    }
    pub fn restore(&mut self, resume: &Resume, state: &State, numbering: PageNumbering<'_>) {
        self.filter.selected = resume.filter;
        self.subset = resume.subset.is_some();
        self.universal = UniversalPagination::new(if self.subset {
            crate::ui::widgets::pager::universal::Variant::Standard
        } else {
            crate::ui::widgets::pager::universal::Variant::Compact
        })
        .with_compact_wrap()
        .with_collapsed_arrows();
        self.direct = resume.direct;
        let subset = resume
            .subset
            .as_ref()
            .map(|ids| ids.iter().filter_map(|id| state.visible_records().iter().position(|a| &a.id == id)).collect());
        self.refresh(state, numbering, subset);
        self.rows.clear();
        self.row_down = None;
        self.list_anchor = resume.list_anchor.clone();
        self.navigation.displayed = resume.page;
        self.navigation.requested = resume.page;
        if let Some(i) = resume.detail.as_ref().and_then(|id| state.visible_records().iter().position(|a| &a.id == id))
        {
            self.detail(i);
        } else {
            self.mode = Mode::List;
            if self.subset {
                self.place_picker(&[]);
            }
        }
    }
}
