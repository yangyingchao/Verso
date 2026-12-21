use super::*;

#[test]
fn b4_transfer_content_fit_uses_actual_font_and_retains_contact_ownership() {
    for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
        for alternate in [false, true] {
            let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
            let mut text = crate::gfx::TextRenderer::new();
            if alternate {
                assert!(text.set_ui_font(Some((
                    "Literata",
                    &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Literata-Regular.ttf")
                ))));
            }
            let mut prompt = ConfirmDelete::transfer(&t, screen);
            prompt.fit_transfer(screen, &t, &mut text);
            assert!(screen.contains_rect(&prompt.sheet.rect()));
            assert!(prompt.sheet.rect().h < t.mm(62.));
            assert!(text.measure(&prompt.message, t.body, Some(prompt.text.w as f32)).1 <= prompt.text.h as f32);
            assert_eq!(prompt.cancel.rect().y - prompt.text.bottom(), t.px(12.));
            assert_eq!(prompt.sheet.rect().bottom() - prompt.cancel.rect().bottom(), t.px(16.));
            for p in [
                Point::new(screen.w / 2, prompt.sheet.rect().y - 10),
                prompt.cancel.rect().center(),
                prompt.delete.rect().center(),
            ] {
                assert_eq!(prompt.on_gesture(&Gesture::Down(p)), None);
                prompt.fit_transfer(screen, &t, &mut text);
                let start = prompt.delete.rect().contains(p);
                assert_eq!(prompt.on_gesture(&Gesture::Tap(p)), Some(start));
            }
        }
    }
}

#[test]
fn b4_overflow_outline_belongs_to_popup_not_its_centered_trigger() -> anyhow::Result<()> {
    for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
        let (store, root) = collection_fixture("b4-trigger")?;
        let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store);
        let mut canvas = crate::gfx::Canvas::new(screen.w as u32, screen.h as u32);
        canvas.fill(PAPER);
        let (mut text, mut icons, mut hints) =
            (crate::gfx::TextRenderer::new(), crate::gfx::IconRenderer::default(), Vec::new());
        books.browsing.overflow.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
        let r = books.browsing.overflow.rect();
        assert!(r.w >= t.px(44.) && r.h >= t.px(44.));
        let outline = r.inset_xy(t.px(3.), t.px(3.));
        assert_eq!(
            canvas.gray_data()[(outline.center().y * screen.w + outline.x) as usize],
            PAPER,
            "trigger remains unobtrusive"
        );
        let inside = r.inset_xy(t.px(10.), t.px(10.));
        let pixels: Vec<_> = (inside.y..inside.bottom())
            .flat_map(|y| (inside.x..inside.right()).map(move |x| (x, y)))
            .filter(|(x, y)| canvas.gray_data()[(y * screen.w + x) as usize] < 128)
            .collect();
        assert!(!pixels.is_empty());
        for axis in [0, 1] {
            let coords: Vec<_> = pixels.iter().map(|(x, y)| if axis == 0 { *x } else { *y }).collect();
            let center = if axis == 0 { r.center().x } else { r.center().y };
            assert!(
                (coords.iter().min().unwrap() + coords.iter().max().unwrap() + 1 - 2 * center).abs() <= 3,
                "optical icon centering"
            );
        }
        with_cx(&t, screen, |cx| tap(&mut books, r.center(), cx));
        let Some(Overlay::LibraryOptions(menu)) = &books.overlay else { panic!("popup") };
        canvas.fill(PAPER);
        menu.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
        let panel = menu.rect();
        assert_eq!(
            canvas.gray_data()[(panel.center().y * screen.w + panel.x) as usize],
            INK,
            "popup outer container is black"
        );
        drop(books);
        std::fs::remove_dir_all(root)?;
    }
    Ok(())
}

#[test]
fn b4_first_use_guidance_and_library_toolbar_keep_existing_navigation_owners() -> anyhow::Result<()> {
    for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
        let (store, root) = collection_fixture("b4-actions")?;
        store.rebuild_home_summary(&store.library())?;
        let t = Theme::for_dpi(300);
        let mut books =
            Books::with_library(&t, screen, Rc::new(Worker::stub()), store.clone(), Some(LibraryWorker::stub()));
        assert!(books.books.is_empty() && books.home_view.continue_id.is_none());
        assert_eq!(books.home_message(), Some(HomeMessage::OpenLibrary));
        let target = books.home_view.open_library.hit_rect();
        assert!(target.h >= 151 && screen.contains_rect(&target));
        let message = books.home_view.first_use_text;
        let body = books.home_view.first_use_body;
        assert!(
            (message.y + target.bottom() - 2 * body.center().y).abs() <= 1,
            "complete group centered in usable body"
        );
        assert!((target.center().x - body.center().x).abs() <= 1);
        assert!((target.y - message.bottom() - t.px(12.)).abs() <= 1);
        with_cx(&t, screen, |cx| tap(&mut books, target.center(), cx));
        assert!(!books.is_home());
        assert!(books.rescan_action.rect().is_empty());
        let target = books.transfer_action.rect();
        assert!(target.h >= 151);
        let settings = serde_json::to_value(store.settings())?;
        with_cx(&t, screen, |cx| {
            books.on_gesture(Gesture::Down(target.center()), cx);
            assert!(matches!(books.on_gesture(Gesture::Tap(target.center()), cx), Action::None));
        });
        let Some(Overlay::TransferPrompt(prompt)) = &books.overlay else {
            panic!("no session before explicit confirmation")
        };
        assert!(screen.contains_rect(&prompt.sheet.rect()));
        assert_eq!(prompt.delete.rect().y - prompt.text.bottom(), t.px(12.));
        for button in [&prompt.cancel, &prompt.delete] {
            assert!(button.hit_rect().h >= t.px(44.) && prompt.sheet.rect().contains_rect(&button.hit_rect()));
        }
        let measured =
            crate::gfx::TextRenderer::new().measure(&prompt.message, t.body, Some(prompt.text.w as f32)).1.ceil()
                as i32;
        assert!(measured <= prompt.text.h);
        let start = prompt.delete.hit_rect().center();
        with_cx(&t, screen, |cx| {
            books.on_gesture(Gesture::Down(start), cx);
            assert!(matches!(books.on_gesture(Gesture::Tap(start), cx), Action::OpenTransfer));
        });
        assert_eq!(serde_json::to_value(store.settings())?, settings);
        assert!(books.manual_rescan.is_none());
        drop(books);
        std::fs::remove_dir_all(root)?;
    }
    Ok(())
}

#[test]
fn b4_quick_menu_persists_empty_folders_and_failed_save_keeps_previous_value() -> anyhow::Result<()> {
    for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
        let (store, root) = collection_fixture("b4-menu")?;
        let t = Theme::for_dpi(300);
        let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
        let choose = |books: &mut Books| {
            let overflow = books.browsing.overflow.rect();
            with_cx(&t, screen, |cx| tap(books, overflow.center(), cx));
            let Some(Overlay::LibraryOptions(menu)) = &books.overlay else { panic!("options") };
            assert!(menu.items.iter().all(|(icon, _)| icon.is_some()));
            let index = menu.items.iter().position(|(_, label)| label == "Show empty folders").unwrap();
            let target = menu.item_rects(&t.with_reference(crate::ui::layout::ReferenceViewport::new(screen)))[index];
            with_cx(&t, screen, |cx| tap(books, target.center(), cx));
            assert!(books.overlay.is_none());
        };
        assert!(!store.settings().show_empty_folders);
        choose(&mut books);
        assert!(Store::at(root.clone()).settings().show_empty_folders);
        let saved = root.join("settings.json");
        std::fs::remove_file(&saved)?;
        std::fs::create_dir(&saved)?;
        choose(&mut books);
        assert!(store.settings().show_empty_folders, "failed write keeps confirmed preference");
        drop(books);
        std::fs::remove_dir_all(root)?;
    }
    Ok(())
}

#[test]
fn b4_rotation_loading_reuses_only_the_matching_open_books_available_cover() -> anyhow::Result<()> {
    use crate::library::covers::CoverImage;
    for (source, target) in [
        (Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)),
        (Rect::new(0, 0, 1648, 1236), Rect::new(0, 0, 1236, 1648)),
    ] {
        let (store, root) = collection_fixture("b4-loading")?;
        let t = Theme::for_dpi(300);
        let mut books = browsing_books(&t, source, Rc::new(Worker::stub()), store.clone());
        let book = store.library().books[0].clone();
        books.open_book(book.clone(), &t)?;
        // Decoded art already owned by the open Reader, no cover worker/cache request.
        let cover = CoverImage::Gray(image::GrayImage::from_fn(120, 180, |x, y| {
            image::Luma([if (x / 20 + y / 30) % 2 == 0 { 0x33 } else { 0xbb }])
        }));
        books.reader.as_mut().unwrap().opening_cover(Some(cover.clone()));
        let mut state = RelayoutState::default();
        books.relayout_state(&mut state);
        let before = serde_json::to_value(store.book(&book.id))?;
        for variant in ["matching", "absent", "different-id", "different-path"] {
            let mut state = state.clone();
            match variant {
                "absent" => state.reader_cover = None,
                "different-id" => state.reader_cover.as_mut().unwrap().0.push_str("-other"),
                "different-path" => state.reader_cover.as_mut().unwrap().1 = root.join("other.epub"),
                _ => {}
            }
            let (worker, commands) = Worker::recording_stub();
            let mut rebuilt =
                Books::with_library(&t, target, Rc::new(worker), store.clone(), Some(LibraryWorker::stub()));
            rebuilt.reopen_after_relayout(&state, &t, None);
            let reader = rebuilt.reader.as_ref().unwrap();
            assert_eq!(reader.book_id(), book.id);
            assert_eq!(reader.loading_cover(), (variant == "matching").then(|| cover.clone()));
            assert!(reader.generation() > state.book_generation);
            assert!(commands.try_iter().any(|c| matches!(c, Command::Open { .. })));
            assert_eq!(serde_json::to_value(store.book(&book.id))?, before);
            if let Ok(out) = std::env::var("PPW5_B4_EVIDENCE") {
                // Let the existing opening grace period expire, without any
                // metadata/page response from the recording stub.
                with_cx(&t, target, |cx| {
                    cx.now += std::time::Duration::from_secs(1);
                    rebuilt.on_tick(cx);
                });
                let (mut canvas, mut text, mut icons) = renderers(target.w, target.h);
                rebuilt.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]));
                assert!(canvas.gray_data().iter().any(|p| *p < 128));
                let file = PathBuf::from(out).join(format!(
                    "loading-{variant}-{}.png",
                    if target.w > target.h { "landscape" } else { "portrait" }
                ));
                crate::gfx::save_gray_png(&file, target.w as u32, target.h as u32, canvas.gray_data())?;
            }
        }
        drop(books);
        std::fs::remove_dir_all(root)?;
    }
    Ok(())
}
