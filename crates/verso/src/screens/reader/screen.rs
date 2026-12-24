//! `impl Screen` for `Reader`: `draw`, keys, touches (through `gesture`),
//! batches, ticks, idle and background work, presenting, sleep and quit.
use super::draw::bar_data;
use super::*;

impl Screen for Reader {
    fn notice_context(&self) -> u64 {
        crate::ui::widgets::toast::context((
            &self.id,
            self.cache.generation,
            self.target,
            self.target_part,
            self.shown.as_ref().map(|p| (p.generation, p.number, p.part, &p.position.0, Arc::as_ptr(p) as usize)),
            self.jump,
            self.next_image,
            self.next_link,
            self.selection.notice_context(),
            (
                self.annotations.revision,
                self.annotations.can_save(),
                self.annotations.can_toggle(),
                self.pages,
                self.page_map_generation,
                self.toc.len(),
                self.layout.busy(),
            ),
            (
                std::mem::discriminant(&self.overlay),
                match &self.overlay {
                    Overlay::Lookup(lookup) => lookup.notice_context(),
                    Overlay::Contents(contents) => contents.notice_context(),
                    _ => 0,
                },
            ),
            (
                &self.search.query,
                self.search.current,
                self.search.list_page,
                self.finished_session.seq,
                self.finished_session.reply.as_ref().map(|reply| reply.seq),
            ),
        ))
    }

    fn notice_area(&self, screen: Rect, _theme: &Theme) -> Rect {
        let panel = match &self.overlay {
            Overlay::Text(v) => Some(v.sheet_rect()),
            Overlay::Fonts(v) => Some(v.sheet_rect()),
            Overlay::PageView(v) => Some(v.sheet_rect()),
            Overlay::Lookup(v) => Some(v.rect(_theme)),
            Overlay::Search(v) => return v.notice_area(screen),
            _ => None,
        };
        if let Some(panel) = panel {
            return if panel.x > screen.x {
                Rect { w: panel.x - screen.x, ..screen }
            } else {
                Rect { h: panel.y - screen.y, ..screen }
            };
        }
        let geometry = self.page_geometry(_theme.dpi);
        Rect { h: geometry.bottom_bar.map_or(screen.h, |r| r.y - screen.y), ..screen }
    }

    fn set_dark(&mut self, dark: bool, cx: &mut EventCx) {
        self.settings.dark_mode = dark;
        self.settings_seen = self.store.settings_saves();
        if self.dark == dark {
            return;
        }
        self.dark = dark;
        self.worker.set_dark(dark);
        self.cache.reset(self.cache.generation);
        self.opening_notice_at = None;
        if self.shown.is_none() {
            cx.redraw();
        }
        if !self.layout.busy() && self.pages > 0 {
            self.request_target();
        }
    }

    /// Reading and snapshotted I4.2 tools can follow a supported motion sensor.
    /// Active gestures, recovery, selection and in-flight layout keep ownership.
    fn can_auto_turn(&self) -> bool {
        self.recovery.is_none()
            && !self.layout.running()
            && matches!(
                self.overlay,
                Overlay::None
                    | Overlay::Layout(_)
                    | Overlay::PageView(_)
                    | Overlay::End(_)
                    | Overlay::ImageViewer(_)
                    | Overlay::Highlights(_)
                    | Overlay::Lookup(_)
            )
            && !matches!(&self.overlay,Overlay::Layout(v) if v.deadline().is_some())
            && !matches!(&self.overlay,Overlay::Highlights(v) if v.editing_note())
            && !matches!(&self.overlay,Overlay::Lookup(l) if l.editing())
            && (self.selection.selected.is_none() || matches!(self.overlay, Overlay::Lookup(_)))
            && !self.selection.extending
            && self.extension.is_none()
            && self.search_bar.is_none()
    }
    fn can_relayout(&self) -> bool {
        self.recovery.is_none()
            && !matches!(&self.overlay,Overlay::Highlights(v) if v.editing_note())
            && !matches!(&self.overlay,Overlay::Lookup(v) if v.editing())
    }
    fn waiting_for_dark(&self) -> bool {
        self.error.is_none()
            && !matches!(self.overlay, Overlay::Layout(_))
            && self.shown.as_ref().is_some_and(|p| p.dark != self.dark)
    }

    fn fills_canvas(&self) -> bool {
        self.shown.as_ref().is_some_and(|p| p.dark == self.dark) || self.waiting_for_open()
    }

    fn keeps_canvas(&self) -> bool {
        self.waiting_for_open()
    }

    /// The bars keep the reading of the reader's last own redraw (see
    /// `draw`); only the Reader Menu and the Layout overlay show it live.
    fn shows_live_battery(&self) -> bool {
        matches!(self.overlay, Overlay::Menu(_) | Overlay::Layout(_))
    }

    /// Plain reading (no selection, highlight extension or search bar) and
    /// the Reader Menu, which the drawer replaces.
    fn allows_top_drawer(&self) -> bool {
        if self.recovery.is_some() {
            return false;
        }
        match self.overlay {
            Overlay::Menu(ref menu) => !menu.editing(),
            Overlay::None => {
                self.selection.selected.is_none()
                    && !self.selection.extending
                    && self.extension.is_none()
                    && self.search_bar.is_none()
            }
            _ => false,
        }
    }

    fn top_drawer_book(&self) -> Option<TopDrawerBook> {
        Some(TopDrawerBook {
            title: self.metadata.title.clone(),
            searchable: self.pdf.is_none() || self.metadata.searchable,
        })
    }

    fn on_top_drawer_book(&mut self, action: TopDrawerBookAction, cx: &mut EventCx) -> Action {
        match action {
            TopDrawerBookAction::CloseBook => self.leave_book(Leave::Home, cx),
            #[cfg(test)]
            TopDrawerBookAction::Search => {
                self.open_search(None, cx);
                Action::None
            }
        }
    }

    fn top_drawer_opened(&mut self) {
        self.offer_answer(offer::Answer::Stay, None);
        // Settings opens from the drawer: a pending text or layout save would
        // otherwise be written over what it changes. A failure shows in the pill.
        let _ = self.flush_text_settings();
        if matches!(self.overlay, Overlay::Menu(_)) {
            self.overlay = Overlay::None;
        }
    }

    fn draw(&mut self, cx: &mut DrawCx) {
        if self.waiting_for_open() {
            return;
        }
        let t = cx.theme;
        // The clock and battery change only with the reader's own redraws
        // (a new page, closing an overlay, wake), never with a battery poll
        // alone. The layout screen shows them live.
        let bare = matches!(self.overlay, Overlay::None);
        if self.bars.live_due || bare && !self.bars.drawn_bare || matches!(self.overlay, Overlay::Layout(_)) {
            self.bars.clock = crate::clock::LocalTime::now();
            self.bars.battery = cx.battery;
            self.bars.live_due = false;
        }
        self.bars.drawn_bare = bare;
        if let Overlay::ImageViewer(viewer) = &mut self.overlay {
            viewer.draw(cx);
            self.recovery_draw(cx);
            return;
        }
        if let Overlay::Layout(view) = &mut self.overlay {
            // Full screen: the page underneath isn't drawn.
            let data = bar_data(
                &self.toc,
                &self.metadata,
                &self.page_map,
                self.shown.as_deref(),
                self.target,
                self.pages,
                &self.bars,
            );
            view.draw(cx, &data);
            self.recovery_draw(cx);
            return;
        }
        // Once per draw: the bars, the bookmark mark and the folded search bar.
        let geometry = self.page_geometry(t.dpi);
        let local_failure = matches!(self.overlay, Overlay::Highlights(_))
            || (self.card_visible() && self.offer.card().is_some_and(|c| c.failed));
        let unsaved = self.unsaved() && !local_failure;
        let render_failed = self.error.is_some() && self.shown.is_some() && !local_failure;
        let actionable = unsaved || render_failed;
        self.unsaved_hit = None;
        if let Some(page) = &self.shown {
            if page.dark == self.dark {
                match page.color {
                    crate::gfx::ColorMode::Gray8 => cx.canvas.set_gray(&page.pixels),
                    crate::gfx::ColorMode::Color32 => cx.canvas.set_rgba_opaque(&page.pixels),
                }
            }
            let layout = &self.settings.page_layout;
            if layout.top.on || layout.bottom.on || layout.progress != crate::page_layout::ProgressLine::Off {
                let started = Instant::now();
                if layout.chapter_marks && self.bars.ticks.is_none() {
                    let ticks = bar_data(
                        &self.toc,
                        &self.metadata,
                        &self.page_map,
                        Some(page),
                        self.target,
                        self.pages,
                        &self.bars,
                    )
                    .chapter_starts();
                    self.bars.ticks = Some(ticks);
                }
                let mut data = bar_data(
                    &self.toc,
                    &self.metadata,
                    &self.page_map,
                    Some(page),
                    self.target,
                    self.pages,
                    &self.bars,
                );
                data.unsaved = actionable;
                if !unsaved && !self.owns_save_recovery() && matches!(self.overlay, Overlay::None | Overlay::Layout(_))
                {
                    data.processing = self.processing_message();
                }
                self.unsaved_hit = if render_failed && !unsaved {
                    bars::draw_status(cx, layout, &geometry, &data, self.is_rtl(), "Layout failed")
                } else {
                    bars::draw(cx, layout, &geometry, &data, self.is_rtl())
                };
                log::debug!("bars drawn in {} us", started.elapsed().as_micros());
            }
        } else {
            self.draw_opening(cx);
        }
        let matching_page = self.shown.as_ref().is_some_and(|p| p.dark == self.dark);
        if let Some(page) = &self.shown
            && page.dark == self.dark
        {
            // About 0.2 mm on gray screens, half as thick again in colour so
            // a line reads at Kaleido's half-resolution colour.
            let line = t.mm(0.2).max(1);
            let line = if cx.canvas.mode() == crate::gfx::ColorMode::Color32 { line * 3 / 2 } else { line };
            crate::document::thread::Paint::draw(&page.painted, cx.canvas, line);
        }
        if let Some(page) = &self.shown
            && page.dark == self.dark
        {
            self.selection.draw_fill(cx, page);
        }
        self.draw_search_marks(cx);
        if matching_page
            && !self.layout.busy()
            && !self.search.stale(self.cache.generation)
            && let Some((_, rects)) = &self.highlight
        {
            for rect in rects {
                let line = t.with_reference(crate::ui::layout::ReferenceViewport::new(self.screen)).px(2.5);
                cx.fill(Rect::new(rect.x, rect.bottom() - line, rect.w, line), INK);
            }
        }
        // Looked up at draw time, so toggling never renders the page again.
        let mark = self.mark_in(t, &geometry);
        if self.page_bookmarked() {
            cx.icons.draw(cx.canvas, Icon::BookmarkRibbon, mark, INK);
        }
        if let Some(bar) = &mut self.extension {
            bar.draw(cx, self.target, self.pages, self.selection.busy() || self.layout.running());
        }
        // After the bar, so a handle over its buttons stays visible.
        if matching_page {
            self.selection.draw(cx, self.handle_cover(t));
        }
        // Folded, the search bar shows in the bottom bar's band (the page
        // bars' geometry), or on the bottom edge; with no page there is
        // nothing to fold onto.
        if !self.selection.extending
            && self.search_bar.as_ref().is_some_and(|bar| !bar.folded() || self.shown.is_some())
            && let Some(bar) = &mut self.search_bar
        {
            if let Some((_, rects)) = &self.highlight {
                bar.auto_fold(rects);
            }
            bar.set_updating(self.layout.busy() || self.search.stale(self.cache.generation));
            bar.bottom_clearance(geometry.bottom);
            bar.place_folded(geometry.bottom_bar);
            bar.draw(cx, &self.search);
        }
        // Return belongs only to Reader Menu; the server offer keeps its own pill.
        let bottom = self.screen.bottom() - t.mm(1.5);
        self.draw_pill(cx, bottom);
        if self.card_visible()
            && let Some(card) = self.offer.card()
        {
            card.draw(cx);
        }
        let identity = self.navigation_identity();
        let return_reference = self.back.as_ref().map(|_| self.back_label());
        match &mut self.overlay {
            Overlay::None => {}
            Overlay::Menu(menu) => {
                let reading_page = self.shown.as_ref().map_or(self.target, |p| p.number);
                // The slider owns only an active scrub draft. Reconcile at draw time
                // with the same raster as the reading bars, including after a slow
                // lift (Cancel) or a reply received while the thumb was held.
                // display() alone cannot synchronize those event orderings.
                if !menu.progress.is_dragging() && menu.deadline().is_none() {
                    menu.progress.value = reading_page as f32;
                }
                // Numeric/slider drafts address actual current-layout Screen pages.
                let page = (menu.progress.value as usize).min(self.pages.saturating_sub(1));
                let here = self.shown.as_ref().filter(|p| p.number == page && p.generation == self.cache.generation);
                let title = reader::chapter(&self.toc, page).map(|i| self.toc[i].title.as_str()).unwrap_or("Book");
                let percent = here
                    .map(|p| reader::bars::book_percent(p.number, self.pages.saturating_sub(1), self.bars.progress(p)));
                let laid_out = !self.layout.busy() && self.pages > 0 && !self.bars.pages_stale && self.error.is_none();
                let on = self.shown.as_ref().is_some_and(|p| self.annotations.bookmarked(p.number));
                menu.set_bookmark(on, laid_out && !self.annotations.checking());
                let numbering = PageNumbering {
                    map: &self.page_map,
                    mode: self.settings.page_numbers(),
                    hidden: &self.bars.hidden,
                };
                menu.draw(
                    cx,
                    &MenuBook {
                        chapter: title,
                        page,
                        pages: self.pages,
                        percent,
                        pages_ready: laid_out,
                        pages_stale: self.bars.pages_stale,
                        numbering,
                        identity,
                        return_reference: return_reference.as_deref(),
                        pending: self.turn_pending || self.jump != 0,
                        previous_chapter: self.toc.iter().any(|c| !c.position.0.is_empty() && c.page < reading_page),
                        next_chapter: self.toc.iter().any(|c| !c.position.0.is_empty() && c.page > reading_page),
                    },
                );
            }
            Overlay::Text(sheet) => sheet.draw(cx, &self.settings.typography),
            Overlay::PageView(sheet) => sheet.draw(cx),
            Overlay::Layout(_) => {}
            Overlay::Fonts(fonts) => fonts.draw(cx),
            Overlay::Contents(contents) => contents.draw(cx),
            Overlay::Lookup(lookup) => lookup.draw(cx),
            Overlay::SelectionActions(actions) => actions.draw(cx),
            Overlay::Search(view) => {
                let numbering = PageNumbering {
                    map: &self.page_map,
                    mode: self.settings.page_numbers(),
                    hidden: &self.bars.hidden,
                };
                view.draw(cx, &mut self.search, &self.toc, self.cache.generation, numbering);
            }
            Overlay::Highlights(view) => {
                let numbering =
                    PageNumbering { map: &self.page_map, mode: self.settings.page_numbers(), hidden: Hidden::none() };
                view.draw(cx, &self.annotations, numbering);
            }
            Overlay::Footnote(note) => note.draw(cx),
            Overlay::RemoveBookmark(confirm) => confirm.draw_reference(cx),
            Overlay::Install(sheet) => sheet.draw(cx),
            Overlay::End(sheet) => sheet.draw(cx),
            Overlay::ImageViewer(_) => {}
        }
        // Drawing the card may have taken a reply that matched another span.
        self.fit_selection();
        // Without a page, the centred message above is the only one.
        // Required-save failures use recovery / Not saved below, never this
        // transient rendering feedback as a second surface for the same error.
        if !self.owns_save_recovery()
            && !unsaved
            && self.shown.is_some()
            && let Some(message) = self.processing_message().filter(|_| !render_failed)
        {
            let preview = (self.layout_notice()
                || (matches!(self.overlay, Overlay::PageView(_)) && self.cache.pending(self.target, self.target_part)))
                && match &self.overlay {
                    Overlay::Text(sheet) => sheet.draw_status(cx, "Updating preview…"),
                    Overlay::Fonts(sheet) => {
                        crate::ui::widgets::feedback::preview(cx, "Updating preview…", self.screen, sheet.sheet_rect())
                    }
                    Overlay::PageView(sheet) => {
                        crate::ui::widgets::feedback::preview(cx, "Updating preview…", self.screen, sheet.sheet_rect())
                    }
                    _ => false,
                };
            if !preview && self.annotations.pending {
                let panel = match &self.overlay {
                    Overlay::Lookup(lookup) => {
                        lookup.draw_processing(cx, message);
                        None
                    }
                    Overlay::SelectionActions(actions) => {
                        Some(Rect { x: self.screen.x, w: self.screen.w, ..actions.rect() })
                    }
                    _ => None,
                };
                if let Some(panel) = panel {
                    crate::ui::widgets::feedback::preview(cx, message, self.screen, panel);
                }
            }
            if !preview
                && geometry.bottom_bar.is_none()
                && geometry.top_bar.is_none()
                && matches!(self.overlay, Overlay::None | Overlay::Layout(_))
            {
                let rt = t.with_reference(crate::ui::layout::ReferenceViewport::new(self.screen));
                let area = if geometry.bottom >= rt.px(20.) {
                    Rect::new(
                        self.screen.x + rt.px(16.),
                        self.screen.bottom() - geometry.bottom,
                        self.screen.w - rt.px(32.),
                        geometry.bottom,
                    )
                } else {
                    Rect::new(
                        self.screen.x + rt.px(16.),
                        self.screen.bottom() - rt.px(28.),
                        self.screen.w - rt.px(32.),
                        rt.px(20.),
                    )
                };
                crate::ui::widgets::feedback::processing(cx, message, area, false);
            }
        }
        if actionable && self.unsaved_hit.is_none() {
            let rt = t.with_reference(crate::ui::layout::ReferenceViewport::new(self.screen));
            // Owner-approved22px corner overlay: narrow native margins may allow
            // page-content coverage; never enable bars or change document allocation.
            let (x, y) = if geometry.side >= rt.px(22.) {
                (self.screen.right() - geometry.side / 2, self.screen.bottom() - rt.px(19.))
            } else if geometry.bottom >= rt.px(22.) {
                (self.screen.right() - rt.px(14.), self.screen.bottom() - geometry.bottom / 2)
            } else {
                (self.screen.right() - rt.px(14.), self.screen.bottom() - rt.px(19.))
            };
            let target = Rect::new(x - rt.px(22.), y - rt.px(22.), rt.px(44.), rt.px(44.));
            self.unsaved_hit = Some(crate::ui::widgets::recovery::persistent(cx, target, false));
        }
        self.recovery_draw(cx);
    }
    /// Page buttons turn pages in plain reading, like a tap on a page-turn
    /// zone, and page an open list or card as a swipe on it would; over a
    /// selection or other overlays they do nothing.
    fn on_key(&mut self, key: KeyAction, cx: &mut EventCx) -> Action {
        if self.owns_save_recovery() {
            if let Some(v) = self.recovery.as_mut().and_then(|r| r.render.as_mut()) {
                v.key(key, cx);
            }
            return Action::None;
        }
        if let Overlay::Install(v) = &mut self.overlay {
            v.key(key, cx);
            return Action::None;
        }
        if let Overlay::RemoveBookmark(v) = &mut self.overlay {
            v.key(key, cx);
            return Action::None;
        }
        if self.card_visible() {
            self.offer_answer(offer::Answer::Stay, Some(cx));
        }
        // Over the end-of-book sheet, back closes it and turns back.
        if matches!(self.overlay, Overlay::End(_)) {
            if key.step() < 0 {
                self.cancel_finished();
                self.overlay = Overlay::None;
                cx.redraw();
                self.step(key.step(), cx);
            }
            return Action::None;
        }
        let paged = match &mut self.overlay {
            Overlay::None => {
                if self.selection.selected.is_none() && !self.selection.extending && self.extension.is_none() {
                    self.step(key.step(), cx);
                }
                false
            }
            Overlay::Contents(contents) => contents.on_key(key),
            Overlay::Fonts(fonts) => fonts.on_key(key),
            Overlay::Text(sheet) => sheet.on_key(key),
            Overlay::Search(view) => view.on_key(key, &mut self.search),
            Overlay::Highlights(view) => view.on_key(key),
            Overlay::Lookup(lookup) => lookup.on_key(key, cx.theme),
            Overlay::Footnote(note) => note.on_key(key),
            _ => false,
        };
        if paged {
            cx.redraw();
        }
        Action::None
    }
    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        let action = self.gesture(g, cx);
        self.arm_processing(cx.now);
        // Menus, selection and lookups interrupt reading: the page shown
        // now isn't timed for reading speed.
        if !matches!(self.overlay, Overlay::None) || self.selection.selected.is_some() || self.selection.extending {
            self.bars.sampler.reset();
        }
        action
    }
    fn begin_batch(&mut self) {
        self.batching = true;
    }
    fn finish_batch(&mut self, cx: &mut EventCx) {
        self.batching = false;
        if self.pending_turn {
            self.commit_turn(cx);
        }
    }
    fn busy(&self) -> bool {
        self.annotations.resolving
            || self.offer.busy()
            || self.language.busy()
            || self.annotations.paint_pending
            || self.annotations.importing
            || self.annotations.exporting
            || self.annotations.pending
            || self.annotations.service.is_some() && !self.annotations.ready && self.annotations.load_error.is_none()
            || matches!(&self.overlay, Overlay::Lookup(lookup) if lookup.busy())
            || matches!(&self.overlay, Overlay::Search(_)) && self.search.running()
            || self.highlight_pending.is_some()
            || self.link_pending.is_some()
            || self.image_pending.is_some()
            || self.jump != 0
            || self.selection.busy()
            || self.layout.busy()
            || self.shown.as_ref().is_some_and(|p| {
                // A landed partial preview uses the new layout's page number;
                // target deliberately keeps the pinned reading coordinate until
                // finalization. That difference is not outstanding engine work.
                let preview = self.trying_text()
                    && self.layout.trying()
                    && self.bars.pages_stale
                    && p.generation == self.generation();
                (!preview && !self.is_target(p)) || p.dark != self.dark
            })
    }
    fn deadline(&self) -> Option<Instant> {
        let step = match &self.overlay {
            Overlay::Menu(m) => m.deadline(),
            Overlay::Text(s) => s.deadline(),
            Overlay::PageView(s) => s.deadline(),
            Overlay::Layout(view) => view.deadline(),
            Overlay::Lookup(view) => view.deadline(),
            Overlay::Contents(view) => view.deadline(),
            Overlay::Search(view) => view.deadline(),
            Overlay::RemoveBookmark(view) => view.deadline(),
            Overlay::Install(view) => view.deadline(),
            _ => None,
        };
        let opening_dots =
            (self.shown.is_none() && self.error.is_none()).then(|| self.opening_dots.deadline()).flatten();
        [
            self.processing_at.filter(|_| !self.processing_visible).map(|(_, due)| due),
            self.finished_session.due,
            self.recovery.as_ref().and_then(|r| r.render.as_ref()).and_then(|v| v.deadline()),
            self.layout.due(),
            self.search_deadline(),
            match self.layout.notice() {
                Notice::At(at) => Some(at),
                _ => None,
            },
            step,
            self.opening_notice_at,
            opening_dots,
            self.selection.auto_deadline(),
            self.dictionary_prepare_at,
            self.language.detect_at,
            self.settings_save_at,
        ]
        .into_iter()
        .flatten()
        .min()
    }
    fn has_idle_work(&self) -> bool {
        matches!(&self.overlay, Overlay::Lookup(lookup) if lookup.paginating())
    }
    fn on_idle(&mut self, text: &mut crate::gfx::TextRenderer) -> bool {
        if let Overlay::Lookup(lookup) = &mut self.overlay { lookup.on_idle(text) } else { false }
    }
    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if let Some(dir) = self.selection.auto_tick(cx.now)
            && !self.turn_from_edge(dir, cx)
        {
            self.selection.auto_turn_failed();
        }
        if let Overlay::Install(v) = &mut self.overlay {
            v.tick(cx);
        }
        if let Overlay::RemoveBookmark(v) = &mut self.overlay {
            v.tick(cx);
        }

        if let Some(v) = self.recovery.as_mut().and_then(|r| r.render.as_mut()) {
            v.tick(cx);
        }

        match (self.pending_processing(), self.processing_at) {
            (Some("Updating layout…"), _) => {
                self.processing_at = None;
                self.processing_visible = false;
            }
            (Some(label), Some((old, _))) if label == old => {}
            (Some(_), _) => self.arm_processing(cx.now),
            (None, _) => {
                self.processing_at = None;
                self.processing_visible = false;
            }
        }
        if !self.processing_visible && self.processing_at.is_some_and(|(_, due)| cx.now >= due) {
            self.processing_visible = true;
            cx.redraw();
        }

        if let Some(action) = self.poll_finished(cx) {
            return action;
        }
        self.sync_menu_navigation(cx.now);
        self.request_search_marks();
        if self.search_tick(cx.now) {
            cx.redraw();
        }
        if let Overlay::Menu(menu) = &mut self.overlay
            && let Some(MenuEvent::Page(page)) = menu.on_tick(cx.now)
        {
            self.jump_away_to_page(page, cx);
            cx.redraw();
        }
        if let Overlay::Contents(view) = &mut self.overlay
            && view.on_tick(cx.now)
        {
            cx.redraw();
        }
        if let Overlay::Search(view) = &mut self.overlay
            && view.tick(&mut self.search, cx.now)
        {
            cx.redraw();
        }
        if self.search.origin.is_some() && self.layout.due().is_none() && !self.layout.busy() {
            self.search.refresh(self.cache.generation, &self.worker);
        }
        if let Overlay::Text(s) = &mut self.overlay {
            let typography = self.settings.typography.clone();
            if s.on_tick(cx.now, &mut self.settings.typography) {
                if typography != self.settings.typography {
                    self.text_changed(&typography);
                }
                cx.redraw();
            }
        }
        if let Overlay::PageView(s) = &mut self.overlay
            && let Some(mut view) = self.pdf.clone()
            && s.on_tick(cx.now, &mut view)
        {
            self.pdf_changed(view);
            cx.redraw();
        }
        if let Overlay::Layout(view) = &mut self.overlay
            && view.on_tick(cx.now)
        {
            cx.redraw();
        }
        // A failure shows in the pill.
        if self.settings_save_at.is_some_and(|t| cx.now >= t) && self.flush_text_settings().is_err() {
            self.show_save_recovery(recovery::Intent::Reading);
            cx.redraw();
        }
        if self.opening_notice_at.is_some_and(|t| cx.now >= t) {
            self.opening_notice_at = None;
            if self.shown.is_none() && self.error.is_none() {
                cx.refresh(self.screen, RefreshMode::Ui);
            }
        }
        if self.shown.is_none() && self.error.is_none() {
            if self.opening_dots.on_tick(cx.now) {
                cx.redraw();
            }
        } else {
            self.opening_dots.stop();
        }
        if self.dictionary_prepare_at.is_some_and(|t| cx.now >= t) {
            self.dictionary_prepare_at = None;
            let selection = self.dictionary_selection(&self.store.book(&self.id));
            self.dictionary_service().prepare(selection);
        }
        if self.language.detect_at.is_some_and(|t| cx.now >= t) {
            self.language.detect_at = None;
            self.start_language_detection();
        }
        if self.layout.due().is_some_and(|t| cx.now >= t) {
            // Over the Text sheet, a preview: partial where the book allows.
            let preview = self.trying_text();
            let (trying, notice) = match self.layout.notice() {
                Notice::Hidden if preview => (true, Notice::At(cx.now + LAYOUT_NOTICE_DELAY)),
                notice => (preview || self.layout.trying(), notice),
            };
            self.layout = LayoutState::Running { trying, notice };
            self.send_layout(preview);
        }
        if let LayoutState::Debouncing { notice, .. } | LayoutState::Running { notice, .. } = &mut self.layout
            && matches!(notice, Notice::At(t) if cx.now >= *t)
        {
            *notice = Notice::Shown;
            cx.redraw();
        }
        Action::None
    }
    fn close_origin_tool(&mut self) {
        match self.overlay {
            Overlay::Text(_) | Overlay::Fonts(_) => self.close_text(),
            Overlay::Lookup(_) => {
                self.overlay = Overlay::None;
                self.selection.clear();
                if let Some(worker) = &self.dictionary {
                    worker.cancel();
                }
            }
            _ => {}
        }
    }

    fn on_return(&mut self, cx: &mut EventCx) {
        let saved = self.store.settings();
        if self.store.settings_saves() != self.settings_seen {
            self.sync_settings(&saved);
        }
        // A retained online visit resumes only when its caller is visible.
        // Saving a credential under Settings never starts a validation/query.
        if let Overlay::Lookup(lookup) = &mut self.overlay {
            lookup.settings_changed(&saved, self.store.translation_access(), cx.theme);
        }
        self.refresh_lookup_placement(cx.theme);
        cx.redraw();
        // A pull *Sync now* asked for while Settings was on top.
        self.receive_sync(cx);
    }
    fn on_background(&mut self, cx: &mut EventCx) {
        if matches!(self.overlay, Overlay::End(_)) {
            self.finished_session.due = Some(cx.now);
        }
        if std::mem::take(&mut self.navigation_redraw) {
            cx.redraw();
        }
        if self.store.settings_saves() != self.settings_seen {
            // Settings (perhaps opened over this book) saved: apply what the
            // reader reads from them on its own.
            let saved = self.store.settings();
            let before_rtl = self.is_rtl();
            let before_hide = self.effective_hide_notes();
            self.sync_settings(&saved);
            if !self.covered {
                if let Overlay::Lookup(lookup) = &mut self.overlay {
                    lookup.settings_changed(&saved, self.store.translation_access(), cx.theme);
                }
                self.refresh_lookup_placement(cx.theme);
                cx.redraw();
            }
            if self.is_rtl() != before_rtl || self.effective_hide_notes() != before_hide {
                cx.redraw();
            }
        }
        if let Overlay::Lookup(lookup) = &mut self.overlay {
            if lookup.tick(cx.now) {
                cx.redraw();
            }
            lookup.receive(cx);
        }
        let bookmarked = self.page_bookmarked();
        let failure_id = self.annotations.save_failure_id;
        if self.annotations.drain(self.cache.generation, &self.worker, cx) {
            if failure_id != self.annotations.save_failure_id
                && let Overlay::Highlights(view) = &mut self.overlay
            {
                view.error_shown = false;
                view.recovery = None;
            }
            if let Overlay::Highlights(view) = &mut self.overlay {
                let numbering =
                    PageNumbering { map: &self.page_map, mode: self.settings.page_numbers(), hidden: Hidden::none() };
                view.refresh_keep(&self.annotations, numbering);
            }
            self.redraw_for_annotations(bookmarked, cx);
        }
        if self.notes_resume.is_some() && self.annotations.ready {
            self.restore_notes(self.notes_resume.clone(), cx.theme);
        }
        self.annotations_saved(cx);
        if self.annotations.save_error.is_none()
            && self.recovery.as_ref().is_some_and(|r| matches!(r.intent, recovery::Intent::Annotations))
        {
            self.recovery = None;
            cx.redraw();
        }
        if self.annotations.save_error.is_some()
            && !self.annotations.pending
            && !self.annotations.save_deferred
            && self.recovery.is_none()
            && !matches!(self.overlay, Overlay::Highlights(_))
        {
            self.show_save_recovery(recovery::Intent::Annotations);
        }
        if let Some(result) = self.annotations.koreader.take() {
            self.koreader_checked(result, cx);
        }
        let before_rtl = self.is_rtl();
        self.receive_language();
        if self.is_rtl() != before_rtl {
            cx.redraw();
        }
        self.receive_sync(cx);
        let had_error = self.save_error.is_some();
        for result in self.persistence.drain() {
            self.save_error = result.err().map(|e| format!("{e:#}"));
        }
        self.collect_history_notice();
        if self.save_error.is_none()
            && self.recovery.is_none()
            && let Some(outcome) = self.history_notice.take()
        {
            cx.toast(outcome.to_string(), None);
        }
        self.offer_presented();
        // Recovery owns actionable save feedback, including the persistent Not saved
        // affordance after Stay. Do not layer a toast over it. A later successful
        // acknowledgement in this batch has already recovered the queued failure.
        if !had_error && self.save_error.is_some() && self.recovery.is_none() {
            self.show_save_recovery(recovery::Intent::Reading);
            cx.redraw();
        }
        if had_error && self.save_error.is_none() {
            cx.redraw();
        }
    }
    fn on_text_input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) -> bool {
        if self.recovery.is_some() {
            if let Some(v) = self.recovery.as_mut().and_then(|r| r.render.as_mut()) {
                v.input(input, cx);
            }
            return true;
        }
        if let Overlay::Install(v) = &mut self.overlay {
            if v.input(input, cx) {
                self.overlay = Overlay::None;
                cx.redraw();
            }
            return true;
        }

        self.sync_menu_navigation(cx.now);
        if let Overlay::RemoveBookmark(v) = &mut self.overlay {
            if v.input(input, cx) {
                self.overlay = Overlay::None;
                cx.redraw();
            }
            return true;
        }
        match &mut self.overlay {
            Overlay::Menu(menu) => {
                let (consumed, event) = menu.input(input);
                if let Some(MenuEvent::Page(page)) = event {
                    self.jump_away_to_page(page, cx);
                }
                if consumed {
                    cx.redraw();
                }
                consumed
            }
            Overlay::Lookup(lookup) => lookup.on_text_input(input, cx),
            Overlay::Text(sheet) => {
                let (consumed, event) = sheet.input(input);
                if consumed {
                    cx.redraw();
                }
                if let Some(TextEvent::Error(message)) = event {
                    cx.contextual_toast(message, None);
                }
                consumed
            }
            Overlay::Contents(view) => {
                let (consumed, event) = view.input(input);
                if consumed {
                    cx.redraw();
                }
                if let Some(ContentsEvent::PaginationError(message)) = event {
                    cx.contextual_toast(message, None);
                }
                consumed
            }
            Overlay::Highlights(view) => {
                let (consumed, event) = view.input(input);
                if consumed {
                    cx.redraw();
                }
                if let Some(event) = event {
                    self.annotation_event(event, cx);
                }
                consumed
            }
            Overlay::Search(view) => {
                let (consumed, event) = view.input(input, &mut self.search);
                if consumed {
                    cx.redraw();
                }
                if let Some(event) = event {
                    self.on_search(event, cx);
                }
                consumed
            }
            _ => false,
        }
    }
    fn take_page_turn(&mut self) -> bool {
        std::mem::take(&mut self.turned)
    }
    fn after_present(&mut self) {
        self.navigation_presented();
        if self.presentation_ready() {
            self.offer_presented();
        }
        if self.shown.is_some()
            && let Some(started) = self.opened_at.take()
        {
            log::info!("startup stage: book first page requested elapsed_us={}", started.elapsed().as_micros());
            let at = Instant::now() + DICTIONARY_PREPARE_DELAY;
            // Nothing is looked up in a PDF.
            self.dictionary_prepare_at = self.pdf.is_none().then_some(at);
            if self.language.needs_detection() {
                self.language.detect_at = Some(at);
            }
        }
        self.save();
        self.send_page_status();
        self.track_reading(Moment::now());
        self.sync_presented(Instant::now());
    }
    fn set_covered(&mut self, covered: bool) {
        self.covered = covered;
        if covered {
            self.stats.pause(Moment::now());
        }
    }
    fn on_sleep(&mut self) {
        self.stop_pending();
        // Sleep drops the unseen End sheet. A forward-turn mark still waits
        // for its actual page to be presented after wake.
        if self.page_status == Some(paging::PageStatus::End) {
            self.page_status = None;
        }
        self.cancel_finished();
        // Tried settings are laid out in full, not waited for.
        if self.trying_text() {
            self.close_text();
        }
        // Failures stay pending and show after wake; the log keeps them too.
        if let Err(e) = self.save_all() {
            log::error!("saving before sleep: {e:#}");
        }
        self.queue_sync(crate::sync::service::Trigger::Sleep);
        // Sleep interrupts reading; after wake the bars show the new time.
        self.bars.sampler.reset();
        self.bars.live_due = true;
        // Dropping the controls cancels held steppers and slider drags. An open
        // note editor stays, so typed text survives sleep.
        if !matches!(&self.overlay, Overlay::Highlights(view) if view.editing_note()) {
            self.overlay = Overlay::None;
        }
    }
    fn on_wake(&mut self, _now: Instant) {
        self.sync_on_wake();
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        let overlay = match &self.overlay {
            Overlay::Lookup(_) => "lookup",
            Overlay::Layout(_) => "layout",
            Overlay::PageView(_) => "view",
            Overlay::End(_) => "finished",
            Overlay::Menu(_) => "menu",
            Overlay::Text(_) => "text",
            Overlay::Contents(_) => "contents",
            Overlay::Search(_) => "search",
            Overlay::Footnote(_) => "footnote",
            Overlay::Highlights(_) => "annotations",
            Overlay::ImageViewer(_) => "image",
            Overlay::SelectionActions(_) => "selection",
            _ => "none",
        };
        let recovery = self.recovery.as_ref().map(|s| match &s.intent {
            recovery::Intent::Reading => "reading",
            recovery::Intent::Render => "render",
            recovery::Intent::Annotations => "annotations",
            recovery::Intent::Close(Leave::Home) => "home",
            recovery::Intent::Close(Leave::Next(_)) => "next",
            recovery::Intent::Close(Leave::Library(_)) => "library",
            recovery::Intent::Close(_) => "close",
            recovery::Intent::Barrier => "barrier",
            recovery::Intent::Settings => "settings",
            recovery::Intent::Rebuild => "rebuild",
        });
        serde_json::json!({"screen":"Reader","viewport":[self.screen.w,self.screen.h],"book":self.id,"overlay":overlay,"sync_offer":self.sync_offer_capture(),"draft":self.layout_resume(),"margin_guide":match &self.overlay{Overlay::Layout(v)=>v.margin_guide_capture(),_=>None},"layout":self.settings.page_layout,"typography":self.settings.typography,"pdf":self.pdf,"presented":self.last_presented.as_ref().map(|p|serde_json::json!({"position":p.position.0,"page":p.number,"part":p.part,"parts":p.parts,"generation":p.generation})),"generation":self.cache.generation,"pages":self.pages,"ready":self.presentation_ready(),"recovery":recovery,"unsaved":self.unsaved(),"finished":self.finished,"error":self.error,"searchable":self.metadata.searchable,"has_outline":!self.toc.is_empty(),"links":self.last_presented.as_ref().map(|p|p.links.iter().map(|(id,r)|serde_json::json!({"id":id,"rect":[r.x,r.y,r.w,r.h]})).collect::<Vec<_>>()),"menu_header":match &self.overlay {Overlay::Menu(m)=>Some(m.capture_header()),_=>None},"actions":match &self.overlay {Overlay::Menu(m)=>Some(m.capture_actions()),_=>None},"font_pagination":match &self.overlay {Overlay::Text(t)=>t.capture_pagination(),_=>None},"lookup":match &self.overlay{Overlay::Lookup(v)=>Some(v.capture_state(&Theme::for_dpi(300))),_=>None},"image_viewer":match &self.overlay{Overlay::ImageViewer(v)=>Some(v.capture_state()),_=>None},"selection":self.selection.selected.as_ref().map(|s|serde_json::json!({"text":s.text,"range":s.range,"rects":s.rects.iter().map(|r|[r.x,r.y,r.w,r.h]).collect::<Vec<_>>() })),"passage_actions":match &self.overlay{Overlay::SelectionActions(v)=>Some(v.capture_state()),_=>None},"annotations":match &self.overlay {Overlay::Highlights(v)=>Some(v.capture_state()),_=>None},"unsaved_hit":self.unsaved_hit.map(|r|[r.x,r.y,r.w,r.h]),"annotation_save_deferred":self.annotations.save_deferred,"annotation_count":self.annotations.collection.records.len(),"annotation_pending":self.annotations.pending,"annotation_error":self.annotations.save_error,"contents":match &self.overlay {Overlay::Contents(c)=>Some(c.capture_state()),_=>None},"footnote":match &self.overlay{Overlay::Footnote(f)=>Some(f.capture_state()),_=>None},"search":self.search_capture(),"finished_v2":match &self.overlay {Overlay::End(s)=>Some(s.capture()),_=>None},"next_book":self.next_book.as_ref().map(|b|b.id.as_str())})
    }
    fn before_settings(&mut self) -> anyhow::Result<()> {
        let result = self.save_for_relayout();
        if result.as_ref().is_err_and(|e| e.downcast_ref::<crate::stats::store::HistoryOutcome>().is_none()) {
            self.show_save_recovery(recovery::Intent::Settings);
        }
        result
    }
    fn on_relayout(&mut self) -> anyhow::Result<()> {
        // Rotation flushes applied state; the tool retains the unapplied draft.
        self.stop_pending();
        let result = self.save_for_relayout();
        if result.as_ref().is_err_and(|e| e.downcast_ref::<crate::stats::store::HistoryOutcome>().is_none()) {
            self.show_save_recovery(recovery::Intent::Rebuild);
        }
        result
    }
    fn owns_save_recovery(&self) -> bool {
        self.recovery.is_some()
            || matches!(&self.overlay, Overlay::Highlights(v) if self.annotations.save_error.is_some() && !self.annotations.pending && !v.error_shown)
            || (self.card_visible() && self.offer.card().is_some_and(|card| card.failed))
    }
    fn on_quit(&mut self) -> anyhow::Result<()> {
        self.stop_pending();
        let result = self.save_all_and_dictionary();
        if result.is_err() {
            // on_quit is also used by rotation/rebuild: the view must not invent
            // an application exit when a retry completes that shared barrier.
            self.show_save_recovery(recovery::Intent::Barrier);
        }
        result?;
        self.finish_history_notice()
    }
}
