//! Frozen drawer composition, reference scaling and truthful optional readings.

use super::*;
use crate::ui::layout::ReferenceViewport;

#[test]
fn landscape_orientation_keeps_full_host_and_scales_three_equal_choice_regions() {
    for (w, h) in [(480, 360), (1648, 1236), (800, 600)] {
        for auto in [None, Some(AutoRotate::All)] {
            let screen = Rect::new(0, 0, w, h);
            let t = Theme::for_dpi(300).with_reference(ReferenceViewport::new(screen));
            let mut d = TopDrawer::new(
                &t,
                screen,
                Orientation::Landscape,
                false,
                None,
                LightRange::default(),
                net(None, false),
                vec![Tile::Orientation],
                None,
                Instant::now(),
            )
            .with_auto_rotate(&t, auto);
            tap_tile(&mut d, Tile::Orientation);
            assert_eq!(d.rect(), ReferenceViewport::new(screen).rect(192., 0., 288., 360.));
            let rows = [Edge::Left, Edge::Bottom, Edge::Right].map(|e| d.rotation_arrow(e).unwrap());
            assert!((rows[0].y - t.px(44.)).abs() <= 1);
            assert!((rows[2].bottom() - t.px(if auto.is_some() { 250. } else { 348. })).abs() <= 1);
            assert!((rows[0].h - rows[2].h).abs() <= 1);
            assert!((rows[1].y - rows[0].bottom() - (rows[2].y - rows[1].bottom())).abs() <= 1);
            let mut canvas = Canvas::new(w as u32, h as u32);
            let (mut text, mut icons, mut hints) = (TextRenderer::new(), IconRenderer::default(), Vec::new());
            d.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
            for r in rows {
                assert!(d.rect().contains_rect(&r) && r.h >= t.px(44.));
                let pixels: Vec<_> = (r.y..r.bottom())
                    .flat_map(|y| (r.x..r.right()).map(move |x| (x, y)))
                    .filter(|(x, y)| canvas.gray_data()[(y * w + x) as usize] < 128)
                    .collect();
                let minx = pixels.iter().map(|p| p.0).min().unwrap();
                let maxx = pixels.iter().map(|p| p.0).max().unwrap();
                let miny = pixels.iter().map(|p| p.1).min().unwrap();
                let maxy = pixels.iter().map(|p| p.1).max().unwrap();
                let (pw, ph) = (maxx - minx + 1, maxy - miny + 1);
                assert!(ph >= r.h - t.px(8.), "previews use their allocated height");
                assert!((pw * 3 - ph * 4).abs() <= 8, "viewport proportions retained");
            }
        }
    }
}

#[test]
fn dock_and_touch_targets_match_physical_edges() {
    for (w, h, dpi) in crate::ui::fit::touch_screens() {
        let screen = Rect::new(0, 0, w, h);
        let t = Theme::for_dpi(dpi).with_reference(ReferenceViewport::new(screen));
        let layout = DrawerLayout::new(&t, screen, 2, 9, false, false);
        let orientation = if w > h { Orientation::Landscape } else { Orientation::Portrait };
        let rotation = RotationPanel::new(&t, screen, orientation, Some(AutoRotate::All));
        for panel in [layout.panel, rotation.panel] {
            assert!(screen.contains_rect(&panel));
            assert_eq!(panel.y, screen.y, "{screen:?}");
            assert_eq!(panel.right(), screen.right(), "{screen:?}");
        }
        let mut controls = layout.tiles.clone();
        controls.extend(layout.sliders.iter().map(|r| row_parts(&t, *r, w > h).slider));
        crate::ui::fit::check_targets(&t, layout.panel, &controls);
        let mut choices = rotation.arrows[..3].to_vec();
        choices.extend(rotation.auto.unwrap().1);
        crate::ui::fit::check_targets(&t, rotation.panel, &choices);

        let mut d = TopDrawer::new(
            &t,
            screen,
            orientation,
            false,
            Some(LIGHT),
            LightRange::default(),
            net(Some(true), false),
            vec![Tile::Orientation, Tile::Connections, Tile::Refresh],
            None,
            Instant::now(),
        );
        let mut targets = d.layout.tiles.clone();
        targets.extend([d.back.as_ref().unwrap().rect(), d.settings.rect()]);
        targets.extend([d.light.as_ref().unwrap().bounds(), d.warmth.as_ref().unwrap().bounds()]);
        crate::ui::fit::check_targets(&t, d.rect(), &targets);
        // The grip is a cue. Swipe dismissal is not restricted to its three-pixel line.
        let side = crate::ui::fit::touch_minimum(&t);
        let grip = Rect::new(d.layout.handle.center().x - side / 2, d.rect().bottom() - side, side, side);
        for from in crate::ui::fit::sample_points(grip) {
            d.on_gesture(&Gesture::Down(from));
            assert_eq!(
                d.on_gesture(&Gesture::Swipe { dir: Direction::Up, from, to: Point::new(from.x, 0) }),
                Some(DrawerEvent::Close)
            );
        }
        tap_tile(&mut d, Tile::Connections);
        assert_eq!(d.rect().right(), screen.right());
        assert_eq!(d.rect().y, screen.y);
        let mut targets = vec![d.connections.transfer.0, d.connections.policy.hit_rect()];
        for (_, row, toggle) in &d.connections.rows {
            assert!(row.contains_rect(&toggle.hit_rect()));
            targets.push(toggle.hit_rect());
        }
        crate::ui::fit::check_targets(&t, d.rect(), &targets);
    }
}

fn rows(l: &DrawerLayout) -> Vec<Vec<Rect>> {
    let mut rows: Vec<Vec<Rect>> = Vec::new();
    for &r in &l.tiles {
        match rows.last_mut() {
            Some(row) if row[0].y == r.y => row.push(r),
            _ => rows.push(vec![r]),
        }
    }
    rows
}

#[test]
fn approved_counts_and_lighting_fit_complete_rows_at_native_scales() {
    let expected_p =
        [vec![], vec![1], vec![2], vec![3], vec![4], vec![3, 2], vec![3, 3], vec![4, 3], vec![4, 4], vec![3, 3, 3]];
    let expected_l = [
        vec![],
        vec![1],
        vec![2],
        vec![3],
        vec![2, 2],
        vec![3, 2],
        vec![3, 3],
        vec![3, 2, 2],
        vec![3, 3, 2],
        vec![3, 3, 3],
    ];
    for (dpi, w, h) in
        [(300, 1236, 1648), (300, 1648, 1236), (167, 600, 800), (167, 800, 600), (300, 1860, 2480), (300, 2480, 1860)]
    {
        let screen = Rect::new(0, 0, w, h);
        let v = ReferenceViewport::new(screen);
        let t = Theme::for_dpi(dpi).with_reference(v);
        for count in 0..=9 {
            for lights in 0..=2 {
                let l = DrawerLayout::new(&t, screen, lights, count, false, false);
                let wide = w > h;
                let actual = rows(&l);
                assert_eq!(
                    actual.iter().map(Vec::len).collect::<Vec<_>>(),
                    if wide { &expected_l[count] } else { &expected_p[count] }.clone()
                );
                assert_eq!(l.panel.y, screen.y);
                assert!(screen.contains_rect(&l.panel));
                if wide {
                    assert_eq!(l.panel, v.rect(192., 0., 288., 360.));
                } else {
                    assert_eq!(l.panel.w, screen.w);
                }
                assert_eq!(l.sliders.len(), lights);
                for pair in l.sliders.windows(2) {
                    assert_eq!(pair[0].x, pair[1].x);
                    assert_eq!(pair[0].bottom(), pair[1].y);
                }
                for row in actual {
                    assert_eq!(row.first().unwrap().x, l.panel.x + t.px(16.));
                    assert!((row.last().unwrap().right() - (l.panel.right() - t.px(16.))).abs() <= 1);
                    for (i, a) in row.iter().enumerate() {
                        assert!((a.h - t.px(56.)).abs() <= 1);
                        assert!(l.panel.contains_rect(a));
                        assert!(a.bottom() <= l.handle.y);
                        for b in &row[i + 1..] {
                            assert!(a.intersect(b).is_none());
                            assert!((a.w - b.w).abs() <= 1);
                        }
                    }
                }
                assert_eq!(l.handle.center().x, l.panel.center().x);
                assert!(l.panel.contains_rect(&l.handle));
            }
        }
    }
}

#[test]
fn reference_panel_heights_header_and_slider_columns_match_frozen_contract() {
    let t = Theme::for_dpi(300);
    let p = Rect::new(0, 0, 360, 480);
    assert_eq!(DrawerLayout::new(&t, p, 2, 4, false, false).panel.h, 207);
    assert_eq!(DrawerLayout::new(&t, p, 2, 9, false, false).panel.h, 331);
    assert_eq!(DrawerLayout::new(&t, p, 0, 0, false, false).panel.h, 53);
    let screen = Rect::new(0, 0, 480, 360);
    let t = t.with_reference(ReferenceViewport::new(screen));
    let l = DrawerLayout::new(&t, screen, 2, 9, false, false);
    assert_eq!(l.status.h, 44);
    assert_eq!(l.sliders[0], Rect::new(208, 48, 256, 44));
    let parts = row_parts(&t, l.sliders[0], true);
    assert_eq!(parts.slider, Rect::new(292, 48, 140, 44));
    assert_eq!(parts.value, Rect::new(440, 48, 24, 44));
    let grid_bottom = l.tiles.last().unwrap().bottom();
    assert_eq!(grid_bottom, 322);
    assert_eq!(grid_bottom + 8, 330, "minimal content includes the complete handle band");
    // Canonical browser devices have a 358px interior inside their 1px
    // frame: 358 - 8 - 322 = 28px. Native has no browser frame, so its
    // full-height 360px panel retains two additional pixels of breathing.
    assert_eq!(358 - 8 - grid_bottom, 28);
    assert_eq!(l.panel.bottom() - 8 - grid_bottom, 30);
    assert_eq!(l.handle, Rect::new(320, 355, 32, 3));
}

#[test]
fn fixed_header_is_independent_of_caller_widgets_and_network_state() {
    for screen in [Rect::new(0, 0, 360, 480), Rect::new(0, 0, 480, 360)] {
        let t = Theme::for_dpi(300).with_reference(ReferenceViewport::new(screen));
        for book in [None, Some(TopDrawerBook { title: "An open book".into(), searchable: true })] {
            let mut d = TopDrawer::new(
                &t,
                screen,
                Orientation::Portrait,
                false,
                None,
                LightRange::default(),
                net(Some(true), false),
                vec![],
                book,
                Instant::now(),
            );
            let home = d.back_rect().unwrap();
            let settings = d.settings_rect().unwrap();
            let panel = d.rect();
            assert_eq!(home, Rect::new(panel.x + 3, 0, 44, 44));
            assert_eq!(settings, Rect::new(panel.right() - 47, 0, 44, 44));
            assert!(home.intersect(&settings).is_none());
            assert_eq!(tap(&mut d, home.center()), Some(DrawerEvent::CloseBook));
            assert_eq!(tap(&mut d, settings.center()), Some(DrawerEvent::Settings));
            let header = d.layout.status;
            d.set_net(&t, net(Some(true), true), Instant::now());
            assert_eq!(d.layout.status, header, "running SSH never moves centered clock/header");
        }
    }
}

#[test]
fn lighting_readings_can_arrive_in_stages_without_resetting_existing_levels() {
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 360, 480);
    let mut d = TopDrawer::new(
        &t,
        screen,
        Orientation::Portrait,
        false,
        None,
        LightRange::default(),
        net(None, false),
        vec![],
        None,
        Instant::now(),
    );
    assert!(d.layout.sliders.is_empty());
    assert!(d.set_frontlight(&t, Frontlight { brightness: 0, warmth: None }));
    assert_eq!(d.layout.sliders.len(), 1);
    assert!(d.set_frontlight(&t, Frontlight { brightness: 8, warmth: Some(9) }));
    assert_eq!(d.layout.sliders.len(), 2);
    assert_eq!(d.light.as_ref().unwrap().value, 0., "late warmth does not replace an existing brightness value");
    assert_eq!(d.warmth.as_ref().unwrap().value, 9.);
    assert!(!d.set_frontlight(&t, Frontlight { brightness: 1, warmth: None }));
    assert_eq!(d.warmth.as_ref().unwrap().value, 9.);
}

#[test]
fn rendering_keeps_underlying_pixels_and_clock_center_with_optional_battery() {
    for (w, h) in [(1236, 1648), (1648, 1236)] {
        let t = Theme::for_dpi(300);
        for dark in [false, true] {
            let mut d = TopDrawer::new(
                &t,
                Rect::new(0, 0, w, h),
                Orientation::Portrait,
                dark,
                Some(LIGHT),
                LightRange::default(),
                net(None, false),
                vec![Tile::DarkMode, Tile::Orientation, Tile::Refresh],
                None,
                Instant::now(),
            );
            for battery in [
                None,
                Some(crate::platform::Battery { percent: 0, charging: false }),
                Some(crate::platform::Battery { percent: 82, charging: true }),
                Some(crate::platform::Battery { percent: 100, charging: false }),
            ] {
                let mut canvas = Canvas::new(w as u32, h as u32);
                canvas.fill(0x77);
                let (mut text, mut icons, mut hints) = (TextRenderer::new(), IconRenderer::default(), Vec::new());
                let mut cx = DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints);
                cx.battery = battery;
                d.draw(&mut cx);
                let outside = if w > h { Point::new(10, h / 2) } else { Point::new(w / 2, h - 10) };
                assert_eq!(canvas.gray_data()[(outside.y * w + outside.x) as usize], 0x77);
                if !dark
                    && battery.is_some_and(|b| b.percent == 82)
                    && let Ok(dir) = std::env::var("PPW5_LIST_QA")
                {
                    crate::gfx::save_gray_png(
                        &std::path::Path::new(&dir).join(format!("drawer-{w}.png")),
                        w as u32,
                        h as u32,
                        canvas.gray_data(),
                    )
                    .unwrap();
                }
                let value = d.capture_state();
                let r = value["battery_rect"].as_array().unwrap();
                let bounds = Rect::new(
                    r[0].as_i64().unwrap() as i32,
                    r[1].as_i64().unwrap() as i32,
                    r[2].as_i64().unwrap() as i32,
                    r[3].as_i64().unwrap() as i32,
                );
                let mut expected = Canvas::new(w as u32, h as u32);
                expected.fill(PAPER);
                if let Some(reading) = battery {
                    icons.draw(&mut expected, Icon::battery(reading), bounds, INK);
                }
                // Include the former detached bolt's entire area.
                for line in bounds.y..bounds.bottom() {
                    let start = (line * canvas.width() as i32 + bounds.x) as usize;
                    let end = start + (bounds.w + t.px(13.)) as usize;
                    assert_eq!(&canvas.gray_data()[start..end], &expected.gray_data()[start..end]);
                }
                let clock = value["clock"]["rect"].as_array().unwrap();
                let (x, y, w, h) = (
                    clock[0].as_i64().unwrap() as i32,
                    clock[1].as_i64().unwrap() as i32,
                    clock[2].as_i64().unwrap() as i32,
                    clock[3].as_i64().unwrap() as i32,
                );
                assert_eq!(
                    (y..y + h)
                        .flat_map(|y| (x..x + w).map(move |x| (x, y)))
                        .map(|(x, y)| canvas.gray_data()[(y * canvas.width() as i32 + x) as usize])
                        .min(),
                    Some(INK),
                    "clock uses strongest approved black"
                );
                assert_eq!(
                    clock[0].as_i64().unwrap() * 2 + clock[2].as_i64().unwrap(),
                    d.layout.panel.center().x as i64 * 2
                );
            }
        }
    }
}

#[test]
fn dark_palette_keeps_contrast_and_pending_reversal_owned_by_native_controls() {
    let (base, mut d) = drawer(net(Some(true), false));
    d.dark = true;
    d.chosen = vec![Tile::Transfer, Tile::DarkMode, Tile::Orientation];
    d.place(&base);
    let t = base.with_reference(ReferenceViewport::new(d.screen));
    let mut canvas = Canvas::new(d.screen.w as u32, d.screen.h as u32);
    let (mut text, mut icons, mut hints) = (TextRenderer::new(), IconRenderer::default(), Vec::new());
    d.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
    let pixel = |canvas: &Canvas, p: Point| canvas.gray_data()[(p.y * d.screen.w + p.x) as usize];
    let unavailable = d.layout.tiles[0];
    assert_eq!(
        pixel(&canvas, Point::new(unavailable.x + t.px(8.), unavailable.y + t.px(8.))),
        0xdd,
        "output polarity maps this row to native #222222, nearest approved #1f1f1f"
    );
    let selected = d.layout.tiles[1];
    assert_eq!(
        pixel(&canvas, Point::new(selected.x + t.px(8.), selected.y + t.px(8.))),
        INK_FILL,
        "native anti-ghosting fill remains authoritative"
    );
    let track = row_parts(&t, d.layout.sliders[0], false).slider;
    assert_eq!(
        pixel(&canvas, Point::new(track.right() - t.px(20.), track.center().y)),
        0x99,
        "output polarity maps the unfilled track to approved #666666"
    );

    let mut state = net(Some(true), false);
    state.bluetooth = Some(true);
    state.bluetooth_pending = Some(false);
    d.set_net(&base, state, Instant::now());
    assert!(d.connections.rows.is_empty(), "network updates must not measure the unopened child");
    d.open_connections();
    let toggle = &d.connections.rows.iter().find(|(c, _, _)| *c == Connection::Bluetooth).unwrap().2;
    let point = Point::new(toggle.rect().x + t.px(6.), toggle.rect().center().y);
    assert!(toggle.on && toggle.enabled);
    d.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
    let toggle = &d.connections.rows.iter().find(|(c, _, _)| *c == Connection::Bluetooth).unwrap().2;
    assert!(toggle.on && toggle.enabled, "neutral pending paint cannot disable reversal or change confirmed state");
    assert_eq!(canvas.gray_data()[(point.y * d.screen.w + point.x) as usize], 0x99);
}

#[test]
fn combined_connections_measure_actual_fonts_and_keep_complete_independent_targets() {
    use crate::ui::layout::ReferenceViewport;
    let mut records = vec![];
    for wide in [false, true] {
        for alternate in [false, true] {
            for bluetooth in [false, true] {
                for worst in [false, true] {
                    for endpoint in 0..3 {
                        let screen = if wide { Rect::new(0, 0, 1440, 1080) } else { Rect::new(0, 0, 1080, 1440) };
                        let t = Theme::for_dpi(300).with_reference(ReferenceViewport::new(screen));
                        let mut state = net(Some(true), false);
                        state.bluetooth = bluetooth.then_some(true);
                        if worst {
                            state.wifi_failure =
                                Some("File transfer cleanup failed. Retry cleanup there; restart Verso if blocked.");
                            state.bluetooth_pending = bluetooth.then_some(false);
                            state.ssh.unavailable =
                                Some("No SSH keys: add one to .adds/verso-redesign/ssh/authorized_keys");
                        }
                        if endpoint != 0 {
                            state.ssh.running = true;
                            state.ssh.unavailable = None;
                            state.ssh.hostname = Some(format!("verso-redesign-{}", "w".repeat(48)));
                            state.ssh.address = (endpoint == 1).then(|| "192.168.100.200".into());
                        }
                        let mut d = TopDrawer::new(
                            &t,
                            screen,
                            if wide { Orientation::Landscape } else { Orientation::Portrait },
                            false,
                            None,
                            LightRange::default(),
                            state,
                            vec![Tile::Connections],
                            None,
                            Instant::now(),
                        );
                        d.set_wifi_policy(&t, true, !worst, false);
                        let mut text = TextRenderer::new();
                        if alternate {
                            assert!(
                                text.set_ui_font(Some((
                                    "Literata",
                                    &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                                        .join("../../assets/fonts/Literata-Regular.ttf")
                                )))
                            );
                        }
                        d.place_connections_measured(&t, &mut text);
                        let mut bottom = t.px(36.);
                        for (_, row, toggle) in &d.connections.rows {
                            assert_eq!(row.y, bottom);
                            assert!(row.h >= t.px(44.));
                            assert_eq!((toggle.hit_rect().w, toggle.hit_rect().h), (t.px(44.), t.px(44.)));
                            bottom = row.bottom();
                        }
                        assert_eq!(d.connections.transfer.0.y, bottom);
                        assert_eq!(d.connections.transfer.0.h, t.px(44.));
                        assert!(d.connections.policy.hit_rect().h >= t.px(44.));
                        assert!(d.connections.policy_row.y >= d.connections.transfer.0.bottom() + t.px(28.));
                        if endpoint != 0 {
                            assert!(
                                d.net
                                    .connection(Connection::Ssh)
                                    .detail
                                    .contains(&format!("verso-redesign-{}", "w".repeat(48))),
                                "full actual hostname remains authoritative in Settings"
                            );
                        }
                        records.push(serde_json::json!({"landscape":wide,"font":if alternate {"Literata"}else{"Inter"},"bluetooth":bluetooth,"combined_native_diagnostics":worst,"maximum_native_prefixed_ssh_hostname":endpoint != 0,"known_ip":endpoint == 1,"display_endpoint":d.panel_detail(Connection::Ssh),"content_bottom_logical":d.connections.content_bottom as f32 / 3.,"handle_top_logical":d.connections.handle.y as f32 / 3.,"overflow_logical":(d.connections.content_bottom - d.connections.handle.y).max(0) as f32 / 3.}));
                    }
                }
            }
        }
    }
    if let Some(folder) = std::env::var_os("VERSO_CONNECTIVITY_FIXTURE_OUT") {
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            std::path::Path::new(&folder).join("adaptive-fit.json"),
            serde_json::to_vec_pretty(&records).unwrap(),
        )
        .unwrap();
    }
    assert!(
        records.iter().all(|r| r["overflow_logical"].as_f64().unwrap() == 0.),
        "all approved combined content fits before handle; see adaptive-fit.json"
    );
}
