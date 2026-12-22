//! Production Store/journal fixtures; no synthetic health flags or goal result.
use super::*;
use crate::geom::Point;
use crate::gfx::{Canvas, IconRenderer, TextRenderer};
use crate::stats::{
    aggregate::Filter,
    store::{self as files, BookRecord, Books, ReadingSession, Year},
};
const SCREEN: Rect = Rect::new(0, 0, 1236, 1648);
fn day(s: &str) -> Day {
    Day::parse(s).unwrap()
}
fn fixture() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().to_owned());
    std::fs::create_dir_all(files::dir(dir.path())).unwrap();
    let books = Books {
        extra: Default::default(),
        version: 1,
        seeded: true,
        books: [
            (
                "a".into(),
                BookRecord {
                    extra: Default::default(),
                    title: "Retained: The Original Name".into(),
                    authors: "Ada North".into(),
                    finished: false,
                    finished_dates: vec!["2026-11-30".into(), "2026-12-01".into()],
                },
            ),
            ("import".into(), BookRecord { title: "Earlier finish".into(), finished: true, ..Default::default() }),
        ]
        .into(),
    };
    crate::store::atomic(&files::dir(dir.path()).join("books.json"), &books).unwrap();
    let sessions = [("2026-11-30", 1790, 30), ("2026-12-01", 1810, 31), ("2026-12-01", 20, 1)]
        .into_iter()
        .enumerate()
        .map(|(id, (date, secs, pages))| ReadingSession {
            id: id as u64,
            book_id: "a".into(),
            date: date.into(),
            start: day(date).start(0) + 9 * 3600,
            end: day(date).start(0) + 9 * 3600 + secs,
            tz_offset_mins: 0,
            secs,
            pages,
            chars: 0,
            timed_secs: 0,
        })
        .collect();
    crate::store::atomic(&files::dir(dir.path()).join("2026.json"), &Year { version: 1, sessions }).unwrap();
    (dir, store)
}
fn screen(store: Store) -> StatsScreen {
    let t = Theme::for_dpi(300);
    let mut s = StatsScreen::new(&t, SCREEN, store, Waker::new(|| {}));
    s.start_loading(Some(day("2026-12-01")));
    while s.loading.is_some() {
        assert!(s.poll(&t, true));
    }
    s
}
fn draw(s: &mut StatsScreen, screen: Rect) {
    let mut c = Canvas::new(screen.w as u32, screen.h as u32);
    c.fill(PAPER);
    let (mut text, mut icons, mut hints) = (TextRenderer::new(), IconRenderer::default(), Vec::new());
    s.draw(&mut DrawCx::new(&mut c, &mut text, &mut icons, &Theme::for_dpi(300), &mut hints));
}
fn with_cx(f: impl FnOnce(&mut EventCx)) {
    let t = Theme::for_dpi(300);
    let mut cx = EventCx {
        theme: &t,
        screen: SCREEN,
        now: Instant::now(),
        toast: &mut None,
        forced: &mut Vec::new(),
        needs_redraw: &mut false,
        swipe: &mut None,
        battery: None,
        dark: false,
    };
    f(&mut cx);
}
#[test]
fn actual_journal_totals_buckets_finishes_and_retained_identities() {
    let (_dir, store) = fixture();
    let s = screen(store);
    assert_eq!(s.history.provenance.health, Health::Complete);
    let h = &s.history;
    let week = h.summary(h.period(Span::Week));
    assert_eq!((week.totals.secs, week.totals.pages, week.days_read, week.books_finished), (3620, 62, 2, 1));
    for (span, expected) in [(Span::Week, 3620), (Span::Month, 1830), (Span::Year, 3620), (Span::AllTime, 3620)] {
        assert_eq!(h.bars(h.period(span)).iter().map(|b| b.secs).sum::<u64>(), expected);
    }
    assert_eq!(h.summary(h.period(Span::AllTime)).books_finished, 2);
    assert_eq!(h.books(Filter::All).len(), 2);
    assert_eq!(h.books(Filter::Finished).len(), 2);
    let b = h.book("a").unwrap();
    assert_eq!((b.sessions, b.days_read), (3, 2));
    assert_eq!(b.title, "Retained: The Original Name");
    assert!(!b.finished);
    assert_eq!(h.sessions_of("import").len(), 0);
    assert_eq!(h.streaks(30).current, 2);
    assert_eq!(h.streaks(0).longest, 2);
}
#[test]
fn actual_missing_corrupt_newer_empty_and_partial_provenance() {
    let (dir, store) = fixture();
    let root = files::dir(dir.path());
    std::fs::write(root.join("2025.json"), "broken").unwrap();
    let h = History::load(dir.path(), Some(day("2026-12-01")));
    assert_eq!(h.provenance.health, Health::Partial);
    assert_eq!(h.summary(h.period(Span::AllTime)).totals.secs, 3620);
    assert!(!h.provenance.issues.is_empty());
    std::fs::remove_file(root.join("2025.json")).unwrap();
    std::fs::write(root.join("2026.json"), r#"{"version":999,"sessions":[]}"#).unwrap();
    let h = History::load(dir.path(), Some(day("2026-12-01")));
    assert_eq!(h.provenance.health, Health::Partial);
    assert_eq!(h.books(Filter::Finished).len(), 2);
    std::fs::write(root.join("books.json"), "broken").unwrap();
    assert_eq!(History::load(dir.path(), None).provenance.health, Health::Unavailable);
    crate::store::atomic(&root.join("books.json"), &Books { version: 1, ..Default::default() }).unwrap();
    crate::store::atomic(&root.join("2026.json"), &Year { version: 1, ..Default::default() }).unwrap();
    let h = History::load(dir.path(), Some(day("2026-12-01")));
    assert_eq!(h.provenance.health, Health::Complete);
    assert!(h.is_empty());
    std::fs::remove_dir_all(root).unwrap();
    assert_eq!(History::load(&store.root(), None).provenance.health, Health::Unverified);
}
#[test]
fn failed_reload_rotation_and_tab_changes_retain_snapshot_and_child_anchors() {
    let (dir, store) = fixture();
    let mut s = screen(store.clone());
    s.tab = Tab::Books;
    s.books.selected = Some("a".into());
    s.overview.picker = true;
    s.overview.goal = 525;
    draw(&mut s, SCREEN);
    let timestamp = s.history.provenance.loaded_at;
    let mut state = RelayoutState::default();
    s.relayout_state(&mut state);
    let wide = Rect::new(0, 0, 1648, 1236);
    std::fs::remove_dir_all(files::dir(dir.path())).unwrap();
    let mut rotated =
        StatsScreen::resume(&Theme::for_dpi(300), wide, store, Waker::new(|| {}), state.in_stats.as_ref().unwrap());
    assert_eq!(rotated.books.selected.as_deref(), Some("a"));
    assert_eq!(rotated.overview.goal, 525);
    assert!(rotated.has_snapshot);
    assert_eq!(rotated.history.provenance.loaded_at, timestamp);
    assert!(rotated.poll(&Theme::for_dpi(300), true));
    assert!(rotated.reload_failed);
    assert_eq!(rotated.history.provenance.loaded_at, timestamp);
    draw(&mut rotated, wide);
    rotated.tab = Tab::Calendar;
    rotated.calendar.detail = true;
    rotated.tab = Tab::Books;
    assert_eq!(rotated.books.selected.as_deref(), Some("a"));
}
#[test]
fn required_goal_write_failure_retry_and_exact_legacy_value_survive_restart() {
    let (_dir, store) = fixture();
    store.update_settings(|s| s.daily_reading_goal_mins = 525).unwrap();
    let mut s = screen(store.clone());
    assert_eq!(s.overview.goal, 525);
    store.update_settings(|s| s.stats_group_by_book = true).unwrap();
    assert_eq!(Store::at(store.root()).settings().daily_reading_goal_mins, 525);
    let path = store.root().join("settings.json");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let before = store.settings_saves();
    s.save_goal(480);
    assert_eq!(s.failed_goal, Some(480));
    assert_eq!(s.overview.goal, 480);
    assert_eq!(store.settings_saves(), before);
    assert_eq!(store.settings().daily_reading_goal_mins, 525);
    s.overview.picker = true;
    s.overview.dismiss();
    assert_eq!(s.failed_goal, Some(480), "Done/Escape is only exit");
    std::fs::remove_dir(path).unwrap();
    s.save_goal(s.failed_goal.unwrap());
    assert_eq!(s.failed_goal, None);
    assert_eq!(store.settings_saves(), before + 1);
    assert_eq!(Store::at(store.root()).settings().daily_reading_goal_mins, 480);
    use crate::ui::widgets::Step::{Less, More};
    for (value, less, more) in [(0, 0, 15), (1, 0, 15), (17, 15, 30), (479, 465, 480), (480, 465, 480), (525, 480, 525)]
    {
        assert_eq!((overview::stepped_goal(value, Less), overview::stepped_goal(value, More)), (less, more));
    }
}
#[test]
fn calendar_full_month_geometry_leap_boundaries_and_below_grid_controls() {
    let (_dir, store) = fixture();
    let mut s = screen(store);
    for (w, h, dpi) in crate::ui::fit::touch_screens() {
        let screen = Rect::new(0, 0, w, h);
        let base = Theme::for_dpi(dpi);
        s.screen = screen;
        s.place(&base);
        let t = s.theme(&base);
        for (date, rows, days) in
            [("2026-11-01", 6, 30), ("2024-02-01", 5, 29), ("2021-02-01", 4, 28), ("2026-12-01", 5, 31)]
        {
            s.calendar.month = s.history.around(Span::Month, day(date));
            s.calendar.layout(&t, s.body, screen, &s.history);
            s.calendar.check_targets(&t, &s.history);
            let value = s.calendar.capture(&s.history);
            assert_eq!(value["rows"], rows);
            let grid = value["grid"].as_array().unwrap();
            let prev = value["prev"].as_array().unwrap();
            assert!(prev[1].as_i64() >= Some(grid[1].as_i64().unwrap() + grid[3].as_i64().unwrap()));
            assert_eq!(s.history.calendar(s.calendar.month).days.len(), days);
            assert!(grid[1].as_i64().unwrap() >= s.body.y as i64);
        }
    }
}
#[test]
fn shared_pagination_keeps_independent_pages_modes_and_boundary_consumption() {
    use crate::store::PaginationSwipe;
    use crate::ui::gesture::Direction;
    let t = stats_theme(&Theme::for_dpi(300), SCREEN);
    let body = Rect::new(50, 300, 900, 300);
    let mut p = pagination::Pages::new(9);
    p.layout(body, vec![100; 19], 1, &t);
    let mut other = pagination::Pages::new(10);
    other.layout(body, vec![100; 19], 1, &t);
    for (mode, dir, moved) in [
        (PaginationSwipe::Horizontal, Direction::Left, true),
        (PaginationSwipe::Vertical, Direction::Left, false),
        (PaginationSwipe::Vertical, Direction::Up, true),
        (PaginationSwipe::Both, Direction::Up, true),
    ] {
        p.show_first(0);
        with_cx(|cx| {
            let from = Point::new(100, 350);
            p.gesture(&Gesture::Down(from), SCREEN, mode, cx);
            assert!(p.gesture(&Gesture::Swipe { dir, from, to: Point::new(10, 310) }, SCREEN, mode, cx));
        });
        assert_eq!(p.collection.displayed, if moved { 2 } else { 1 });
        assert_eq!(other.collection.displayed, 1);
    }
    p.collection.open();
    with_cx(|cx| p.text(&TextInput::Dismiss, cx));
    assert!(!p.collection.expanded, "Escape consumes the expanded bar before child Back");
    p.show_first(0);
    with_cx(|cx| {
        let from = p.list.center();
        p.gesture(&Gesture::Down(from), SCREEN, PaginationSwipe::Both, cx);
        assert!(p.gesture(
            &Gesture::Swipe { dir: Direction::Right, from, to: Point::new(1000, 350) },
            SCREEN,
            PaginationSwipe::Both,
            cx
        ));
    });
    assert_eq!(p.collection.displayed, 1);
}
#[test]
fn malformed_session_fields_are_unknown_not_confirmed_zero() {
    let (dir, _store) = fixture();
    std::fs::write(
        files::dir(dir.path()).join("2026.json"),
        r#"{"version":1,"sessions":[{"id":1,"book_id":"a","date":"2026-12-01"}]}"#,
    )
    .unwrap();
    let h = History::load(dir.path(), Some(day("2026-12-01")));
    assert_eq!(h.provenance.health, Health::Partial);
    assert!(h.provenance.issues.iter().any(|s| s.contains("missing start")));
}

#[test]
fn exceptional_rows_remain_in_the_collection_without_painting_across_navigation() {
    let t = stats_theme(&Theme::for_dpi(300), SCREEN);
    let mut pages = pagination::Pages::new(99);
    pages.layout(Rect::new(50, 300, 900, 300), vec![1000, 100], 0, &t);
    assert!(pages.rows().is_empty());
    assert_eq!(pages.ranges[0], 0..1);
    pages.show_first(1);
    assert_eq!(pages.rows().len(), 1);
}

#[test]
fn corrupt_counters_unreliable_dates_and_read_budgets_keep_source_bytes() {
    let (dir, _store) = fixture();
    let path = files::dir(dir.path()).join("2026.json");
    let mut file: Year = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    file.sessions[0].secs = u64::MAX;
    crate::store::atomic(&path, &file).unwrap();
    let before = std::fs::read(&path).unwrap();
    let h = History::load(dir.path(), Some(day("2026-12-01")));
    assert_eq!(h.provenance.health, Health::Partial);
    assert!(h.provenance.issues.iter().any(|s| s.contains("counter overflow")));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let h = History::load(dir.path(), Some(day("2026-11-01")));
    assert!(!h.provenance.clock_set);
    let large = std::fs::File::create(&path).unwrap();
    large.set_len(8 * 1024 * 1024 + 1).unwrap();
    let h = History::load(dir.path(), Some(day("2026-12-01")));
    assert_eq!(h.provenance.health, Health::Partial);
    assert!(h.provenance.issues.iter().any(|s| s.contains("budget")));
}

#[test]
fn missing_current_or_older_dated_finish_year_never_proves_zero() {
    let (dir, _) = fixture();
    let root = files::dir(dir.path());
    let h = History::load(dir.path(), Some(day("2027-01-01")));
    assert_eq!(h.provenance.health, Health::Partial);
    assert!(h.provenance.issues.iter().any(|s| s.contains("year 2027")));
    let mut books: Books = serde_json::from_slice(&std::fs::read(root.join("books.json")).unwrap()).unwrap();
    books.books.get_mut("import").unwrap().finished_dates = vec!["2025-12-31".into()];
    crate::store::atomic(&root.join("books.json"), &books).unwrap();
    let h = History::load(dir.path(), Some(day("2026-12-01")));
    assert_eq!(h.provenance.health, Health::Partial);
    assert!(h.provenance.issues.iter().any(|s| s.contains("year 2025")));
    assert_eq!(h.books(Filter::Finished).len(), 2);
}

#[test]
fn refinement_compact_periods_and_bounded_session_metrics() {
    let base = Theme::for_dpi(300);
    let t = stats_theme(&base, SCREEN);
    let mut canvas = Canvas::new(1236, 1648);
    let mut text = TextRenderer::new();
    let mut icons = IconRenderer::default();
    let mut hints = Vec::new();
    let mut cx = DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints);
    let title = "Long authoritative title ".repeat(200);
    assert_eq!(calendar::session_height(&mut cx, &title, t.px(300.), t.px(63.)), t.px(38.) + t.px(35.));
    assert_eq!(title, "Long authoritative title ".repeat(200));
    let cross = Period { span: Span::Week, first: day("2025-12-29"), last: day("2026-01-04") };
    assert_eq!(overview::period_label(cross), "29 Dec – 4 Jan 2026");
    assert_eq!(counted(1, "session", "sessions"), "1 session");
    assert_eq!(counted(19, "session", "sessions"), "19 sessions");
    assert_eq!(duration(15120), "4 h 12 min");
}

#[test]
fn goal_and_date_taps_survive_intermediate_frames() {
    for bounds in [SCREEN, Rect::new(0, 0, 1648, 1236)] {
        let (_dir, store) = fixture();
        store.update_settings(|s| s.daily_reading_goal_mins = 0).unwrap();
        let mut s = screen(store.clone());
        s.screen = bounds;
        s.place(&Theme::for_dpi(300));
        s.overview.period = s.history.period(Span::Month);
        draw(&mut s, bounds);
        let capture = |s: &mut StatsScreen, name: &str| {
            if let Ok(dir) = std::env::var("PPW5_LIST_QA") {
                let mut c = Canvas::new(bounds.w as u32, bounds.h as u32);
                c.fill(PAPER);
                s.draw(&mut DrawCx::new(
                    &mut c,
                    &mut TextRenderer::new(),
                    &mut IconRenderer::default(),
                    &Theme::for_dpi(300),
                    &mut vec![],
                ));
                crate::gfx::save_gray_png(
                    &std::path::Path::new(&dir).join(format!("{name}-{}.png", bounds.w)),
                    bounds.w as u32,
                    bounds.h as u32,
                    c.gray_data(),
                )
                .unwrap();
            }
        };
        let tap = |s: &mut StatsScreen, point| {
            with_cx(|cx| {
                cx.screen = bounds;
                s.on_gesture(Gesture::Down(point), cx);
                draw(s, bounds);
                s.on_gesture(Gesture::Tap(point), cx);
                draw(s, bounds);
            });
        };
        let p = s.overview.change_rect.center();
        tap(&mut s, p);
        assert!(s.overview.picker);
        let (minus, _, plus) = s.overview.stepper.parts();
        for (target, expected) in [(minus, 0), (plus, 15), (minus, 0), (plus, 15)] {
            tap(&mut s, target.center());
            assert_eq!(Store::at(store.root()).settings().daily_reading_goal_mins, expected);
        }
        capture(&mut s, "goal");
        let done = s.overview.done_rect.center();
        tap(&mut s, done);
        assert!(!s.overview.picker);
        for tab in [Tab::Overview, Tab::Calendar] {
            s.tab = tab;
            draw(&mut s, bounds);
            capture(&mut s, if tab == Tab::Overview { "overview" } else { "calendar" });
            for (forward, month) in [(true, 12), (false, 11), (false, 11), (true, 12)] {
                let (prev, next, period) = if tab == Tab::Overview {
                    (&s.overview.prev, &s.overview.next, s.overview.period)
                } else {
                    (&s.calendar.prev, &s.calendar.next, s.calendar.month)
                };
                assert_eq!(prev.enabled, period.first == day("2026-12-01"));
                assert_ne!(prev.enabled, next.enabled);
                let p = if forward { next } else { prev }.rect().center();
                tap(&mut s, p);
                let after = if tab == Tab::Overview { s.overview.period } else { s.calendar.month };
                assert_eq!(after.first, day(&format!("2026-{month}-01")));
            }
        }
    }
}
