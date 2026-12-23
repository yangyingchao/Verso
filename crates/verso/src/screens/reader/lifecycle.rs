//! Saving as the reader goes and when it stops: positions reach the
//! position writer only after they are on screen (`after_present`), and
//! sleep, close and quit share one teardown (`stop_pending`, `save_all`).
use super::{Action, LayoutState, Leave, Overlay, Reader};
use crate::document::thread::Command;
use crate::stats::tracker::{Moment, PageMark};
use crate::store::position::Presented;
use std::time::{SystemTime, UNIX_EPOCH};

impl Reader {
    /// Only a complete matching layout may become reading/persisted presentation.
    /// A full-layout fallback under Text is still a preview until finalization.
    pub(super) fn presentation_ready(&self) -> bool {
        !self.layout.busy()
            && !self.bars.pages_stale
            && !self.trying_text()
            && self.shown.as_ref().is_some_and(|p| p.generation == self.cache.generation && p.dark == self.dark)
    }
    pub(super) fn save(&mut self) {
        if !self.save_pending || !self.presentation_ready() {
            return;
        }
        let Some(page) = &self.shown else {
            return;
        };
        let progress = self.bars.progress(page);
        let position = Presented {
            position: page.position.clone(),
            page: page.number,
            progress,
            raw_progress: (page.progress != progress).then_some(page.progress),
            hidden_sections: self.sections_pruned.then(|| self.hidden_sections.clone()),
            speed: (self.bars.speed.samples > 0).then_some(self.bars.speed),
            at: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()),
        };
        match self.persistence.save(position) {
            Ok(()) => {
                self.save_pending = false;
                self.sections_pruned = false;
            }
            Err(e) => {
                self.save_error = Some(format!("{e:#}"));
                self.worker.waker().wake();
            }
        }
    }
    /// Carries the global reading speed over to the next new book. Written
    /// on close and sleep, not per page turn.
    pub(super) fn save_seed(&mut self) {
        if self.bars.unsaved_seed && self.bars.global_speed.value().is_some() {
            self.persistence.seed(self.bars.global_speed);
            self.bars.unsaved_seed = false;
        }
    }
    /// Shared eligibility for reading time and speed: overlays interrupt both.
    pub(super) fn reading_bare(&self) -> bool {
        self.presentation_ready()
            && self.recovery.is_none()
            && !self.covered
            && matches!(self.overlay, Overlay::None)
            && self.selection.selected.is_none()
            && !self.selection.extending
            && self.extension.is_none()
            && self.search_bar.is_none()
            && !self.card_visible()
    }
    /// Times only the presented bare page; pauses/checkpoints retain the existing FIFO.
    pub(super) fn track_reading(&mut self, at: Moment) {
        match &self.shown {
            Some(page) if self.reading_bare() => {
                let mark = PageMark { generation: page.generation, number: page.number, offset: page.offset };
                self.stats.show(at, mark, self.stats_turn);
            }
            _ => self.stats.pause(at),
        }
        if self.stats.checkpoint_due(at.mono) {
            self.persistence.stats(self.stats.take(at.mono));
        }
    }
    /// Sleep, close and quit: the sitting ends and goes to the position
    /// writer ahead of its barrier.
    pub(super) fn stop_reading(&mut self) {
        let at = Moment::now();
        self.stats.stop(at);
        let sittings = self.stats.take(at.mono);
        if !sittings.is_empty() {
            self.persistence.stats(sittings);
        }
    }
    pub(super) fn flush_position(&mut self) -> anyhow::Result<()> {
        // Only after_present may submit a position. A page received immediately
        // before sleep/close may not have reached the display yet.
        let result = self.persistence.flush();
        self.persistence.drain().for_each(drop);
        self.collect_history_notice();
        self.save_error = result.as_ref().err().map(|e| format!("{e:#}"));
        if let Err(e) = &result {
            log::error!("completing position saves: {e:#}");
        }
        result.map_err(|e| anyhow::anyhow!("Couldn't save your place: {e:#}"))
    }
    /// Optional history feedback survives a required-save barrier. A later
    /// successful position/status operation cannot clear an earlier omission.
    pub(super) fn collect_history_notice(&mut self) {
        for outcome in self.persistence.drain_history() {
            if outcome.notice().is_some() {
                self.history_notice = Some(self.history_notice.map_or(outcome, |old| old.max(outcome)));
            }
        }
    }
    pub(super) fn finish_history_notice(&mut self) -> anyhow::Result<()> {
        self.collect_history_notice();
        match self.history_notice.take() {
            Some(outcome) => Err(outcome.into()),
            None => Ok(()),
        }
    }
    /// Sleep, close and quit: drops what is under way over the page, so no
    /// reply lands on a reader that has stopped.
    pub(super) fn stop_pending(&mut self) {
        self.batching = false;
        self.pending_turn = false;
        if let LayoutState::Finalizing { pending_step } = &mut self.layout {
            *pending_step = None;
        }
        self.extension = None;
        self.annotations.cancel_import();
        self.selection.sleep();
        self.search.cancel(&self.worker);
        self.highlight = None;
        self.highlight_pending = None;
        self.highlight_found = None;
        self.link_pending = None;
        self.image_pending = None;
        if let Some(worker) = &self.dictionary {
            worker.cancel();
        }
    }
    /// Sleep, close and quit: writes everything still pending, keeping what
    /// was set on the layout screen. Every step runs even when one before it
    /// fails (a settings error mustn't lose the place); the first error wins.
    pub(super) fn save_all(&mut self) -> anyhow::Result<()> {
        self.leave_layout();
        let settings = self.flush_text_settings();
        let annotations = self.annotations.flush();
        self.stop_reading();
        let position = self.flush_position();
        self.save_seed();
        let result = settings.and(annotations).and(position);
        self.required_save_failed = result.is_err();
        if result.is_ok() {
            self.recovery = None;
        }
        result
    }
    /// Close and quit also write the dictionary preferences; sleep doesn't wait for them.
    pub(super) fn save_all_and_dictionary(&mut self) -> anyhow::Result<()> {
        let saved = self.save_all();
        let dictionary = self.dictionary.as_ref().map_or(Ok(()), |w| w.flush());
        let result = saved.and(dictionary);
        self.required_save_failed = result.is_err();
        result
    }
    pub fn close(&mut self) -> anyhow::Result<()> {
        self.stop_pending();
        // Close can't wait behind the hash of a large book that isn't in the index.
        self.annotations.stop_loading();
        // Flush `sync_seen` to `books/<id>.json` before `sync_closed` may send
        // a `Job::Flush` that reads it on `verso-sync`.
        let saved = self.save_all_and_dictionary();
        self.sync_closed();
        saved?;
        // Reuse ordinary close feedback once; no required save failed and no
        // automatic history recovery is promised by another Close/Exit.
        self.finish_history_notice()?;
        // Retain only already-presented context after the required durable gate.
        // Home must not keep the page buffers or infer context from a saved index.
        self.closed_home = self.home_reading();
        self.release_document();
        Ok(())
    }

    /// Only called after the reader confirms losing unsaved changes. Do not
    /// export a failed position to Sync or use it as Home's reading context.
    pub(super) fn leave_unsaved(&mut self, leave: Leave) -> Action {
        self.stop_pending();
        self.annotations.stop_loading();
        self.cancel_finished();
        self.persistence.discard_unsaved();
        self.end_sync_session();
        self.closed_home = None;
        self.release_document();
        self.recovery = None;
        self.leave = leave;
        Action::Pop
    }

    fn release_document(&mut self) {
        // The page buffers go before the book thread trims the heap on Close.
        self.shown = None;
        self.last_presented = None;
        // Never presented, so never sent; a reopen derives it again.
        self.page_status = None;
        self.cache.reset(self.cache.generation);
        self.worker.send(Command::Close);
    }
}

impl Reader {
    pub(super) fn save_for_relayout(&mut self) -> anyhow::Result<()> {
        let overlay = std::mem::replace(&mut self.overlay, Overlay::None);
        let result = self.save_all_and_dictionary();
        self.overlay = overlay;
        result?;
        self.finish_history_notice()
    }
}

impl Reader {
    pub fn opening_cover(&mut self, cover: Option<crate::library::covers::CoverImage>) {
        self.lifecycle_cover = cover;
    }
    pub(in crate::screens) fn loading_cover(&self) -> Option<crate::library::covers::CoverImage> {
        self.lifecycle_cover.clone()
    }
    pub(super) fn draw_opening(&mut self, cx: &mut crate::ui::widget::DrawCx) {
        use crate::gfx::{HAlign, Icon};
        use crate::ui::layout::ReferenceViewport;
        use crate::ui::theme::{INK, SECONDARY, TypeRole};
        let v = ReferenceViewport::new(self.screen);
        let t = cx.theme.with_reference(v);
        let wide = self.screen.w > self.screen.h;
        let mut hints = vec![];
        let mut c = crate::ui::widget::DrawCx::new(cx.canvas, cx.text, cx.icons, &t, &mut hints);
        let title = if self.metadata.title.is_empty() {
            self.book_path.as_deref().map(super::file_title).unwrap_or_default()
        } else {
            self.metadata.title.clone()
        };
        if let Some(error) = &self.error {
            let locked = error.to_ascii_lowercase().contains("password");
            let heading = if locked { "Password-protected PDF" } else { "Couldn't open book" };
            let explanation = if locked {
                "This PDF is protected by a password and cannot be opened in Verso."
            } else {
                "Verso couldn't read this file."
            };
            let w = v.logical_width as f32;
            let h = v.logical_height as f32;
            let body_w = (w - if wide { 128. } else { 64. }).min(300.);
            let heading_style =
                t.text(TypeRole::Heading).family(crate::gfx::Family::Serif).size(t.px_f32(22.)).leading(1.2);
            let title_style =
                t.text(TypeRole::Heading).family(crate::gfx::Family::Serif).size(t.px_f32(14.)).leading(1.25);
            let body_style = t.text(TypeRole::Body).size(t.px_f32(13.)).leading(1.45);
            let saved_style = t.text(TypeRole::Body).size(t.px_f32(12.)).leading(1.4).gray(SECONDARY);
            let saved = "The book stays in your library. Reading progress is unchanged.";
            let measure = |text: &mut crate::gfx::TextRenderer, s: &str, style| {
                text.measure(s, style, Some(t.px_f32(body_w))).1.ceil() / v.scale
            };
            let hh = measure(c.text, heading, heading_style);
            let th = measure(c.text, &title, title_style);
            let bh = measure(c.text, explanation, body_style);
            let sh = measure(c.text, saved, saved_style);
            let total = 24. + 16. + hh + 16. + th + 6. + 11. + 16. + bh + 12. + sh;
            let mut y = (h - 60. - total) / 2.;
            c.icon(Icon::PanelAlert, v.rect(w / 2. - 12., y, 24., 24.), t.px(24.), INK);
            y += 40.;
            c.paragraph(heading, heading_style, v.rect((w - body_w) / 2., y, body_w, hh), HAlign::Center);
            y += hh + 16.;
            c.paragraph(&title, title_style, v.rect((w - body_w) / 2., y, body_w, th), HAlign::Center);
            y += th + 6.;
            let format = self
                .book_path
                .as_deref()
                .and_then(crate::library::format::BookFormat::from_path)
                .map(|f| f.extension().to_uppercase())
                .unwrap_or_default();
            c.line(
                &format,
                t.text(TypeRole::Body).size(t.px_f32(11.)).gray(SECONDARY),
                v.rect((w - body_w) / 2., y, body_w, 11.),
                HAlign::Center,
            );
            y += 27.;
            c.paragraph(explanation, body_style, v.rect((w - body_w) / 2., y, body_w, bh), HAlign::Center);
            y += bh + 12.;
            c.paragraph(saved, saved_style, v.rect((w - body_w) / 2., y, body_w, sh), HAlign::Center);
            c.canvas.fill_rect(v.rect(0., h - 60., w, 1.), crate::ui::theme::RULE);
            let button = v.rect(w - 120., h - 50., 104., 40.);
            self.open_back.place(button, &t);
            self.open_back.draw(&mut c);
        } else {
            let mut x = 40.;
            let mut y = if wide { 130. } else { 120. };
            let mut w = if wide { 400. } else { 280. };
            if let Some(image) = &self.lifecycle_cover {
                let cw = if wide { 128. } else { 132. };
                let ch = cw * image.height() as f32 / image.width() as f32;
                let r = v.rect(
                    if wide { 64. } else { (360. - cw) / 2. },
                    if wide { (360. - ch) / 2. } else { 54. },
                    cw,
                    ch,
                );
                let scaled = crate::library::covers::resize(image, r.w as u32, r.h as u32);
                scaled.blit(c.canvas, r);
                if wide {
                    x = 228.;
                    w = 212.;
                } else {
                    y = 54. + ch + 24.;
                }
            }
            use crate::screens::books::captions::{Caption, title as display_title};
            let book = self.finished_current();
            let area = v.rect(x, y, w, 102.);
            let heading = t.text(TypeRole::Heading).family(crate::gfx::Family::Serif).size(t.px_f32(22.)).leading(1.18);
            let meta = t.text(TypeRole::Body).size(t.px_f32(13.)).gray(SECONDARY);
            let name = display_title(&book);
            let caption = Caption::for_line(&book, c.text, heading, area.w);
            let align = if wide { HAlign::Left } else { HAlign::Center };
            caption.draw(&mut c, area, &name, heading, meta, Some(align));
            self.opening_dots.draw_styled(
                &mut c,
                "Opening book",
                t.text(TypeRole::Body).size(t.px_f32(12.)).gray(SECONDARY),
                v.rect(x, y + 112., w, 24.),
            );
        }
        for h in hints {
            cx.hint(h.rect, h.mode);
        }
    }
}
