//! Moving through the book. Turns: `step`, `go`, `go_to`, `go_to_part`,
//! `commit_turn`. The end: `at_end`, `turned_forward_onto`, `mark_finished`,
//! `open_end`, `send_page_status`, `leave_book`. Jumps and the way back: `jump_position`,
//! `here`, `jump_away`, `back_label`, `go_back`. Links and
//! pictures on the page: `follow_link`, `link_arrived`, `hold_image`,
//! `image_arrived`.
use super::*;

/// A status change that waits for its page or sheet to reach the screen,
/// like the page's position: a sleep or close before then must not save
/// "finished" over a place the reader never saw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PageStatus {
    /// The shown page came by a forward turn (`turned_forward_onto`).
    TurnedForward,
    /// The end sheet opened (`mark_finished`).
    End,
}

impl Reader {
    pub(super) fn cancel_tool_navigation(&mut self) {
        if self.pending_tool_jump.take().is_none() && self.search.pending.is_none() {
            return;
        }
        self.annotation_jump = None;
        self.retain_presented();
        self.jump = 0;
        self.jump_destination = None;
        self.pending_position = None;
        self.search.pending = None;
        self.highlight_pending = None;
        self.highlight_found = None;
        self.turn_pending = false;
        self.target_shown();
    }

    /// A page turn: one part or page back, or forward, or past the last
    /// page, which opens the end-of-book sheet.
    pub(super) fn step(&mut self, step: isize, cx: &mut EventCx) {
        if let LayoutState::Finalizing { pending_step } = &mut self.layout {
            // Pages are known once the layout lands; "Laying out…" shows until then.
            if pending_step.replace(step.signum()).is_none() {
                cx.redraw();
            }
            return;
        }
        if step > 0 && self.at_end() {
            self.open_end(cx);
        } else if let Some((page, part)) = self.neighbour(step > 0) {
            self.go_to_part(page, part, true, cx);
        }
    }
    /// A turn requested by a drag held at a page edge. False at either end of
    /// the book, so the end sheet never opens over a selection.
    pub(super) fn turn_from_edge(&mut self, dir: isize, cx: &mut EventCx) -> bool {
        if self.layout.busy() || self.pages == 0 {
            return false;
        }
        let can = if dir > 0 {
            !self.at_end() && self.neighbour(true).is_some()
        } else {
            self.neighbour(false).is_some()
        };
        if !can {
            return false;
        }
        self.step(dir, cx);
        true
    }
    /// The last page a turn reaches (the last main page when skipping
    /// hidden sections from it) is on screen, laid out, with no turn under way.
    fn at_end(&self) -> bool {
        !self.layout.busy()
            && !self.pending_turn
            && self.pages > 0
            && self.turn_page(true).is_none()
            && self
                .shown
                .as_ref()
                .is_some_and(|p| p.generation == self.cache.generation && self.is_target(p) && p.part + 1 >= p.parts)
    }
    /// A forward page turn showed `page`. Onto the last part of the last
    /// main page, or a hidden page after it, it marks the book finished; the
    /// session's first one elsewhere in a finished book starts a re-read, and
    /// in a did-not-finish book resumes it. Jumps never come here.
    pub(super) fn turned_forward_onto(&mut self, page: &Page) {
        let first = !std::mem::replace(&mut self.turned_forward, true);
        let last = self.bars.hidden.last_main_page(self.pages);
        if page.number > last || page.number == last && page.part + 1 >= page.parts {
            self.mark_finished();
        } else if first && self.finished && !self.rereading {
            self.rereading = true;
            self.persistence.status(Status::Rereading);
        } else if first && self.did_not_finish {
            self.did_not_finish = false;
            self.persistence.status(Status::Resumed(crate::update::unix_now()));
        }
    }
    /// Marks the book finished through the position writer, unless it
    /// already is (and isn't being re-read).
    fn mark_finished(&mut self) {
        if self.finished && !self.rereading {
            return;
        }
        self.finished = true;
        self.rereading = false;
        self.did_not_finish = false;
        self.persistence.status(Status::Finished(crate::update::unix_now()));
    }
    /// Sends the status the presented page or sheet set; called from
    /// `after_present` after its position.
    pub(super) fn send_page_status(&mut self) {
        if !self.presentation_ready()
            || (self.page_status == Some(PageStatus::End) && (self.recovery.is_some() || self.covered))
        {
            return;
        }
        match self.page_status.take() {
            Some(PageStatus::TurnedForward) => {
                if let Some(page) = self.shown.clone() {
                    self.turned_forward_onto(&page);
                }
            }
            Some(PageStatus::End) if matches!(self.overlay, Overlay::End(_)) => self.mark_finished(),
            Some(PageStatus::End) => {} // Dismissed before the sheet reached the screen.
            None => {}
        }
    }
    fn open_end(&mut self, cx: &mut EventCx) {
        self.page_status = Some(PageStatus::End);
        self.begin_finished();
        self.restore_end(cx.theme);
        cx.redraw();
    }
    pub(super) fn restore_end(&mut self, theme: &Theme) {
        if self.finished_session.attempts() == 0 {
            self.begin_finished();
        }
        // The sheet covers the page: its dwell ends now and counts.
        self.stats.pause(Moment::now());
        let read = end::read_line(&self.stats_saved.with(&self.stats.sittings()));
        let current = self.finished_current();
        self.overlay = Overlay::End(Box::new(EndSheet::new(
            theme,
            self.screen,
            &current,
            read,
            self.finished_session.reply.as_ref(),
            self.lifecycle_cover.as_ref(),
            self.finished_session.seq.is_some(),
        )));
    }
    /// Closes the book for `leave`, unless saving fails.
    pub(super) fn leave_book(&mut self, leave: Leave, cx: &mut EventCx) -> Action {
        if let Leave::Next(book) = leave {
            return self.validate_finished_open(*book, cx);
        }
        self.close_for_destination(leave, cx)
    }
    pub(crate) fn close_for_destination(&mut self, leave: Leave, cx: &mut EventCx) -> Action {
        match self.close() {
            Ok(()) => {
                self.cancel_finished();
                self.leave = leave;
                Action::Pop
            }
            Err(e) => {
                log::error!("closing book: {e:#}");
                if e.downcast_ref::<crate::stats::store::HistoryOutcome>().is_some() {
                    cx.toast(e.to_string(), None);
                } else {
                    self.show_save_recovery(recovery::Intent::Close(leave));
                }
                cx.redraw();
                Action::None
            }
        }
    }
    #[cfg(test)]
    pub(super) fn go(&mut self, page: usize, cx: &mut EventCx) {
        self.go_to(page, true, cx);
    }
    /// `stepping`: a page turn rather than a jump (the progress slider), for
    /// reading speed and the end of the book.
    pub(super) fn go_to(&mut self, page: usize, stepping: bool, cx: &mut EventCx) {
        self.go_to_part(page, 0, stepping, cx);
    }
    /// `go_to` a part of a PDF page (`LAST_PART` for its last).
    fn go_to_part(&mut self, page: usize, part: usize, stepping: bool, cx: &mut EventCx) {
        if self.layout.busy() || self.pages == 0 {
            return;
        }
        let page = page.min(self.pages - 1);
        if (self.target, self.target_part) == (page, part) && self.jump == 0 {
            return;
        }
        self.retain_presented();
        self.returning = false;
        self.return_destination = None;
        self.jump = 0;
        self.jump_destination = None;
        let forward = (page, part) > (self.target, self.target_part);
        // Measure consecutive inputs, not the last animation. Rendering can lag
        // behind taps, and a skipped step must extend the burst as well.
        const ANIMATION_IDLE: Duration = Duration::from_millis(750);
        let isolated =
            stepping && self.last_step.is_none_or(|last| cx.now.saturating_duration_since(last) >= ANIMATION_IDLE);
        self.last_step = stepping.then_some(cx.now);
        self.turn_direction = isolated.then_some(if forward { TurnDirection::Forward } else { TurnDirection::Back });
        if !isolated {
            // A cached earlier step may already have requested a wipe this frame.
            *cx.swipe = None;
        }
        self.target = page;
        self.target_part = part;
        self.turn_pending = true;
        self.bars.stepping = stepping;
        if self.batching {
            // Wait until the queued input batch finishes so rapid taps skip
            // intermediate pages rather than drawing or requesting them.
            self.pending_turn = true;
            return;
        }
        self.commit_turn(cx);
    }
    pub(super) fn commit_turn(&mut self, cx: &mut EventCx) {
        if !std::mem::take(&mut self.pending_turn) && self.batching {
            return;
        }
        if self.layout.busy() || self.pages == 0 {
            return;
        }
        if self.shown.as_ref().is_some_and(|p| self.is_target(p) && p.dark == self.dark) {
            self.turn_pending = false;
            self.bars.stepping = false;
            return;
        }
        if let Some(p) = self.cache.get(self.target, self.target_part) {
            self.display(p, cx);
        } else {
            self.request_target();
        }
    }
    /// `page` is the position's page in the current layout, when known.
    pub(super) fn jump_position(&mut self, page: Option<usize>, position: Position, cx: &mut EventCx) -> bool {
        self.search.pending = None;
        self.pending_tool_jump = None;
        self.annotation_jump = None;
        self.retain_presented();
        self.pending_turn = false;
        if self.layout.busy() {
            // Page numbers will change. Keep only the stable text destination;
            // the latest choice wins after the new layout's first page arrives.
            self.pending_position = Some(position);
            self.jump = 0;
            self.jump_destination = None;
            return true;
        }
        self.pending_position = None;
        self.turn_pending = true;
        self.turn_direction = None;
        self.bars.stepping = false;
        // A PDF position names its part too.
        let part = pdf::parse_position(&position).filter(|_| self.pdf.is_some()).map_or(0, |(_, part)| part);
        if let Some(p) = page.map(|p| p.min(self.pages.saturating_sub(1))).and_then(|p| self.cache.get(p, part)) {
            self.jump = 0;
            self.jump_destination = None;
            self.target = p.number;
            self.target_part = p.part;
            self.display(p, cx);
        } else {
            self.next_jump += 1;
            self.jump = self.next_jump;
            if let Some(page) = page {
                self.target = page.min(self.pages.saturating_sub(1));
                self.target_part = part;
            }
            self.jump_destination = Some(position.clone());
            self.worker.send(Command::Position { generation: self.cache.generation, position, jump: self.jump });
        }
        true
    }
    /// The displayed page, as a place to come back to.
    pub(super) fn here(&self) -> Option<Origin> {
        self.last_presented.as_ref().map(|p| Origin {
            position: p.position.clone(),
            page: p.number,
            generation: p.generation,
        })
    }
    /// A jump that offers the way back to where the reader was.
    pub(super) fn jump_away(&mut self, page: Option<usize>, position: Position, cx: &mut EventCx) {
        self.returning = false;
        self.return_destination = None;
        let origin = self.back.take().or_else(|| self.here());
        self.jump_position(page, position, cx);
        self.back = origin;
    }
    /// `jump_away` to a page known only by its number.
    pub(super) fn jump_away_to_page(&mut self, page: usize, cx: &mut EventCx) {
        if self.layout.busy() || page >= self.pages {
            return;
        }
        if self.jump == 0
            && self.target == page
            && self.last_presented.as_ref().is_some_and(|p| p.number == page && p.generation == self.cache.generation)
        {
            return;
        }
        self.returning = false;
        self.return_destination = None;
        let origin = self.back.take().or_else(|| self.here());
        self.go_to(page, false, cx);
        self.back = origin;
    }
    /// Asks the book thread where the link under `p` leads: the nearest link
    /// text within `slop` pixels on the displayed page. False when there is
    /// none, so the tap turns the page as usual.
    pub(super) fn follow_link(&mut self, p: crate::geom::Point, slop: i32) -> bool {
        if self.layout.busy() {
            return false;
        }
        let Some(page) = self.shown.as_ref().filter(|page| page.generation == self.cache.generation) else {
            return false;
        };
        let distance = |r: &Rect| {
            let dx = i64::from((r.x - p.x).max(p.x - (r.right() - 1)).max(0));
            let dy = i64::from((r.y - p.y).max(p.y - (r.bottom() - 1)).max(0));
            dx * dx + dy * dy
        };
        let slop = i64::from(slop);
        let Some(&(link, rect)) =
            page.links.iter().filter(|(_, r)| distance(r) <= slop * slop).min_by_key(|(_, r)| distance(r))
        else {
            return false;
        };
        self.next_link += 1;
        let request = LinkRequest { generation: page.generation, page: page.number, link, id: self.next_link };
        self.link_pending = Some((request, rect));
        self.arm_processing(Instant::now());
        self.worker.send(Command::Link(request));
        true
    }
    /// A footnote opens over the page it's marked on; any other link jumps,
    /// with the way back offered. Only for the tap still waiting, while its
    /// page is shown with nothing over it and no selection under way (a hold
    /// that started meanwhile keeps its touch).
    pub(super) fn link_arrived(
        &mut self,
        request: LinkRequest,
        result: Result<Option<Link>, String>,
        cx: &mut EventCx,
    ) {
        let Some((_, marker)) = self.link_pending.take_if(|(pending, _)| *pending == request) else { return };
        let shown = self.shown.as_ref().is_some_and(|p| p.generation == request.generation && p.number == request.page);
        if !shown || !matches!(self.overlay, Overlay::None) || self.selection.active() {
            return;
        }
        match result {
            Ok(Some(Link { target, note: Some(note) })) => {
                self.overlay = Overlay::Footnote(Box::new(Footnote::new(&note, target, cx.theme, self.screen, marker)));
                cx.redraw();
            }
            Ok(Some(link)) => self.jump_away(None, link.target, cx),
            Ok(None) => {}
            Err(message) => {
                log::warn!("link: {message}");
                cx.contextual_toast(format!("Couldn’t open note or link: {message}"), None);
            }
        }
    }
    /// Asks the book thread for the picture held at `p` on the displayed
    /// page. Only pictures at least 8 mm across or down count: smaller ones
    /// are inline icons and letters, which a hold selects like text. False
    /// when there is none.
    pub(super) fn hold_image(&mut self, p: crate::geom::Point, t: &Theme) -> bool {
        if self.layout.busy() {
            return false;
        }
        let Some(page) = self.shown.as_ref().filter(|page| page.generation == self.cache.generation) else {
            return false;
        };
        let min = t.mm(8.0);
        let Some(image) = (page.image_rects.iter().enumerate())
            .filter(|(_, r)| (r.w >= min || r.h >= min) && r.contains(p))
            .min_by_key(|(_, r)| i64::from(r.w) * i64::from(r.h))
            .map(|(i, _)| i)
        else {
            return false;
        };
        self.next_image += 1;
        let request = ImageRequest { generation: page.generation, page: page.number, image, id: self.next_image };
        self.image_pending = Some(request);
        self.arm_processing(Instant::now());
        self.worker.send(Command::Image(request));
        true
    }
    /// The held picture opens full screen, while its page is still shown
    /// with nothing over it and no selection under way.
    pub(super) fn image_arrived(
        &mut self,
        request: ImageRequest,
        result: Result<crate::document::ViewerImage, String>,
        cx: &mut EventCx,
    ) {
        if self.image_pending.take_if(|pending| *pending == request).is_none() {
            return;
        }
        let shown = self.shown.as_ref().is_some_and(|p| p.generation == request.generation && p.number == request.page);
        if !shown || !matches!(self.overlay, Overlay::None) || self.selection.active() {
            return;
        }
        match result {
            Ok(image) => {
                self.bars.sampler.reset();
                self.overlay = Overlay::ImageViewer(Box::new(ImageViewer::new(image, self.screen, cx.theme)));
                cx.refresh(self.screen, RefreshMode::Clean);
            }
            Err(message) => {
                log::warn!("image: {message}");
                cx.contextual_toast("Couldn’t open this picture", None);
            }
        }
    }
    /// Current-layout reference only; the retained destination is always a document anchor.
    pub(super) fn back_label(&self) -> String {
        let Some(origin) = &self.back else { return String::new() };
        if self.layout.busy()
            || origin.generation != self.cache.generation
            || self.page_map_generation != self.cache.generation
        {
            return "Return".into();
        }
        if self.pdf.is_some()
            && (self.settings.page_numbers() == crate::page_layout::PageNumbers::Screen
                || self.page_map.format_page(origin.page).is_none())
        {
            return format!("Page {}", origin.page + 1);
        }
        match self.settings.page_numbers() {
            crate::page_layout::PageNumbers::Screen => format!("p. {}", origin.page + 1),
            crate::page_layout::PageNumbers::Book => self
                .page_map
                .format_page(origin.page)
                .map(|label| format!("Book p. {}", crate::gfx::isolate_bidi(&label)))
                .unwrap_or_else(|| format!("Screen p. {}", origin.page + 1)),
        }
    }
    pub(super) fn go_back(&mut self, cx: &mut EventCx) {
        let Some(origin) = self.back.clone() else { return };
        // Never short-circuit with a numeric page/cache entry: Return resolves the anchor.
        self.returning = true;
        self.return_destination = None;
        self.jump_position(None, origin.position, cx);
        cx.redraw();
    }
}
