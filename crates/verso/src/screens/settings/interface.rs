//! Settings → Display & interface: installed interface fonts and seven approved
//! keyboard choices. Hidden native keyboard values remain intact. Interface fonts
//! reuse registered discovery and shared Settings pagination, with Inter first.
//! A tap saves the name/file (Inter saves `None`) and emits `Action::UiFont`;
//! the app rebuilds the interface and returns to the owning category.
use crate::document::FontFace;
use crate::geom::Rect;
use crate::gfx::{HAlign, Weight};
use crate::platform::{KeyAction, TextInput};
use crate::screens::downloads::DownloadsScreen;
use crate::screens::text_sheet::{INTER, interface_fonts};
use crate::screens::{Action, EventCx, RelayoutState, Screen};
use crate::store::{Settings, Store, UiFont};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK2, PAPER, RULE, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{KeyboardLayout, List, ListEvent, fix_keyboard_layouts, list};
use std::time::Instant;

use super::model::{Page, Row, RowEvent, RowId, Section};
use super::{Env, PageId, SettingsScreen, join, pagination, save, shell};

/// The interface font's name, for its row and search.
pub(super) fn font_summary(s: &Settings) -> String {
    s.ui_font.as_ref().map_or(INTER, |f| f.name.as_str()).to_owned()
}

/// The Interface row's value: the font, and dark mode when it's on.
pub(super) fn summary(s: &Settings) -> String {
    join(&[Some(font_summary(s)), s.dark_mode.then(|| "dark mode".into())])
}

/// A link to `opens` that says so when the interface font's file couldn't
/// be loaded (link rows have no note, so the second line carries it).
pub(super) fn link(store: &Store, id: RowId, opens: PageId) -> Row {
    let s = store.settings();
    let row = Row::link(id, opens.title()).value(opens.summary(store)).opens(opens);
    match &s.ui_font {
        Some(font) if store.ui_font_failed() => row.sub(format!("{} not found, using Inter", font.name)),
        _ => row,
    }
}

pub(super) struct InterfacePage {
    env: Env,
}

impl InterfacePage {
    pub(super) fn new(env: Env) -> Self {
        Self { env }
    }
}

impl Page for InterfacePage {
    fn id(&self) -> PageId {
        PageId::Interface
    }

    fn sections(&self) -> Vec<Section> {
        let store = &self.env.store;
        vec![Section::new(vec![
            link(store, "ui_font", PageId::InterfaceFont),
            Row::link("dark_mode", PageId::DarkMode.title())
                .value(PageId::DarkMode.summary(store))
                .opens(PageId::DarkMode),
            Row::link("top_drawer", PageId::TopDrawer.title())
                .value(PageId::TopDrawer.summary(store))
                .opens(PageId::TopDrawer),
            Row::link("keyboard", PageId::KeyboardLayouts.title())
                .value(PageId::KeyboardLayouts.summary(store))
                .keywords(&["language", "typing", "russian", "danish"])
                .opens(PageId::KeyboardLayouts),
        ])]
    }

    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        let page = match (id, event) {
            ("ui_font", RowEvent::Tap) => PageId::InterfaceFont,
            ("dark_mode", RowEvent::Tap) => PageId::DarkMode,
            ("top_drawer", RowEvent::Tap) => PageId::TopDrawer,
            ("keyboard", RowEvent::Tap) => PageId::KeyboardLayouts,
            _ => return Action::None,
        };
        Action::Push(page.open(cx.theme, cx.screen, &self.env))
    }
}

/// The layouts' names, in the keyboard's order.
pub(super) fn keyboard_summary(s: &Settings) -> String {
    s.keyboard_layouts
        .iter()
        .map(|layout| LAYOUTS.iter().find(|(l, _)| l == layout).map_or(layout.name(), |(_, name)| *name))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Settings → Display → Interface → Keyboard layouts: a switch per layout. The last
/// one on can't be switched off.
pub(super) struct KeyboardLayoutsPage {
    store: Store,
}

impl KeyboardLayoutsPage {
    pub(super) fn new(store: Store) -> Self {
        Self { store }
    }
}

/// Product-visible layouts retain the frozen seven choices. Native legacy layouts
/// remain readable and usable; editing one of these never drops hidden layouts.
const LAYOUTS: [(KeyboardLayout, &str); 7] = [
    (KeyboardLayout::En, "English"),
    (KeyboardLayout::De, "German"),
    (KeyboardLayout::Da, "Danish"),
    (KeyboardLayout::No, "Norwegian"),
    (KeyboardLayout::Sv, "Swedish"),
    (KeyboardLayout::Ru, "Russian"),
    (KeyboardLayout::Uk, "Ukrainian"),
];

/// A layout's row.
fn layout_row(layout: KeyboardLayout) -> RowId {
    match layout {
        KeyboardLayout::En => "en",
        KeyboardLayout::De => "de",
        KeyboardLayout::Da => "da",
        KeyboardLayout::No => "no",
        KeyboardLayout::Sv => "sv",
        KeyboardLayout::Ru => "ru",
        KeyboardLayout::Uk => "uk",
        KeyboardLayout::Ar => "ar",
        KeyboardLayout::He => "he",
    }
}

impl Page for KeyboardLayoutsPage {
    fn id(&self) -> PageId {
        PageId::KeyboardLayouts
    }

    fn sections(&self) -> Vec<Section> {
        let on = self.store.settings().keyboard_layouts;
        let mut rows: Vec<_> = LAYOUTS
            .into_iter()
            .map(|(layout, name)| {
                let enabled = on.contains(&layout);
                Row::switch(layout_row(layout), name, enabled)
                    .enabled(!(enabled && on.len() == 1))
                    .keywords(&["keyboard", "layout", "language"])
            })
            .collect();
        if let Some(last) = rows.last_mut() {
            last.note = Some("Keep at least one layout on. With multiple layouts, use the globe key to switch.".into());
        }
        vec![Section::labelled("Enabled layouts", rows)]
    }

    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        let layout = LAYOUTS.into_iter().map(|(layout, _)| layout).find(|&l| layout_row(l) == id);
        if let (Some(layout), RowEvent::Switch(on)) = (layout, event) {
            save(&self.store, cx, "keyboard layouts", |s| {
                let others = s.keyboard_layouts.iter().copied().filter(|&l| l != layout);
                let chosen: Vec<_> = others.chain(on.then_some(layout)).collect();
                if !chosen.is_empty() {
                    s.keyboard_layouts = fix_keyboard_layouts(chosen);
                }
            });
        }
        Action::None
    }
}

/// Registered interface fonts use the same collection owner as Settings pages.
/// Loading/fallback never replace the stored intended font.
pub(super) struct InterfaceFontScreen {
    env: Env,
    screen: Rect,
    header: shell::Header,
    list: List,
    pages: pagination::Pages,
    fonts: Vec<FontFace>,
    fonts_pending: bool,
    more: bool,
    ranges: Vec<std::ops::Range<usize>>,
    restored: Option<usize>,
}

impl InterfaceFontScreen {
    #[cfg(test)]
    pub(super) fn new(t: &Theme, screen: Rect, env: Env) -> Self {
        Self::restore(t, screen, env, 1)
    }

    pub(super) fn restore(t: &Theme, screen: Rect, env: Env, page: usize) -> Self {
        let adapted = shell::theme(t, screen);
        let mut this = Self {
            env,
            screen,
            header: shell::Header::new(PageId::InterfaceFont.title(), false, screen, &adapted),
            list: List::new(vec![]),
            pages: pagination::Pages::new(0x7049),
            fonts: vec![],
            fonts_pending: false,
            more: false,
            ranges: vec![],
            restored: Some(page),
        };
        this.reload(t);
        this
    }

    fn recovery(&self) -> Option<String> {
        let settings = self.env.store.settings();
        settings.ui_font.filter(|_| self.env.store.ui_font_failed()).map(|font| {
            format!(
                "{} could not be loaded. Using Inter. Choose Inter or Get fonts. Saved file: {}",
                font.name,
                font.file.display()
            )
        })
    }

    fn reload(&mut self, t: &Theme) {
        let store = &self.env.store;
        self.pages.cancel_gesture();
        self.fonts = interface_fonts(&store.fonts(), &font_summary(&store.settings()));
        self.fonts_pending = store.fonts_pending();
        // The existing Downloads destination checks the signed native catalog and
        // owns availability, compatibility, confirmation and installation. An
        // empty cached offer list is not absence of that safe destination.
        self.more = true;
        self.place(t);
    }

    fn place(&mut self, base: &Theme) {
        let t = shell::theme(base, self.screen);
        let s = self.screen;
        // Keep recovery beside its owner and visible with the intended file.
        let recovery = if self.recovery().is_some() {
            t.px(88.)
        } else if self.fonts_pending && self.fonts.len() == 1 {
            t.px(44.)
        } else {
            0
        };
        let top = s.y + t.px(76.) + recovery;
        let area = Rect::new(s.x + t.px(16.), top, s.w - t.px(32.), s.bottom() - top);
        let count = self.fonts.len() + 1 + 2 * usize::from(self.more);
        let mut bands = vec![pagination::Band::default(); count];
        bands[1].fixed = Some(t.px(44.));
        // Charge the heading to Get fonts, then split them for drawing.
        if self.more {
            bands.remove(self.fonts.len() + 1);
            bands.last_mut().unwrap().title = t.px(32.);
        }
        let plan = pagination::pack(&t, area.h, &bands);
        self.ranges = plan.ranges;
        if self.more {
            self.ranges.last_mut().unwrap().end += 1;
        }
        self.pages.count_keep_page(area, self.ranges.len(), self.env.store.settings_saves(), &t);
        if let Some(page) = self.restored.take() {
            self.pages.show_first(page.saturating_sub(1));
        }
        let range = self.ranges[self.pages.collection.displayed - 1].clone();
        let rows = range
            .clone()
            .map(|i| {
                if i == 1 || i == self.fonts.len() + 1 {
                    list::Row::new("").inert()
                } else if i == self.fonts.len() + 2 {
                    list::Row::new("Get fonts").chevron()
                } else {
                    // The native List owns full-row input. Labels/previews are
                    // drawn below with each registered font's actual family.
                    list::Row::new("")
                }
            })
            .collect();
        self.list = List::new(rows);
        let heights = range
            .map(|i| {
                if i == 1 {
                    t.px(44.)
                } else if i == self.fonts.len() + 1 {
                    t.px(32.)
                } else {
                    plan.row
                }
            })
            .collect();
        self.list.place_lookup_rows(self.pages.list, heights);
    }

    pub(super) fn reveal(&mut self, t: &Theme, index: usize) {
        self.pages.anchor = index;
        let page = self.ranges.iter().position(|r| r.contains(&index)).unwrap_or(self.ranges.len() - 1);
        self.pages.show_first(page);
        self.place(t);
    }
    fn first(&self) -> usize {
        self.ranges[self.pages.collection.displayed - 1].start
    }

    /// The app applies the acknowledged preference and rebuilds the owning
    /// category, preserving the active Reader and its exact position.
    fn choose(&mut self, name: &str, cx: &mut EventCx) -> Action {
        let font = if name == INTER {
            None
        } else {
            let Some(file) = self.fonts.iter().find(|f| f.name == name).and_then(|f| f.file.clone()) else {
                log::warn!("interface font {name}: no file to load it from");
                return Action::None;
            };
            Some(UiFont { name: name.to_owned(), file })
        };
        if self.env.store.settings().ui_font == font {
            return Action::None;
        }
        let saved = font.clone();
        if save(&self.env.store, cx, "interface font", |s| s.ui_font = saved) {
            Action::UiFont(font)
        } else {
            self.reload(cx.theme);
            Action::None
        }
    }
}

impl Screen for InterfaceFontScreen {
    fn settings_layer(&self) -> crate::screens::SettingsLayer {
        crate::screens::SettingsLayer::Page
    }
    fn name(&self) -> &'static str {
        PageId::InterfaceFont.title()
    }

    fn relayout_state(&self, state: &mut RelayoutState) {
        let first = super::pagination::visible_anchor(
            self.pages.anchor,
            self.ranges[self.pages.collection.displayed - 1].clone(),
        );
        if first > 0 {
            state.settings.push(SettingsScreen::Rows { id: PageId::InterfaceFont, first });
            return;
        }
        state.settings.push(SettingsScreen::PageState {
            id: PageId::InterfaceFont,
            page: self.pages.collection.displayed,
            focus: None,
        });
    }

    fn can_auto_turn(&self) -> bool {
        !self.pages.active()
    }

    fn busy(&self) -> bool {
        self.fonts_pending
    }

    fn draw(&mut self, original: &mut DrawCx) {
        let t = shell::theme(original.theme, self.screen);
        let mut cx = original.with_theme(&t);
        cx.fill(self.screen, PAPER);
        self.header.draw(&mut cx);
        if let Some(note) = self.recovery() {
            cx.paragraph(
                &note,
                t.small.gray(INK2),
                Rect::new(self.screen.x + t.px(16.), self.screen.y + t.px(50.), self.screen.w - t.px(32.), t.px(76.)),
                HAlign::Left,
            );
        }
        shell::heading(
            "Installed fonts",
            Rect::new(self.pages.list.x, self.pages.list.y - t.px(32.), self.pages.list.w, t.px(32.)),
            &mut cx,
        );
        let current = self.env.store.settings().ui_font;
        for (slot, rect) in self.list.visible() {
            let index = self.first() + slot;
            let text = rect.inset_xy(t.px(12.), 0);
            if index == 1 {
                cx.paragraph(
                    "Changes menus and interface text.\nBook typography stays in the Reader.",
                    t.small.gray(INK2),
                    Rect { y: text.y + t.px(4.), ..text },
                    HAlign::Left,
                );
            } else if index == self.fonts.len() + 1 {
                shell::heading("More fonts", text, &mut cx);
            } else if index == self.fonts.len() + 2 {
                cx.line("Get fonts", t.body, text, HAlign::Left);
                cx.icon(
                    crate::gfx::Icon::ChevronRight,
                    Rect::new(rect.right() - t.px(13.), rect.y, t.px(13.), rect.h),
                    t.px(13.),
                    crate::ui::theme::INK,
                );
                cx.hline(rect.bottom(), rect.x, rect.right(), t.hairline, RULE);
            } else {
                let font = &self.fonts[index - usize::from(index > 1)];
                let selected = current
                    .as_ref()
                    .map_or(index == 0, |choice| font.name == choice.name && font.file.as_ref() == Some(&choice.file));
                let (bg, fg) = crate::ui::theme::selection_colors(selected, true);
                cx.fill(rect, if self.list.is_pressed(slot) && !selected { crate::ui::theme::ROW } else { bg });
                let family = cx.text.book_family(&font.name, font.file.as_deref());
                cx.line(
                    if index == 0 { "Inter (default)" } else { &font.name },
                    t.body.family(family).weight(if selected { Weight::SemiBold } else { Weight::Regular }).gray(fg),
                    text,
                    HAlign::Left,
                );
                cx.hline(rect.bottom(), rect.x, rect.right(), t.hairline, RULE);
            }
        }
        if self.recovery().is_none() && self.fonts_pending && self.fonts.len() == 1 {
            cx.line(
                "Loading fonts…",
                t.small.gray(INK2),
                Rect::new(self.pages.list.x, self.screen.y + t.px(44.), self.pages.list.w, t.px(44.)),
                HAlign::Left,
            );
        }
        self.pages.draw(self.screen, &mut cx);
    }

    fn on_key(&mut self, key: KeyAction, cx: &mut EventCx) -> Action {
        self.pages.key(key);
        self.place(cx.theme);
        cx.redraw();
        Action::None
    }

    fn on_gesture(&mut self, g: Gesture, original: &mut EventCx) -> Action {
        let t = shell::theme(original.theme, self.screen);
        let mut local = EventCx {
            theme: &t,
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
        cx.redraw();
        if self.pages.gesture(&g, self.screen, self.env.store.settings().pagination_swipe, cx) {
            self.place(&t);
            return Action::None;
        }
        if let Some(action) = self.header.on_gesture(&g) {
            return action;
        }
        if let Some(ListEvent::Tapped(i)) = self.list.on_gesture(&g) {
            let index = self.first() + i;
            if index != 1
                && index <= self.fonts.len()
                && let Some(font) = self.fonts.get(index - usize::from(index > 1))
            {
                return self.choose(&font.name.clone(), cx);
            }
            if self.more && index == self.fonts.len() + 2 {
                return Action::Push(Box::new(DownloadsScreen::new(
                    &t,
                    self.screen,
                    self.env.store.clone(),
                    self.env.waker.clone(),
                )));
            }
        }
        Action::None
    }

    fn on_text_input(&mut self, input: &TextInput, original: &mut EventCx) -> bool {
        if !self.pages.active() {
            return false;
        }
        self.pages.text(input, original);
        self.place(original.theme);
        true
    }

    fn deadline(&self) -> Option<Instant> {
        self.pages.deadline()
    }

    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if self.pages.tick(cx.now) {
            self.place(cx.theme);
            cx.redraw();
        }
        Action::None
    }

    fn on_background(&mut self, cx: &mut EventCx) {
        if self.fonts_pending && !self.env.store.fonts_pending() {
            self.reload(cx.theme);
            cx.redraw();
        }
    }

    fn on_return(&mut self, cx: &mut EventCx) {
        self.reload(cx.theme);
        cx.redraw();
    }

    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        let rows: Vec<_> = self
            .list
            .visible()
            .map(|(slot, rect)| {
                let index = self.first() + slot;
                let label = if index == 1 {
                    "Changes menus and interface text. Book typography stays in the Reader."
                } else if index == self.fonts.len() + 1 {
                    "More fonts"
                } else if index == self.fonts.len() + 2 {
                    "Get fonts"
                } else if index == 0 {
                    "Inter (default)"
                } else {
                    &self.fonts[index - 1].name
                };
                serde_json::json!({"index":index,"label":label,"rect":shell::rect_json(rect)})
            })
            .collect();
        serde_json::json!({"screen":"interface-font","rows":rows,"fonts":self.fonts.iter().map(|font|&font.name).collect::<Vec<_>>(),"selected":self.env.store.settings().ui_font,"loading":self.fonts_pending,"recovery":self.recovery(),"pagination":self.pages.capture()})
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use super::super::screen::SettingsPage;
    use super::super::screen::tests::{draw, env, tap};
    use super::*;

    const PW: Rect = Rect { x: 0, y: 0, w: 1272, h: 1696 };

    #[test]
    fn correction_option_list_distributes_height_and_keeps_text_inside_the_row() {
        for screen in [Rect::new(0, 0, 360, 480), Rect::new(0, 0, 480, 360)] {
            let dir = tempfile::tempdir().unwrap();
            let fonts = vec![FontFace { name: "Literata".into(), file: None }];
            let store = Store::at(dir.path().join("data")).with_fonts(Arc::new(Mutex::new(Some(fonts))));
            let t = Theme::for_dpi(167);
            let adapted = shell::theme(&t, screen);
            let mut page = InterfaceFontScreen::new(&t, screen, env(&store));
            let canvas = draw(&mut page, &t, screen);
            let rows: Vec<_> = page.list.visible().collect();
            assert!(rows.iter().all(|(i, r)| r.h >= adapted.px(if *i == page.fonts.len() + 1 { 32. } else { 44. })));
            assert!(rows.iter().all(|(_, r)| r.h <= adapted.px(56.)));
            let r = rows[0].1;
            let inset = adapted.px(12.);
            assert!(
                (r.y + 1..r.bottom() - 1).all(|y| (r.x + 1..r.x + inset - 1)
                    .all(|x| canvas.gray_data()[(y * screen.w + x) as usize] == crate::ui::theme::INK_FILL)),
                "selected text must leave black left padding"
            );
            assert!((r.y+1..r.bottom()-1).any(|y| (r.x+inset..r.right()).any(|x| canvas.gray_data()[(y*screen.w+x)as usize]==PAPER)),"white selected text stays legible");
        }
    }

    #[test]
    fn picking_saves_the_name_and_file_and_inter_saves_none() {
        let dir = tempfile::tempdir().unwrap();
        let fonts = vec![
            FontFace { name: "Bookerly".into(), file: Some("/fonts/Bookerly.ttf".into()) },
            FontFace { name: "Inter".into(), file: Some("/fonts/Inter.ttf".into()) },
            FontFace { name: "Literata".into(), file: Some("/fonts/Literata.ttf".into()) },
        ];
        let store = Store::at(dir.path().join("data")).with_fonts(Arc::new(Mutex::new(Some(fonts))));
        let t = Theme::for_dpi(300);
        let mut s = InterfaceFontScreen::new(&t, PW, env(&store));
        draw(&mut s, &t, PW);
        // Inter first, once (not the installed copy too), and no Publisher font.
        assert_eq!(s.fonts.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Inter", "Bookerly", "Literata"]);

        let bookerly = s.list.row_rect(2);
        let Action::UiFont(chosen) = tap(&mut s, &t, PW, bookerly).0 else { panic!("no UiFont action") };
        let expected = UiFont { name: "Bookerly".into(), file: PathBuf::from("/fonts/Bookerly.ttf") };
        assert_eq!((chosen.as_ref(), store.settings().ui_font.as_ref()), (Some(&expected), Some(&expected)));
        assert_eq!(PageId::InterfaceFont.summary(&store), "Bookerly");
        // The Display row says when the file couldn't be loaded.
        store.set_ui_font_failed(true);
        let failed = link(&store, "ui_font", PageId::InterfaceFont);
        assert!(
            matches!(&failed.kind, super::super::model::Kind::Link { sub: Some(s), .. } if s == "Bookerly not found, using Inter")
        );

        // The same font again changes nothing; Inter saves None.
        let mut s = InterfaceFontScreen::new(&t, PW, env(&store));
        draw(&mut s, &t, PW);
        let (inter, bookerly) = (s.list.row_rect(0), s.list.row_rect(2));
        assert!(matches!(tap(&mut s, &t, PW, bookerly).0, Action::None));
        assert!(matches!(tap(&mut s, &t, PW, inter).0, Action::UiFont(None)));
        assert_eq!(store.settings().ui_font, None);
        let adapted = shell::theme(&t, PW);
        assert!(matches!(
            tap(&mut s, &t, PW, Rect::new(PW.right() - adapted.px(50.), 0, adapted.px(44.), adapted.px(44.))).0,
            Action::CloseSettings
        ));
    }

    #[test]
    fn keyboard_layouts_switch_and_the_last_stays_on() {
        use KeyboardLayout::{Da, En};
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        let mut page = SettingsPage::new(&t, screen, store.clone(), KeyboardLayoutsPage::new(store.clone()));
        draw(&mut page, &t, screen);
        let mut flip = |id| {
            let at = page.control(id);
            tap(&mut page, &t, screen, at);
            draw(&mut page, &t, screen);
            store.settings().keyboard_layouts
        };
        assert_eq!(flip("da"), [En, Da]);
        assert_eq!(flip("en"), [Da]);
        assert_eq!(flip("da"), [Da], "the last one on can't go");
        assert_eq!(PageId::KeyboardLayouts.summary(&store), "Danish");
    }

    #[test]
    fn keyboard_choices_keep_hidden_native_layouts_and_restart_durably() {
        use KeyboardLayout::{Ar, En, He};
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        store.update_settings(|settings| settings.keyboard_layouts = vec![Ar, He]).unwrap();
        let (t, screen) = (Theme::for_dpi(300), PW);
        let mut page = SettingsPage::new(&t, screen, store.clone(), KeyboardLayoutsPage::new(store.clone()));
        let choices = page.page.sections();
        assert_eq!(
            choices[0].rows.iter().map(|row| row.label.as_str()).collect::<Vec<_>>(),
            ["English", "German", "Danish", "Norwegian", "Swedish", "Russian", "Ukrainian"]
        );
        draw(&mut page, &t, screen);
        let at = page.control("en");
        tap(&mut page, &t, screen, at);
        assert_eq!(Store::at(store.root().to_owned()).settings().keyboard_layouts, [En, Ar, He]);
    }

    #[test]
    fn font_collection_restores_its_page_and_failed_save_preserves_intent() {
        let dir = tempfile::tempdir().unwrap();
        let fonts = (0..24)
            .map(|n| FontFace { name: format!("Font {n:02}"), file: Some(format!("/fonts/font-{n}.ttf").into()) })
            .collect();
        let store = Store::at(dir.path().join("data")).with_fonts(Arc::new(Mutex::new(Some(fonts))));
        let t = Theme::for_dpi(300);
        let mut screen = InterfaceFontScreen::restore(&t, PW, env(&store), 2);
        assert_eq!(screen.pages.collection.displayed, 2);
        let mut state = RelayoutState::default();
        screen.relayout_state(&mut state);
        assert!(matches!(
            state.settings.last(),
            Some(SettingsScreen::Rows { id: PageId::InterfaceFont, first }) if *first==screen.first()
        ));
        std::fs::create_dir_all(store.root()).unwrap();
        std::fs::create_dir(store.root().join("settings.json.tmp")).unwrap();
        draw(&mut screen, &t, PW);
        let at = screen.list.row_rect(0);
        assert!(matches!(tap(&mut screen, &t, PW, at).0, Action::None));
        assert_eq!(store.settings().ui_font, None);
        std::fs::remove_dir(store.root().join("settings.json.tmp")).unwrap();
        let Action::UiFont(Some(choice)) = tap(&mut screen, &t, PW, at).0 else { panic!("retry did not save font") };
        assert_eq!(Store::at(store.root().to_owned()).settings().ui_font, Some(choice));
    }
}
