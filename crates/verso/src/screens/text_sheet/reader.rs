//! Production Text controls over the unchanged document viewport. This host owns
//! reference geometry and collection navigation; Reader owns typography, reflow,
//! generations, anchors and persistence. Settings/setup keep their native editor.
use super::*;
use crate::gfx::{Family, Weight};
use crate::platform::{KeyAction, TextInput};
use crate::store::PaginationSwipe;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{DIVIDER, ROW, RULE, SECONDARY, TypeRole};
use crate::ui::widgets::pager::collection::{Bounds, Collection, Navigation, Ticket};
use crate::ui::widgets::pager::gesture::{Outcome, PaginationGesture};
use crate::ui::widgets::pager::universal::{Intent, Placement, UniversalPagination};
use crate::ui::widgets::sheet::PanelGesture;
use crate::ui::widgets::{Button, ButtonKind, Segment};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resume {
    comparison: Option<preview::Draft>,
    tab: usize,
    selected: Option<usize>,
    picker: bool,
    members: Vec<String>,
    navigation: Option<Collection>,
    draft: Option<crate::ui::widgets::text_field::EditState>,
}

pub(super) struct ReaderText {
    theme: Theme,
    screen: Rect,
    shell: Sheet,
    selected: Option<usize>,
    compare: Button,
    preview: Option<Box<preview::Preview>>,
    pub(super) layouts: Vec<crate::ui::widgets::KeyboardLayout>,
    font: Button,
    font_label: Rect,
    toggles: [ToggleCell; 2],
    selectors: List,
    stepper: Stepper,
    tabs: Segmented,
    adjustment: Rect,
    rules: Vec<Rect>,
    format_headers: [Rect; 2],
    inheritance: [ToggleCell; 2],
    alignment: [Button; 2],
    paragraphs: [Button; 2],
    format_rules: Vec<Rect>,
    margins: ToggleCell,
    fonts: Vec<FontFace>,
    publisher: bool,
    more: Option<MoreFonts>,
    picker: bool,
    font_rows: List,
    more_button: Button,
    navigation: Collection,
    pager: UniversalPagination,
    swipe: PaginationGesture,
    pub pagination_swipe: PaginationSwipe,
    touch: Option<Rect>,
    revision: u64,
    fit_errors: Vec<String>,
}

impl ReaderText {
    pub(super) fn new(
        base: &Theme,
        screen: Rect,
        typography: &Typography,
        fonts: &[FontFace],
        publisher: bool,
        language: &str,
        more: Option<MoreFonts>,
    ) -> Self {
        let v = ReferenceViewport::new(screen);
        let t = base.with_reference(v);
        let wide = v.logical_width == 480;
        let panel = Self::panel(screen, &t, false);
        let shell = Sheet::contextual(panel, screen, true).expect("Text panel fits reference viewport");
        let at =
            |x, y, w, h| Rect::new(panel.x + t.px(x), panel.y + t.px(y), t.px(x + w) - t.px(x), t.px(y + h) - t.px(y));
        let font_label = at(16.0, 13.0, if wide { 199.0 } else { 150.5 }, if wide { 36.0 } else { 32.0 });
        let mut font = Button::control(&typography.font, ButtonKind::Text).with_icon(Icon::ChevronRight);
        font.place_with_hit(
            Rect::new(font_label.x + t.px(40.0), font_label.y, font_label.w - t.px(40.0), font_label.h),
            at(16.0, if wide { 13.0 } else { 11.0 }, if wide { 199.0 } else { 150.5 }, 36.0),
        );
        let toggles = std::array::from_fn(|i| {
            let (label, on) = [("Hyphenation", typography.hyphenate), ("Book styles", typography.book_styles)][i];
            let y = 13.0 + (i + 1) as f32 * 36.0;
            ToggleCell::control_with_hit(
                label,
                on,
                at(16.0, y, if wide { 199.0 } else { 150.5 }, if wide { 36.0 } else { 32.0 }),
                at(16.0, y - if wide { 0.0 } else { 2.0 }, if wide { 199.0 } else { 150.5 }, 36.0),
                &t,
            )
        });
        let mut selectors = List::new(TEXT_ROWS.into_iter().map(|(label, _)| Row::new(label)).collect());
        let area = if wide { at(16.0, 144.0, 199.0, 144.0) } else { at(191.5, 11.0, 150.5, 144.0) };
        selectors.place(Rect { h: TEXT_ROWS.len() as i32 * t.px(36.0), ..area }, t.px(36.0), t.px(10.0));
        let adjustment =
            at(0.0, if wide { 298.0 } else { 165.0 }, if wide { 288.0 } else { 360.0 }, if wide { 62.0 } else { 56.0 });
        let mut stepper = Stepper::control("—", &t);
        let (sw, sh) = Stepper::control_size(&t);
        stepper.place_control(Rect::new(panel.right() - t.px(155.0), adjustment.y + t.px(9.0), sw, sh), &t);
        let mut tabs = Segmented::control(&["Text", "Format"], TAB_TEXT);
        tabs.items = vec![
            Segment::IconText(Icon::TextSize, "Text".into()),
            Segment::IconText(Icon::ReaderFormat, "Format".into()),
        ];
        tabs.place_tabs(if wide { at(228.0, 116.0, 60.0, 128.0) } else { at(92.0, 221.0, 176.0, 44.0) }, wide);
        let rules = if wide {
            vec![at(228.0, 0.0, 1.0, 298.0), at(16.0, 129.0, 199.0, 1.0), Rect { h: t.hairline, ..adjustment }]
        } else {
            vec![
                at(179.5, 13.0, 1.0, 140.0),
                at(16.0, 44.0, 150.5, 1.0),
                at(16.0, 165.0, 328.0, 1.0),
                at(16.0, 221.0, 328.0, 1.0),
            ]
        };
        // Frozen FormatControls geometry, read directly from 03/10C source.
        // Portrait's extra margins row grows upward; adjustment/tabs never move.
        let format_panel = Self::panel(screen, &t, true);
        let f = |x, y, w, h| {
            Rect::new(format_panel.x + t.px(x), format_panel.y + t.px(y), t.px(x + w) - t.px(x), t.px(y + h) - t.px(y))
        };
        let width = if wide { 199.0 } else { 328.0 };
        let format_headers =
            [f(16.0, if wide { 5.5 } else { 9.0 }, width, 28.0), f(16.0, if wide { 116.5 } else { 89.0 }, width, 28.0)];
        let toggle_width = ToggleCell::measured_width("Use book", &t, &mut crate::gfx::TextRenderer::new());
        let inheritance = std::array::from_fn(|i| {
            let header = format_headers[i];
            let visual = Rect { x: header.right() - toggle_width, w: toggle_width, ..header };
            ToggleCell::control_with_hit(
                "Use book",
                true,
                visual,
                Rect {
                    h: if wide {
                        let y = if i == 0 { 5.5 } else { 116.5 };
                        t.px(y + 36.0) - t.px(y)
                    } else {
                        visual.h
                    },
                    ..visual
                },
                &t,
            )
        });
        let alignment = std::array::from_fn(|i| {
            let (label, icon) = [("Left", Icon::AlignLeft), ("Justify", Icon::AlignJustify)][i];
            let mut button = Button::choice(label, false).with_icon(icon);
            let w = (width - 8.0) / 2.0;
            button.place(
                f(16.0 + i as f32 * (w + 8.0), if wide { 43.5 } else { 37.0 }, w, if wide { 44.0 } else { 36.0 }),
                &t,
            );
            button
        });
        let paragraphs = std::array::from_fn(|i| {
            let (label, icon) = [("Indent", Icon::ParagraphIndent), ("Spaced", Icon::ParagraphSpaced)][i];
            let mut button = Button::choice(label, false).with_icon(icon);
            button.check = wide;
            let visual = if wide {
                f(16.0, 154.5 + i as f32 * 46.0, width, 40.0)
            } else {
                f(16.0 + i as f32 * 168.0, 117.0, 160.0, 36.0)
            };
            let hit = if wide { f(16.0, 152.5 + i as f32 * 46.0, width, 44.0) } else { visual };
            button.place_with_hit(visual, hit);
            button
        });
        let margins = ToggleCell::control(
            "Use book margins",
            typography.book_margins,
            f(16.0, if wide { 248.5 } else { 165.0 }, width, 44.0),
            &t,
        );
        let format_rules = vec![
            f(16.0, if wide { 101.5 } else { 81.0 }, width, 1.0),
            f(16.0, if wide { 248.5 } else { 165.0 }, width, 1.0),
        ];
        let mut filtered = menu_fonts(fonts, &listing_folders(), language, &typography.font);
        if publisher {
            filtered.insert(0, FontFace { name: "Publisher font".into(), file: None });
        }
        let rows = filtered.iter().map(|_| Row::new("")).collect();
        let mut font_rows = List::new(rows);
        let font_area = Rect::new(panel.x, panel.y + t.px(37.0), panel.w, panel.h - t.px(81.0));
        font_rows.place(font_area, t.px(46.0), t.px(16.0));
        let capacity = font_rows.paging().range(0).len().max(1);
        let index = filtered.iter().position(|f| f.name == typography.font).unwrap_or(0);
        let navigation = Collection::new(1, capacity, Bounds::Known(font_rows.paging().pages()), index / capacity + 1);
        font_rows.page = navigation.displayed - 1;
        let mut more_button = Button::control("More fonts…", ButtonKind::Text).with_icon(Icon::ChevronRight);
        let more_rect = at(if wide { 162.0 } else { 234.0 }, 1.0, 110.0, 36.0);
        more_button.place_with_hit(more_rect, more_rect);
        let mut compare = Button::control("Preview & compare", ButtonKind::Text);
        let end = if more.is_some() { more_button.hit_rect().x } else { panel.right() - t.px(10.) };
        let x = (end - t.px(146.)).max(panel.x + t.px(58.));
        compare.place(Rect::new(x, panel.y + t.px(1.), end - x, t.px(36.)), &t);
        compare.content_padding(t.px(2.));
        compare.enabled = filtered.iter().any(|f| f.name != "Publisher font");
        let mut host = Self {
            compare,
            preview: None,
            layouts: Vec::new(),
            theme: t,
            screen,
            shell,
            selected: None,
            font,
            font_label,
            toggles,
            selectors,
            stepper,
            tabs,
            adjustment,
            rules,
            format_headers,
            inheritance,
            alignment,
            paragraphs,
            format_rules,
            margins,
            fonts: filtered,
            publisher,
            more,
            picker: false,
            font_rows,
            more_button,
            navigation,
            pager: UniversalPagination::default(),
            swipe: PaginationGesture::default(),
            pagination_swipe: PaginationSwipe::Both,
            touch: None,
            revision: 0,
            fit_errors: Vec::new(),
        };
        host.sync(typography);
        host
    }

    fn panel(screen: Rect, t: &Theme, format: bool) -> Rect {
        if screen.w > screen.h {
            screen.split_right(t.px(288.0)).0
        } else {
            screen.split_bottom(t.px(if format { 309.0 } else { 265.0 })).0
        }
    }
    fn place_shell(&mut self) {
        let panel = Self::panel(self.screen, &self.theme, self.tabs.selected == TAB_FORMAT && !self.picker);
        self.shell = Sheet::contextual(panel, self.screen, true).expect("Text/Format fits reference viewport");
    }
    pub(super) fn sync(&mut self, t: &Typography) {
        self.font.label.clone_from(&t.font);
        for (row, (_, setting)) in self.selectors.rows.iter_mut().zip(TEXT_ROWS) {
            row.value = Some(match setting {
                Adjustment::FontSize => format!("{} pt", t.size_pt),
                Adjustment::LineSpacing => format!("{}%", t.line_spacing),
                _ => setting.value(t).1.to_string(),
            });
        }
        self.toggles[0].toggle.on = t.hyphenate;
        self.toggles[1].toggle.on = t.book_styles;
        self.margins.toggle.on = t.book_margins;
        self.inheritance[0].toggle.on = t.alignment == Alignment::Book;
        self.inheritance[1].toggle.on = t.paragraphs == Paragraphs::Book;
        let custom = t.custom_paragraphs();
        for (i, b) in self.alignment.iter_mut().enumerate() {
            b.enabled = !self.inheritance[0].toggle.on;
            b.selected = t.custom_alignment() == if i == 0 { Alignment::Left } else { Alignment::Justify };
        }
        for (i, b) in self.paragraphs.iter_mut().enumerate() {
            b.enabled = !self.inheritance[1].toggle.on;
            b.selected = if i == 0 { custom.indent } else { custom.spaced };
        }
        if let Some(setting) = self.active_adjustment() {
            let (range, value) = setting.value(t);
            self.stepper.value = value.to_string();
            self.stepper.can_less = value > range.min;
            self.stepper.can_more = value < range.max;
        } else {
            self.stepper.value = "—".into();
            self.stepper.can_less = false;
            self.stepper.can_more = false;
        }
        self.revision += 1;
    }
    pub(super) fn state(&self) -> Resume {
        Resume {
            comparison: self.preview.as_ref().map(|p| p.state()),
            tab: self.tabs.selected,
            selected: self.selected,
            picker: self.picker,
            members: self.fonts.iter().map(|f| f.name.clone()).collect(),
            navigation: Some(self.navigation.clone()),
            draft: self.pager.draft(),
        }
    }
    pub(super) fn restore(&mut self, state: &Resume, typography: &Typography) {
        self.tabs.selected = state.tab;
        self.selected = state.selected;
        self.picker = state.picker;
        if let Some(draft) = &state.comparison {
            self.preview = preview::Preview::new(&self.theme, self.screen, &self.fonts, typography, &self.layouts);
            if let Some(p) = &mut self.preview {
                p.restore(draft);
            }
        }
        self.place_shell();
        if state.members == self.fonts.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
            && let Some(n) = &state.navigation
        {
            self.navigation = n.clone();
            self.navigation.reconfigure(
                1,
                0,
                self.font_rows.paging().range(0).len().max(1),
                Bounds::Known(self.font_rows.paging().pages()),
            );
            self.font_rows.page = self.navigation.displayed - 1;
        }
        self.pager.restore_draft(&state.draft, &self.navigation, self.screen, &self.theme);
        self.sync(typography);
    }
    pub(super) fn shell_rect(&self) -> Rect {
        self.shell.rect()
    }
    #[cfg(test)]
    pub(super) fn font_rect(&self) -> Rect {
        self.font.hit_rect()
    }
    #[cfg(test)]
    pub(super) fn selector_rect(&self, label: &str) -> Rect {
        let label = if label == "Size" { "Font size" } else { label };
        let i = TEXT_ROWS.iter().position(|(name, _)| *name == label).expect("unknown Text selector");
        self.selectors.row_rect(i)
    }
    #[cfg(test)]
    pub(super) fn stepper_parts(&self) -> (Rect, Rect, Rect) {
        self.stepper.parts()
    }
    #[cfg(test)]
    pub(super) fn outside_rect(&self) -> Rect {
        let panel = self.shell.rect();
        if panel.x > self.screen.x {
            Rect::new(panel.x - 4, panel.y + 4, 1, 1)
        } else {
            Rect::new(panel.x + 4, panel.y - 4, 1, 1)
        }
    }
    #[cfg(test)]
    pub(super) fn font_row(&self, k: usize) -> Rect {
        self.font_rows.row_rect(k)
    }
    #[cfg(test)]
    pub(super) fn picker_open(&self) -> bool {
        self.picker
    }
    pub(super) fn top(&self) -> i32 {
        if self.preview.is_some() { self.screen.y } else { self.shell.rect().y }
    }
    pub(super) fn visual_state(&self) -> (u64, bool, Option<Step>, crate::ui::widgets::pager::universal::VisualState) {
        (
            self.revision,
            self.font.is_pressed() || self.more_button.is_pressed() || self.shell.is_pressed(),
            self.stepper.pressed(),
            self.pager.visual_state(),
        )
    }
    fn complete(&mut self, ticket: Option<Ticket>) {
        if let Some(ticket) = ticket
            && self.navigation.accept(ticket)
        {
            self.font_rows.page = self.navigation.displayed - 1;
            self.revision += 1;
        }
    }
    fn intent(&mut self, intent: Intent) -> Option<TextEvent> {
        match intent {
            Intent::Open => self.navigation.open(),
            Intent::Collapse => self.navigation.collapse(),
            Intent::Navigate(n) => {
                let ticket = self.navigation.navigate(n);
                self.complete(ticket);
            }
            Intent::Slide(p) => self.navigation.slide(p, Instant::now()),
            Intent::Invalid(message) => return Some(TextEvent::Error(message)),
            Intent::Consumed => {}
        }
        self.revision += 1;
        None
    }
    pub(super) fn input(&mut self, input: &TextInput) -> (bool, Option<TextEvent>) {
        if let Some(p) = &mut self.preview {
            p.input(input);
            self.revision += 1;
            return (true, None);
        }
        if !self.picker {
            return (false, None);
        }
        let Some(intent) = self.pager.input(input, &self.navigation) else { return (false, None) };
        (true, self.intent(intent))
    }
    pub(super) fn on_key(&mut self, key: KeyAction) -> bool {
        if let Some(p) = &mut self.preview {
            p.key(key);
            self.revision += 1;
            return true;
        }
        if !self.picker {
            return false;
        }
        let action = match key {
            KeyAction::PageNext => Navigation::Next,
            KeyAction::PagePrev => Navigation::Previous,
        };
        let ticket = self.navigation.navigate(action);
        self.complete(ticket);
        true
    }
    pub(super) fn deadline(&self) -> Option<Instant> {
        [self.stepper.deadline(), self.navigation.deadline()].into_iter().flatten().min()
    }
    pub(super) fn on_tick(&mut self, now: Instant, t: &mut Typography) -> bool {
        let ticket = self.navigation.on_tick(now);
        let paged = ticket.is_some();
        self.complete(ticket);
        if let Some(step) = self.stepper.on_tick(now) {
            return self.step(step, t);
        }
        paged
    }
    fn active_adjustment(&self) -> Option<Adjustment> {
        if self.tabs.selected == TAB_FORMAT {
            Some(Adjustment::WordSpacing)
        } else {
            self.selected.map(|i| TEXT_ROWS[i].1)
        }
    }
    fn step(&mut self, step: Step, t: &mut Typography) -> bool {
        let Some(setting) = self.active_adjustment() else { return false };
        let (range, value) = setting.value(t);
        let value = range.next(value, step == Step::More);
        let before = t.clone();
        match setting {
            Adjustment::Contrast => t.contrast = value,
            Adjustment::Weight => t.weight = value,
            Adjustment::LineSpacing => t.line_spacing = value,
            Adjustment::FontSize => t.size_pt = value as f32,
            Adjustment::WordSpacing => t.word_spacing = value,
        }
        self.sync(t);
        before != *t
    }
    #[cfg(feature = "desktop")]
    pub(super) fn capture_pagination(&self) -> serde_json::Value {
        serde_json::json!({"picker":self.picker,"page":self.navigation.displayed,"pages":self.navigation.bounds.total(),"body":[self.font_rows.body_rect().x,self.font_rows.body_rect().y,self.font_rows.body_rect().w,self.font_rows.body_rect().h]})
    }
    fn hit_target(&self, point: Point) -> Option<Rect> {
        let hit = |r: &Rect| r.contains(point);
        if self.picker {
            return self
                .font_rows
                .visible()
                .map(|(_, r)| r)
                .chain([self.compare.hit_rect()])
                .chain(self.more.is_some().then(|| self.more_button.hit_rect()))
                .find(hit);
        }
        let (less, _, more) = self.stepper.parts();
        let common = self.tabs.segments().chain([less, more]);
        if self.tabs.selected == TAB_TEXT {
            common
                .chain([self.font.hit_rect()])
                .chain(self.toggles.iter().map(|t| t.cell))
                .chain(self.selectors.visible().map(|(_, r)| r))
                .find(hit)
        } else {
            common
                .chain(self.alignment.iter().chain(self.paragraphs.iter()).map(Button::hit_rect))
                .chain(self.inheritance.iter().map(|c| c.cell))
                .chain([self.margins.cell])
                .find(hit)
        }
    }
    pub(super) fn on_gesture(&mut self, g: &Gesture, t: &mut Typography) -> Option<TextEvent> {
        if let Some(p) = &mut self.preview {
            self.revision += 1;
            match p.gesture(g)? {
                preview::Outcome::Back => self.preview = None,
                preview::Outcome::Close => return Some(TextEvent::Close),
                preview::Outcome::Use(name) => {
                    self.preview = None;
                    self.picker = false;
                    self.place_shell();
                    if name != t.font {
                        t.font = name;
                        self.sync(t);
                        return Some(TextEvent::Changed);
                    }
                }
            }
            return None;
        }
        if self.picker
            && let Some(intent) = self.pager.on_gesture(g, &self.navigation, self.screen, &self.theme)
        {
            self.swipe.cancel();
            return self.intent(intent);
        }
        match self.shell.route(g) {
            PanelGesture::Dismiss => {
                self.swipe.cancel();
                if self.picker {
                    self.picker = false;
                    self.place_shell();
                    self.revision += 1;
                    return None;
                }
                return Some(TextEvent::Close);
            }
            PanelGesture::Consumed => {
                self.swipe.cancel();
                return None;
            }
            PanelGesture::Content => {}
        }
        if let Gesture::Down(p) = g {
            self.touch = self.hit_target(*p);
        }
        let cancel = match g {
            Gesture::Tap(p) if self.touch.is_none_or(|r| !r.contains(*p)) => Some(Gesture::Cancel(*p)),
            _ => None,
        };
        let g = cancel.as_ref().unwrap_or(g);
        self.revision += 1;
        if self.picker {
            if self.compare.on_gesture(g) {
                self.preview = preview::Preview::new(&self.theme, self.screen, &self.fonts, t, &self.layouts);
                self.swipe.cancel();
                return None;
            }
            if self.more.is_some() && self.more_button.on_gesture(g) {
                return Some(TextEvent::More);
            }
            if let Some(ListEvent::Tapped(i)) = self.font_rows.on_gesture(g)
                && let Some(font) = self.fonts.get(i)
                && t.font != font.name
            {
                t.font = font.name.clone();
                self.sync(t);
                return Some(TextEvent::Changed);
            }
            match self.swipe.on_gesture(
                g,
                self.navigation.gesture_owner(self.font_rows.body_rect()),
                self.pagination_swipe,
            ) {
                Outcome::Navigate(n) => {
                    self.font_rows.on_gesture(&Gesture::Cancel(g.pos()));
                    let ticket = self.navigation.navigate(n.into());
                    self.complete(ticket);
                }
                Outcome::Consumed => {
                    self.font_rows.on_gesture(&Gesture::Cancel(g.pos()));
                }
                Outcome::Ignored => {}
            }
            return None;
        }
        let changed_tab = if let Gesture::Swipe { dir, .. } = g {
            self.tabs.selected = match (self.tabs.selected, dir) {
                (TAB_TEXT, Direction::Left) => TAB_FORMAT,
                (TAB_FORMAT, Direction::Right) => TAB_TEXT,
                _ => return None,
            };
            true
        } else {
            self.tabs.on_gesture(g).is_some()
        };
        if changed_tab {
            self.place_shell();
            self.stepper.on_gesture(&Gesture::Cancel(Point::default()));
            self.sync(t);
            return None;
        }
        let before = t.clone();
        if self.tabs.selected == TAB_TEXT {
            if self.font.on_gesture(g) {
                self.picker = true;
                // A new picker session starts at the current family. Returning
                // from a download/rotation instead restores collection context.
                if let Some(i) = self.fonts.iter().position(|f| f.name == t.font) {
                    let capacity = self.font_rows.paging().range(0).len().max(1);
                    let ticket = self.navigation.navigate(Navigation::Page(i / capacity + 1));
                    self.complete(ticket);
                }
                return None;
            }
            if let Some(ListEvent::Tapped(i)) = self.selectors.on_gesture(g) {
                self.selected = Some(i);
                self.sync(t);
            }
            if let Some(on) = self.toggles[0].on_gesture(g) {
                t.hyphenate = on;
            }
            if let Some(on) = self.toggles[1].on_gesture(g) {
                t.book_styles = on;
            }
        } else {
            if let Some(on) = self.inheritance[0].on_gesture(g) {
                t.use_book_alignment(on);
            }
            if let Some(on) = self.inheritance[1].on_gesture(g) {
                t.use_book_paragraphs(on);
            }
            for (i, button) in self.alignment.iter_mut().enumerate() {
                if button.on_gesture(g) {
                    t.set_custom_alignment(if i == 0 { Alignment::Left } else { Alignment::Justify });
                }
            }
            for (i, button) in self.paragraphs.iter_mut().enumerate() {
                if button.on_gesture(g) {
                    let mut choices = t.custom_paragraphs();
                    if i == 0 {
                        choices.indent = !choices.indent;
                    } else {
                        choices.spaced = !choices.spaced;
                    }
                    t.set_custom_paragraphs(choices);
                }
            }
            if let Some(on) = self.margins.on_gesture(g) {
                t.book_margins = on;
            }
        }
        if let Some(step) = self.stepper.on_gesture(g) {
            self.step(step, t);
        }
        if before != *t {
            self.sync(t);
            return Some(TextEvent::Changed);
        }
        None
    }
    pub(super) fn draw_status(&self, cx: &mut DrawCx, message: &str) -> bool {
        crate::ui::widgets::feedback::preview(cx, message, self.screen, self.shell.rect())
    }

    fn check_fit(&mut self, text: &mut crate::gfx::TextRenderer) {
        let mut errors = Vec::new();
        for (row, (_, rect)) in self.selectors.rows.iter().zip(self.selectors.visible()) {
            let needed = text.width(&row.label, self.theme.text(TypeRole::Label))
                + text.width(row.value.as_deref().unwrap_or(""), self.theme.text(TypeRole::Value))
                + self.theme.px_f32(28.0);
            if needed.ceil() as i32 > rect.w {
                errors.push(format!("{} needs {needed:.1}px; frozen allocation {}px", row.label, rect.w));
            }
        }
        for toggle in &self.toggles {
            if ToggleCell::measured_width(toggle.label, &self.theme, text) > toggle.visual_rect().w {
                errors.push(format!("{} exceeds its frozen allocation", toggle.label));
            }
        }
        if self.tabs.selected == TAB_FORMAT && !self.picker {
            for button in self.alignment.iter().chain(self.paragraphs.iter()) {
                let needed = text.width(&button.label, self.theme.text(TypeRole::Label))
                    + self.theme.px_f32(32.0 + if button.check { 56.0 } else { 0.0 });
                if needed.ceil() as i32 > button.rect().w {
                    errors.push(format!("{} needs {needed:.1}px; frozen tile {}px", button.label, button.rect().w));
                }
            }
        }
        if errors != self.fit_errors {
            for error in &errors {
                log::warn!("Text fit conflict: {error}");
            }
            self.fit_errors = errors;
        }
    }
    pub(super) fn draw(&mut self, cx: &mut DrawCx, typography: &Typography) {
        if let Some(p) = &mut self.preview {
            return p.draw(cx);
        }
        self.check_fit(cx.text);
        let mut hints = Vec::new();
        {
            let theme = self.theme.clone();
            let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, &theme, &mut hints);
            self.draw_reference(&mut local, typography);
        }
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
    }
    fn draw_reference(&mut self, cx: &mut DrawCx, t: &Typography) {
        self.shell.draw(cx);
        if self.picker {
            self.draw_fonts(cx, t);
            self.shell.draw_border(cx);
            return;
        }
        let theme = cx.theme;
        for (i, rule) in self.rules.iter().enumerate() {
            if self.tabs.selected == TAB_TEXT || i >= 2 || (self.screen.w > self.screen.h && i == 0) {
                self.shell.divider(cx, *rule, RULE);
            }
        }
        if self.tabs.selected == TAB_TEXT {
            let r = self.font_label;
            cx.line(
                "Font",
                theme.text(TypeRole::Label).weight(Weight::Regular).gray(SECONDARY),
                Rect { w: theme.px(38.0), ..r },
                HAlign::Left,
            );
            self.font.draw_with_style(cx, theme.text(TypeRole::Value).family(Family::Serif).leading(1.0));
            for toggle in &self.toggles {
                toggle.draw(cx);
            }
            self.selectors.draw_selectors(cx, self.selected);
        } else {
            for ((label, header), toggle) in
                ["Alignment", "Paragraphs"].into_iter().zip(self.format_headers).zip(&self.inheritance)
            {
                cx.line(
                    label,
                    theme.text(TypeRole::Value),
                    Rect { w: toggle.visual_rect().x - header.x - theme.px(8.0), ..header },
                    HAlign::Left,
                );
                toggle.draw(cx);
            }
            for rule in &self.format_rules {
                self.shell.divider(cx, *rule, RULE);
            }
            for button in self.alignment.iter().chain(self.paragraphs.iter()) {
                button.draw(cx);
            }
            if self.screen.w <= self.screen.h {
                for button in &self.paragraphs {
                    if button.enabled && button.selected {
                        let r = button.rect();
                        cx.icon(
                            Icon::Check,
                            Rect::new(r.right() - theme.px(22.0), r.y, theme.px(12.0), r.h),
                            theme.px(12.0),
                            PAPER,
                        );
                    }
                }
            }
            self.margins.draw(cx);
        }
        let r = Rect::new(
            self.shell.rect().x + theme.px(16.0),
            self.adjustment.y + theme.px(13.0),
            self.adjustment.w - theme.px(172.0),
            theme.px(13.0),
        );
        if self.tabs.selected == TAB_TEXT {
            cx.line("ADJUSTING", theme.text(TypeRole::Section), r, HAlign::Left);
        }
        let label = match self.active_adjustment() {
            Some(Adjustment::Contrast) => "Contrast",
            Some(Adjustment::Weight) => "Weight",
            Some(Adjustment::LineSpacing) => "Line spacing (%)",
            Some(Adjustment::FontSize) => "Font size (pt)",
            Some(Adjustment::WordSpacing) => "Word spacing (%)",
            None => "Select a setting",
        };
        cx.line(
            label,
            theme.text(TypeRole::Label).weight(if self.tabs.selected == TAB_FORMAT {
                Weight::SemiBold
            } else {
                Weight::Medium
            }),
            if self.tabs.selected == TAB_FORMAT {
                Rect { y: self.adjustment.y + theme.px(9.0), h: theme.px(40.0), ..r }
            } else {
                Rect { y: r.bottom() + theme.px(2.0), h: theme.px(16.0), ..r }
            },
            HAlign::Left,
        );
        self.stepper.draw(cx);
        self.tabs.draw_tabs(cx);
        self.shell.draw_border(cx);
    }
    fn draw_fonts(&mut self, cx: &mut DrawCx, t: &Typography) {
        let theme = cx.theme;
        let panel = self.shell.rect();
        let head = Rect::new(panel.x + theme.px(16.0), panel.y + theme.px(1.0), theme.px(140.0), theme.px(36.0));
        cx.line(
            "Font",
            theme.text(TypeRole::Heading).family(Family::Serif).size(theme.px_f32(16.0)),
            head,
            HAlign::Left,
        );
        self.compare.draw_with_style(cx, theme.text(TypeRole::Secondary));
        if self.more.is_some() {
            self.more_button.draw_with_style(cx, theme.text(TypeRole::Secondary));
        }
        self.shell.divider(cx, Rect::new(panel.x, head.bottom() - theme.hairline, panel.w, theme.hairline), RULE);
        for (i, row) in self.font_rows.visible() {
            let font = &self.fonts[i];
            if font.name == t.font {
                cx.fill(row, ROW);
                cx.fill(Rect { w: theme.px(3.0), ..row }, INK);
            }
            let pressed = self.font_rows.is_pressed(i);
            if pressed {
                cx.fill(row, INK_FILL);
                cx.hint(row, RefreshMode::Fast);
            }
            let label =
                Rect::new(row.x + theme.px(16.0), row.y + theme.px(5.0), row.w - theme.px(32.0), theme.px(13.0));
            let name = if self.publisher && i == 0 { "Publisher font · Embedded" } else { &font.name };
            cx.line(
                name,
                theme
                    .text(TypeRole::Metadata)
                    .size(theme.px_f32(11.0))
                    .weight(if font.name == t.font { Weight::SemiBold } else { Weight::Medium })
                    .gray(if pressed {
                        PAPER
                    } else if font.name == t.font {
                        INK
                    } else {
                        SECONDARY
                    }),
                label,
                HAlign::Left,
            );
            let family = cx.text.book_family(&font.name, font.file.as_deref());
            cx.line(
                "The pleasure of reading.",
                theme.text(TypeRole::Body).family(family).size(theme.px_f32(18.0)).gray(if pressed {
                    PAPER
                } else {
                    INK
                }),
                Rect { y: row.y + theme.px(22.0), h: theme.px(21.0), ..label },
                HAlign::Left,
            );
            self.shell.divider(cx, Rect::new(row.x, row.bottom() - theme.hairline, row.w, theme.hairline), RULE);
        }
        let owner = Rect::new(
            panel.x + theme.px(16.0),
            panel.bottom() - theme.px(44.0),
            panel.w - theme.px(32.0),
            theme.px(44.0),
        );
        self.shell.divider(cx, Rect::new(panel.x, owner.y, panel.w, theme.hairline), DIVIDER);
        self.pager.place(
            Placement { owner, parent: panel, screen: self.screen, centered: false },
            &self.navigation,
            theme,
            cx.text,
        );
        self.pager.draw(cx, &self.navigation);
    }
}
#[derive(Clone, Copy)]
enum Adjustment {
    Contrast,
    Weight,
    LineSpacing,
    FontSize,
    WordSpacing,
}

// Format uses the same stepper without changing the selected Text row.
const TEXT_ROWS: [(&str, Adjustment); 4] = [
    ("Contrast", Adjustment::Contrast),
    ("Weight", Adjustment::Weight),
    ("Line spacing", Adjustment::LineSpacing),
    ("Font size", Adjustment::FontSize),
];

impl Adjustment {
    fn value(self, t: &Typography) -> (Steps, i32) {
        match self {
            Self::Contrast => (Typography::CONTRAST, t.contrast),
            Self::Weight => (Typography::WEIGHT, t.weight),
            Self::LineSpacing => (Typography::LINE_SPACING, t.line_spacing),
            Self::FontSize => (Typography::SIZE, t.size_pt.round() as i32),
            Self::WordSpacing => (Typography::WORD_SPACING, t.word_spacing),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    fn draw(r: &mut ReaderText, t: &Typography) {
        let mut canvas = Canvas::new(r.screen.w as u32, r.screen.h as u32);
        r.draw(
            &mut DrawCx::new(
                &mut canvas,
                &mut TextRenderer::new(),
                &mut IconRenderer::default(),
                &Theme::for_dpi(300),
                &mut Vec::new(),
            ),
            t,
        );
    }
    fn tap(r: &mut ReaderText, p: Point, t: &mut Typography) -> Option<TextEvent> {
        r.on_gesture(&Gesture::Down(p), t);
        r.on_gesture(&Gesture::Tap(p), t)
    }
    fn host(screen: Rect, t: &Typography) -> ReaderText {
        let fonts = (0..31)
            .map(|i| FontFace { name: if i == 20 { "Literata".into() } else { format!("Family {i:02}") }, file: None })
            .collect::<Vec<_>>();
        ReaderText::new(&Theme::for_dpi(300), screen, t, &fonts, false, "en", None)
    }
    #[test]
    fn comparison_survives_rotation_and_back_keeps_the_book_unchanged() {
        let mut t = Typography::default();
        let original = t.clone();
        let mut r = host(Rect::new(0, 0, 1236, 1648), &t);
        let font = r.font.hit_rect().center();
        tap(&mut r, font, &mut t);
        let compare = r.compare.hit_rect().center();
        tap(&mut r, compare, &mut t);
        draw(&mut r, &t);
        let state = r.state();
        assert!(state.comparison.is_some());
        let mut wide = host(Rect::new(0, 0, 1648, 1236), &t);
        wide.restore(&state, &t);
        draw(&mut wide, &t);
        assert_eq!(wide.state().comparison, state.comparison);
        tap(&mut wide, Point::new(90, 70), &mut t);
        assert!(wide.preview.is_none() && wide.picker);
        assert_eq!(t, original);
    }
    #[test]
    fn font_body_swipes_preserve_typography_and_block_header_and_outside() {
        let mut t = Typography::default();
        let mut r = host(Rect::new(0, 0, 1236, 1648), &t);
        let at = r.font.hit_rect().center();
        tap(&mut r, at, &mut t);
        draw(&mut r, &t);
        let before = t.clone();
        let p = r.font_rows.body_rect().center();
        r.on_gesture(&Gesture::Down(p), &mut t);
        r.on_gesture(&Gesture::Swipe { dir: Direction::Down, from: p, to: Point::new(p.x, p.y + 150) }, &mut t);
        assert_eq!(r.navigation.displayed, 7);
        assert_eq!(t, before);
        for at in [Point::new(5, 5), r.more_button.hit_rect().center()] {
            r.on_gesture(&Gesture::Down(at), &mut t);
            r.on_gesture(&Gesture::Swipe { dir: Direction::Down, from: at, to: p }, &mut t);
            assert_eq!(r.navigation.displayed, 7);
        }
    }
    #[test]
    fn frozen_geometry_density_stepper_and_default_type_fit_all_profiles() {
        for (w, h) in [(600, 800), (1236, 1648), (1860, 2480)] {
            for wide in [false, true] {
                let screen = Rect::new(0, 0, if wide { h } else { w }, if wide { w } else { h });
                let mut typography = Typography::default();
                let mut r = host(screen, &typography);
                assert_eq!(r.selected, None);
                assert!(!r.stepper.can_more && !r.stepper.can_less);
                let step = r.stepper.rect();
                let hits: Vec<_> = std::iter::once(r.font.hit_rect())
                    .chain(r.toggles.iter().map(|t| t.cell))
                    .chain(r.selectors.visible().map(|(_, r)| r))
                    .chain(r.tabs.segments())
                    .chain([r.stepper.parts().0, r.stepper.parts().2])
                    .collect();
                for (i, a) in hits.iter().enumerate() {
                    assert!(screen.contains_rect(a));
                    for b in &hits[i + 1..] {
                        assert!(a.intersect(b).is_none(), "{screen:?}: {a:?} / {b:?}");
                    }
                }
                let mut text = TextRenderer::new();
                for (i, row) in r.selectors.rows.iter().enumerate() {
                    let needed = text.width(&row.label, r.theme.text(TypeRole::Label))
                        + text.width(row.value.as_ref().unwrap(), r.theme.text(TypeRole::Value))
                        + r.theme.px_f32(28.0);
                    assert!(needed.ceil() as i32 <= r.selectors.row_rect(i).w, "{} needs {needed}", row.label);
                }
                let row = r.selectors.row_rect(3).center();
                tap(&mut r, row, &mut typography);
                assert_eq!(r.selected, Some(3));
                assert_eq!(step, r.stepper.rect());
                let format = r.tabs.segments().nth(1).unwrap().center();
                tap(&mut r, format, &mut typography);
                assert_eq!(r.tabs.selected, TAB_FORMAT);
                assert_eq!(step, r.stepper.rect());
                assert!(r.shell.rect().contains_rect(&r.margins.cell));
                assert!(r.margins.cell.bottom() <= r.adjustment.y);
                draw(&mut r, &typography);
                assert!(r.fit_errors.is_empty(), "{:?}", r.fit_errors);
                let text_tab = r.tabs.segments().next().unwrap().center();
                tap(&mut r, text_tab, &mut typography);
                assert_eq!(r.selected, Some(3));
                draw(&mut r, &typography);
            }
        }
    }
    #[test]
    fn text_and_format_step_only_the_active_setting() {
        let mut t = Typography {
            contrast: 0,
            weight: 400,
            line_spacing: 120,
            size_pt: 23.5,
            word_spacing: 100,
            ..Typography::default()
        };
        let mut r = host(Rect::new(0, 0, 1236, 1648), &t);
        let mut expected = t.clone();
        let more = r.stepper.parts().2.center();
        for (index, label) in ["Contrast", "Weight", "Line spacing", "Font size"].into_iter().enumerate() {
            assert_eq!(r.selectors.rows[index].label, label);
            let row = r.selectors.row_rect(index).center();
            tap(&mut r, row, &mut t);
            match index {
                0 => expected.contrast = 1,
                1 => expected.weight = 425,
                2 => expected.line_spacing = 125,
                _ => {
                    assert_eq!(r.selectors.rows[index].value.as_deref(), Some("23.5 pt"));
                    assert_eq!(r.stepper.value, "24");
                    expected.size_pt = 26.0;
                }
            }
            assert!(matches!(tap(&mut r, more, &mut t), Some(TextEvent::Changed)));
            assert_eq!(t, expected);
        }
        let left = r.stepper.parts().0.center();
        r.on_gesture(&Gesture::Down(more), &mut t);
        r.on_gesture(&Gesture::Swipe { dir: Direction::Left, from: more, to: left }, &mut t);
        assert_eq!(r.stepper.value, "100");
        assert!(matches!(tap(&mut r, more, &mut t), Some(TextEvent::Changed)));
        expected.word_spacing = 110;
        assert_eq!(t, expected);
        r.on_gesture(&Gesture::Down(left), &mut t);
        r.on_gesture(&Gesture::Swipe { dir: Direction::Right, from: left, to: more }, &mut t);
        assert_eq!(r.stepper.value, "26");
    }

    #[test]
    fn format_inheritance_independent_choices_disabled_hits_and_rotation() {
        for wide in [false, true] {
            let screen = if wide { Rect::new(0, 0, 1648, 1236) } else { Rect::new(0, 0, 1236, 1648) };
            let mut t = Typography { book_styles: false, ..Typography::default() };
            let mut r = host(screen, &t);
            let original_stepper = r.stepper.rect();
            let tab = r.tabs.segments().nth(1).unwrap().center();
            tap(&mut r, tab, &mut t);
            assert_eq!(r.stepper.rect(), original_stepper);
            let hits: Vec<_> = r
                .alignment
                .iter()
                .chain(r.paragraphs.iter())
                .map(Button::hit_rect)
                .chain(r.inheritance.iter().map(|c| c.cell))
                .chain([r.margins.cell])
                .chain(r.tabs.segments())
                .chain([r.stepper.parts().0, r.stepper.parts().2])
                .collect();
            for (i, a) in hits.iter().enumerate() {
                assert!(r.shell.rect().contains_rect(a), "{a:?}");
                for b in &hits[i + 1..] {
                    assert!(a.intersect(b).is_none(), "{a:?} / {b:?}");
                }
            }
            let left = r.alignment[0].hit_rect().center();
            let indent = r.paragraphs[0].hit_rect().center();
            let spaced = r.paragraphs[1].hit_rect().center();
            let inherit_a = r.inheritance[0].cell.center();
            let inherit_p = r.inheritance[1].cell.center();
            let before = t.clone();
            tap(&mut r, left, &mut t);
            tap(&mut r, indent, &mut t);
            assert_eq!(t, before, "inherited options cannot change remembered choices");
            tap(&mut r, inherit_a, &mut t);
            assert_eq!(t.alignment, Alignment::Justify);
            tap(&mut r, left, &mut t);
            tap(&mut r, inherit_a, &mut t);
            assert_eq!(t.alignment, Alignment::Book);
            tap(&mut r, inherit_p, &mut t);
            assert_eq!(t.paragraph_mode(), 1);
            for (point, expected) in [(indent, 4), (spaced, 2), (indent, 3), (spaced, 1)] {
                tap(&mut r, point, &mut t);
                assert_eq!(t.paragraph_mode(), expected);
            }
            tap(&mut r, spaced, &mut t); // Both
            tap(&mut r, inherit_p, &mut t);
            let state = r.state();
            let mut rotated = host(Rect::new(0, 0, screen.h, screen.w), &t);
            rotated.restore(&state, &t);
            assert_eq!(rotated.tabs.selected, TAB_FORMAT);
            assert!(rotated.paragraphs.iter().all(|b| !b.enabled && b.selected));
            let a = rotated.inheritance[0].cell.center();
            let p = rotated.inheritance[1].cell.center();
            tap(&mut rotated, a, &mut t);
            tap(&mut rotated, p, &mut t);
            assert_eq!(t.alignment, Alignment::Left);
            assert_eq!(t.paragraph_mode(), 3);
            assert!(!t.book_styles && t.book_margins);
            let m = rotated.margins.cell.center();
            tap(&mut rotated, m, &mut t);
            assert!(!t.book_styles && !t.book_margins);
            assert_eq!(t.alignment, Alignment::Left);
            assert_eq!(t.paragraph_mode(), 3);
            draw(&mut rotated, &t);
        }
    }
    #[test]
    fn picker_uses_real_inventory_capacity_pagination_and_restores_rotation_context() {
        let mut typography = Typography::default();
        let mut r = host(Rect::new(0, 0, 1236, 1648), &typography);
        let font = r.font.hit_rect().center();
        tap(&mut r, font, &mut typography);
        draw(&mut r, &typography);
        assert_eq!(r.font_rows.paging().range(0).len(), 4);
        assert_eq!(r.navigation.displayed, 8, "current font is last in the real sorted inventory");
        assert!(r.picker);
        r.intent(Intent::Open);
        r.intent(Intent::Navigate(Navigation::Page(3)));
        let selected_before = typography.clone();
        r.intent(Intent::Navigate(Navigation::Page(4)));
        assert_eq!(typography, selected_before);
        r.intent(Intent::Navigate(Navigation::Return));
        assert_eq!(r.navigation.displayed, 8);
        let state = r.state();
        let mut rotated = host(Rect::new(0, 0, 1648, 1236), &typography);
        rotated.restore(&state, &typography);
        draw(&mut rotated, &typography);
        assert_eq!(rotated.font_rows.paging().range(0).len(), 6);
        assert_eq!(rotated.navigation.displayed, 5);
        assert!(rotated.picker);
        let outside = rotated.outside_rect().center();
        tap(&mut rotated, outside, &mut typography);
        assert!(rotated.picker && !rotated.navigation.expanded);
        draw(&mut rotated, &typography);
        tap(&mut rotated, outside, &mut typography);
        assert!(!rotated.picker);
        assert!(tap(&mut rotated, outside, &mut typography).is_some());
    }
}
