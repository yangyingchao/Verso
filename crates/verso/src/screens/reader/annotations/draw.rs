//! Frozen Notes, Detail, Editor and transfer presentations. Child dialogs keep
//! the caller and draft alive. Save completion belongs to the durable worker.
use super::*;
use crate::ui::theme::{RULE, SECONDARY};
use crate::ui::widgets::recovery::Recovery;
impl View {
    pub fn draw(&mut self, cx: &mut DrawCx, state: &State, numbering: PageNumbering<'_>) {
        let theme = self.theme.clone();
        let mut hints = Vec::new();
        let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, &theme, &mut hints);
        self.draw_content(&mut local, state, numbering);
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
    }
    fn draw_content(&mut self, cx: &mut DrawCx, state: &State, numbering: PageNumbering<'_>) {
        if self.subset && matches!(self.mode, Mode::List) {
            cx.fill(self.picker, PAPER);
        } else {
            cx.canvas.fill(PAPER);
        }
        let t = self.theme.clone();
        match &self.mode {
            Mode::List => self.draw_list(cx, state, numbering),
            &Mode::Detail(i) => {
                if let Some(a) = state.visible_records().get(i) {
                    let kind = a.kind;
                    let noted = a.note.is_some();
                    self.header(cx, if kind == Kind::Highlight { "Highlight" } else { "Bookmark" }, None);
                    if self.detail_pages.is_empty() {
                        let location =
                            state.pages().get(i).copied().flatten().map(|p| format_page_status(p, numbering));
                        self.layout_detail(cx, a, location);
                    }
                    self.pager.set(self.pager.page, self.detail_pages.len());
                    self.delete_note.enabled = false;
                    if let Some(blocks) = self.detail_segments.get(self.pager.page) {
                        let h = blocks.iter().map(|(_, _, h)| h).sum::<i32>();
                        let mut y = self.detail_body.y
                            + if kind == Kind::Bookmark && self.detail_pages.len() == 1 {
                                (self.detail_body.h - h).max(0) / 2
                            } else {
                                0
                            };
                        for (text, k, h) in blocks {
                            let quote = *k == 1;
                            let x = self.detail_body.x + if quote { t.px(12.) } else { 0 };
                            let r =
                                Rect::new(x, y, self.detail_body.w - if quote { t.px(12.) } else { 0 }, *h - t.px(8.));
                            if quote {
                                cx.fill(Rect::new(self.detail_body.x, y, t.hairline, r.h), RULE);
                            }
                            if *k == 2 {
                                cx.fill(Rect::new(self.detail_body.x, y, self.detail_body.w, t.hairline), RULE);
                                cx.line(text, self.detail_style(*k), Rect::new(r.x, y, r.w, t.px(44.)), HAlign::Left);
                            } else {
                                cx.paragraph(text, self.detail_style(*k), r, HAlign::Left);
                            }
                            if *k == 2 {
                                let hit = Rect::new(self.screen.right() - t.px(112.), y, t.px(96.), t.px(44.));
                                self.delete_note.place_with_hit(hit.center_box(hit.w, t.px(32.)), hit);
                                self.delete_note.enabled = state.can_save();
                                self.delete_note.draw(cx);
                            }
                            y += h;
                        }
                    }
                    self.primary.label = if kind == Kind::Bookmark { "Go to page" } else { "Go to passage" }.into();
                    let primary_w =
                        (cx.text.width(&self.primary.label, t.text(crate::ui::theme::TypeRole::Label)).ceil() as i32
                            + t.px(24.))
                        .max(t.px(104.));
                    let x = self.screen.right() - t.px(16.) - primary_w;
                    let y = self.screen.bottom() - t.px(48.);
                    self.primary.place_with_hit(
                        Rect::new(x, y, primary_w, t.px(36.)),
                        Rect::new(x, y - t.px(4.), primary_w, t.px(44.)),
                    );
                    self.edit_note.place_with_hit(
                        Rect::new(x - t.px(96.), y, t.px(88.), t.px(36.)),
                        Rect::new(x - t.px(96.), y - t.px(4.), t.px(88.), t.px(44.)),
                    );
                    self.primary.enabled = !state.pending
                        && !state.resolving
                        && state.resolved.iter().any(|e| e.index == i && e.page.is_some());
                    self.remove.enabled = state.can_save();
                    self.edit_note.enabled = state.can_save();
                    self.edit_note.label = if noted { "Edit note" } else { "Add note" }.into();
                    cx.fill(
                        Rect::new(self.screen.x, self.screen.bottom() - t.px(60.), self.screen.w, t.hairline),
                        RULE,
                    );
                    self.remove.draw(cx);
                    self.edit_note.draw(cx);
                    self.primary.draw(cx);
                    if self.detail_pages.len() > 1 {
                        self.draw_detail_pagination(cx);
                    }
                }
            }
            Mode::Note(target) => {
                let a = match target {
                    NoteTarget::New(a) => Some(a.as_ref()),
                    NoteTarget::Existing(i) => state.visible_records().get(*i),
                };
                let title = if self.original.is_empty() { "Add note" } else { "Edit note" };
                let page = match target {
                    NoteTarget::Existing(i) => state.pages().get(*i).copied().flatten(),
                    NoteTarget::New(_) => self.here,
                };
                let location = page.map(|p| format_page_status(p, numbering));
                let context = a.map(|a| {
                    (
                        [Some(a.chapter.trim()), location.as_deref()]
                            .into_iter()
                            .flatten()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · "),
                        a.quotation.clone(),
                    )
                });
                self.header(cx, title, None);
                let (excerpt, area) = self.note_layout(&t);
                if let (Some(r), Some((chapter, quote))) = (excerpt, context) {
                    cx.line(
                        &chapter,
                        self.style(11., false).gray(SECONDARY),
                        Rect::new(t.px(16.), t.px(56.), self.screen.w - t.px(32.), t.px(15.)),
                        HAlign::Left,
                    );
                    cx.fill(Rect::new(r.x - t.px(12.), r.y, t.hairline, r.h), RULE);
                    cx.paragraph(
                        &format!("“{quote}”"),
                        self.style(12., true).leading(1.5).gray(SECONDARY),
                        r,
                        HAlign::Left,
                    );
                }
                self.note.place(area);
                self.note.draw_editor(cx);
                let bottom = if self.keyboard.visible { self.keyboard.rect().y } else { self.screen.bottom() };
                let h = t.px(if self.screen.w > self.screen.h && self.keyboard.visible { 48. } else { 52. });
                let hit =
                    Rect::new(self.screen.right() - t.px(92.), bottom - h + (h - t.px(44.)) / 2, t.px(76.), t.px(44.));
                self.save_note.place_with_hit(hit.center_box(hit.w, t.px(36.)), hit);
                self.save_note.enabled = state.ready
                    && !state.pending
                    && (!self.note.value().trim().is_empty() || !self.original.is_empty());
                self.save_note.label = if state.pending { "Saving…" } else { "Save" }.into();
                self.save_note.draw(cx);
                if state.save_error.is_none() {
                    cx.line(
                        &format!("{} / 4,000", self.note.value().chars().count()),
                        self.style(11., false).gray(SECONDARY),
                        Rect::new(t.px(16.), bottom - h, t.px(140.), h),
                        HAlign::Left,
                    );
                }
                self.keyboard.draw(cx);
            }
            Mode::Import => {
                self.header(cx, if self.preview_stage { "Import preview" } else { "Import annotations" }, None);
                if !self.preview_stage {
                    let compact = self.screen.w > self.screen.h && self.keyboard.visible;
                    let y = t.px(if compact { 52. } else { 60. });
                    cx.line(
                        "KOReader sidecar path",
                        self.style(13., false).weight(crate::gfx::Weight::SemiBold),
                        Rect::new(t.px(16.), y, self.screen.w - t.px(32.), t.px(20.)),
                        HAlign::Left,
                    );
                    self.field.place(Rect::new(t.px(16.), y + t.px(28.), self.screen.w - t.px(32.), t.px(44.)));
                    self.field.draw(cx);
                }
                let stale = self.preview_path.as_ref().is_none_or(|p| p != std::path::Path::new(self.field.value()));
                let status = if state.importing {
                    "Reading and validating…".into()
                } else if let Some(e) = &state.import_error {
                    format!("Couldn't preview this import: {e}")
                } else if state.preview.is_some() && !stale {
                    import_summary(&state.preview_counts())
                } else {
                    "Enter the path to this book’s metadata.epub.lua file.".into()
                };
                let bottom = if self.keyboard.visible { self.keyboard.rect().y } else { self.screen.bottom() };
                let status_y = t.px(if self.preview_stage {
                    60.
                } else if self.screen.w > self.screen.h && self.keyboard.visible {
                    132.
                } else {
                    140.
                });
                let action_h = t.px(if !self.preview_stage && self.screen.w > self.screen.h && self.keyboard.visible {
                    48.
                } else {
                    52.
                });
                let status_height = if !self.preview_stage
                    && !state.importing
                    && state.import_error.is_none()
                    && state.preview.is_none()
                {
                    cx.text
                        .measure(&status, self.style(13., false).leading(1.4), Some((self.screen.w - t.px(32.)) as f32))
                        .1
                        .ceil() as i32
                } else {
                    (bottom - action_h - status_y - t.px(8.)).max(0)
                };
                cx.paragraph(
                    &status,
                    self.style(if self.preview_stage { 14. } else { 13. }, false).leading(1.4),
                    Rect::new(t.px(16.), status_y, self.screen.w - t.px(32.), status_height),
                    HAlign::Left,
                );
                let counts = state.preview_counts();
                self.primary.label = if self.preview_stage {
                    format!("Import {} · Update {}", counts.highlights + counts.bookmarks, counts.updates)
                } else {
                    "Preview".into()
                };
                self.primary.enabled = state.can_save()
                    && !state.importing
                    && !state.resolving
                    && (!self.preview_stage
                        || (!stale
                            && state.preview.is_some()
                            && (counts.highlights + counts.bookmarks + counts.updates > 0)));
                if self.preview_stage {
                    self.primary
                        .place(Rect::new(t.px(16.), bottom - t.px(52.), self.screen.w - t.px(32.), t.px(40.)), &t);
                } else {
                    let h = t.px(if self.screen.w > self.screen.h && self.keyboard.visible { 48. } else { 52. });
                    let hit = Rect::new(
                        self.screen.right() - t.px(92.),
                        bottom - h + (h - t.px(44.)) / 2,
                        t.px(76.),
                        t.px(44.),
                    );
                    self.primary.place_with_hit(hit.center_box(hit.w, t.px(36.)), hit);
                }
                self.primary.draw(cx);
                self.keyboard.draw(cx);
            }
            Mode::Export => {
                self.header(cx, "Export annotations", None);
                let text = match &state.export_result {
                    Some(Ok(p)) => format!("Exported to\n\n{}", p.display()),
                    Some(Err(e)) => format!("Couldn't export: {e}"),
                    None => "Exporting…".into(),
                };
                if self.detail_pages.is_empty() {
                    self.detail_pages =
                        cx.text.pages(&text, self.style(14., false), self.detail_body.w, self.detail_body.h);
                }
                self.pager.set(self.pager.page, self.detail_pages.len());
                if let Some(text) = self.detail_pages.get(self.pager.page) {
                    cx.paragraph(text, self.style(14., false), self.detail_body, HAlign::Left);
                }
                if self.detail_pages.len() > 1 {
                    self.draw_detail_pagination(cx);
                }
                self.primary.label =
                    if matches!(state.export_result, Some(Err(_))) { "Retry export" } else { "Done" }.into();
                self.primary.enabled = !state.exporting;
                self.primary.draw(cx);
            }
        }
        if state.pending {
            cx.line(
                "Saving…",
                self.style(11., false).gray(SECONDARY),
                Rect::new(t.px(16.), t.px(24.), t.px(160.), t.px(18.)),
                HAlign::Right,
            );
        }
        if state.save_error.is_some() && !state.pending && !self.error_shown {
            self.draw_dialog(
                cx,
                "Couldn't save annotations",
                "Your changes are not saved. Keep them here and retry saving.",
                "Retry saving",
            );
        } else if let Some(prompt) = self.prompt {
            let (title, body, action) = match prompt {
                Prompt::Discard(_) => ("Discard changes?", "Your note has unsaved changes.", "Discard"),
                Prompt::Blank(_) | Prompt::DeleteNote(_) => {
                    ("Delete note?", "The highlight or bookmark will be kept.", "Delete note")
                }
                Prompt::Remove(_) => {
                    ("Remove annotation?", "This removes the annotation and its attached note.", "Remove")
                }
            };
            self.draw_dialog(cx, title, body, action);
        } else {
            self.recovery = None;
            if state.save_error.is_some() && !state.pending {
                let bottom = if self.keyboard.visible { self.keyboard.rect().y } else { self.screen.bottom() };
                let hit = crate::ui::widgets::recovery::persistent(
                    cx,
                    Rect::new(t.px(16.), bottom - t.px(48.), t.px(96.), t.px(44.)),
                    true,
                );
                self.unsaved_hit = Some(hit);
            } else {
                self.unsaved_hit = None;
            }
        }
    }

    fn draw_dialog(&mut self, cx: &mut DrawCx, title: &str, body: &str, action: &str) {
        if self.recovery.is_none() {
            self.recovery = Recovery::new(self.screen, &self.theme, cx.text, title, body, 0, "Keep editing");
        }
        if let Some(v) = &mut self.recovery {
            v.buttons[1].label = action.into();
            v.sheet.draw(cx);
            Recovery::body(cx, &v.sheet, v.areas, title, body, &[]);
            for b in &v.buttons {
                b.draw(cx);
            }
            v.sheet.draw_border(cx);
        }
    }
    pub fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"pagination_fit_error":self.universal.fit_error,"pagination_geometry":format!("{:?}",self.universal.geometry),"tabs":self.tabs.map(|r|[r.x,r.y,r.w,r.h]),"overflow":[self.overflow.rect().x,self.overflow.rect().y,self.overflow.rect().w,self.overflow.rect().h],"menu":self.menu.as_ref().map(|m|m.item_rects(&self.theme).iter().map(|r|[r.x,r.y,r.w,r.h]).collect::<Vec<_>>()),"path":self.field.value(),"list_rect":[self.list_rect.x,self.list_rect.y,self.list_rect.w,self.list_rect.h],"dialog":self.recovery.as_ref().map(|v|v.buttons.iter().map(|b|{let r=b.rect();[r.x,r.y,r.w,r.h]}).collect::<Vec<_>>()),"edit":[self.edit_note.rect().x,self.edit_note.rect().y,self.edit_note.rect().w,self.edit_note.rect().h],"remove":[self.remove.rect().x,self.remove.rect().y,self.remove.rect().w,self.remove.rect().h],"delete_note":[self.delete_note.rect().x,self.delete_note.rect().y,self.delete_note.rect().w,self.delete_note.rect().h],"detail_page":self.pager.page,"detail_pages":self.detail_pages.len(),"mode":match self.mode {Mode::List=>"list",Mode::Detail(_)=>"detail",Mode::Note(_)=>"editor",Mode::Import=>"import",Mode::Export=>"export"},"ids":self.ids,"page":self.navigation.displayed,"pages":self.row_pages.len(),"filter":self.filter.selected,"rows":self.rows.iter().map(|(i,r)|serde_json::json!({"index":i,"rect":[r.x,r.y,r.w,r.h]})).collect::<Vec<_>>(),"keyboard":self.keyboard.visible,"draft":self.note.value(),"prompt":self.prompt.is_some(),"save":[self.save_note.rect().x,self.save_note.rect().y,self.save_note.rect().w,self.save_note.rect().h],"primary":[self.primary.rect().x,self.primary.rect().y,self.primary.rect().w,self.primary.rect().h]})
    }
}
