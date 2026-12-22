//! Frozen Phase 4 composition. Placement tests the original selection and
//! endpoint targets; results never move the card or change Reader pagination.
use super::lookups::target_rows;
use super::*;

impl Lookup {
    pub(super) fn tall(&self) -> bool {
        if self.on_wikipedia() { !self.folded } else { self.expanded }
    }
    pub(super) fn frame(&self, base: &Theme) -> Rect {
        let t = base.with_reference(crate::ui::layout::ReferenceViewport::new(self.screen));
        let s = self.screen;
        let (default, alternative) = if self.landscape() {
            (s.split_right(t.px(336.).min(s.w)).0, s.split_left(t.px(336.).min(s.w)).0)
        } else {
            let height = t.px(if self.tall() { 384. } else { 266. }).min(s.h);
            (s.split_bottom(height).0, s.split_top(height).0)
        };
        let free = |r: Rect| self.obstacles.iter().all(|o| r.intersect(o).is_none());
        if !self.fixed && !free(default) && free(alternative) { alternative } else { default }
    }
    fn definition_shown(&self) -> bool {
        !self.pending && matches!(self.state, State::Definition { .. })
    }
    pub(super) fn edit_row(&self) -> bool {
        self.keyboard.visible
    }
    pub(super) fn retry_shown(&self) -> bool {
        !self.keyboard.visible
            && !self.picking()
            && (self.tabs.error().is_some_and(Error::retryable)
                || (self.on_dictionary() && !self.pending && matches!(self.state, State::Error(_))))
    }
    pub(super) fn another_language_shown(&self) -> bool {
        !self.keyboard.visible && !self.picking() && self.tabs.needs_another_language()
    }
    pub(super) fn forms_hint(&self) -> bool {
        let russian = self
            .sets
            .iter()
            .find(|s| s.id == self.active_set)
            .is_none_or(|s| s.languages.is_empty() || s.languages.iter().any(|l| l == "ru"));
        self.forms_offer.is_some()
            && self.on_dictionary()
            && !self.pending
            && self.state == State::NoResult
            && !too_long(&self.query)
            && word_script(&self.query) == Some(Script::Cyrillic)
            && russian
    }
    pub(super) fn download_shown(&self) -> bool {
        !self.keyboard.visible
            && !self.picking()
            && (self.forms_hint() || (self.on_dictionary() && !self.pending && self.state == State::Missing))
    }
    pub(super) fn manage_shown(&self) -> bool {
        self.on_dictionary() && !self.definition_shown() && !self.keyboard.visible && !self.picking()
    }
    pub(super) fn actions_shown(&self) -> bool {
        !self.picking() && !self.keyboard.visible && self.original
    }
    pub(super) fn place(&mut self, base: &Theme) {
        let t = self.reference_theme(base);
        let t = &t;
        let keyboard = Rect::new(
            self.screen.x,
            self.screen.bottom() - t.px(if self.landscape() { 153. } else { 190. }),
            self.screen.w,
            t.px(if self.landscape() { 153. } else { 190. }),
        );
        if self.keyboard.rect() != keyboard {
            self.keyboard.place(self.screen, t);
        }
        let frame = self.frame(t);
        if self.sheet.rect() != frame {
            self.sheet = Sheet::contextual(frame, self.screen, true).expect("lookup within viewport");
        }
        let landscape = self.landscape();
        let typing = self.keyboard.visible;
        let picker = self.picking();
        let (toolbar, pane) = if landscape { frame.split_right(t.px(56.)) } else { frame.split_bottom(t.px(44.)) };
        self.toolbar = if typing || picker { Rect::default() } else { toolbar };
        let pane = if picker { frame } else { pane };
        let header = Rect::new(pane.x, pane.y, pane.w, t.px(44.));
        self.close.place(Rect::new(header.right() - t.px(44.), header.y, t.px(44.), header.h));
        let mut start = header.x + t.px(16.);
        if picker || !self.history.is_empty() || (self.on_wikipedia() && self.tabs.wikipedia().can_go_back()) {
            self.back.place(Rect { w: t.px(44.), ..header });
            start = self.back.rect().right();
        } else {
            self.back.place(Rect::default());
        }
        let resize = !landscape && !typing && !picker;
        self.expand.icon = if self.tall() { Icon::Collapse } else { Icon::Expand };
        self.expand.place(if resize {
            Rect::new(self.close.rect().x - t.px(44.), header.y, t.px(44.), header.h)
        } else {
            Rect::default()
        });
        self.heading = Rect::new(
            start,
            header.y,
            (if resize { self.expand.rect().x } else { self.close.rect().x }) - start,
            header.h,
        );
        self.place_toolbar(t);
        let row = Rect::new(pane.x, header.bottom(), pane.w, t.px(44.));
        for control in [
            &mut self.switcher,
            &mut self.other_matches,
            &mut self.edition,
            &mut self.source,
            &mut self.target,
            &mut self.service,
        ] {
            control.place(Rect::default());
        }
        self.previous.place(Rect::default());
        self.next.place(Rect::default());
        if !typing && !picker {
            if self.on_dictionary() {
                let end = row.right() - t.px(2.);
                let arrow = t.px(44.);
                self.next.place(Rect::new(end - arrow, row.y, arrow, row.h));
                let width = self.match_counter_width.max(t.px(40.));
                let previous = Rect::new(end - 2 * arrow - width, row.y, arrow, row.h);
                self.previous.place(previous);
                self.hit_count = Rect::new(previous.right(), row.y, width, row.h);
                self.switcher.place(Rect::new(row.x, row.y, previous.x - row.x, row.h));
            } else if self.on_wikipedia() {
                let (edition, rest) = row.split_left(t.px(108.).min(row.w - t.px(156.)));
                self.edition.place(edition);
                self.hit_count = rest.inset_xy(t.px(4.), 0);
                if self.tabs.wikipedia().opened().is_some() && self.tabs.wikipedia().matches().len() > 1 {
                    self.other_matches.place(rest);
                }
            } else {
                let inner = row.inset_xy(t.px(16.), 0);
                let gap = t.px(8.);
                let width = inner.w - 2 * gap;
                self.source.place(Rect::new(inner.x, row.y, width * 11 / 30, row.h));
                self.target.place(Rect::new(self.source.rect().right() + gap, row.y, width / 3, row.h));
                self.service.place(Rect::new(
                    self.target.rect().right() + gap,
                    row.y,
                    inner.right() - self.target.rect().right() - gap,
                    row.h,
                ));
                self.translate_row = row;
            }
        }
        self.divider = row.bottom();
        let bottom = pane.bottom();
        let mut content_bottom = bottom;
        if self.state == State::Missing {
            self.download.label = "Get dictionaries".into();
        } else if let Some(module) = &self.forms_offer {
            self.download.label = format!("Download ({})", file_size(module.download));
        }
        if self.manage_shown() {
            let manage = Rect::new(pane.x + t.px(16.), bottom - t.px(44.), pane.w - t.px(32.), t.px(44.));
            if self.download_shown() {
                let (first, second) = manage.split_left(manage.w / 2);
                self.download.place(first, t);
                self.manage.place(second, t);
            } else {
                self.manage.place(manage, t);
            }
            content_bottom = manage.y;
        }
        self.manage.enabled = self.manage_shown();
        self.download.enabled = self.download_shown();
        let pager = Rect::new(pane.x, content_bottom - t.px(44.), pane.w, t.px(44.));
        self.pager.reference = true;
        self.pager.compact = true;
        self.pager.place(pager, t);
        let top = row.bottom() + t.px(4.);
        let recovery = if self.retry_shown() || self.another_language_shown() { t.px(44.) } else { 0 };
        self.body_full =
            Rect::new(pane.x + t.px(16.), top, pane.w - t.px(32.), (content_bottom - top - t.px(8.) - recovery).max(1));
        self.body_paged = Rect { h: (self.body_full.h - t.px(44.)).max(1), ..self.body_full };
        self.place_list(t);
        self.body = if self.paged { self.body_paged } else { self.body_full };
        let below = Rect::new(self.body.x, self.body.bottom(), self.body.w, t.px(44.));
        self.retry.place(below, t);
        self.another_language.place(below, t);
        self.retry.enabled = self.retry_shown();
        self.another_language.enabled = self.another_language_shown();
        self.search.enabled = false;
        self.search.place(Rect::default(), t);
        if typing {
            let field_h = t.px(if self.tabs.current() == Tab::Translate { 124. } else { 44. });
            let top =
                self.keyboard.rect().y - field_h - t.px(56.) - if self.editor_error.is_some() { t.px(20.) } else { 0 };
            self.back.place(Rect::new(self.screen.x, top, t.px(44.), t.px(44.)));
            self.close.place(Rect::new(self.screen.right() - t.px(44.), top, t.px(44.), t.px(44.)));
            self.heading = Rect::new(self.back.rect().right() + t.px(4.), top, self.screen.w - t.px(96.), t.px(44.));
            self.field.place(Rect::new(
                self.screen.x + t.px(16.),
                self.heading.bottom(),
                self.screen.w - t.px(32.),
                field_h,
            ));
        }
        if let Some((_, chooser)) = &mut self.chooser {
            chooser.screen = self.screen;
            chooser.place(Rect::new(frame.x, frame.y + t.px(44.), frame.w, frame.h - t.px(44.)), t);
        }
        if let Some(p) = &mut self.picker {
            p.screen = self.screen;
            p.place(Rect::new(frame.x, frame.y + t.px(44.), frame.w, frame.h - t.px(44.)), t);
        }
    }
    pub(super) fn editor_bounds(&self, base: &Theme) -> Rect {
        let t = base.with_reference(crate::ui::layout::ReferenceViewport::new(self.screen));
        let field = t.px(if self.tabs.current() == Tab::Translate { 124. } else { 44. });
        let y = self.keyboard.rect().y - field - t.px(56.) - if self.editor_error.is_some() { t.px(20.) } else { 0 };
        Rect::new(self.screen.x, y, self.screen.w, self.screen.bottom() - y)
    }
    fn place_list(&mut self, t: &Theme) {
        let matches = self.tabs.wikipedia().listing().filter(|_| self.on_wikipedia());
        if matches.is_none() && !self.tabs.needs_target() {
            self.list = None;
            return;
        }
        self.body_full = Rect::new(
            self.body_full.x - t.px(16.),
            self.divider,
            self.body_full.w + t.px(32.),
            self.pager.rect().bottom() - self.divider,
        );
        self.body_paged = Rect { h: (self.body_full.h - t.px(44.)).max(1), ..self.body_full };
        let languages = self.tabs.languages();
        let landscape = self.landscape();
        let tall = self.tall();
        let list = self.list.get_or_insert_with(|| {
            List::new(match matches {
                Some(hits) => hits
                    .iter()
                    .enumerate()
                    .map(|(i, hit)| {
                        let mut row = Wikipedia::row(hit);
                        row.mark = self.tabs.wikipedia().selected() == Some(i);
                        row
                    })
                    .collect(),
                None => target_rows(languages),
            })
        });
        let row = t.px(if matches.is_some() {
            if landscape {
                54.
            } else if tall {
                48.
            } else {
                44.
            }
        } else {
            44.
        });
        list.place(self.body_full, row, 0);
        self.paged = list.paging().pages() > 1 && !self.keyboard.visible;
        if self.paged {
            list.place(self.body_paged, row, 0);
        }
        self.pager.set(self.restore_page.take().unwrap_or(self.pager.page), list.paging().pages());
        self.pager.incomplete = false;
        list.page = self.pager.page;
    }
}
