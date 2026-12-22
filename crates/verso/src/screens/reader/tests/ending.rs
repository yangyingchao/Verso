//! Opening and ending a book: reading speed, failed opens, finishing and
//! the end sheet.

use super::*;
use crate::screens::reader::draw::bar_data;

#[test]
fn forward_turns_measure_reading_speed_and_it_is_saved_and_carried_over() -> anyhow::Result<()> {
    use crate::geom::Point;
    let theme = Theme::for_dpi(150);
    let (mut r, _commands) = test_reader("reading-speed");
    let store = r.store.clone();
    r.reading_speed(None, None);
    r.pages = 40;
    r.layout = LayoutState::Idle { trying: false };
    let start = Instant::now();
    let mut clock = start;
    // Taps 30 s apart unless said otherwise; each turn reads 600 characters.
    let mut tap = |r: &mut Reader, x: i32, wait: u64| {
        clock += Duration::from_secs(wait);
        let next = if x > 400 { r.target + 1 } else { r.target.saturating_sub(1) };
        r.cache.insert(text_page(next), (r.target, 0));
        at(clock, &theme, |cx| {
            r.on_gesture(Gesture::Tap(Point::new(x, 400)), cx);
        });
        r.navigation_presented_at(clock);
        r.after_present();
    };
    at(start, &theme, |cx| r.receive(Reply::Page(text_page(0)), cx));
    r.navigation_presented_at(start);
    for _ in 0..4 {
        tap(&mut r, 550, 30);
    }
    assert_eq!(r.bars.speed.value(), None, "four samples aren't enough");
    let shown = |r: &Reader| {
        let d = bar_data(&r.toc, &r.metadata, &r.page_map, r.shown.as_deref(), r.target, r.pages, &r.bars);
        (d.speed, d.speed_estimated)
    };
    assert_eq!(shown(&r), (Some(crate::reader::speed::TYPICAL_CHARS_PER_SEC), true), "a typical speed meanwhile");
    tap(&mut r, 550, 30);
    assert_eq!(r.bars.speed.value(), Some(20.0));
    assert_eq!(shown(&r), (Some(20.0), false));
    assert_eq!(r.bars.speed.samples, 5);
    // Skimming and stepping away aren't samples.
    tap(&mut r, 550, 1);
    tap(&mut r, 550, 600);
    assert_eq!(r.bars.speed.samples, 5);
    // The menu interrupts the page shown under it.
    tap(&mut r, 550, 30);
    assert_eq!(r.bars.speed.samples, 6);
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Tap(Point::new(300, 750)), cx);
    });
    assert!(matches!(r.overlay, Overlay::Menu(_)));
    r.overlay = Overlay::None;
    tap(&mut r, 550, 30);
    assert_eq!(r.bars.speed.samples, 6, "the page under the menu isn't timed");
    // Back and forward again re-reads: no sample until a new page is read.
    tap(&mut r, 50, 30);
    tap(&mut r, 550, 30);
    assert_eq!(r.bars.speed.samples, 6);
    tap(&mut r, 550, 30);
    assert_eq!(r.bars.speed.samples, 7);
    // Sleep interrupts too.
    r.on_sleep();
    tap(&mut r, 550, 30);
    assert_eq!(r.bars.speed.samples, 7);

    // Saved with the position, without an extra write per turn.
    r.flush_position()?;
    let saved = store.book("book").reading_speed.expect("speed saved with the position");
    assert_eq!(saved, r.bars.speed);
    // Sleep wrote the global average; closing writes it again only after new samples.
    tap(&mut r, 550, 30);
    r.close()?;
    drop(r);
    let global = store.reading_speed().expect("carried over to other books");
    assert_eq!(global, store.book("book").reading_speed.unwrap());

    // Another book starts from it, and adding a sample grows the global
    // sample count rather than resetting it to the book's seeded count.
    let (mut other, _) = test_reader("reading-speed");
    other.reading_speed(store.book("other").reading_speed, store.reading_speed());
    assert_eq!(other.bars.speed.value(), Some(20.0));
    assert_eq!(other.bars.speed.samples, crate::reader::speed::ESTABLISHED);
    other.pages = 40;
    other.layout = LayoutState::Idle { trying: false };
    at(clock, &theme, |cx| other.receive(Reply::Page(text_page(0)), cx));
    other.navigation_presented_at(clock);
    other.cache.insert(text_page(1), (0, 0));
    at(clock + Duration::from_secs(30), &theme, |cx| {
        other.on_gesture(Gesture::Tap(Point::new(550, 400)), cx);
    });
    other.navigation_presented_at(clock + Duration::from_secs(30));
    other.after_present();
    other.close()?;
    drop(other);
    assert_eq!(store.reading_speed().unwrap().samples, global.samples + 1);
    std::fs::remove_dir_all(std::env::temp_dir().join(format!("verso-reading-speed-{}", std::process::id())))?;
    Ok(())
}

#[test]
fn only_the_bare_page_is_timed_and_closing_writes_the_sitting() -> anyhow::Result<()> {
    use crate::geom::Point;
    let theme = Theme::for_dpi(150);
    let (mut r, _commands) = test_reader("reading-stats");
    let store = r.store.clone();
    r.pages = 40;
    r.layout = LayoutState::Idle { trying: false };
    let start = Instant::now();
    // This scenario tests eligibility, not midnight splitting (covered by the
    // tracker tests). A virtual 120 seconds must not cross the host's midnight.
    let unix = crate::stats::Day::parse("2026-12-01").unwrap().start(0) + 9 * 3600;
    let moment = |secs: u64| Moment { mono: start + Duration::from_secs(secs), unix: unix + secs };
    let close_menu = |r: &mut Reader| r.overlay = Overlay::None;
    at(start, &theme, |cx| r.receive(Reply::Page(text_page(0)), cx));
    r.track_reading(moment(0));
    // The menu, then the Top Drawer (or a prompt) over the page.
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Tap(Point::new(300, 750)), cx);
    });
    assert!(matches!(r.overlay, Overlay::Menu(_)));
    r.track_reading(moment(20));
    close_menu(&mut r);
    r.track_reading(moment(30));
    r.covered = true;
    r.track_reading(moment(50));
    r.covered = false;
    r.track_reading(moment(60));
    // A turn counts the page once; then the last page until close.
    r.cache.insert(text_page(1), (r.target, 0));
    at(start + Duration::from_secs(90), &theme, |cx| {
        r.on_gesture(Gesture::Tap(Point::new(550, 400)), cx);
    });
    r.track_reading(moment(90));
    r.stats.stop(moment(120));
    r.close()?;
    let stats = store.book("book").stats.expect("written on close");
    assert_eq!((stats.read_secs, stats.read_pages, stats.sessions), (20 + 20 + 30 + 30, 2, 1));
    assert_eq!(stats.read_chars, 0, "the first page was interrupted");
    drop(r);
    remove_store("reading-stats");
    Ok(())
}

#[test]
fn failed_opens_keep_state_successful_presentation_unhides_keeps_finished_and_saves_preserve_later_flags()
-> anyhow::Result<()> {
    let root = std::env::temp_dir().join(format!("verso-reader-library-{}", std::process::id()));
    let store = Store::at(root.clone());
    let saved = BookState {
        position: Position("old".into()),
        finished: true,
        hidden_from_continue: true,
        last_opened: 10,
        dictionary_set: Some("english".into()),
        ..Default::default()
    };
    store.save_book("book", &saved)?;
    let screen = Rect::new(0, 0, 20, 20);
    let mut r = Reader::new(
        screen,
        Rc::new(Worker::stub()),
        store.clone(),
        "book".into(),
        1,
        store.settings(),
        Vec::new(),
        saved.position,
    );
    let theme = Theme::for_dpi(300);
    let mut toast = None;
    let mut forced = Vec::new();
    let mut cx = EventCx {
        theme: &theme,
        screen,
        now: Instant::now(),
        toast: &mut toast,
        forced: &mut forced,
        needs_redraw: &mut false,
        swipe: &mut None,
        battery: None,
        dark: false,
    };
    r.receive(Reply::Error { generation: 1, message: "failed open".into() }, &mut cx);
    assert!(cx.toast.is_none(), "without a page, the error is shown once, by the screen itself");
    r.after_present();
    assert!(r.open_error().is_some());
    assert!(store.book("book").finished && store.book("book").hidden_from_continue);
    assert_eq!(store.book("book").last_opened, 10);
    let page = |number| {
        Arc::new(Page {
            generation: 1,
            number,
            part: 0,
            parts: 1,
            color: crate::gfx::ColorMode::Gray8,
            pixels: vec![255; 400].into(),
            position: Position(format!("page-{number}")),
            progress: 2500,
            offset: None,
            images: false,
            annotation_revision: 0,
            contrast: 0,
            dark: false,
            annotations: vec![],
            painted: vec![],
            links: vec![],
            image_rects: vec![],
        })
    };
    r.receive(
        Reply::Opened {
            contents_pending: false,
            generation: 1,
            metadata: Metadata::default(),
            toc: Vec::new(),
            page_map: Default::default(),
            pages: 10,
            current: 0,
            part: 0,
            pdf: None,
            lost: false,
            flows: vec![],
            starts: vec![],
        },
        &mut cx,
    );
    r.receive(Reply::Page(page(0)), &mut cx);
    // A render reply alone must not overwrite the old place before presentation.
    assert_eq!(store.book("book").position.0, "old");
    r.after_present();
    r.flush_position()?;
    let mut state = store.book("book");
    // Finished is sticky: opening only unhides.
    assert!(state.finished && !state.hidden_from_continue);
    assert!(state.last_opened > 10);
    assert_eq!(state.dictionary_set.as_deref(), Some("english"));
    state.dictionary_set = Some("russian".into());
    state.hidden_from_continue = true;
    store.save_book("book", &state)?;
    r.target = 1;
    r.receive(Reply::Page(page(1)), &mut cx);
    r.after_present();
    r.flush_position()?;
    assert!(store.book("book").hidden_from_continue);
    assert_eq!(store.book("book").position.0, "page-1");
    assert_eq!(store.book("book").dictionary_set.as_deref(), Some("russian"));
    // Cached neighbours, stale generations and an undisplayed target must
    // not replace the last submitted position at any lifecycle barrier.
    r.receive(Reply::Page(page(2)), &mut cx);
    let mut stale = (*page(0)).clone();
    stale.generation = 0;
    r.receive(Reply::Page(Arc::new(stale)), &mut cx);
    r.target = 3;
    r.receive(Reply::Page(page(3)), &mut cx);
    r.on_sleep();
    assert_eq!(store.book("book").page, 1);
    r.on_quit()?;
    assert_eq!(store.book("book").page, 1);
    r.close()?;
    assert_eq!(store.book("book").page, 1);
    // Close let the pages go; page 3 arrives again for the rest.
    r.receive(Reply::Page(page(3)), &mut cx);
    r.after_present();
    r.on_sleep();
    assert_eq!(store.book("book").page, 3);
    r.target = 4;
    r.receive(Reply::Page(page(4)), &mut cx);
    r.after_present();
    r.on_quit()?;
    assert_eq!(store.book("book").page, 4);
    r.target = 5;
    r.receive(Reply::Page(page(5)), &mut cx);
    r.after_present();
    r.close()?;
    assert_eq!(store.book("book").page, 5);

    // An actual filesystem failure is visible, blocks close/exit, and
    // survives sleep until recovery. Retrying saves the latest display.
    *cx.toast = None;
    let backup = root.with_extension("backup");
    std::fs::rename(&root, &backup)?;
    std::fs::write(&root, b"blocked directory")?;
    r.target = 6;
    r.receive(Reply::Page(page(6)), &mut cx);
    r.after_present();
    assert!(r.persistence.flush().is_err());
    *cx.needs_redraw = false;
    r.on_background(&mut cx);
    assert!(cx.toast.is_none(), "recovery is the sole save-failure feedback surface");
    assert!(matches!(r.recovery.as_ref().unwrap().intent, recovery::Intent::Reading));
    assert!(*cx.needs_redraw, "recovery must present without relying on a toast to invalidate the frame");
    assert!(r.save_error.is_some());
    *cx.toast = None;
    r.on_background(&mut cx);
    assert!(cx.toast.is_none(), "an unrelated wakeup doesn't toast the same failure again");
    assert!(r.close().is_err());
    assert!(r.on_quit().is_err());
    r.on_sleep();
    assert!(r.save_error.is_some());
    std::fs::remove_file(&root)?;
    std::fs::rename(&backup, &root)?;
    r.close()?;
    assert!(r.save_error.is_none());
    assert_eq!(store.book("book").page, 6);
    drop(r);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

/// A reader on page `at` of a laid-out book with `pages` pages, its
/// label loaded from `saved` as on open.
fn end_reader(name: &str, pages: usize, at: usize, saved: BookState) -> (Reader, std::sync::mpsc::Receiver<Command>) {
    remove_store(name);
    let (mut r, commands) = test_reader(name);
    r.store.save_book("book", &saved).unwrap();
    r.finished = saved.finished;
    r.rereading = saved.finished && saved.rereading;
    r.did_not_finish = saved.did_not_finish && !saved.finished;
    r.pages = pages;
    r.layout = LayoutState::Idle { trying: false };
    r.target = at;
    r.shown = Some(test_page(1, at));
    (r, commands)
}

fn tap_side(r: &mut Reader, theme: &Theme, forward: bool, next: usize) -> Action {
    let action = tap_unpresented(r, theme, forward, next);
    r.after_present();
    action
}

/// `tap_side` without the frame reaching the screen.
fn tap_unpresented(r: &mut Reader, theme: &Theme, forward: bool, next: usize) -> Action {
    r.cache.insert(test_page(1, next), (r.target, 0));
    let p = crate::geom::Point::new(if forward { 550 } else { 50 }, 400);
    let mut action = Action::None;
    test_cx(theme, |cx| {
        r.on_gesture(Gesture::Down(p), cx);
        action = r.on_gesture(Gesture::Tap(p), cx);
    });
    action
}

fn saved_state(r: &mut Reader) -> BookState {
    r.persistence.flush().unwrap();
    r.store.book("book")
}

#[test]
fn jumps_never_mark_the_book_and_a_forward_turn_onto_the_last_page_does() {
    let theme = Theme::for_dpi(150);
    let name = "end-jumps";
    let (mut r, commands) = end_reader(name, 5, 3, BookState::default());
    let not_marked = |r: &mut Reader, how: &str| {
        assert_eq!(r.shown.as_ref().unwrap().number, 4, "{how}: on the last page");
        assert!(!r.finished && !saved_state(r).finished, "{how} doesn't mark");
        place(r, 3);
    };
    // The progress slider, even by one page.
    r.cache.insert(test_page(1, 4), (3, 0));
    test_cx(&theme, |cx| r.go_to(4, false, cx));
    r.after_present();
    not_marked(&mut r, "the slider");
    // Contents, search hits, links, footnotes, bookmarks and Go there all
    // jump to a position: one already laid out, and one the book thread finds.
    r.cache.insert(test_page(1, 4), (3, 0));
    test_cx(&theme, |cx| {
        r.jump_position(Some(4), Position("page-4".into()), cx);
    });
    not_marked(&mut r, "a jump to a cached page");
    r.cache.reset(1);
    test_cx(&theme, |cx| {
        r.jump_away(None, Position("page-4".into()), cx);
        let jump = r.jump;
        assert!(jump > 0);
        r.receive(Reply::Jumped { jump, page: test_page(1, 4) }, cx);
    });
    not_marked(&mut r, "a jump the book thread finds");
    // A layout change that lands on the last page.
    r.layout = LayoutState::Running { trying: false, notice: Notice::Hidden };
    r.target = 4;
    test_cx(&theme, |cx| r.receive(Reply::Page(test_page(1, 4)), cx));
    not_marked(&mut r, "a layout change");
    // Opening at the saved position on the last page.
    let (mut opened, _opened_commands) = end_reader("end-jumps-open", 5, 0, BookState::default());
    opened.shown = None;
    opened.layout = LayoutState::Running { trying: false, notice: Notice::Hidden };
    test_cx(&theme, |cx| {
        opened.receive(
            Reply::Opened {
                contents_pending: false,
                generation: 1,
                metadata: Metadata::default(),
                toc: Vec::new(),
                page_map: Default::default(),
                pages: 5,
                current: 4,
                part: 0,
                pdf: None,
                lost: false,
                flows: vec![],
                starts: vec![],
            },
            cx,
        );
        opened.receive(Reply::Page(test_page(1, 4)), cx);
    });
    opened.after_present();
    not_marked(&mut opened, "the position restored on open");

    place(&mut r, 4);
    tap_unpresented(&mut r, &theme, true, 4);
    assert!(matches!(r.overlay, Overlay::End(_)));
    r.on_sleep();
    r.after_present();
    assert!(!r.finished && !saved_state(&mut r).finished, "unseen End cannot mark completion after wake");
    place(&mut r, 3);
    r.save_pending = true;

    // Like its position, the mark waits for the page to reach the screen:
    // a sleep before then saves neither, the frame after waking both.
    r.after_present();
    tap_unpresented(&mut r, &theme, true, 4);
    r.on_sleep();
    let state = r.store.book("book");
    assert!(!state.finished && state.page == 3, "nothing saved for an unseen page");
    // A forward turn onto the last page marks it, with nothing drawn but the page.
    r.after_present();
    assert!(matches!(r.overlay, Overlay::None));
    let state = saved_state(&mut r);
    assert!(state.finished && !state.rereading && state.status_at > 0 && state.page == 4);
    let _ = commands.try_iter().count();
    drop((r, opened));
    remove_store(name);
    remove_store("end-jumps-open");
}

#[test]
fn finished_v2_retains_undo_dismissal_and_home_without_trusting_cached_next() {
    use crate::geom::Point;
    let theme = Theme::for_dpi(150);
    let name = "end-sheet";
    let (mut r, _commands) = end_reader(name, 5, 4, BookState::default());
    // Three books in the folder, in natural order: 1, 2, 10.
    let folder = std::path::Path::new("/books/series");
    let books: Vec<_> = ["Book 10", "Book 2", "Book 1"]
        .iter()
        .enumerate()
        .map(|(i, title)| {
            let mut book = crate::library::selection_tests::book(i);
            book.path = folder.join(format!("{title}.epub"));
            book.metadata.title = format!("The {title}");
            book
        })
        .collect();
    let mut elsewhere = crate::library::selection_tests::book(7);
    elsewhere.path = "/books/Book 3.epub".into();
    let index = crate::library::LibraryIndex {
        version: crate::library::LibraryIndex::VERSION,
        books: [books.clone(), vec![elsewhere]].concat(),
        empty_folders: vec![],
        ..Default::default()
    };
    r.store.save_library(&index).unwrap();
    r.book_path = Some(folder.join("Book 2.epub"));
    r.metadata.title = "The Book 2".into();
    let open = |r: &mut Reader| {
        tap_side(r, &theme, true, 4);
        let Overlay::End(sheet) = &r.overlay else { panic!("the sheet opens") };
        sheet.buttons()
    };

    // Without a snapshot-provided next_book, opening the sheet does not parse
    // `library.json` on the UI thread.
    let (undo, _, next) = open(&mut r);
    assert!(next.is_none() && r.next_book.is_none(), "never reads library.json on the UI thread");
    tap_at(&mut r, &theme, undo.center());
    r.next_book(crate::document::prelayout::next_in_folder(&index, &folder.join("Book 2.epub")).cloned());

    // Reached by a jump, so not yet marked: the tap past marks it, once
    // the sheet is on screen.
    tap_unpresented(&mut r, &theme, true, 4);
    assert!(!saved_state(&mut r).finished, "not before the sheet shows");
    r.after_present();
    let Overlay::End(sheet) = &r.overlay else { panic!("the sheet opens") };
    let (undo, _, next) = sheet.buttons();
    assert!(next.is_none(), "legacy next-in-folder is not verified Finished V2 eligibility");
    assert_eq!(r.next_book.as_ref().map(|b| b.metadata.title.as_str()), Some("The Book 10"));
    let marked = saved_state(&mut r);
    assert!(marked.finished && marked.status_at > 0);
    // Undo unmarks it and closes the sheet.
    tap_at(&mut r, &theme, undo.center());
    assert!(matches!(r.overlay, Overlay::None));
    let undone = saved_state(&mut r);
    assert!(!undone.finished && !undone.rereading && undone.status_at >= marked.status_at);
    // Tapping past again marks it again. A tap outside, a backward swipe
    // and the back button close the sheet; the book stays finished.
    open(&mut r);
    assert!(saved_state(&mut r).finished);
    tap_at(&mut r, &theme, Point::new(300, 100));
    assert!(matches!(r.overlay, Overlay::None) && r.target == 4);
    open(&mut r);
    r.cache.insert(test_page(1, 3), (4, 0));
    test_cx(&theme, |cx| {
        r.on_gesture(
            Gesture::Swipe { dir: Direction::Right, from: Point::new(100, 400), to: Point::new(500, 400) },
            cx,
        );
    });
    assert!(matches!(r.overlay, Overlay::None) && r.shown.as_ref().unwrap().number == 3, "closed and turned back");
    place(&mut r, 4);
    open(&mut r);
    r.cache.insert(test_page(1, 3), (4, 0));
    test_cx(&theme, |cx| {
        r.on_key(KeyAction::PageNext, cx);
        assert!(matches!(r.overlay, Overlay::End(_)), "forward does nothing over the sheet");
        r.on_key(KeyAction::PagePrev, cx);
    });
    assert!(matches!(r.overlay, Overlay::None) && r.shown.as_ref().unwrap().number == 3);
    assert!(saved_state(&mut r).finished);
    // A cached next-in-folder cannot bypass the new checked Library query.
    place(&mut r, 4);
    let (_, home, next) = open(&mut r);
    assert!(next.is_none());
    tap_at(&mut r, &theme, home.center());
    assert!(matches!(r.take_leave(), Leave::Home));
    assert!(r.store.book("book").finished);
    drop(r);

    // The last book in the folder: no Next, and Home goes home.
    let (mut r, _commands) = end_reader(name, 1, 0, BookState::default());
    r.book_path = Some(folder.join("Book 10.epub"));
    tap_side(&mut r, &theme, true, 0);
    let Overlay::End(sheet) = &r.overlay else { panic!("a one-page book's sheet") };
    let (_, home, next) = sheet.buttons();
    assert!(next.is_none(), "no next book at the end of the folder");
    tap_at(&mut r, &theme, home.center());
    assert!(matches!(r.take_leave(), Leave::Home));
    assert!(r.store.book("book").finished, "saved on close");
    drop(r);
    remove_store(name);
}

#[test]
fn the_finished_sheet_counts_saved_and_unwritten_reading() {
    let theme = Theme::for_dpi(150);
    let name = "end-read";
    // The sheet's line after the last page was read for `secs`, unwritten.
    let read_line = |saved: BookState, secs: u64| {
        let (mut r, _commands) = end_reader(name, 5, 4, saved.clone());
        r.stats_saved = saved.stats.unwrap_or_default();
        if secs > 0 {
            let at =
                Moment { mono: Instant::now() - Duration::from_secs(secs), unix: crate::update::unix_now() - secs };
            r.stats.show(at, PageMark { generation: 1, number: 4, offset: None }, Turn::Jump);
        }
        tap_side(&mut r, &theme, true, 4);
        let Overlay::End(sheet) = &r.overlay else { panic!("the sheet opens") };
        let line = sheet.read().map(str::to_owned);
        drop(r);
        remove_store(name);
        line
    };
    let earlier = crate::stats::BookStats {
        read_secs: 3600,
        days_read: 2,
        last_read_day: "2020-01-02".into(),
        ..Default::default()
    };
    let saved = BookState { stats: Some(earlier), ..Default::default() };
    assert_eq!(read_line(saved.clone(), 0).as_deref(), Some("Reading time · 1 h"));
    // Today's sitting, not yet written, adds its time and its day.
    assert_eq!(read_line(saved, 120).as_deref(), Some("Reading time · 1 h 2 min"));
    assert_eq!(read_line(BookState::default(), 120).as_deref(), Some("Reading time · 2 min"), "read in one sitting");
    assert_eq!(read_line(BookState::default(), 30), None, "under a minute");
}

#[test]
fn a_pdf_is_finished_only_by_turning_onto_the_last_part_of_the_last_page() {
    let (mut r, _commands) = end_reader("end-pdf-parts", 5, 3, BookState::default());
    let part = |part| Page { part, parts: 2, ..(*test_page(1, 4)).clone() };
    r.turned_forward_onto(&part(0));
    assert!(!r.finished);
    r.turned_forward_onto(&part(1));
    assert!(r.finished);
    drop(r);
    remove_store("end-pdf-parts");
}

#[test]
fn turning_pages_in_a_finished_book_rereads_it_until_the_end_again() {
    let theme = Theme::for_dpi(150);
    let name = "end-reread";
    let finished = BookState { finished: true, status_at: 100, ..Default::default() };
    let (mut r, _commands) = end_reader(name, 5, 1, finished.clone());
    // Looking around: a backward turn and a jump don't start a re-read.
    tap_side(&mut r, &theme, false, 0);
    r.cache.insert(test_page(1, 2), (2, 0));
    test_cx(&theme, |cx| {
        r.jump_position(Some(2), Position("page-2".into()), cx);
    });
    assert_eq!(r.shown.as_ref().unwrap().number, 2);
    r.after_present();
    let state = saved_state(&mut r);
    assert!(state.finished && !state.rereading);
    // The first forward turn does, keeping the finished date.
    tap_side(&mut r, &theme, true, 3);
    let state = saved_state(&mut r);
    assert!(state.finished && state.rereading && state.status_at == 100 && state.continues());
    // The end again ends the re-read and moves the date.
    tap_side(&mut r, &theme, true, 4);
    let state = saved_state(&mut r);
    assert!(state.finished && !state.rereading && state.status_at > 100);
    let date = state.status_at;
    // Paging back and on in the same session doesn't start another.
    tap_side(&mut r, &theme, false, 3);
    tap_side(&mut r, &theme, false, 2);
    tap_side(&mut r, &theme, true, 3);
    let state = saved_state(&mut r);
    assert!(!state.rereading && state.status_at == date);
    drop(r);
    // A session whose first forward turn lands on the last page leaves
    // a finished book as it was.
    let (mut r, _commands) = end_reader(name, 5, 3, finished);
    tap_side(&mut r, &theme, true, 4);
    tap_side(&mut r, &theme, false, 3);
    tap_side(&mut r, &theme, false, 2);
    tap_side(&mut r, &theme, true, 3);
    let state = saved_state(&mut r);
    assert!(state.finished && !state.rereading && state.status_at == 100);
    drop(r);
    // A did-not-finish book stays DNF when peeking or paging back, and resumes
    // on the first forward page turn.
    let dnf = BookState { did_not_finish: true, status_at: 100, ..Default::default() };
    let (mut r, _commands) = end_reader(name, 5, 1, dnf);
    tap_side(&mut r, &theme, false, 0);
    let state = saved_state(&mut r);
    assert!(state.did_not_finish && state.status_at == 100);
    tap_side(&mut r, &theme, true, 1);
    let state = saved_state(&mut r);
    assert!(!state.did_not_finish && !state.finished && state.status_at > 100 && state.continues());
    drop(r);
    remove_store(name);
}

#[test]
fn opening_notice_is_deferred_and_uses_one_full_ui_refresh_when_slow() {
    let theme = Theme::for_dpi(150);
    let (mut r, _) = test_reader("opening-defer");
    // Immediately after open, Reader leaves the canvas intact until OPENING_NOTICE_DELAY.
    assert!(r.waiting_for_open());
    assert!(r.fills_canvas() && r.keeps_canvas());
    assert!(r.deadline().is_some());
    let mut canvas = crate::gfx::Canvas::new(r.screen.w as u32, r.screen.h as u32);
    canvas.fill(119);
    let (mut text, mut icons, mut hints) =
        (crate::gfx::TextRenderer::new(), crate::gfx::IconRenderer::default(), Vec::new());
    r.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, &mut hints));
    assert!(canvas.gray_data().iter().all(|&p| p == 119), "canvas left untouched during grace period");
    // When the 150 ms timer fires before page 0 arrives, it requests one full Ui refresh.
    let due = r.opening_notice_at.unwrap();
    let mut toast = None;
    let mut forced = Vec::new();
    let mut needs_redraw = false;
    let mut cx = EventCx {
        theme: &theme,
        screen: r.screen,
        now: due,
        battery: None,
        toast: &mut toast,
        forced: &mut forced,
        needs_redraw: &mut needs_redraw,
        swipe: &mut None,
        dark: false,
    };
    r.on_tick(&mut cx);
    assert!(!r.waiting_for_open());
    assert!(!r.fills_canvas());
    assert!(needs_redraw);
    assert_eq!(forced, vec![crate::platform::Update { rect: r.screen, mode: RefreshMode::Ui }]);
    // The notice appears once, in the middle: no status line above it.
    canvas.fill(crate::ui::theme::PAPER);
    r.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, &mut hints));
    let status = (theme.mm(16.0) * r.screen.w) as usize..(theme.mm(26.0) * r.screen.w) as usize;
    assert!(canvas.gray_data()[status].iter().all(|&p| p == crate::ui::theme::PAPER));
    // If page 0 arrives before the deadline, the timer is cleared cleanly.
    let (mut r2, _) = test_reader("opening-fast");
    assert!(r2.opening_notice_at.is_some());
    test_cx(&theme, |cx| r2.display(test_page(1, 0), cx));
    assert!(r2.opening_notice_at.is_none());
    assert!(r2.fills_canvas() && !r2.keeps_canvas());
    let _ = std::fs::remove_dir_all(settings_path(&r).parent().unwrap());
    let _ = std::fs::remove_dir_all(settings_path(&r2).parent().unwrap());
}

#[test]
fn an_untitled_book_is_named_by_its_file() {
    let theme = Theme::for_dpi(150);
    let (mut r, _) = test_reader("untitled");
    r.book_path = Some("/books/Field Notes.pdf".into());
    let opened = |title: &str| Reply::Opened {
        contents_pending: false,
        generation: 1,
        metadata: Metadata { title: title.into(), ..Metadata::default() },
        toc: vec![],
        page_map: Default::default(),
        pages: 3,
        current: 0,
        part: 0,
        lost: false,
        pdf: None,
        flows: vec![],
        starts: vec![],
    };
    test_cx(&theme, |cx| r.receive(opened(""), cx));
    assert_eq!(r.metadata.title, "Field Notes");
    test_cx(&theme, |cx| r.receive(opened("A Quiet Test Book"), cx));
    assert_eq!(r.metadata.title, "A Quiet Test Book");
}

#[test]
fn failed_save_requires_confirmation_before_home_or_settings() -> anyhow::Result<()> {
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    for (route, name, w, h) in [(0, "failed-home", 1236, 1648), (1, "failed-settings", 1648, 1236)] {
        let (mut r, commands) = end_reader(name, 10, 2, BookState::default());
        r.screen = Rect::new(0, 0, w, h);
        let theme = Theme::for_dpi(300);
        let t = theme.with_reference(crate::ui::layout::ReferenceViewport::new(r.screen));
        let render = |r: &mut Reader| {
            let (mut canvas, mut text, mut icons) =
                (Canvas::new(w as u32, h as u32), TextRenderer::new(), IconRenderer::default());
            r.recovery_draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, &mut vec![]));
        };
        let tap = |r: &mut Reader, cx: &mut EventCx, p| {
            r.on_gesture(Gesture::Down(p), cx);
            r.on_gesture(Gesture::Tap(p), cx)
        };
        let file = r.store.root().join("books/book.json");
        let before = std::fs::read(&file)?;
        let block = file.with_extension("json.tmp");
        std::fs::create_dir(&block)?;
        r.save_pending = true;
        r.after_present();
        test_cx(&theme, |cx| {
            if route == 0 {
                assert!(matches!(r.leave_book(Leave::Home, cx), Action::None));
            } else {
                assert!(r.before_settings().is_err());
            }
            render(&mut r);
            let retry = r.recovery.as_ref().unwrap().view.as_ref().unwrap().buttons[1].rect().center();
            assert!(matches!(tap(&mut r, cx, retry), Action::None));
            render(&mut r);
            let state = r.recovery.as_ref().unwrap();
            let buttons = state.routes.as_ref().unwrap();
            for button in buttons {
                assert!(r.screen.contains_rect(&button.hit_rect()));
                assert!(button.hit_rect().h >= t.px(44.0));
                assert!(button.hit_rect().bottom() <= state.view.as_ref().unwrap().buttons[0].hit_rect().y);
            }
            let destination = buttons[route].rect().center();
            assert!(matches!(tap(&mut r, cx, destination), Action::None));
            render(&mut r);
            let cancel = r.recovery.as_ref().unwrap().view.as_ref().unwrap().buttons[0].rect().center();
            assert!(matches!(tap(&mut r, cx, cancel), Action::None));
            assert!(r.unsaved() && r.shown.is_some());
            render(&mut r);
            assert!(matches!(tap(&mut r, cx, destination), Action::None));
            render(&mut r);
            let confirm = r.recovery.as_ref().unwrap().view.as_ref().unwrap().buttons[1].rect().center();
            // Even if storage becomes writable, teardown must not silently replay the failed write.
            std::fs::remove_dir(&block).unwrap();
            assert!(matches!(tap(&mut r, cx, confirm), Action::Pop));
            assert_eq!(r.leaving_for_settings(), route == 1);
            assert!(matches!((route, r.take_leave()), (0, Leave::Home) | (1, Leave::Settings)));
            assert!(!r.owns_save_recovery() && r.home_reading().is_none());
        });
        drop(r);
        assert_eq!(commands.try_iter().filter(|c| matches!(c, Command::Close)).count(), 1);
        assert_eq!(std::fs::read(file)?, before);
        remove_store(name);
    }
    Ok(())
}

#[test]
fn required_save_recovery_keeps_context_and_retries_the_close_once() -> anyhow::Result<()> {
    let (mut r, commands) = end_reader("required-save-recovery", 10, 2, BookState::default());
    let root = settings_path(&r).parent().unwrap().to_owned();
    r.save_pending = true;
    r.after_present();
    r.flush_position()?;
    let original = r.last_presented.clone().unwrap();
    let block = root.join("books/book.json.tmp");
    std::fs::create_dir(&block)?;
    r.settings.typography.size_pt = 17.0;
    r.settings_save_pending = true;
    r.target = 4;
    r.shown = Some(test_page(1, 4));
    r.save_pending = true;
    r.after_present();
    let retained = r.last_presented.clone().unwrap();
    let _ = commands.try_iter().count();
    let theme = Theme::for_dpi(150);
    let render = |r: &mut Reader| {
        let (mut canvas, mut text, mut icons) =
            (crate::gfx::Canvas::new(600, 800), crate::gfx::TextRenderer::new(), crate::gfx::IconRenderer::default());
        r.recovery_draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, &mut vec![]));
    };
    test_cx(&theme, |cx| {
        assert!(matches!(r.leave_book(Leave::Home, cx), Action::None));
        assert!(r.recovery.is_some());
        r.on_background(cx);
        assert!(cx.toast.is_none(), "background replies cannot add a competing save toast");
        assert!(matches!(r.recovery.as_ref().unwrap().intent, recovery::Intent::Close(Leave::Home)));
        assert!(Arc::ptr_eq(r.shown.as_ref().unwrap(), &retained));
        assert_eq!(r.store.book("book").position, original.position);
        render(&mut r);
        let buttons = &r.recovery.as_ref().unwrap().view.as_ref().unwrap().buttons;
        let (stay, retry) = (buttons[0].rect().center(), buttons[1].rect().center());
        // Outside and hardware navigation cannot bypass the recovery gate.
        r.on_gesture(Gesture::Down(crate::geom::Point::new(1, 1)), cx);
        r.on_gesture(Gesture::Tap(crate::geom::Point::new(1, 1)), cx);
        assert!(r.recovery.is_some());
        r.on_key(KeyAction::PageNext, cx);
        assert_eq!(r.target, 4);
        r.on_gesture(Gesture::Down(stay), cx);
        r.on_gesture(Gesture::Tap(stay), cx);
        assert!(r.recovery.is_none());
        assert!(r.unsaved());
        let frame = |r: &mut Reader| {
            let (mut canvas, mut text, mut icons) = (
                crate::gfx::Canvas::new(600, 800),
                crate::gfx::TextRenderer::new(),
                crate::gfx::IconRenderer::default(),
            );
            r.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, &mut vec![]));
            canvas.gray_data().to_vec()
        };
        let with_failure = frame(&mut r);
        let error = r.save_error.take().expect("failed book write");
        assert!(r.unsaved(), "the required-save barrier still owns the unresolved failure");
        assert_eq!(frame(&mut r), with_failure, "Not saved is the only reading-save feedback after Stay");
        r.save_error = Some(error);
        draw_reader(&mut r, &theme);
        let indicator = r.unsaved_hit.expect("persistent recovery affordance").center();
        r.on_gesture(Gesture::Down(indicator), cx);
        r.on_gesture(Gesture::Tap(crate::geom::Point::new(590, 500)), cx);
        assert_eq!(r.target, 4, "a gesture beginning on Not saved never turns the page");
        assert!(Arc::ptr_eq(r.shown.as_ref().unwrap(), &retained));
        assert!(r.on_quit().is_err());
        assert!(r.recovery.is_some());
        assert!(matches!(r.leave_book(Leave::Home, cx), Action::None));
        render(&mut r);
        r.on_gesture(Gesture::Down(retry), cx);
        assert!(matches!(r.on_gesture(Gesture::Tap(retry), cx), Action::None));
        assert!(r.shown.is_some() && r.recovery.is_some());
        assert!(!commands.try_iter().any(|c| matches!(c, Command::Close)));
    });
    std::fs::remove_dir(&block)?;
    test_cx(&theme, |cx| {
        render(&mut r);
        let retry = r.recovery.as_ref().unwrap().view.as_ref().unwrap().buttons[1].rect().center();
        r.on_gesture(Gesture::Down(retry), cx);
        assert!(matches!(r.on_gesture(Gesture::Tap(retry), cx), Action::Pop));
    });
    assert_eq!(commands.try_iter().filter(|c| matches!(c, Command::Close)).count(), 1);
    assert!(matches!(r.take_leave(), Leave::Home));
    assert!(!r.unsaved());
    assert_eq!(r.store.book("book").position, retained.position);
    assert_eq!(r.store.settings().typography.size_pt, 17.0);
    drop(r);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn a_shared_lifecycle_retry_saves_without_inventing_an_application_exit() -> anyhow::Result<()> {
    let (mut r, _) = end_reader("barrier-retry", 10, 2, BookState::default());
    let path = settings_path(&r);
    std::fs::create_dir_all(&path)?;
    r.settings.typography.size_pt = 13.0;
    r.settings_save_pending = true;
    assert!(r.on_quit().is_err());
    std::fs::remove_dir(&path)?;
    let theme = Theme::for_dpi(150);
    draw_reader(&mut r, &theme);
    let retry = r.recovery.as_ref().unwrap().view.as_ref().unwrap().buttons[1].rect().center();
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(retry), cx);
        assert!(matches!(r.on_gesture(Gesture::Tap(retry), cx), Action::None));
    });
    assert!(r.recovery.is_none() && !r.unsaved());
    assert_eq!(r.store.settings().typography.size_pt, 13.0);
    assert!(r.shown.is_some());
    drop(r);
    std::fs::remove_dir_all(path.parent().unwrap())?;
    Ok(())
}

#[test]
fn finished_card_retry_retains_exact_destination_and_revalidates_before_closing() -> anyhow::Result<()> {
    for deleted in [false, true] {
        let name = if deleted { "finished-deleted-retry" } else { "finished-direct-retry" };
        let (mut r, commands) = end_reader(name, 1, 0, BookState::default());
        let library = r.store.root().join("Library");
        std::fs::create_dir_all(&library)?;
        for i in 0..2 {
            std::fs::write(
                library.join(format!("Book {i}.md")),
                format!("# Book {i}\n\nOriginal lifecycle fixture {i}."),
            )?;
        }
        r.store.save_library_folders(vec![library])?;
        let worker = r.store.library_worker(crate::platform::Waker::new(|| {}));
        let until = Instant::now() + Duration::from_secs(5);
        while worker.scanned().is_none() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(2));
        }
        worker.pause(true);
        let current = worker.current().books[0].clone();
        r.id = current.id.clone();
        r.persistence = Writer::new(r.store.clone(), r.id.clone(), r.worker.waker());
        r.book_path = Some(current.path.clone());
        r.metadata.title = current.metadata.title.clone();
        r.finished_session.current = Some(current);
        let theme = Theme::for_dpi(150);
        test_cx(&theme, |cx| r.step(1, cx));
        let abandoned = r.finished_session.seq.expect("real Library query");
        r.on_sleep();
        assert!(r.finished_session.seq.is_none() && r.finished_session.due.is_none());
        assert!(worker.take_finished(abandoned, &r.store).is_none());
        r.after_present();
        assert!(!r.finished && !r.store.book(&r.id).done());
        test_cx(&theme, |cx| {
            r.on_tick(cx);
        });
        assert!(matches!(r.overlay, Overlay::None));
        r.save_pending = true;
        test_cx(&theme, |cx| r.step(1, cx));
        assert_ne!(r.finished_session.seq, Some(abandoned));
        r.after_present();
        r.flush_position()?;
        while r.finished_session.reply.as_ref().is_none_or(|v| v.selection.books.is_empty()) {
            assert!(
                Instant::now() < until,
                "seq={:?} attempts={} reply={:?} revision={} books={:?}",
                r.finished_session.seq,
                r.finished_session.attempts(),
                r.finished_session.reply.as_ref().map(|v| (
                    v.seq,
                    v.reads,
                    v.inspected,
                    v.selection.incomplete,
                    worker.finished_is_current(v, &r.store)
                )),
                r.store.reading_revision(),
                worker.current().books.iter().map(|b| (&b.id, b.metadata_pending, &b.error)).collect::<Vec<_>>()
            );
            test_cx(&theme, |cx| {
                r.on_tick(cx);
            });
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(r.finished_session.reply.as_ref().unwrap().selection.books.len(), 1);
        let destination = r.finished_session.reply.as_ref().unwrap().selection.books[0].clone();
        draw_reader(&mut r, &theme);
        let Overlay::End(sheet) = &r.overlay else { panic!("Finished") };
        let tap = sheet.buttons().2.unwrap().center();
        let block = settings_path(&r).with_extension("json.tmp");
        std::fs::create_dir_all(&block)?;
        r.settings.typography.size_pt = 17.;
        r.settings_save_pending = true;
        test_cx(&theme, |cx| {
            r.on_gesture(Gesture::Down(tap), cx);
            assert!(matches!(r.on_gesture(Gesture::Tap(tap), cx), Action::None));
        });
        assert!(
            matches!(&r.recovery.as_ref().unwrap().intent,recovery::Intent::Close(Leave::Next(b)) if b.id==destination.id)
        );
        assert!(r.shown.is_some() && matches!(r.overlay, Overlay::End(_)));
        assert!(!commands.try_iter().any(|c| matches!(c, Command::Close)));
        if deleted {
            std::fs::remove_file(&destination.path)?;
        }
        std::fs::remove_dir(&block)?;
        draw_reader(&mut r, &theme);
        let retry = r.recovery.as_ref().unwrap().view.as_ref().unwrap().buttons[1].rect().center();
        test_cx(&theme, |cx| {
            r.on_gesture(Gesture::Down(retry), cx);
            assert!(matches!(r.on_gesture(Gesture::Tap(retry), cx), Action::None));
        });
        let until = Instant::now() + Duration::from_secs(5);
        let mut popped = false;
        loop {
            test_cx(&theme, |cx| {
                popped |= matches!(r.on_tick(cx), Action::Pop);
            });
            if popped || (deleted && r.finished_session.reply.as_ref().is_some_and(|v| v.selection.books.is_empty())) {
                break;
            }
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(2));
        }
        if deleted {
            assert!(!popped && r.shown.is_some() && matches!(r.overlay, Overlay::End(_)));
            assert!(!commands.try_iter().any(|c| matches!(c, Command::Close)));
        } else {
            assert!(matches!(r.take_leave(),Leave::Next(b) if b.id==destination.id));
            assert_eq!(commands.try_iter().filter(|c| matches!(c, Command::Close)).count(), 1);
        }
        let reopened = Store::at(r.store.root());
        assert!(reopened.book(&r.id).done());
        assert_eq!(reopened.book(&r.id).position.0, "page-0");
        assert_eq!(reopened.settings().typography.size_pt, 17.);
        drop((r, worker));
        remove_store(name);
    }
    Ok(())
}

#[test]
fn contextual_finished_exits_keep_exact_typed_destination_through_required_save_failure() -> anyhow::Result<()> {
    use crate::library::collections::LibraryDestination;
    for (i, destination) in [
        LibraryDestination::Root,
        LibraryDestination::Series("saga".into()),
        LibraryDestination::Author("author".into()),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("finished-context-save-{i}");
        let (mut r, commands) = end_reader(&name, 1, 0, BookState::default());
        let theme = Theme::for_dpi(150);
        test_cx(&theme, |cx| r.step(1, cx));
        r.after_present();
        let block = settings_path(&r);
        std::fs::create_dir_all(&block)?;
        r.settings_save_pending = true;
        test_cx(&theme, |cx| {
            assert!(matches!(r.leave_book(Leave::Library(destination.clone()), cx), Action::None));
        });
        assert!(
            matches!(&r.recovery.as_ref().unwrap().intent,recovery::Intent::Close(Leave::Library(d)) if *d==destination)
        );
        assert!(!commands.try_iter().any(|c| matches!(c, Command::Close)));
        std::fs::remove_dir(&block)?;
        draw_reader(&mut r, &theme);
        let retry = r.recovery.as_ref().unwrap().view.as_ref().unwrap().buttons[1].rect().center();
        test_cx(&theme, |cx| {
            r.on_gesture(Gesture::Down(retry), cx);
            assert!(matches!(r.on_gesture(Gesture::Tap(retry), cx), Action::Pop));
        });
        assert!(matches!(r.take_leave(),Leave::Library(d) if d==destination));
        assert!(r.store.book("book").done());
        drop(r);
        remove_store(&name);
    }
    Ok(())
}

#[test]
fn dismissing_unpresented_end_never_marks_the_bare_or_failed_back_page() {
    use crate::geom::Point;
    for back in [false, true] {
        let name = if back { "end-unseen-back" } else { "end-unseen-dismiss" };
        let (mut r, _) = end_reader(name, 5, 4, BookState::default());
        let theme = Theme::for_dpi(150);
        r.after_present();
        test_cx(&theme, |cx| r.step(1, cx));
        draw_reader(&mut r, &theme);
        test_cx(&theme, |cx| {
            if back {
                r.on_key(KeyAction::PagePrev, cx);
                r.receive(Reply::PageFailed { generation: 1, number: 3, part: 0, message: "back failed".into() }, cx);
            } else {
                let outside = Point::new(2, 2);
                r.on_gesture(Gesture::Down(outside), cx);
                r.on_gesture(Gesture::Tap(outside), cx);
            }
        });
        assert!(matches!(r.overlay, Overlay::None));
        r.after_present();
        assert!(!r.finished && !saved_state(&mut r).finished);
        drop(r);
        remove_store(name);
    }
}

#[test]
fn recovery_covering_unpresented_end_defers_completion_until_the_sheet_shows() -> anyhow::Result<()> {
    let name = "end-unseen-recovery";
    let (mut r, _) = end_reader(name, 5, 4, BookState::default());
    let theme = Theme::for_dpi(150);
    r.after_present();
    test_cx(&theme, |cx| r.step(1, cx));
    let block = settings_path(&r).with_extension("json.tmp");
    std::fs::create_dir_all(&block)?;
    r.settings_save_pending = true;
    assert!(r.on_quit().is_err());
    draw_reader(&mut r, &theme);
    r.after_present();
    assert!(!r.finished && !saved_state(&mut r).finished);
    let stay = r.recovery.as_ref().unwrap().view.as_ref().unwrap().buttons[0].rect().center();
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(stay), cx);
        r.on_gesture(Gesture::Tap(stay), cx);
    });
    assert!(r.recovery.is_none() && matches!(r.overlay, Overlay::End(_)));
    draw_reader(&mut r, &theme);
    r.after_present();
    assert!(r.finished && saved_state(&mut r).finished);
    std::fs::remove_dir(block)?;
    drop(r);
    remove_store(name);
    Ok(())
}

#[test]
fn a1_history_failure_is_feedback_without_required_save_recovery() -> anyhow::Result<()> {
    let theme = Theme::for_dpi(150);
    let (mut reader, _commands) = test_reader("a1-history-feedback");
    let path = reader.store.root().join("stats/books.json.tmp");
    std::fs::create_dir_all(&path)?;
    reader.persistence.status(crate::store::position::Status::Finished(1797552000));
    reader.persistence.flush()?;
    test_cx(&theme, |cx| {
        reader.on_background(cx);
        let message = &cx.toast.as_ref().expect("partial result feedback").text;
        assert!(message.starts_with("Status saved; history save failed."), "{message}");
        assert!(!reader.unsaved() && reader.recovery.is_none());
    });
    assert!(reader.store.book_checked("book")?.finished);
    std::fs::remove_dir(path)?;
    reader.on_quit()?;
    assert!(!reader.store.root().join("stats/books.json").exists(), "Exit must not invent history recovery");
    Ok(())
}

#[test]
fn a1_quit_cannot_discard_unseen_history_feedback_or_retry_the_status() -> anyhow::Result<()> {
    let (mut reader, _commands) = test_reader("a1-history-exit");
    let path = reader.store.root().join("stats/books.json.tmp");
    std::fs::create_dir_all(&path)?;
    reader.persistence.status(crate::store::position::Status::Finished(1797552000));
    // No on_background: quit's barrier must still consume the optional reply.
    let error = reader.on_quit().expect_err("show history feedback before exiting");
    assert!(error.downcast_ref::<crate::stats::store::HistoryOutcome>().is_some());
    assert!(error.to_string().starts_with("Status saved; history save failed."));
    assert!(!reader.unsaved() && reader.recovery.is_none());
    let before = std::fs::read(reader.store.root().join("books/book.json"))?;
    std::fs::remove_dir(path)?;
    reader.on_quit()?; // feedback is consumed; required saves already succeeded
    assert_eq!(std::fs::read(reader.store.root().join("books/book.json"))?, before);
    assert!(!reader.store.root().join("stats/books.json").exists());
    Ok(())
}
