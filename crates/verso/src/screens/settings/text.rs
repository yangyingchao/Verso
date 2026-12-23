//! Settings → Reading → Text: global typography controls (`TextSheet` and
//! `FontList`) with a live sample preview above the sheet. Changes save
//! immediately on tap (or on lift after a held stepper) and apply to all books.
use std::time::Instant;

use crate::document::{Alignment, FontFace, Paragraphs, Typography};
use crate::geom::Rect;
use crate::gfx::{Family, HAlign, TextRenderer, TextStyle, Weight};
use crate::platform::KeyAction;
use crate::screens::downloads::DownloadsScreen;
use crate::screens::text_sheet::preview::{Outcome, Preview};
use crate::screens::text_sheet::{FirstFont, FontEvent, FontList, MoreFonts, TextEvent, TextSheet};
use crate::screens::{Action, EventCx, RelayoutState, Screen};
use crate::store::Settings;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, INK2, PAPER, Theme};
use crate::ui::widget::DrawCx;

use super::{Env, PageId, SettingsScreen};

const SAMPLE: [&str; 2] = [
    "The sea lay flat and pale under the early light, a single line of gulls turning slowly above the harbour wall.",
    "She folded the letter twice, tucked it between the pages, and set out along the cliff path before the mist lifted.",
];

/// Current font and size, for Reading's link row and Settings search.
pub(super) fn summary(s: &Settings) -> String {
    format!("{} · {} pt", crate::gfx::isolate_bidi(&s.typography.font), s.typography.size_pt.round() as i32)
}

pub(super) struct TextScreen {
    env: Env,
    screen: Rect,
    top: crate::screens::navigation::Header,
    typography: Typography,
    sheet: TextSheet,
    preview: Option<Box<Preview>>,
    font_list: Option<FontList>,
    fonts: Vec<FontFace>,
    fonts_pending: bool,
    settings_seen: u64,
    save_pending: bool,
    sleep_failure: Option<super::save_failure::SaveFailure>,
    failure_hit: Option<Rect>,
}

impl TextScreen {
    pub(super) fn new(t: &Theme, screen: Rect, env: Env) -> Self {
        let top = crate::screens::navigation::Header::native(PageId::Text.title(), screen, t, true);
        let typography = env.store.settings().typography;
        let settings_seen = env.store.settings_saves();
        let fonts = env.store.fonts();
        let fonts_pending = env.store.fonts_pending();
        let sheet = TextSheet::embedded(t, screen, &typography);
        Self {
            env,
            screen,
            top,
            typography,
            sheet,
            preview: None,
            font_list: None,
            fonts,
            fonts_pending,
            settings_seen,
            save_pending: false,
            sleep_failure: None,
            failure_hit: None,
        }
    }

    fn open_fonts(&mut self, t: &Theme) {
        self.fonts = self.env.store.fonts();
        self.fonts_pending = self.env.store.fonts_pending();
        let more = MoreFonts::new(&self.env.store.updates().offers());
        self.font_list = Some(
            FontList::embedded(t, self.screen, &self.fonts, FirstFont::Publisher, &self.typography.font, more)
                .with_loading(self.fonts_pending),
        );
    }

    /// Note and sample preview rects between the top bar and the active sheet.
    fn preview_rects(&self, t: &Theme) -> (Rect, Rect) {
        let note_h = (t.small.size * 1.3).ceil() as i32;
        let note = Rect::new(
            self.screen.x + t.margin,
            self.top.rect().bottom() + t.mm(2.0),
            self.screen.w - 2 * t.margin,
            note_h,
        );
        let sample_y = note.bottom() + t.mm(2.0);
        let sample_bottom = self.sheet.top() - t.mm(2.5);
        let sample = Rect::new(
            self.screen.x + t.margin,
            sample_y,
            self.screen.w - 2 * t.margin,
            (sample_bottom - sample_y).max(0),
        );
        (note, sample)
    }

    /// Typeface for the sample preview. `"Publisher font"` (or an unknown name)
    /// falls back to Literata (`Family::Serif`) rather than registering an
    /// unknown name that cosmic-text would substitute with Inter.
    fn preview_family(&self, text: &mut TextRenderer) -> Family {
        let name = self.typography.font.as_str();
        if name.is_empty() || name == "Publisher font" {
            return Family::Serif;
        }
        match self.fonts.iter().find(|f| f.name == name) {
            Some(face) => text.book_family(&face.name, face.file.as_deref()),
            None => Family::Serif,
        }
    }

    fn flush_save(&mut self, cx: Option<&mut EventCx>) {
        let typography = self.typography.clone();
        match cx {
            Some(cx) => match self.env.store.update_settings(|s| s.typography = typography) {
                Ok(_) => self.sleep_failure = None,
                Err(error) => {
                    self.typography = self.env.store.settings().typography;
                    self.sheet.sync(&self.typography);
                    let failure = super::save_failure::SaveFailure::new(error.to_string());
                    if failure.correction == super::save_failure::Correction::Restart {
                        self.sleep_failure = Some(failure);
                    } else {
                        cx.toast("Couldn't save text settings", None);
                    }
                }
            },
            None => {
                if let Err(e) = self.env.store.update_settings(|s| s.typography = typography) {
                    log::warn!("saving text settings: {e:#}");
                    let mut failure = super::save_failure::SaveFailure::new(e.to_string());
                    if failure.correction == super::save_failure::Correction::Retry {
                        failure = super::save_failure::SaveFailure::new(
                            "Settings changed: the rejected held edit was restored",
                        );
                    }
                    self.sleep_failure = Some(failure);
                    self.typography = self.env.store.settings().typography;
                    self.sheet.sync(&self.typography);
                }
            }
        }
        self.save_pending = false;
        self.settings_seen = self.env.store.settings_saves();
    }
}

impl Screen for TextScreen {
    fn settings_layer(&self) -> crate::screens::SettingsLayer {
        if self.save_pending || self.owns_save_recovery() {
            crate::screens::SettingsLayer::Blocked
        } else {
            crate::screens::SettingsLayer::Page
        }
    }
    fn name(&self) -> &'static str {
        PageId::Text.title()
    }

    fn relayout_state(&self, state: &mut RelayoutState) {
        state.settings.push(SettingsScreen::Page(PageId::Text));
    }

    fn owns_save_recovery(&self) -> bool {
        self.sleep_failure.as_ref().is_some_and(|f| f.active())
    }
    fn can_auto_turn(&self) -> bool {
        if self.sleep_failure.is_some() {
            return false;
        }
        !self.save_pending && self.font_list.is_none()
    }

    fn busy(&self) -> bool {
        self.fonts_pending
    }

    fn deadline(&self) -> Option<Instant> {
        self.font_list.is_none().then(|| self.sheet.deadline()).flatten()
    }

    fn draw(&mut self, cx: &mut DrawCx) {
        if self.sleep_failure.is_none()
            && let Some(p) = &mut self.preview
        {
            return p.draw(cx);
        }
        let t = cx.theme;
        cx.fill(self.screen, PAPER);
        self.top.draw(cx);
        let (note_rect, sample_rect) = self.preview_rects(t);
        cx.line("Applies to all books", t.small.gray(INK2), note_rect, HAlign::Left);
        // Held sideways the font list covers the sample.
        let covered = self.font_list.as_ref().and_then(FontList::panel).is_some_and(|p| p.contains_rect(&sample_rect));
        if !sample_rect.is_empty() && !covered {
            let size = self.typography.font_px(t.dpi) as f32;
            let family = self.preview_family(cx.text);
            let weight = if self.typography.weight >= 500 { Weight::SemiBold } else { Weight::Regular };
            let style = TextStyle::new(size, weight, family).gray(INK);
            let line_height = (size * 1.2 * (self.typography.line_spacing as f32 / 100.0)).round();
            let indent = match self.typography.paragraphs {
                Paragraphs::Book | Paragraphs::Indented => true,
                Paragraphs::Spaced => self.typography.spaced_indent,
            };
            let para_gap = match self.typography.paragraphs {
                Paragraphs::Spaced => size * 0.6,
                Paragraphs::Book | Paragraphs::Indented => 0.0,
            };
            let justify = self.typography.alignment != Alignment::Left;
            cx.text.draw_sample(cx.canvas, &SAMPLE, style, line_height, indent, para_gap, justify, sample_rect);
        }
        if let Some(fonts) = &mut self.font_list {
            fonts.draw(cx);
        } else {
            self.sheet.draw(cx, &self.typography);
        }
        let rect = self.preview_rects(cx.theme).0;
        self.failure_hit = self.sleep_failure.as_ref().map(|_| rect);
        if let Some(f) = &mut self.sleep_failure {
            f.entry(cx, rect);
            f.draw(cx);
        }
    }

    fn on_text_input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) -> bool {
        if let Some(p) = &mut self.preview {
            p.input(input);
            cx.redraw();
            return true;
        }
        false
    }
    fn on_key(&mut self, key: KeyAction, cx: &mut EventCx) -> Action {
        if let Some(p) = &mut self.preview {
            p.key(key);
            cx.redraw();
            return Action::None;
        }
        if let Some(fonts) = &mut self.font_list
            && fonts.on_key(key)
        {
            cx.redraw();
        }
        Action::None
    }

    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        if self.owns_save_recovery() {
            match self.sleep_failure.as_mut().and_then(|f| f.gesture(&g)) {
                Some(super::save_failure::Correction::Restart) => return Action::Exit,
                Some(_) => self.sleep_failure = None, // explicit review of the restored confirmed value
                None => {}
            }
            cx.redraw();
            return Action::None;
        }
        if let Some(failure) = &mut self.sleep_failure
            && self.failure_hit.is_some_and(|r| r.contains(g.pos()))
        {
            if matches!(g, Gesture::Tap(_)) {
                failure.reopen();
                cx.redraw();
            }
            return Action::None;
        }
        if let Some(p) = &mut self.preview {
            cx.redraw();
            let Some(outcome) = p.gesture(&g) else {
                return Action::None;
            };
            self.preview = None;
            match outcome {
                Outcome::Back => {}
                Outcome::Close => return Action::CloseSettings,
                Outcome::Use(name) => {
                    self.font_list = None;
                    if name != self.typography.font {
                        self.typography.font = name;
                        self.flush_save(Some(cx));
                    }
                }
            }
            return Action::None;
        }
        if let Some(fonts) = &mut self.font_list {
            let before = fonts.visual_state();
            let event = fonts.on_gesture(&g);
            if event.is_some() || fonts.visual_state() != before {
                cx.redraw();
            }
            match event {
                Some(FontEvent::Compare) => {
                    self.preview = Preview::new(
                        cx.theme,
                        self.screen,
                        fonts.inventory(),
                        &self.typography,
                        &self.env.store.settings().keyboard_layouts,
                    );
                }
                Some(FontEvent::Back | FontEvent::Close) => self.font_list = None,
                Some(FontEvent::Chosen(name)) => {
                    self.typography.font = name;
                    self.font_list = None;
                    self.flush_save(Some(cx));
                }
                Some(FontEvent::More) => {
                    return Action::Push(Box::new(DownloadsScreen::new(
                        cx.theme,
                        self.screen,
                        self.env.store.clone(),
                        self.env.waker.clone(),
                    )));
                }
                None => {}
            }
            return Action::None;
        }
        if let Some(action) = self.top.on_gesture(&g)
            && self.sleep_failure.is_none()
        {
            if self.save_pending {
                self.flush_save(Some(cx));
            }
            return if self.sleep_failure.is_none() { action } else { Action::None };
        }
        let before = self.sheet.visual_state();
        let event = self.sheet.on_gesture(&g, &mut self.typography);
        if event.is_some() || self.sheet.visual_state() != before {
            cx.redraw();
        }
        match event {
            Some(TextEvent::Fonts) => {
                if self.save_pending {
                    self.flush_save(Some(cx));
                }
                self.open_fonts(cx.theme);
            }
            Some(TextEvent::Changed) => {
                if self.sheet.deadline().is_some() {
                    self.save_pending = true;
                } else {
                    self.flush_save(Some(cx));
                }
            }
            Some(TextEvent::Error(message)) => {
                cx.toast(message, None);
            }
            Some(TextEvent::More) | Some(TextEvent::Close) | None => {
                if self.save_pending && self.sheet.deadline().is_none() {
                    self.flush_save(Some(cx));
                }
            }
        }
        Action::None
    }

    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if self.font_list.is_none() && self.sheet.on_tick(cx.now, &mut self.typography) {
            self.save_pending = true;
            cx.redraw();
        }
        Action::None
    }

    fn on_background(&mut self, cx: &mut EventCx) {
        if self.fonts_pending && !self.env.store.fonts_pending() {
            self.fonts = self.env.store.fonts();
            self.fonts_pending = false;
            if self.font_list.is_some() {
                self.open_fonts(cx.theme);
            }
            cx.redraw();
        }
        if !self.save_pending && self.env.store.settings_saves() != self.settings_seen {
            self.settings_seen = self.env.store.settings_saves();
            self.typography = self.env.store.settings().typography;
            self.sheet.sync(&self.typography);
            cx.redraw();
        }
    }

    fn on_return(&mut self, cx: &mut EventCx) {
        if self.font_list.is_some() {
            self.open_fonts(cx.theme);
        }
        if !self.save_pending && self.env.store.settings_saves() != self.settings_seen {
            self.settings_seen = self.env.store.settings_saves();
            self.typography = self.env.store.settings().typography;
            self.sheet.sync(&self.typography);
        }
        cx.redraw();
    }

    fn on_sleep(&mut self) {
        if self.save_pending {
            self.flush_save(None);
        }
    }

    fn on_quit(&mut self) -> anyhow::Result<()> {
        if self.save_pending {
            let typography = self.typography.clone();
            self.env.store.update_settings(|s| s.typography = typography)?;
            self.save_pending = false;
            self.settings_seen = self.env.store.settings_saves();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::super::screen::tests::{back, draw, env, tap, with_cx};
    use super::*;
    use crate::store::Store;
    use crate::ui::fit::SCREENS;

    const PW: Rect = Rect { x: 0, y: 0, w: 1272, h: 1696 };

    #[test]
    fn edits_save_and_font_picker_picks_and_waits_for_fonts() {
        let dir = tempfile::tempdir().unwrap();
        let shared = Arc::new(Mutex::new(None));
        let store = Store::at(dir.path().join("data")).with_fonts(shared.clone());
        let t = Theme::for_dpi(300);
        let mut s = TextScreen::new(&t, PW, env(&store));
        assert!(s.busy(), "waiting for verso-book fonts");
        draw(&mut s, &t, PW);

        // Tap Size + saves immediately.
        let size_more = s.sheet.stepper_parts("Size").2;
        let before_size = store.settings().typography.size_pt;
        tap(&mut s, &t, PW, size_more);
        assert_eq!(store.settings().typography.size_pt, before_size + 1.0);

        // Hold-to-repeat on Size saves once when the finger lifts.
        let saves_before = store.settings_saves();
        let p = size_more.center();
        let mut redraw = false;
        with_cx(&t, PW, &mut redraw, |cx| {
            s.on_gesture(Gesture::Down(p), cx);
            s.on_gesture(Gesture::LongPress(p), cx);
        });
        assert!(s.save_pending);
        assert_eq!(store.settings_saves(), saves_before, "not flushed mid-hold");
        let due = s.deadline().expect("repeat deadline");
        with_cx(&t, PW, &mut redraw, |cx| {
            cx.now = due;
            s.on_tick(cx);
        });
        assert_eq!(store.settings_saves(), saves_before, "still held");
        with_cx(&t, PW, &mut redraw, |cx| {
            s.on_gesture(Gesture::End(p), cx);
        });
        assert!(!s.save_pending);
        assert_eq!(store.settings_saves(), saves_before + 1);
        assert_eq!(store.settings().typography.size_pt, before_size + 3.0);

        // Toggle Hyphenation saves immediately.
        let hyph = s.sheet.toggle_rect("Hyphenation");
        tap(&mut s, &t, PW, hyph);
        assert!(!store.settings().typography.hyphenate);

        // Format tab: Alignment & Paragraphs.
        let fmt_tab = s.sheet.tab_rect(1);
        tap(&mut s, &t, PW, fmt_tab);
        let align_left = s.sheet.segmented_rect("Alignment").columns(3, 0)[1];
        tap(&mut s, &t, PW, align_left);
        assert_eq!(store.settings().typography.alignment, Alignment::Left);
        let para_both = s.sheet.segmented_rect("Paragraphs").columns(4, 0)[3];
        tap(&mut s, &t, PW, para_both);
        assert_eq!(
            (store.settings().typography.paragraphs, store.settings().typography.spaced_indent),
            (Paragraphs::Spaced, true)
        );

        // Switch back to Text tab, open FontList while fonts are still pending.
        let text_tab = s.sheet.tab_rect(0);
        tap(&mut s, &t, PW, text_tab);
        let font_pill = s.sheet.font_rect();
        tap(&mut s, &t, PW, font_pill);
        assert!(s.font_list.is_some());
        assert!(!s.can_auto_turn(), "font picker open");
        draw(&mut s, &t, PW);

        // Fonts finish registering: on_background populates FontList.
        *shared.lock().unwrap() = Some(vec![
            FontFace { name: "Bookerly".into(), file: None },
            FontFace { name: "Literata".into(), file: None },
        ]);
        with_cx(&t, PW, &mut redraw, |cx| s.on_background(cx));
        assert!(!s.busy());
        draw(&mut s, &t, PW);

        let compare = s.font_list.as_ref().unwrap().compare_rect();
        let before = store.settings_saves();
        tap(&mut s, &t, PW, compare);
        assert!(s.preview.is_some());
        draw(&mut s, &t, PW);
        let arrow = Rect::new(60, 60, 16, 16);
        tap(&mut s, &t, PW, arrow);
        assert!(s.preview.is_none() && s.font_list.is_some());
        assert_eq!(store.settings_saves(), before);

        // Row 0 is "Publisher font", row 1 is "Bookerly".
        let pub_row = s.font_list.as_ref().unwrap().row_rect(0);
        tap(&mut s, &t, PW, pub_row);
        assert!(s.font_list.is_none());
        assert_eq!(store.settings().typography.font, "Publisher font");
        assert_eq!(summary(&store.settings()), format!("Publisher font · {} pt", (before_size + 3.0) as i32));
        // Preview draws Publisher font cleanly (falls back to Literata).
        draw(&mut s, &t, PW);

        // Reopen font list, pick Bookerly.
        let font_pill = s.sheet.font_rect();
        tap(&mut s, &t, PW, font_pill);
        let bookerly_row = s.font_list.as_ref().unwrap().row_rect(1);
        tap(&mut s, &t, PW, bookerly_row);
        assert_eq!(store.settings().typography.font, "Bookerly");

        // Back arrow pops the screen.
        assert!(matches!(tap(&mut s, &t, PW, back(&t)).0, Action::Pop));
    }

    #[test]
    fn preview_fits_every_screen() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        for (w, h, dpi) in SCREENS {
            let (t, screen) = (Theme::for_dpi(dpi), Rect::new(0, 0, w, h));
            let mut s = TextScreen::new(&t, screen, env(&store));
            for tab in [0, 1] {
                if tab == 1 {
                    let fmt = s.sheet.tab_rect(1);
                    tap(&mut s, &t, screen, fmt);
                }
                let (note, sample) = s.preview_rects(&t);
                assert!(note.y >= s.top.rect().bottom(), "{w}x{h} tab {tab}");
                assert!(sample.y >= note.bottom() && sample.bottom() <= s.sheet.top(), "{w}x{h} tab {tab}");
                assert!(sample.h >= t.mm(12.0), "{w}x{h} tab {tab}: sample too short ({}px)", sample.h);
                draw(&mut s, &t, screen);
            }
            // Smoke-draw with FontList open too.
            s.open_fonts(&t);
            draw(&mut s, &t, screen);
        }
    }
}

#[cfg(test)]
mod recovery_sleep_tests {
    use super::*;
    use crate::screens::settings::screen::tests::{env, with_cx};
    use std::{cell::RefCell, rc::Rc};
    struct Held(Rc<RefCell<TextScreen>>);
    impl Screen for Held {
        fn draw(&mut self, cx: &mut DrawCx) {
            self.0.borrow_mut().draw(cx);
        }
        fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
            self.0.borrow_mut().on_gesture(g, cx)
        }
        fn on_sleep(&mut self) {
            self.0.borrow_mut().on_sleep();
        }
        fn owns_save_recovery(&self) -> bool {
            self.0.borrow().owns_save_recovery()
        }
    }
    #[test]
    fn production_app_sleep_cancel_retains_indeterminate_held_preference_guidance() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::store::Store::at(dir.path().join("data"));
        store.save_settings(&store.settings()).unwrap();
        let t = Theme::for_dpi(300);
        let r = Rect::new(0, 0, 1236, 1648);
        let mut page = TextScreen::new(&t, r, env(&store));
        let more = page.sheet.stepper_parts("Size").2.center();
        with_cx(&t, r, &mut false, |cx| {
            page.on_gesture(Gesture::Down(more), cx);
            page.on_gesture(Gesture::LongPress(more), cx);
        });
        assert!(page.save_pending && page.sheet.deadline().is_some());
        let shared = Rc::new(RefCell::new(page));
        let info = crate::platform::DeviceInfo {
            name: "test".into(),
            width: 1236,
            height: 1648,
            dpi: 300,
            color: crate::gfx::ColorMode::Gray8,
        };
        let mut app = crate::app::App::new(&info, t, Box::new(Held(shared.clone())));
        crate::store::inject_atomic_fault(store.root().join("settings.json"), crate::store::AtomicFault::PostRename);
        app.on_sleep();
        app.on_wake();
        let page = shared.borrow();
        assert!(
            page.sleep_failure
                .as_ref()
                .is_some_and(|f| f.correction == super::super::save_failure::Correction::Restart)
        );
        assert!(!page.save_pending);
        assert!(store.update_settings(|s| s.check_updates = false).is_err());
    }
}
