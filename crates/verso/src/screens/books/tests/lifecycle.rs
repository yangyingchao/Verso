//! Relayout, returning from the reader, sleep and quit, the KOReader
//! import, opened ordering and rescans.

use super::*;
use crate::screens::books::navigation::relayout_stack_from;

#[test]
fn turning_the_screen_keeps_home_library_page_open_book_and_settings() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("relayout")?;
    let t = Theme::for_dpi(300);
    let portrait = Rect::new(0, 0, 1272, 1696);
    let landscape = Rect::new(0, 0, 1696, 1272);
    let worker = Rc::new(Worker::stub());
    let snapshot = |screens: &[&dyn Screen]| {
        let mut state = RelayoutState::default();
        for s in screens {
            s.relayout_state(&mut state);
        }
        state
    };
    let rebuilt = |state: &RelayoutState, worker: Rc<Worker>| {
        let mut books = Books::with_library(&t, landscape, worker, store.clone(), Some(LibraryWorker::stub()));
        books.reopen_after_relayout(state, &t, None);
        books
    };

    // Home stays Home.
    let mut books = Books::with_library(&t, portrait, worker.clone(), store.clone(), Some(LibraryWorker::stub()));
    assert!(books.is_home());
    let state = snapshot(&[&books]);
    assert_eq!(state, RelayoutState::default());
    books.on_quit()?;
    let books = rebuilt(&state, worker.clone());
    assert!(books.is_home() && books.reader.is_none());
    assert_eq!(books.screen, landscape);
    drop(books);

    // A Library folder keeps its page.
    let nested = PathBuf::from("/books/Fiction/Nested");
    let mut books = browsing_books(&t, portrait, worker.clone(), store.clone());
    with_cx(&t, portrait, |cx| {
        books.navigate(Some(nested.clone()), cx);
        next_page(&mut books, cx);
        assert_eq!(books.pager.page, 1);
    });
    let state = snapshot(&[&books]);
    assert_eq!(
        state,
        RelayoutState { library_open: true, library_browsing: books.browsing_resume(), ..Default::default() }
    );
    books.on_quit()?;
    let id = books.grid_book(books.grid.cells()[0].0).unwrap().id.clone();
    let books = rebuilt(&state, worker.clone());
    assert!(books.is_in_library() && !books.is_home());
    assert_eq!(books.navigation.folder.as_ref(), Some(&nested));
    assert_eq!(books.pager.page, 1, "the same folder page");
    drop(books);

    // A book opened from that page reopens at its saved place, over the
    // same Library page, with a new generation.
    store.save_book(
        &id,
        &BookState {
            position: crate::document::Position("chapter-3".into()),
            progress: 2500,
            raw_progress: Some(2000),
            ..Default::default()
        },
    )?;
    let mut books = browsing_books(&t, portrait, worker.clone(), store.clone());
    with_cx(&t, portrait, |cx| {
        books.navigate(Some(nested.clone()), cx);
        books.open(id.clone(), cx);
    });
    let expected_next =
        crate::document::prelayout::next_in_folder(&books.index, books.reader_path.as_deref().unwrap()).cloned();
    assert!(expected_next.is_some());
    books.reader.as_mut().unwrap().open_menu(&t);
    let state = snapshot(&[&books]);
    assert_eq!(
        state,
        RelayoutState {
            reader_menu: true,
            reader_advanced_typography: Some(books.reader.as_ref().unwrap().advanced_typography()),
            open_book: Some(id.clone()),
            next_book: expected_next,
            library_open: true,
            library_browsing: books.browsing_resume(),
            settings: Vec::new(),
            in_stats: None,
            setup: None,
            book_generation: 1,
            ..Default::default()
        }
    );
    books.on_quit()?;
    drop(books);
    let (recording, commands) = Worker::recording_stub();
    let mut books = rebuilt(&state, Rc::new(recording));
    assert_eq!(books.open_book_id(), Some(id.as_str()));
    assert!(books.reader.as_ref().unwrap().menu_open(), "rotation restores the menu under the new book generation");
    let open = commands.try_iter().find_map(|c| match c {
        Command::Open { generation, layout, position, progress, .. } => {
            Some((generation, layout.width, position, progress))
        }
        _ => None,
    });
    assert_eq!(open, Some((2, 1696, crate::document::Position("chapter-3".into()), 2000)));
    with_cx(&t, landscape, |cx| books.returned(cx));
    assert!(books.is_in_library());
    assert_eq!(books.navigation.folder.as_ref(), Some(&nested));
    drop(books);

    // Settings (the list and a page under a page) and setup over a book
    // come back on top of the reopened book.
    let mut books = browsing_books(&t, portrait, worker.clone(), store.clone());
    with_cx(&t, portrait, |cx| books.open(id.clone(), cx));
    use crate::screens::settings::{Env, PageId, SettingsScreen};
    let net = std::sync::Arc::new(crate::screens::top_drawer::DrawerWorker::new(
        std::sync::Arc::new(crate::screens::top_drawer::DeviceNet),
        store.wifi(),
        worker.waker(),
    ));
    let env = Env { store: store.clone(), waker: worker.waker(), net: net.clone(), open_book: Some(id.clone()) };
    let list = crate::screens::settings::open_list(&t, portrait, &env);
    let (display, dark) = (PageId::Display.open(&t, portrait, &env), PageId::DarkMode.open(&t, portrait, &env));
    // Setup run again over Settings keeps its page.
    let resume = crate::screens::setup::SetupResume { page: 1, ..Default::default() };
    let setup = crate::screens::setup::SetupScreen::resume(&t, portrait, store.clone(), worker.waker(), &resume);
    let state = snapshot(&[&books, list.as_ref(), display.as_ref(), dark.as_ref(), &setup]);
    let pages = [
        SettingsScreen::List,
        SettingsScreen::PageState { id: PageId::Display, page: 1, focus: None },
        SettingsScreen::PageState { id: PageId::DarkMode, page: 1, focus: None },
    ];
    assert_eq!(state.settings, pages);
    assert_eq!(state.open_book.as_deref(), Some(id.as_str()));
    assert_eq!(state.setup, Some(resume));
    books.on_quit()?;
    drop((books, list, display, dark, setup));
    let books = Books::with_library(&t, landscape, worker.clone(), store.clone(), Some(LibraryWorker::stub()));
    let stack = relayout_stack_from(books, &state, &t, store.clone(), worker.waker(), net.clone(), None);
    assert_eq!(stack.len(), 5);
    let after = snapshot(&stack.iter().map(|s| s.as_ref()).collect::<Vec<_>>());
    // Orientation changes capacity (12→10); the page containing Book 12
    // starts at Book 10. Keep every other Reader/Settings restoration field.
    assert!(after.library_browsing.is_some());
    assert_eq!(
        after,
        RelayoutState {
            book_generation: state.book_generation + 1,
            library_browsing: after.library_browsing.clone(),
            ..state
        }
    );
    drop(stack);

    // An interface font change rebuilds onto the same Settings page and
    // keeps the open book's reader: nothing is opened or laid out again.
    let (recording, commands) = Worker::recording_stub();
    let recording = Rc::new(recording);
    let mut books = browsing_books(&t, portrait, recording.clone(), store.clone());
    with_cx(&t, portrait, |cx| books.open(id.clone(), cx));
    let list = crate::screens::settings::open_list(&t, portrait, &env);
    let (display, font) = (PageId::Display.open(&t, portrait, &env), PageId::InterfaceFont.open(&t, portrait, &env));
    books.reader.as_mut().unwrap().open_menu(&t);
    let state = snapshot(&[&books, list.as_ref(), display.as_ref(), font.as_ref()]);
    assert!(state.reader_menu);
    books.on_quit()?;
    let kept = books.take_reader();
    assert!(kept.is_some() && books.reader.is_none());
    drop((books, list, display, font));
    let _ = commands.try_iter().count();
    let books = Books::with_library(&t, portrait, recording.clone(), store.clone(), Some(LibraryWorker::stub()));
    let stack = relayout_stack_from(books, &state, &t, store.clone(), recording.waker(), net, kept);
    let after = snapshot(&stack.iter().map(|s| s.as_ref()).collect::<Vec<_>>());
    assert_eq!(after, state, "the same pages and book, in the same generation");
    assert_eq!(
        after.settings.last(),
        Some(&SettingsScreen::PageState { id: PageId::InterfaceFont, page: 1, focus: None })
    );
    assert!(!commands.try_iter().any(|c| matches!(c, Command::Open { .. } | Command::Layout { .. })));
    drop(stack);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn returning_over_a_book_closes_it_only_when_its_file_was_removed() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("removed-book")?;
    let file = root.join("open.epub");
    std::fs::write(&file, b"epub")?;
    let mut settings = store.settings();
    settings.library_folders.get_or_insert_default().push(root.clone());
    store.save_settings(&settings)?;
    let mut index = store.library();
    index.books[0].path = file.clone();
    store.save_library(&index)?;
    let book = index.books[0].clone();
    store.select_home_book(&book);
    store.save_book(&book.id, &BookState { last_opened: 7, progress: 1000, ..Default::default() })?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    // No library worker: its scan of `root` would replace the fixture's
    // index and Home summary mid-test, so the book could vanish.
    let mut books =
        Books::with_library(&t, screen, Rc::new(Worker::stub()), store.clone(), Some(LibraryWorker::stub()));
    let mut toast = None;
    with_cx(&t, screen, |cx| {
        assert!(books.top_drawer_book().is_none(), "Home has no open book");
        books.open(book.id.clone(), cx);
        assert!(books.reader.is_some());
        books.on_wake(std::time::Instant::now());
        assert!(books.reader.as_ref().unwrap().woke_for_sync(), "a wake reaches the open book");
        assert!(books.allows_top_drawer(), "plain reading allows the drawer");
        assert!(books.top_drawer_book().is_some(), "open book exposes its header context");
        // In-book drawer Search opens search; CloseBook closes the book back to Home.
        assert!(matches!(books.on_top_drawer_book(TopDrawerBookAction::Search, cx), Action::None));
        assert!(!books.allows_top_drawer(), "in-book search is open");
        assert!(matches!(books.on_top_drawer_book(TopDrawerBookAction::CloseBook, cx), Action::None));
        assert!(books.reader.is_none() && books.is_home());
        assert!(books.top_drawer_book().is_none());
        books.open(book.id.clone(), cx);
        books.on_return(cx);
        assert!(books.reader.is_some(), "the book is still there");
        std::fs::remove_file(&file).unwrap();
        books.on_return(cx);
        assert!(books.reader.is_none() && books.is_home());
        toast = cx.toast.take();
    });
    assert_eq!(toast.map(|t| t.text), Some("Book was removed".to_owned()));
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn confirmed_unsaved_leave_routes_through_books_without_a_second_save_gate() -> anyhow::Result<()> {
    for settings in [false, true] {
        let (store, root) = collection_fixture(if settings { "unsaved-settings" } else { "unsaved-home" })?;
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1272, 1696);
        let v = crate::ui::layout::ReferenceViewport::new(screen);
        let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
        books.open_book(store.library().books[0].clone(), &t)?;
        let reader = books.reader.as_mut().unwrap();
        reader.restore_text(Some(&crate::screens::text_sheet::ReaderResume::default()), &t);
        with_cx(&t, screen, |cx| {
            let point = v.rect(80., 280., 1., 1.).center();
            reader.on_gesture(Gesture::Down(point), cx);
            reader.on_gesture(Gesture::Tap(point), cx);
        });
        let block = store.root().join("settings.json.tmp");
        std::fs::create_dir(&block)?;
        assert!(books.before_settings().is_err());
        assert!(books.owns_save_recovery());
        let mut app = crate::app::App::new(&paperwhite(), t, Box::new(books));
        let net = std::sync::Arc::new(crate::screens::top_drawer::tests::FakeNet::new(false, false));
        app.set_services(crate::app::Services {
            store: store.clone(),
            waker: crate::platform::Waker::new(|| {}),
            net: net.clone(),
            wifi: net.keeper(),
        });
        app.frame();
        for (i, (x, y)) in [(if settings { 270. } else { 90. }, 386.), (270., 450.)].into_iter().enumerate() {
            let point = v.rect(x, y, 1., 1.).center();
            app.on_gesture(Gesture::Down(point));
            app.on_gesture(Gesture::Tap(point));
            app.frame();
            if i == 0 {
                assert!(app.relayout_state().open_book.is_some());
            }
        }
        let state = app.relayout_state();
        assert!(state.open_book.is_none() && !state.library_open);
        assert_eq!(state.settings.len(), usize::from(settings));
        assert!(block.is_dir(), "storage is still blocked");
        drop(app);
        std::fs::remove_dir_all(root)?;
    }
    Ok(())
}

#[test]
fn removed_reader_retains_failed_save_owner_and_retries_the_original_return() -> anyhow::Result<()> {
    for in_library in [false, true] {
        let (store, root) =
            collection_fixture(if in_library { "removed-recovery-library" } else { "removed-recovery-home" })?;
        let file = root.join("open.epub");
        std::fs::write(&file, b"source owned by the recording worker")?;
        let mut book = store.library().books[0].clone();
        book.path = file.clone();
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1236, 1648);
        let mut books =
            Books::with_library(&t, screen, Rc::new(Worker::stub()), store.clone(), Some(LibraryWorker::stub()));
        books.home_active = !in_library;
        books.open_book(book.clone(), &t).unwrap();
        let reader = books.reader.as_mut().unwrap();
        reader.restore_text(Some(&crate::screens::text_sheet::ReaderResume::default()), &t);
        let v = crate::ui::layout::ReferenceViewport::new(screen);
        with_cx(&t, screen, |cx| {
            // Real Text toggle creates a pending Reader-owned settings write.
            let point = v.rect(80., 280., 1., 1.).center();
            reader.on_gesture(Gesture::Down(point), cx);
            reader.on_gesture(Gesture::Tap(point), cx);
        });
        let block = store.root().join("settings.json.tmp");
        std::fs::create_dir(&block)?;
        std::fs::remove_file(file)?;
        with_cx(&t, screen, |cx| {
            books.on_return(cx);
            assert_eq!(books.reader.as_ref().unwrap().book_id(), book.id);
            assert!(books.owns_save_recovery(), "failed removal close retains its exact retry owner");
            assert!(cx.toast.is_none(), "no false removed/closed success notice");
        });
        let (mut canvas, mut text, mut icons) = renderers(screen.w, screen.h);
        books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
        if let Ok(dir) = std::env::var("VERSO_I51B_EVIDENCE") {
            crate::gfx::save_gray_png(
                &std::path::Path::new(&dir).join(if in_library {
                    "removed-reader-library-recovery.png"
                } else {
                    "removed-reader-home-recovery.png"
                }),
                screen.w as u32,
                screen.h as u32,
                canvas.gray_data(),
            )?;
        }
        std::fs::remove_dir(block)?;
        with_cx(&t, screen, |cx| {
            tap(&mut books, v.rect(270., 454., 1., 1.).center(), cx);
            assert!(books.reader.is_none(), "Retry completes through Books, after the durable gate");
            assert_eq!(books.is_in_library(), in_library, "removal retains the original Back destination");
        });
        assert!(!store.settings().typography.hyphenate);
        drop(books);
        std::fs::remove_dir_all(root)?;
    }
    Ok(())
}

#[test]
fn home_reader_uses_authoritative_position_and_returns_to_home() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("home-return")?;
    let mut index = store.library();
    index.books[0].metadata.language = "ru".into();
    store.save_library(&index)?;
    let book = index.books[0].clone();
    let state = BookState {
        position: crate::document::Position("authoritative-anchor".into()),
        last_opened: 7,
        progress: 1000,
        ..Default::default()
    };
    store.select_home_book(&book);
    store.save_book(&book.id, &state)?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = Books::with_store(&t, screen, Rc::new(Worker::stub()), store.clone());
    assert!(books.home.books.iter().any(|entry| entry.book.id == book.id && entry.book.metadata.language.is_empty()));
    assert_eq!(books.reading_book(&book.id).unwrap().metadata.language, "ru");
    with_cx(&t, screen, |cx| {
        let point = books.home_view.continue_cover.center();
        tap(&mut books, point, cx);
        assert!(books.reader.is_some());
        // Reader-owned overlays can push management through the outer
        // library screen, while retaining this reader and its query.
        books.reader.as_mut().unwrap().lookup("Hello", crate::screens::dictionary::Tab::Dictionary, cx);
        let manage = Point::new(screen.w / 2, screen.h - t.mm(20.0));
        books.on_gesture(Gesture::Down(manage), cx);
        assert!(matches!(books.on_gesture(Gesture::Tap(manage), cx), Action::Push(_)));
        assert!(books.reader.is_some());
        books.on_background(cx);
        assert!(!books.browsing_ready && books.index.books.is_empty());
        let mut updated = state.clone();
        updated.progress = 6789;
        store.save_book(&book.id, &updated).unwrap();
        books.returned(cx);
        assert!(books.is_home());
        assert_eq!(books.home.resume().unwrap().status.progress, 6789);
        assert_eq!(books.states.get(&book.id).unwrap().progress, 6789);
        assert!(!books.browsing_ready);
        assert_eq!(store.book(&book.id).position.0, "authoritative-anchor");
        books.home_active = false;
        books.navigation.folder = Some("/books/Fiction/Nested".into());
        books.refresh(&t);
        assert_eq!(books.states.get(&book.id).unwrap().progress, 6789);
    });
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn failed_open_from_home_returns_home_and_leaves_history_unchanged() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("home-failed-open")?;
    let index = store.library();
    for (i, b) in index.books.iter().take(3).enumerate() {
        store.save_book(
            &b.id,
            &BookState {
                position: crate::document::Position("exact".into()),
                last_opened: i as u64 + 1,
                ..Default::default()
            },
        )?;
    }
    store.rebuild_home_summary(&index)?;
    // A real library worker may resolve covers while the open fails.
    // Compare persisted history, which cover repair must not change.
    let history = || -> anyhow::Result<Vec<_>> {
        let summary: Summary = serde_json::from_slice(&std::fs::read(root.join("home.json"))?)?;
        Ok(summary.books.into_iter().map(|entry| (entry.book.id, entry.status)).collect())
    };
    let before = history()?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = Books::with_store(&t, screen, Rc::new(Worker::stub()), store.clone());
    assert_eq!(books.home_view.continue_id.as_deref(), Some("2"));
    with_cx(&t, screen, |cx| {
        // Open the oldest recent book, then fail before any page is shown.
        books.open("0".into(), cx);
        books.reader_reply(Reply::Error { generation: books.generation, message: "fixture open failure".into() }, cx);
        assert!(books.reader.as_ref().unwrap().open_error().is_some(), "full failure surface stays until Go back");
        assert_eq!(store.book("0").last_opened, 1);
        // The production Go back action returns through this same owner.

        books.returned(cx);
        assert!(books.is_home() && books.reader.is_none());
        assert_eq!(books.home.resume().unwrap().book.id, "2", "a failed open never becomes the resume book");
        assert!(!books.browsing_ready);
    });
    assert_eq!(history()?, before, "a failed open adds no history");
    assert_eq!(store.book("0").last_opened, 1);
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn opened_changed_reorders_recently_read_with_grid_flash_and_defers_for_touch_and_overlays() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("opened-live")?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
    books.folder_preview = FolderPreview::Icon;
    let nested = PathBuf::from("/books/Fiction/Nested");
    let run_cx = |books: &mut Books, f: &dyn Fn(&mut Books, &mut EventCx)| -> Vec<crate::platform::Update> {
        let mut forced = Vec::new();
        let mut toast = None;
        let mut needs_redraw = false;
        let mut cx = EventCx {
            theme: &t,
            screen,
            now: std::time::Instant::now(),
            toast: &mut toast,
            forced: &mut forced,
            needs_redraw: &mut needs_redraw,
            swipe: &mut None,
            battery: None,
            dark: false,
        };
        f(books, &mut cx);
        forced
    };
    let mark_opened = |books: &Books, id: &str, at: u64| -> anyhow::Result<()> {
        store.save_book(id, &BookState { last_opened: at, ..Default::default() })?;
        store.rebuild_home_summary(&books.index)?;
        Ok(())
    };

    // Leaf folder with 20 books (12 on page 1, 8 on page 2) in RecentlyRead + Icon mode.
    run_cx(&mut books, &|b, cx| {
        b.navigate(Some(nested.clone()), cx);
        b.set_sort(Sort::RecentlyRead, cx);
        b.go_to_page(0, cx);
    });
    assert_eq!(books.pager.pages, 2);
    let page2_first = books.books[12].id.clone();
    assert!(!books.visible_book_ids().contains(&page2_first));

    // Background opened_changed moving a page-2 book to the top reorders with a grid-only Clean flash.
    mark_opened(&books, &page2_first, 100)?;
    books.library.post_opened_changed();
    let updates = run_cx(&mut books, &|b, cx| b.on_background(cx));
    assert_eq!(books.visible_book_ids()[0], page2_first);
    assert_eq!(updates, vec![crate::platform::Update { rect: books.grid.rect(), mode: RefreshMode::Clean }]);

    // When the visible page's book IDs are unchanged (editing page-1 order while viewing page 2), skip the flash.
    let page1_second = books.books[1].id.clone();
    run_cx(&mut books, &|b, cx| b.go_to_page(1, cx));
    let page2_before = books.visible_book_ids();
    mark_opened(&books, &page1_second, 200)?;
    books.library.post_opened_changed();
    let updates = run_cx(&mut books, &|b, cx| b.on_background(cx));
    assert_eq!(books.visible_book_ids(), page2_before);
    assert!(updates.is_empty(), "unchanged visible page skips the Clean flash: {updates:?}");
    assert_eq!(books.books[0].id, page1_second, "off-screen page 1 still reordered");

    // Defer while touching or while an overlay is open, then apply once both end.
    run_cx(&mut books, &|b, cx| b.go_to_page(0, cx));
    let deferred_id = books.books[15].id.clone();
    mark_opened(&books, &deferred_id, 300)?;
    books.library.post_opened_changed();
    let updates = run_cx(&mut books, &|b, cx| {
        b.on_gesture(Gesture::Down(Point::new(1, 1)), cx);
        b.on_background(cx);
    });
    assert!(books.pending_opened);
    assert_ne!(books.visible_book_ids()[0], deferred_id);
    assert!(updates.is_empty());

    // Ending touch while an overlay is open still defers.
    books.open_sort_menu(&t);
    let updates = run_cx(&mut books, &|b, cx| {
        b.on_gesture(Gesture::Cancel(Point::new(1, 1)), cx);
    });
    assert!(books.pending_opened);
    assert_ne!(books.visible_book_ids()[0], deferred_id);
    assert!(updates.is_empty());

    // Closing the overlay consumes pending_opened and flashes the grid.
    books.overlay = None;
    let updates = run_cx(&mut books, &|b, cx| b.apply_pending(cx));
    assert!(!books.pending_opened);
    assert_eq!(books.visible_book_ids()[0], deferred_id);
    assert_eq!(updates, vec![crate::platform::Update { rect: books.grid.rect(), mode: RefreshMode::Clean }]);

    // Any explicit non-Home refresh() clears pending_opened.
    books.touching = true;
    books.library.post_opened_changed();
    run_cx(&mut books, &|b, cx| b.on_background(cx));
    assert!(books.pending_opened);
    books.refresh(&t);
    assert!(!books.pending_opened);
    books.touching = false;

    // Search in RecentlyRead also reorders live with a grid-only Clean flash.
    run_cx(&mut books, &|b, cx| {
        b.toggle_search(cx);
        b.search.as_mut().unwrap().keyboard.visible = false;
    });
    let search_target = books.books.last().unwrap().id.clone();
    assert_ne!(books.visible_book_ids()[0], search_target);
    mark_opened(&books, &search_target, 400)?;
    books.library.post_opened_changed();
    let updates = run_cx(&mut books, &|b, cx| b.on_background(cx));
    assert_eq!(books.visible_book_ids()[0], search_target);
    assert_eq!(updates, vec![crate::platform::Update { rect: books.grid.rect(), mode: RefreshMode::Clean }]);

    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn opened_changed_on_home_invalidates_warm_up_and_rearms_warm_due() -> anyhow::Result<()> {
    let (store, root) = warm_fixture("opened-home", 0)?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = Books::with_store(&t, screen, Rc::new(Worker::stub()), store.clone());
    wait_while(&mut books, &t, screen, |b| b.scanning || b.pending.is_none());
    assert!(books.is_home());

    // RecentlyRead + Icon on Home: opened_changed bumps warm_seq, re-arms warm_due,
    // and drops an in-flight WarmResult so old-order covers are not prefetched.
    books.sort = Sort::RecentlyRead;
    books.folder_preview = FolderPreview::Icon;
    books.warm_library(&t);
    let stale = wait_warm(&mut books);
    let seq = books.warm_seq;
    assert!(!books.warm_due);
    books.library.post_opened_changed();
    with_cx(&t, screen, |cx| books.on_background(cx));
    assert_ne!(books.warm_seq, seq);
    assert!(books.warm_due);
    assert_eq!(books.apply_warm(stale, &t), 0, "stale WarmResult must be dropped");
    assert!(!books.previews.has_order());

    // Non-Icon folder preview on Home also invalidates and re-arms warm_due in Title sort.
    books.sort = Sort::Title;
    books.folder_preview = FolderPreview::Stack;
    books.warm_due = false;
    let seq = books.warm_seq;
    books.library.post_opened_changed();
    with_cx(&t, screen, |cx| books.on_background(cx));
    assert_ne!(books.warm_seq, seq);
    assert!(books.warm_due);

    // Title + Icon on Home does not depend on opened.json: no unnecessary re-warm.
    books.sort = Sort::Title;
    books.folder_preview = FolderPreview::Icon;
    books.warm_due = false;
    let seq = books.warm_seq;
    books.library.post_opened_changed();
    with_cx(&t, screen, |cx| books.on_background(cx));
    assert_eq!(books.warm_seq, seq);
    assert!(!books.warm_due);

    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn sleep_and_quit_wait_for_navigation_and_failed_writes_show_a_toast() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("navigation-writer")?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
    books.pager.page = 1;
    books.save_navigation();
    // Sleep can come before the frame is presented; it still saves.
    books.on_sleep();
    assert_eq!(store.navigation().page(), 1);
    books.pager.page = 2;
    books.save_navigation();
    books.on_quit()?;
    assert_eq!(store.navigation().page(), 2);
    // A directory in place of the temporary file makes every write fail.
    let tmp = root.join("library-navigation.json.tmp");
    std::fs::create_dir(&tmp)?;
    books.pager.page = 0;
    books.save_navigation();
    books.after_present();
    assert!(books.navigation_error.is_none(), "presenting never waits for the write");
    with_cx(&t, screen, |cx| {
        let started = std::time::Instant::now();
        while books.navigation_error.is_none() && started.elapsed() < std::time::Duration::from_secs(5) {
            std::thread::yield_now();
            books.on_background(cx);
        }
        assert!(books.deadline().is_some());
        books.on_tick(cx);
        assert!(cx.toast.as_ref().unwrap().text.starts_with("Couldn't save library navigation"));
    });
    // Quitting retries the newest navigation and reports the failure once,
    // without refusing to exit.
    books.on_quit()?;
    assert!(books.navigation_error.take().is_some());
    assert_eq!(books.navigation_writer.errors().count(), 0);
    std::fs::remove_dir(&tmp)?;
    books.on_sleep();
    assert_eq!(store.navigation().page(), 0);
    assert!(books.navigation_error.is_none());
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn sleep_art_follows_the_last_book_when_search_or_collections_hide_continue() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("sleep-cover")?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/library3.epub");
    let b = &mut books.index.books[0];
    b.path = path.clone();
    b.metadata = library::epub::read(&path)?;
    let id = b.id.clone();
    covers::prepare_sleep(b, &store, 600, 800, false)?;
    b.path = root.join("source-book-removed.epub");
    books.set_book_state(id, BookState { last_opened: 10, ..Default::default() });
    books.home_view.continue_id = None;
    let cover = |books: &mut Books| matches!(books.sleep_art(600, 800), Some(SleepArt::Cover(_)));
    assert!(cover(&mut books));
    with_cx(&t, screen, |cx| books.toggle_search(cx));
    assert!(cover(&mut books));
    // Without a cover that decodes, the title and authors.
    let b = &mut books.index.books[0];
    (b.metadata.cover, b.path) = (None, root.join("gone.epub"));
    b.stamp.size += 1;
    let (title, authors) = (b.metadata.title.clone(), b.metadata.authors.clone());
    assert!(
        matches!(books.sleep_art(600, 800), Some(SleepArt::Title { title: t, authors: a }) if t == title && a == authors)
    );
    books.index.books[0].available = false;
    assert!(books.sleep_art(600, 800).is_none());
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn sleep_shows_pictures_by_setting_and_falls_back_to_the_cover() -> anyhow::Result<()> {
    use crate::library::sleep::{Pictures, Ready};
    use crate::store::{SleepOrder, SleepShow};
    let (store, root) = collection_fixture("sleep-pictures")?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/library3.epub");
    let b = &mut books.index.books[0];
    b.path = path.clone();
    b.metadata = library::epub::read(&path)?;
    let book = b.clone();
    covers::prepare_sleep(&book, &store, 600, 800, false)?;
    books.set_book_state(book.id.clone(), BookState { last_opened: 10, ..Default::default() });
    books.home_view.continue_id = None;
    // Prepared pictures: uniform grays, one that doesn't decode.
    let cache = store.sleep_cache_dir();
    std::fs::create_dir_all(&cache)?;
    let mut ready = Vec::new();
    for (name, gray) in [("a.png", 7), ("b.png", 9)] {
        let path = cache.join(name);
        image::GrayImage::from_pixel(600, 800, image::Luma([gray])).save(&path)?;
        ready.push(Ready { name: name.into(), path });
    }
    std::fs::write(cache.join("bad.png"), "not a png")?;
    let bad = Ready { name: "bad.png".into(), path: cache.join("bad.png") };
    let shown = |books: &mut Books| match books.sleep_art(600, 800) {
        Some(SleepArt::Picture(sleep::Picture { image: covers::CoverImage::Gray(img), alpha: None }, _)) => {
            match img.as_raw()[..] {
                [7, ..] if img.as_raw().iter().all(|&p| p == 7) => "a",
                [9, ..] if img.as_raw().iter().all(|&p| p == 9) => "b",
                _ => "picture",
            }
        }
        Some(SleepArt::Picture(..)) => "picture",
        Some(SleepArt::Cover(_)) => "cover",
        Some(SleepArt::Title { .. }) => "title",
        None => "Verso",
    };
    let show = |books: &mut Books, show, list: &[Ready]| {
        store.update_settings(|s| (s.sleep_show, s.sleep_order) = (show, SleepOrder::InOrder)).unwrap();
        books.library.set_sleep_pictures(Pictures { ready: list.to_vec(), skipped: 0 });
        let _ = std::fs::remove_file(cache.join(sleep::LAST));
    };
    // (Show, reading, without reader, with reader).
    let table = [
        (SleepShow::BookCover, ["cover", "cover"]),
        (SleepShow::Pictures, ["a", "a"]),
        (SleepShow::CoverWhileReading, ["a", "cover"]),
    ];
    for (setting, expected) in table {
        show(&mut books, setting, &ready);
        books.reader = None;
        let home = shown(&mut books);
        books.open_book(book.clone(), &t).unwrap();
        let reading = shown(&mut books);
        assert_eq!([home, reading], expected, "{setting:?}");
        // No ready pictures, or one that doesn't load: the cover.
        for list in [&[][..], std::slice::from_ref(&bad)] {
            show(&mut books, setting, list);
            books.reader = None;
            assert_eq!(shown(&mut books), "cover", "{setting:?}");
            books.open_book(book.clone(), &t).unwrap();
            assert_eq!(shown(&mut books), "cover", "{setting:?}");
        }
    }
    // In order, the name is saved once the frame is on the panel.
    show(&mut books, SleepShow::Pictures, &ready);
    assert_eq!(shown(&mut books), "a");
    assert_eq!(shown(&mut books), "a", "not saved before it's presented");
    books.after_sleep_present();
    assert_eq!(std::fs::read_to_string(cache.join(sleep::LAST))?, "a.png");
    assert_eq!(shown(&mut books), "b");
    books.after_sleep_present();
    assert_eq!(shown(&mut books), "a");
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn back_from_the_koreader_import_every_state_and_home_are_reloaded() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("koreader-import")?;
    let index = store.library();
    store.save_book(
        "3",
        &BookState { position: crate::document::Position("/v".into()), last_opened: 50, ..Default::default() },
    )?;
    store.rebuild_home_summary(&index)?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
    books.navigation.folder = Some("/books/Fiction/Nested".into());
    books.refresh(&t);
    assert_eq!(books.states.get("3").map(|s| s.last_opened), Some(50));
    assert_eq!(books.home.resume().unwrap().book.id, "3");
    // The import in Settings: book 7 read last in KOReader, 3 finished there.
    let imported = BookState {
        position: crate::document::Position("/k".into()),
        progress: 4000,
        last_opened: 90,
        ..Default::default()
    };
    let finished = BookState { finished: true, ..store.book("3") };
    // A scan that ended under Settings or setup left its summary untaken.
    books.library.post_home(store.home_summary().unwrap(), 0);
    let (written, error) = store.save_books(&[("7".into(), imported), ("3".into(), finished)], &mut |_, _| {});
    assert_eq!((written, error.is_none()), (2, true));
    store.rebuild_home_summary(&index)?;
    with_cx(&t, screen, |cx| {
        books.on_return(cx);
        books.on_background(cx);
    });
    assert!(books.states["3"].finished);
    assert_eq!(books.states["7"].progress, 4000);
    assert_eq!(books.home.resume().unwrap().book.id, "7", "Continue reading");
    assert!(books.home.recents(4).is_empty(), "finished book 3 stays out of Recent books");
    // Nothing new: nothing is reloaded.
    books.states.insert("3".into(), BookState::default());
    with_cx(&t, screen, |cx| books.on_return(cx));
    assert!(!books.states["3"].finished);
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn cached_official_update_notice_is_suppressed_in_the_fork() -> anyhow::Result<()> {
    let root = temp_root("update-notice");
    let state = verso_update::check::State {
        available: Some(Offer {
            version: "99.0.0".parse()?,
            released: "2026-12-01".into(),
            notes: "Faster page turns.".into(),
            components: vec!["app".into()],
            download: 6_100_000,
            unpacked: 7_000_000,
        }),
        ..Default::default()
    };
    let path = root.join("device").join(verso_update::check::STATE_PATH);
    std::fs::create_dir_all(path.parent().unwrap())?;
    std::fs::write(&path, serde_json::to_vec(&state)?)?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = Books::with_store(&t, screen, Rc::new(Worker::stub()), Store::at(root.clone()));
    books.refresh(&t);
    assert!(books.notice.is_none() && !books.update_dot, "cached official offers are disabled");
    std::fs::remove_dir_all(root).ok();
    Ok(())
}

#[test]
fn manual_refresh_triggers_rescan_and_toasts_on_completion() -> anyhow::Result<()> {
    let root = temp_root("manual-refresh");
    let library = root.join("books");
    std::fs::create_dir_all(&library)?;
    let store = Store::at(root.join("data"));
    store.save_library_folders(vec![library])?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = Books::with_store(&t, screen, Rc::new(Worker::stub()), store);
    // Let the initial startup scan settle without toasting.
    let toasts = wait_while(&mut books, &t, screen, |b| b.scanning || b.working);
    assert!(toasts.is_empty(), "startup scan never toasts: {toasts:?}");
    // Screen Refresh never scans. Explicit Library rescan still owns completion.
    let btn = books.rescan_action.rect().center();
    with_cx(&t, screen, |cx| tap(&mut books, btn, cx));
    assert!(books.manual_rescan.is_none() && !books.scanning);
    books.library.pause(true);
    books.manual_rescan = Some(books.library.rescan());
    books.scanning = true;
    let asked = books.manual_rescan.expect("a rescan was asked");
    assert!(books.scanning);
    std::thread::sleep(std::time::Duration::from_millis(50));
    books.library.post_status(crate::library::worker::Status {
        scanning: false,
        working: false,
        errors: Vec::new(),
        missing: Vec::new(),
        rescan: asked - 1,
        ..Default::default()
    });
    with_cx(&t, screen, |cx| {
        books.on_background(cx);
        assert!(cx.toast.is_none(), "an earlier pass doesn't announce the rescan");
    });
    assert!(books.scanning && books.manual_rescan.is_some());
    books.library.pause(false);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut toasted = None;
    while toasted.is_none() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(5));
        with_cx(&t, screen, |cx| {
            books.on_background(cx);
            if let Some(t) = cx.toast.take() {
                toasted = Some(t.text);
            }
        });
    }
    assert_eq!(toasted.as_deref(), Some("Library updated"));
    assert!(books.manual_rescan.is_none());
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

/// A library folder that's gone: Home and Library say so and offer Choose
/// folders, New folder is off, and waking looks for the folder again.
#[test]
fn a_missing_library_folder_offers_choose_folders_until_it_returns() -> anyhow::Result<()> {
    let root = temp_root("missing-folder");
    let library = root.join("epubs");
    let store = Store::at(root.join("data"));
    store.save_library_folders(vec![library.clone()])?;
    let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
    let mut books = Books::with_store(&t, screen, Rc::new(Worker::stub()), store);
    let toasts = wait_while(&mut books, &t, screen, |b| {
        b.scanning || b.working || b.home_message() != Some(HomeMessage::FolderMissing)
    });
    assert_eq!(toasts, ["Library scan needs attention. Open Library options → Scan diagnostics."]);
    assert!(books.errors.contains(&format!("Can't find the library folder {}", library.display())));
    assert_eq!(books.missing_roots, std::slice::from_ref(&library));
    with_cx(&t, screen, |cx| books.open_library(cx));
    assert!(books.missing_shown() && !books.new_folder.enabled);
    let (mut canvas, mut text, mut icons) = renderers(screen.w, screen.h);
    books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
    let choose = books.home_view.folders.rect();
    assert!(choose.y > books.grid.rect().y, "Choose folders sits under the message");
    with_cx(&t, screen, |cx| {
        books.on_gesture(Gesture::Down(choose.center()), cx);
        assert!(
            matches!(
                books.on_gesture(Gesture::Tap(choose.center()), cx),
                Action::OpenSettings(Some(crate::screens::settings::PageId::Library))
            ),
            "Choose folders opens Settings"
        );
    });
    // A wake's pass, posted here so the UI sees both ends: its start clears
    // the errors and its end reports the folder again, which isn't news.
    books.wake_rescan = Some((1, books.errors.clone()));
    for errors in [Vec::new(), books.errors.clone()] {
        let scanning = errors.is_empty();
        let missing = books.missing_roots.clone();
        books.library.post_status(crate::library::worker::Status {
            scanning,
            working: scanning,
            errors,
            missing,
            rescan: 1,
            ..Default::default()
        });
        with_cx(&t, screen, |cx| {
            books.on_background(cx);
            assert!(cx.toast.is_none(), "a wake doesn't toast the missing folder again");
        });
    }
    assert!(books.wake_rescan.is_none(), "the wake's pass ended");
    // Waking again during that pass, whose start cleared the errors, keeps
    // what was shown, so the real pass this wake starts doesn't toast either.
    let shown = books.errors.clone();
    books.wake_rescan = Some((1, shown.clone()));
    books.errors.clear();
    books.on_wake(std::time::Instant::now());
    assert_eq!(books.wake_rescan.as_ref().map(|(_, shown)| shown), Some(&shown));
    let toasts = wait_while(&mut books, &t, screen, |b| b.wake_rescan.is_some());
    assert!(toasts.is_empty(), "a second wake doesn't toast the missing folder again: {toasts:?}");
    std::fs::create_dir_all(&library)?;
    books.on_wake(std::time::Instant::now());
    wait_while(&mut books, &t, screen, |b| !b.missing_roots.is_empty());
    assert!(!books.missing_shown() && books.new_folder.enabled);
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

/// Saving the text-file rule in Settings rescans: the pass drops the
/// `.txt` book it hides.
#[test]
fn a_text_files_change_rescans() -> anyhow::Result<()> {
    let root = temp_root("text-files-change");
    let library = root.join("books");
    std::fs::create_dir_all(&library)?;
    std::fs::write(library.join("novel.txt"), "Once upon a time there was a bridge. ".repeat(2000))?;
    let store = Store::at(root.join("data"));
    store.save_library_folders(vec![library])?;
    let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
    let mut books = Books::with_store(&t, screen, Rc::new(Worker::stub()), store.clone());
    let listed = |books: &Books| books.library.current().books.iter().filter(|b| b.available).count();
    wait_while(&mut books, &t, screen, |b| b.scanning || b.working || listed(b) == 0);
    store.update_settings(|s| s.text_files = false)?;
    with_cx(&t, screen, |cx| books.apply_folder_changes(cx));
    assert!(books.scanning, "the new rule starts a pass");
    wait_while(&mut books, &t, screen, |b| b.scanning || b.working || listed(b) == 1);
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn finding_notices_stay_static_and_stop_when_done() -> anyhow::Result<()> {
    let root = temp_root("finding-dots");
    let library = root.join("books");
    std::fs::create_dir_all(&library)?;
    let store = Store::at(root.join("data"));
    store.save_library_folders(vec![library.clone()])?;
    let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
    let mut books = Books::with_library(&t, screen, Rc::new(Worker::stub()), store, Some(LibraryWorker::stub()));
    // Disable unrelated idle timers so deadline() isolates scanning_dots.
    books.warm_due = false;
    books.prelayout_due = false;
    let tick = |books: &mut Books, now: std::time::Instant| -> bool {
        let mut needs_redraw = false;
        books.on_tick(&mut EventCx {
            theme: &t,
            screen,
            now,
            toast: &mut None,
            forced: &mut vec![],
            needs_redraw: &mut needs_redraw,
            swipe: &mut None,
            battery: None,
            dark: false,
        });
        needs_redraw
    };

    assert!(books.is_home() && books.showing_finding_notice());
    let now = std::time::Instant::now();
    assert_eq!(books.deadline(), None);
    assert!(!tick(&mut books, now + std::time::Duration::from_secs(5)));
    let (mut canvas, mut text, mut icons) = renderers(screen.w, screen.h);
    let mut hints = Vec::new();
    books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
    assert!(!hints.iter().any(|h| h.mode == RefreshMode::Fast));
    with_cx(&t, screen, |cx| books.open_library(cx));
    assert!(!books.is_home() && books.showing_finding_notice());
    books.warm_due = false;
    books.prelayout_due = false;
    assert!(
        tick(&mut books, now + std::time::Duration::from_secs(6)),
        "Library refreshes its pane allocation independently of the static wait"
    );
    assert_eq!(books.deadline(), None);
    hints.clear();
    books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
    assert!(!hints.iter().any(|h| h.mode == RefreshMode::Fast));

    // Once scanning finishes, the finding notice and its timer stop.
    books.scanning = false;
    books.working = false;
    books.scanned = Some(vec![library]);
    with_cx(&t, screen, |cx| books.sync_scanning_dots(cx.now));
    assert!(!books.showing_finding_notice());
    assert_eq!(books.deadline(), None);

    // Also stops when books appear on Home even if scanning is still running.
    books.scanning = true;
    books.home_active = true;
    books.books.push(book(1));
    with_cx(&t, screen, |cx| books.sync_scanning_dots(cx.now));
    assert!(!books.showing_finding_notice());
    assert_eq!(books.deadline(), None);

    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn reopening_untagged_rtl_book_uses_saved_language_for_full_shaping() -> anyhow::Result<()> {
    use crate::document::TextShaping;
    use crate::library::language::{DETECTOR_VERSION, DetectedLanguage};
    let (store, root) = collection_fixture("reopen-untagged-rtl")?;
    let mut b = book(1);
    b.metadata.language.clear();
    b.metadata.title = "Untitled".into();
    let (recording, commands) = Worker::recording_stub();
    let writer = crate::store::position::Writer::new(store.clone(), b.id.clone(), recording.waker());
    writer.save_language(DetectedLanguage { code: "ar".into(), reliable: true, version: DETECTOR_VERSION });
    writer.flush()?;
    let t = Theme::for_dpi(300);
    let portrait = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&t, portrait, Rc::new(recording), store);
    books.open_book(b, &t).unwrap();
    let open = commands.try_iter().find_map(|c| match c {
        Command::Open { layout, language, .. } => Some((layout.shaping, language)),
        _ => None,
    });
    assert_eq!(open, Some((TextShaping::Full, "ar".into())));
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn complete_snapshot_keeps_prelayout_context_without_granting_finished_eligibility() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("next-book-snapshot")?;
    let index = store.library();
    let folder = PathBuf::from("/books/Fiction/Nested");
    let first = index
        .books
        .iter()
        .filter(|b| b.path.parent() == Some(folder.as_path()))
        .min_by(|a, b| a.path.cmp(&b.path))
        .unwrap()
        .clone();
    let expected_next = crate::document::prelayout::next_in_folder(&index, &first.path).cloned().unwrap();

    let t = Theme::for_dpi(300);
    let portrait = Rect::new(0, 0, 1272, 1696);
    let landscape = Rect::new(0, 0, 1696, 1272);
    let worker = Rc::new(Worker::stub());

    // Open from Home before any snapshot arrives: next_book starts empty.
    let mut books = Books::with_library(&t, portrait, worker.clone(), store.clone(), Some(LibraryWorker::stub()));
    assert!(books.is_home() && !books.browsing_ready && books.pending.is_none());
    books.open_book(first.clone(), &t).unwrap();
    assert_eq!(books.reader.as_ref().unwrap().cached_next_book(), None);

    // A partial scan checkpoint does not fill next_book.
    with_cx(&t, portrait, |cx| {
        books.receive(Snapshot { index: index.clone(), partial: true, revision: 1, ..Default::default() }, cx);
    });
    assert_eq!(books.reader.as_ref().unwrap().cached_next_book(), None);

    // A complete snapshot fills next_book even while the reader is open.
    with_cx(&t, portrait, |cx| {
        books.receive(Snapshot { index, partial: false, revision: 2, ..Default::default() }, cx);
    });
    assert_eq!(books.reader.as_ref().unwrap().cached_next_book(), Some(&expected_next));

    books
        .reader
        .as_mut()
        .unwrap()
        .restore_layout_tools(&RelayoutState { reader_finished: true, ..Default::default() }, &t);
    assert!(
        !books.reader.as_ref().unwrap().finished_next_visible(),
        "a cached prelayout candidate is not a checked recommendation"
    );
    // Rotating the screen from Home (without browsing_ready) preserves next_book
    // on the reopened reader via RelayoutState.
    let mut state = RelayoutState::default();
    books.relayout_state(&mut state);
    assert_eq!(state.next_book.as_ref(), Some(&expected_next));
    books.on_quit()?;
    drop(books);

    let mut rebuilt = Books::with_library(&t, landscape, worker, store, Some(LibraryWorker::stub()));
    rebuilt.reopen_after_relayout(&state, &t, None);
    assert!(rebuilt.is_home() && !rebuilt.browsing_ready);
    assert_eq!(rebuilt.reader.as_ref().unwrap().cached_next_book(), Some(&expected_next));
    assert!(
        !rebuilt.reader.as_ref().unwrap().finished_next_visible(),
        "rotation must query eligibility again instead of trusting cached folder context"
    );

    drop(rebuilt);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn explicit_relayout_restores_production_text_selector_and_font_child() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("text-relayout")?;
    let t = Theme::for_dpi(300);
    let portrait = Rect::new(0, 0, 1272, 1696);
    let landscape = Rect::new(0, 0, 1696, 1272);
    let worker = Rc::new(Worker::stub());
    let mut books = browsing_books(&t, portrait, worker.clone(), store.clone());
    books.open_book(books.index.books[0].clone(), &t).unwrap();
    let reader = books.reader.as_mut().unwrap();
    reader.restore_text(Some(&crate::screens::text_sheet::ReaderResume::default()), &t);
    let viewport = crate::ui::layout::ReferenceViewport::new(portrait);
    with_cx(&t, portrait, |cx| {
        for p in [viewport.rect(267.0, 352.0, 1.0, 1.0).center(), viewport.rect(90.0, 244.0, 1.0, 1.0).center()] {
            reader.on_gesture(Gesture::Down(p), cx);
            reader.on_gesture(Gesture::Tap(p), cx);
        }
    });
    let mut state = RelayoutState::default();
    books.relayout_state(&mut state);
    assert!(state.reader_text.is_some());
    books.on_quit()?;
    let mut rebuilt = Books::with_library(&t, landscape, worker, store.clone(), Some(LibraryWorker::stub()));
    rebuilt.reopen_after_relayout(&state, &t, None);
    assert_eq!(rebuilt.reader.as_ref().unwrap().text_resume(), state.reader_text);
    rebuilt.on_quit()?;
    drop(rebuilt);
    drop(books);
    drop(store);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn rotation_restores_menu_return_anchor_and_requires_fresh_screen_entry() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("i33-reader-navigation-rotation")?;
    let t = Theme::for_dpi(300);
    let worker = Rc::new(Worker::stub());
    let mut books = browsing_books(&t, Rect::new(0, 0, 1272, 1696), worker.clone(), store.clone());
    books.open_book(books.index.books[0].clone(), &t).unwrap();
    let reader = books.reader.as_mut().unwrap();
    let resume = crate::screens::reader_menu::Resume {
        book: reader.book_id().to_owned(),
        origin: Some(crate::document::Position("/body/section[2]/p[3]".into())),
        editing: true,
    };
    reader.open_menu(&t);
    reader.restore_navigation(Some(&resume));
    let mut state = RelayoutState::default();
    books.relayout_state(&mut state);
    assert_eq!(state.reader_navigation, Some(resume.clone()));
    let advanced = books.reader.as_ref().unwrap().advanced_typography();
    assert_eq!(state.reader_advanced_typography, Some(advanced));
    store.update_settings(|s| {
        s.text_shaping = crate::document::TextShaping::FreeType;
        s.hanging_punctuation = !advanced.1;
    })?;
    books.on_quit()?;
    let (worker, commands) = Worker::recording_stub();
    let mut rebuilt = Books::with_library(
        &t,
        Rect::new(0, 0, 1696, 1272),
        Rc::new(worker),
        store.clone(),
        Some(LibraryWorker::stub()),
    );
    rebuilt.reopen_after_relayout(&state, &t, None);
    assert_eq!(rebuilt.reader.as_ref().unwrap().navigation_resume(), Some(resume));
    assert!(rebuilt.reader.as_ref().unwrap().menu_open());
    assert_eq!(rebuilt.reader.as_ref().unwrap().advanced_typography(), advanced);
    let opens: Vec<_> = commands
        .try_iter()
        .filter_map(|command| match command {
            Command::Open { layout, .. } => Some((layout.shaping, layout.hanging_punctuation)),
            _ => None,
        })
        .collect();
    assert_eq!(opens, vec![advanced], "rotation must not issue an Open with next-book typography first");
    // A real subsequent book open reads the new persisted defaults.
    rebuilt.open_book(rebuilt.index.books[0].clone(), &t).unwrap();
    assert_eq!(
        rebuilt.reader.as_ref().unwrap().advanced_typography(),
        (crate::document::TextShaping::FreeType, !advanced.1)
    );
    rebuilt.on_quit()?;
    drop(rebuilt);
    drop(books);
    drop(store);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn unreadable_open_never_starts_default_layout_and_retry_rereads_authority() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("state-open-gate")?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let (worker, commands) = Worker::recording_stub();
    let mut books = browsing_books(&t, screen, Rc::new(worker), store.clone());
    let book = store.library().books[0].clone();
    let record = store.root().join("books").join(format!("{}.json", book.id));
    std::fs::create_dir_all(record.parent().unwrap())?;
    let damaged = b"{broken-position";
    std::fs::write(&record, damaged)?;
    assert!(books.open_book(book.clone(), &t).is_err());
    assert!(books.reader.is_none());
    assert!(
        !commands.try_iter().any(|c| matches!(c, Command::Open { .. })),
        "failed state read cannot start a default layout"
    );
    let prior = store.library().books[1].clone();
    books.open_book(prior.clone(), &t)?;
    commands.try_iter().for_each(drop);
    let generation = books.generation;
    let paused = books.library.paused();
    let selected = store.selected_home_book().unwrap().id;
    assert!(books.open_book(book.clone(), &t).is_err());
    assert_eq!(books.reader.as_ref().unwrap().book_id(), prior.id);
    assert_eq!(books.generation, generation);
    assert_eq!(books.library.paused(), paused);
    assert_eq!(store.selected_home_book().unwrap().id, selected);
    assert!(commands.try_iter().next().is_none(), "failed Open must not close or replace the old engine session");
    books.on_quit()?;
    crate::store::preservation_evidence("malformed-open-close", damaged, &std::fs::read(&record)?);
    let repaired = br#"{"position":"retained-anchor","future":{"opaque":7}}"#;
    std::fs::write(&record, repaired)?;
    books.open_book(book, &t).unwrap();
    assert!(
        commands.try_iter().any(|c| matches!(c, Command::Open { position, .. } if position.0 == "retained-anchor"))
    );
    books.reader.as_mut().unwrap().close()?;
    crate::store::preservation_evidence("repaired-unpresented-open-close", repaired, &std::fs::read(&record)?);
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn weak_library_open_close_and_readd_keep_authority_with_pending_results() -> anyhow::Result<()> {
    use crate::document::{Position, thread::Page};
    use crate::library::worker::{fingerprint_for_test, scan};
    use std::sync::Arc;

    // Only the engine's replies are controlled: Open, after_present, Close,
    // source deletion, index assignment and the position FIFO are real owners.
    fn render(books: &mut Books, t: &Theme, screen: Rect, number: usize) {
        let generation = books.generation;
        with_cx(t, screen, |cx| {
            books.reader_reply(
                Reply::Opened {
                    generation,
                    metadata: Default::default(),
                    toc: vec![],
                    page_map: Default::default(),
                    pages: 10,
                    current: number,
                    part: 0,
                    lost: false,
                    pdf: None,
                    contents_pending: false,
                    flows: vec![],
                    starts: vec![],
                },
                cx,
            );
            books.reader_reply(
                Reply::Page(Arc::new(Page {
                    generation,
                    number,
                    part: 0,
                    parts: 1,
                    color: crate::gfx::ColorMode::Gray8,
                    pixels: vec![255; (screen.w * screen.h) as usize].into(),
                    position: Position(format!("page-{number}")),
                    progress: number as u32 * 1000,
                    offset: None,
                    images: false,
                    annotation_revision: 0,
                    contrast: 0,
                    dark: false,
                    annotations: vec![],
                    painted: vec![],
                    links: vec![],
                    image_rects: vec![],
                })),
                cx,
            );
        });
    }

    for fingerprint in ["", "legacy-checksum"] {
        for metadata_pending in [false, true] {
            let dir = tempfile::tempdir()?;
            let root = dir.path().join("library");
            std::fs::create_dir(&root)?;
            let path = root.join("notes.md");
            let source = "# Notes\n\nA paragraph to read.\n";
            std::fs::write(&path, source)?;
            let store = Store::at(dir.path().join("data"));
            store.save_library_folders(vec![root.clone()])?;
            let mut checkpoint = None;
            let full = scan(&root, &Default::default(), false, &|| false, |index| checkpoint = Some(index.clone()))
                .unwrap()
                .index;
            let mut index = if metadata_pending { checkpoint.unwrap() } else { full.clone() };
            index.books[0].fingerprint = fingerprint.into();
            assert_eq!(index.books[0].metadata_pending, metadata_pending);
            let id = index.books[0].id.clone();
            store.save_library(&index)?;
            let saved = BookState {
                position: Position("retained-anchor".into()),
                progress: 2500,
                pinned_at: 17,
                extra: [("future".into(), serde_json::json!({"opaque": 7}))].into(),
                ..Default::default()
            };
            store.save_book(&id, &saved)?;
            let record = store.root().join("books").join(format!("{id}.json"));
            let before = std::fs::read(&record)?;
            let (t, screen) = (Theme::for_dpi(150), Rect::new(0, 0, 600, 800));
            let (worker, commands) = Worker::recording_stub();
            let mut books = browsing_books(&t, screen, Rc::new(worker), store.clone());
            with_cx(&t, screen, |cx| books.open(id.clone(), cx));
            assert!(
                commands.try_iter().any(|c| matches!(c, Command::Open { position, .. } if position == saved.position))
            );
            render(&mut books, &t, screen, 1);
            assert_eq!(std::fs::read(&record)?, before, "rendering is not presentation");
            books.after_present();
            with_cx(&t, screen, |cx| {
                books.on_top_drawer_book(TopDrawerBookAction::CloseBook, cx);
            });
            assert!(books.reader.is_none());
            let state = store.book_checked(&id)?;
            assert_eq!(state.position.0, "page-1");
            assert_eq!(state.pinned_at, 17);
            assert_eq!(state.extra, saved.extra);
            let before_enrollment = std::fs::read(&record)?;

            // Reopen while enrollment is still weak; its completed metadata/hash
            // publication arrives only after this Reader has captured ownership.
            with_cx(&t, screen, |cx| books.open(id.clone(), cx));
            let mut enrolled = full;
            assert_eq!(enrolled.books[0].id, id);
            enrolled.books[0].fingerprint = fingerprint_for_test(&path)?;
            store.save_library(&enrolled)?;
            with_cx(&t, screen, |cx| {
                books.receive(Snapshot { index: enrolled.clone(), revision: 1, ..Default::default() }, cx);
            });
            assert_eq!(books.open_book_id(), Some(id.as_str()));
            assert_eq!(
                std::fs::read(&record)?,
                before_enrollment,
                "metadata/hash publication cannot replace BookState"
            );
            render(&mut books, &t, screen, 2); // frame still awaits presentation
            let deleted = crate::library::files::delete_book(&id, &path, &store)?;
            assert!(deleted.state_error.is_none() && deleted.sidecar_error.is_none());
            assert!(!record.exists());
            for change in deleted.changes {
                change.apply(&mut enrolled);
            }
            std::fs::write(&path, source)?;
            let readded = scan(&root, &enrolled, false, &|| false, |_| {}).unwrap().index;
            assert_eq!(readded.books[0].id, id, "same legacy ID deliberately exercises removal ABA");
            store.save_library(&readded)?;
            let mut fresh = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
            with_cx(&t, screen, |cx| fresh.open(id.clone(), cx));
            render(&mut fresh, &t, screen, 3);
            fresh.after_present();
            fresh.reader.as_mut().unwrap().close()?;
            assert_eq!(store.book_checked(&id)?.position.0, "page-3");
            let replacement = std::fs::read(&record)?;
            books.after_present();
            books.reader.as_mut().unwrap().close()?;
            assert_eq!(
                std::fs::read(&record)?,
                replacement,
                "late old frame/Close cannot overwrite re-added authority"
            );
        }
    }
    Ok(())
}
