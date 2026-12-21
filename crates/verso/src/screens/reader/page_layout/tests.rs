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
fn b4_margin_guide_is_pixel_stable_across_all_numeric_values() {
    for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
        let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let area = ReaderLayout::new(&t, screen, &PageLayout::default(), &Default::default()).preview;
        let render = |layout: &PageLayout, selected| {
            let mut canvas = crate::gfx::Canvas::new(screen.w as u32, screen.h as u32);
            let (mut text, mut icons, mut hints) =
                (crate::gfx::TextRenderer::new(), crate::gfx::IconRenderer::default(), Vec::new());
            preview::draw_margin_guide(
                &mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints),
                area,
                selected,
                Some((layout, &BarData::default(), false)),
            );
            canvas
        };
        for selected in 0..3 {
            let baseline = render(&PageLayout::default(), selected);
            for margins in [
                Margins::default(),
                Margins { top: 12, bottom: 2, sides: 3 },
                Margins { top: 2, bottom: 12, sides: 3 },
                Margins { top: 2, bottom: 2, sides: 15 },
                Margins { top: 12, bottom: 7, sides: 15 },
            ] {
                let layout = PageLayout { margins, ..Default::default() };
                let drawn = render(&layout, selected);
                assert_eq!(baseline.gray_data(), drawn.gray_data(), "numeric values never resize/recompose the guide");
                let mut editor = ReaderLayout::new(&t, screen, &layout, &Default::default());
                assert_eq!(editor.layout, layout);
                editor.state.margin = selected;
                let value = editor.value();
                editor.step(Step::More);
                assert_eq!(editor.value(), value + 1, "existing numeric margin controls still edit the real draft");
            }
        }
    }
}

#[test]
fn b4_margin_markers_are_consistent_and_clear_of_text_bars_and_progress() {
    for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
        let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let r = ReaderLayout::new(&t, screen, &PageLayout::default(), &Default::default()).preview;
        for top in [false, true] {
            let mut layout = PageLayout::default();
            layout.top.on = top;
            let g = preview::guide_geometry(&t, r, Some(&layout));
            assert_eq!((g.markers[0].w, g.markers[0].h), (g.markers[2].h, g.markers[2].w));
            assert_eq!(g.markers[0].h, g.markers[1].h);
            for marker in g.markers {
                assert!(r.contains_rect(&marker) && marker.intersect(&g.text).is_none());
                for occupied in g.bars.into_iter().flatten().chain(g.line) {
                    assert!(marker.intersect(&occupied).is_none());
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
    let p = rotated.close_rect().center();
    rotated.on_gesture(&Gesture::Down(p), &Theme::for_dpi(300), &BarData::default());
    assert!(rotated.on_gesture(&Gesture::Tap(p), &Theme::for_dpi(300), &BarData::default()).is_none());
    assert!(!rotated.state.child);
    assert!(!rotated.layout.bottom.on);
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
