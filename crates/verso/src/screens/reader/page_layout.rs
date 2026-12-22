//! Reader Page Layout and Bar content share one draft. X applies it from either
//! screen. Back retains the draft; sleep/close retain their existing save path.
//! Controls sketch the draft without sending engine previews;
//! rebuilding the interface restores the draft, child, selection and picker page.
//! Setup embeds the same bar/progress controls with immediate saves and no margins.
use super::layout::LayoutEvent;
use crate::screens::navigation::{Header, Navigation};
use crate::screens::settings::shell;
use crate::store::PaginationSwipe;
use crate::ui::widgets::pager::gesture::{Outcome, PaginationGesture};
mod preview;
use crate::geom::Rect;
use crate::gfx::{HAlign, Icon, TextRenderer, Weight};
use crate::page_layout::{BarItem, MAX_MARGIN_MM, MIN_MARGIN_MM, Margins, PageLayout, ProgressLine};
use crate::reader::bars::BarData;
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{DISABLED_TEXT, DIVIDER, INK, PAPER, RULE, SECONDARY, Theme, TypeRole};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::pager::collection::{Bounds, Collection};
use crate::ui::widgets::pager::universal::{Intent, Placement, UniversalPagination};
use crate::ui::widgets::sheet::PanelGesture;
use crate::ui::widgets::{Button, ButtonKind, List, ListEvent, Row, Sheet, Step, Stepper, ToggleCell};
use preview::{draw_margin_diagram, draw_preview};
use std::time::Instant;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Resume {
    pub layout: PageLayout,
    child: bool,
    selected: Option<(usize, usize)>,
    margin: usize,
    visible: [bool; 2],
    line: ProgressLine,
    picker: Option<usize>,
    fixed: bool,
    rtl: bool,
}

const LANDSCAPE_ADJUSTING_Y: f32 = 298.;

pub(crate) struct ReaderLayout {
    pub layout: PageLayout,
    state: Resume,
    screen: Rect,
    theme: Theme,
    shell: Sheet,
    child_header: Option<Header>,
    preview: Rect,
    navigation: Button,
    master: ToggleCell,
    progress: ToggleCell,
    positions: [Button; 2],
    marks: ToggleCell,
    reset: Button,
    margins: [Button; 3],
    stepper: Stepper,
    bars: [ToggleCell; 2],
    slots: [Button; 6],
    selector: Button,
    picker: Sheet,
    rows: List,
    collection: Collection,
    pager: UniversalPagination,
    swipe: PaginationGesture,
    pub pagination_swipe: PaginationSwipe,
    revision: u64,
    embedded: Option<Rect>,
}

impl ReaderLayout {
    pub fn new(t: &Theme, screen: Rect, layout: &PageLayout, _: &crate::document::Typography) -> Self {
        Self::build(
            t,
            screen,
            Resume {
                layout: layout.clone(),
                child: false,
                selected: None,
                margin: 2,
                visible: layout.remembered_bars.unwrap_or([layout.top.on, layout.bottom.on]),
                line: if layout.progress == ProgressLine::Off {
                    layout.remembered_line.filter(|l| *l != ProgressLine::Off).unwrap_or(ProgressLine::Bottom)
                } else {
                    layout.progress
                },
                picker: None,
                fixed: false,
                rtl: false,
            },
        )
    }
    pub fn for_fixed_page(t: &Theme, screen: Rect, layout: &PageLayout, ty: &crate::document::Typography) -> Self {
        let mut s = Self::new(t, screen, layout, ty);
        s.state.fixed = true;
        s
    }
    pub fn with_rtl(mut self, rtl: bool) -> Self {
        self.state.rtl = rtl;
        self
    }
    pub fn set_rtl(&mut self, rtl: bool) {
        self.state.rtl = rtl;
    }
    pub fn resume(&self) -> Resume {
        Resume {
            layout: self.layout.clone(),
            picker: self.state.picker.map(|_| self.collection.displayed),
            ..self.state.clone()
        }
    }
    pub fn restore(t: &Theme, screen: Rect, state: Resume) -> Self {
        Self::build(t, screen, state)
    }
    fn build(base: &Theme, screen: Rect, state: Resume) -> Self {
        let v = ReferenceViewport::new(screen);
        let t = base.with_reference(v);
        let wide = screen.w > screen.h;
        let at = |x, y, w, h| v.rect(x, y, w, h);
        let mut shell = Sheet::fullscreen(
            if state.child { "Bar content" } else { "Page layout" },
            state.child,
            screen,
            &t,
            &mut TextRenderer::new(),
        )
        .expect("reference fullscreen fits");
        if wide {
            shell = shell.compact_header(&t);
        }
        let preview = if state.child {
            if wide { at(8., 106., 168., 126.) } else { at(124., 47.5, 112., 149.) }
        } else if wide {
            at(8., 76., 208., 156.)
        } else {
            at(16., 56., 120., 160.)
        };
        let (x, y, w) = if wide { (240., 49., 224.) } else { (152., 66., 192.) };
        let button = |label: &str, r: Rect| {
            let mut b = Button::control(label, ButtonKind::Text);
            b.place_with_hit(r, r);
            b
        };
        let choice = |label: &str, r: Rect| {
            let mut b = Button::choice(label, false);
            b.place_with_hit(r, r);
            b
        };
        let navigation = button("", at(x, y, w - 50., 44.));
        let master = ToggleCell::control("", false, at(x + w - 42., y, 42., 44.), &t);
        let py = y + if wide { 80. } else { 74. };
        // Extend hit cells into the gap above, keeping the adjoining choices fixed.
        let progress =
            ToggleCell::control_with_hit("Progress line", false, at(x, py - 28., w, 28.), at(x, py - 30., w, 30.), &t);
        let positions = std::array::from_fn(|i| {
            let mut b = choice(
                if i == 0 { "Top" } else { "Bottom" },
                at(x + i as f32 * (w + 8.) / 2., py, (w - 8.) / 2., if wide { 32. } else { 36. }),
            );
            b.icon = Some(if i == 0 { Icon::ProgressTop } else { Icon::ProgressBottom });
            b
        });
        let marks = ToggleCell::control_with_hit(
            "Chapter marks",
            false,
            at(x, py + if wide { 32. } else { 36. }, w, if wide { 28. } else { 32. }),
            at(x, py + if wide { 32. } else { 36. }, w, if wide { 30. } else { 32. }),
            &t,
        );
        let mut reset = button("", if wide { at(404., 207., 60., 20.) } else { at(284., 254., 60., 20.) });
        let reset_visual = reset.rect();
        reset.place_with_hit(reset_visual, if wide { at(404., 199., 60., 36.) } else { at(284., 246., 60., 36.) });
        let margins = std::array::from_fn(|i| {
            choice(
                "",
                if wide {
                    at(240. + i as f32 * 230. / 3., 235., 212. / 3., 48.)
                } else {
                    at(152., 288. + i as f32 * 36., 192., 32.)
                },
            )
        });
        let mut stepper = Stepper::control("3", &t);
        let (sw, sh) = Stepper::control_size(&t);
        let edge = at(if wide { 464. } else { 344. }, if wide { 307. } else { 427. }, 0., 0.);
        stepper.place_control(Rect::new(edge.x - sw, edge.y, sw, sh), &t);
        // Center both controls together in the right pane above Adjusting.
        // Keep the slot grid fixed when a bar is disabled or selected.
        let slot_h = 48.;
        let (bx, bw, by, heading_h, stride) = if wide {
            let header = 44.;
            let heading = 44.;
            let group = heading + slot_h;
            let gap = 12.;
            let y = header + (LANDSCAPE_ADJUSTING_Y - header - 2. * group - gap) / 2.;
            (200., 264., y, heading, group + gap)
        } else {
            (16., 328., 217., 28., 100.)
        };
        let bars = std::array::from_fn(|i| {
            let bottom = by + i as f32 * stride + heading_h;
            let hit_h = heading_h.max(30.);
            ToggleCell::control_with_hit(
                if i == 0 { "Top bar" } else { "Bottom bar" },
                false,
                at(bx, by + i as f32 * stride, bw, heading_h),
                at(bx, bottom - hit_h, bw, hit_h),
                &t,
            )
        });
        let slots = std::array::from_fn(|i| {
            choice(
                "",
                at(
                    bx + (i % 3) as f32 * (bw + 6.) / 3.,
                    by + (i / 3) as f32 * stride + heading_h,
                    (bw - 12.) / 3.,
                    slot_h,
                ),
            )
        });
        let selector = button("", if wide { at(304., 310., 160., 36.) } else { at(184., 430., 160., 36.) });
        let region = if wide { at(184., 36., 296., 324.) } else { at(0., 201., 360., 279.) };
        let picker = Sheet::contextual(region, screen, true).expect("reference picker fits");
        let mut rows = List::new((0..15).map(|i| Row::new(content(i).map_or("Nothing", BarItem::label))).collect());
        let row_height = if wide { 48. } else { 39. };
        rows.place(
            Rect::new(region.x, region.y + t.px(36.), region.w, t.px(row_height) * 5),
            t.px(row_height),
            t.px(16.),
        );
        let collection = Collection::new(2, 5, Bounds::Known(3), state.picker.unwrap_or(1));
        rows.page = collection.displayed - 1;
        let layout = state.layout.clone();
        let mut s = Self {
            layout,
            screen,
            child_header: state.child.then(|| Header::new("Bar content", false, screen, &shell::theme(&t, screen))),
            state,
            theme: t,
            shell,
            preview,
            navigation,
            master,
            progress,
            positions,
            marks,
            reset,
            margins,
            stepper,
            bars,
            slots,
            selector,
            picker,
            rows,
            collection,
            pager: UniversalPagination::default(),
            swipe: PaginationGesture::default(),
            pagination_swipe: PaginationSwipe::Both,
            revision: 0,
            embedded: None,
        };
        s.sync();
        s
    }
    /// Setup shares the Reader controls; its Bar content child retains full-screen ownership.
    pub fn embedded(
        t: &Theme,
        screen: Rect,
        frame: Rect,
        layout: &PageLayout,
        ty: &crate::document::Typography,
    ) -> Self {
        let mut s = Self::new(t, screen, layout, ty);
        s.embed(frame);
        s
    }
    fn embed(&mut self, frame: Rect) {
        self.embedded = Some(frame);
        self.child_header = None;
        if self.state.child {
            return;
        }
        let t = &self.theme;
        let wide = self.screen.w > self.screen.h;
        let controls_h = t.px(196.);
        let group_h = if wide { controls_h } else { t.px(140. + 16.) + controls_h };
        let top = frame.y + (frame.h - group_h) / 2;
        let (x, y, w) = if wide {
            (frame.x + frame.w / 2 + t.px(10.), top, frame.w / 2 - t.px(10.))
        } else {
            (frame.x, top + t.px(156.), frame.w)
        };
        self.preview = Rect::new(
            frame.x,
            top,
            if wide { frame.w / 2 - t.px(10.) } else { frame.w },
            if wide { controls_h } else { t.px(140.) },
        );
        let r = Rect::new(x, y, w - t.px(52.), t.px(44.));
        self.navigation.place_with_hit(r, r);
        self.master = ToggleCell::control("", false, Rect::new(x + w - t.px(44.), y, t.px(44.), t.px(44.)), t);
        self.progress = ToggleCell::control("Progress line", false, Rect::new(x, y + t.px(56.), w, t.px(44.)), t);
        for (i, position) in self.positions.iter_mut().enumerate() {
            let r = Rect::new(x + i as i32 * (w + t.px(8.)) / 2, y + t.px(104.), (w - t.px(8.)) / 2, t.px(44.));
            position.place_with_hit(r, r);
        }
        self.marks = ToggleCell::control("Chapter marks", false, Rect::new(x, y + t.px(152.), w, t.px(44.)), t);
        self.sync();
    }
    pub fn picker_open(&self) -> bool {
        self.state.child
    }
    pub fn reset(&mut self, layout: &PageLayout) {
        self.layout = layout.clone();
        self.state.visible = layout.remembered_bars.unwrap_or([layout.top.on, layout.bottom.on]);
        self.state.line = if layout.progress == ProgressLine::Off {
            layout.remembered_line.unwrap_or(ProgressLine::Bottom)
        } else {
            layout.progress
        };
        self.sync();
    }
    fn bar(&self, k: usize) -> &crate::page_layout::Bar {
        if k == 0 { &self.layout.top } else { &self.layout.bottom }
    }
    fn bar_mut(&mut self, k: usize) -> &mut crate::page_layout::Bar {
        if k == 0 { &mut self.layout.top } else { &mut self.layout.bottom }
    }
    fn value(&self) -> u32 {
        [self.layout.margins.top, self.layout.margins.bottom, self.layout.margins.sides][self.state.margin]
    }
    fn sync(&mut self) {
        self.master.toggle.on = self.layout.top.on || self.layout.bottom.on;
        self.progress.toggle.on = self.layout.progress != ProgressLine::Off;
        self.marks.toggle.on = self.layout.chapter_marks;
        self.marks.toggle.enabled = self.progress.toggle.on;
        for (i, b) in self.positions.iter_mut().enumerate() {
            b.enabled = self.progress.toggle.on;
            b.selected = self.state.line == if i == 0 { ProgressLine::Top } else { ProgressLine::Bottom };
        }
        self.reset.enabled = self.layout.margins != Margins::default();
        for (i, b) in self.margins.iter_mut().enumerate() {
            b.selected = self.state.margin == i;
        }
        self.stepper.value = self.value().to_string();
        self.stepper.can_less = self.value() > MIN_MARGIN_MM;
        self.stepper.can_more = self.value() < MAX_MARGIN_MM;
        for k in 0..2 {
            self.bars[k].toggle.on = self.bar(k).on;
        }
        for i in 0..6 {
            self.slots[i].enabled = self.bar(i / 3).on;
            self.slots[i].selected = self.state.selected == Some((i / 3, i % 3));
        }
        self.selector.enabled = self.state.selected.is_some();
    }
    fn step(&mut self, s: Step) {
        let v = if s == Step::More { self.value() + 1 } else { self.value().saturating_sub(1) }
            .clamp(MIN_MARGIN_MM, MAX_MARGIN_MM);
        match self.state.margin {
            0 => self.layout.margins.top = v,
            1 => self.layout.margins.bottom = v,
            _ => self.layout.margins.sides = v,
        };
        self.sync();
        self.revision += 1;
    }
    pub fn visual_state(&self) -> (u64, PageLayout) {
        (self.revision, self.layout.clone())
    }
    pub fn deadline(&self) -> Option<Instant> {
        self.stepper.deadline()
    }
    pub fn on_tick(&mut self, now: Instant) -> bool {
        if let Some(s) = self.stepper.on_tick(now) {
            self.step(s);
            true
        } else {
            false
        }
    }
    pub fn on_gesture(&mut self, g: &Gesture, _: &Theme, _: &BarData) -> Option<LayoutEvent> {
        self.revision += 1;
        if self.state.picker.is_some() {
            if let Some(intent) = self.pager.on_gesture(g, &self.collection, self.screen, &self.theme) {
                self.swipe.cancel();
                if let Intent::Navigate(n) = intent
                    && let Some(ticket) = self.collection.navigate(n)
                {
                    self.collection.accept(ticket);
                    self.rows.page = self.collection.displayed - 1;
                }
                return None;
            }
            match self.picker.route(g) {
                PanelGesture::Dismiss => {
                    self.swipe.cancel();
                    self.state.picker = None;
                    return None;
                }
                PanelGesture::Consumed => {
                    self.swipe.cancel();
                    return None;
                }
                PanelGesture::Content => {}
            }
            match self.swipe.on_gesture(g, self.collection.gesture_owner(self.rows.body_rect()), self.pagination_swipe)
            {
                Outcome::Navigate(n) => {
                    self.rows.on_gesture(&Gesture::Cancel(g.pos()));
                    if let Some(ticket) = self.collection.navigate(n.into()) {
                        self.collection.accept(ticket);
                        self.rows.page = self.collection.displayed - 1;
                    }
                    return None;
                }
                Outcome::Consumed => {
                    self.rows.on_gesture(&Gesture::Cancel(g.pos()));
                    return None;
                }
                Outcome::Ignored => {}
            }
            if let Some(ListEvent::Tapped(i)) = self.rows.on_gesture(g) {
                if let Some((bar, slot)) = self.state.selected {
                    self.bar_mut(bar).slots[slot] = content(i);
                }
                self.state.picker = None;
            }
            return None;
        }
        // Setup embeds the controls and keeps its own single-level navigation.
        let dismiss = if let Some(header) = &mut self.child_header {
            match header.navigation(g) {
                Some(Navigation::Close) => return Some(LayoutEvent::Close),
                Some(Navigation::Back) => true,
                None => false,
            }
        } else {
            (self.embedded.is_none() || self.state.child) && self.shell.route(g) == PanelGesture::Dismiss
        };
        if dismiss {
            if self.state.child {
                self.state.child = false;
                self.rebuild();
                return None;
            }
            return Some(LayoutEvent::Close);
        }
        if self.state.child {
            for k in 0..2 {
                if let Some(on) = self.bars[k].on_gesture(g) {
                    self.bar_mut(k).on = on;
                    if !on && self.state.selected.is_some_and(|s| s.0 == k) {
                        self.state.selected = None;
                    }
                    self.sync();
                }
            }
            for i in 0..6 {
                if self.slots[i].on_gesture(g) {
                    self.state.selected = Some((i / 3, i % 3));
                    self.sync();
                }
            }
            if self.selector.on_gesture(g)
                && let Some((bar, slot)) = self.state.selected
            {
                let i = self.bar(bar).slots[slot]
                    .and_then(|item| BarItem::ALL.iter().position(|v| *v == item))
                    .map_or(0, |i| i + 1);
                self.state.picker = Some(i / 5 + 1);
                self.collection = Collection::new(2, 5, Bounds::Known(3), i / 5 + 1);
                self.rebuild();
            }
        } else {
            if self.navigation.on_gesture(g) {
                self.state.child = true;
                self.state.selected = None;
                self.rebuild();
                return None;
            }
            if let Some(on) = self.master.on_gesture(g) {
                if on {
                    let vis = if self.state.visible.iter().any(|v| *v) { self.state.visible } else { [false, true] };
                    self.layout.top.on = vis[0];
                    self.layout.bottom.on = vis[1];
                } else {
                    self.state.visible = [self.layout.top.on, self.layout.bottom.on];
                    self.layout.remembered_bars = Some(self.state.visible);
                    self.layout.top.on = false;
                    self.layout.bottom.on = false;
                }
            }
            if let Some(on) = self.progress.on_gesture(g) {
                self.layout.remembered_line = Some(self.state.line);
                self.layout.progress = if on { self.state.line } else { ProgressLine::Off };
            }
            for i in 0..2 {
                if self.positions[i].on_gesture(g) {
                    self.state.line = if i == 0 { ProgressLine::Top } else { ProgressLine::Bottom };
                    self.layout.progress = self.state.line;
                }
            }
            if let Some(on) = self.marks.on_gesture(g) {
                self.layout.chapter_marks = on;
            }
            if !self.state.fixed && self.embedded.is_none() {
                if self.reset.on_gesture(g) {
                    self.layout.margins = Margins::default();
                }
                for i in 0..3 {
                    if self.margins[i].on_gesture(g) {
                        self.state.margin = i;
                    }
                }
                if let Some(s) = self.stepper.on_gesture(g) {
                    self.step(s);
                }
            }
            self.sync();
        }
        None
    }
    fn rebuild(&mut self) {
        let revision = self.revision;
        let embedded = self.embedded;
        *self = Self::restore(&self.theme, self.screen, self.resume());
        if let Some(frame) = embedded {
            self.embed(frame);
        }
        self.revision = revision;
    }
    #[cfg(feature = "desktop")]
    pub(super) fn margin_guide_capture(&self) -> Option<serde_json::Value> {
        if self.embedded.is_some() || self.state.child || self.state.fixed {
            return None;
        }
        let r = |r: Rect| [r.x, r.y, r.w, r.h];
        let page = self.margin_diagram_rect();
        let g = if self.screen.w > self.screen.h {
            preview::shared_guide_geometry(&self.theme, page)
        } else {
            preview::guide_geometry(page)
        };
        Some(
            serde_json::json!({"page":r(page),"upper_preview":r(self.preview),"text":r(g.text),"markers":g.markers.map(r),"selected":self.state.margin}),
        )
    }

    fn margin_diagram_rect(&self) -> Rect {
        let v = ReferenceViewport::new(self.screen);
        if self.screen.w > self.screen.h { self.preview } else { v.rect(18., 294., 116., 92.) }
    }

    pub fn draw(&mut self, cx: &mut DrawCx, data: &BarData) {
        let t = self.theme.clone();
        let v = ReferenceViewport::new(self.screen);
        let wide = self.screen.w > self.screen.h;
        let mut hints = vec![];
        let mut c = DrawCx::new(cx.canvas, cx.text, cx.icons, &t, &mut hints);
        if let Some(header) = &self.child_header {
            let theme = shell::theme(&t, self.screen);
            c.fill(self.screen, PAPER);
            header.draw(&mut c.with_theme(&theme));
        } else if self.embedded.is_none() || self.state.child {
            self.shell.draw(&mut c);
        }
        let at = |x, y, w, h| v.rect(x, y, w, h);

        if wide && self.embedded.is_none() && !self.state.child && !self.state.fixed {
            preview::draw_shared_preview(&mut c, self.preview, &self.layout, data, self.state.margin, self.state.rtl);
        } else {
            draw_preview(
                &mut c,
                self.preview,
                &self.layout,
                data,
                self.state.rtl,
                self.embedded.is_some() && !self.state.child,
            );
        }
        if self.state.child {
            if wide {
                let start = if self.child_header.is_some() { 44. } else { 36. };
                c.canvas.fill_rect(at(183., start, 1., 360. - start), RULE);
                label(&mut c, &summary(&self.layout), at(8., 240., 168., 20.), 12., SECONDARY);
            } else {
                c.canvas.fill_rect(at(0., 200., 360., 1.), RULE);
            }
            if self.state.picker.is_some() {
                self.picker.draw(&mut c);
                let r = self.picker.rect();
                c.line(
                    "Content",
                    t.text(TypeRole::Heading).family(crate::gfx::Family::Serif).size(t.px_f32(16.)),
                    Rect::new(r.x + t.px(16.), r.y, r.w - t.px(32.), t.px(36.)),
                    HAlign::Left,
                );
                if let Some((bar, slot)) = self.state.selected {
                    let name =
                        format!("{} · {}", if bar == 0 { "Top" } else { "Bottom" }, ["Left", "Center", "Right"][slot]);
                    c.line(
                        &name,
                        t.text(TypeRole::Body).size(t.px_f32(12.)).gray(SECONDARY),
                        Rect::new(r.x + t.px(128.), r.y, r.w - t.px(144.), t.px(36.)),
                        HAlign::Right,
                    );
                }
                for i in 0..15 {
                    self.rows.rows[i].mark =
                        self.state.selected.is_some_and(|(b, s)| self.bar(b).slots[s] == content(i));
                    self.rows.rows[i].value =
                        content(i).and_then(|item| data.text(item)).map(|s| format!("{}{}", s.head, s.tail));
                }
                for (i, r) in self.rows.visible() {
                    let row = &self.rows.rows[i];
                    let (bg, fg) = crate::ui::theme::selection_colors(row.mark, row.enabled);
                    c.canvas.fill_rect(r, bg);
                    let inner = r.inset_xy(t.px(16.), 0);
                    let sample = row.value.as_deref().unwrap_or("");
                    let sample_style =
                        t.text(TypeRole::Body).size(t.px_f32(12.)).gray(if row.mark { fg } else { SECONDARY });
                    let sample_w = c.text.width(sample, sample_style).ceil() as i32;
                    c.line(
                        &row.label,
                        t.text(TypeRole::Body)
                            .size(t.px_f32(13.))
                            .weight(if row.mark { Weight::SemiBold } else { Weight::Regular })
                            .gray(fg),
                        Rect { w: (inner.w - sample_w - t.px(12.)).max(t.px(100.)), ..inner },
                        HAlign::Left,
                    );
                    c.line(
                        sample,
                        sample_style,
                        Rect { x: inner.x + inner.w / 2, w: inner.w / 2, ..inner },
                        HAlign::Right,
                    );
                    self.picker.divider(&mut c, Rect { y: r.bottom() - t.hairline, h: t.hairline, ..r }, RULE);
                }
                let owner = Rect::new(r.x + t.px(16.), r.bottom() - t.px(44.), r.w - t.px(32.), t.px(44.));
                self.pager.place(
                    Placement { owner, parent: r, screen: self.screen, centered: false },
                    &self.collection,
                    &t,
                    c.text,
                );
                self.pager.draw(&mut c, &self.collection);
                self.picker.draw_border(&mut c);
            } else {
                for k in 0..2 {
                    draw_toggle_header(&mut c, &self.bars[k]);
                    for s in 0..3 {
                        let i = k * 3 + s;
                        let b = &mut self.slots[i];
                        let r = b.rect();
                        b.draw(&mut c);
                        let ink = if !b.enabled {
                            DISABLED_TEXT
                        } else if b.selected {
                            PAPER
                        } else {
                            INK
                        };
                        label(
                            &mut c,
                            ["LEFT", "CENTER", "RIGHT"][s],
                            Rect { y: r.y + t.px(4.), h: t.px(12.), ..r.inset_xy(t.px(8.), 0) },
                            10.,
                            ink,
                        );
                        let text = self.bar(k).slots[s].map_or("Nothing", BarItem::label);
                        let area = Rect { x: r.x + t.px(8.), y: r.y + t.px(19.), w: r.w - t.px(16.), h: t.px(27.) };
                        let style = t
                            .text(TypeRole::Body)
                            .size(t.px(12.) as f32)
                            .weight(Weight::SemiBold)
                            .leading(13. / 12.)
                            .gray(ink);
                        c.paragraph(text, style, area, HAlign::Left);
                    }
                }
                let r = if wide { at(184., LANDSCAPE_ADJUSTING_Y, 296., 62.) } else { at(0., 418., 360., 62.) };
                c.canvas.fill_rect(Rect { h: t.hairline, ..r }, DIVIDER);
                let name = self
                    .state
                    .selected
                    .map(|(b, s)| {
                        format!("{} · {}", if b == 0 { "Top" } else { "Bottom" }, ["Left", "Center", "Right"][s])
                    })
                    .unwrap_or_else(|| "Select a slot".into());
                label(
                    &mut c,
                    "ADJUSTING",
                    Rect::new(r.x + t.px(16.), r.y + t.px(9.), t.px(145.), t.px(16.)),
                    11.,
                    SECONDARY,
                );
                label(&mut c, &name, Rect::new(r.x + t.px(16.), r.y + t.px(25.), t.px(145.), t.px(24.)), 13., INK);
                self.selector.label = self
                    .state
                    .selected
                    .map(|(b, s)| self.bar(b).slots[s].map_or("Nothing", BarItem::label).to_string())
                    .unwrap_or_else(|| "—".into());
                self.selector.icon = Some(Icon::ChevronDown);
                self.selector.kind = ButtonKind::Secondary;
                self.selector.draw(&mut c);
            }
        } else {
            self.navigation.draw(&mut c);
            let r = self.navigation.rect();
            label(&mut c, "Bar content", Rect { h: t.px(21.), ..r }, 14., INK);
            label(&mut c, &summary(&self.layout), Rect { y: r.y + t.px(24.), h: t.px(16.), ..r }, 11., SECONDARY);
            c.icon(
                Icon::ChevronRight,
                Rect::new(r.right() - t.px(16.), r.y + t.px(14.), t.px(14.), t.px(14.)),
                t.px(14.),
                SECONDARY,
            );
            c.canvas.fill_rect(Rect::new(r.x, r.bottom() - t.hairline, r.w + t.px(50.), t.hairline), RULE);
            c.canvas.fill_rect(Rect::new(r.right() + t.px(7.), r.y + t.px(10.), t.hairline, t.px(24.)), DIVIDER);
            self.master.draw(&mut c);
            draw_toggle_header(&mut c, &self.progress);
            for b in &self.positions {
                b.draw(&mut c);
            }
            self.marks.draw(&mut c);
            if wide && self.embedded.is_none() {
                c.canvas.fill_rect(at(240., 198., 224., 1.), DIVIDER);
            }
            if self.embedded.is_some() {
                // Setup has no margin section or divider.
            } else if wide {
                c.canvas.fill_rect(at(223., 36., 1., 262.), RULE);
            } else {
                c.canvas.fill_rect(at(0., 228., 360., 1.), DIVIDER);
            }
            if !self.state.fixed && self.embedded.is_none() {
                label(
                    &mut c,
                    "Margins",
                    if wide { at(240., 207., 160., 20.) } else { at(16., 254., 230., 20.) },
                    14.,
                    INK,
                );
                self.reset.draw(&mut c);
                let reset = self.reset.rect();
                c.icon(
                    Icon::LayoutReset,
                    Rect::new(reset.x + t.px(10.), reset.y + t.px(3.), t.px(13.), t.px(13.)),
                    t.px(13.),
                    SECONDARY,
                );
                c.line(
                    "Reset",
                    t.text(TypeRole::Body).size(t.px_f32(12.)).gray(SECONDARY),
                    Rect::new(reset.x + t.px(27.), reset.y, reset.w - t.px(27.), reset.h),
                    HAlign::Right,
                );
                for i in 0..3 {
                    let b = &mut self.margins[i];
                    b.draw(&mut c);
                    let r = b.rect().inset_xy(t.px(10.), 0);
                    let ink = if b.selected { PAPER } else { INK };
                    let value = [self.layout.margins.top, self.layout.margins.bottom, self.layout.margins.sides][i];
                    if wide {
                        label(
                            &mut c,
                            ["TOP", "BOTTOM", "SIDE"][i],
                            Rect { y: r.y + t.px(4.), h: t.px(16.), ..r },
                            10.,
                            ink,
                        );
                        label(&mut c, &format!("{value} mm"), Rect { y: r.y + t.px(23.), h: t.px(20.), ..r }, 14., ink);
                    } else {
                        label(&mut c, ["Top", "Bottom", "Side"][i], r, 13., ink);
                        c.line(
                            &format!("{value} mm"),
                            t.text(TypeRole::Value).size(t.px_f32(14.)).weight(Weight::SemiBold).gray(ink),
                            r,
                            HAlign::Right,
                        );
                    }
                }
                if !wide {
                    draw_margin_diagram(&mut c, self.margin_diagram_rect(), self.state.margin);
                }
                let r = if wide { at(0., 298., 480., 62.) } else { at(0., 418., 360., 62.) };
                c.canvas.fill_rect(Rect { h: t.hairline, ..r }, DIVIDER);
                label(
                    &mut c,
                    "ADJUSTING",
                    Rect::new(r.x + t.px(16.), r.y + t.px(10.), t.px(180.), t.px(14.)),
                    11.,
                    SECONDARY,
                );
                label(
                    &mut c,
                    &format!("{} margins (mm)", ["Top", "Bottom", "Side"][self.state.margin]),
                    Rect::new(r.x + t.px(16.), r.y + t.px(26.), t.px(180.), t.px(24.)),
                    13.,
                    INK,
                );
                self.stepper.draw(&mut c);
            }
        }
        if self.embedded.is_none() || self.state.child {
            self.shell.draw_border(&mut c);
        }
        for h in hints {
            cx.hint(h.rect, h.mode);
        }
    }
    #[cfg(test)]
    pub fn close_rect(&self) -> Rect {
        let t = &self.theme;
        Rect::new(self.screen.right() - t.px(52.), self.screen.y, t.px(44.), t.px(44.))
    }
}
fn content(i: usize) -> Option<BarItem> {
    i.checked_sub(1).and_then(|i| BarItem::ALL.get(i).copied())
}
fn summary(l: &PageLayout) -> String {
    format!("Top {} · Bottom {}", if l.top.on { "on" } else { "off" }, if l.bottom.on { "on" } else { "off" })
}
fn label(cx: &mut DrawCx, s: &str, r: Rect, size: f32, ink: u8) {
    let style = cx.theme.text(TypeRole::Body).size(cx.theme.px_f32(size)).gray(ink).weight(
        if matches!(s, "Margins" | "Bar content") || s.ends_with("(mm)") { Weight::SemiBold } else { Weight::Regular },
    );
    cx.line(s, style, r, HAlign::Left);
}
#[cfg(test)]
mod tests;

fn draw_toggle_header(cx: &mut DrawCx, cell: &ToggleCell) {
    let t = cx.theme;
    let r = cell.visual_rect();
    cx.line(
        cell.label,
        t.text(TypeRole::Label).size(t.px_f32(14.)).weight(Weight::SemiBold),
        Rect { w: r.w - t.px(42.), ..r },
        HAlign::Left,
    );
    cell.toggle.draw(cx);
}

#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect) -> Vec<crate::ui::fit::Parts> {
    let root = ReaderLayout::new(t, screen, &PageLayout::default(), &Default::default());
    let (less, _, more) = root.stepper.parts();
    let mut controls = vec![
        root.navigation.rect(),
        root.master.cell,
        root.progress.cell,
        root.marks.cell,
        root.reset.hit_rect(),
        less,
        more,
    ];
    controls.extend(root.positions.iter().map(Button::hit_rect));
    controls.extend(root.margins.iter().map(Button::hit_rect));
    let mut state = root.resume();
    state.child = true;
    let child = ReaderLayout::restore(t, screen, state);
    let mut slots = child.bars.iter().map(|b| b.cell).collect::<Vec<_>>();
    slots.extend(child.slots.iter().map(Button::hit_rect));
    slots.push(child.selector.hit_rect());
    vec![
        crate::ui::fit::Parts::new("Reader Page Layout", screen, controls).reference(16., 15., 28.),
        crate::ui::fit::Parts::new("Reader Bar content", screen, slots).reference(16., 16., 28.),
    ]
}
