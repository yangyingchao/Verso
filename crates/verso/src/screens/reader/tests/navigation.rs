//! I3.3: presented origins, latest replies, layout-bound drafts and menu geometry.
use super::*;
use crate::platform::TextInput;

fn opened(name: &str) -> (Reader, std::sync::mpsc::Receiver<Command>) {
    let (mut r, commands) = test_reader(name);
    r.pages = 40;
    r.layout = LayoutState::Idle { trying: false };
    r.page_map_generation = 1;
    r.shown = Some(test_page(1, 3));
    r.target = 3;
    r.after_present();
    (r, commands)
}
fn jump_id(commands: &std::sync::mpsc::Receiver<Command>) -> u64 {
    commands
        .try_iter()
        .filter_map(|c| if let Command::Position { jump, .. } = c { Some(jump) } else { None })
        .last()
        .expect("position request")
}
fn menu_rects(r: &mut Reader, t: &Theme) -> [Rect; 3] {
    draw_reader(r, t);
    if let Overlay::Menu(m) = &r.overlay { m.navigation_rects() } else { panic!("menu expected") }
}

#[test]
fn one_presented_origin_survives_turns_failed_return_and_clears_only_after_matching_presentation() {
    let t = Theme::for_dpi(150);
    let (mut r, commands) = opened("i33-return");
    test_cx(&t, |cx| {
        r.jump_away(None, Position("destination".into()), cx);
        let old = jump_id(&commands);
        r.jump_away(None, Position("newest".into()), cx);
        let new = jump_id(&commands);
        r.receive(Reply::JumpFailed { generation: 1, jump: old, message: "obsolete".into() }, cx);
        assert_eq!(r.jump, new);
        r.receive(Reply::Jumped { jump: old, page: test_page(1, 9) }, cx);
        assert_eq!(r.shown.as_ref().unwrap().number, 3);
        r.receive(Reply::Jumped { jump: new, page: test_page(1, 12) }, cx);
        assert_eq!(r.back.as_ref().unwrap().position.0, "page-3");
        // A further ordinary page turn preserves this exploration origin.
        r.go_to(13, true, cx);
        r.receive(Reply::Page(test_page(1, 13)), cx);
        r.after_present();
        assert_eq!(r.back.as_ref().unwrap().page, 3);
        r.go_back(cx);
        let failed = jump_id(&commands);
        r.receive(Reply::JumpFailed { generation: 1, jump: failed, message: "unavailable".into() }, cx);
        assert_eq!(r.shown.as_ref().unwrap().number, 13);
        assert!(r.back.is_some());
        r.go_back(cx);
        let retry = jump_id(&commands);
        r.receive(Reply::JumpFailed { generation: 1, jump: failed, message: "late failure".into() }, cx);
        assert_eq!(r.jump, retry);
        r.receive(Reply::Jumped { jump: retry, page: test_page(1, 3) }, cx);
        assert!(r.back.is_some(), "rendering is not presentation");
        // A newer request before presentation must not clear the retained origin.
        r.jump_away_to_page(20, cx);
        assert_eq!(
            r.shown.as_ref().unwrap().number,
            13,
            "keep the last actually presented raster while the newer request waits"
        );
        assert_eq!(r.anchor.0, "page-13");
        r.after_present();
        assert!(r.back.is_some());
        r.go_back(cx);
        let matching = jump_id(&commands);
        *cx.needs_redraw = false;
        r.receive(Reply::Jumped { jump: matching, page: test_page(1, 3) }, cx);
        assert!(*cx.needs_redraw, "an already-shown Return destination still confirms a presentation");
        r.after_present();
        assert!(r.back.is_none());
    });
}

#[test]
fn numeric_drafts_reject_invalid_and_changed_identity_without_changing_the_presented_page() {
    let t = Theme::for_dpi(150);
    let (mut r, commands) = opened("i33-numeric");
    r.settings.page_numbers = Some(crate::page_layout::PageNumbers::Book);
    r.page_map.entries.push(crate::document::PageMapEntry { page: 3, label: "Page iv–v".into() });
    r.open_menu(&t);
    let number = menu_rects(&mut r, &t)[0].center();
    tap_at(&mut r, &t, number);
    assert!(!r.allows_top_drawer());
    for draft in ["", "0", "41", "iv", "1–2", "2.5", "18446744073709551616"] {
        test_cx(&t, |cx| {
            assert!(r.on_text_input(&TextInput::Clear, cx));
            r.on_text_input(&TextInput::Insert(draft.into()), cx);
            r.on_text_input(&TextInput::Submit, cx);
        });
        assert_eq!(r.target, 3);
        assert!(matches!(&r.overlay, Overlay::Menu(m) if m.editing()));
    }
    test_cx(&t, |cx| {
        r.on_text_input(&TextInput::Clear, cx);
        r.on_text_input(&TextInput::Insert("20".into()), cx);
        r.cache.reset(2);
        r.page_map_generation = 2;
        r.on_text_input(&TextInput::Submit, cx);
        assert_eq!(r.target, 3, "stale draft cannot be reinterpreted");
        r.on_text_input(&TextInput::Insert("8".into()), cx);
        r.error = Some("layout failed".into());
        r.on_text_input(&TextInput::Submit, cx);
        assert_eq!(r.target, 3, "a failed layout has no trustworthy current bounds");
        r.error = None;
        r.on_text_input(&TextInput::Submit, cx);
        assert_eq!(r.target, 7, "Book preference never changes numeric Screen addressing");
        assert_eq!(r.shown.as_ref().unwrap().number, 3);
        r.receive(Reply::PageFailed { generation: 2, number: 7, part: 0, message: "failed page".into() }, cx);
        assert_eq!(r.target, 3);
        assert_eq!(r.back.as_ref().unwrap().page, 3);
    });
    assert!(commands.try_iter().any(|c| matches!(c, Command::Page { generation: 2, number: 7, .. })));
}

#[test]
fn return_projection_and_rotation_keep_only_the_document_anchor_and_invalidate_numeric_input() {
    let t = Theme::for_dpi(150);
    let (mut r, commands) = opened("i33-remap");
    test_cx(&t, |cx| r.jump_away_to_page(20, cx));
    r.cache.reset(2);
    r.page_map_generation = 2;
    assert_eq!(r.back_label(), "Return");
    r.resolve_return();
    let request = commands
        .try_iter()
        .find_map(|c| {
            if let Command::Locate { request, position } = c {
                assert_eq!(position.0, "page-3");
                Some(request)
            } else {
                None
            }
        })
        .unwrap();
    test_cx(&t, |cx| r.receive(Reply::Located { request, found: Some((8, 1200)) }, cx));
    assert_eq!(r.back_label(), "p. 9");
    r.open_menu(&t);
    let number = menu_rects(&mut r, &t)[0].center();
    tap_at(&mut r, &t, number);
    let resume = r.navigation_resume().unwrap();
    assert!(resume.editing);
    let (mut rotated, _) = opened("i33-rotated");
    rotated.screen = Rect::new(0, 0, 800, 600);
    rotated.cache.reset(3);
    rotated.page_map_generation = 3;
    rotated.open_menu(&t);
    rotated.restore_navigation(Some(&resume));
    assert_eq!(rotated.back.as_ref().unwrap().position, resume.origin.unwrap());
    assert_eq!(rotated.back_label(), "Return");
    test_cx(&t, |cx| {
        rotated.on_text_input(&TextInput::Submit, cx);
        assert_eq!(rotated.target, 3, "rotation requires fresh input");
        rotated.on_text_input(&TextInput::Dismiss, cx);
    });
    assert!(rotated.menu_open());
    assert!(matches!(&rotated.overlay, Overlay::Menu(m) if !m.editing()));
}

#[test]
fn inline_return_keeps_the_panel_fixed_and_keyboard_dismissal_cannot_click_through() {
    let t = Theme::for_dpi(150);
    let (mut r, _) = opened("i33-menu-geometry");
    r.open_menu(&t);
    let number = menu_rects(&mut r, &t)[0].center();
    let absent = if let Overlay::Menu(m) = &r.overlay { m.panel() } else { unreachable!() };
    tap_at(&mut r, &t, number);
    let outside = crate::geom::Point::new(8, 100);
    tap_at(&mut r, &t, outside);
    assert!(matches!(&r.overlay, Overlay::Menu(m) if !m.editing()));
    assert_eq!(r.target, 3);
    test_cx(&t, |cx| r.jump_away_to_page(20, cx));
    let active = menu_rects(&mut r, &t);
    let panel = if let Overlay::Menu(m) = &r.overlay { m.panel() } else { unreachable!() };
    assert_eq!(panel, absent);
    assert_eq!(number, active[0].center());
    tap_at(&mut r, &t, active[2].center());
    assert!(r.back.is_none());
    assert_eq!(r.target, 20, "X only discards the origin");
    menu_rects(&mut r, &t);
    assert_eq!(if let Overlay::Menu(m) = &r.overlay { m.panel() } else { unreachable!() }, absent);
}

#[test]
fn exploration_origin_comes_from_presentation_and_never_a_preview_or_unpresented_render() {
    let t = Theme::for_dpi(150);
    let (mut r, _) = opened("i33-presented-origin");
    test_cx(&t, |cx| {
        r.target = 5;
        r.display(test_page(1, 5), cx); // Has not reached after_present.
        r.jump_away_to_page(10, cx);
        assert_eq!(r.back.as_ref().unwrap().page, 3);
        r.clear_return();
        r.bars.pages_stale = true;
        r.shown = Some(test_page(2, 100));
        r.after_present();
        assert_eq!(r.here().unwrap().page, 3);
    });
}

#[test]
fn speed_sampling_waits_for_presentation_and_skipped_renders_are_not_timed() {
    let t = Theme::for_dpi(150);
    let (mut r, _) = opened("i33-speed-presentation");
    let start = Instant::now();
    r.bars.sampler.shown(start, Some(1800), Turn::Jump);
    at(start + Duration::from_secs(30), &t, |cx| {
        r.bars.stepping = true;
        r.target = 4;
        r.display(text_page(4), cx);
        assert_eq!(r.bars.speed.samples, 0, "rendering cannot count as reading");
        r.bars.stepping = true;
        r.target = 5;
        r.display(text_page(5), cx);
    });
    r.navigation_presented_at(start + Duration::from_secs(30));
    assert_eq!(r.bars.speed.samples, 0, "unpresented page 4 was skipped");
    at(start + Duration::from_secs(60), &t, |cx| {
        r.bars.stepping = true;
        r.target = 6;
        r.display(text_page(6), cx);
        assert_eq!(r.bars.speed.samples, 0);
    });
    r.navigation_presented_at(start + Duration::from_secs(60));
    assert_eq!(r.bars.speed.samples, 1);
}

#[test]
fn dismissing_return_cancels_its_pending_request_without_moving_the_page() {
    let t = Theme::for_dpi(150);
    let (mut r, commands) = opened("i33-return-dismiss");
    test_cx(&t, |cx| {
        r.jump_away_to_page(20, cx);
        r.receive(Reply::Page(test_page(1, 20)), cx);
        r.after_present();
        r.go_back(cx);
        let cancelled = jump_id(&commands);
        r.clear_return();
        r.receive(Reply::Jumped { jump: cancelled, page: test_page(1, 3) }, cx);
        assert_eq!(r.shown.as_ref().unwrap().number, 20);
        assert!(r.back.is_none());
    });
}

#[test]
fn pending_full_save_never_saves_or_finishes_a_replacing_preview() {
    let t = Theme::for_dpi(150);
    let (mut r, _) = opened("i33-preview-save-race");
    r.save_pending = true;
    r.after_present();
    r.flush_position().unwrap();
    assert_eq!(r.store.book("book").position.0, "page-3");
    r.save_pending = true; // A different full render has not reached the screen yet.
    r.cache.reset(2);
    r.shown = Some(test_page(2, 39));
    r.bars.pages_stale = true;
    r.page_status = Some(paging::PageStatus::TurnedForward);
    r.after_present();
    r.flush_position().unwrap();
    assert_eq!(r.store.book("book").position.0, "page-3");
    assert!(!r.finished);
    assert_eq!(r.here().unwrap().page, 3);
    // Full fallback while trying Text has complete page numbers but is still a preview.
    r.bars.pages_stale = false;
    r.text(&t);
    r.after_present();
    r.flush_position().unwrap();
    assert_eq!(r.store.book("book").position.0, "page-3");
    assert!(!r.finished);
    assert_eq!(r.here().unwrap().page, 3);
    remove_store("i33-preview-save-race");
}

#[test]
fn return_waits_for_a_matching_page_that_can_actually_draw_in_the_current_polarity() {
    let t = Theme::for_dpi(150);
    let (mut r, commands) = opened("i33-return-polarity");
    test_cx(&t, |cx| {
        r.jump_away_to_page(20, cx);
        r.receive(Reply::Page(test_page(1, 20)), cx);
        r.after_present();
        r.dark = true;
        r.go_back(cx);
        let jump = jump_id(&commands);
        r.receive(Reply::Jumped { jump, page: test_page(1, 3) }, cx);
        r.after_present();
        assert!(r.back.is_some(), "a light raster cannot confirm a dark presentation");
        assert_eq!(r.here().unwrap().page, 20);
        let mut dark = (*test_page(1, 3)).clone();
        dark.dark = true;
        r.receive(Reply::Page(Arc::new(dark)), cx);
        r.after_present();
        assert!(r.back.is_none());
    });
}

#[test]
fn repeated_chapter_taps_keep_the_first_return_origin() {
    let t = Theme::for_dpi(150);
    let (mut r, commands) = opened("chapter-repeat");
    r.toc = [0, 10, 20, 30]
        .into_iter()
        .map(|page| TocEntry {
            page,
            position: Position(format!("chapter-{page}")),
            title: format!("Chapter {page}"),
            level: 1,
            y: None,
        })
        .collect();
    r.open_menu(&t);
    draw_reader(&mut r, &t);
    let Overlay::Menu(menu) = &r.overlay else { unreachable!() };
    let y = menu.progress.rect().center().y;
    for (x, destination) in [(560, 10), (560, 20), (560, 30), (40, 20), (40, 10), (40, 0)] {
        tap_at(&mut r, &t, crate::geom::Point::new(x, y));
        let jump = jump_id(&commands);
        assert_eq!(r.target, destination);
        test_cx(&t, |cx| r.receive(Reply::Jumped { jump, page: test_page(1, destination) }, cx));
        draw_reader(&mut r, &t);
        r.after_present();
        assert_eq!(r.back.as_ref().unwrap().page, 3);
    }
    let back = menu_rects(&mut r, &t)[1].center();
    tap_at(&mut r, &t, back);
    assert!(r.returning);
}

#[test]
fn menu_arrows_seek_toc_anchors_and_disable_missing_or_stale_destinations() {
    let t = Theme::for_dpi(150);
    for (page, target, stale, previous, next) in [
        (0, 0, false, None, Some(10)),
        (10, 10, false, Some(0), Some(30)),
        (39, 39, false, Some(30), None),
        (10, 10, true, None, None),
        (3, 20, false, Some(0), Some(10)), // A pending slider target is not the reading page.
    ] {
        for (forward, expected) in [(false, previous), (true, next)] {
            let (mut r, commands) = opened(&format!("i34-chapter-{page}-{stale}-{forward}"));
            r.toc = [0, 10, 30]
                .into_iter()
                .map(|p| TocEntry {
                    page: p,
                    position: Position(format!("chapter-{p}")),
                    title: format!("Chapter {p}"),
                    level: 1,
                    y: None,
                })
                .collect();
            r.target = target;
            r.shown = Some(test_page(1, page));
            r.bars.pages_stale = stale;
            r.open_menu(&t);
            draw_reader(&mut r, &t);
            tap_at(&mut r, &t, crate::geom::Point::new(if forward { 560 } else { 40 }, 680));
            let destinations: Vec<_> = commands
                .try_iter()
                .filter_map(|c| match c {
                    Command::Position { position, .. } => Some(position.0),
                    _ => None,
                })
                .collect();
            assert_eq!(
                destinations,
                expected.map(|p| vec![format!("chapter-{p}")]).unwrap_or_default(),
                "page={page}, stale={stale}, forward={forward}"
            );
        }
    }
}

/// A slow physical lift is Cancel, even after the inactivity request has landed.
#[test]
fn slow_slider_lift_reconciles_the_whole_menu_with_the_presented_page() {
    use crate::platform::{Touch, TouchPhase};
    use crate::ui::gesture::{GestureConfig, GestureDetector};
    let t = Theme::for_dpi(150);
    for reply_before_lift in [true, false] {
        let (mut r, _) = opened(&format!("i3pr-slow-{reply_before_lift}"));
        r.pages = 102;
        r.target = 25;
        r.shown = Some(test_page(1, 25));
        r.after_present();
        r.toc = [(0, "First chapter"), (50, "Second chapter")]
            .into_iter()
            .map(|(page, title)| TocEntry {
                page,
                title: title.into(),
                position: Position(format!("chapter-{page}")),
                level: 1,
                y: None,
            })
            .collect();
        r.open_menu(&t);
        draw_reader(&mut r, &t);
        let Overlay::Menu(m) = &r.overlay else { unreachable!() };
        let rect = m.progress.rect();
        let reference = crate::ui::layout::ReferenceViewport::new(r.screen);
        let radius = t.with_reference(reference).px(6.5);
        let point = |page: usize| {
            crate::geom::Point::new(
                rect.x + radius + ((rect.w - 2 * radius) as f32 * page as f32 / 101.0).round() as i32,
                rect.center().y,
            )
        };
        let (from, to) = (point(25), point(63));
        let start = Instant::now();
        let mut detector = GestureDetector::new(GestureConfig::for_dpi(150));
        let mut send = |r: &mut Reader, phase, pos, ms| {
            let now = start + Duration::from_millis(ms);
            let gesture = detector.on_touch(&Touch { id: 0, phase, pos, time: now }).unwrap();
            at(now, &t, |cx| {
                r.on_gesture(gesture, cx);
            });
            gesture
        };
        send(&mut r, TouchPhase::Down, from, 0);
        send(&mut r, TouchPhase::Move, to, 100);
        at(start + Duration::from_millis(349), &t, |cx| {
            r.on_tick(cx);
        });
        assert_eq!(r.target, 25, "250 ms inactivity, not time since Down");
        at(start + Duration::from_millis(350), &t, |cx| {
            r.on_tick(cx);
        });
        assert_eq!(r.target, 63);
        assert_eq!(r.here().unwrap().page, 25, "pending requests cannot change the reading origin");
        if reply_before_lift {
            test_cx(&t, |cx| r.receive(Reply::Page(test_page(1, 63)), cx));
            draw_reader(&mut r, &t);
            r.after_present();
        }
        assert!(matches!(send(&mut r, TouchPhase::Up, to, 1200), Gesture::Cancel(_)));
        if !reply_before_lift {
            draw_reader(&mut r, &t);
            let Overlay::Menu(m) = &r.overlay else { unreachable!() };
            assert_eq!(m.progress.value, 25.0, "pending reading state remains valid");
            test_cx(&t, |cx| r.receive(Reply::Page(test_page(1, 63)), cx));
        }
        let render = |r: &mut Reader| {
            let (mut canvas, mut text, mut icons) = (
                crate::gfx::Canvas::new(600, 800),
                crate::gfx::TextRenderer::new(),
                crate::gfx::IconRenderer::default(),
            );
            let mut hints = vec![];
            r.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
            assert!(hints.iter().all(|h| h.mode != RefreshMode::Fast), "lift retires slider Fast debt");
            canvas.gray_data().to_vec()
        };
        let live = render(&mut r);
        r.after_present();
        assert_eq!(r.here().unwrap().page, 63);
        assert_eq!(r.back.as_ref().unwrap().page, 25);
        let Overlay::Menu(m) = &r.overlay else { unreachable!() };
        assert_eq!(m.progress.value, 63.0, "landed document, metadata and slider must agree");
        r.open_menu(&t);
        assert_eq!(live, render(&mut r), "all menu pixels, including chapter, percent and controls, match reopening");
    }
}

#[test]
fn slider_replies_keep_the_presented_state_and_never_replace_a_newer_draft_or_request() {
    let t = Theme::for_dpi(150);
    let (mut r, _) = opened("i3pr-slider-replies");
    r.open_menu(&t);
    // Use the production gesture/tick path; no direct assignment of the slider value.
    let scrub = |r: &mut Reader, fraction: f32, now: Instant| {
        draw_reader(r, &t);
        let Overlay::Menu(m) = &r.overlay else { unreachable!() };
        let rect = m.progress.rect();
        let p = crate::geom::Point::new(rect.x + (rect.w as f32 * fraction) as i32, rect.center().y);
        at(now, &t, |cx| {
            r.on_gesture(Gesture::Down(p), cx);
            r.on_gesture(Gesture::Tap(p), cx);
        });
    };
    let now = Instant::now();
    scrub(&mut r, 0.5, now);
    at(now + Duration::from_millis(250), &t, |cx| {
        r.on_tick(cx);
    });
    let old = r.target;
    draw_reader(&mut r, &t);
    let Overlay::Menu(m) = &r.overlay else { unreachable!() };
    assert_eq!(m.progress.value, 3.0, "delayed reply retains the presented state");
    scrub(&mut r, 0.8, now + Duration::from_millis(300));
    let Overlay::Menu(m) = &r.overlay else { unreachable!() };
    let draft = m.progress.value;
    // An accepted older reply during the new debounce cannot move that draft.
    test_cx(&t, |cx| r.receive(Reply::Page(test_page(1, old)), cx));
    draw_reader(&mut r, &t);
    let Overlay::Menu(m) = &r.overlay else { unreachable!() };
    assert_eq!(m.progress.value, draft);
    r.after_present();
    at(now + Duration::from_millis(550), &t, |cx| {
        r.on_tick(cx);
    });
    let newest = r.target;
    assert_ne!(old, newest);
    test_cx(&t, |cx| {
        r.receive(Reply::Page(test_page(1, old)), cx);
        r.receive(Reply::PageFailed { generation: 1, number: old, part: 0, message: "late failure".into() }, cx);
        r.receive(Reply::Page(test_page(0, newest)), cx);
        assert_eq!(r.target, newest);
        assert_eq!(r.shown.as_ref().unwrap().number, old);
        r.receive(Reply::PageFailed { generation: 1, number: newest, part: 0, message: "failure".into() }, cx);
        assert_eq!(r.target, old);
    });
    draw_reader(&mut r, &t);
    let Overlay::Menu(m) = &r.overlay else { unreachable!() };
    assert_eq!(m.progress.value, old as f32, "failure restores the last presented state");
    scrub(&mut r, 0.95, now + Duration::from_secs(1));
    at(now + Duration::from_millis(1250), &t, |cx| {
        r.on_tick(cx);
    });
    let final_page = r.target;
    test_cx(&t, |cx| r.receive(Reply::Page(test_page(1, final_page)), cx));
    draw_reader(&mut r, &t);
    r.after_present();
    assert_eq!(r.here().unwrap().page, final_page);
    assert_eq!(r.back.as_ref().unwrap().page, 3, "consecutive scrubs retain the first Return anchor");
    r.open_menu(&t);
    draw_reader(&mut r, &t);
    let Overlay::Menu(m) = &r.overlay else { unreachable!() };
    assert_eq!(m.progress.value, final_page as f32);
}
