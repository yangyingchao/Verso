//! The Home screen: its summary layout, cards, settings and deferred
//! updates.

use super::*;

#[test]
fn home_is_summary_only_and_defers_updates_under_touch_and_details() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("home-lazy")?;
    let index = store.library();
    for (i, b) in index.books.iter().take(6).enumerate() {
        store.save_book(
            &b.id,
            &BookState {
                position: crate::document::Position("exact".into()),
                last_opened: i as u64 + 1,
                progress: 4321,
                ..Default::default()
            },
        )?;
    }
    store.rebuild_home_summary(&index)?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = Books::with_store(&t, screen, Rc::new(Worker::stub()), store.clone());
    assert!(books.is_home());
    assert!(!books.browsing_ready);
    assert!(books.index.books.is_empty() && books.states.is_empty() && books.collections.folders.is_empty());
    assert_eq!(books.home_view.continue_id.as_deref(), Some("5"));
    assert_eq!(books.books.len(), 12);
    with_cx(&t, screen, |cx| {
        let point = books.home_view.continue_rect.center();
        books.on_gesture(Gesture::Down(point), cx);
        books.pending_home = Some(Summary::default());
        books.pending = Some(Snapshot { index: index.clone(), ..Default::default() });
        books.apply_pending(cx);
        assert_eq!(books.home_view.continue_id.as_deref(), Some("5"));
        books.on_gesture(Gesture::LongPress(point), cx);
        books.on_gesture(Gesture::End(point), cx);
        assert!(books.menu().is_some());
        books.apply_pending(cx);
        assert!(books.pending_home.is_some());
        books.overlay = None;
        books.overlay = Some(Overlay::Details(Details::from_text(&t, screen, "Book", "details".into())));
        books.apply_pending(cx);
        assert!(books.pending_home.is_some());
        books.overlay = None;
        books.apply_pending(cx);
        assert!(books.books.is_empty() && books.home_view.continue_id.is_none());
        assert!(books.pending.is_some());
        assert!(!books.browsing_ready && books.states.is_empty());
        // Search from Home prepares the index once, then closes back to Home.
        books.toggle_search(cx);
        assert!(books.browsing_ready);
        assert_eq!(books.search.as_ref().unwrap().scope, Scope::All);
        assert!(books.search.as_ref().unwrap().here.is_none());
        books.toggle_search(cx);
        assert!(books.is_home());
    });
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn the_stats_card_rolls_over_to_the_week_and_reads_again_on_waking() -> anyhow::Result<()> {
    use crate::stats::{Day, store::StatsSummary};
    let summary = StatsSummary {
        version: 1,
        date: "2026-12-01".into(),
        today_secs: 38 * 60,
        week_start: "2026-11-30".into(),
        week_secs: 250 * 60,
    };
    let on = |date: &str| stats_subtitle(Some(&summary), Day::parse(date));
    assert_eq!(on("2026-12-01"), "38 min today");
    assert_eq!(on("2026-12-02"), "4h 10m this week", "a new day");
    assert_eq!(on("2026-12-07"), "None this week", "a new week");
    let glance = StatsSummary { today_secs: 25, week_secs: 25, ..summary.clone() };
    assert_eq!(stats_subtitle(Some(&glance), Day::parse("2026-12-01")), "< 1 min today", "as in Overview");
    assert_eq!(stats_subtitle(None, Day::parse("2026-12-01")), "No reading yet");
    let (store, root) = collection_fixture("stats-card")?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books =
        Books::with_library(&t, screen, Rc::new(Worker::stub()), store.clone(), Some(LibraryWorker::stub()));
    assert_eq!(books.home_view.stats_subtitle, "No reading yet");
    let today = Day::today().unwrap();
    let written = StatsSummary {
        date: today.to_string(),
        week_start: today.monday().to_string(),
        today_secs: 45 * 60,
        week_secs: 45 * 60,
        ..summary
    };
    std::fs::create_dir_all(crate::stats::store::dir(&root))?;
    crate::store::atomic(&crate::stats::store::dir(&root).join("summary.json"), &written)?;
    books.on_wake(std::time::Instant::now());
    assert_eq!(books.home_view.stats_subtitle, "45 min today");
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn home_empty_and_partial_states_anchor_library_card() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("home-states")?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books =
        Books::with_library(&t, screen, Rc::new(Worker::stub()), store.clone(), Some(LibraryWorker::stub()));
    // 1. Fresh launch before scan completes: empty Home, "Scanning…" subtitle, card at bottom.
    assert!(books.home_view.continue_id.is_none() && books.books.is_empty());
    assert!(books.home_view.divider_y.is_none());
    assert_eq!(books.library_card_subtitle(), "Scanning…");
    assert_eq!(books.home_message(), Some(HomeMessage::Finding));
    assert_eq!(
        books.home_view.library_card,
        crate::ui::layout::ReferenceViewport::new(screen).rect(181., 435., 70., 44.)
    );
    let empty_card = books.home_view.library_card;
    let empty_notice = books.home_view.notice_rect;
    // Prompt draws inside the empty region above notice_rect.
    let (mut canvas, mut text, mut icons) = renderers(1272, 1696);
    books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
    let gray = canvas.gray_data();
    let prompt_ink = (t.top_bar..books.home_view.notice_rect.y)
        .flat_map(|y| (t.margin..screen.right() - t.margin).map(move |x| gray[y as usize * 1272 + x as usize]))
        .any(|p| p < PAPER);
    assert!(prompt_ink, "empty Home shows the muted prompt above the Library card");
    let drawn_before_failure = books.home_view.drawn.clone();
    // A settled failed summary has no active work to advertise.
    books.scanning = false;
    books.pending_home = None;
    books.home.complete = false;
    assert!(!books.home.complete);
    assert_eq!(books.home_message(), Some(HomeMessage::OpenLibrary));
    canvas.fill(PAPER);
    books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
    if let Ok(dir) = std::env::var("VERSO_FEEDBACK_EVIDENCE") {
        crate::gfx::save_gray_png(
            &std::path::Path::new(&dir).join("application-home-failed.png"),
            1272,
            1696,
            canvas.gray_data(),
        )?;
    }
    books.scanning = true;
    books.home_view.drawn = drawn_before_failure;
    // The worker calls the unscanned Home complete. Only a finished scan
    // of these folders says there are no books.
    books.home.complete = true;
    let background = |books: &mut Books| {
        let mut redraw = false;
        with_cx(&t, screen, |cx| {
            books.on_background(cx);
            redraw = *cx.needs_redraw;
        });
        redraw
    };
    assert!(!background(&mut books), "nothing new to show");
    assert_eq!(books.library_card_subtitle(), "Scanning…");
    books.scanning = false;
    for roots in [None, Some(vec![PathBuf::from("/old")])] {
        books.scanned = roots;
        assert_eq!(books.home_message(), Some(HomeMessage::Finding));
    }
    books.scanned = Some(books.roots.clone());
    for waiting in [true, false] {
        books.pending_home = waiting.then(Summary::default);
        let message = if waiting { HomeMessage::Finding } else { HomeMessage::NoBooks };
        assert_eq!(books.home_message(), Some(message));
    }
    books.changes = vec![(1, PathChange::Remove("/books/x.epub".into()))];
    assert_eq!(books.home_message(), Some(HomeMessage::Finding), "the worker's Home may still bring books");
    books.changes.clear();
    assert_eq!(books.library_card_subtitle(), "Empty");
    with_cx(&t, screen, |cx| {
        books.redraw_home_status(cx);
        assert!(*cx.needs_redraw, "an empty scan changes no book, but the message");
    });
    // No books: both ways to get some. Choose folders opens Settings'
    // Library page alone, so Back comes back here.
    books.place_home_prompt(&t);
    let transfer = books.home_view.transfer.rect();
    assert!(transfer.y > t.top_bar && transfer.bottom() < books.home_view.notice_rect.y);
    with_cx(&t, screen, |cx| {
        books.on_gesture(Gesture::Down(transfer.center()), cx);
        assert!(matches!(books.on_gesture(Gesture::Tap(transfer.center()), cx), Action::OpenTransfer));
    });
    let folders = books.home_view.folders.rect();
    assert!(books.home_view.prompt.bottom() < transfer.y && transfer.bottom() < folders.y);
    let mid = (books.home_view.prompt.y + folders.bottom()) / 2;
    assert!((mid - books.home_view.first_use_body.center().y).abs() <= 1);
    assert!(folders.y > t.top_bar && folders.bottom() < books.home_view.notice_rect.y);
    with_cx(&t, screen, |cx| {
        books.on_gesture(Gesture::Down(folders.center()), cx);
        assert!(matches!(
            books.on_gesture(Gesture::Tap(folders.center()), cx),
            Action::OpenSettings(Some(crate::screens::settings::PageId::Library))
        ));
    });

    // First use stays empty; real history enables the bounded three-page row
    // with recent priority and eligible unopened backfill.
    let index = store.library();
    for (opened, continues, shown) in [(0, false, 0), (1, true, 12), (2, true, 12)] {
        if opened > 0 {
            let state = BookState {
                position: crate::document::Position("p".into()),
                last_opened: opened,
                ..Default::default()
            };
            store.save_book(&index.books[opened as usize].id, &state)?;
        }
        store.rebuild_home_summary(&index)?;
        books.home = store.home_summary().unwrap();
        books.refresh(&t);
        assert_eq!((books.home_view.continue_id.is_some(), books.books.len()), (continues, shown), "{opened} opened");
        assert_eq!(books.home_message(), if opened == 0 { Some(HomeMessage::OpenLibrary) } else { None });
        assert_eq!(books.home.shelf(8).is_empty(), opened == 2);
    }

    // 2. Recents-only (no Continue reading): Recent books starts near the top; card stays at bottom.
    for (i, b) in index.books.iter().take(3).enumerate() {
        store.save_book(&b.id, &BookState { last_opened: 10 + i as u64, ..Default::default() })?;
    }
    store.rebuild_home_summary(&index)?;
    books.home = store.home_summary().unwrap();
    books.refresh(&t);
    assert!(books.home_view.continue_id.is_none() && books.home_view.divider_y.is_none());
    assert_eq!(books.books.len(), 12);
    assert!(books.header.y < t.top_bar + t.mm(5.0), "Recent books starts near the top without Continue reading");
    assert_eq!(books.home_view.library_card, empty_card);
    assert_eq!(books.home_view.notice_rect, empty_notice);

    // 3. Continue-only (no Recent books): Continue reading shown, no orphan divider, card stays at bottom.
    books.home.books.truncate(1);
    books.home.books[0].status.has_position = true;
    books.refresh(&t);
    assert!(books.home_view.continue_id.is_some() && books.books.is_empty());
    assert!(books.home_view.divider_y.is_none(), "no divider without Recent books below");
    assert_eq!(books.home_view.library_card, empty_card);
    assert_eq!(books.home_view.notice_rect, empty_notice);
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn home_hero_cover_falls_back_then_upgrades_when_ready() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("home-hero-upgrade")?;
    store.update_settings(|s| (s.home_recent_books, s.home_reading_stats) = (false, false))?;
    let mut index = store.library();
    let book = &mut index.books[0];
    book.cover = Cover::Ready(book.id.clone());
    let key = book.id.clone();
    store.save_library(&index)?;
    store.save_book(
        &key,
        &BookState {
            position: crate::document::Position("p1".into()),
            progress: 2500,
            last_opened: 10,
            ..Default::default()
        },
    )?;
    store.rebuild_home_summary(&index)?;
    image::GrayImage::from_pixel(covers::WIDTH, covers::HEIGHT, image::Luma([102]))
        .save(crate::library::covers::in_shard(store.cover_path(&key)))?;

    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books =
        Books::with_library(&t, screen, Rc::new(Worker::stub()), store.clone(), Some(LibraryWorker::stub()));
    let cover = books.home_view.continue_cover;
    assert!(covers::needs_hero(cover.w as u32, cover.h as u32));

    // First draw: hero PNG absent -> falls back to the 288x432 thumbnail and requests the hero once.
    let (_, mut text, mut icons) = renderers(1, 1);
    let mut canvas = crate::gfx::Canvas::new(screen.w as u32, screen.h as u32);
    books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
    let (cw, ch) = (cover.w as u32, cover.h as u32);
    let cache_key = (key.clone(), cover.w, cover.h, Fit::Hero);
    assert_eq!(books.thumbnails.images[&cache_key].cover.sample_pixel(cw / 2, ch / 2), 102);
    // Second draw before hero finishes does not duplicate the request.
    books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
    assert!(books.thumbnails.take_hero_request().is_none());

    // Once the worker writes the hero PNG and notifies, the fallback entry is evicted and replaced.
    std::fs::create_dir_all(store.hero_cover_dir())?;
    image::GrayImage::from_pixel(cw, ch, image::Luma([221])).save(store.hero_cover_path(&key, cw, ch))?;
    books.thumbnails.hero_ready(&[(key.clone(), cw, ch)]);
    books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
    assert_eq!(books.thumbnails.images[&cache_key].cover.sample_pixel(cw / 2, ch / 2), 221);
    assert!(books.thumbnails.take_hero_request().is_none());

    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn noop_gestures_and_settled_home_status_do_not_redraw_but_presses_do() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("noop-redraws")?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
    books.home_active = true;
    books.home.complete = true;
    books.refresh(&t);
    let run = |books: &mut Books, g: Gesture| {
        let mut redraw = false;
        with_cx(&t, screen, |cx| {
            books.on_gesture(g, cx);
            redraw = *cx.needs_redraw;
        });
        redraw
    };
    // No-op touch on empty corner changes nothing visually.
    let empty = Point::new(1, 1);
    assert!(!run(&mut books, Gesture::Down(empty)));
    assert!(!run(&mut books, Gesture::Move(empty)));
    assert!(!run(&mut books, Gesture::Cancel(empty)));
    // Pressing and cancelling the Library card keeps immediate feedback.
    let card = books.home_view.library_card.center();
    assert!(run(&mut books, Gesture::Down(card)), "press on library card redraws");
    assert!(run(&mut books, Gesture::Cancel(card)), "cancel on library card redraws");
    assert!(!run(&mut books, Gesture::Cancel(card)), "second cancel is a no-op");
    // Pressing and cancelling a grid cover in Library keeps immediate feedback.
    with_cx(&t, screen, |cx| books.open_library(cx));
    let cell = books.grid.cells()[0].1.center();
    assert!(run(&mut books, Gesture::Down(cell)), "press on grid item redraws");
    assert!(run(&mut books, Gesture::Cancel(cell)), "cancel on grid item redraws");
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn changing_library_folders_shows_scanning_on_home_library_card_until_new_scan_finishes() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("home-folder-change")?;
    let index = store.library();
    store.rebuild_home_summary(&index)?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books =
        Books::with_library(&t, screen, Rc::new(Worker::stub()), store.clone(), Some(LibraryWorker::stub()));
    let old_roots = books.roots.clone();
    assert!(!books.browsing_ready);
    assert!(books.home.library_books > 0);
    assert_ne!(books.library_card_subtitle(), "Scanning…");
    assert_ne!(books.library_card_fallback(), "Scanning…");

    // 1. Replacing the library folder before Library was opened clears stale
    // counts and shows "Scanning…" until the new folder's pass finishes.
    let other = root.join("other");
    std::fs::create_dir_all(&other)?;
    store.save_library_folders(vec![other.clone()])?;
    with_cx(&t, screen, |cx| books.on_background(cx));
    assert_eq!((books.home.library_folders, books.home.library_books), (0, 0));
    assert_eq!(books.library_card_subtitle(), "Scanning…");
    assert_eq!(books.library_card_fallback(), "Scanning…");

    // Reopening before the new scan finishes does not show stale counts from home.json.
    let reopened = Books::with_library(&t, screen, Rc::new(Worker::stub()), store.clone(), Some(LibraryWorker::stub()));
    assert!(reopened.library_counts_scanning);
    assert_eq!((reopened.home.library_folders, reopened.home.library_books), (0, 0));
    assert_eq!(reopened.library_card_subtitle(), "Scanning…");
    assert_eq!(reopened.library_card_fallback(), "Scanning…");
    drop(reopened);

    // An earlier pass finishing for the old roots does not clear "Scanning…".
    books.library.post_scanned(old_roots.clone());
    books.library.post_status(crate::library::worker::Status { scanning: false, working: false, ..Default::default() });
    with_cx(&t, screen, |cx| books.on_background(cx));
    assert_eq!(books.library_card_subtitle(), "Scanning…");
    assert_eq!(books.library_card_fallback(), "Scanning…");

    // Once the new folder's pass finishes, Home shows its result.
    books.library.post_scanned(vec![other.clone()]);
    books.library.post_status(crate::library::worker::Status { scanning: false, working: false, ..Default::default() });
    with_cx(&t, screen, |cx| books.on_background(cx));
    assert_eq!(books.library_card_subtitle(), "Empty");
    assert_eq!(books.library_card_fallback(), "Empty");

    // 2. With browsing_ready and existing counts > 0, adding a second folder
    // still shows "Scanning…" on both subtitle and fallback until the pass finishes.
    books.index = index;
    books.roots = old_roots.clone();
    books.scanned = Some(old_roots.clone());
    books.browsing_ready = true;
    books.rebuild_collections();
    books.home.set_library_counts(books.collections.top_level_counts(&books.roots));
    assert!(books.home.library_books > 0);
    let added = vec![old_roots[0].clone(), other];
    store.save_library_folders(added.clone())?;
    with_cx(&t, screen, |cx| books.on_background(cx));
    assert!(books.home.library_books > 0, "existing folder's books remain in collections");
    assert_eq!(books.library_card_subtitle(), "Scanning…");
    assert_eq!(books.library_card_fallback(), "Scanning…");

    let mut updated = Summary::default();
    updated.set_library_counts((2, 2, 9));
    books.library.post_home(updated, 0);
    books.library.post_scanned(added);
    books.library.post_status(crate::library::worker::Status { scanning: false, working: false, ..Default::default() });
    with_cx(&t, screen, |cx| books.on_background(cx));
    assert_eq!(books.library_card_subtitle(), "2 folders · 9 books");
    assert_eq!(books.library_card_fallback(), books.library_card_subtitle());

    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn carousel_capacity_gestures_context_and_navigation_are_independent() -> anyhow::Result<()> {
    use crate::store::PaginationSwipe;
    use crate::ui::gesture::Direction;
    use crate::ui::layout::ReferenceViewport;
    let (store, root) = collection_fixture("home-carousel")?;
    let index = store.library();
    for (i, b) in index.books.iter().enumerate() {
        store.save_book(
            &b.id,
            &BookState {
                position: crate::document::Position("saved".into()),
                last_opened: i as u64 + 1,
                pinned_at: if i < 4 { 100 + i as u64 } else { 0 },
                ..Default::default()
            },
        )?;
    }
    store.rebuild_home_summary(&index)?;
    let t = Theme::for_dpi(300);
    for (w, h, count, capacity) in [(1236, 1648, 12, 4), (1648, 1236, 15, 5)] {
        let screen = Rect::new(0, 0, w, h);
        let mut books =
            Books::with_library(&t, screen, Rc::new(Worker::stub()), store.clone(), Some(LibraryWorker::stub()));
        assert_eq!(books.books.len(), count);
        assert_eq!(books.home_view.collection.bounds.total(), Some(3));
        {
            let (mut canvas, mut text, mut icons) = renderers(w, h);
            books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]));
            let geometry = books.home_view.pagination.geometry;
            assert!(geometry.previous.is_empty() && geometry.next.is_empty());
            assert!(
                geometry.counter.bottom() >= screen.bottom() - t.with_reference(ReferenceViewport::new(screen)).px(2.)
            );
        }
        let featured = books.home_view.continue_id.clone();
        assert!(!books.books.iter().any(|b| Some(&b.id) == featured.as_ref()));
        assert_eq!(&books.books[..4].iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), &["3", "2", "1", "0"]);
        let nav = (books.home_view.home_tab, books.home_view.library_card);
        let mut all = HashSet::new();
        let swipe = |books: &mut Books, direction, mode| {
            store.update_settings(|s| s.pagination_swipe = mode).unwrap();
            let from = books.home_view.shelf_body.center();
            with_cx(&t, screen, |cx| {
                books.on_gesture(Gesture::Down(from), cx);
                books.on_gesture(
                    Gesture::Swipe { dir: direction, from, to: Point::new(from.x - 200, from.y - 200) },
                    cx,
                );
            });
        };
        for p in 0..3 {
            assert_eq!(books.grid.page, p);
            assert_eq!(books.grid.cells().len(), capacity);
            for (i, _) in books.grid.cells() {
                assert!(all.insert(books.books[i].id.clone()));
            }
            assert_eq!(nav, (books.home_view.home_tab, books.home_view.library_card));
            swipe(&mut books, Direction::Left, PaginationSwipe::Both);
        }
        assert_eq!(books.grid.page, 2, "last-page swipe is consumed without wrapping");
        swipe(&mut books, Direction::Down, PaginationSwipe::Horizontal);
        assert_eq!(books.grid.page, 2, "disabled vertical axis is consumed");
        swipe(&mut books, Direction::Right, PaginationSwipe::Vertical);
        assert_eq!(books.grid.page, 2, "disabled horizontal axis is consumed");
        swipe(&mut books, Direction::Down, PaginationSwipe::Vertical);
        assert_eq!(books.grid.page, 1);
        assert!(books.reader.is_none() && books.is_home());
        let point = books.grid.cells()[0].1.center();
        with_cx(&t, screen, |cx| {
            books.on_gesture(Gesture::Down(point), cx);
            books.on_gesture(Gesture::LongPress(point), cx);
            books.on_gesture(Gesture::End(point), cx);
        });
        assert!(books.menu().is_some() && books.reader.is_none());
        books.overlay = None;
        let anchor = books.books[books.grid.page * capacity].id.clone();
        let mut state = RelayoutState::default();
        books.relayout_state(&mut state);
        let turned = Rect::new(0, 0, h, w);
        let mut rotated =
            Books::with_library(&t, turned, Rc::new(Worker::stub()), store.clone(), Some(LibraryWorker::stub()));
        rotated.reopen_after_relayout(&state, &t, None);
        assert!(rotated.grid.cells().iter().any(|(i, _)| rotated.books[*i].id == anchor));
        books.reset_home_page();
        books.refresh(&t);
        assert_eq!(books.grid.page, 0);
        if w < h {
            let v = ReferenceViewport::new(screen);
            assert_eq!(books.home_view.home_tab, v.rect(109., 435., 70., 44.));
        }
        // Partial last pages preserve the normal column pitch and cover size.
        books.home.books.retain(|e| {
            !e.can_recent()
                || e.book.id == "3"
                || e.book.id == "2"
                || e.book.id == "1"
                || e.book.id == "0"
                || Some(&e.book.id) == featured.as_ref()
                || e.book.id == "4"
        });
        books.refresh(&t);
        let first_width = books.grid.base_cell_size().0;
        swipe(&mut books, Direction::Left, PaginationSwipe::Both);
        assert_eq!(books.grid.base_cell_size().0, first_width);
        assert!(books.grid.cells().len() <= capacity);
        books.home_recent_books = false;
        books.refresh(&t);
        assert!(books.books.is_empty());
        assert_eq!(books.home_view.collection.bounds.total(), Some(0));
        assert_eq!(nav, (books.home_view.home_tab, books.home_view.library_card));
    }
    drop(store);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn featured_full_metadata_hydrates_from_snapshot_without_loading_browsing() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("home-full-metadata")?;
    let mut index = store.library();
    let book = &mut index.books[0];
    book.metadata.title = "Complete source title ".repeat(60);
    book.metadata.subtitle = "Explicit subtitle".into();
    book.metadata_pending = false;
    store.save_book(
        &book.id,
        &BookState { position: crate::document::Position("a".into()), last_opened: 99, ..Default::default() },
    )?;
    store.rebuild_home_summary(&index)?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1236, 1648);
    let mut books =
        Books::with_library(&t, screen, Rc::new(Worker::stub()), store.clone(), Some(LibraryWorker::stub()));
    assert_eq!(books.featured_book().unwrap().metadata.title.chars().count(), 512);
    let tile = &books.books[0];
    let source = index.books.iter_mut().find(|b| b.id == tile.id).unwrap();
    source.metadata.series = "North".into();
    source.metadata_pending = false;
    assert!(books.shelf_book(tile).metadata.series.is_empty());
    with_cx(&t, screen, |cx| books.receive(Snapshot { index: index.clone(), ..Default::default() }, cx));
    assert_eq!(books.featured_book().unwrap().metadata, index.books[0].metadata);
    assert_eq!(books.shelf_book(&books.books[0]).metadata.series, "North");
    assert!(books.books[0].metadata.series.is_empty(), "the summary remains unchanged");
    for change in 0..3 {
        let mut next = index.clone();
        let record = next.books.iter_mut().find(|b| b.id == books.books[0].id).unwrap();
        match change {
            0 => record.metadata_pending = true,
            1 => record.available = false,
            _ => record.path = "/books/other.epub".into(),
        }
        with_cx(&t, screen, |cx| books.receive(Snapshot { index: next, ..Default::default() }, cx));
        assert!(books.shelf_book(&books.books[0]).metadata.series.is_empty());
    }
    assert!(!books.browsing_ready && books.index.books.is_empty());
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn crash_notice_routes_before_drawer_and_failed_ack_remains_recoverable() -> anyhow::Result<()> {
    for screen in [Rect::new(0, 0, 1080, 1440), Rect::new(0, 0, 1440, 1080)] {
        let (store, root) = collection_fixture("crash-recovery")?;
        let t = Theme::for_dpi(300);
        let notice = crate::report::CrashNotice { filename: "crash-20261216-120000.txt".into() };
        let reports = crate::report::reports_dir(&store.root());
        std::fs::create_dir_all(&reports)?;
        std::fs::write(reports.join(&notice.filename), "synthetic permanent evidence")?;
        let mut books = Books::with_store(&t, screen, Rc::new(Worker::stub()), store.clone());
        assert_eq!(books.crash_notice, Some(notice.clone()));
        with_cx(&t, screen, |cx| {
            let point = books.battery_rect.center();
            books.on_gesture(Gesture::Down(point), cx);
            assert!(matches!(books.on_gesture(Gesture::Tap(point), cx), Action::None));
            assert!(matches!(books.overlay, Some(Overlay::Crash(_))));
            assert!(!books.can_relayout(), "active recovery survives rotation requests");
            let later = match &books.overlay {
                Some(Overlay::Crash(s)) => s.view.cancel.rect().center(),
                _ => unreachable!(),
            };
            books.on_gesture(Gesture::Down(later), cx);
            books.on_gesture(Gesture::Tap(later), cx);
            assert!(books.overlay.is_none() && books.crash_notice.is_some());
            assert!(!store.root().join("crash-seen.txt").exists());
            books.on_gesture(Gesture::Down(point), cx);
            books.on_gesture(Gesture::Tap(point), cx);
            assert!(matches!(books.overlay, Some(Overlay::Crash(_))));
            let ack = match &books.overlay {
                Some(Overlay::Crash(s)) => s.view.delete.rect().center(),
                _ => unreachable!(),
            };
            let marker = store.root().join("crash-seen.txt");
            std::fs::create_dir(&marker).unwrap(); // Deterministic atomic-rename failure.
            books.on_gesture(Gesture::Down(ack), cx);
            books.on_gesture(Gesture::Tap(ack), cx);
            assert!(books.crash_notice.is_some() && matches!(books.overlay, Some(Overlay::Crash(_))));
            std::fs::remove_dir(marker).unwrap();
            books.on_gesture(Gesture::Down(ack), cx);
            books.on_gesture(Gesture::Tap(ack), cx);
            assert!(books.crash_notice.is_none() && books.overlay.is_none());
        });
        assert!(reports.join(&notice.filename).is_file(), "ack never removes history");
        assert!(crate::report::newest_unseen_crash(&store.root()).is_none());
        drop(books);
        std::fs::remove_dir_all(root)?;
    }
    Ok(())
}

#[test]
fn owner_layout_home_progress_saves_mode_and_scope_independently_and_closes() -> anyhow::Result<()> {
    for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
        let (store, root) = collection_fixture("owner-layout-progress")?;
        let id = store.library().books[0].id.clone();
        store.save_book(
            &id,
            &BookState {
                position: crate::document::Position("exact".into()),
                last_opened: 10,
                page: 4,
                ..Default::default()
            },
        )?;
        store.rebuild_home_summary(&store.library())?;
        let t = Theme::for_dpi(300);
        let mut books =
            Books::with_library(&t, screen, Rc::new(Worker::stub()), store.clone(), Some(LibraryWorker::stub()));
        let (mut canvas, mut text, mut icons, mut hints) = (
            crate::gfx::Canvas::new(screen.w as u32, screen.h as u32),
            crate::gfx::TextRenderer::new(),
            crate::gfx::IconRenderer::default(),
            vec![],
        );
        for mode in 0..3 {
            for chapter in [false, true] {
                store.update_settings(|s| {
                    s.home_progress_mode = (mode + 1) % 3;
                    s.home_chapter_scope = !chapter;
                })?;
                books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
                let trigger = books.home_view.progress_hit;
                assert!(!trigger.is_empty() && books.is_home());
                with_cx(&t, screen, |cx| tap(&mut books, trigger.center(), cx));
                let Some(Overlay::HomeProgress(menu)) = &books.overlay else { panic!("Home popup") };
                let target = menu.item_rects(&t)[mode];
                with_cx(&t, screen, |cx| tap(&mut books, target.center(), cx));
                assert!(books.overlay.is_none());
                assert_eq!(store.settings().home_progress_mode, mode);
                assert_eq!(store.settings().home_chapter_scope, !chapter);
                with_cx(&t, screen, |cx| tap(&mut books, trigger.center(), cx));
                let Some(Overlay::HomeProgress(menu)) = &books.overlay else { panic!("scope") };
                let scope = menu.choice_rect().unwrap();
                let target = Point::new(scope.x + (2 * i32::from(!chapter) + 1) * scope.w / 4, scope.center().y);
                with_cx(&t, screen, |cx| tap(&mut books, target, cx));
                assert!(books.overlay.is_none());
                assert_eq!(store.settings().home_progress_mode, mode);
                assert_eq!(store.settings().home_chapter_scope, chapter);
                with_cx(&t, screen, |cx| tap(&mut books, trigger.center(), cx));
                with_cx(&t, screen, |cx| tap(&mut books, target, cx));
                assert!(books.overlay.is_none(), "current Scope also closes promptly");
                with_cx(&t, screen, |cx| tap(&mut books, trigger.center(), cx));
                let exit = books.exit.rect();
                with_cx(&t, screen, |cx| {
                    books.on_gesture(Gesture::Down(exit.center()), cx);
                    assert!(matches!(books.on_gesture(Gesture::Tap(exit.center()), cx), Action::None));
                });
                assert!(books.overlay.is_none(), "outside tap dismisses without Quit");
                with_cx(&t, screen, |cx| {
                    books.on_gesture(Gesture::Down(exit.center()), cx);
                    assert!(matches!(books.on_gesture(Gesture::Tap(exit.center()), cx), Action::Pop));
                });
                assert_eq!(store.settings().home_progress_mode, mode);
                assert_eq!(store.settings().home_chapter_scope, chapter);
            }
        }
        drop(books);
        std::fs::remove_dir_all(root)?;
    }
    Ok(())
}
