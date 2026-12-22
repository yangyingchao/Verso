//! Relayouts on rotation, font and color changes, failed saves, and idle
//! layout steps.

use super::*;

#[test]
fn turning_the_screen_saves_and_rebuilds_the_screens_at_the_new_size() {
    struct Turns(Rc<Cell<usize>>);
    impl Screen for Turns {
        fn draw(&mut self, _: &mut DrawCx) {}
        fn on_gesture(&mut self, g: Gesture, _: &mut EventCx) -> Action {
            if matches!(g, Gesture::Tap(_)) { Action::Orientation(Orientation::Landscape) } else { Action::None }
        }
        fn on_quit(&mut self) -> anyhow::Result<()> {
            self.0.set(self.0.get() + 1);
            Ok(())
        }
    }
    let saves = Rc::new(Cell::new(0));
    let info =
        DeviceInfo { name: "test".into(), width: 600, height: 800, dpi: 150, color: crate::gfx::ColorMode::Gray8 };
    let mut app = App::new(&info, Theme::for_dpi(150), Box::new(Turns(saves.clone())));
    app.frame();
    tap(&mut app, crate::geom::Point::new(300, 400));
    assert_eq!(app.prepare_orientation(), Some((Orientation::Landscape, RelayoutState::default())));
    assert!(app.prepare_orientation().is_none());
    assert_eq!(saves.get(), 1, "positions are saved before the screens are rebuilt");
    let turned = DeviceInfo { width: 800, height: 600, ..info };
    app.relayout(&turned, Orientation::Landscape, |_, rect| {
        assert_eq!(rect, Rect::new(0, 0, 800, 600));
        vec![Box::new(Turns(saves.clone())), Box::new(Turns(saves.clone()))]
    });
    assert_eq!(app.stack.len(), 2);
    assert_eq!(app.canvas.bounds(), Rect::new(0, 0, 800, 600));
    assert_eq!(app.frame(), vec![Update { rect: Rect::new(0, 0, 800, 600), mode: RefreshMode::Full }]);
}

#[test]
fn an_interface_font_change_saves_and_rebuilds_the_screens_at_the_same_size() {
    struct Picks(Rc<Cell<usize>>);
    impl Screen for Picks {
        fn draw(&mut self, _: &mut DrawCx) {}
        fn on_gesture(&mut self, g: Gesture, _: &mut EventCx) -> Action {
            if matches!(g, Gesture::Tap(_)) { Action::UiFont(None) } else { Action::None }
        }
        fn on_quit(&mut self) -> anyhow::Result<()> {
            self.0.set(self.0.get() + 1);
            Ok(())
        }
    }
    let saves = Rc::new(Cell::new(0));
    let info =
        DeviceInfo { name: "test".into(), width: 600, height: 800, dpi: 150, color: crate::gfx::ColorMode::Gray8 };
    let mut app = App::new(&info, Theme::for_dpi(150), Box::new(Picks(saves.clone())));
    app.frame();
    tap(&mut app, crate::geom::Point::new(300, 400));
    assert_eq!(app.prepare_orientation(), None, "the screen doesn't turn");
    assert_eq!(app.prepare_rebuild(), Some(RelayoutState::default()));
    assert!(app.prepare_rebuild().is_none());
    assert_eq!(saves.get(), 1, "positions are saved before the screens are rebuilt");
    app.rebuild(|_, rect, kept| {
        assert_eq!(rect, Rect::new(0, 0, 600, 800));
        assert!(kept.is_none(), "no book open");
        vec![Box::new(Picks(saves.clone()))]
    });
    assert_eq!(app.frame(), vec![Update { rect: Rect::new(0, 0, 600, 800), mode: RefreshMode::Full }]);
}

#[test]
fn choosing_interface_font_returns_to_category_without_losing_search_or_reader_snapshot() {
    use crate::screens::settings::{Env, PageId, SettingsScreen};
    use crate::store::{Store, UiFont};
    use std::sync::{Arc, Mutex};

    struct ReaderSnapshot(Rc<Cell<usize>>);
    impl Screen for ReaderSnapshot {
        fn draw(&mut self, _: &mut DrawCx) {}
        fn on_gesture(&mut self, _: Gesture, _: &mut EventCx) -> Action {
            Action::None
        }
        fn relayout_state(&self, state: &mut RelayoutState) {
            state.open_book = Some("active-book".into());
            state.book_generation = 19;
            state.reader_menu = true;
            state.reader_advanced_typography = Some((crate::document::TextShaping::Light, true));
        }
        fn on_quit(&mut self) -> anyhow::Result<()> {
            self.0.set(self.0.get() + 1);
            Ok(())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("data")).with_fonts(Arc::new(Mutex::new(Some(vec![]))));
    store
        .update_settings(|settings| {
            settings.ui_font = Some(UiFont { name: "Intended".into(), file: "/fonts/intended.ttf".into() })
        })
        .unwrap();
    let waker = crate::platform::Waker::new(|| {});
    let net = Arc::new(crate::screens::top_drawer::DrawerWorker::new(
        Arc::new(crate::screens::top_drawer::DeviceNet),
        store.wifi(),
        waker.clone(),
    ));
    let env = Env { store: store.clone(), waker, net, open_book: Some("active-book".into()) };
    let info =
        DeviceInfo { name: "test".into(), width: 1272, height: 1696, dpi: 300, color: crate::gfx::ColorMode::Gray8 };
    let theme = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, info.width as i32, info.height as i32);
    let saves = Rc::new(Cell::new(0));
    let mut app = App::new(&info, theme.clone(), Box::new(ReaderSnapshot(saves.clone())));
    let settings = vec![
        SettingsScreen::List,
        SettingsScreen::SearchState { query: "interface font".into(), first: 0 },
        SettingsScreen::PageState { id: PageId::Display, page: 1, focus: Some("ui_font") },
        SettingsScreen::PageState { id: PageId::InterfaceFont, page: 1, focus: None },
    ];
    app.stack.extend(crate::screens::settings::rebuild(&settings, &theme, screen, &env));
    let before = app.relayout_state();
    app.frame();
    let reference = theme.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
    tap(&mut app, Point::new(reference.px(80.), reference.px(98.)));
    assert_eq!(store.settings().ui_font, None, "production Inter row acknowledges the save");
    assert_eq!(app.stack.last().unwrap().name(), PageId::Display.title());
    let prepared = app.prepare_rebuild().expect("acknowledged font action rebuilds the interface");
    assert_eq!(prepared, RelayoutState { settings: settings[..3].to_vec(), ..before });
    assert_eq!(saves.get(), 1, "the underlying Reader saves once at the existing rebuild barrier");
}

#[test]
fn a_color_device_draws_on_a_color_canvas_through_relayout() {
    struct Square;
    impl Screen for Square {
        fn draw(&mut self, cx: &mut DrawCx) {
            cx.canvas.fill_rect(Rect::new(0, 0, 40, 40), 0);
        }
        fn on_gesture(&mut self, _: Gesture, _: &mut EventCx) -> Action {
            Action::None
        }
    }
    use crate::gfx::ColorMode::Color32;
    let info = DeviceInfo { name: "test".into(), width: 600, height: 800, dpi: 150, color: Color32 };
    let mut app = App::new(&info, Theme::for_dpi(150), Box::new(Square));
    app.set_dark(true);
    assert_eq!(app.canvas.mode(), Color32);
    assert!(app.canvas.is_dark());
    assert!(!app.frame().is_empty());
    assert_eq!(app.canvas.raw()[..4], [0, 0, 0, 255]);
    app.relayout(&DeviceInfo { width: 800, height: 600, ..info }, Orientation::Landscape, |_, _| {
        vec![Box::new(Square)]
    });
    assert_eq!((app.canvas.mode(), app.canvas.raw().len()), (Color32, 800 * 600 * 4));
    assert!(app.canvas.is_dark(), "dark polarity carries across relayout");
    assert_eq!(app.frame(), vec![Update { rect: Rect::new(0, 0, 800, 600), mode: RefreshMode::Full }]);
}

#[test]
fn failed_relayout_save_keeps_orientation_pending_until_retry_succeeds() {
    struct FailsOnce(bool);
    impl Screen for FailsOnce {
        fn draw(&mut self, _: &mut DrawCx) {}
        fn on_gesture(&mut self, _: Gesture, _: &mut EventCx) -> Action {
            Action::None
        }
        fn on_quit(&mut self) -> anyhow::Result<()> {
            anyhow::ensure!(std::mem::replace(&mut self.0, true), "Couldn't save your place");
            Ok(())
        }
    }
    let info =
        DeviceInfo { name: "test".into(), width: 600, height: 800, dpi: 150, color: crate::gfx::ColorMode::Gray8 };
    let mut app = App::new(&info, Theme::for_dpi(150), Box::new(FailsOnce(false)));
    app.orientation_request = Some(Orientation::Landscape);
    app.frame();

    assert!(app.prepare_orientation().is_none());
    assert_eq!(app.orientation_request, Some(Orientation::Landscape));
    assert_eq!(app.orientation, Orientation::Portrait);
    assert_eq!(app.canvas.bounds(), Rect::new(0, 0, 600, 800));
    assert!(app.toast.is_some());
    assert!(!app.frame().is_empty(), "the save error must be visible");
    assert!(app.prepare_orientation().is_none(), "no retry until the next touch ends");
    app.on_gesture(Gesture::Cancel(crate::geom::Point::default()));
    assert_eq!(app.prepare_orientation().map(|(o, _)| o), Some(Orientation::Landscape));
    assert!(app.prepare_orientation().is_none(), "a successful preparation consumes the request once");
}
#[test]
fn idle_layout_runs_one_step_per_turn_and_redraws_only_visible_progress() {
    struct LayoutScreen {
        remaining: Rc<Cell<usize>>,
    }
    impl Screen for LayoutScreen {
        fn draw(&mut self, cx: &mut DrawCx) {
            cx.fill(Rect::new(0, 0, 20, 20), crate::ui::theme::INK);
        }
        fn on_gesture(&mut self, _: Gesture, _: &mut EventCx) -> Action {
            Action::None
        }
        fn has_idle_work(&self) -> bool {
            self.remaining.get() > 0
        }
        fn on_idle(&mut self, _: &mut TextRenderer) -> bool {
            self.remaining.set(self.remaining.get() - 1);
            self.remaining.get() == 0
        }
    }
    let remaining = Rc::new(Cell::new(3));
    let info =
        DeviceInfo { name: "test".into(), width: 600, height: 800, dpi: 150, color: crate::gfx::ColorMode::Gray8 };
    let mut app = App::new(&info, Theme::for_dpi(150), Box::new(LayoutScreen { remaining: remaining.clone() }));
    assert!(!app.frame().is_empty());
    assert_eq!(remaining.get(), 3, "present the initial frame before more layout");
    assert!(app.deadline().is_some());
    app.on_tick(Instant::now());
    assert_eq!(remaining.get(), 2);
    assert!(app.frame().is_empty(), "cache-only progress needs no drawing");
    app.needs_redraw = true;
    app.on_tick(Instant::now());
    assert_eq!(remaining.get(), 2, "a pending redraw (e.g. a page turn) is drawn before more layout");
    app.frame();
    assert!(!app.needs_redraw);
    app.on_sleep();
    assert!(app.deadline().is_none());
    app.on_tick(Instant::now());
    assert_eq!(remaining.get(), 2);
    app.on_wake();
    app.frame();
    app.on_tick(Instant::now());
    assert_eq!(remaining.get(), 1);
    app.frame();
    app.on_tick(Instant::now());
    assert_eq!(remaining.get(), 0);
    assert!(app.needs_redraw, "completion changes the page counter");
    // Wake's separate delayed repaint may still have a deadline.
    app.on_tick(Instant::now() + Duration::from_secs(2));
    assert!(app.deadline().is_none(), "finished layout stops waking the event loop");
}

#[test]
fn a_host_can_defer_rebuild_without_saving_or_discarding_its_draft() {
    struct Editor {
        ready: Rc<Cell<bool>>,
        saves: Rc<Cell<usize>>,
    }
    impl Screen for Editor {
        fn draw(&mut self, _: &mut DrawCx) {}
        fn on_gesture(&mut self, _: Gesture, _: &mut EventCx) -> Action {
            Action::None
        }
        fn can_relayout(&self) -> bool {
            self.ready.get()
        }
        fn on_quit(&mut self) -> anyhow::Result<()> {
            self.saves.set(self.saves.get() + 1);
            Ok(())
        }
    }
    let ready = Rc::new(Cell::new(false));
    let saves = Rc::new(Cell::new(0));
    let info =
        DeviceInfo { name: "test".into(), width: 600, height: 800, dpi: 167, color: crate::gfx::ColorMode::Gray8 };
    let mut app = App::new(&info, Theme::for_dpi(167), Box::new(Editor { ready: ready.clone(), saves: saves.clone() }));
    app.orientation_request = Some(Orientation::Landscape);
    app.ui_font_request = Some(None);
    assert!(app.prepare_orientation().is_none());
    assert!(app.prepare_rebuild().is_none());
    assert_eq!(saves.get(), 0);
    ready.set(true);
    app.on_gesture(Gesture::Down(Point::new(10, 10)));
    assert!(app.prepare_orientation().is_none(), "a held gesture can't act in a rebuilt screen");
    app.on_gesture(Gesture::Cancel(Point::new(10, 10)));
    assert!(app.prepare_orientation().is_some(), "deferral doesn't permanently block retry");
    assert_eq!(saves.get(), 1);
}

#[test]
fn active_recovery_suppresses_late_notice_and_relayout_duplicates_without_acknowledging_it() {
    struct RecoveryOwner {
        active: Rc<Cell<bool>>,
        taps: Rc<Cell<usize>>,
    }
    impl Screen for RecoveryOwner {
        fn draw(&mut self, cx: &mut DrawCx) {
            cx.canvas.fill(119);
        }
        fn owns_save_recovery(&self) -> bool {
            self.active.get()
        }
        fn on_relayout(&mut self) -> anyhow::Result<()> {
            self.active.set(true);
            anyhow::bail!("required write failed")
        }
        fn on_gesture(&mut self, g: Gesture, _: &mut EventCx) -> Action {
            if matches!(g, Gesture::Tap(_)) {
                self.taps.set(self.taps.get() + 1);
            }
            Action::None
        }
    }
    let mut app = book_app(false);
    let active = Rc::new(Cell::new(false));
    let taps = Rc::new(Cell::new(0));
    app.stack = vec![Box::new(RecoveryOwner { active: active.clone(), taps: taps.clone() })];
    assert!(!app.prepare_relayout());
    assert!(app.toast.is_none());
    app.toast = Some(Toast::new("independent completed report", None, Instant::now()));
    app.on_background();
    app.frame();
    assert!(app.canvas.gray_data().iter().all(|&p| p == 119), "late toast never paints over recovery");
    tap(&mut app, Point::new(300, 700));
    assert_eq!(taps.get(), 1);
    assert!(app.toast.is_some());
    app.on_tick(Instant::now() + Duration::from_secs(20));
    assert!(app.toast.is_some(), "suspension is not acknowledgement");
    active.set(false);
    app.on_background();
    app.refresh_all(RefreshMode::Ui);
    app.frame();
    assert!(app.canvas.gray_data().iter().any(|&p| p != 119));
}

#[test]
fn covered_required_save_owner_is_presented_without_dropping_the_top_draft() {
    struct Lower {
        active: bool,
        taps: Rc<Cell<usize>>,
    }
    impl Screen for Lower {
        fn draw(&mut self, cx: &mut DrawCx) {
            cx.canvas.fill(119);
        }
        fn owns_save_recovery(&self) -> bool {
            self.active
        }
        fn on_relayout(&mut self) -> anyhow::Result<()> {
            self.active = true;
            anyhow::bail!("required save failed")
        }
        fn on_key(&mut self, _: KeyAction, _: &mut EventCx) -> Action {
            self.taps.set(self.taps.get() + 10);
            Action::None
        }
        fn on_gesture(&mut self, g: Gesture, _: &mut EventCx) -> Action {
            if matches!(g, Gesture::Tap(_)) {
                self.taps.set(self.taps.get() + 1);
            }
            Action::None
        }
    }
    let mut app = book_app(false);
    let lower = Rc::new(Cell::new(0));
    app.stack.insert(0, Box::new(Lower { active: false, taps: lower.clone() }));
    assert!(!app.prepare_relayout());
    assert_eq!(app.stack.len(), 2);
    app.refresh_all(RefreshMode::Ui);
    app.frame();
    assert!(app.canvas.gray_data().iter().all(|&p| p == 119));
    tap(&mut app, Point::new(300, 400));
    assert_eq!(lower.get(), 1);
    let view = crate::ui::widgets::recovery::Recovery::new(
        app.canvas.bounds(),
        &app.theme,
        &mut app.text,
        "Connection failed",
        "Review Connections and retry.",
        0,
        "Later",
    )
    .unwrap();
    app.connection_recovery = Some((99, view));
    app.on_key(KeyAction::PageNext, true);
    assert_eq!(lower.get(), 11, "a deferred connection report cannot steal the presented recovery owner keyboard");
    assert_eq!(app.stack.len(), 2);
}

#[test]
fn unreadable_terminal_notice_retains_owner_until_region_is_presentable() {
    struct Region(Rc<Cell<bool>>);
    impl Screen for Region {
        fn draw(&mut self, cx: &mut DrawCx) {
            cx.canvas.fill(crate::ui::theme::PAPER);
        }
        fn notice_area(&self, screen: Rect, _: &Theme) -> Rect {
            if self.0.get() { screen } else { Rect { h: 1, ..screen } }
        }
        fn on_gesture(&mut self, _: Gesture, _: &mut EventCx) -> Action {
            Action::None
        }
    }
    let expanded = Rc::new(Cell::new(false));
    let mut app = book_app(false);
    app.stack = vec![Box::new(Region(expanded.clone()))];
    app.terminal_notice = Some((true, Toast::new("Independent confirmed result", None, Instant::now())));
    app.frame();
    assert!(app.notice_fit_suspended && app.toast_rect.is_empty());
    app.on_tick(Instant::now() + Duration::from_secs(10));
    assert!(app.terminal_notice.is_some(), "an unreadable independent result cannot expire");
    expanded.set(true);
    app.needs_redraw = true;
    app.frame();
    assert!(!app.notice_fit_suspended && !app.toast_rect.is_empty());
    let due = app.terminal_notice.as_ref().unwrap().1.until;
    assert!(due >= Instant::now() + Duration::from_secs(2));
    app.on_tick(due + Duration::from_millis(1));
    assert!(app.terminal_notice.is_none(), "presented result keeps normal brief expiry");
}
