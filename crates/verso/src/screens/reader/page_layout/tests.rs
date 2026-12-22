use super::*;
fn tap(s: &mut ReaderLayout, r: Rect) {
    let p = r.center();
    let t = s.theme.clone();
    let data = BarData::default();
    s.on_gesture(&Gesture::Down(p), &t, &data);
    s.on_gesture(&Gesture::Tap(p), &t, &data);
}
fn host() -> ReaderLayout {
    ReaderLayout::new(&Theme::for_dpi(300), Rect::new(0, 0, 1236, 1648), &PageLayout::default(), &Default::default())
}
#[test]
fn landscape_bar_controls_center_between_header_and_adjusting() {
    for (w, h, dpi) in [(800, 600, 167), (1648, 1236, 300), (2480, 1860, 300)] {
        let screen = Rect::new(0, 0, w, h);
        let t = Theme::for_dpi(dpi);
        let v = ReferenceViewport::new(screen);
        let mut state = ReaderLayout::new(&t, screen, &PageLayout::default(), &Default::default()).resume();
        state.child = true;
        let mut editor = ReaderLayout::restore(&t, screen, state);
        let top = editor.bars[0].cell;
        let bottom = editor.bars[1].cell;
        let footer = v.rect(184., 298., 296., 62.);
        let above = top.y - editor.child_header.as_ref().unwrap().rect().bottom();
        let below = footer.y - editor.slots[5].hit_rect().bottom();
        assert!(above > 0 && (above - below).abs() <= 1);
        assert!(top.h >= t.mm(7.) && bottom.h >= t.mm(7.));
        assert!(editor.slots[0].hit_rect().bottom() < bottom.y);
        for (i, cell) in [top, bottom].into_iter().enumerate() {
            if !editor.bar(i).on {
                tap(&mut editor, cell);
            }
            assert!(editor.bar(i).on);
            let slot = editor.slots[i * 3 + 1].hit_rect();
            assert_eq!(cell.bottom(), slot.y);
            tap(&mut editor, slot);
            assert_eq!(editor.state.selected, Some((i, 1)));
        }
    }
}
fn margin_canvas(editor: &mut ReaderLayout) -> crate::gfx::Canvas {
    let mut canvas = crate::gfx::Canvas::new(editor.screen.w as u32, editor.screen.h as u32);
    let (mut text, mut icons, mut hints) =
        (crate::gfx::TextRenderer::new(), crate::gfx::IconRenderer::default(), Vec::new());
    let t = editor.theme.clone();
    let toc = [crate::document::TocEntry {
        title: "Chapter".into(),
        level: 1,
        page: 30,
        position: crate::document::Position("chapter".into()),
        y: None,
    }];
    let data = BarData { toc: &toc, pages: 100, progress: 2500, ..Default::default() };
    editor.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints), &data);
    canvas
}
fn pixels(canvas: &crate::gfx::Canvas, screen: Rect, r: Rect) -> Vec<u8> {
    (r.y..r.bottom())
        .flat_map(|y| (r.x..r.right()).map(move |x| canvas.gray_data()[(y * screen.w + x) as usize]))
        .collect()
}
#[test]
fn b4_orientation_specific_preview_composition_is_static() {
    for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
        let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let mut initial = ReaderLayout::new(&t, screen, &PageLayout::default(), &Default::default());
        let upper = initial.preview;
        let lower = initial.margin_diagram_rect();
        let baseline = margin_canvas(&mut initial);
        let wide = screen.w > screen.h;
        let content = if wide { preview::shared_guide_geometry(&t, upper).text } else { upper };
        if wide {
            assert_eq!(upper, lower, "one shared preview in the original large allocation");
            let v = ReferenceViewport::new(screen);
            assert_eq!(upper, v.rect(8., 76., 208., 156.));
            assert!(
                pixels(&baseline, screen, v.rect(76.7, 238., 70.6, 56.)).iter().all(|p| *p == PAPER),
                "no second thumbnail/placeholder"
            );
        } else {
            assert!(upper.intersect(&lower).is_none());
        }
        assert!(lower.bottom() < screen.bottom() - t.px(62.));
        let strip = Rect::new(upper.x + t.px(3.), upper.y + t.px(5.), t.px(2.), upper.h - t.px(10.));
        if !wide {
            assert!(
                pixels(&baseline, screen, strip).iter().all(|p| *p == PAPER),
                "portrait upper has no margin overlays"
            );
        }
        for selected in 0..3 {
            let mut guide_pixels = None;
            for margins in [Margins::default(), Margins { top: 12, bottom: 7, sides: 15 }] {
                let layout = PageLayout { margins, ..Default::default() };
                let mut editor = ReaderLayout::new(&t, screen, &layout, &Default::default());
                editor.state.margin = selected;
                let canvas = margin_canvas(&mut editor);
                assert_eq!(editor.margin_diagram_rect(), lower);
                assert_eq!(
                    pixels(&canvas, screen, content),
                    pixels(&baseline, screen, content),
                    "selected margin does not recompose Bar/Progress/Chapter content"
                );
                let drawn = pixels(&canvas, screen, lower);
                if let Some(before) = &guide_pixels {
                    assert_eq!(&drawn, before, "numbers never alter guide pixels");
                }
                guide_pixels = Some(drawn);
                let value = editor.value();
                editor.step(Step::More);
                assert_eq!(editor.value(), value + 1);
            }
        }
        for change in 0..3 {
            let mut layout = PageLayout::default();
            match change {
                0 => layout.bottom.on = false,
                1 => layout.progress = ProgressLine::Off,
                _ => layout.chapter_marks = false,
            }
            let mut editor = ReaderLayout::new(&t, screen, &layout, &Default::default());
            let drawn = margin_canvas(&mut editor);
            assert_ne!(
                pixels(&drawn, screen, upper),
                pixels(&baseline, screen, upper),
                "Bar/Progress/Chapter remain functional"
            );
            assert_eq!(editor.layout, layout);
        }
    }
}

#[test]
fn b4_only_selected_category_is_shaded_and_has_solid_black_indicators() {
    for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
        let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let initial = ReaderLayout::new(&t, screen, &PageLayout::default(), &Default::default());
        let r = initial.margin_diagram_rect();
        let wide = screen.w > screen.h;
        let g = if wide { preview::shared_guide_geometry(&t, r) } else { preview::guide_geometry(r) };
        if !wide {
            assert!((r.w * 92 - r.h * 116).abs() <= 116, "original portrait shape");
        }
        for selected in 0..3 {
            let mut editor = ReaderLayout::new(&t, screen, &PageLayout::default(), &Default::default());
            editor.state.margin = selected;
            let canvas = margin_canvas(&mut editor);
            for (i, marker) in g.markers.into_iter().enumerate() {
                assert!(r.contains_rect(&marker) && marker.intersect(&g.text).is_none());
                let data = pixels(&canvas, screen, marker.inset((r.w as f32 / 116. * 1.5).ceil() as i32));
                if i == selected || selected == 2 && i == 3 {
                    let solid = data.iter().filter(|p| **p == INK).count();
                    assert!(solid > (marker.w.max(marker.h) * 2) as usize, "solid black heads/shaft");
                    assert!(data.contains(&0xe6));
                } else {
                    assert!(data.iter().all(|p| *p == PAPER), "inactive indicator and shading are absent");
                }
            }
        }
    }
}
#[test]
fn onboarding_controls_form_one_bounded_group_with_comfortable_targets() {
    for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
        let base = Theme::for_dpi(300);
        let frame = crate::screens::setup::body_rect(&base, screen);
        let initial = PageLayout::default();
        let mut s = ReaderLayout::embedded(&base, screen, frame, &initial, &Default::default());
        assert_eq!(s.layout, initial, "opening the embedded layout must not change defaults");
        for r in [
            s.navigation.hit_rect(),
            s.master.cell,
            s.progress.cell,
            s.positions[0].hit_rect(),
            s.positions[1].hit_rect(),
            s.marks.cell,
        ] {
            assert!(frame.contains_rect(&r));
            assert!(r.h >= s.theme.px(44.));
        }
        assert!((frame.bottom() - s.marks.cell.bottom()).abs() <= s.theme.px(24.));
        assert_eq!(s.progress.cell.y - s.navigation.rect().bottom(), s.theme.px(12.));
        assert_eq!(s.positions[0].rect().y - s.progress.cell.bottom(), s.theme.px(4.));
        assert_eq!(s.marks.cell.y - s.positions[0].rect().bottom(), s.theme.px(4.));
        assert!(frame.contains_rect(&s.preview));
        assert!(s.preview.intersect(&s.progress.cell).is_none());
        let r = s.progress.cell;
        tap(&mut s, r);
        assert_eq!(s.layout.progress, ProgressLine::Off);
        let r = s.progress.cell;
        tap(&mut s, r);
        let old = s.layout.chapter_marks;
        let r = s.marks.cell;
        tap(&mut s, r);
        assert_eq!(s.layout.chapter_marks, !old);
    }
}
#[test]
fn defaults_reset_and_cancel_keep_draft_independent_of_publisher_settings() {
    let mut s = host();
    assert_eq!(s.state.margin, 2);
    assert_eq!(s.value(), 3);
    let initial = s.layout.clone();
    let t = s.theme.clone();
    let p = s.stepper.parts().2.center();
    s.on_gesture(&Gesture::Down(p), &t, &BarData::default());
    s.on_gesture(&Gesture::Cancel(p), &t, &BarData::default());
    assert_eq!(s.layout, initial);
    s.step(Step::More);
    s.layout.top.on = true;
    s.layout.progress = ProgressLine::Top;
    let reset = s.reset.rect();
    tap(&mut s, reset);
    assert_eq!(s.layout.margins, Margins::default());
    assert!(s.layout.top.on);
    assert_eq!(s.layout.progress, ProgressLine::Top);
    assert!(crate::document::Typography::default().book_margins);
}
#[test]
fn master_and_line_remember_their_choices_across_reopen_with_bottom_fallback() {
    let mut s = host();
    s.layout.top.on = true;
    s.layout.bottom.on = false;
    s.layout.progress = ProgressLine::Top;
    s.state.line = ProgressLine::Top;
    s.sync();
    let master = s.master.cell;
    tap(&mut s, master);
    let progress = s.progress.cell;
    tap(&mut s, progress);
    assert!(!s.layout.top.on && !s.layout.bottom.on);
    assert_eq!(s.layout.progress, ProgressLine::Off);
    let mut reopened = ReaderLayout::new(&s.theme, s.screen, &s.layout, &Default::default());
    let r = reopened.master.cell;
    tap(&mut reopened, r);
    let r = reopened.progress.cell;
    tap(&mut reopened, r);
    assert!(reopened.layout.top.on && !reopened.layout.bottom.on);
    assert_eq!(reopened.layout.progress, ProgressLine::Top);
    let mut off = PageLayout::default();
    off.top.on = false;
    off.bottom.on = false;
    let mut s = ReaderLayout::new(&s.theme, s.screen, &off, &Default::default());
    let r = s.master.cell;
    tap(&mut s, r);
    assert!(s.layout.bottom.on && !s.layout.top.on);
}
#[test]
fn child_and_picker_restore_one_draft_and_outside_dismisses_only_one_level() {
    let mut s = host();
    let r = s.navigation.rect();
    tap(&mut s, r);
    assert!(s.state.child && s.state.selected.is_none());
    let r = s.slots[3].rect();
    tap(&mut s, r);
    let r = s.selector.rect();
    tap(&mut s, r);
    assert_eq!(s.state.picker, Some(1));
    let mut rotated = ReaderLayout::restore(&s.theme, Rect::new(0, 0, 1648, 1236), s.resume());
    assert_eq!(rotated.state.selected, Some((1, 0)));
    assert!(rotated.state.child && rotated.state.picker.is_some());
    let r = rotated.preview;
    tap(&mut rotated, r);
    assert!(rotated.state.picker.is_none() && rotated.state.child);
    let r = rotated.bars[1].cell;
    tap(&mut rotated, r);
    assert!(rotated.state.selected.is_none());
    assert!(!rotated.layout.bottom.on);
    assert!(s.layout.bottom.on, "original snapshot is unchanged");
    let p = ReferenceViewport::new(rotated.screen).rect(6., 0., 44., 44.).center();
    rotated.on_gesture(&Gesture::Down(p), &Theme::for_dpi(300), &BarData::default());
    assert!(rotated.on_gesture(&Gesture::Tap(p), &Theme::for_dpi(300), &BarData::default()).is_none());
    assert!(!rotated.state.child);
    assert!(!rotated.layout.bottom.on);
    let preview = s.preview;
    tap(&mut s, preview);
    for view in [&mut s, &mut rotated] {
        if !view.state.child {
            let nav = view.navigation.rect();
            tap(view, nav);
        }
        assert!(view.state.child);
        let layout = view.layout.clone();
        let p = view.close_rect().center();
        let t = Theme::for_dpi(300);
        view.on_gesture(&Gesture::Down(p), &t, &BarData::default());
        assert!(matches!(view.on_gesture(&Gesture::Tap(p), &t, &BarData::default()), Some(LayoutEvent::Close)));
        assert_eq!(view.layout, layout);
    }
}

#[test]
fn picker_opens_on_the_current_types_page_instead_of_the_previous_collection_page() {
    let mut s = host();
    s.layout.top.on = true;
    s.state.child = true;
    s.state.selected = Some((0, 2));
    s.rebuild();
    let r = s.selector.rect();
    tap(&mut s, r);
    assert_eq!(s.state.picker, Some(3));
    assert_eq!(s.collection.displayed, 3);
    assert_eq!(s.rows.page, 2);
    assert_eq!(s.rows.visible().count(), 5);
    assert!(s.rows.visible().any(|(i, _)| i == 12), "the current Clock type is visible");
}
