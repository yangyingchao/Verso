//! Layout fits: grid columns, tiles, the header row and badges across
//! screen sizes.

use super::*;
use crate::screens::books::cover_draw::cover_title_style;

#[test]
fn search_tiles_only_expose_whole_rows_above_the_keyboard() {
    for (w, h, dpi) in crate::ui::fit::touch_screens() {
        let screen = Rect::new(0, 0, w, h);
        let t = Theme::for_dpi(dpi).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let row = t.px(139.);
        let gap = t.px(16.);
        let two = 2 * row + gap;
        for (available, used, visible) in [(row - 1, 0, 0), (row, row, 4), (two - 1, row, 4), (two, two, 8)] {
            let area = Rect::new(10, 20, w - 20, available);
            let grid = super::super::browsing::search_grid(screen, area, 9, LibraryView::Tiles, &t);
            assert_eq!(grid.rect().h, used);
            assert_eq!(grid.cells().len(), visible);
            assert!(grid.cells().iter().all(|(_, r)| area.contains_rect(r) && r.h == row));
        }
    }
}

#[test]
fn library_grid_columns_follow_the_screen_size() {
    use crate::store::GridDensity;
    for (short, long, dpi) in [
        (600, 800, 167),
        (1072, 1448, 300),
        (1236, 1648, 300),
        (1272, 1696, 300),
        (1264, 1680, 300),
        (758, 1024, 212),
        (1860, 2480, 300),
    ] {
        for (w, h) in [(short, long), (long, short)] {
            let screen = Rect::new(0, 0, w, h);
            let t = Theme::for_dpi(dpi).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
            let want = match (short == 1860, w > h) {
                (true, true) => (7, 3),
                (true, false) => (6, 4),
                (false, true) => (5, 2),
                (false, false) => (4, 3),
            };
            let mut last = 0;
            for density in GridDensity::ALL {
                let make = |n| Books::browsing_grid_for(screen, n, LibraryView::Tiles, density, &t);
                let full = make(0);
                let cap = full.paging().per_page;
                if density == GridDensity::Auto {
                    assert_eq!(full.dimensions(), want, "{screen:?}");
                }
                assert!(cap > last);
                last = cap;
                for n in [0, 1, cap, cap + 1] {
                    let mut grid = make(n);
                    assert_eq!(grid.dimensions(), full.dimensions());
                    let mut seen = Vec::new();
                    for page in 0..grid.paging().pages() {
                        grid.page = page;
                        for (i, cell) in grid.cells() {
                            seen.push(i);
                            assert!(screen.contains_rect(&cell));
                            crate::ui::fit::check_targets(&t, grid.rect(), &[cell]);
                            let cover = grid_cover_rect(&grid, cell, &t);
                            assert!(cover.w >= crate::ui::fit::touch_minimum(&t));
                            assert!((cover.w * 3 - cover.h * 2).abs() <= 2);
                            assert!(cover.bottom() + t.px(31.) <= cell.bottom());
                        }
                    }
                    assert_eq!(seen, (0..n).collect::<Vec<_>>());
                }
            }
        }
    }
}

#[test]
fn changing_grid_density_keeps_the_visible_book_and_selection() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("grid-density")?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1236, 1648);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
    with_cx(&t, screen, |cx| {
        books.navigate(Some("/books/Fiction/Nested".into()), cx);
        books.go_to_page(1, cx);
        let target = books.visible_target().unwrap();
        books.start_selection(target.clone(), cx);
        books.toggle_selection(13);
        let selected = books.selection.as_ref().unwrap().items.clone();
        for d in crate::store::GridDensity::ALL {
            let first = books.grid.cells()[0].0;
            let id = books.grid_book(first).unwrap().id.clone();
            store.update_settings(|s| s.library_grid = d).unwrap();
            books.apply_settings_changes(cx);
            assert_eq!(books.density, d);
            assert!(books.grid.cells().iter().any(|(i, _)| books.grid_book(*i).unwrap().id == id));
            assert_eq!(books.selection.as_ref().unwrap().items, selected);
            assert_eq!(books.navigation.page(), books.grid.page);
            let mut resume = RelayoutState::default();
            books.relayout_state(&mut resume);
            for viewport in [Rect::new(0, 0, 1648, 1236), screen] {
                let mut rotated = Books::with_library(
                    &t,
                    viewport,
                    Rc::new(Worker::stub()),
                    store.clone(),
                    Some(LibraryWorker::stub()),
                );
                rotated.reopen_after_relayout(&resume, &t, None);
                assert_eq!(rotated.density, d);
                assert_eq!(rotated.selection.as_ref().unwrap().items, selected);
                assert!(rotated.visible_book_ids().contains(&id), "lost {id} at {viewport:?} in {d:?}");
                resume = RelayoutState::default();
                rotated.relayout_state(&mut resume);
            }
        }
    });
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn small_text_covers_shrink_the_title_instead_of_breaking_words() {
    let mut text = crate::gfx::TextRenderer::new();
    let t = Theme::for_dpi(167);
    // A 3 × 3 grid cover on the 6" 167 dpi Basic, inside its insets.
    let width = 76;
    for title in ["Footnotes fixture", "Selection fixture", "Internationalization"] {
        let style = cover_title_style(&mut text, title, width, &t);
        assert!(style.size >= t.pt(5.5) && style.size <= t.heading.size, "{title}");
        if style.size > t.pt(5.5) {
            for word in title.split_whitespace() {
                assert!(text.width(word, style) <= width as f32, "{title}: {word} at {}", style.size);
            }
        }
    }
    // Short titles keep the full 10 pt.
    assert_eq!(cover_title_style(&mut text, "Dune", width, &t).size, t.heading.size);
}

#[test]
fn number_badges_follow_the_setting_and_multiselect_and_search_header_expands() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("badge-and-search-header")?;
    std::fs::create_dir_all(store.cover_path("x").parent().unwrap())?;
    let mut index = store.library();
    for (k, b) in index.books.iter_mut().filter(|b| b.path.starts_with("/books/Fiction/Nested")).enumerate() {
        b.metadata.series = "Saga".into();
        b.metadata.series_index = format!("{}", k + 1);
        b.cover = Cover::Ready(b.id.clone());
        image::GrayImage::from_pixel(covers::WIDTH, covers::HEIGHT, image::Luma([0xcc]))
            .save(crate::library::covers::in_shard(store.cover_path(&b.id)))?;
    }
    store.save_library(&index)?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
    books.scanning = false;
    with_cx(&t, screen, |cx| {
        books.navigate(Some("/books/Fiction/Nested".into()), cx);
    });
    assert_eq!(books.sort, Sort::Title);
    let cover0 = books.cover_rect(books.grid.cells()[0].1, &t);
    let inset = t.mm(1.0);
    let badge_h = t.mm(4.0);
    // Right edge of the top-right number badge interior (away from any digit stroke center).
    let sample = (cover0.right() - inset - t.border - 3, cover0.y + inset + badge_h / 2);
    let draw_px = |books: &mut Books| {
        let (mut canvas, mut text, mut icons) = renderers(1272, 1696);
        canvas.fill(PAPER);
        books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
        canvas.gray_data()[sample.1 as usize * 1272 + sample.0 as usize]
    };

    assert_eq!(draw_px(&mut books), PAPER, "paper number badge draws in Title sort");
    let first_id = books.books[0].id.clone();
    let second_id = books.books[1].id.clone();
    with_cx(&t, screen, |cx| books.start_selection(Target::Book(first_id), cx));
    assert_eq!(draw_px(&mut books), INK_FILL, "selected checkbox replaces number badge during multi-select");
    // Carrying hides the selection tick and shows the number badge again.
    let _ = second_id;
    books.selection.as_mut().unwrap().carrying = true;
    books.carry = Some(Carry::presentation(books.roots.clone()));
    assert!(books.carrying());
    assert!(draw_px(&mut books) > INK_FILL, "whole book target, including the badge, is disabled while carrying");
    with_cx(&t, screen, |cx| books.end_selection(cx));
    let mut settings = store.settings();
    settings.series_badges = false;
    store.save_settings(&settings)?;
    let mut forced = Vec::new();
    books.apply_folder_changes(&mut EventCx {
        theme: &t,
        screen,
        now: std::time::Instant::now(),
        toast: &mut None,
        forced: &mut forced,
        needs_redraw: &mut false,
        swipe: &mut None,
        battery: None,
        dark: false,
    });
    assert!(forced.is_empty(), "covers don't flash for a badge: {forced:?}");
    assert_eq!(draw_px(&mut books), 0xcc, "the setting turns number badges off");

    with_cx(&t, screen, |cx| {
        books.toggle_search(cx);
        assert!(books.grid.cells().iter().all(|(_, r)| r.bottom() <= books.search.as_ref().unwrap().keyboard.rect().y));
        assert!(books.header.right() <= books.browsing.main.slot.x);
    });

    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn list_view_keeps_the_first_item_sizes_rows_by_content_and_loads_no_covers() -> anyhow::Result<()> {
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let shows = |books: &Books, item: usize| books.grid.cells().iter().any(|(i, _)| *i == item);
    let row_h = |books: &Books| books.grid.base_cell_size().1;
    let (store, root) = collection_fixture("list-view")?;
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store);
    with_cx(&t, screen, |cx| {
        books.navigate(Some("/books/Fiction/Nested".into()), cx);
        books.go_to_page(1, cx);
        // Switching either way shows the page holding the first item on screen.
        for view in [LibraryView::List, LibraryView::Tiles, LibraryView::List] {
            let first = books.grid.cells()[0].0;
            books.set_view(view, cx);
            assert!(shows(&books, first), "{view:?} shows item {first}");
            assert_eq!(books.navigation.page(), books.grid.page);
        }
        // Books get two-line rows; a view of only folders one-line rows.
        assert_eq!(row_h(&books), books.library_theme(&t).px(54.));
        books.navigate(None, cx);
        assert!(books.books.is_empty() && !books.folders.is_empty());
        assert_eq!(row_h(&books), books.library_theme(&t).px(54.));
    });
    drop(books);
    std::fs::remove_dir_all(root)?;

    // Folders with art and books with covers: List picks no previews and
    // decodes, prefetches or warms no cover.
    let (store, root) = preview_fixture("list-view")?;
    store.update_settings(|s| s.library_view = LibraryView::List)?;
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store);
    let (mut canvas, mut text, mut icons) = renderers(1272, 1696);
    for folder in [None, Some("/books/F00")] {
        with_cx(&t, screen, |cx| books.navigate(folder.map(PathBuf::from), cx));
        books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
        assert!(books.previews.get(std::path::Path::new("/books/F00")).is_none(), "{folder:?}");
        assert!(books.thumbnails.images.is_empty() && books.thumbnails.requests.is_empty(), "{folder:?}");
        assert!(books.neighbour_covers(&t).is_empty(), "{folder:?}");
    }
    let book = &books.books[0];
    let warm = WarmResult {
        seq: books.warm_seq,
        page: 0,
        total_items: 1,
        tiles: vec![WarmTile::Book { id: book.id.clone(), cover: book.cover.clone() }],
        states: None,
        states_complete: false,
        opened_ranks: None,
        reads: 0,
        listed: false,
        elapsed: std::time::Duration::ZERO,
    };
    assert!(books.warm_covers(&warm, &t).is_empty());
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn books_layout_fits_six_screens() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("layout-sweep")?;
    for (w, h, dpi) in
        [(600, 800, 167), (800, 600, 167), (1072, 1448, 300), (1236, 1648, 300), (1648, 1236, 300), (1860, 2480, 300)]
    {
        let screen = Rect::new(0, 0, w, h);
        let t = Theme::for_dpi(dpi);
        let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
        with_cx(&t, screen, |cx| {
            books.navigate(Some("/books/Fiction/Nested".into()), cx);
            let tabs = (books.home_view.home_tab, books.home_view.library_card);
            for view in LibraryView::ALL {
                books.set_view(view, cx);
                assert!(books.grid.cells().iter().all(|(_, r)| screen.contains_rect(r)));
                assert_eq!(tabs, (books.home_view.home_tab, books.home_view.library_card));
            }
            books.toggle_search(cx);
            assert!(
                books.grid.cells().iter().all(|(_, r)| r.bottom() <= books.search.as_ref().unwrap().keyboard.rect().y)
            );
            assert!(books.header.bottom() <= books.grid.rect().y || books.grid.cells().is_empty());
        });
    }
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn library_header_row_controls_spacing_and_folder_path_sheet() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("library-header-row")?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store);
    books.scanning = false;
    with_cx(&t, screen, |cx| {
        assert!(books.is_top_level());
        let width = books.path_rect.w;
        books.navigate(Some("/books/Fiction/Nested".into()), cx);
        assert!(books.back.rect().right() <= books.path_rect.x);
        assert!(books.path_rect.w < width);
        assert_eq!(books.path_rect, books.browse_rect);
        assert!(books.path_rect.right() <= books.sort_button.rect().x);
        assert!(books.sort_button.rect().right() <= books.browsing.overflow.rect().x);
        let p = books.path_rect.center();
        books.on_gesture(Gesture::Down(p), cx);
        books.on_gesture(Gesture::LongPress(p), cx);
        assert_eq!(books.details().unwrap().content, "/books/Fiction/Nested");
        books.overlay = None;
        books.navigate(Some("/books/Fiction".into()), cx);
        assert!(books.path_rect.w < width, "nested title allocation is stable across page counts");
    });
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn library_book_tiles_dimensions_outlines_and_progress_bars() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("library-book-tiles")?;
    std::fs::create_dir_all(store.cover_path("x").parent().unwrap())?;
    let mut index = store.library();
    for b in index.books.iter_mut().filter(|b| b.path.starts_with("/books/Fiction/Nested")) {
        b.cover = Cover::Ready(b.id.clone());
        image::GrayImage::from_pixel(covers::WIDTH, covers::HEIGHT, image::Luma([0xcc]))
            .save(crate::library::covers::in_shard(store.cover_path(&b.id)))?;
    }
    store.save_library(&index)?;
    let resumable =
        BookState { position: crate::document::Position("exact".into()), last_opened: 5, ..Default::default() };
    store.save_book(&index.books[0].id, &resumable)?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
    books.scanning = false;
    books.navigation.folder = Some("/books/Fiction/Nested".into());
    books.refresh(&t);
    assert!(books.home_view.continue_id.is_none(), "a resumable book stays on Home only");
    assert_eq!(books.home_view.continue_rect, Rect::default());
    // Set book 0 in progress (50%), book 1 finished, book 2 unread.
    let id0 = books.books[0].id.clone();
    let id1 = books.books[1].id.clone();
    let id2 = books.books[2].id.clone();
    books.set_book_state(
        id0,
        BookState { position: crate::document::Position("p".into()), progress: 5000, ..Default::default() },
    );
    books.set_book_state(
        id1,
        BookState { position: crate::document::Position("done".into()), finished: true, ..Default::default() },
    );
    books.remove_book_state(&id2);
    let id3 = books.books[3].id.clone();
    books.set_book_state(
        id3,
        BookState {
            position: crate::document::Position("again".into()),
            progress: 5000,
            finished: true,
            rereading: true,
            ..Default::default()
        },
    );
    let cells = books.grid.cells();
    assert_eq!(cells.len(), 12);
    for (_, cell) in &cells {
        let cover = books.cover_rect(*cell, &t);
        assert_eq!(cover.x, cell.x, "book covers are left-aligned in the cell");
        assert_eq!((cover.w, cover.h), (190, 285), "reference tiles reserve the shared primary dock");
    }
    let (mut canvas, mut text, mut icons) = renderers(1272, 1696);
    canvas.fill(PAPER);
    books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
    let px = |x: i32, y: i32| canvas.gray_data()[y as usize * 1272 + x as usize];
    // Book 0 (in progress, 50%): 2 px INK outline + 6 px bar (left INK, right LINE).
    let c0 = books.cover_rect(cells[0].1, &t);
    assert_eq!(px(c0.x, c0.y), INK);
    assert_eq!(px(c0.x + 1, c0.y + 1), INK);
    assert_eq!(px(c0.x + 5, c0.y + 5), 0xcc);
    assert_eq!(px(c0.x + 10, c0.bottom() + 2), INK, "in-progress filled portion");
    assert_eq!(px(c0.right() - 10, c0.bottom() + 2), crate::ui::theme::INK3, "in-progress remaining track");
    assert!(books.states.get(&books.books[0].id).is_some_and(|s| !s.finished));
    let badge = |c: Rect| {
        let size = t.mm(4.0);
        let (cx, cy) = (c.right() - t.mm(1.0) - size / 2, c.bottom() - t.mm(1.0) - size / 2);
        (cx - size / 2 + 2, cy)
    };
    let (bx, by) = badge(c0);
    assert_eq!(px(bx, by), 0xcc, "an unfinished cover has no badge");
    // Book 1 (finished): 2 px white gap below cover outline, then 100% solid INK bar.
    let c1 = books.cover_rect(cells[1].1, &t);
    assert_eq!(px(c1.x + 10, c1.bottom()), PAPER, "2 px white gap above finished bar");
    assert_eq!(px(c1.x + 10, c1.bottom() + 1), PAPER);
    assert_eq!(px(c1.x + 10, c1.bottom() + 4), INK, "finished 100% solid bar");
    assert_eq!(px(c1.right() - 10, c1.bottom() + 4), INK);
    let (bx, by) = badge(c1);
    assert_eq!(px(bx, by), INK_FILL, "finished cover has a check badge");
    // Book 2 (unread): no bar below the cover.
    let c2 = books.cover_rect(cells[2].1, &t);
    for dy in 0..8 {
        assert_eq!(px(c2.x + 10, c2.bottom() + dy), PAPER, "unread book has no progress bar");
    }
    // Book 3 (finished, re-reading at 50%): its real bar, and the badge stays.
    let c3 = books.cover_rect(cells[3].1, &t);
    assert_eq!(px(c3.x + 10, c3.bottom() + 2), INK, "re-reading filled portion");
    assert_eq!(px(c3.right() - 10, c3.bottom() + 2), crate::ui::theme::INK3, "re-reading remaining track");
    let (bx, by) = badge(c3);
    assert_eq!(px(bx, by), INK_FILL, "rereading uses a contrast-backed state badge with its real partial progress");
    with_cx(&t, screen, |cx| books.start_selection(Target::Book(books.books[1].id.clone()), cx));
    canvas.fill(PAPER);
    books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
    for cover in [c1, c3] {
        let (x, y) = badge(cover);
        assert_eq!(canvas.gray_data()[(y * 1272 + x) as usize], 0xcc, "selection hides both reading badges");
    }
    with_cx(&t, screen, |cx| books.end_selection(cx));
    // Dotted by length: dots start below the outline's gap, and the
    // unread book (length unknown) shows its full-width track.
    books.progress = progress::Look { style: ProgressStyle::Dotted, by_length: true };
    canvas.fill(PAPER);
    books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
    let px = |x: i32, y: i32| canvas.gray_data()[y as usize * 1272 + x as usize];
    let outline = cover_outline(&t);
    assert_eq!(px(c0.x + 1, c0.bottom() + outline - 1), PAPER, "a gap below the cover outline");
    assert_eq!(px(c0.x + 1, c0.bottom() + outline), INK, "the first read dot");
    let small = (c2.x + 4, c2.bottom() + outline + 4);
    assert_eq!(px(small.0, small.1), INK, "an unread book's track, by length");
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}
