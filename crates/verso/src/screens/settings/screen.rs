//! `SettingsPage`: a settings page as a screen on the app stack. It draws
//! the top bar (back, title, battery), builds and lays out the page's rows
//! (`layout::page`), keeps their widgets by `RowId` so that pressed states
//! survive a rebuild, and hands touches back to the page as row events.
//! The rows are built and laid out again only when something they show may
//! have changed (`Laid`), and a touch redraws only when it changed
//! something: a press, the page or the search mark. It turns with the screen when nothing would be lost
//! (no overlay, nothing pending), and notes its page for the rebuild.
//! Opened from a search result, it marks the row found with a bar in the
//! margin until the next touch.
use std::collections::HashMap;
use std::time::Instant;

use crate::geom::Rect;
use crate::gfx::{HAlign, TextRenderer};
use crate::platform::TextInput;
use crate::screens::{Action, EventCx, RelayoutState, Screen};
use crate::store::Store;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, INK2, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, List, ListEvent, Segment, Segmented, Toggle, list};

use super::layout::{self, PageLayout, Placed};
use super::model::{Kind, Opt, Page, Row, RowEvent, RowId, Section};
use super::{PageId, SettingsScreen, pagination, shell};

pub(super) struct SettingsPage<P: Page> {
    header: shell::Header,
    reference: bool,
    screen: Rect,
    pages: pagination::Pages,
    restored_page: Option<usize>,
    pub(super) anchor: Option<usize>,
    picker: Option<shell::Picker>,
    return_focus: Option<RowId>,
    reveal_focus: bool,
    content: Rect,
    /// Landscape: the sections in two columns.
    two_columns: bool,
    store: Store,
    /// `Store::settings_saves` when last drawn.
    settings_seen: u64,
    pub(super) page: P,
    widgets: HashMap<RowId, Widget>,
    /// The rows as last drawn, for touches.
    placed: Vec<(RowId, Placed)>,
    /// The row a search result opened the page at, marked until the next
    /// touch.
    pub(super) mark: Option<RowId>,
    /// The rows as last built and laid out.
    laid: Option<Laid>,
    /// Something reached the page (a touch, a key, a worker's news) since
    /// `laid` was built, so its own state may have changed.
    stale: bool,
    control_touch: bool,
    covered: bool,
    visible_page: Option<usize>,
}

/// A page's rows and their layout, kept between draws so that a press,
/// which only inverts a control, doesn't build the rows and measure every
/// note again. Built again when the page is `stale` or `key` changed.
/// Turning the screen builds a new `SettingsPage` (`relayout_state`).
struct Laid {
    key: LaidKey,
    sections: Vec<Section>,
    layout: PageLayout,
    visible: Vec<usize>,
}

/// What a layout depends on besides the page's own state.
#[derive(Clone, Copy, PartialEq, Eq)]
struct LaidKey {
    /// `Store::settings_saves`: the rows show the stored settings.
    saves: u64,
    /// `TextRenderer::ui_font_changes`: the interface font measures the text.
    font: u32,
    /// The theme, which `Theme::for_dpi` makes from the dpi alone.
    dpi: u32,
}

enum Widget {
    Choice(Segmented),
    Switch(Toggle),
    Button(Button),
    Link(List),
}

impl<P: Page> SettingsPage<P> {
    pub(super) fn new(t: &Theme, screen: Rect, store: Store, page: P) -> Self {
        let reference = page.id().reference();
        let adapted = shell::theme(t, screen);
        let t = if reference { &adapted } else { t };
        Self {
            reference,
            header: if reference && page.id() != PageId::About {
                shell::Header::new(
                    if page.id() == PageId::ProgressImport && screen.w <= screen.h {
                        page.id().short_title()
                    } else {
                        page.id().title()
                    },
                    false,
                    screen,
                    t,
                )
            } else {
                shell::Header::with_battery(page.id().title(), screen, t)
            },
            screen,
            pages: pagination::Pages::new(0x6800 + page.id() as u64),
            restored_page: None,
            anchor: None,
            picker: None,
            return_focus: None,
            reveal_focus: true,
            content: if reference {
                Rect::new(screen.x + t.px(16.), screen.y + t.px(44.), screen.w - t.px(32.), screen.h - t.px(44.))
            } else {
                screen.split_top(t.top_bar).1.inset(t.margin)
            },
            two_columns: screen.w > screen.h,
            settings_seen: store.settings_saves(),
            store,
            page,
            widgets: HashMap::new(),
            placed: Vec::new(),
            mark: None,
            laid: None,
            stale: true,
            control_touch: false,
            covered: false,
            visible_page: None,
        }
    }

    pub(super) fn restore_page(&mut self, page: usize) {
        self.stale = true;
        self.restored_page = Some(page);
    }

    /// The page's rows as they are now, and where they go.
    fn reference_pages(
        &self,
        t: &Theme,
        text: &mut TextRenderer,
        sections: &[Section],
    ) -> Vec<(Vec<usize>, PageLayout)> {
        if self.page.id() == PageId::About {
            let layout = super::about::layout(t, self.content, self.two_columns);
            return vec![((0..layout.rows.len()).collect(), layout)];
        }
        // Keep the profile action on every page, just above the bottom pager.
        // Only the fields scroll, including on the HTTP warning and recovery paths.
        let pin_profile = self.page.id() == PageId::SyncServer;
        let mut area = self.content;
        let fields = if pin_profile {
            let (action, fields) = sections.split_last().expect("profile action");
            debug_assert_eq!(action.rows[0].id, "save_profile");
            area.h -= t.px(60.);
            fields
        } else {
            sections
        };
        let mut pages = layout::editorial(
            t,
            text,
            fields,
            area,
            self.page.id().inline_guidance(),
            self.page.id().compact_groups(),
            &mut |id, w, text| self.page.custom_height(id, w, t, text),
        );
        if pin_profile {
            let bottom = self.content.bottom() - if pages.len() > 1 { t.px(44.) } else { 0 };
            let rect = Rect::new(area.x, bottom - t.px(52.), area.w, t.px(44.));
            let (control, rest) = rect.split_right(t.px(128.));
            let note = Rect { w: rest.w - t.px(10.), ..rest };
            for (visible, layout) in &mut pages {
                visible.push(layout.rows.len());
                layout.rows.push(Placed { rect, control, note, ..Default::default() });
            }
        }
        pages
    }

    fn legacy_layout(&self, t: &Theme, text: &mut TextRenderer, sections: &[Section]) -> PageLayout {
        let page = &self.page;
        let mut custom = |id, w, text: &mut TextRenderer| page.custom_height(id, w, t, text);
        layout::page(t, text, sections, self.content, self.two_columns, &mut custom)
    }

    /// What shows pressed: the back arrow, a row's button or link, and the
    /// custom rows' controls (`Page::custom_pressed`).
    fn pressed(&self) -> (bool, Option<RowId>, u32) {
        let row = self.placed.iter().map(|(id, _)| *id).find(|id| self.widgets.get(id).is_some_and(Widget::pressed));
        (self.header.is_pressed(), row, self.page.custom_pressed())
    }

    /// Hands a touch to the top bar and the rows: what it asks for, and
    /// whether it reached the page (a row event, or a custom row's action).
    fn route(&mut self, g: &Gesture, cx: &mut EventCx) -> (Action, bool) {
        let navigation = self.header.on_gesture(g);
        if let Some(action) = navigation {
            return (if self.page.can_leave() { action } else { Action::None }, false);
        }
        for i in 0..self.placed.len() {
            let (id, placed) = self.placed[i];
            let event = match self.widgets.get_mut(id) {
                Some(Widget::Choice(s)) => s.on_gesture(g).map(RowEvent::Choose),
                Some(Widget::Switch(toggle)) => toggle.on_gesture(g).map(RowEvent::Switch),
                Some(Widget::Button(button)) => button.on_gesture(g).then_some(RowEvent::Tap),
                Some(Widget::Link(link)) => {
                    matches!(link.on_gesture(g), Some(ListEvent::Tapped(_))).then_some(RowEvent::Tap)
                }
                None if placed.control.h == 0 => None,
                None => match self.page.custom_gesture(id, placed.control, g, cx) {
                    Action::None => None,
                    action => {
                        if matches!(action, Action::Push(_)) {
                            self.return_focus = Some(id);
                        }
                        return (action, true);
                    }
                },
            };
            if let Some(event) = event {
                if event == RowEvent::Tap {
                    let sections = self.page.sections();
                    if let Some(row) = sections.iter().flat_map(|s| &s.rows).find(|r| r.id == id)
                        && matches!(&row.kind, Kind::Picker { .. })
                    {
                        self.picker = Some(shell::Picker::new(row, self.screen, cx.theme).with_fit_preview(
                            self.page.id() == PageId::SleepScreen && matches!(row.id, "cover_fit" | "fit"),
                        ));
                        return (Action::None, true);
                    }
                }
                let action = self.page.on_row(id, event, cx);
                if matches!(action, Action::Push(_)) {
                    self.return_focus = Some(id);
                }
                return (action, true);
            }
        }
        (Action::None, false)
    }
}

impl Widget {
    /// Whether it draws a press now; choices and switches draw none.
    fn pressed(&self) -> bool {
        match self {
            Widget::Button(button) => button.is_pressed(),
            Widget::Link(link) => link.is_pressed(0),
            Widget::Choice(_) | Widget::Switch(_) => false,
        }
    }
}

/// The search mark beside a row: a black bar in the margin to its left.
fn mark_bar(t: &Theme, row: Rect) -> Rect {
    Rect::new(row.x - t.mm(3.0), row.y, t.mm(1.0), row.h)
}

/// What a choice's option shows on its segment.
fn segment(option: &Opt) -> Segment {
    Segment::Text(option.name.to_owned())
}

/// `widget` (made when missing or of another kind) set to show `row`, and
/// placed; None for a custom or note row.
fn update(widget: Option<Widget>, row: &Row, placed: &Placed, t: &Theme, reference: bool) -> Option<Widget> {
    Some(match (&row.kind, widget) {
        (Kind::Choice { options, selected, proportional }, widget) => {
            let shows = |item: &Segment, o: &Opt| matches!(item,Segment::Text(text) if text==o.name);
            let same = |s: &Segmented| {
                s.is_proportional() == *proportional
                    && s.items.len() == options.len()
                    && s.items.iter().zip(options).all(|(i, o)| shows(i, o))
            };
            let mut s = match widget {
                Some(Widget::Choice(s)) if same(&s) => s,
                _ => {
                    let s = Segmented::new(options.iter().map(segment).collect(), 0);
                    if *proportional { s.proportional() } else { s }
                }
            };
            s.selected = selected.unwrap_or(options.len());
            s.disabled = if row.enabled { Vec::new() } else { (0..options.len()).collect() };
            s.place(placed.control);
            Widget::Choice(s)
        }
        (&Kind::Switch { on }, widget) => {
            let mut toggle = match widget {
                Some(Widget::Switch(toggle)) => toggle,
                _ => {
                    if reference {
                        Toggle::control(on)
                    } else {
                        Toggle::new(on)
                    }
                }
            };
            (toggle.on, toggle.enabled) = (on, row.enabled);
            if reference {
                toggle.place_with_hit(placed.control.right(), placed.control.center().y, t, placed.control);
            } else {
                toggle.place(placed.control.right(), placed.control.center().y, t);
            }
            Widget::Switch(toggle)
        }
        (&Kind::Button { kind }, widget) => {
            let mut button = match widget {
                Some(Widget::Button(button)) => button,
                _ if reference && matches!(row.id, "refresh" | "save_profile") => {
                    Button::control(row.label.clone(), kind)
                }
                _ => Button::new(row.label.clone(), kind),
            };
            (button.kind, button.enabled) = (kind, row.enabled);
            button.label.clone_from(&row.label);
            button.place(placed.control, t);
            Widget::Button(button)
        }
        (Kind::Picker { options, selected }, widget) => {
            let value = row
                .value_override
                .clone()
                .unwrap_or_else(|| selected.and_then(|i| options.get(i)).map_or("", |o| o.name).to_owned());
            let row = Row::link(row.id, &row.label).value(value).enabled(row.enabled);
            return update(widget, &row, placed, t, reference);
        }
        (Kind::Link { value, sub }, widget) => {
            let mut link = match widget {
                Some(Widget::Link(link)) => link,
                _ => List::new(vec![list::Row::new("").chevron()]),
            };
            let shown = &mut link.rows[0];
            shown.accessory = if row.action { list::Accessory::None } else { list::Accessory::Chevron };
            if row.service_icon.is_some() {
                // The shared icon-row renderer owns its single visible label.
                // List retains the full navigation hit and trailing chevron.
                shown.label.clear();
            } else {
                shown.label.clone_from(&row.label);
            }
            (shown.value, shown.sub, shown.enabled) = (value.clone(), sub.clone(), row.enabled);
            link.place(placed.control, placed.control.h, 0);
            Widget::Link(link)
        }
        (Kind::Note | Kind::Custom, _) => return None,
    })
}

/// Icon navigation and switch rows share typography. A navigation List owns
/// background/chevron first, so pressed ink cannot obscure its one label.
fn draw_service_label(row: &Row, placed: &Placed, cx: &mut DrawCx, pressed: bool) {
    let Some(icon) = row.service_icon else {
        return;
    };
    let t = cx.theme;
    let ink = if pressed {
        crate::ui::theme::PAPER
    } else if row.enabled {
        INK
    } else {
        crate::ui::theme::DISABLED_TEXT
    };
    cx.icon(icon, Rect::new(placed.rect.x, placed.rect.y, t.px(18.), t.px(44.)), t.px(18.), ink);
    cx.paragraph(
        &row.label,
        t.text(crate::ui::theme::TypeRole::Label).size(t.px_f32(13.)).gray(ink),
        placed.label,
        HAlign::Left,
    );
}

impl<P: Page> Screen for SettingsPage<P> {
    fn notice_context(&self) -> u64 {
        crate::ui::widgets::toast::context((
            self.page.id() as u64,
            self.pages.collection.displayed,
            self.pages.collection.expanded,
            self.picker.is_some(),
            self.page.has_overlay(),
            self.store.settings_saves(),
        ))
    }

    fn settings_layer(&self) -> crate::screens::SettingsLayer {
        if !self.page.can_leave() || self.page.owns_save_recovery() || self.page.has_overlay() || self.picker.is_some()
        {
            crate::screens::SettingsLayer::Blocked
        } else {
            crate::screens::SettingsLayer::Page
        }
    }
    fn name(&self) -> &'static str {
        self.page.id().title()
    }

    fn on_return(&mut self, cx: &mut EventCx) {
        self.mark = self.return_focus.take().or(self.mark);
        self.reveal_focus = true;
        self.page.on_return(cx);
        self.stale = true;
        cx.redraw();
    }

    fn relayout_state(&self, state: &mut RelayoutState) {
        // About is a single snapshot opened directly by the drawer.
        if self.reference && self.page.id() != PageId::About {
            let id = self.page.id();
            let focus = self
                .return_focus
                .or(self.mark)
                .filter(|id| self.placed.is_empty() || self.placed.iter().any(|(row, _)| row == id));
            let first = self
                .anchor
                .or_else(|| {
                    let v = &self.laid.as_ref()?.visible;
                    Some(super::pagination::visible_anchor(self.pages.anchor, *v.first()?..*v.last()? + 1))
                })
                .unwrap_or(0);
            state.settings.push(if focus.is_none() && first > 0 {
                SettingsScreen::Rows { id, first }
            } else {
                SettingsScreen::PageState { id, page: self.pages.collection.displayed, focus }
            });
        } else {
            state.settings.push(SettingsScreen::Page(self.page.id()));
        }
    }

    /// The page comes back as it is (`relayout_state`), but an overlay,
    /// typed text or pending work would be lost.
    fn can_relayout(&self) -> bool {
        self.can_auto_turn()
    }

    fn owns_save_recovery(&self) -> bool {
        self.page.owns_save_recovery()
    }

    fn can_auto_turn(&self) -> bool {
        self.picker.is_none()
            && !self.pages.active()
            && !self.page.has_overlay()
            && !self.page.has_pending_work()
            && self.page.can_auto_turn()
    }

    fn notice_area(&self, screen: Rect, _theme: &Theme) -> Rect {
        self.page.notice_area(screen)
    }

    fn draw(&mut self, original: &mut DrawCx) {
        let adapted = shell::theme(original.theme, self.screen);
        let t = if self.reference { &adapted } else { original.theme };
        let mut cx = original.with_theme(t);
        let cx = &mut cx;
        self.header.draw(cx);
        self.settings_seen = self.store.settings_saves();
        let key = LaidKey { saves: self.settings_seen, font: cx.text.ui_font_changes(), dpi: t.dpi.to_bits() };
        if self.stale || self.laid.as_ref().is_none_or(|laid| laid.key != key) {
            let sections = self.page.sections();
            let (visible, layout) = if self.reference {
                let all = self.reference_pages(t, cx.text, &sections);
                self.pages.count_keep_page(self.content, all.len(), self.store.settings_saves(), t);
                if let Some(i) = self.anchor.take() {
                    self.pages.anchor = i;
                    self.restored_page =
                        Some(all.iter().position(|(rows, _)| rows.contains(&i)).map_or(all.len(), |i| i + 1));
                }
                if self.reveal_focus
                    && let Some(mark) = self.mark
                    && let Some(i) = sections.iter().flat_map(|s| &s.rows).position(|r| r.id == mark)
                    && let Some(n) = all.iter().position(|(rows, _)| rows.contains(&i))
                {
                    self.restored_page = Some(n + 1);
                }
                self.reveal_focus = false;
                if let Some(n) = self.restored_page.take() {
                    self.pages.show_first(n.saturating_sub(1));
                }
                let n = self.pages.collection.displayed.saturating_sub(1).min(all.len() - 1);
                all.into_iter().nth(n).unwrap()
            } else {
                let layout = self.legacy_layout(t, cx.text, &sections);
                ((0..layout.rows.len()).collect(), layout)
            };
            self.placed.clear();
            for (i, (row, placed)) in sections.iter().flat_map(|s| &s.rows).zip(&layout.rows).enumerate() {
                if !visible.contains(&i) {
                    continue;
                }
                self.placed.push((row.id, *placed));
                if let Some(widget) = update(self.widgets.remove(row.id), row, placed, t, self.reference) {
                    self.widgets.insert(row.id, widget);
                }
            }
            self.visible_page = Some(self.pages.collection.displayed);
            self.laid = Some(Laid { key, sections, layout, visible });
            self.stale = false;
        }
        let Some(laid) = &self.laid else { unreachable!("laid out above") };
        for (label, rect) in &laid.layout.labels {
            if self.reference {
                shell::heading(label, *rect, cx);
            } else {
                cx.section_label(label, *rect);
            }
        }
        let rule = if matches!(self.page.id(), PageId::Reading | PageId::Display) {
            crate::ui::theme::PAPER
        } else {
            crate::ui::theme::RULE
        };
        for (i, (row, placed)) in laid.sections.iter().flat_map(|s| &s.rows).zip(&laid.layout.rows).enumerate() {
            if !laid.visible.contains(&i) {
                continue;
            }
            if row.service_icon.is_some() && !matches!(row.kind, Kind::Link { .. }) {
                draw_service_label(row, placed, cx, false);
            }
            if row.id == "save_failure" && self.page.owns_save_recovery() {
                continue;
            }
            match row.kind {
                Kind::Switch { .. } if row.service_icon.is_some() => {}
                Kind::Choice { .. } if self.reference => cx.line(&row.label, t.body, placed.label, HAlign::Left),
                Kind::Choice { .. } => cx.section_label(&row.label, placed.label),
                // On two lines when it needs them.
                Kind::Switch { .. } if cx.text.width(&row.label, t.body) > placed.label.w as f32 => {
                    cx.paragraph(
                        &row.label,
                        t.body.gray(if row.enabled { INK } else { INK2 }),
                        placed.label,
                        HAlign::Left,
                    );
                }
                Kind::Switch { .. } => {
                    cx.line(&row.label, t.body.gray(if row.enabled { INK } else { INK2 }), placed.label, HAlign::Left)
                }
                Kind::Button { .. } | Kind::Link { .. } | Kind::Picker { .. } | Kind::Note => {}
                Kind::Custom => self.page.draw_custom(row.id, placed.control, cx),
            }
            match self.widgets.get(row.id) {
                Some(Widget::Choice(s)) if self.reference => s.draw_joined(cx),
                Some(Widget::Choice(s)) => s.draw(cx),
                Some(Widget::Switch(toggle)) => {
                    if self.page.id() == PageId::KeyboardLayouts {
                        toggle.draw_disabled_ink(cx, INK2);
                    } else {
                        toggle.draw(cx);
                    }
                    if self.reference {
                        cx.hline(placed.rect.bottom(), placed.rect.x, placed.rect.right(), t.hairline, rule);
                    }
                }
                Some(Widget::Button(button)) => button.draw(cx),
                Some(Widget::Link(link)) if self.reference => link.draw_with_rule(cx, rule),
                Some(Widget::Link(link)) => link.draw(cx),
                None => {}
            }
            if row.service_icon.is_some() && matches!(row.kind, Kind::Link { .. }) {
                let pressed = matches!(self.widgets.get(row.id), Some(Widget::Link(link)) if link.is_pressed(0));
                draw_service_label(row, placed, cx, pressed);
            }
            if let Some(note) = &row.note
                && placed.note.h > 0
            {
                let style = if row.service_icon.is_some() {
                    t.text(crate::ui::theme::TypeRole::Metadata).size(t.px_f32(10.)).leading(1.5)
                } else {
                    t.small
                };
                cx.paragraph(note, style.gray(INK2), placed.note, HAlign::Left);
            }
        }
        if let Some((_, placed)) = self.placed.iter().find(|(id, _)| Some(*id) == self.mark) {
            cx.fill(mark_bar(t, placed.rect), INK);
        }
        if self.reference {
            self.pages.draw(self.screen, cx);
        }
        if self.page.has_overlay() {
            self.page.draw_overlay(cx);
        }
        if self.picker.as_ref().is_some_and(|picker| {
            !self.page.sections().iter().flat_map(|s| &s.rows).any(|r| r.id == picker.id && r.enabled)
        }) {
            self.picker = None;
        }
        if self.page.owns_save_recovery() {
            self.picker = None;
        }
        if let Some(picker) = &mut self.picker {
            picker.draw(cx);
        }
    }

    /// Pages have no pages of their own; an overlay may.
    fn on_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) -> Action {
        if self.picker.is_some() {
            return Action::None;
        }
        if self.reference && !self.page.has_overlay() {
            self.mark = None;
            self.return_focus = None;
            self.pages.key(key);
            self.stale = true;
            cx.redraw();
        }
        if self.page.has_overlay() {
            self.page.overlay_key(key, cx);
            self.stale = true;
        }
        Action::None
    }

    /// Redraws only for a change: a press shown or lifted, the page's state
    /// or settings, or the search mark going. An overlay draws its own
    /// presses and keys without saying, so its touches always redraw.
    fn on_gesture(&mut self, g: Gesture, original: &mut EventCx) -> Action {
        let adapted = shell::theme(original.theme, self.screen);
        let mut local = EventCx {
            theme: if self.reference { &adapted } else { original.theme },
            screen: original.screen,
            now: original.now,
            toast: original.toast,
            forced: original.forced,
            needs_redraw: original.needs_redraw,
            swipe: original.swipe,
            battery: original.battery,
            dark: original.dark,
        };
        let cx = &mut local;
        if self.page.owns_save_recovery() {
            self.stale = true;
            self.picker = None;
            cx.redraw();
            return self.page.overlay_gesture(&g, cx);
        }
        if let Some(picker) = &mut self.picker {
            let id = picker.id;
            if let Some(result) = picker.gesture(&g) {
                self.picker = None;
                self.mark = Some(id);
                self.reveal_focus = true;
                self.stale = true;
                cx.redraw();
                if let Some(i) = result {
                    return self.page.on_row(id, RowEvent::Choose(i), cx);
                }
            }
            cx.redraw();
            return Action::None;
        }
        let marked = self.mark.take().is_some();
        if self.page.has_overlay() {
            self.stale = true;
            cx.redraw();
            return self.page.overlay_gesture(&g, cx);
        }
        if let Gesture::Down(p) = g {
            self.control_touch = self.placed.iter().any(|(id, placed)| {
                placed.control.contains(p)
                    && (matches!(self.widgets.get(id), Some(Widget::Switch(_) | Widget::Choice(_)))
                        || (matches!(self.page.id(), super::PageId::Highlights | super::PageId::Display)
                            && !self.widgets.contains_key(id)))
            });
            if self.control_touch {
                self.pages.cancel_gesture();
            }
        }
        let control_touch = self.control_touch;
        if g.ends_touch() {
            self.control_touch = false;
        }
        if self.reference
            && !control_touch
            && self.pages.gesture(&g, self.screen, self.store.settings().pagination_swipe, cx)
        {
            for widget in self.widgets.values_mut() {
                match widget {
                    Widget::Choice(s) => {
                        s.on_gesture(&Gesture::Cancel(g.pos()));
                    }
                    Widget::Switch(s) => {
                        s.on_gesture(&Gesture::Cancel(g.pos()));
                    }
                    Widget::Button(s) => {
                        s.on_gesture(&Gesture::Cancel(g.pos()));
                    }
                    Widget::Link(s) => {
                        s.on_gesture(&Gesture::Cancel(g.pos()));
                    }
                }
            }
            self.stale = true;
            cx.redraw();
            return Action::None;
        }
        let before = self.pressed();
        let (action, reached) = self.route(&g, cx);
        let after = self.pressed();
        // A custom row's press may start work its rows show (Sync now).
        let page_changed = reached
            || after.2 != before.2
            || self.page.has_overlay()
            || self.store.settings_saves() != self.settings_seen;
        self.stale |= page_changed;
        if page_changed || marked || after != before || !matches!(action, Action::None) {
            cx.redraw();
        }
        action
    }

    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if self.page.owns_save_recovery() {
            self.picker = None;
            return self.page.on_text_input(input, cx);
        }
        if self.picker.is_some() {
            if *input == TextInput::Dismiss {
                self.picker = None;
                cx.redraw();
            }
            return true;
        }
        if self.reference && self.pages.active() {
            self.mark = None;
            self.return_focus = None;
            self.pages.text(input, cx);
            self.stale = true;
            return true;
        }
        let used = self.page.on_text_input(input, cx);
        self.stale |= used;
        used
    }

    /// Settings saved elsewhere (the Top Drawer, Wi-Fi transfer) show at once.
    fn on_background(&mut self, cx: &mut EventCx) {
        let rows = if !self.covered
            && self.visible_page == Some(self.pages.collection.displayed)
            && self.picker.is_none()
            && !self.page.has_overlay()
        {
            self.placed.iter().map(|(id, _)| *id).collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        self.page.on_background_visible(cx, &rows);
        self.stale = true;
        if self.store.settings_saves() != self.settings_seen {
            cx.redraw();
        }
    }

    fn deadline(&self) -> Option<Instant> {
        [self.page.deadline(), self.pages.deadline()].into_iter().flatten().min()
    }

    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        self.stale = true;
        if self.pages.tick(cx.now) {
            cx.redraw();
        }
        self.page.on_tick(cx)
    }

    fn on_sleep(&mut self) {
        self.stale = true;
        self.page.on_sleep();
    }

    fn check_quit(&self) -> anyhow::Result<()> {
        self.page.check_quit()
    }

    fn on_quit(&mut self) -> anyhow::Result<()> {
        self.check_quit()?;
        self.on_sleep();
        Ok(())
    }

    fn after_present(&mut self) {
        self.page.after_present();
    }

    fn on_wake(&mut self, now: Instant) {
        self.page.on_wake(now);
    }

    fn set_covered(&mut self, covered: bool) {
        self.covered = covered;
        self.page.set_covered(covered);
    }

    fn has_pending_work(&self) -> bool {
        self.page.has_pending_work()
    }

    fn run_pending_work(&mut self, cx: &mut EventCx) -> Action {
        self.stale = true;
        self.page.run_pending_work(cx)
    }

    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        let rows=self.page.sections().into_iter().flat_map(|s|s.rows).filter_map(|r|self.placed.iter().find(|(id,_)|*id==r.id).map(|(_,p)|serde_json::json!({"id":r.id,"label":r.label,"value":r.current(),"enabled":r.enabled,"note":r.note,"rect":shell::rect_json(p.control),"row":shell::rect_json(p.rect)}))).collect::<Vec<_>>();
        serde_json::json!({"screen":"settings-page","id":self.page.id().slug(),"page":self.pages.collection.displayed,"pages":self.pages.collection.bounds.available(),"rows":rows,"focus":self.mark,"picker":self.picker.as_ref().map(|p|p.capture()),"overlay":self.page.capture_state(),"pagination":self.pages.capture()})
    }

    fn busy(&self) -> bool {
        self.page.busy()
    }

    fn exit_refused(&mut self) {
        self.stale = true;
        self.page.exit_refused();
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::ui::fit::text_h;

    pub(in crate::screens::settings) fn draw(s: &mut dyn Screen, t: &Theme, screen: Rect) -> crate::gfx::Canvas {
        use crate::gfx::{Canvas, IconRenderer};
        let (mut canvas, mut text, mut icons) =
            (Canvas::new(screen.w as u32, screen.h as u32), TextRenderer::new(), IconRenderer::default());
        s.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, t, &mut vec![]));
        canvas
    }

    #[test]
    fn server_action_clears_recovery_rows_and_pager_on_every_landscape_page() {
        use super::super::progress_sync::SyncServerPage;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        store
            .update_settings(|s| {
                s.progress_sync.address = "http://sync.example.lan".into();
                s.progress_sync.username = "test-user".into();
                s.progress_sync.key = crate::sync::password_key("synthetic-password");
            })
            .unwrap();
        let screen = Rect::new(0, 0, 800, 600);
        let t = Theme::for_dpi(167);
        let adapted = shell::theme(&t, screen);
        let mut page = SettingsPage::new(&t, screen, store.clone(), SyncServerPage::new(screen, env(&store)));
        draw(&mut page, &t, screen);
        let count = page.pages.collection.bounds.available();
        assert!(count > 1);
        let save = page.control("save_profile");
        assert!(save.bottom() <= page.content.bottom() - adapted.px(44.));
        for n in 1..=count {
            page.restore_page(n);
            draw(&mut page, &t, screen);
            let (&(id, action), fields) = page.placed.split_last().unwrap();
            assert_eq!(id, "save_profile");
            assert_eq!(action.control, save);
            assert!(!fields.is_empty() && fields.iter().all(|(_, p)| p.rect.bottom() <= save.y));
        }
    }

    #[test]
    fn b3_short_groups_keep_intrinsic_rows_and_the_pager_at_the_bottom() {
        fn check<P: Page>(mut page: SettingsPage<P>, t: &Theme, screen: Rect) {
            draw(&mut page, t, screen);
            let count = page.pages.collection.bounds.available();
            let reference = shell::theme(t, screen);
            for n in 1..=count {
                page.restore_page(n);
                draw(&mut page, t, screen);
                let laid = page.laid.as_ref().unwrap();
                let rows: Vec<_> = laid.sections.iter().flat_map(|s| &s.rows).collect();
                for &i in &laid.visible {
                    let placed = laid.layout.rows[i];
                    if matches!(rows[i].kind, Kind::Switch { .. } | Kind::Picker { .. } | Kind::Link { .. }) {
                        assert!((reference.px(44.)..=reference.px(56.)).contains(&placed.control.h));
                    }
                    assert!(
                        placed.rect.bottom() <= page.content.bottom() - if count > 1 { reference.px(44.) } else { 0 }
                    );
                }
                for pair in laid.visible.windows(2) {
                    let gap = laid.layout.rows[pair[1]].rect.y - laid.layout.rows[pair[0]].rect.bottom();
                    assert!((0..=reference.px(40.)).contains(&gap), "bounded group/heading gap: {gap}");
                }
                if count > 1 {
                    assert_eq!(page.pages.list.bottom() + reference.px(44.), screen.bottom());
                }
            }
        }
        for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::at(dir.path().join("state"));
            let t = Theme::for_dpi(300);
            check(
                SettingsPage::new(&t, screen, store.clone(), super::super::reading::ReadingPage::new(env(&store))),
                &t,
                screen,
            );
            check(
                SettingsPage::new(
                    &t,
                    screen,
                    store.clone(),
                    super::super::display_index::DisplayIndex::new(env(&store)),
                ),
                &t,
                screen,
            );
        }
    }

    #[test]
    fn default_page_quit_preflight_keeps_the_existing_sleep_lifecycle() {
        struct Ordinary(std::rc::Rc<std::cell::Cell<usize>>);
        impl Page for Ordinary {
            fn id(&self) -> PageId {
                PageId::Reading
            }
            fn sections(&self) -> Vec<Section> {
                vec![]
            }
            fn on_row(&mut self, _: RowId, _: RowEvent, _: &mut EventCx) -> Action {
                Action::None
            }
            fn on_sleep(&mut self) {
                self.0.set(self.0.get() + 1);
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let sleeps = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut screen =
            SettingsPage::new(&Theme::for_dpi(167), Rect::new(0, 0, 600, 800), store, Ordinary(sleeps.clone()));
        assert!(screen.check_quit().is_ok());
        assert_eq!(sleeps.get(), 0);
        assert!(screen.on_quit().is_ok());
        assert_eq!(sleeps.get(), 1);
    }

    #[test]
    fn service_navigation_has_one_label_and_a_complete_full_row_target() {
        struct Connections;
        impl Page for Connections {
            fn id(&self) -> PageId {
                PageId::Wifi
            }
            fn sections(&self) -> Vec<Section> {
                vec![Section::labelled(
                    "Radios & services",
                    vec![Row::link("transfer", "File transfer").service_icon(crate::gfx::Icon::Transfer)],
                )]
            }
            fn on_row(&mut self, _: RowId, _: RowEvent, _: &mut EventCx) -> Action {
                Action::None
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        for screen in [Rect::new(0, 0, 1080, 1440), Rect::new(0, 0, 1440, 1080)] {
            let t = Theme::for_dpi(300);
            let mut page = SettingsPage::new(&t, screen, store.clone(), Connections);
            draw(&mut page, &t, screen);
            let (_, placed) = page.placed.iter().find(|(id, _)| *id == "transfer").unwrap();
            assert_eq!(placed.control, placed.rect);
            assert_eq!(placed.control.h, 132);
            let Widget::Link(link) = page.widgets.get("transfer").unwrap() else {
                panic!("navigation is not a toggle")
            };
            assert!(link.rows[0].label.is_empty(), "icon-row renderer is the only visible label owner");
            let (control, label) = (placed.control, placed.label);
            with_cx(&t, screen, &mut false, |cx| {
                page.on_gesture(Gesture::Down(control.center()), cx);
            });
            let pressed = draw(&mut page, &t, screen);
            let light_pixels = |area: Rect| {
                (area.y..area.bottom())
                    .flat_map(|y| (area.x..area.right()).map(move |x| (y * screen.w + x) as usize))
                    .filter(|index| pressed.gray_data()[*index] > 240)
                    .count()
            };
            assert!(light_pixels(label) > 20, "one readable light label survives the pressed background");
            assert!(light_pixels(Rect::new(control.x, control.y, 54, 132)) > 5, "pressed service icon remains visible");
            with_cx(&t, screen, &mut false, |cx| {
                page.on_gesture(Gesture::Cancel(control.center()), cx);
            });
            let released = draw(&mut page, &t, screen);
            assert_eq!(
                released.gray_data()[((control.y + 3) * screen.w + control.x + 3) as usize],
                crate::ui::theme::PAPER
            );
        }
    }

    /// Runs `f` with an event context; the toast it left.
    pub(in crate::screens::settings) fn with_cx(
        t: &Theme,
        screen: Rect,
        needs_redraw: &mut bool,
        f: impl FnOnce(&mut EventCx),
    ) -> Option<String> {
        let mut toast = None;
        let mut cx = EventCx {
            theme: t,
            screen,
            now: Instant::now(),
            toast: &mut toast,
            forced: &mut vec![],
            needs_redraw,
            swipe: &mut None,
            battery: None,
            dark: false,
        };
        f(&mut cx);
        toast.map(|t| t.text)
    }

    /// The top bar's back arrow.
    pub(in crate::screens::settings) fn back(t: &Theme) -> Rect {
        Rect::new(t.margin + t.target / 2 - t.mm(2.0), t.top_bar / 2, 1, 1)
    }

    pub(in crate::screens::settings) fn env(store: &Store) -> super::super::Env {
        let waker = crate::platform::Waker::new(|| {});
        let net = std::sync::Arc::new(crate::screens::top_drawer::DrawerWorker::new(
            std::sync::Arc::new(crate::screens::top_drawer::DeviceNet),
            store.wifi(),
            waker.clone(),
        ));
        super::super::Env { store: store.clone(), waker, net, open_book: None }
    }

    /// Hands `s` the workers' news until it's no longer busy, as the main
    /// loop would; the last toast.
    pub(in crate::screens::settings) fn settle(s: &mut dyn Screen, t: &Theme, screen: Rect) -> Option<String> {
        let mut toast = None;
        for _ in 0..1000 {
            let mut cx = EventCx {
                theme: t,
                screen,
                now: Instant::now(),
                toast: &mut toast,
                forced: &mut vec![],
                needs_redraw: &mut false,
                swipe: &mut None,
                battery: None,
                dark: false,
            };
            s.on_background(&mut cx);
            if !s.busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        toast.map(|t| t.text)
    }

    /// A tap in the middle of `rect`: what it did, and its toast.
    pub(in crate::screens::settings) fn tap(
        s: &mut dyn Screen,
        t: &Theme,
        screen: Rect,
        rect: Rect,
    ) -> (Action, Option<String>) {
        let mut toast = None;
        let mut cx = EventCx {
            theme: t,
            screen,
            now: Instant::now(),
            toast: &mut toast,
            forced: &mut vec![],
            needs_redraw: &mut false,
            swipe: &mut None,
            battery: None,
            dark: false,
        };
        s.on_gesture(Gesture::Down(rect.center()), &mut cx);
        let action = s.on_gesture(Gesture::Tap(rect.center()), &mut cx);
        (action, toast.map(|t| t.text))
    }

    /// A touch: whether it asked for a redraw.
    fn redraws(s: &mut dyn Screen, t: &Theme, screen: Rect, g: Gesture) -> bool {
        let mut redraw = false;
        with_cx(t, screen, &mut redraw, |cx| {
            s.on_gesture(g, cx);
        });
        redraw
    }

    #[test]
    fn adopted_controls_keep_touch_ownership_and_picker_outside_dismissal() {
        use super::super::reading::ReadingPage;
        use crate::geom::Point;
        use crate::ui::gesture::Direction;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1648, 1236);
        let mut page = SettingsPage::new(&t, screen, store.clone(), ReadingPage::new(env(&store)));
        draw(&mut page, &t, screen);
        assert!(page.pages.collection.bounds.available() > 1);
        let from = page.control("koreader").center();
        let to = Point::new(from.x, from.y - 200);
        let mut redraw = false;
        with_cx(&t, screen, &mut redraw, |cx| {
            page.on_gesture(Gesture::Down(from), cx);
            page.on_gesture(Gesture::Swipe { dir: Direction::Up, from, to }, cx);
        });
        assert_eq!(page.pages.collection.displayed, 1, "toggle owns the complete touch");
        assert!(store.settings().koreader_progress);
        let label = Rect::new(page.control("koreader").x, page.control("koreader").y, 1, page.control("koreader").h);
        tap(&mut page, &t, screen, label);
        assert!(!store.settings().koreader_progress, "the label is part of the toggle target");
        let picker_row = page.control("page_numbers");
        tap(&mut page, &t, screen, picker_row);
        assert!(page.picker.is_some());
        draw(&mut page, &t, screen);
        let outside = Point::new(10, 100);
        with_cx(&t, screen, &mut redraw, |cx| {
            page.on_gesture(Gesture::Down(outside), cx);
        });
        draw(&mut page, &t, screen);
        with_cx(&t, screen, &mut redraw, |cx| {
            page.on_gesture(Gesture::Tap(outside), cx);
        });
        assert!(page.picker.is_none(), "redraw must preserve the shared Sheet outside latch");
        assert_eq!(page.mark, Some("page_numbers"));
    }

    #[test]
    fn batch2_picker_selection_redraws_immediately_and_outside_contact_is_exclusive() {
        use super::super::reading::ReadingPage;
        for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::at(dir.path().join("data"));
            let t = Theme::for_dpi(300);
            let mut page = SettingsPage::new(&t, screen, store.clone(), ReadingPage::new(env(&store)));
            draw(&mut page, &t, screen);
            let row = page.control("page_numbers");
            tap(&mut page, &t, screen, row);
            draw(&mut page, &t, screen);
            let point = page.picker.as_ref().unwrap().option_rect(1).center();
            redraws(&mut page, &t, screen, Gesture::Down(point));
            assert!(redraws(&mut page, &t, screen, Gesture::Tap(point)), "closing requires its own redraw");
            assert!(page.picker.is_none());
            assert_eq!(store.settings().page_numbers(), crate::page_layout::PageNumbers::Book);
            draw(&mut page, &t, screen);
            let toggle = match &page.widgets["koreader"] {
                Widget::Switch(toggle) => toggle.hit_rect(),
                _ => unreachable!(),
            };
            let value = store.settings().koreader_progress;
            tap(&mut page, &t, screen, row);
            draw(&mut page, &t, screen);
            // In landscape the toggle lies outside the right docked panel.
            let outside = if screen.w > screen.h {
                crate::geom::Point::new(toggle.x + 5, toggle.center().y)
            } else {
                crate::geom::Point::new(10, 50)
            };
            redraws(&mut page, &t, screen, Gesture::Down(outside));
            draw(&mut page, &t, screen);
            redraws(&mut page, &t, screen, Gesture::Tap(outside));
            assert!(page.picker.is_none(), "outside dismissal must survive an intervening redraw");
            assert_eq!(store.settings().koreader_progress, value, "dismissal cannot tap through");
            draw(&mut page, &t, screen);
            tap(&mut page, &t, screen, toggle);
            assert_eq!(store.settings().koreader_progress, !value, "the next independent touch works");
            draw(&mut page, &t, screen);
            // Open a different setting, advancing the existing page owner if needed.
            if !page.placed.iter().any(|(id, _)| *id == "shaping") {
                page.pages.key(crate::platform::KeyAction::PageNext);
                page.stale = true;
                draw(&mut page, &t, screen);
            }
            let shaping = page.control("shaping");
            tap(&mut page, &t, screen, shaping);
            assert_eq!(page.picker.as_ref().map(|p| p.id), Some("shaping"));
            let mut redraw = false;
            with_cx(&t, screen, &mut redraw, |cx| {
                cx.now += std::time::Duration::from_secs(2);
                page.on_tick(cx);
            });
            assert_eq!(page.picker.as_ref().map(|p| p.id), Some("shaping"), "no stale dismissal of a newer setting");
        }
    }

    /// A press and its release redraw, and so does the search mark going;
    /// touches that change nothing don't.
    #[test]
    fn scoped_settings_preserve_fast_feedback_and_skip_idle_frames() {
        use super::super::{list::SettingsList, reading::ReadingPage};
        use crate::gfx::{Canvas, IconRenderer};
        use crate::platform::RefreshMode;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let t = Theme::for_dpi(300);
        for (w, h) in [(1236, 1648), (1648, 1236)] {
            let screen = Rect::new(0, 0, w, h);
            let mut root = SettingsList::new(&t, screen, env(&store));
            let blank = crate::geom::Point::new(1, h - 1);
            assert!(!redraws(&mut root, &t, screen, Gesture::Down(blank)));
            assert!(!redraws(&mut root, &t, screen, Gesture::Tap(blank)));
            let row = root.row_rect(0).center();
            assert!(redraws(&mut root, &t, screen, Gesture::Down(row)));
            assert!(redraws(&mut root, &t, screen, Gesture::Cancel(row)));
            assert!(!redraws(&mut root, &t, screen, Gesture::Move(row)));

            let mut page = SettingsPage::new(&t, screen, store.clone(), ReadingPage::new(env(&store)));
            let mut canvas = Canvas::new(w as u32, h as u32);
            let mut text = TextRenderer::new();
            let mut icons = IconRenderer::default();
            let mut hints = vec![];
            page.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
            let target = page.control("tap_zones").center();
            for (event, fast) in [(Gesture::Down(target), true), (Gesture::Cancel(target), false)] {
                assert!(redraws(&mut page, &t, screen, event));
                hints.clear();
                page.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
                assert_eq!(hints.iter().any(|u| u.mode == RefreshMode::Fast && u.rect.contains(target)), fast);
            }
        }
    }

    #[test]
    fn only_touches_that_change_something_redraw() {
        use super::super::{help::HelpPage, library::LibraryPage};
        use crate::geom::Point;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        let mut help = SettingsPage::new(&t, screen, store.clone(), HelpPage::new(env(&store)));
        help.mark = Some("report");
        let marked = draw(&mut help, &t, screen);
        let blank = Point::new(screen.w / 2, screen.bottom() - t.mm(10.0));
        assert!(redraws(&mut help, &t, screen, Gesture::Down(blank)), "the mark goes");
        let plain = draw(&mut help, &t, screen);
        assert_ne!(marked.gray_data(), plain.gray_data());
        assert!(!redraws(&mut help, &t, screen, Gesture::Tap(blank)));

        // A button: pressed, the press lost on moving, and nothing more.
        let setup = help.control("setup").center();
        assert!(redraws(&mut help, &t, screen, Gesture::Down(setup)));
        assert_ne!(draw(&mut help, &t, screen).gray_data(), plain.gray_data(), "drawn pressed");
        assert!(redraws(&mut help, &t, screen, Gesture::Move(setup)));
        assert_eq!(draw(&mut help, &t, screen).gray_data(), plain.gray_data(), "drawn released");
        assert!(!redraws(&mut help, &t, screen, Gesture::Move(setup)));
        assert!(!redraws(&mut help, &t, screen, Gesture::Cancel(setup)));

        // A link row: pressed, then lifted elsewhere.
        let mut library = SettingsPage::new(&t, screen, store.clone(), LibraryPage::new(env(&store)));
        let plain = draw(&mut library, &t, screen);
        let folders = library.control("folders").center();
        assert!(redraws(&mut library, &t, screen, Gesture::Down(folders)));
        assert_ne!(draw(&mut library, &t, screen).gray_data(), plain.gray_data(), "drawn pressed");
        assert!(redraws(&mut library, &t, screen, Gesture::Cancel(folders)));
        assert_eq!(draw(&mut library, &t, screen).gray_data(), plain.gray_data(), "drawn released");
    }

    /// The rows kept between draws are built again for a save made
    /// elsewhere, and a page rebuilt after a turn lays itself out anew.
    #[test]
    fn rows_are_built_again_after_a_save_and_a_turn() {
        use super::super::advanced::AdvancedPage;
        use super::super::{PageId, rebuild};
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, tall, wide) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696), Rect::new(0, 0, 1696, 1272));
        let mut page = SettingsPage::new(&t, tall, store.clone(), AdvancedPage::new(store.clone()));
        let confirm = |page: &SettingsPage<AdvancedPage>| match page.widgets.get("confirm_exit") {
            Some(Widget::Switch(toggle)) => toggle.on,
            _ => panic!("a switch"),
        };
        draw(&mut page, &t, tall);
        assert!(!confirm(&page) && !page.placed.iter().any(|(id, _)| *id == "developer"));
        store.update_settings(|s| (s.confirm_exit, s.developer) = (true, true)).unwrap();
        draw(&mut page, &t, tall);
        assert!(confirm(&page) && page.placed.iter().any(|(id, _)| *id == "developer"));

        // Turned, the page comes back laid out sideways: a tap where the
        // switch is now reaches it.
        let mut state = RelayoutState::default();
        page.relayout_state(&mut state);
        assert_eq!(state.settings, [SettingsScreen::Page(PageId::Advanced)]);
        let mut turned = rebuild(&state.settings, &t, wide, &env(&store)).pop().unwrap();
        draw(turned.as_mut(), &t, wide);
        let mut sideways = SettingsPage::new(&t, wide, store.clone(), AdvancedPage::new(store.clone()));
        draw(&mut sideways, &t, wide);
        let switch = sideways.control("confirm_exit");
        assert_ne!(switch, page.control("confirm_exit"));
        tap(turned.as_mut(), &t, wide, switch);
        assert!(!store.settings().confirm_exit);
    }

    impl<P: Page> SettingsPage<P> {
        /// Where row `id`'s control was last drawn: its segments, switch,
        /// button or custom area.
        pub(in crate::screens::settings) fn control(&self, id: RowId) -> Rect {
            match self.widgets.get(id) {
                Some(Widget::Choice(s)) => s.rect(),
                Some(Widget::Switch(toggle)) => toggle.rect(),
                Some(Widget::Button(button)) => button.rect(),
                Some(Widget::Link(link)) => link.row_rect(0),
                None => self.placed.iter().find(|(row, _)| *row == id).map(|(_, p)| p.control).unwrap(),
            }
        }

        /// The rows shown now, by id.
        pub(in crate::screens::settings) fn row_ids(&self) -> Vec<RowId> {
            self.page.sections().iter().flat_map(|s| s.rows.iter().map(|r| r.id)).collect()
        }

        /// What doesn't fit, one line per broken rule: every row inside
        /// the content area and clear of the others, touch areas inside the
        /// margins and apart, and every note with room for its text.
        pub(in crate::screens::settings) fn fit_errors(&self, t: &Theme, screen: Rect) -> Vec<String> {
            let mut text = TextRenderer::new();
            if self.reference {
                let t = shell::theme(t, screen);
                let sections = self.page.sections();
                let pages = self.reference_pages(&t, &mut text, &sections);
                let paged = pages.len() > 1;
                let mut errors = vec![];
                for (visible, layout) in pages {
                    let bottom = self.content.bottom() - if paged { t.px(44.) } else { 0 };
                    for i in visible {
                        let r = layout.rows[i].rect;
                        if !self.content.contains_rect(&r) || r.bottom() > bottom {
                            errors.push(format!(
                                "{} at {}x{}: row {i} exceeds complete-row content {r:?}",
                                self.page.id().title(),
                                screen.w,
                                screen.h
                            ));
                        }
                    }
                }
                return errors;
            }
            let sections = self.page.sections();
            let layout = self.legacy_layout(t, &mut text, &sections);
            let name = self.page.id().title();
            let mut errors = Vec::new();
            let mut fail = |what: String| errors.push(format!("{name} at {}x{}: {what}", screen.w, screen.h));
            let margins = screen.inset(t.margin);
            let mut targets: Vec<Rect> = Vec::new();
            let rows: Vec<_> = sections.iter().flat_map(|s| &s.rows).zip(&layout.rows).collect();
            for (i, &(row, placed)) in rows.iter().enumerate() {
                if !self.content.contains_rect(&placed.rect) {
                    fail(format!("{} {:?} leaves the content area {:?}", row.id, placed.rect, self.content));
                }
                if let Some((other, _)) = rows[i + 1..].iter().find(|(_, p)| p.rect.intersect(&placed.rect).is_some()) {
                    fail(format!("{} and {} overlap", row.id, other.id));
                }
                let target = match row.kind {
                    Kind::Switch { .. } => {
                        let mut toggle = Toggle::new(false);
                        if self.page.id().reference() {
                            toggle.place_with_hit(placed.control.right(), placed.control.center().y, t, placed.control);
                        } else {
                            toggle.place(placed.control.right(), placed.control.center().y, t);
                        }
                        Some(toggle.rect().at_least(t.target, t.target))
                    }
                    Kind::Note => None,
                    _ => Some(placed.control),
                };
                if let Some(target) = target {
                    if !margins.contains_rect(&Rect { y: margins.y, h: 1, ..target }) {
                        fail(format!("{} {target:?} leaves the margins", row.id));
                    }
                    if let Some(other) = targets.iter().find(|o| o.intersect(&target).is_some()) {
                        fail(format!("{} {target:?} overlaps {other:?}", row.id));
                    }
                    targets.push(target);
                }
                if let Kind::Choice { options, proportional, .. } = &row.kind {
                    let mut s = Segmented::new(options.iter().map(segment).collect(), 0);
                    if *proportional {
                        s = s.proportional();
                    }
                    s.place(placed.control);
                    for (option, seg) in options.iter().zip(s.segments()) {
                        if !Segmented::label_fits(t, &mut text, option.name, seg) {
                            fail(format!("{}'s option {:?} doesn't fit {}x{} px", row.id, option.name, seg.w, seg.h));
                        }
                    }
                }
                if let Some(note) = &row.note {
                    let needed = text_h(&mut text, note, t.small, placed.note.w);
                    if needed > placed.note.h {
                        fail(format!("{}'s note needs {needed} px, it has {}", row.id, placed.note.h));
                    }
                }
            }
            errors
        }
    }
}

#[cfg(test)]
mod recovery_priority_tests {
    use super::tests::{draw, tap, with_cx};
    use super::*;
    struct LateFailure {
        failed: bool,
        touched: usize,
    }
    impl Page for LateFailure {
        fn id(&self) -> super::super::PageId {
            super::super::PageId::Translate
        }
        fn sections(&self) -> Vec<super::super::model::Section> {
            vec![super::super::model::Section::new(vec![super::super::model::Row::picker(
                "provider",
                "Provider",
                vec!["Google", "DeepL"],
                Some(0),
            )])]
        }
        fn on_row(&mut self, _: RowId, _: RowEvent, _: &mut EventCx) -> Action {
            self.touched += 1;
            Action::None
        }
        fn owns_save_recovery(&self) -> bool {
            self.failed
        }
        fn has_overlay(&self) -> bool {
            self.failed
        }
        fn overlay_gesture(&mut self, _: &Gesture, _: &mut EventCx) -> Action {
            Action::None
        }
    }
    #[test]
    fn late_recovery_owns_hosted_settings_before_picker_and_pagination() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1236, 1648);
        let mut page = SettingsPage::new(&t, screen, store, LateFailure { failed: false, touched: 0 });
        draw(&mut page, &t, screen);
        let picker = page.control("provider");
        tap(&mut page, &t, screen, picker);
        assert!(page.picker.is_some());
        page.page.failed = true;
        with_cx(&t, screen, &mut false, |cx| {
            page.on_gesture(Gesture::Down(picker.center()), cx);
            page.on_gesture(Gesture::Tap(picker.center()), cx);
        });
        assert!(page.picker.is_none());
        assert_eq!(page.page.touched, 0);
    }
}
