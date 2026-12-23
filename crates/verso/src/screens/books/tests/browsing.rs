//! Production Library owners: complete/partial snapshots, pane latching,
//! temporary navigation and orientation, using the real Books screen.
use super::*;
use crate::ui::gesture::Direction;
use crate::ui::widgets::pager::collection::Navigation as Page;

fn hybrid(label: &str) -> anyhow::Result<(Books, Store, PathBuf, Theme, Rect)> {
    let (store, root) = collection_fixture(label)?;
    let mut index = store.library();
    let source = index.books[0].clone();
    index.books.clear();
    for i in 0..52 {
        let mut b = source.clone();
        b.id = format!("hybrid-{i}");
        b.path =
            if i < 40 { format!("/books/book-{i}.epub").into() } else { format!("/books/Stack {i}/book.epub").into() };
        b.metadata.title = format!("Book {i}");
        index.books.push(b);
    }
    index.empty_folders = (0..16).map(|i| PathBuf::from(format!("/books/Empty {i}"))).collect();
    store.update_settings(|s| s.show_empty_folders = true)?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1236, 1648);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
    index.scan_complete = true;
    index.scan_scope = Some(library::home::LibraryScope::new(&books.roots, store.settings().text_files()));
    let tree = Arc::new(Collections::from_index(&index, &books.roots));
    let publication = Snapshot { index, collections: Some((books.roots.clone(), tree)), ..Default::default() };
    books.browsing.status.scanning = false;
    books.scanning = false;
    books.navigation.folder = Some("/books".into());
    with_cx(&t, screen, |cx| books.receive(publication, cx));
    Ok((books, store, root, t, screen))
}
fn draw(books: &mut Books, t: &Theme, screen: Rect) {
    let (mut canvas, mut text, mut icons) = renderers(screen.w, screen.h);
    books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, t, &mut Vec::new()));
}
#[test]
fn folder_close_returns_to_the_library_root() -> anyhow::Result<()> {
    let (mut b, store, root, t, screen) = hybrid("browse-close")?;
    with_cx(&t, screen, |cx| {
        assert!(!b.show_browse_close());
        b.navigate(Some("/books/Stack 40".into()), cx);
        assert!(b.show_browse_close());
        let close = b.browsing.close.rect();
        assert!(close.x >= b.browsing.overflow.rect().right());
        assert!(b.sort_button.rect().x >= b.path_rect.right());
        tap(&mut b, close.center(), cx);
        assert!(b.is_top_level());
        assert!(!b.show_browse_close());
        assert_eq!(b.navigation.folder, Some("/books".into()));
    });
    drop((b, store));
    std::fs::remove_dir_all(root)?;
    Ok(())
}
#[test]
fn hybrid_counts_default_visibility_reclamation_and_conservative_provenance() -> anyhow::Result<()> {
    let (mut b, store, root, t, screen) = hybrid("hybrid-provenance")?;
    assert_eq!(b.browsing.empty_paths.len(), 16);
    assert_eq!(b.folders.len(), 12);
    assert_eq!(b.books.len(), 40);
    assert!(b.folders.iter().all(|p| b.collections.folders[p].count == 1));
    assert_eq!(b.grid.paging().per_page, 8);
    assert_eq!(b.browsing.empty_grid.paging().per_page, 3);
    with_cx(&t, screen, |cx| b.go_to_page(2, cx));
    let anchor = b.visible_target();
    store.update_settings(|s| s.show_empty_folders = false)?;
    b.refresh(&t);
    if let Some(Target::Book(id)) = anchor {
        assert!(b.visible_book_ids().contains(&id));
    }
    store.update_settings(|s| s.show_empty_folders = true)?;
    b.refresh(&t);
    for unavailable in [true, false] {
        b.browsing.status.scanning = unavailable;
        if !unavailable {
            b.browsing.status.errors = vec!["unreadable directory".into()];
        }
        b.refresh(&t);
        assert!(b.browsing.empty_paths.is_empty());
        assert!(!b.no_empty_folders_here());
        assert_eq!(b.browsing.empty.body, Rect::default());
        assert_eq!(b.grid.paging().per_page, 12);
    }
    b.scanning = true;
    b.refresh(&t);
    draw(&mut b, &t, screen);
    assert!(b.browsing.main.pagination.fit_error.is_none());
    assert_eq!(b.browsing.main.collection.bounds.total(), None);
    b.scanning = false;
    b.browsing.status.errors.clear();
    store.update_settings(|s| s.show_empty_folders = false)?;
    b.refresh(&t);
    assert_eq!(b.browsing.empty.body, Rect::default());
    let unset: crate::store::Settings = serde_json::from_str("{}")?;
    assert!(!unset.show_empty_folders);
    for choice in [true, false] {
        let s: crate::store::Settings = serde_json::from_str(&format!("{{\"show_empty_folders\":{choice}}}"))?;
        assert_eq!(s.show_empty_folders, choice);
    }
    with_cx(&t, screen, |cx| {
        for mode in Browse::ALL {
            b.set_browse(mode, cx);
            if mode != Browse::Folders {
                assert!(b.browsing.empty_paths.is_empty());
                assert!(b.folders.is_empty());
            }
        }
    });
    drop(b);
    std::fs::remove_dir_all(root)?;
    Ok(())
}
#[test]
fn single_empty_folder_row_leaves_space_before_books() -> anyhow::Result<()> {
    let (mut b, _store, root, _, _) = hybrid("single-shelf")?;
    b.browsing.empty_paths.truncate(1);
    b.folders.clear();
    for (w, h, dpi) in crate::ui::fit::touch_screens().filter(|(w, h, _)| w < h) {
        b.screen = Rect::new(0, 0, w, h);
        let t = Theme::for_dpi(dpi);
        let theme = b.library_theme(&t);
        for view in [LibraryView::Tiles, LibraryView::List] {
            b.view = view;
            b.layout_browsing(&t);
            let shelf = b.browsing.empty_grid.rect();
            let grid = b.grid.rect();
            assert_eq!(b.browsing.empty.collection.bounds.total(), Some(1));
            assert!((grid.y - shelf.bottom() - theme.px(8.)).abs() <= 1);
            assert!(shelf.h >= crate::ui::fit::touch_minimum(&t));
            assert!(grid.bottom() <= b.browsing.main.slot.y);
        }
    }
    drop(b);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn paste_and_cancel_share_the_selection_dock_without_reserving_a_hidden_pager() -> anyhow::Result<()> {
    let (mut b, _store, root, t, screen) = hybrid("carry-center")?;
    with_cx(&t, screen, |cx| b.start_selection(Target::Book("hybrid-0".into()), cx));
    b.folders.clear();
    b.browsing.empty_paths.clear();
    let mut text = crate::gfx::TextRenderer::new();
    for (w, h, dpi) in crate::ui::fit::touch_screens() {
        let screen = Rect::new(0, 0, w, h);
        b.screen = screen;
        let t = Theme::for_dpi(dpi);
        let theme = b.library_theme(&t);
        let wide = w > h;
        let v = crate::ui::layout::ReferenceViewport::new(screen);
        let dock = if wide { v.rect(424., 46., 56., 314.) } else { v.rect(0., 435., 360., 44.) };
        let s = b.selection.as_mut().unwrap();
        let main = &mut b.browsing.main;
        for pages in [1, 2, 3, 4] {
            main.slot = super::super::browsing::dock_slot(screen, Some(pages), &theme);
            main.collection.reconfigure(1, 0, 1, crate::ui::widgets::pager::collection::Bounds::Known(pages));
            s.carrying = true;
            s.place(&theme, screen, main);
            let targets = [&s.paste, &s.cancel].map(Button::hit_rect);
            crate::ui::fit::check_targets(&t, dock, &targets);
            let group = targets[0].union(&targets[1]);
            assert!(pages == 1 || group.intersect(&main.slot).is_none());
            let (before, after) = if wide {
                (group.y - dock.y, (if pages == 1 { dock.bottom() } else { main.slot.y }) - group.bottom())
            } else {
                assert!(group.w <= theme.px(140.));
                (group.x - dock.x, (if pages == 1 { dock.right() } else { main.slot.x }) - group.right())
            };
            assert!((before - after).abs() <= 1, "{screen:?}, {pages} pages: {group:?}");
            let label = text.width(&s.paste.label, theme.body.size(theme.px_f32(10.))).ceil() as i32;
            assert!(targets[0].w >= label, "{screen:?} needs {label}px in {:?}", targets[0]);
        }
    }
    drop(b);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn selection_actions_center_in_the_free_dock_and_leave_the_main_pager_usable() -> anyhow::Result<()> {
    let (mut b, _store, root, t, screen) = hybrid("selection-center")?;
    with_cx(&t, screen, |cx| b.start_selection(Target::Book("hybrid-0".into()), cx));
    b.folders.clear();
    let books = b.books.clone();
    for (w, h, dpi) in [(600, 800, 167), (1236, 1648, 300)] {
        for wide in [false, true] {
            let screen = if wide { Rect::new(0, 0, h, w) } else { Rect::new(0, 0, w, h) };
            b.screen = screen;
            let t = Theme::for_dpi(dpi);
            let theme = b.library_theme(&t);
            b.layout_browsing(&t);
            let capacity = b.grid.paging().per_page;
            let (mut canvas, mut text, mut icons) = renderers(screen.w, screen.h);
            let style = theme.body.size(theme.px_f32(10.));
            let label_width = text.width("Select all", style).ceil() as i32;
            for pages in 1..=4 {
                b.books = books[..1 + (pages - 1) * capacity].to_vec();
                b.layout_browsing(&t);
                assert_eq!(b.browsing.main.collection.bounds.total(), Some(pages));
                let pager = b.browsing.main.slot;
                let s = b.selection.as_ref().unwrap();
                let buttons = [&s.all, &s.move_items, &s.delete, &s.cancel].map(Button::hit_rect);
                let group = buttons[0].union(&buttons[3]);
                assert!(buttons[0].w >= label_width, "Select all needs {label_width}px in {:?}", buttons[0]);
                for r in buttons {
                    assert!(screen.contains_rect(&r) && r.w >= t.mm(7.) && r.h >= t.mm(7.));
                    assert!(pages == 1 || r.intersect(&pager).is_none());
                }
                assert!(buttons.windows(2).all(|pair| pair[0].intersect(&pair[1]).is_none()));
                let (before, after) = if wide {
                    (group.y - theme.px(46.), (if pages == 1 { screen.h } else { pager.y }) - group.bottom())
                } else {
                    (group.x, (if pages == 1 { screen.w } else { pager.x }) - group.right())
                };
                assert!((before - after).abs() <= 1, "{screen:?}, {pages} pages: {group:?}");
            }
            canvas.fill(PAPER);
            b.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
            let s = b.selection.as_ref().unwrap();
            for button in [&s.all, &s.move_items, &s.delete, &s.cancel] {
                let r = button.rect();
                let has_ink = |from, to| {
                    (r.y + theme.px(from)..r.y + theme.px(to))
                        .any(|y| (r.x..r.right()).any(|x| canvas.gray_data()[(y * screen.w + x) as usize] < 128))
                };
                assert!(has_ink(5., 16.) && has_ink(28., 38.), "{} needs an icon above its label", button.label);
            }
            let counter = b.browsing.main.pagination.geometry.counter.center();
            with_cx(&t, screen, |cx| tap(&mut b, counter, cx));
            assert!(b.browsing.main.collection.expanded);
            b.browsing.main.collection.collapse();
        }
    }
    drop(b);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn main_and_shelf_latch_initial_pane_axis_and_boundaries_with_real_controls() -> anyhow::Result<()> {
    let (mut b, store, root, t, screen) = hybrid("hybrid-swipes")?;
    with_cx(&t, screen, |cx| {
        for empty in [true, false] {
            let from = if empty { b.browsing.empty.body.center() } else { b.grid.rect().center() };
            let to = if empty { b.grid.rect().center() } else { b.browsing.empty.body.center() };
            b.on_gesture(Gesture::Down(from), cx);
            b.on_gesture(Gesture::Swipe { dir: Direction::Left, from, to }, cx);
            assert_eq!(b.browsing.empty.collection.displayed, 2);
            assert_eq!(b.browsing.main.collection.displayed, if empty { 1 } else { 2 });
        }
        store.update_settings(|s| s.pagination_swipe = crate::store::PaginationSwipe::Vertical).unwrap();
        let from = b.grid.rect().center();
        b.on_gesture(Gesture::Down(from), cx);
        b.on_gesture(Gesture::Swipe { dir: Direction::Left, from, to: Point::new(0, from.y) }, cx);
        assert_eq!(b.browsing.main.collection.displayed, 2, "disabled axis consumed");
        b.on_gesture(Gesture::Down(from), cx);
        b.on_gesture(Gesture::Swipe { dir: Direction::Up, from, to: Point::new(from.x, 0) }, cx);
        assert_eq!(b.browsing.main.collection.displayed, 3);
        b.open_home(cx);
        b.open_library(cx);
        assert_eq!((b.browsing.main.collection.displayed, b.browsing.empty.collection.displayed), (1, 1));
    });
    with_cx(&t, screen, |cx| {
        b.start_selection(Target::Book("hybrid-0".into()), cx);
        let target = b.browsing.empty_grid.cells()[0].1.center();
        tap(&mut b, target, cx);
        assert_eq!(b.navigation.folder, Some("/books".into()));
        let (mut canvas, mut text, mut icons) = renderers(screen.w, screen.h);
        b.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
        let pixel = |x: i32, y: i32| canvas.gray_data()[(y * screen.w + x) as usize];
        let cells = b.browsing.empty_grid.cells();
        let checked = selection::row_badge_rect(cells[0].1, &t);
        let clear = selection::row_badge_rect(cells[1].1, &t);
        assert_eq!(pixel(cells[0].1.x + t.mm(2.), checked.y), PAPER, "selected folder keeps its paper background");
        assert_eq!(pixel(checked.x, checked.y), PAPER, "rounded corner");
        assert_eq!(pixel(checked.x + t.mm(0.4), checked.y + t.mm(0.4)), INK_FILL, "square shoulder");
        assert_eq!(pixel(clear.center().x, clear.center().y), PAPER);
        assert_eq!(pixel(clear.center().x, clear.y + 2), INK);
        b.end_selection(cx);
    });
    draw(&mut b, &t, screen);
    let counter = b.browsing.empty.pagination.geometry.counter.center();
    with_cx(&t, screen, |cx| tap(&mut b, counter, cx));
    assert!(b.browsing.empty.collection.expanded);
    assert!(!b.browsing.main.collection.expanded);
    let ticket = b.browsing.empty.collection.navigate(Page::Last).unwrap();
    assert!(b.browsing.empty.collection.accept(ticket));
    assert!(b.browsing.empty.collection.return_enabled());
    let ticket = b.browsing.empty.collection.navigate(Page::Return).unwrap();
    assert!(b.browsing.empty.collection.accept(ticket));
    assert_eq!(b.browsing.empty.collection.displayed, 1);
    // Exact large page coordinates exercise dock fit, without inventing book records.
    b.browsing.empty.collection.collapse();
    b.browsing.main.collection = crate::ui::widgets::pager::collection::Collection::new(
        20,
        8,
        crate::ui::widgets::pager::collection::Bounds::Known(1_000_000),
        1_000_000,
    );
    draw(&mut b, &t, screen);
    assert!(b.browsing.main.pagination.fit_error.is_none());
    let counter = b.browsing.main.pagination.geometry.counter;
    assert!(counter.x >= b.home_view.library_card.right());
    assert!(counter.w >= b.library_theme(&t).px(64.));
    with_cx(&t, screen, |cx| {
        b.toggle_search(cx);
        b.edit_search(&TextInput::Insert("Book 1".into()), cx);
        b.apply_search(cx);
    });
    draw(&mut b, &t, screen);
    assert_eq!(b.browsing.main.pagination.geometry.counter, Rect::default(), "keyboard hides every pagination target");
    with_cx(&t, screen, |cx| b.edit_search(&TextInput::Submit, cx));
    draw(&mut b, &t, screen);
    let pages = b.grid.paging().pages();
    assert!((2..=3).contains(&pages));
    assert_eq!(
        b.browsing.main.pagination.geometry.counter.w,
        b.library_theme(&t).px((6 * pages + 7 * (pages - 1)) as f32),
        "Search footer uses shared trailing passive dots"
    );
    drop(b);
    std::fs::remove_dir_all(root)?;
    Ok(())
}
#[test]
fn search_draft_rotation_and_cross_collection_reveal_keep_saved_preference() -> anyhow::Result<()> {
    let (mut b, store, root, t, screen) = hybrid("hybrid-caller")?;
    with_cx(&t, screen, |cx| {
        b.go_to_page(2, cx);
        b.flush_navigation();
        b.toggle_search(cx);
        b.edit_search(&TextInput::Insert("Book".into()), cx);
        b.edit_search(&TextInput::Submit, cx);
        b.go_to_page(1, cx);
    });
    let saved = store.navigation();
    let mut state = RelayoutState::default();
    b.relayout_state(&mut state);
    let wide = Rect::new(0, 0, 1648, 1236);
    let mut rotated =
        Books::with_library(&t, wide, Rc::new(Worker::stub()), store.clone(), Some(LibraryWorker::stub()));
    // Use the same actual publication; orientation does not launch another scanner.
    rotated.index = b.index.clone();
    rotated.collections = b.collections.clone();
    rotated.browsing_ready = true;
    rotated.reopen_after_relayout(&state, &t, None);
    assert_eq!(rotated.search.as_ref().unwrap().field.value(), "Book");
    assert!(!rotated.search.as_ref().unwrap().keyboard.visible);
    with_cx(&t, wide, |cx| rotated.toggle_search(cx));
    assert_eq!(rotated.navigation, saved);
    with_cx(&t, screen, |cx| {
        b.toggle_search(cx);
        b.open_home(cx);
        assert!(b.reveal_book("hybrid-51", cx));
        b.flush_navigation();
        assert_eq!(store.navigation(), saved);
        assert!(b.visible_book_ids().iter().any(|id| id == "hybrid-51"));
        b.open_home(cx);
        assert_eq!(b.navigation, saved);
        assert!(b.reveal_book("hybrid-51", cx));
        b.set_browse(Browse::Books, cx);
        assert_eq!(
            b.navigation.folder_pages, saved.folder_pages,
            "explicit browse after reveal preserves saved parent memory"
        );
        assert_eq!(b.navigation.page(), 0);
        let chosen = b.navigation.clone();
        b.roots = vec!["/unavailable-root".into()];
        b.rebuild_collections();
        assert!(!b.reveal_book("hybrid-51", cx));
        assert_eq!(b.navigation, chosen);
    });
    drop((b, rotated));
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn refined_search_shares_header_targets_hides_footer_and_keeps_transient_scope() -> anyhow::Result<()> {
    for (wide, small) in [(false, false), (true, false), (false, true), (true, true)] {
        for view in LibraryView::ALL {
            let (mut b, store, root, t, portrait) = hybrid(&format!("search-refinement-{wide}-{small}-{view:?}"))?;
            let screen = if small {
                if wide { Rect::new(0, 0, 800, 600) } else { Rect::new(0, 0, 600, 800) }
            } else if wide {
                Rect::new(0, 0, 1648, 1236)
            } else {
                portrait
            };
            b.screen = screen;
            with_cx(&t, screen, |cx| {
                b.set_view(view, cx);
                b.navigate(Some("/books/Stack 40".into()), cx);
                b.flush_navigation();
                let original = b.navigation.clone();
                let actions = (
                    b.search_action.rect(),
                    b.sort_button.rect(),
                    b.browsing.overflow.rect(),
                    b.home_view.stats_card,
                    b.rescan_action.rect(),
                    b.exit.rect(),
                );
                b.toggle_search(cx);
                assert_eq!(actions.0, b.search_action.rect());
                assert_eq!(actions.3, b.home_view.stats_card);
                assert_eq!(actions.4, b.rescan_action.rect());
                assert_eq!(actions.5, b.exit.rect());
                let reference = crate::ui::layout::ReferenceViewport::new(screen);
                assert_eq!(b.sort_button.rect(), reference.rect(if wide { 377. } else { 257. }, 47., 44., 44.));
                assert_eq!(b.browsing.overflow.rect(), reference.rect(if wide { 421. } else { 301. }, 47., 44., 44.));
                assert_eq!(b.search.as_ref().unwrap().scope_button.rect().right(), b.sort_button.rect().x);
                assert_eq!(
                    b.search.as_ref().unwrap().field.rect().right(),
                    b.search.as_ref().unwrap().scope_button.rect().x
                );
                assert_eq!(b.search_action.icon, Icon::Close);
                assert!(b.search.as_ref().unwrap().keyboard.visible);
                draw(&mut b, &t, screen);
                assert_eq!(b.header, Rect::default());
                assert_eq!(b.browsing.main.slot, Rect::default());
                assert_eq!(b.browsing.main.pagination.geometry.counter, Rect::default());
                assert!(b.search.as_ref().unwrap().scope_fit_error.is_none());
                let s = b.search.as_ref().unwrap();
                assert!(b.grid.cells().iter().all(|(_, r)| r.bottom() <= s.keyboard.rect().y));
                let expected = match (wide, view) {
                    (false, LibraryView::List) => 4,
                    (true, LibraryView::List) => 4,
                    (_, LibraryView::Tiles) => 4,
                };
                assert_eq!(b.grid.paging().per_page, expected);
                if wide && view == LibraryView::Tiles {
                    assert!(b.grid.cells().is_empty(), "no whole 139px tile row fits");
                }
                b.edit_search(&TextInput::Insert("Book".into()), cx);
                let obsolete_deadline = b.search.as_ref().unwrap().debounce_at.unwrap();
                let selector = b.search.as_ref().unwrap().scope_button.rect().center();
                tap(&mut b, selector, cx);
                let t2 = b.library_theme(&t);
                let all = match b.overlay.as_ref().unwrap() {
                    Overlay::SearchScope(menu) => menu.item_rects(&t2)[1].center(),
                    _ => panic!("scope picker"),
                };
                assert!(b.search.as_ref().unwrap().keyboard.visible);
                let editing = b.search.as_ref().unwrap().field.state();
                tap(&mut b, all, cx);
                let s = b.search.as_ref().unwrap();
                assert_eq!(s.scope, Scope::All);
                assert!(s.here.is_some() && s.keyboard.visible && s.field.focused);
                assert_eq!(s.field.state(), editing);
                assert!(s.debounce_at.is_none());
                assert_eq!(b.books.len(), 52);
                assert_eq!(b.pager.page, 0);
                cx.now = obsolete_deadline;
                b.on_tick(cx);
                assert_eq!(b.search.as_ref().unwrap().scope, Scope::All);
                b.edit_search(&TextInput::Submit, cx);
                draw(&mut b, &t, screen);
                assert!(!b.header.is_empty());
                assert!(!b.browsing.main.pagination.geometry.counter.is_empty());
                assert!(b.grid.cells().iter().all(|(_, r)| r.bottom() <= b.header.y));
                assert_eq!(
                    b.grid.paging().per_page,
                    if view == LibraryView::List {
                        if wide { 8 } else { 7 }
                    } else if wide {
                        4
                    } else {
                        8
                    }
                );
                b.go_to_page(1, cx);
                b.open_search_scope(&t);
                let local = match b.overlay.as_ref().unwrap() {
                    Overlay::SearchScope(menu) => menu.item_rects(&t2)[0].center(),
                    _ => unreachable!(),
                };
                tap(&mut b, local, cx);
                assert_eq!(b.books.len(), 1);
                assert_eq!(b.pager.page, 0);
                assert_eq!(b.search.as_ref().unwrap().field.value(), "Book");
                draw(&mut b, &t, screen);
                assert!(!b.header.is_empty(), "one-page results retain their scope/count footer");
                assert_eq!(b.browsing.main.pagination.geometry.counter, Rect::default());
                assert!(b.search_results_complete());
                b.browsing.status.errors.push("unavailable root".into());
                b.refresh(&t);
                draw(&mut b, &t, screen);
                assert!(b.browsing.main.pagination.fit_error.is_none());
                assert!(!b.search_results_complete());
                assert_eq!(
                    b.browsing.main.collection.bounds.total(),
                    None,
                    "uncertain Search retains available-page semantics"
                );
                b.browsing.status.errors.clear();
                let close = b.search_action.rect().center();
                tap(&mut b, close, cx);
                assert!(b.search.is_none());
                assert_eq!(b.search_action.icon, Icon::Search);
                assert_eq!(b.navigation, original);
                assert_eq!(b.sort_button.rect(), actions.1, "leaving Search restores ordinary Sort");
                assert_eq!(b.browsing.overflow.rect(), actions.2, "leaving Search restores ordinary Overflow");
                b.flush_navigation();
                assert_eq!(store.navigation(), original);
            });
            drop(b);
            std::fs::remove_dir_all(root)?;
        }
    }
    Ok(())
}

#[test]
fn finished_context_preserves_preferences_pages_and_restores_through_home_and_normal_library() -> anyhow::Result<()> {
    use crate::library::collections::LibraryDestination;
    let (mut books, store, root, t, screen) = hybrid("finished-context")?;
    books.home_active = false;
    books.navigation.browse = Browse::Genres;
    books.navigation.group = Some("saved-genre".into());
    books.navigation.set_page(3);
    books.navigation.group = None;
    books.navigation.set_page(2);
    books.sort = Sort::Title;
    let saved = books.navigation.clone();
    let choices = Choices { sort: books.sort, view: books.view };
    books.navigation_unsaved = true;
    books.persist_navigation();
    books.flush_navigation();
    let disk_nav = std::fs::read(store.root().join("library-navigation.json"))?;
    let disk_settings = std::fs::read(store.root().join("settings.json"))?;
    for destination in [
        LibraryDestination::Series("saga".into()),
        LibraryDestination::Author("author".into()),
        LibraryDestination::Root,
    ] {
        with_cx(&t, screen, |cx| books.enter_contextual_library(destination.clone(), cx));
        assert_eq!(books.pager.page, 0);
        assert_eq!(books.browsing.saved_navigation.as_ref(), Some(&saved));
        books.navigation.set_page(4);
        with_cx(&t, screen, |cx| {
            books.set_sort(Sort::Series, cx);
            books.set_view(LibraryView::List, cx);
        });
        books.persist_navigation();
        books.flush_navigation();
        assert_eq!(std::fs::read(store.root().join("library-navigation.json"))?, disk_nav);
        assert_eq!(std::fs::read(store.root().join("settings.json"))?, disk_settings);
        // Rotation preserves the active transient context and saved preference independently.
        let resume = books.browsing_resume().unwrap();
        books.restore_browsing(&resume, &t);
        assert_eq!(books.browsing.contextual_choices, Some(choices));
        if !matches!(destination, LibraryDestination::Root) {
            books.navigation.group = None;
            assert_eq!(books.navigation.page(), 0, "Back's semantic overview starts independently");
        }
        with_cx(&t, screen, |cx| books.set_browse(Browse::Books, cx));
        assert!(books.browsing.contextual_choices.is_some());
        assert_eq!(books.browsing.saved_navigation.as_ref(), Some(&saved));
        books.persist_navigation();
        books.flush_navigation();
        assert_eq!(std::fs::read(store.root().join("library-navigation.json"))?, disk_nav);
        assert_eq!(std::fs::read(store.root().join("settings.json"))?, disk_settings);
        with_cx(&t, screen, |cx| books.open_home(cx));
        assert_eq!(books.navigation, saved);
        assert_eq!((books.sort, books.view), (choices.sort, choices.view));
        with_cx(&t, screen, |cx| books.open_library(cx));
        assert_eq!(books.navigation.page(), 0, "normal entry still applies A08");
        books.navigation = saved.clone();
    }
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn correction_restores_passive_bottom_docks_and_empty_shelf_capacity() -> anyhow::Result<()> {
    let (mut b, store, root, t, portrait) = hybrid("b2-corrected-docks")?;
    for screen in [portrait, Rect::new(0, 0, 1648, 1236)] {
        b.screen = screen;
        b.refresh(&t);
        draw(&mut b, &t, screen);
        let v = crate::ui::layout::ReferenceViewport::new(screen);
        let theme = t.with_reference(v);
        assert_eq!(b.browsing.empty_grid.paging().per_page, if screen.w > screen.h { 5 } else { 3 });
        for pane in [&b.browsing.main, &b.browsing.empty] {
            assert!(pane.pagination.fit_error.is_none());
            let g = pane.pagination.geometry;
            assert!(g.previous.is_empty() && g.next.is_empty());
            assert_eq!(g.counter.h, theme.px(44.));
            assert_eq!(g.counter.bottom(), pane.slot.bottom());
        }
        assert_eq!(
            b.browsing.main.slot,
            super::super::browsing::dock_slot(screen, b.browsing.main.collection.bounds.total(), &theme)
        );
        let old_page = b.browsing.empty.collection.displayed;
        with_cx(&t, screen, |cx| {
            let from = b.browsing.empty_grid.rect().center();
            b.on_gesture(Gesture::Down(from), cx);
            b.on_gesture(Gesture::Swipe { dir: Direction::Left, from, to: Point::new(0, from.y) }, cx);
        });
        assert_eq!(b.browsing.empty.collection.displayed, old_page + 1);
    }
    drop(b);
    drop(store);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn empty_folder_notice_only_follows_enabling_in_a_verified_location() -> anyhow::Result<()> {
    let (mut b, store, root, t, screen) = hybrid("empty-notice")?;
    let toggle = |b: &mut Books, expect_notice: bool| {
        with_cx(&t, screen, |cx| {
            let trigger = b.browsing.overflow.rect().center();
            tap(b, trigger, cx);
            let Some(Overlay::LibraryOptions(menu)) = &b.overlay else { panic!("missing options") };
            let index = menu.items.iter().position(|(_, label)| label == "Show empty folders").unwrap();
            let row = menu.item_rects(&b.library_theme(&t))[index];
            tap(b, row.center(), cx);
            assert!(b.overlay.is_none());
            if expect_notice {
                let toast = cx.toast.as_ref().expect("local feedback");
                assert!(toast.contextual);
                assert_eq!(toast.text, "No empty folders here");
            } else {
                assert!(cx.toast.is_none());
            }
        });
    };
    toggle(&mut b, false);
    toggle(&mut b, false);
    assert_eq!(b.browsing.empty_paths.len(), 16);
    with_cx(&t, screen, |cx| b.navigate(Some("/books/Stack 40".into()), cx));
    toggle(&mut b, false);
    toggle(&mut b, true);
    assert!(store.settings().show_empty_folders);
    toggle(&mut b, false);
    b.scanning = true;
    toggle(&mut b, false);
    drop((b, store));
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn book_and_folder_actions_draw_icons_in_their_own_touch_rows() -> anyhow::Result<()> {
    let (mut b, store, root, t, portrait) = hybrid("library-action-icons")?;
    for screen in [portrait, Rect::new(0, 0, 1648, 1236)] {
        b.screen = screen;
        b.refresh(&t);
        let theme = b.library_theme(&t);
        for folder in [false, true] {
            if folder {
                b.open_folder_menu(b.browsing.empty_paths[0].clone(), screen.center(), &t);
            } else {
                b.open_menu(b.books[0].id.clone(), screen.center(), &t);
            }
            let Some(Overlay::Menu(_, menu)) = &mut b.overlay else { panic!("missing menu") };
            let (mut canvas, mut text, mut icons) = renderers(screen.w, screen.h);
            let mut next = 0;
            while next < menu.items.len() {
                menu.restore_action(next);
                let mut hints = Vec::new();
                canvas.fill(PAPER);
                menu.draw_adaptive(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
                let rows = menu.item_rects(&theme);
                let start = next;
                for (i, r) in rows.iter().enumerate().filter(|(_, r)| !r.is_empty()) {
                    assert_eq!(i, next);
                    assert!(menu.items[i].0.is_some());
                    assert!((r.h - theme.px(44.)).abs() <= 1);
                    let y = r.center().y - theme.px(8.);
                    let x = r.x + theme.px(10.);
                    let ink = (y..y + theme.px(16.))
                        .flat_map(|y| (x..x + theme.px(16.)).map(move |x| (y * screen.w + x) as usize))
                        .map(|j| canvas.gray_data()[j])
                        .min()
                        .unwrap();
                    assert_eq!(
                        ink,
                        if folder && i == 3 { crate::ui::theme::DISABLED_TEXT } else { INK },
                        "{}",
                        menu.items[i].1
                    );
                    let p = r.center();
                    menu.on_gesture(&Gesture::Down(p), &theme);
                    let event = menu.on_gesture(&Gesture::Tap(p), &theme);
                    assert_eq!(event, if folder && i == 3 { None } else { Some(MenuEvent::Chosen(i)) });
                    next += 1;
                }
                assert!(next > start);
            }
            b.overlay = None;
        }
    }
    drop((b, store));
    std::fs::remove_dir_all(root)?;
    Ok(())
}
