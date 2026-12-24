//! Temporary selection and touch capture. At most one engine request is in
//! flight; movement while waiting replaces a single queued focus point. Holding
//! a drag in the page's top or bottom edge band turns pages and extends the
//! selection onto each new page.
use crate::document::{
    Selection, SelectionQuery, TextRange,
    thread::{Command, SelectionRequest, Worker},
};
use crate::geom::{Point, Rect};
use crate::platform::RefreshMode;
use crate::screens::EventCx;
use crate::ui::{gesture::Gesture, widget::DrawCx};
use std::time::{Duration, Instant};

/// A selection's range, text and anchor from before `fit` changed them.
struct Fitted {
    range: TextRange,
    text: String,
    anchor: Option<TextRange>,
}

/// Height of the top and bottom edge bands that turn pages during a drag, in
/// millimetres.
pub(super) const TURN_EDGE_MM: f32 = 10.0;
/// Delay before an automatic turn, and between one page and the next, so a
/// finger that only passes the edge does not turn a page.
const TURN_DELAY: Duration = Duration::from_millis(350);

/// The page edge bands of a selection drag, and the text box edges a new
/// page's selection extends to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TurnEdges {
    /// A finger at or above this y turns back.
    pub top: i32,
    /// A finger from `bottom` up to `bottom_limit` turns forward.
    pub bottom: i32,
    pub bottom_limit: i32,
    pub text_top: i32,
    pub text_bottom: i32,
}
impl TurnEdges {
    fn dir(&self, p: Point) -> Option<isize> {
        if p.y <= self.top {
            Some(-1)
        } else if p.y >= self.bottom && p.y < self.bottom_limit {
            Some(1)
        } else {
            None
        }
    }
    /// The last line going forward or the first line going back, at `x`.
    fn extend_point(&self, dir: isize, x: i32) -> Point {
        let y = if dir > 0 { self.text_bottom - 1 } else { self.text_top + 1 };
        Point::new(x, y)
    }
}

#[derive(Clone, Copy, Debug)]
struct AutoTurn {
    dir: isize,
    /// The finger's x on the new page, in window coordinates.
    x: i32,
    phase: AutoPhase,
}
#[derive(Clone, Copy, Debug)]
enum AutoPhase {
    /// Turn at the given time, or wait for the in-flight request when `None`.
    Ready(Option<Instant>),
    /// A page was turned; its geometry has not arrived yet.
    Turning,
    /// The selection was extended to the new page's edge; waiting for the reply.
    Extending,
}

#[derive(Default)]
pub(super) struct SelectionState {
    pub selected: Option<Selection>,
    pub extending: bool,
    before_extend: Option<Selection>,
    restoring: bool,
    needs_quote: bool,
    pending: Option<SelectionRequest>,
    next_id: u64,
    anchor: Option<TextRange>,
    queued: Option<Point>,
    captured: bool,
    dragging: bool,
    moved: bool,
    /// Where the current drag began, for `moved`'s tap-slop threshold.
    drag_start: Option<Point>,
    offset: Point,
    released: bool,
    /// The `Geometry` request that resizes a long-pressed word to a
    /// dictionary match (`fit`): its reply keeps the text and context. With
    /// it, the range, text and anchor to restore if the engine finds nothing.
    fitting: Option<(u64, Fitted)>,
    /// The band the finger is in during a drag, armed or not.
    edge: Option<isize>,
    /// The automatic page turn a held drag in an edge band drives.
    auto: Option<AutoTurn>,
}

impl SelectionState {
    pub(super) fn notice_context(&self) -> u64 {
        crate::ui::widgets::toast::context((
            self.next_id,
            self.pending.map(|r| (r.id, r.generation, r.page)),
            self.selected.as_ref().map(|s| (&s.range.start.0, &s.range.end.0)),
        ))
    }

    pub fn restore_selection(&mut self, mut selection: Selection) {
        self.clear();
        selection.rects.clear();
        selection.start_visible = false;
        selection.end_visible = false;
        self.anchor = Some(selection.range.clone());
        self.selected = Some(selection);
        self.restoring = true;
    }
    pub fn clear(&mut self) {
        self.extending = false;
        self.restoring = false;
        self.before_extend = None;
        self.needs_quote = false;
        self.selected = None;
        self.pending = None;
        self.anchor = None;
        self.queued = None;
        self.dragging = false;
        self.moved = false;
        self.drag_start = None;
        self.released = false;
        self.edge = None;
        self.auto = None;
    }

    pub fn preserves_page_selection(&self) -> bool {
        self.extending || self.dragging || self.restoring
    }
    /// Whether the selection stays on the book while a page turns: while
    /// extending, or while the finger is still dragging it.
    pub fn across_pages(&self) -> bool {
        self.extending || self.dragging
    }

    /// When `auto_tick` wants to be called (while a drag is held at an edge).
    pub fn auto_deadline(&self) -> Option<Instant> {
        match self.auto {
            Some(AutoTurn { phase: AutoPhase::Ready(Some(at)), .. }) => Some(at),
            _ => None,
        }
    }

    /// The automatic page turn due at `now`, if the selection is idle enough
    /// to send one. At most one turn is allowed before its geometry lands.
    pub fn auto_tick(&mut self, now: Instant) -> Option<isize> {
        let auto = self.auto.as_mut()?;
        let AutoPhase::Ready(Some(at)) = auto.phase else { return None };
        if now < at {
            return None;
        }
        if self.pending.is_some() {
            auto.phase = AutoPhase::Ready(None);
            return None;
        }
        auto.phase = AutoPhase::Turning;
        Some(auto.dir)
    }

    /// The turn could not be made (start or end of the book): stop trying.
    pub fn auto_turn_failed(&mut self) {
        self.auto = None;
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// A selection is shown, asked for, or still under the finger.
    pub fn active(&self) -> bool {
        self.selected.is_some() || self.busy() || self.dragging
    }

    /// The released selection's text and whether the touch never dragged it,
    /// i.e. it is still the word the long press selected.
    pub fn take_released(&mut self) -> Option<(String, bool)> {
        if !self.released || self.busy() {
            return None;
        }
        self.released = false;
        self.selected.as_ref().map(|s| (s.text.clone(), !self.moved))
    }

    pub fn adjusting(&self, g: Gesture, theme: &crate::ui::theme::Theme, cover: Option<Rect>) -> bool {
        if self.captured {
            return !matches!(g, Gesture::Down(_));
        }
        matches!(g, Gesture::Down(p) if self.on_handle(p, theme, cover))
    }

    /// Whether a touch at `p` would grab one of the selection's handles.
    /// `cover` is an overlay over the page: see `handles`.
    pub fn on_handle(&self, p: Point, theme: &crate::ui::theme::Theme, cover: Option<Rect>) -> bool {
        self.handles(theme.px(4.5).max(2), cover).is_some_and(|handles| {
            handles.iter().any(|(center, _)| Rect::centered(*center, theme.px(44.), theme.px(44.)).contains(p))
        })
    }

    fn finish(&mut self, context: SelectionRequest, worker: &Worker) {
        if self.released
            && !self.busy()
            && self.needs_quote
            && let Some(s) = &self.selected
        {
            let range = s.range.clone();
            self.needs_quote = false;
            self.request(context, SelectionQuery::Range(range), worker);
        }
    }
    /// Resizes a long-pressed word's selection to `units` of its lookup
    /// context, the span the dictionary shown matched: the range and text at
    /// once, the rectangles when the engine replies. Not while a request is
    /// in flight or a touch holds the selection; true when it asked.
    pub fn fit(&mut self, units: std::ops::Range<usize>, context: SelectionRequest, worker: &Worker) -> bool {
        if self.busy() || self.captured || self.extending {
            return false;
        }
        let Some(selection) = &mut self.selected else { return false };
        let Some(lookup) = &selection.context else { return false };
        let (Some(first), Some(last)) =
            (lookup.units.get(units.start), units.end.checked_sub(1).and_then(|i| lookup.units.get(i)))
        else {
            return false;
        };
        let range = TextRange { start: first.range.start.clone(), end: last.range.end.clone() };
        if range == selection.range {
            return false;
        }
        let Some(text) = lookup.text.get(first.span.start..last.span.end) else { return false };
        let previous = Fitted {
            range: std::mem::replace(&mut selection.range, range.clone()),
            text: std::mem::replace(&mut selection.text, text.to_owned()),
            anchor: self.anchor.replace(range.clone()),
        };
        self.request(context, SelectionQuery::Geometry(range), worker);
        self.fitting = self.pending.map(|p| (p.id, previous));
        true
    }
    pub fn extend(&mut self) {
        self.before_extend = self.selected.clone();
        self.extending = true;
        self.released = false;
        // A dragged handle left the anchor at the other end only: the
        // passage selected so far is what extends.
        if let Some(s) = &self.selected {
            self.anchor = Some(s.range.clone());
        }
    }
    pub fn cancel_extend(&mut self) -> Option<(usize, crate::document::Position)> {
        let previous = self.before_extend.take()?;
        let destination = (previous.start_page, previous.range.start.clone());
        self.pending = None;
        self.queued = None;
        self.extending = false;
        self.restoring = true;
        self.anchor = Some(previous.range.clone());
        self.selected = Some(previous);
        Some(destination)
    }
    pub fn page(&mut self, context: SelectionRequest, worker: &Worker) {
        if self.restoring {
            self.restoring = false;
            if let Some(s) = &self.selected {
                self.request(context, SelectionQuery::Geometry(s.range.clone()), worker);
            }
            return;
        }
        if !self.across_pages() {
            self.clear();
            return;
        }
        self.pending = None;
        self.queued = None;
        self.released = false;
        if let Some(s) = &mut self.selected {
            s.rects.clear();
            s.start_visible = false;
            s.end_visible = false;
            let range = s.range.clone();
            self.request(context, SelectionQuery::Geometry(range), worker);
        }
    }
    pub fn sleep(&mut self) {
        self.clear();
        self.captured = false;
    }

    /// Each handle's dot and the point on its line it drags. A handle whose
    /// line is under `cover` is hidden like one off the page: its dot sits
    /// outside the line and would otherwise stick out of the overlay.
    fn handles(&self, radius: i32, cover: Option<Rect>) -> Option<[(Point, Point); 2]> {
        let selection = self.selected.as_ref()?;
        let first = selection.rects.first()?;
        let last = selection.rects.last()?;
        let shown = |line: &Rect| cover.is_none_or(|c| !c.contains(line.center()));
        let (start_x, start_target_x) =
            if selection.start_rtl { (first.right(), first.right() - 1) } else { (first.x, first.x + 1) };
        let (end_x, end_target_x) =
            if selection.end_rtl { (last.x, last.x + 1) } else { (last.right(), last.right() - 1) };
        Some([
            (
                if selection.start_visible && shown(first) {
                    Point::new(start_x, first.y - radius)
                } else {
                    Point::new(-10000, -10000)
                },
                Point::new(start_target_x, first.center().y),
            ),
            (
                if selection.end_visible && shown(last) {
                    Point::new(end_x, last.bottom() + radius)
                } else {
                    Point::new(-10000, -10000)
                },
                Point::new(end_target_x, last.center().y),
            ),
        ])
    }

    pub fn draw_fill(&self, cx: &mut DrawCx, page: &crate::document::thread::Page) {
        let Some(s) = &self.selected else { return };
        let width = cx.canvas.width() as usize;
        for r in &s.rects {
            let Some(r) = r.intersect(&cx.canvas.bounds()) else { continue };
            if page.color == crate::gfx::ColorMode::Gray8 {
                let mut patch = Vec::with_capacity((r.w * r.h) as usize);
                let shade = if page.dark { 170 } else { 212 };
                for y in r.y..r.bottom() {
                    let start = y as usize * width + r.x as usize;
                    patch.extend(page.pixels[start..start + r.w as usize].iter().map(|v| (*v).min(shade)));
                }
                cx.canvas.blit_gray(r, &patch, r.w as usize);
            } else {
                cx.canvas.shade_rect(r, 212);
            }
        }
    }
    pub fn draw(&self, cx: &mut DrawCx, cover: Option<Rect>) {
        let Some(_selection) = &self.selected else { return };
        let reference = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(cx.canvas.bounds()));
        let radius = reference.px(4.5).max(2);
        if let Some(handles) = self.handles(radius, cover) {
            for (center, target) in handles {
                if center.x < 0 {
                    continue;
                }
                cx.fill(
                    Rect::new(
                        center.x - reference.px(1.),
                        target.y.min(center.y),
                        reference.px(2.),
                        (center.y - target.y).abs(),
                    ),
                    0,
                );
                cx.canvas.fill_circle(center.x as f32, center.y as f32, radius as f32, 0);
            }
        }
        if self.dragging {
            // Fast (DU) updates keep drag feedback responsive; App draws
            // them in black and white and cleans them up once the touch ends.
            cx.hint(cx.canvas.bounds(), RefreshMode::Fast);
        }
    }

    fn request(&mut self, mut context: SelectionRequest, query: SelectionQuery, worker: &Worker) {
        self.next_id += 1;
        context.id = self.next_id;
        self.pending = Some(context);
        worker.send(Command::Select { request: context, query });
    }

    fn focus(&mut self, point: Point, context: SelectionRequest, worker: &Worker) {
        self.needs_quote = true;
        let focus = Point::new(point.x - self.offset.x, point.y - self.offset.y);
        if self.pending.is_some() {
            self.queued = Some(focus);
        } else if let Some(anchor) = self.anchor.clone() {
            self.request(context, SelectionQuery::Extend { anchor, focus }, worker);
        }
    }

    /// Follows the finger into, within or out of a page edge band. Arms the
    /// automatic turn only when the finger enters a band, so a drag that
    /// started inside one does not turn before leaving it.
    fn track_edge(&mut self, p: Point, edges: TurnEdges, now: Instant) {
        let dir = edges.dir(p);
        if dir != self.edge {
            self.edge = dir;
            self.auto = dir.map(|dir| AutoTurn { dir, x: p.x, phase: AutoPhase::Ready(Some(now + TURN_DELAY)) });
        } else if let Some(auto) = &mut self.auto {
            auto.x = p.x;
        }
    }

    /// Wakes an automatic turn that waited for an in-flight selection request.
    fn rearm_auto(&mut self, now: Instant) {
        if let Some(auto) = &mut self.auto
            && matches!(auto.phase, AutoPhase::Ready(None))
            && self.pending.is_none()
        {
            auto.phase = AutoPhase::Ready(Some(now));
        }
    }

    /// Returns true for every event in a touch owned by selection, including
    /// touches dismissing a selection and blank-area long presses.
    pub fn on_gesture(
        &mut self,
        g: Gesture,
        context: SelectionRequest,
        worker: &Worker,
        edges: Option<TurnEdges>,
        cx: &mut EventCx,
    ) -> bool {
        // A timer missed until finger-up can deliver LongPress without End.
        // Every fresh Down still starts a fresh contact.
        if matches!(g, Gesture::Down(_)) {
            self.captured = false;
            self.dragging = false;
            self.drag_start = None;
            self.auto = None;
            self.edge = None;
        }
        match g {
            Gesture::Down(p) if self.selected.is_some() || self.pending.is_some() => {
                self.captured = true;
                self.dragging = false;
                self.moved = false;
                self.auto = None;
                self.edge = edges.and_then(|e| e.dir(p));
                self.drag_start = Some(p);
                let reference = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(cx.screen));
                let radius = reference.px(4.5).max(2);
                let handle = self.handles(radius, None).and_then(|handles| {
                    handles
                        .into_iter()
                        .enumerate()
                        .filter(|(_, (center, _))| {
                            Rect::centered(*center, reference.px(44.), reference.px(44.)).contains(p)
                        })
                        .min_by(|(_, (a, _)), (_, (b, _))| a.distance(p).total_cmp(&b.distance(p)))
                });
                if let Some((index, (_, target))) = handle {
                    self.released = false;
                    let range = &self.selected.as_ref().unwrap().range;
                    let fixed = if index == 0 { &range.end } else { &range.start }.clone();
                    self.anchor = Some(TextRange { start: fixed.clone(), end: fixed });
                    self.queued = None;
                    self.offset = Point::new(p.x - target.x, p.y - target.y);
                    self.dragging = true;
                } else if self.extending {
                    self.dragging = true;
                    self.offset = Point::default();
                    self.focus(p, context, worker);
                } else {
                    self.clear();
                    cx.redraw();
                }
                true
            }
            Gesture::LongPress(p) if !self.captured => {
                self.clear();
                self.captured = true;
                self.dragging = true;
                self.moved = false;
                self.drag_start = Some(p);
                self.offset = Point::default();
                self.edge = edges.and_then(|e| e.dir(p));
                self.request(context, SelectionQuery::Word(p), worker);
                true
            }
            Gesture::Move(p) if self.captured => {
                if self.dragging {
                    // Same tap slop as GestureConfig: a long press only counts
                    // as a drag past 3 mm.
                    if let Some(start) = self.drag_start
                        && start.distance(p) > 3.0 * cx.theme.dpi / 25.4
                    {
                        self.moved = true;
                    }
                    if let Some(edges) = edges {
                        self.track_edge(p, edges, cx.now);
                    }
                    self.focus(p, context, worker);
                }
                true
            }
            _ if self.captured => {
                if g.ends_touch() {
                    self.released = self.dragging;
                    if self.dragging && (self.moved || matches!(g, Gesture::Swipe { .. })) {
                        self.focus(g.pos(), context, worker);
                    }
                    self.dragging = false;
                    self.captured = false;
                    self.auto = None;
                    self.edge = None;
                    self.finish(context, worker);
                }
                true
            }
            _ => false,
        }
    }

    pub fn receive(
        &mut self,
        request: SelectionRequest,
        result: Result<Option<Selection>, String>,
        context: Option<SelectionRequest>,
        edges: Option<TurnEdges>,
        worker: &Worker,
        cx: &mut EventCx,
    ) {
        if self.pending != Some(request)
            || context.is_none_or(|c| c.generation != request.generation || c.page != request.page)
        {
            return;
        }
        self.pending = None;
        let got = matches!(&result, Ok(Some(_)));
        let fitted = self.fitting.take().filter(|(id, _)| *id == request.id).map(|(_, previous)| previous);
        if !matches!(result, Ok(Some(_)))
            && let Some(previous) = fitted.as_ref()
            && let Some(s) = &mut self.selected
        {
            // The range and text change only with the rectangles that show them.
            s.range = previous.range.clone();
            s.text = previous.text.clone();
            self.anchor = previous.anchor.clone();
        }
        match result {
            Ok(Some(mut selection)) => {
                if fitted.is_some()
                    && let Some(previous) = self.selected.take()
                {
                    selection.text = previous.text;
                    selection.context = previous.context;
                }
                if selection.text.is_empty() {
                    selection.text = self.selected.as_ref().map(|s| s.text.clone()).unwrap_or_default();
                }
                // The initial word remains fixed while extending in either direction.
                if self.anchor.is_none() {
                    self.anchor = Some(selection.range.clone());
                }
                self.selected = Some(selection);
                cx.redraw();
            }
            Ok(None) => {} // Blank space leaves the last valid selection intact.
            Err(message) => {
                log::warn!("selection: {message}");
                cx.contextual_toast("Couldn't select text", None);
            }
        }
        let phase = self.auto.map(|a| a.phase);
        let mut sent_edge = false;
        if matches!(phase, Some(AutoPhase::Turning)) {
            // The new page's geometry arrived: extend the selection to its
            // last line going forward or its first line going back.
            let target = match (got, self.dragging, edges, self.auto) {
                (true, true, Some(edges), Some(auto)) => Some(edges.extend_point(auto.dir, auto.x)),
                _ => None,
            };
            match (target, self.anchor.clone()) {
                (Some(focus), Some(anchor)) => {
                    self.queued = None;
                    self.request(request, SelectionQuery::Extend { anchor, focus }, worker);
                    if let Some(auto) = &mut self.auto {
                        auto.phase = AutoPhase::Extending;
                    }
                    sent_edge = true;
                }
                _ => self.auto = None,
            }
        }
        if !sent_edge
            && let Some(focus) = self.queued.take()
            && let Some(anchor) = self.anchor.clone()
        {
            self.request(request, SelectionQuery::Extend { anchor, focus }, worker);
        }
        if matches!(phase, Some(AutoPhase::Extending))
            && let Some(auto) = &mut self.auto
        {
            // The extension to the new page's edge landed: wait before the
            // next turn, so pages stay readable and requests do not stack.
            auto.phase = AutoPhase::Ready(Some(cx.now + TURN_DELAY));
        }
        self.finish(request, worker);
        self.rearm_auto(cx.now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Position;
    use crate::ui::{gesture::Direction, theme::Theme};

    fn with_context(
        test: impl FnOnce(&mut SelectionState, &Worker, &std::sync::mpsc::Receiver<Command>, &mut EventCx),
    ) {
        let (worker, commands) = Worker::recording_stub();
        let mut state = SelectionState::default();
        let theme = Theme::for_dpi(150);
        let mut cx = EventCx {
            theme: &theme,
            screen: Rect::new(0, 0, 600, 800),
            now: std::time::Instant::now(),
            toast: &mut None,
            forced: &mut Vec::new(),
            needs_redraw: &mut false,
            swipe: &mut None,
            battery: None,
            dark: false,
        };
        test(&mut state, &worker, &commands, &mut cx);
    }
    const CONTEXT: SelectionRequest = SelectionRequest { generation: 7, page: 3, id: 0 };
    fn selected(text: &str) -> Selection {
        Selection {
            range: TextRange { start: Position("start".into()), end: Position("end".into()) },
            text: text.into(),
            rects: vec![Rect::new(100, 100, 200, 30)],
            start_page: 0,
            start_visible: true,
            end_visible: true,
            start_rtl: false,
            end_rtl: false,
            context: None,
        }
    }
    fn next(commands: &std::sync::mpsc::Receiver<Command>) -> (SelectionRequest, SelectionQuery) {
        match commands.try_recv().unwrap() {
            Command::Select { request, query } => (request, query),
            _ => panic!("expected selection request"),
        }
    }
    fn edges() -> TurnEdges {
        TurnEdges { top: 120, bottom: 680, bottom_limit: 800, text_top: 60, text_bottom: 740 }
    }
    /// Answers the one selection request in flight with `word`, returning its query.
    fn settle(
        state: &mut SelectionState,
        worker: &Worker,
        commands: &std::sync::mpsc::Receiver<Command>,
        cx: &mut EventCx,
    ) -> SelectionQuery {
        let (request, query) = next(commands);
        state.receive(request, Ok(Some(selected("word"))), Some(CONTEXT), None, worker, cx);
        query
    }
    fn extending(
        state: &mut SelectionState,
        worker: &Worker,
        commands: &std::sync::mpsc::Receiver<Command>,
        cx: &mut EventCx,
    ) {
        let word = selected("word");
        state.selected = Some(word.clone());
        state.extend();
        assert!(state.on_gesture(Gesture::Down(Point::new(120, 300)), CONTEXT, worker, Some(edges()), cx));
        settle(state, worker, commands, cx);
    }


    #[test]
    fn movement_before_word_reply_is_bounded_and_release_keeps_final_focus() {
        with_context(|state, worker, commands, cx| {
            assert!(state.on_gesture(Gesture::LongPress(Point::new(120, 110)), CONTEXT, worker, None, cx));
            let (word, _) = next(commands);
            for x in 121..300 {
                assert!(state.on_gesture(Gesture::Move(Point::new(x, 110)), CONTEXT, worker, None, cx));
            }
            assert!(commands.try_recv().is_err(), "only one request can be in flight");
            assert!(state.on_gesture(Gesture::End(Point::new(310, 110)), CONTEXT, worker, None, cx));
            state.receive(word, Ok(Some(selected("word"))), Some(CONTEXT), None, worker, cx);
            let (extension, query) = next(commands);
            assert!(matches!(query, SelectionQuery::Extend { focus: Point { x: 310, y: 110 }, .. }));
            assert_eq!((extension.generation, extension.page), (7, 3));
            assert!(extension.id > word.id);
            state.receive(word, Ok(Some(selected("obsolete"))), Some(CONTEXT), None, worker, cx);
            assert_eq!(state.selected.as_ref().unwrap().text, "word");
            state.receive(extension, Ok(Some(selected("passage"))), Some(CONTEXT), None, worker, cx);
            assert_eq!(state.selected.as_ref().unwrap().text, "passage");
            let (quote, query) = next(commands);
            assert!(matches!(query, SelectionQuery::Range(_)));
            state.receive(quote, Ok(Some(selected("passage"))), Some(CONTEXT), None, worker, cx);
            assert!(!state.busy());
        });
    }

    #[test]
    fn handles_keep_opposite_endpoint_and_consume_swipes_and_dismissal() {
        with_context(|state, worker, commands, cx| {
            state.selected = Some(selected("passage"));
            let end = state.handles(cx.theme.mm(1.2), None).unwrap()[1].0;
            assert!(state.on_gesture(Gesture::Down(end), CONTEXT, worker, None, cx));
            let to = Point::new(end.x - 250, end.y);
            assert!(state.on_gesture(Gesture::Move(to), CONTEXT, worker, None, cx));
            let (request, query) = next(commands);
            match query {
                SelectionQuery::Extend { anchor, focus } => {
                    assert_eq!(anchor.start, Position("start".into()));
                    assert_eq!(anchor.end, anchor.start);
                    assert_eq!(focus, Point::new(49, 115));
                }
                _ => panic!("expected handle adjustment"),
            }
            assert!(state.on_gesture(Gesture::Swipe { dir: Direction::Left, from: end, to }, CONTEXT, worker, None, cx));
            state.receive(request, Ok(None), Some(CONTEXT), None, worker, cx);
            assert_eq!(state.selected.as_ref().unwrap().text, "passage", "blank drag preserves selection");
            let outside = Point::new(590, 600);
            assert!(state.on_gesture(Gesture::Down(outside), CONTEXT, worker, None, cx));
            assert!(state.selected.is_none());
            assert!(state.on_gesture(Gesture::Tap(outside), CONTEXT, worker, None, cx));
            assert!(!state.on_gesture(Gesture::Down(outside), CONTEXT, worker, None, cx));
            assert!(!state.on_gesture(Gesture::Tap(outside), CONTEXT, worker, None, cx));

            // An RTL start handle drags its line's right edge and keeps the end
            // fixed; a drag reply (no text) moves the end handle to the edge its
            // new endpoint's direction gives.
            state.clear();
            while commands.try_recv().is_ok() {}
            state.selected = Some(Selection { start_rtl: true, ..selected("passage") });
            let first = state.selected.as_ref().unwrap().rects[0];
            let start = state.handles(cx.theme.mm(1.2), None).unwrap()[0].0;
            assert_eq!(start.x, first.right());
            assert!(state.on_gesture(Gesture::Down(start), CONTEXT, worker, None, cx));
            assert!(state.on_gesture(Gesture::Move(Point::new(start.x - 100, start.y)), CONTEXT, worker, None, cx));
            let (request, query) = next(commands);
            match query {
                SelectionQuery::Extend { anchor, focus } => {
                    assert_eq!((&anchor.start, &anchor.end), (&Position("end".into()), &Position("end".into())));
                    assert_eq!(focus, Point::new(first.right() - 1 - 100, first.center().y));
                }
                _ => panic!("expected handle adjustment"),
            }
            let reply = Selection { text: String::new(), start_rtl: true, end_rtl: true, ..selected("") };
            state.receive(request, Ok(Some(reply)), Some(CONTEXT), None, worker, cx);
            assert_eq!(state.handles(cx.theme.mm(1.2), None).unwrap()[1].0.x, first.x, "end handle follows the reply");
        });
    }

    #[test]
    fn obsolete_book_layout_page_request_and_sleep_replies_are_ignored() {
        with_context(|state, worker, commands, cx| {
            let press = Gesture::LongPress(Point::new(120, 110));
            state.on_gesture(press, CONTEXT, worker, None, cx);
            let (request, _) = next(commands);
            for context in [
                None,
                Some(SelectionRequest { page: 4, ..CONTEXT }),
                Some(SelectionRequest { generation: 8, ..CONTEXT }),
            ] {
                state.receive(request, Ok(Some(selected("wrong"))), context, None, worker, cx);
                assert!(state.selected.is_none());
            }
            state.sleep();
            state.receive(request, Ok(Some(selected("slept"))), Some(CONTEXT), None, worker, cx);
            assert!(state.selected.is_none());
            state.on_gesture(press, CONTEXT, worker, None, cx);
            let (new, _) = next(commands);
            assert!(new.id > request.id, "IDs must not be reused after sleep");
            state.receive(request, Ok(Some(selected("old"))), Some(CONTEXT), None, worker, cx);
            assert!(state.selected.is_none());
            state.receive(new, Ok(Some(selected("new"))), Some(CONTEXT), None, worker, cx);
            assert_eq!(state.selected.as_ref().unwrap().text, "new");
            state.clear(); // Same path used by typography, displayed-page changes, and close.
            state.receive(new, Ok(Some(selected("late"))), Some(CONTEXT), None, worker, cx);
            assert!(state.selected.is_none());
        });
    }

    #[test]
    fn blank_long_press_with_a_missed_release_does_not_capture_the_next_touch() {
        with_context(|state, worker, commands, cx| {
            let p = Point::new(590, 10);
            state.on_gesture(Gesture::LongPress(p), CONTEXT, worker, None, cx);
            let (request, _) = next(commands);
            state.receive(request, Ok(None), Some(CONTEXT), None, worker, cx);
            assert!(!state.on_gesture(Gesture::Down(p), CONTEXT, worker, None, cx));
            assert!(!state.on_gesture(Gesture::Tap(p), CONTEXT, worker, None, cx));
        });
    }

    #[test]
    fn release_waits_for_the_final_reply_and_is_consumed_once() {
        with_context(|state, worker, commands, cx| {
            let p = Point::new(120, 110);
            state.on_gesture(Gesture::LongPress(p), CONTEXT, worker, None, cx);
            let (request, _) = next(commands);
            assert!(state.take_released().is_none());
            state.on_gesture(Gesture::End(p), CONTEXT, worker, None, cx);
            assert!(state.take_released().is_none());
            state.receive(request, Ok(Some(selected("word"))), Some(CONTEXT), None, worker, cx);
            assert_eq!(state.take_released().map(|(text, _)| text).as_deref(), Some("word"));
            assert!(state.take_released().is_none());
            state.sleep();
            assert!(state.take_released().is_none());
        });
    }
    #[test]
    fn tiny_drift_keeps_a_long_press_word_and_a_drag_past_slop_clears_it() {
        with_context(|state, worker, commands, cx| {
            let p = Point::new(120, 110);
            let press = |state: &mut SelectionState,
                         dx: i32,
                         worker: &Worker,
                         commands: &std::sync::mpsc::Receiver<Command>,
                         cx: &mut EventCx| {
                state.on_gesture(Gesture::LongPress(p), CONTEXT, worker, None, cx);
                let (word, _) = next(commands);
                let end = Point::new(p.x + dx, p.y);
                state.on_gesture(Gesture::Move(end), CONTEXT, worker, None, cx);
                state.on_gesture(Gesture::End(end), CONTEXT, worker, None, cx);
                state.receive(word, Ok(Some(selected("word"))), Some(CONTEXT), None, worker, cx);
                while let Ok(Command::Select { request, .. }) = commands.try_recv() {
                    state.receive(request, Ok(Some(selected("word"))), Some(CONTEXT), None, worker, cx);
                }
                state.take_released()
            };
            // Within tap slop (3 mm at 150 dpi ≈ 18 px): still the pressed word.
            assert_eq!(press(state, 5, worker, commands, cx), Some(("word".into(), true)));
            while commands.try_recv().is_ok() {}
            // Past the slop: a drag, which the passage bar takes.
            assert_eq!(press(state, 30, worker, commands, cx), Some(("word".into(), false)));
        });
    }

    #[test]
    fn extending_pages_preserves_endpoints_hides_false_and_covered_handles_and_rejects_old_replies() {
        with_context(|state, worker, commands, cx| {
            let initial = selected("passage");
            state.selected = Some(initial.clone());
            // As a dragged start handle leaves it.
            state.anchor = Some(TextRange { start: initial.range.end.clone(), end: initial.range.end.clone() });
            state.extend();
            let next_page = SelectionRequest { page: 4, ..CONTEXT };
            state.page(next_page, worker);
            let (geometry, query) = next(commands);
            assert!(matches!(query,SelectionQuery::Geometry(ref r) if *r==initial.range));
            assert_eq!(state.selected.as_ref().unwrap().range, initial.range);
            assert!(state.handles(3, None).is_none());
            let mut visible = initial.clone();
            visible.start_visible = false;
            visible.text.clear();
            state.receive(geometry, Ok(Some(visible)), Some(next_page), None, worker, cx);
            assert_eq!(state.selected.as_ref().unwrap().text, "passage");
            assert!(state.handles(3, None).unwrap()[0].0.x < 0);
            let last = *state.selected.as_ref().unwrap().rects.last().unwrap();
            assert!(state.handles(3, None).unwrap()[1].0.x >= 0);
            assert!(state.handles(3, Some(last)).unwrap()[1].0.x < 0, "its line is under an overlay");
            state.on_gesture(Gesture::Down(Point::new(350, 110)), next_page, worker, None, cx);
            let (request, query) = next(commands);
            assert!(matches!(query,SelectionQuery::Extend{anchor,..} if anchor==initial.range));
            state.receive(request, Ok(Some(selected("wrong"))), Some(CONTEXT), None, worker, cx);
            assert_eq!(state.selected.as_ref().unwrap().text, "passage");
            state.sleep();
            assert!(!state.extending);
            state.receive(request, Ok(Some(selected("late"))), Some(next_page), None, worker, cx);
            assert!(state.selected.is_none());
        });
    }

    #[test]
    fn edge_band_arms_on_entry_disarms_on_leave_and_ignores_a_drag_started_inside() {
        with_context(|state, worker, commands, cx| {
            let band = edges();
            // A drag begun inside a band does not turn until it leaves and re-enters.
            assert!(state.on_gesture(Gesture::LongPress(Point::new(120, 700)), CONTEXT, worker, Some(band), cx));
            let (word, _) = next(commands);
            state.receive(word, Ok(Some(selected("word"))), Some(CONTEXT), None, worker, cx);
            assert!(state.on_gesture(Gesture::Move(Point::new(150, 710)), CONTEXT, worker, Some(band), cx));
            settle(state, worker, commands, cx);
            assert_eq!(state.auto_deadline(), None, "starting in the band does not arm a turn");
            assert!(state.on_gesture(Gesture::Move(Point::new(150, 300)), CONTEXT, worker, Some(band), cx));
            settle(state, worker, commands, cx);
            assert!(state.on_gesture(Gesture::Move(Point::new(150, 700)), CONTEXT, worker, Some(band), cx));
            settle(state, worker, commands, cx);
            assert!(state.auto_deadline().is_some(), "entering the band arms a turn");
            assert!(state.on_gesture(Gesture::Move(Point::new(150, 400)), CONTEXT, worker, Some(band), cx));
            settle(state, worker, commands, cx);
            assert_eq!(state.auto_deadline(), None, "leaving the band stops it");
            assert!(state.on_gesture(Gesture::Move(Point::new(150, 50)), CONTEXT, worker, Some(band), cx));
            settle(state, worker, commands, cx);
            let at = state.auto_deadline().expect("upper band arms turning back");
            assert_eq!(state.auto_tick(at), Some(-1));
        });
    }

    #[test]
    fn automatic_turn_waits_for_the_timer_then_extends_to_the_new_page_edge() {
        with_context(|state, worker, commands, cx| {
            extending(state, worker, commands, cx);
            let band = edges();
            assert!(state.on_gesture(Gesture::Move(Point::new(150, 700)), CONTEXT, worker, Some(band), cx));
            let _ = settle(state, worker, commands, cx);
            let at = state.auto_deadline().expect("armed");
            assert_eq!(state.auto_tick(at - Duration::from_millis(1)), None);
            assert_eq!(state.auto_tick(at), Some(1));
            assert_eq!(state.auto_deadline(), None, "one turn until its page lands");
            assert_eq!(state.auto_tick(at + Duration::from_secs(1)), None);
            let next_page = SelectionRequest { page: 4, ..CONTEXT };
            state.page(next_page, worker);
            let (geometry, query) = next(commands);
            assert!(matches!(query, SelectionQuery::Geometry(_)));
            state.receive(geometry, Ok(Some(selected("word"))), Some(next_page), Some(band), worker, cx);
            let (extend, query) = next(commands);
            assert!(
                matches!(query, SelectionQuery::Extend { focus: Point { x: 150, y: 739 }, .. }),
                "extends to the last line at the finger's x"
            );
            state.receive(extend, Ok(Some(selected("word"))), Some(next_page), Some(band), worker, cx);
            assert_eq!(state.auto_deadline(), Some(cx.now + TURN_DELAY));
        });
    }

    #[test]
    fn automatic_turn_back_extends_to_the_first_line_of_the_new_page() {
        with_context(|state, worker, commands, cx| {
            extending(state, worker, commands, cx);
            let band = edges();
            assert!(state.on_gesture(Gesture::Move(Point::new(210, 50)), CONTEXT, worker, Some(band), cx));
            let _ = settle(state, worker, commands, cx);
            let at = state.auto_deadline().expect("armed");
            assert_eq!(state.auto_tick(at), Some(-1));
            let previous = SelectionRequest { page: 2, ..CONTEXT };
            state.page(previous, worker);
            let (geometry, _) = next(commands);
            state.receive(geometry, Ok(Some(selected("word"))), Some(previous), Some(band), worker, cx);
            let (_, query) = next(commands);
            assert!(
                matches!(query, SelectionQuery::Extend { focus: Point { x: 210, y: 61 }, .. }),
                "extends to the first line at the finger's x"
            );
        });
    }

    #[test]
    fn busy_selection_defers_the_turn_without_sending_more_requests() {
        with_context(|state, worker, commands, cx| {
            extending(state, worker, commands, cx);
            let band = edges();
            assert!(state.on_gesture(Gesture::Move(Point::new(150, 700)), CONTEXT, worker, Some(band), cx));
            // The drag's extension is still in flight when the timer is due.
            let (extend, _) = next(commands);
            let at = state.auto_deadline().expect("armed");
            assert_eq!(state.auto_tick(at), None);
            assert_eq!(state.auto_deadline(), None, "nothing is scheduled while busy");
            assert!(commands.try_recv().is_err(), "no turn request is queued");
            state.receive(extend, Ok(Some(selected("word"))), Some(CONTEXT), None, worker, cx);
            assert_eq!(state.auto_deadline(), Some(cx.now), "the turn is due as soon as the reply lands");
            assert_eq!(state.auto_tick(cx.now), Some(1));
        });
    }

    #[test]
    fn releasing_at_the_edge_stops_automatic_turns() {
        with_context(|state, worker, commands, cx| {
            extending(state, worker, commands, cx);
            let band = edges();
            assert!(state.on_gesture(Gesture::Move(Point::new(150, 700)), CONTEXT, worker, Some(band), cx));
            let _ = settle(state, worker, commands, cx);
            let at = state.auto_deadline().expect("armed");
            assert!(state.on_gesture(Gesture::End(Point::new(150, 700)), CONTEXT, worker, Some(band), cx));
            assert_eq!(state.auto_deadline(), None);
            assert_eq!(state.auto_tick(at), None);
        });
    }

    #[test]
    fn dragging_hints_fast_refresh_and_release_clears_it() {
        with_context(|state, worker, commands, cx| {
            let mut canvas = crate::gfx::Canvas::new(600, 800);
            let mut text = crate::gfx::TextRenderer::new();
            let mut icons = crate::gfx::IconRenderer::default();
            state.on_gesture(Gesture::LongPress(Point::new(120, 110)), CONTEXT, worker, None, cx);
            let (word, _) = next(commands);
            state.receive(word, Ok(Some(selected("word"))), Some(CONTEXT), None, worker, cx);
            let mut hints = Vec::new();
            state.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, cx.theme, &mut hints), None);
            assert!(hints.iter().any(|h| h.mode == RefreshMode::Fast), "dragging should hint Fast refresh");
            state.on_gesture(Gesture::End(Point::new(120, 110)), CONTEXT, worker, None, cx);
            hints.clear();
            state.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, cx.theme, &mut hints), None);
            assert!(hints.is_empty(), "releasing should stop hinting Fast refresh");
        });
    }

    #[test]
    fn handles_place_center_and_target_by_endpoint_direction() {
        let r = 6;
        let first = Rect::new(100, 100, 120, 30);
        let last = Rect::new(80, 140, 140, 30);
        let ltr_start = (Point::new(first.x, first.y - r), Point::new(first.x + 1, first.center().y));
        let rtl_start = (Point::new(first.right(), first.y - r), Point::new(first.right() - 1, first.center().y));
        let ltr_end = (Point::new(last.right(), last.bottom() + r), Point::new(last.right() - 1, last.center().y));
        let rtl_end = (Point::new(last.x, last.bottom() + r), Point::new(last.x + 1, last.center().y));

        for ((start_rtl, end_rtl), expected) in [
            ((false, false), [ltr_start, ltr_end]),
            ((true, true), [rtl_start, rtl_end]),
            ((true, false), [rtl_start, ltr_end]),
            ((false, true), [ltr_start, rtl_end]),
        ] {
            let state = SelectionState {
                selected: Some(Selection { rects: vec![first, last], start_rtl, end_rtl, ..selected("text") }),
                ..Default::default()
            };
            assert_eq!(state.handles(r, None), Some(expected), "{start_rtl} {end_rtl}");
        }
    }
}
