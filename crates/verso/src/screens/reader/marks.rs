//! Highlights, notes and bookmarks: `open_highlights`, `draft`,
//! `save_highlight`, `note_selection`, `export_names`, `annotation_event`;
//! `bookmark_page`, `page_bookmarked`, `redraw_for_annotations`,
//! `toggle_bookmark`, `mark_rect`, `bookmark_corner`.
use super::*;

impl Reader {
    pub fn notes_resume(&self) -> Option<NotesResume> {
        self.notes_resume.clone().or_else(|| match &self.overlay {
            Overlay::Highlights(v) => v.resume_state(&self.annotations),
            _ => None,
        })
    }
    pub fn restore_notes(&mut self, resume: Option<NotesResume>, t: &Theme) {
        self.notes_resume = resume;
        if !self.annotations.ready {
            return;
        }
        let Some(resume) = self.notes_resume.take() else { return };
        let here = self.shown.as_ref().map(|p| p.number);
        let mut v = annotations::View::new(
            t,
            self.screen,
            &self.annotations,
            self.notes_numbering(),
            None,
            here,
            &self.store.settings().keyboard_layouts,
            false,
        );
        v.restore(&resume, &self.annotations, self.notes_numbering());
        self.overlay = Overlay::Highlights(Box::new(v));
    }
    pub(super) fn open_highlights(&mut self, ids: Option<Vec<usize>>, cx: &mut EventCx) {
        let avoid = self
            .shown
            .as_ref()
            .map(|p| p.annotations.iter().flat_map(|(_, r)| r.iter().copied()).collect::<Vec<_>>())
            .unwrap_or_default();
        self.selection.clear();
        self.extension = None;
        let here = self.shown.as_ref().filter(|p| p.generation == self.cache.generation).map(|p| p.number);
        self.overlay = Overlay::Highlights(Box::new(annotations::View::new(
            cx.theme,
            self.screen,
            &self.annotations,
            self.notes_numbering(),
            ids,
            here,
            &self.store.settings().keyboard_layouts,
            self.store.color_mode() == crate::gfx::ColorMode::Color32,
        )));
        if let Overlay::Highlights(v) = &mut self.overlay {
            v.place_picker(&avoid);
        }
        cx.redraw();
    }
    /// A new record for the current selection (not yet added or saved).
    pub(super) fn draft(&self, mark: crate::annotations::Mark) -> Option<crate::annotations::Annotation> {
        let s = self.selection.selected.clone()?;
        let service = self.annotations.service.as_ref()?;
        let created = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos().to_string();
        let id = crate::annotations::digest(
            format!("{}:{}:{}", service.book.annotation_id, created, s.range.start.0).as_bytes(),
        );
        Some(crate::annotations::Annotation {
            version: 1,
            kind: crate::annotations::Kind::Highlight,
            style: mark.style,
            color: mark.color,
            id,
            book: service.book.annotation_id.clone(),
            fingerprint: service.book.fingerprint.clone(),
            range: s.range,
            quotation: s.text,
            created: crate::annotations::created_now(),
            chapter: reader::chapter(&self.toc, s.start_page).map(|i| self.toc[i].title.clone()).unwrap_or_default(),
            note: None,
            provenance: None,
        })
    }
    /// Saves the selection as a highlight with the remembered style and
    /// colour, or with `picked` in the style picker, which is remembered.
    pub(super) fn save_highlight(&mut self, picked: Option<crate::annotations::Mark>, cx: &mut EventCx) {
        if !self.annotations.can_save() || self.selection.busy() {
            cx.contextual_toast(annotations::NOT_READY, None);
            return;
        }
        let Some(a) = self.draft(picked.unwrap_or(self.store.settings().highlight)) else { return };
        if let Err(message) = self.annotations.add(a) {
            cx.contextual_toast(message, None);
            return;
        }
        if let Some(mark) = picked
            && let Err(e) = self.store.update_settings(|s| s.highlight = mark)
        {
            log::error!("saving the highlight style: {e:#}");
            cx.receipt("Couldn’t remember the highlight style", None);
        }
        self.annotations.transition = Some(annotations::Completion::Highlight);
        self.arm_processing(cx.now);
        cx.redraw();
    }
    /// Opens the note editor for the selection; saving the note saves the
    /// highlight with it. The selection is cleared: Cancel returns to reading.
    pub(super) fn note_selection(&mut self, cx: &mut EventCx) {
        if !self.annotations.ready || self.selection.busy() {
            cx.contextual_toast(annotations::NOT_READY, None);
            return;
        }
        let Some(a) = self.draft(self.store.settings().highlight) else { return };
        let target = self
            .annotations
            .collection
            .records
            .iter()
            .position(|old| old.kind == crate::annotations::Kind::Highlight && old.range == a.range)
            .map_or_else(|| annotations::NoteTarget::New(Box::new(a)), annotations::NoteTarget::Existing);
        let page = self.selection.selected.as_ref().map(|s| s.start_page);
        self.open_highlights(None, cx);
        if let Overlay::Highlights(view) = &mut self.overlay {
            view.edit_note(target, &self.annotations, cx.theme);
            view.return_to_reader(page);
        }
    }
    /// Book title and author for an export: library metadata, then the
    /// opened document's, then the file name.
    fn export_names(&self) -> (String, String) {
        let book = self.annotations.service.as_ref().map(|w| &w.book);
        let pick = |a: Option<&String>, b: &String| a.filter(|s| !s.trim().is_empty()).unwrap_or(b).clone();
        let mut title = pick(book.map(|b| &b.metadata.title), &self.metadata.title);
        if title.trim().is_empty() {
            title = book.and_then(|b| b.path.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        }
        (title, pick(book.map(|b| &b.metadata.authors), &self.metadata.authors))
    }
    fn close_annotations(&mut self) {
        self.cancel_tool_navigation();
        self.annotations.cancel_import();
        self.overlay = Overlay::None;
    }
    pub(super) fn annotation_event(&mut self, event: annotations::Event, cx: &mut EventCx) {
        use annotations::Event;
        match event {
            Event::Close => {
                self.close_annotations();
            }
            Event::Jump(i) => {
                if let Some(a) = self.annotations.collection.records.get(i) {
                    let p = a.range.start.clone();
                    if !self.annotations.resolving
                        && self.annotations.resolved.iter().any(|e| e.index == i && e.page.is_some())
                    {
                        let destination = self.annotations.resolved.iter().find(|e| e.index == i).and_then(|e| e.page);
                        let moved = self.last_presented.as_ref().is_some_and(|page| Some(page.number) != destination);
                        let origin = self.back.clone().or_else(|| moved.then(|| self.here()).flatten());
                        self.jump_position(None, p, cx);
                        if self.jump == 0 {
                            self.back = origin;
                            self.overlay = Overlay::None;
                        } else {
                            self.annotation_jump = Some((self.jump, origin));
                            self.pending_tool_jump = Some(self.jump);
                        }
                    }
                }
            }
            Event::Remove(i) => {
                if self.annotations.remove(i, self.cache.generation, &self.worker) {
                    self.annotations.transition = Some(annotations::Completion::Remove);
                }
            }
            Event::Preview(path) => self.annotations.start_import(path),
            Event::Confirm => {
                self.annotations.confirm(self.cache.generation, &self.worker);
                if self.annotations.pending {
                    self.annotations.transition = Some(annotations::Completion::Import);
                }
            }
            Event::CancelImport => {
                self.annotations.cancel_import();
                self.annotations.resolve(self.cache.generation, &self.worker);
            }
            Event::Retry => self.annotations.save(),
            Event::SaveNote(target, text) => {
                let note = crate::annotations::clean_note(&text);
                if note.is_none() {
                    return;
                }
                let result = self.annotations.save_note(target, note);
                match result {
                    Ok(true) => {
                        self.annotations.transition = Some(annotations::Completion::Note);
                    }
                    Ok(false) => {
                        if let Overlay::Highlights(v) = &mut self.overlay {
                            v.close_note(cx.theme);
                        }
                    }
                    Err(e) => cx.contextual_toast(e, None),
                }
            }
            Event::CancelNote(nav) => {
                self.annotations.revise_failed();
                if nav == crate::screens::navigation::Navigation::Close {
                    self.close_annotations();
                } else if let Overlay::Highlights(v) = &mut self.overlay
                    && v.saved(cx.theme)
                {
                    self.overlay = Overlay::None;
                }
            }
            Event::DeleteNote(i) => match self.annotations.set_note(i, None) {
                Ok(true) => self.annotations.transition = Some(annotations::Completion::Note),
                Ok(false) => {}
                Err(e) => cx.contextual_toast(e, None),
            },
            Event::Export => {
                let (title, author) = self.export_names();
                self.annotations.export(title, author, self.pages, &self.page_map);
            }
        }
        cx.redraw();
    }
    pub(super) fn annotations_saved(&mut self, cx: &mut EventCx) {
        if self.annotations.pending || self.annotations.save_error.is_some() {
            return;
        }
        let Some(completion) = self.annotations.transition.take() else { return };
        let numbering =
            PageNumbering { map: &self.page_map, mode: self.settings.page_numbers(), hidden: Hidden::none() };
        match completion {
            annotations::Completion::Highlight => {
                self.selection.clear();
                self.extension = None;
                self.overlay = Overlay::None;
            }
            annotations::Completion::Remove => {
                if let Overlay::Highlights(v) = &mut self.overlay {
                    v.after_remove(&self.annotations, numbering, cx.theme);
                }
            }
            annotations::Completion::Note | annotations::Completion::Import => {
                if let Overlay::Highlights(v) = &mut self.overlay
                    && v.saved(cx.theme)
                {
                    self.overlay = Overlay::None;
                }
            }
        }
        self.annotations.resolve(self.cache.generation, &self.worker);
        cx.redraw();
    }
    /// The displayed page, when its bookmark can be toggled: laid out in the
    /// current layout.
    fn bookmark_page(&self) -> Option<usize> {
        let laid_out = !self.layout.busy();
        self.shown.as_ref().filter(|p| laid_out && p.generation == self.cache.generation).map(|p| p.number)
    }
    /// The displayed page shows the bookmark mark.
    pub(super) fn page_bookmarked(&self) -> bool {
        self.shown.as_ref().is_some_and(|p| self.annotations.bookmarked(p.number))
    }
    /// After annotation state changed: plain reading shows it only as the
    /// page's ribbon (highlights come with the page rendered again), so a
    /// frame is needed only for that or for an open overlay.
    pub(super) fn redraw_for_annotations(&self, bookmarked: bool, cx: &mut EventCx) {
        if !matches!(self.overlay, Overlay::None) || self.page_bookmarked() != bookmarked {
            cx.redraw();
        }
    }
    /// Toggles the bookmark on the displayed page (the corner tap, the menu's
    /// ribbon or a confirmed removal). Bookmarks with a note are removed only
    /// after asking.
    pub(super) fn toggle_bookmark(&mut self, confirmed: bool, cx: &mut EventCx) {
        let Some(page) = self.bookmark_page() else {
            cx.contextual_toast(annotations::NOT_READY, None);
            return;
        };
        match self.annotations.toggle_bookmark(self.cache.generation, page, confirmed, &self.worker) {
            Err(message) => cx.contextual_toast(message, None),
            // Added when the page's opening words arrive (`Reply::Opening`).
            Ok(annotations::Toggle::Requested | annotations::Toggle::Removed) => {}
            Ok(annotations::Toggle::Confirm) => {
                let several = self.annotations.bookmarks_on(page).len() > 1;
                let message = if several {
                    "This page has several bookmarks, and one has a note. Removing them deletes the note too."
                } else {
                    "This bookmark has a note. Removing the bookmark deletes the note too."
                };
                self.overlay = Overlay::RemoveBookmark(Box::new(ConfirmDelete::new(
                    cx.theme,
                    self.screen,
                    (),
                    "Remove bookmark and its note?",
                    message.into(),
                )));
            }
        }
        cx.redraw();
    }
    /// Page geometry for the open book: fixed-page geometry for PDFs and
    /// comics (ignoring reflowable text margins), reflowable geometry otherwise.
    pub(super) fn page_geometry(&self, dpi: f32) -> crate::page_layout::PageGeometry {
        if self.pdf.is_some() {
            self.settings.page_layout.fixed_geometry(self.screen.w, self.screen.h, dpi)
        } else {
            self.settings.page_layout.geometry(self.screen.w, self.screen.h, dpi)
        }
    }
    /// Where the bookmark mark hangs, for the current margins.
    #[cfg(test)]
    pub(super) fn mark_rect(&self, t: &Theme) -> Rect {
        self.mark_in(t, &self.page_geometry(t.dpi))
    }
    /// Where the bookmark mark hangs in `geometry`.
    pub(super) fn mark_in(&self, t: &Theme, geometry: &crate::page_layout::PageGeometry) -> Rect {
        reader::bookmark_mark(self.screen, geometry.side, |mm| t.mm(mm))
    }
    /// The bookmark corner's side in pixels, when the corner tap is on.
    pub(super) fn bookmark_corner(&self, t: &Theme) -> Option<i32> {
        self.settings.bookmark_corner.then(|| t.mm(reader::BOOKMARK_CORNER_MM))
    }
}
