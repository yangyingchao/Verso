//! Settings → Reading and its Reading controls and Highlight defaults children.
//! Values retain the existing Settings/annotation owners. Tap diagrams mirror the
//! native gesture proportions; typography changes apply from the next book open.
use crate::annotations::{Color, Style};
use crate::document::TextShaping;
use crate::geom::Rect;
use crate::gfx::{Family, HAlign, Icon, TextRenderer, Weight};
use crate::platform::{KeyAction, TextInput};
use crate::screens::{Action, EventCx};
use crate::store::{Settings, Store, TapZones};
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{INK, PAPER, RULE, Theme, TypeRole};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::Sheet;
use crate::ui::widgets::sheet::PanelGesture;

use super::model::{Page, Row, RowEvent, RowId, Section};
use super::{Env, PageId, join, save};

const ZONE_NAMES: [&str; 3] = ["Standard", "Left-handed", "Halves"];
const PAGE_NUMBER_NAMES: [&str; 2] = ["Screen", "Book"];
const SHAPING_NAMES: [&str; 3] = ["Full", "Light", "FreeType"];
const STYLE_IDS: [RowId; 3] = ["highlight", "underline", "strikethrough"];

fn index<T: PartialEq>(all: &[T], value: &T) -> usize {
    all.iter().position(|v| v == value).unwrap_or(0)
}

pub(super) fn tap_zones_summary(s: &Settings) -> String {
    ZONE_NAMES[index(&TapZones::ALL, &s.tap_zones)].into()
}

pub(super) fn pages_summary(s: &Settings) -> String {
    PAGE_NUMBER_NAMES[index(&crate::page_layout::PageNumbers::ALL, &s.page_numbers())].into()
}

pub(super) fn summary(s: &Settings) -> String {
    join(&[Some(tap_zones_summary(s)), Some(s.highlight.style.name().into()), Some(pages_summary(s))])
}

pub(super) struct ReadingPage {
    env: Env,
}

impl ReadingPage {
    pub(super) fn new(env: Env) -> Self {
        Self { env }
    }
}

impl Page for ReadingPage {
    fn id(&self) -> PageId {
        PageId::Reading
    }

    fn sections(&self) -> Vec<Section> {
        let store = &self.env.store;
        let s = store.settings();
        vec![
            Section::new(
                vec![
                    Row::link("tap_zones", PageId::TapZones.title()).opens(PageId::TapZones),
                    Row::link("highlights", PageId::Highlights.title())
                        .value(highlights_summary(&s, colour_screen(store)))
                        .keywords(&["underline", "strikethrough", "highlight", "annotation"])
                        .opens(PageId::Highlights),
                    Row::switch("koreader", "Check KOReader progress", s.koreader_progress).keywords(&[
                        "newer position",
                        "opening book",
                        "local",
                    ]),
                    Row::picker(
                        "page_numbers",
                        "Page numbers",
                        PAGE_NUMBER_NAMES.to_vec(),
                        Some(index(&crate::page_layout::PageNumbers::ALL, &s.page_numbers())),
                    )
                    .note("Book uses supplied labels, falling back to screen pages. Jumps use screen pages (document pages for PDFs and comics).")
                    .keywords(&[
                        "publisher",
                        "book pages",
                        "screen",
                        "numbering",
                        "labels",
                        "fallback",
                    ]),
                ],
            ),
            Section::labelled(
                "Typography",
                vec![
                    Row::picker(
                        "shaping",
                        "Text shaping",
                        SHAPING_NAMES.to_vec(),
                        Some(index(&TextShaping::ALL, &s.text_shaping)),
                    )
                    .variants([
                        "Ligatures and full complex-script shaping.",
                        "Kerning without ligatures; complex scripts use Full automatically.",
                        "Simple shaping; spacing may be rougher.",
                    ])
                    .keywords(&["ligatures", "scripts", "harfbuzz", "freetype", "kerning"]),
                    Row::switch("hanging", "Hanging punctuation", s.hanging_punctuation).keywords(&[
                        "typography",
                        "margin",
                        "line ends",
                    ]),
                    Row::text("next_book", "These typography changes apply when you next open a book."),
                ],
            ),
        ]
    }

    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        match (id, event) {
            ("tap_zones", RowEvent::Tap) => return Action::Push(PageId::TapZones.open(cx.theme, cx.screen, &self.env)),
            ("highlights", RowEvent::Tap) => {
                return Action::Push(PageId::Highlights.open(cx.theme, cx.screen, &self.env));
            }
            ("koreader", RowEvent::Switch(on)) => {
                save(&self.env.store, cx, "KOReader progress", |s| s.koreader_progress = on);
            }
            ("page_numbers", RowEvent::Choose(i)) if i < crate::page_layout::PageNumbers::ALL.len() => {
                save(&self.env.store, cx, "page numbers", |s| {
                    s.page_numbers = Some(crate::page_layout::PageNumbers::ALL[i])
                });
            }
            ("shaping", RowEvent::Choose(i)) if i < TextShaping::ALL.len() => {
                save(&self.env.store, cx, "text shaping", |s| s.text_shaping = TextShaping::ALL[i]);
            }
            ("hanging", RowEvent::Switch(on)) => {
                save(&self.env.store, cx, "hanging punctuation", |s| s.hanging_punctuation = on);
            }
            _ => {}
        }
        Action::None
    }
}

/// Compatibility destination for existing direct native routes. The owning
/// control is also reused inline on Reading, without any exclusion controls.
pub(super) struct PagesPage {
    store: Store,
}
impl PagesPage {
    pub(super) fn new(store: Store) -> Self {
        Self { store }
    }
}
impl Page for PagesPage {
    fn id(&self) -> PageId {
        PageId::Pages
    }
    fn sections(&self) -> Vec<Section> {
        vec![Section::new(vec![Row::picker("page_numbers", "Page numbers", PAGE_NUMBER_NAMES.to_vec(),
            Some(index(&crate::page_layout::PageNumbers::ALL, &self.store.settings().page_numbers())))
            .note("Book uses supplied labels, falling back to screen pages. Jumps use screen pages (document pages for PDFs and comics).")])]
    }
    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        if let ("page_numbers", RowEvent::Choose(i)) = (id, event)
            && let Some(&mode) = crate::page_layout::PageNumbers::ALL.get(i)
        {
            save(&self.store, cx, "page numbers", |s| s.page_numbers = Some(mode));
        }
        Action::None
    }
}

/// Native percentages are used directly; the bookmark marker is schematic.
/// Setup reuses this diagram with optional native tap feedback.
pub(in crate::screens) fn diagram(cx: &mut DrawCx, rect: Rect, zones: TapZones, bookmark: bool) {
    let t = cx.theme;
    let previous = zones.back(rect, false);
    let next = if previous.x == rect.x { rect.split_left(previous.w).1 } else { rect.split_right(previous.w).1 };
    cx.fill(rect, PAPER);
    cx.fill(previous, crate::ui::theme::ROW);
    cx.fill(
        Rect::new(if previous.x == rect.x { previous.right() } else { previous.x }, rect.y, t.px(1.), rect.h),
        RULE,
    );
    let style = t.text(TypeRole::Body).size(t.px_f32(9.));
    cx.line("Prev", style, previous, HAlign::Center);
    cx.line("Next", style, next, HAlign::Center);
    for (region, words) in [(TapZones::drawer(rect), ["Top", "Drawer"]), (TapZones::menu(rect), ["Reading", "Menu"])] {
        cx.fill(region, RULE);
        cx.canvas.stroke_rounded_rect(region, 0., t.px_f32(1.), INK);
        if rect.w > rect.h {
            cx.line(&words.join(" "), style, region, HAlign::Center);
        } else {
            let (top, bottom) = region.split_top(region.h / 2);
            // Two unchanged 9px lines share the narrow portrait region.
            let center = region.center().y;
            cx.line(words[0], style, Rect { y: center - t.px(9.), h: t.px(9.), ..top }, HAlign::Center);
            cx.line(words[1], style, Rect { y: center, h: t.px(9.), ..bottom }, HAlign::Center);
        }
    }
    cx.canvas.stroke_rounded_rect(rect, t.px_f32(2.), t.px_f32(1.), INK);
    if bookmark {
        let size = rect.w * 12 / 100;
        let corner = Rect::new(rect.right() - size, rect.y, size, size);
        cx.fill(corner, PAPER);
        cx.canvas.stroke_rounded_rect(corner, 0., t.px_f32(1.), INK);
        cx.icon(Icon::Bookmark, corner, size * 4 / 5, INK);
    }
}

/// Picker-local presentation; the shared Sheet retains touch/dismissal ownership.
struct ZonesPicker {
    sheet: Sheet,
    rows: [Rect; 3],
    pressed: [Press; 3],
}
impl ZonesPicker {
    fn new(screen: Rect, t: &Theme) -> Self {
        let landscape = screen.w > screen.h;
        let sheet = Sheet::docked(t.px(227.), screen, ReferenceViewport::new(screen), true)
            .expect("approved Tap zones picker fits reference viewport");
        let rect = sheet.rect();
        let left = rect.x + t.px(16.);
        let right = rect.right() - t.px(16.);
        let top = rect.y + t.px(32.);
        let bottom = rect.bottom() - t.px(6.);
        let rows = std::array::from_fn(|i| {
            if landscape {
                let y = top + (bottom - top) * i as i32 / 3;
                let end = top + (bottom - top) * (i + 1) as i32 / 3;
                Rect::new(left, y, right - left, end - y)
            } else {
                let x = left + (right - left) * i as i32 / 3;
                let end = left + (right - left) * (i + 1) as i32 / 3;
                Rect::new(x, top, end - x, bottom - top)
            }
        });
        Self { sheet, rows, pressed: std::array::from_fn(|_| Press::default()) }
    }
    fn picture(row: Rect, landscape: bool, t: &Theme) -> Rect {
        if landscape {
            Rect::new(row.right() - t.px(12. + 112.), row.center().y - t.px(84.) / 2, t.px(112.), t.px(84.))
        } else {
            Rect::new(row.center().x - t.px(104.) / 2, row.y + t.px(8.), t.px(104.), t.px(104. * 4. / 3.))
        }
    }
}

pub(super) struct TapZonesPage {
    store: Store,
    screen: Rect,
    picker: Option<ZonesPicker>,
}
impl TapZonesPage {
    pub(super) fn new(screen: Rect, store: Store) -> Self {
        Self { store, screen, picker: None }
    }
}
impl Page for TapZonesPage {
    fn id(&self) -> PageId {
        PageId::TapZones
    }
    fn sections(&self) -> Vec<Section> {
        let s = self.store.settings();
        let mut rows = vec![
            Row::custom("zones_picture", ""),
            Row::link("zones", "Tap zones").value(tap_zones_summary(&s)).keywords(&[
                "touch",
                "turn pages",
                "standard",
                "left-handed",
                "halves",
            ]),
            Row::switch("corner", "Bookmark gesture", s.bookmark_corner)
                .keywords(&["top right corner tap", "bookmark"]),
        ];
        if self.store.has_page_buttons() {
            rows.push(
                Row::switch("swap", "Swap page buttons", s.swap_page_buttons)
                    .keywords(&["reverse", "hardware", "keys"]),
            );
            rows.push(Row::text("swap_note", "Each page button turns the other way."));
        }
        if self.store.has_page_animation() {
            let note = if s.dark_mode {
                "Experimental. Dark mode requires engaged driver night mode; software-flipped dark pages cannot animate. Rapid turns skip animation."
            } else {
                "Full-screen updates only. Rapid turns skip animation."
            };
            rows.push(Row::switch("page_animation", "Page turn animation", s.page_animation).note(note).keywords(&[
                "animation",
                "swipe",
                "page turn",
            ]));
        }
        vec![Section::new(rows)]
    }
    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        match (id, event) {
            ("zones", RowEvent::Tap) => {
                self.picker = Some(ZonesPicker::new(cx.screen, cx.theme));
            }
            ("zones", RowEvent::Choose(i)) if i < TapZones::ALL.len() => {
                save(&self.store, cx, "tap zones", |s| s.tap_zones = TapZones::ALL[i]);
            }
            ("corner", RowEvent::Switch(on)) => {
                save(&self.store, cx, "the bookmark gesture", |s| s.bookmark_corner = on);
            }
            ("swap", RowEvent::Switch(on)) if self.store.has_page_buttons() => {
                save(&self.store, cx, "the page buttons", |s| s.swap_page_buttons = on);
            }
            ("page_animation", RowEvent::Switch(on)) if self.store.has_page_animation() => {
                save(&self.store, cx, "page turn animation", |s| s.page_animation = on);
            }
            _ => {}
        }
        Action::None
    }
    fn custom_height(&self, _: RowId, _: i32, t: &Theme, _: &mut TextRenderer) -> i32 {
        t.px(if self.screen.w > self.screen.h { 140. } else { 192. })
    }
    fn draw_custom(&mut self, _: RowId, rect: Rect, cx: &mut DrawCx) {
        let t = cx.theme;
        let landscape = self.screen.w > self.screen.h;
        let (w, h) = if landscape { (144., 108.) } else { (120., 160.) };
        let picture = Rect::new(rect.x, rect.y + t.px(16.), t.px(w), t.px(h));
        let s = self.store.settings();
        diagram(cx, picture, s.tap_zones, s.bookmark_corner);
        let note = Rect::new(picture.right() + t.px(16.), rect.y, rect.right() - picture.right() - t.px(16.), rect.h);
        cx.paragraph(
            if s.bookmark_corner {
                "Tap top center for Top Drawer; bottom center for Reading Menu.\n\nSwipe to turn pages.\n\nTap the top-right corner to bookmark."
            } else {
                "Tap top center for Top Drawer; bottom center for Reading Menu.\n\nSwipe to turn pages.\n\nBookmark off: that corner turns pages."
            },
            t.text(TypeRole::Secondary).leading(1.5),
            note,
            HAlign::Left,
        );
    }
    fn has_overlay(&self) -> bool {
        self.picker.is_some()
    }
    fn draw_overlay(&mut self, cx: &mut DrawCx) {
        let Some(picker) = &self.picker else { return };
        let t = cx.theme;
        picker.sheet.draw(cx);
        let rect = picker.sheet.rect();
        cx.line(
            "Tap zones",
            t.text(TypeRole::Heading).family(Family::Serif).weight(Weight::SemiBold).size(t.px_f32(17.)),
            Rect::new(rect.x + t.px(16.), rect.y + t.px(6.), rect.w - t.px(32.), t.px(22.)),
            HAlign::Left,
        );
        let landscape = self.screen.w > self.screen.h;
        let settings = self.store.settings();
        for (i, &row) in picker.rows.iter().enumerate() {
            let selected = settings.tap_zones == TapZones::ALL[i];
            let picture = ZonesPicker::picture(row, landscape, t);
            let style = t.text(TypeRole::Body).size(t.px_f32(13.)).weight(if selected {
                Weight::SemiBold
            } else {
                Weight::Regular
            });
            let label = if landscape {
                Rect::new(row.x + t.px(12.), row.y, picture.x - row.x - t.px(28.), row.h)
            } else {
                Rect::new(row.x, picture.bottom() + t.px(10.), row.w, t.px(18.))
            };
            cx.line(ZONE_NAMES[i], style, label, if landscape { HAlign::Left } else { HAlign::Center });
            diagram(cx, picture, TapZones::ALL[i], settings.bookmark_corner);
            if landscape {
                if selected {
                    cx.fill(Rect::new(row.x, row.y + t.px(12.), t.px(3.), row.h - t.px(24.)), INK);
                }
                if i < 2 {
                    cx.hline(row.bottom(), row.x, row.right(), t.px(1.), RULE);
                }
            } else if selected {
                let width = cx.text.width(ZONE_NAMES[i], style).ceil() as i32;
                cx.fill(Rect::new(label.center().x - width / 2, label.bottom() + t.px(4.), width, t.px(2.)), INK);
            }
        }
        picker.sheet.draw_border(cx);
    }
    fn overlay_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Action {
        let Some(picker) = &mut self.picker else { return Action::None };
        match picker.sheet.route(g) {
            PanelGesture::Dismiss => {
                self.picker = None;
            }
            PanelGesture::Content => {
                for (i, (press, &row)) in picker.pressed.iter_mut().zip(&picker.rows).enumerate() {
                    if press.on_gesture(g, row) == Some(PressEvent::Tap) {
                        save(&self.store, cx, "tap zones", |s| s.tap_zones = TapZones::ALL[i]);
                        self.picker = None;
                        break;
                    }
                }
            }
            PanelGesture::Consumed => {}
        }
        cx.redraw();
        Action::None
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"tap_zones":self.picker.as_ref().map(|p| serde_json::json!({
            "panel":[p.sheet.rect().x,p.sheet.rect().y,p.sheet.rect().w,p.sheet.rect().h],
            "options":p.rows.iter().enumerate().map(|(i,r)| serde_json::json!({"label":ZONE_NAMES[i],"rect":[r.x,r.y,r.w,r.h]})).collect::<Vec<_>>()
        }))})
    }
    fn overlay_key(&mut self, _: KeyAction, _: &mut EventCx) {}
    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if self.picker.is_some() && matches!(input, TextInput::Dismiss) {
            self.picker = None;
            cx.redraw();
            return true;
        }
        false
    }
}

pub(super) fn colour_screen(store: &Store) -> bool {
    store.color_mode() == crate::gfx::ColorMode::Color32
}
pub(super) fn highlights_summary(s: &Settings, colour: bool) -> String {
    join(&[Some(s.highlight.style.name().into()), colour.then(|| s.highlight.color.name().into())])
}

pub(super) struct HighlightsPage {
    store: Store,
    pressed: [Press; 3],
}
impl HighlightsPage {
    pub(super) fn new(store: Store) -> Self {
        Self { store, pressed: std::array::from_fn(|_| Press::default()) }
    }
    fn choose(&self, i: usize, cx: &mut EventCx) {
        save(&self.store, cx, "the highlight style", |s| s.highlight.style = Style::ALL[i]);
        cx.redraw();
    }
}
impl Page for HighlightsPage {
    fn id(&self) -> PageId {
        PageId::Highlights
    }
    fn sections(&self) -> Vec<Section> {
        let mark = self.store.settings().highlight;
        let mut sections = vec![Section::labelled(
            "Style",
            Style::ALL
                .iter()
                .enumerate()
                .map(|(i, style)| {
                    Row::custom(STYLE_IDS[i], style.name()).keywords(&["highlight", "style", "annotation"])
                })
                .collect(),
        )];
        let mut rows = vec![];
        if colour_screen(&self.store) {
            rows.push(Row::picker(
                "color",
                "Color",
                Color::ALL.map(Color::name).to_vec(),
                Some(index(&Color::ALL, &mark.color)),
            ));
        }
        rows.push(Row::text("highlights_note", "Used for new highlights. Existing annotations stay unchanged."));
        sections.push(Section::new(rows));
        sections
    }
    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        match (id, event) {
            ("style", RowEvent::Choose(i)) if i < Style::ALL.len() => self.choose(i, cx),
            ("color", RowEvent::Choose(i)) if colour_screen(&self.store) && i < Color::ALL.len() => {
                save(&self.store, cx, "the highlight color", |s| s.highlight.color = Color::ALL[i]);
            }
            _ => {}
        }
        Action::None
    }
    fn custom_height(&self, _: RowId, _: i32, t: &Theme, _: &mut TextRenderer) -> i32 {
        t.px(44.)
    }
    fn draw_custom(&mut self, id: RowId, rect: Rect, cx: &mut DrawCx) {
        let Some(i) = STYLE_IDS.iter().position(|&row| row == id) else { return };
        let t = cx.theme;
        let style = t.text(TypeRole::Body).family(Family::Serif).weight(Weight::Regular).size(t.px_f32(17.));
        let w = cx.text.width(Style::ALL[i].name(), style).ceil() as i32;
        let preview = Rect::new(rect.x, rect.center().y - t.px(12.), w, t.px(24.));
        if i == 0 {
            cx.fill(preview, RULE);
        }
        cx.line(Style::ALL[i].name(), style, preview, HAlign::Left);
        if i > 0 {
            cx.hline(
                if i == 1 { preview.bottom() - t.px(3.) } else { preview.center().y },
                preview.x,
                preview.right(),
                t.px(1.),
                INK,
            );
        }
        if self.store.settings().highlight.style == Style::ALL[i] {
            cx.icon(Icon::Check, Rect::new(rect.right() - t.px(20.), rect.y, t.px(20.), rect.h), t.px(15.), INK);
        }
        cx.hline(rect.bottom(), rect.x, rect.right(), t.px(1.), RULE);
    }
    fn custom_gesture(&mut self, id: RowId, rect: Rect, g: &Gesture, cx: &mut EventCx) -> Action {
        if let Some(i) = STYLE_IDS.iter().position(|&row| row == id)
            && self.pressed[i].on_gesture(g, rect) == Some(PressEvent::Tap)
        {
            self.choose(i, cx);
        }
        Action::None
    }
    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        let selected = index(&Style::ALL, &self.store.settings().highlight.style);
        let next = match input {
            TextInput::Home => 0,
            TextInput::End => 2,
            TextInput::Right => (selected + 1) % 3,
            TextInput::Left => (selected + 2) % 3,
            _ => return false,
        };
        self.choose(next, cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::screen::tests::{env, with_cx};
    use super::*;

    #[test]
    fn controls_place_the_choice_below_its_diagram_and_own_capability_gated_animation() {
        use super::super::display::DisplayPage;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("state")).with_page_animation(true);
        let screen = Rect::new(0, 0, 1236, 1648);
        let t = Theme::for_dpi(300);
        let mut controls = TapZonesPage::new(screen, store.clone());
        let rows = controls.sections().remove(0).rows;
        let ids: Vec<_> = rows.iter().map(|r| r.id).collect();
        assert_eq!(&ids[..2], &["zones_picture", "zones"]);
        assert!(ids.contains(&"page_animation"));
        let refresh = DisplayPage::new(env(&store)).sections();
        let refresh_ids: Vec<_> = refresh.iter().flat_map(|s| &s.rows).map(|r| r.id).collect();
        assert_eq!(refresh_ids, ["flash"]);
        let before = store.settings();
        let mut redraw = false;
        with_cx(&t, screen, &mut redraw, |cx| {
            controls.on_row("page_animation", RowEvent::Switch(true), cx);
        });
        let mut expected = before;
        expected.page_animation = true;
        assert_eq!(serde_json::to_value(store.settings()).unwrap(), serde_json::to_value(expected).unwrap());
        let unsupported = store.with_page_animation(false);
        assert!(
            !TapZonesPage::new(screen, unsupported)
                .sections()
                .iter()
                .flat_map(|s| &s.rows)
                .any(|r| r.id == "page_animation")
        );
    }

    #[test]
    fn reading_controls_use_native_owners_and_preserve_hidden_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let t = Theme::for_dpi(300).with_reference(ReferenceViewport::new(Rect::new(0, 0, 1272, 1696)));
        let screen = Rect::new(0, 0, 1272, 1696);
        let mut page = ReadingPage::new(env(&store));
        let ids: Vec<_> = page.sections().into_iter().flat_map(|s| s.rows).map(|r| r.id).collect();
        assert!(!ids.contains(&"text") && !ids.contains(&"page_layout") && !ids.contains(&"swap"));
        let mut redraw = false;
        with_cx(&t, screen, &mut redraw, |cx| {
            page.on_row("page_numbers", RowEvent::Choose(1), cx);
            page.on_row("shaping", RowEvent::Choose(2), cx);
            page.on_row("hanging", RowEvent::Switch(false), cx);
        });
        let mut controls = TapZonesPage::new(screen, store.clone());
        assert!(!controls.sections()[0].rows.iter().any(|r| r.id == "swap" || r.id == "rtl_page_turns"));
        with_cx(&t, screen, &mut redraw, |cx| {
            controls.on_row("zones", RowEvent::Choose(1), cx);
            controls.on_row("corner", RowEvent::Switch(false), cx);
        });
        let s = Store::at(dir.path().join("data")).settings();
        assert_eq!(s.tap_zones, TapZones::Mirrored);
        assert!(!s.bookmark_corner && s.rtl_page_turns);
        assert_eq!(s.page_numbers(), crate::page_layout::PageNumbers::Book);
        assert_eq!(s.text_shaping, TextShaping::FreeType);
        assert!(!s.hanging_punctuation);
        let buttons = store.with_page_buttons(true);
        assert!(TapZonesPage::new(screen, buttons).sections()[0].rows.iter().any(|r| r.id == "swap"));
    }

    #[test]
    fn highlight_default_choice_retains_color_and_is_capability_gated() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        store.update_settings(|s| s.highlight.color = Color::Blue).unwrap();
        let screen = Rect::new(0, 0, 600, 800);
        let t = Theme::for_dpi(150);
        let mut page = HighlightsPage::new(store.clone());
        let mut redraw = false;
        with_cx(&t, screen, &mut redraw, |cx| {
            page.on_row("style", RowEvent::Choose(1), cx);
            page.on_row("color", RowEvent::Choose(0), cx);
        });
        assert_eq!(
            store.settings().highlight,
            crate::annotations::Mark { style: Style::Underline, color: Color::Blue }
        );
        assert!(!page.sections().iter().flat_map(|s| &s.rows).any(|r| r.id == "color"));
        let color = store.with_color(crate::gfx::ColorMode::Color32);
        assert!(HighlightsPage::new(color).sections().iter().flat_map(|s| &s.rows).any(|r| r.id == "color"));
    }
}
