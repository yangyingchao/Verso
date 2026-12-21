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
fn b4_margin_axes_change_independently_with_existing_bar_and_progress_reservations() {
    for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
        let baseline = PageLayout::default();
        let area = Rect::new(18, 294, 116, 92);
        let frame = preview::page_frame(area, screen);
        assert!(area.contains_rect(&frame));
        assert!(
            (frame.w * screen.h - frame.h * screen.w).abs() <= screen.w.max(screen.h),
            "page ratio retained within one rendered pixel"
        );
        let r = Rect::new(0, 0, screen.w / 3, screen.h / 3);
        let (base, _) = preview::configured_geometry(r, screen, 300., &baseline);
        for axis in 0..3 {
            let mut layout = baseline.clone();
            match axis {
                0 => layout.margins.top = 12,
                1 => layout.margins.bottom = 12,
                _ => layout.margins.sides = 15,
            }
            let (text, _) = preview::configured_geometry(r, screen, 300., &layout);
            match axis {
                0 => {
                    assert!(text.y > base.y);
                    assert_eq!(text.bottom(), base.bottom());
                    assert_eq!((text.x, text.w), (base.x, base.w));
                }
                1 => {
                    assert!(text.bottom() < base.bottom());
                    assert_eq!(text.y, base.y);
                    assert_eq!((text.x, text.w), (base.x, base.w));
                }
                _ => {
                    assert!(text.x > base.x && text.w < base.w);
                    assert_eq!((text.y, text.h), (base.y, base.h));
                }
            }
            assert_eq!(layout.top, baseline.top);
            assert_eq!(layout.bottom, baseline.bottom);
            assert_eq!(layout.progress, baseline.progress);
            let g = layout.geometry(screen.w, screen.h, 300.);
            assert!(g.bottom_bar.is_some() && g.progress_line.is_some());
        }
        let render = |selected| {
            let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
            let mut canvas = crate::gfx::Canvas::new(screen.w as u32, screen.h as u32);
            let (mut text, mut icons, mut hints) =
                (crate::gfx::TextRenderer::new(), crate::gfx::IconRenderer::default(), Vec::new());
            preview::draw_configured(
                &mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints),
                r,
                screen,
                &baseline,
                &BarData::default(),
                selected,
                false,
            );
            canvas
        };
        let plain = render(None);
        let annotated = render(Some(1));
        let g = baseline.geometry(screen.w, screen.h, 300.);
        for area in [g.bottom_bar.unwrap(), g.progress_line.unwrap()] {
            let project = |v: i32, extent: i32, total: i32| (v as f64 * extent as f64 / total as f64).round() as i32;
            let area = Rect::new(
                r.x + project(area.x, r.w, screen.w),
                r.y + project(area.y, r.h, screen.h),
                project(area.w, r.w, screen.w),
                project(area.h, r.h, screen.h),
            );
            for y in area.y..area.bottom() {
                for x in area.x..area.right() {
                    let i = (y * screen.w + x) as usize;
                    assert_eq!(
                        plain.gray_data()[i],
                        annotated.gray_data()[i],
                        "dimension annotation must not cover bar/progress content"
                    );
                }
            }
        }
    }
}
#[test]
fn b4_margin_preview_projects_the_actual_selected_model_and_retains_saved_values() {
    for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
        let t = Theme::for_dpi(300);
        for values in [
            Margins { sides: 2, top: 2, bottom: 2 },
            Margins::default(),
            Margins { sides: 15, top: 12, bottom: 7 },
            Margins { sides: 20, top: 20, bottom: 20 },
        ] {
            let layout = PageLayout { margins: values, ..Default::default() };
            let mut editor = ReaderLayout::new(&t, screen, &layout, &Default::default());
            let r = editor.preview;
            let (text, bands) = preview::configured_geometry(r, screen, t.dpi, &editor.layout);
            let actual = layout.geometry(screen.w, screen.h, t.dpi);
            let sx = r.w as f64 / screen.w as f64;
            let sy = r.h as f64 / screen.h as f64;
            assert_eq!(text.x - r.x, (actual.side as f64 * sx).round() as i32);
            assert_eq!(text.y - r.y, (actual.top as f64 * sy).round() as i32);
            assert_eq!(r.bottom() - text.bottom(), (actual.bottom as f64 * sy).round() as i32);
            assert_eq!(bands[2].w, bands[3].w);
            assert!(r.contains_rect(&text));
            assert_eq!(editor.layout, layout, "opening preview does not change effective margins");
            let mut canvas = crate::gfx::Canvas::new(screen.w as u32, screen.h as u32);
            canvas.fill(0x88);
            let (mut text_renderer, mut icons, mut hints) =
                (crate::gfx::TextRenderer::new(), crate::gfx::IconRenderer::default(), Vec::new());
            preview::draw_configured(
                &mut DrawCx::new(&mut canvas, &mut text_renderer, &mut icons, &editor.theme, &mut hints),
                r,
                screen,
                &layout,
                &BarData::default(),
                Some(2),
                false,
            );
            // The canvas centers its antialiased outline stroke on r's edge.
            let outline = r.inset_xy(-editor.theme.hairline, -editor.theme.hairline);
            for y in r.y - 16..r.bottom() + 16 {
                for x in r.x - 16..r.right() + 16 {
                    if !outline.contains(crate::geom::Point::new(x, y)) {
                        assert_eq!(
                            canvas.gray_data()[(y * screen.w + x) as usize],
                            0x88,
                            "preview must not draw outside its outline"
                        );
                    }
                }
            }
            let before = text;
            editor.state.margin = 2;
            editor.step(Step::More);
            let (after, _) = preview::configured_geometry(r, screen, t.dpi, &editor.layout);
            if values.sides < MAX_MARGIN_MM {
                assert!(after.w < before.w);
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
