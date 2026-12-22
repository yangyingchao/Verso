//! Display preferences reuse the native orientation, refresh and animation owners.
//! Manual orientation always locks the chosen direction, even if it is already shown.
use crate::geom::Rect;
use crate::gfx::{HAlign, TextRenderer};
use crate::platform::Orientation;
use crate::screens::{Action, EventCx};
use crate::store::{AutoRotate, Settings, Store};
use crate::ui::theme::{INK, PAPER, Theme, TypeRole};
use crate::ui::widgets::Button;
use crate::ui::{gesture::Gesture, widget::DrawCx};

use super::model::{Page, Row, RowEvent, RowId, Section};
use super::{Env, PageId, join, save};

const FLASH_CHOICES: [u32; 4] = [1, 6, 12, 0];
const ORIENTATIONS: [Orientation; 4] =
    [Orientation::Portrait, Orientation::Landscape, Orientation::PortraitFlipped, Orientation::LandscapeFlipped];
const ORIENTATION_NAMES: [&str; 4] = ["Portrait", "Landscape", "Portrait upside down", "Landscape upside down"];

pub(super) fn flash_summary(every: u32) -> String {
    match every {
        0 => "Never".into(),
        1 => "Every page".into(),
        n => format!("Every {n}"),
    }
}

pub(super) fn orientation_summary(store: &Store) -> &'static str {
    ORIENTATION_NAMES[ORIENTATIONS.iter().position(|&o| o == store.orientation()).unwrap_or(0)]
}

pub(super) fn summary(s: &Settings, store: &Store) -> String {
    let orientation = if s.auto_rotate.is_on() && store.has_accelerometer() {
        match s.auto_rotate {
            AutoRotate::Portrait => "Auto-rotate in portrait",
            AutoRotate::Landscape => "Auto-rotate in landscape",
            _ => "Auto-rotate",
        }
    } else {
        orientation_summary(store)
    };
    join(&[Some(orientation.into()), Some(flash_summary(s.page_flash)), s.dark_mode.then(|| "dark mode".into())])
}

/// The existing ScreenControls destination now owns only Screen refresh.
pub(super) struct DisplayPage {
    env: Env,
}
impl DisplayPage {
    pub(super) fn new(env: Env) -> Self {
        Self { env }
    }
}
impl Page for DisplayPage {
    fn id(&self) -> PageId {
        PageId::ScreenControls
    }
    fn sections(&self) -> Vec<Section> {
        let store = &self.env.store;
        let s = store.settings();
        vec![Section::new(vec![
            Row::picker(
                "flash",
                "Full page refresh",
                vec!["Every page", "Every 6", "Every 12", "Never"],
                FLASH_CHOICES.iter().position(|&v| v == s.page_flash),
            )
            .current_value(flash_summary(s.page_flash))
            .note("Never affects page-counter refresh only; chapters and pictures still flash.")
            .keywords(&["ghosting", "flash"]),
        ])]
    }
    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        match (id, event) {
            ("flash", RowEvent::Choose(i)) if i < FLASH_CHOICES.len() => {
                save(&self.env.store, cx, "page refresh", |s| s.page_flash = FLASH_CHOICES[i]);
            }
            _ => {}
        }
        Action::None
    }
}

/// Shared native preference adapter for Settings and future drawer adoption.
/// Selecting the current direction still disables a stored Auto-rotate value.
pub(crate) fn select_orientation(store: &Store, orientation: Orientation, cx: &mut EventCx) -> Action {
    if save(store, cx, "orientation", |s| {
        s.orientation = orientation;
        s.auto_rotate = AutoRotate::Off;
    }) {
        Action::Orientation(orientation)
    } else {
        Action::None
    }
}

/// Sensor capability controls exposure, while Off preserves the shown direction.
pub(crate) fn select_auto_rotate(store: &Store, mode: AutoRotate, cx: &mut EventCx) -> Action {
    if !store.has_accelerometer() {
        return Action::None;
    }
    let shown = store.orientation();
    if save(store, cx, "auto-rotate", |s| {
        s.auto_rotate = mode;
        if !mode.is_on() {
            s.orientation = shown;
        }
    }) {
        Action::AutoRotate(mode)
    } else {
        Action::None
    }
}

pub(super) struct OrientationPage {
    env: Env,
    choices: [Button; 4],
    region: Rect,
    viewport: Rect,
    shown: Orientation,
    previews: [Rect; 4],
    turns: [usize; 4],
}
impl OrientationPage {
    pub(super) fn new(env: Env) -> Self {
        let shown = env.store.orientation();
        Self {
            env,
            choices: std::array::from_fn(|_| Button::choice("", false)),
            region: Rect::default(),
            viewport: Rect::default(),
            shown,
            previews: [Rect::default(); 4],
            turns: [0; 4],
        }
    }
}
impl Page for OrientationPage {
    fn id(&self) -> PageId {
        PageId::Orientation
    }
    fn sections(&self) -> Vec<Section> {
        let store = &self.env.store;
        let s = store.settings();
        let mut direction = Row::custom("orientation", "Orientation").keywords(&["rotate", "landscape", "portrait"]);
        if store.has_accelerometer() && s.auto_rotate.is_on() {
            direction = direction.note("Choosing a direction locks it.");
        }
        let mut rows = vec![direction];
        if store.has_accelerometer() {
            rows.push(
                Row::picker(
                    "auto_rotate",
                    "Auto-rotate",
                    AutoRotate::ALL.map(AutoRotate::label).to_vec(),
                    AutoRotate::ALL.iter().position(|&m| m == s.auto_rotate),
                )
                .note("Portrait and Landscape allow upside-down turns. Off locks this direction.")
                .keywords(&["sensor", "orientation", "portrait", "landscape", "lock"]),
            );
        }
        vec![Section::new(rows)]
    }
    fn custom_height(&self, _: RowId, width: i32, t: &Theme, _: &mut TextRenderer) -> i32 {
        t.px(if width > t.px(360.) { 240. } else { 216. })
    }
    fn draw_custom(&mut self, _: RowId, rect: Rect, cx: &mut DrawCx) {
        let t = cx.theme;
        self.region = rect;
        self.viewport = cx.bounds();
        self.shown = self.env.store.orientation(); // actual shown direction, including sensor turns
        let current = ORIENTATIONS.iter().position(|o| *o == self.shown).unwrap();
        let wide = self.viewport.w > self.viewport.h;
        let (base_w, base_h) = if wide { (76., 57.) } else { (72., 96.) };
        let labels = ["Portrait", "Landscape", "Portrait\nupside down", "Landscape\nupside down"];
        let gap = t.px(8.);
        let grid = rect.inset(t.px(8.));
        let width = (grid.w - gap) / 2;
        let height = (grid.h - gap) / 2;
        for (i, button) in self.choices.iter_mut().enumerate() {
            let r =
                Rect::new(grid.x + i as i32 % 2 * (width + gap), grid.y + i as i32 / 2 * (height + gap), width, height);
            button.place_with_hit(r, r);
            button.selected = self.shown == ORIENTATIONS[i];
            button.draw(cx);
            let ink = if button.selected || button.is_pressed() { PAPER } else { INK };
            let inner = r.inset(t.px(8.));
            let label = Rect::new(inner.x, inner.bottom() - t.px(34.), inner.w, t.px(34.));
            let art = Rect::new(inner.x, inner.y, inner.w, label.y - t.px(8.) - inner.y);
            let scale = (art.w as f32 / t.px_f32(base_w)).min(art.h as f32 / t.px_f32(base_h));
            let frame = Rect::centered(art.center(), t.px(base_w * scale), t.px(base_h * scale));
            self.previews[i] = frame;
            self.turns[i] = (i + 4 - current) % 4;
            crate::ui::widgets::reading_preview::draw(
                cx,
                frame,
                self.turns[i],
                scale,
                ink,
                if ink == PAPER { INK } else { PAPER },
            );
            cx.paragraph(labels[i], t.text(TypeRole::Label).gray(ink), label, HAlign::Center);
        }
    }
    fn custom_pressed(&self) -> u32 {
        self.choices.iter().enumerate().fold(0, |bits, (i, b)| bits | (u32::from(b.is_pressed()) << i))
    }
    fn custom_gesture(&mut self, _: RowId, _: Rect, g: &Gesture, cx: &mut EventCx) -> Action {
        for (i, button) in self.choices.iter_mut().enumerate() {
            if button.on_gesture(g) {
                return select_orientation(&self.env.store, ORIENTATIONS[i], cx);
            }
        }
        Action::None
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"shown_orientation":self.shown,"viewport":super::shell::rect_json(self.viewport),"orientation_region":super::shell::rect_json(self.region),
            "orientation_choices":self.choices.iter().enumerate().map(|(i,b)| serde_json::json!({
            "label":ORIENTATION_NAMES[i],"selected":b.selected,"rect":super::shell::rect_json(b.hit_rect()),
            "preview":super::shell::rect_json(self.previews[i]),"turns":self.turns[i]
        })).collect::<Vec<_>>()})
    }
    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        let store = &self.env.store;
        match (id, event) {
            ("orientation", RowEvent::Choose(i)) if i < ORIENTATIONS.len() => {
                return select_orientation(store, ORIENTATIONS[i], cx);
            }
            ("auto_rotate", RowEvent::Choose(i)) if i < AutoRotate::ALL.len() => {
                return select_auto_rotate(store, AutoRotate::ALL[i], cx);
            }
            _ => {}
        }
        Action::None
    }
}

#[cfg(test)]
mod tests {
    use super::super::screen::tests::{env, with_cx};
    use super::*;
    use crate::geom::Rect;
    use crate::ui::theme::Theme;

    #[test]
    fn orientation_grid_targets_map_all_four_directions_and_lock_without_confirmation() {
        use super::super::screen::{
            SettingsPage,
            tests::{draw, tap},
        };
        for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
            for origin in ORIENTATIONS {
                for (i, target) in ORIENTATIONS.into_iter().enumerate() {
                    let dir = tempfile::tempdir().unwrap();
                    let store = Store::at(dir.path().join("state")).with_accelerometer(true);
                    store.set_orientation_shown(origin);
                    store
                        .update_settings(|s| {
                            s.orientation = origin;
                            s.auto_rotate = AutoRotate::All;
                        })
                        .unwrap();
                    let t = Theme::for_dpi(300);
                    let mut page = SettingsPage::new(&t, screen, store.clone(), OrientationPage::new(env(&store)));
                    let canvas = draw(&mut page, &t, screen);
                    let grid = &page.page.choices;
                    assert_eq!(grid[0].rect().y, grid[1].rect().y);
                    assert_eq!(grid[2].rect().y, grid[3].rect().y);
                    assert!(grid[0].rect().bottom() < grid[2].rect().y);
                    for (i, b) in grid.iter().enumerate() {
                        assert!(screen.contains_rect(&b.hit_rect()));
                        assert!(b.hit_rect().w >= 151 && b.hit_rect().h >= 151);
                        assert!(b.hit_rect().bottom() <= screen.bottom() - t.px(44.));
                        let reference = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
                        let label = ["Portrait", "Landscape", "Portrait\nupside down", "Landscape\nupside down"][i];
                        assert!(
                            TextRenderer::new()
                                .measure(
                                    label,
                                    reference.text(TypeRole::Label),
                                    Some((b.rect().w - reference.px(16.)) as f32)
                                )
                                .1
                                <= reference.px(34.) as f32,
                            "complete labels fit"
                        );
                        let art = page.page.previews[i].inset(t.px(2.));
                        assert!(b.rect().contains_rect(&page.page.previews[i]));
                        let ink = if b.selected { PAPER } else { INK };
                        let pixels = (art.y..art.bottom())
                            .flat_map(|y| (art.x..art.right()).map(move |x| (x, y)))
                            .filter(|(x, y)| canvas.gray_data()[(y * screen.w + x) as usize] == ink)
                            .count();
                        assert!(pixels > t.px(60.) as usize, "each option has visible art above its label");
                    }
                    let hit = page.page.choices[i].hit_rect();
                    assert!(matches!(tap(&mut page,&t,screen,hit).0, Action::Orientation(o) if o==target));
                    let saved = Store::at(dir.path().join("state")).settings();
                    assert_eq!(saved.orientation, target);
                    assert_eq!(saved.auto_rotate, AutoRotate::Off);
                }
            }
        }
    }

    #[test]
    fn viewport_art_uses_shown_direction_and_fills_the_available_grid() {
        use super::super::screen::{SettingsPage, tests::draw};
        for (current_index, current) in ORIENTATIONS.into_iter().enumerate() {
            let screen = if current.is_landscape() { Rect::new(0, 0, 1648, 1236) } else { Rect::new(0, 0, 1236, 1648) };
            let dir = tempfile::tempdir().unwrap();
            let store = Store::at(dir.path().join("state"));
            // The saved setting intentionally differs: artwork follows the
            // actual displayed orientation, including sensor-only turns.
            store.update_settings(|s| s.orientation = Orientation::Portrait).unwrap();
            store.set_orientation_shown(current);
            let before = serde_json::to_value(store.settings()).unwrap();
            let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
            let mut page = SettingsPage::new(&t, screen, store.clone(), OrientationPage::new(env(&store)));
            draw(&mut page, &t, screen);
            assert!(page.fit_errors(&t, screen).is_empty());
            assert_eq!(page.page.shown, current);
            assert_eq!(page.page.turns, std::array::from_fn(|i| (i + 4 - current_index) % 4));
            let region = page.page.region;
            let cells = &page.page.choices;
            let art = &page.page.previews;
            assert!(
                screen.bottom() - region.bottom() <= t.px(44.),
                "grid uses all body except retained guidance/insets"
            );
            assert!((cells[0].rect().x - region.x - t.px(8.)).abs() <= 1);
            assert!((region.right() - cells[3].rect().right() - t.px(8.)).abs() <= 1);
            assert!((region.bottom() - cells[3].rect().bottom() - t.px(8.)).abs() <= 1);
            assert!(cells.iter().all(|b| b.rect().w == cells[0].rect().w && b.rect().h == cells[0].rect().h));
            for (i, r) in art.iter().enumerate() {
                assert_eq!((r.w, r.h), (art[0].w, art[0].h));
                assert_eq!(r.w > r.h, current.is_landscape());
                assert!((r.w * screen.h - r.h * screen.w).abs() <= screen.w.max(screen.h));
                assert!(r.h >= t.px(if current.is_landscape() { 57. } else { 96. }), "large legible illustrations");
                assert!(r.bottom() <= cells[i].rect().bottom() - t.px(50.) + 1);
            }
            assert_eq!(serde_json::to_value(store.settings()).unwrap(), before);
        }
    }

    #[test]
    fn manual_current_orientation_disables_even_hidden_auto_rotate() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        store.update_settings(|s| s.auto_rotate = AutoRotate::All).unwrap();
        let mut page = OrientationPage::new(env(&store));
        assert_eq!(page.sections()[0].rows.len(), 1, "sensor gate hides auto-rotate only");
        let t = Theme::for_dpi(167);
        with_cx(&t, Rect::new(0, 0, 600, 800), &mut false, |cx| {
            assert!(matches!(
                page.on_row("orientation", RowEvent::Choose(0), cx),
                Action::Orientation(Orientation::Portrait)
            ));
        });
        assert_eq!(store.settings().auto_rotate, AutoRotate::Off);
    }

    #[test]
    fn sensor_choices_preserve_runtime_orientation_and_failed_saves() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data")).with_accelerometer(true);
        store.update_settings(|s| s.auto_rotate = AutoRotate::All).unwrap();
        store.set_orientation_shown(Orientation::LandscapeFlipped);
        let mut page = OrientationPage::new(env(&store));
        assert_eq!(page.sections()[0].rows.len(), 2);
        let t = Theme::for_dpi(167);
        let screen = Rect::new(0, 0, 600, 800);
        with_cx(&t, screen, &mut false, |cx| {
            assert!(matches!(page.on_row("auto_rotate", RowEvent::Choose(0), cx), Action::AutoRotate(AutoRotate::Off)));
            assert_eq!(store.settings().orientation, Orientation::LandscapeFlipped);
            for (i, mode) in AutoRotate::ALL.iter().enumerate().skip(1) {
                assert!(
                    matches!(page.on_row("auto_rotate", RowEvent::Choose(i), cx), Action::AutoRotate(m) if m == *mode)
                );
            }
        });
        let file = dir.path().join("data/settings.json");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir_all(file.join("blocked")).unwrap();
        let toast = with_cx(&t, screen, &mut false, |cx| {
            assert!(matches!(page.on_row("orientation", RowEvent::Choose(0), cx), Action::None));
        });
        assert_eq!(toast.as_deref(), Some("Couldn't save orientation"));
        assert_eq!(
            (store.settings().orientation, store.settings().auto_rotate),
            (Orientation::LandscapeFlipped, AutoRotate::All)
        );
    }

    #[test]
    fn refresh_preserves_legacy_dark_values_and_hidden_animation() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        store
            .update_settings(|s| {
                s.page_flash = 7;
                s.page_animation = true;
                s.dark_page_flash = Some(19);
            })
            .unwrap();
        let mut page = DisplayPage::new(env(&store));
        assert_eq!(page.sections()[0].rows[0].current().as_deref(), Some("Every 7"));
        assert_eq!(page.sections().len(), 1, "animation capability hides its row");
        let t = Theme::for_dpi(167);
        with_cx(&t, Rect::new(0, 0, 600, 800), &mut false, |cx| {
            page.on_row("flash", RowEvent::Choose(3), cx);
        });
        assert_eq!(
            (store.settings().page_flash, store.settings().dark_page_flash, store.settings().page_animation),
            (0, Some(19), true)
        );
    }
}
