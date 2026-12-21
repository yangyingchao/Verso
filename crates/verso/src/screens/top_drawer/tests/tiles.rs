//! Configuration projection, existing actions and contextual gesture ownership.

use super::*;
use crate::ui::layout::ReferenceViewport;

#[test]
fn saved_order_visibility_and_capability_projection_never_rewrite_configuration() {
    let (t, mut d) = drawer(net(Some(true), false));
    d.chosen = vec![Tile::Bluetooth, Tile::PageAnimation, Tile::Sync];
    let saved = d.chosen.clone();
    d.place(&t);
    assert!(d.tile_kinds().is_empty());
    d = d.with_sync(&t, true);
    assert_eq!(d.tile_kinds(), [Tile::Sync]);
    d = d.with_page_animation(&t, Some(false));
    assert_eq!(d.tile_kinds(), [Tile::PageAnimation, Tile::Sync]);
    d.set_net(&t, NetState { bluetooth: Some(false), ..net(Some(true), false) }, Instant::now());
    assert_eq!(d.tile_kinds(), saved);
    d.set_net(&t, net(Some(true), false), Instant::now());
    assert_eq!(d.tile_kinds(), saved, "a missing later reading does not remove known hardware");
    assert_eq!(d.tile_view(Tile::Bluetooth).0, TileState::Unknown);
    d = d.with_quick_controls(&t, false);
    assert!(d.tile_kinds().is_empty() && d.layout.tiles.is_empty());
    assert_eq!(d.chosen, saved);
    d = d.with_quick_controls(&t, true);
    assert_eq!(d.tile_kinds(), saved);
    assert_eq!(d.chosen, saved);
}

#[test]
fn fixed_settings_is_excluded_and_complete_inventory_is_not_capacity_limited() {
    assert_eq!(Tile::Connections.icon(), Icon::SettingsConnections);
    let (t, mut d) = drawer(net(Some(true), false));
    d.chosen = vec![Tile::Report, Tile::Settings, Tile::Sleep, Tile::Exit];
    d.place(&t);
    assert_eq!(d.tile_kinds(), [Tile::Report, Tile::Sleep, Tile::Exit]);
    assert_eq!(Tile::ALL.len(), 14);
    assert!(!Tile::ALL.contains(&Tile::Settings));
    assert!(!Tile::ALL.contains(&Tile::About));
    assert!(Tile::ALL.contains(&Tile::Connections));
    assert_eq!(tap_tile(&mut d, Tile::Report), Some(DrawerEvent::Report));
    assert_eq!(tap_tile(&mut d, Tile::Sleep), Some(DrawerEvent::Sleep));
    assert_eq!(tap_tile(&mut d, Tile::Exit), Some(DrawerEvent::Exit));
    assert_eq!(tap_tile(&mut d, Tile::Settings), Some(DrawerEvent::Settings));
}

#[test]
fn supported_non_network_actions_keep_values_and_restore_failed_preferences() {
    let (t, mut d) = drawer(net(Some(true), false));
    d.chosen = vec![Tile::DarkMode, Tile::Refresh, Tile::PageAnimation, Tile::SwapPageButtons];
    d.place(&t);
    assert_eq!(d.tile_kinds(), [Tile::DarkMode, Tile::Refresh]);
    assert_eq!(tap_tile(&mut d, Tile::DarkMode), Some(DrawerEvent::DarkMode(true)));
    d.dark = true;
    assert_eq!(d.tile_view(Tile::DarkMode).0, TileState::On);
    assert_eq!(tap_tile(&mut d, Tile::DarkMode), Some(DrawerEvent::DarkMode(false)));
    assert_eq!(tap_tile(&mut d, Tile::Refresh), Some(DrawerEvent::Refresh));
    d = d.with_page_animation(&t, Some(false)).with_swap_page_buttons(&t, Some(false));
    assert_eq!(tap_tile(&mut d, Tile::PageAnimation), Some(DrawerEvent::PageAnimation(true)));
    assert_eq!(d.tile_view(Tile::PageAnimation).0, TileState::On);
    d.set_page_animation(false);
    assert_eq!(d.tile_view(Tile::PageAnimation).0, TileState::Off);
    assert_eq!(tap_tile(&mut d, Tile::SwapPageButtons), Some(DrawerEvent::SwapPageButtons(true)));
    d.set_swap_page_buttons(false);
    assert_eq!(d.tile_view(Tile::SwapPageButtons).0, TileState::Off);
}

#[test]
fn deferred_transfer_and_restored_sync_keep_independent_action_guards() {
    let (t, mut d) = drawer(net(Some(true), false));
    d.chosen = vec![Tile::Wifi, Tile::Transfer, Tile::Sync];
    d = d.with_sync(&t, true);
    assert_eq!(d.tile_view(Tile::Transfer).0, TileState::Unavailable);
    assert_eq!(tap_tile(&mut d, Tile::Transfer), None);
    assert_eq!(tap_tile(&mut d, Tile::Sync), Some(DrawerEvent::Sync));
    d.set_sync_busy(true);
    assert_eq!(d.tile_view(Tile::Sync).0, TileState::Pending);
    assert_eq!(tap_tile(&mut d, Tile::Sync), None);
    d.set_sync_busy(false);
    assert_eq!(tap_tile(&mut d, Tile::Sync), Some(DrawerEvent::Sync));
    assert_eq!(d.tile_view(Tile::Wifi).0, TileState::On);
    assert!(d.tile_view(Tile::Wifi).3.is_empty());
    assert_eq!(tap_tile(&mut d, Tile::Wifi), Some(DrawerEvent::Wifi(false)));
    assert_eq!(d.tile_view(Tile::Transfer).3, "Unavailable");
}

#[test]
fn grouped_and_individual_services_share_confirmed_pending_and_action_guards() {
    let (t, mut d) = drawer(NetState { bluetooth: Some(true), ..net(Some(true), false) });
    d.chosen = vec![Tile::Connections, Tile::Bluetooth, Tile::Ssh];
    d.place(&t);
    assert_eq!(tap_tile(&mut d, Tile::Bluetooth), Some(DrawerEvent::Bluetooth(false)));
    d.set_net(
        &t,
        NetState { bluetooth: Some(true), bluetooth_pending: Some(false), ..net(Some(true), false) },
        Instant::now(),
    );
    assert_eq!(d.tile_view(Tile::Bluetooth).0, TileState::Pending);
    assert_eq!(d.net.connection(Connection::Bluetooth).confirmed, Some(true));
    assert_eq!(tap_tile(&mut d, Tile::Bluetooth), Some(DrawerEvent::Bluetooth(true)));
    assert_eq!(tap_tile(&mut d, Tile::Connections), None);
    assert!(d.connections_open);
    let (_, _, toggle) = d.connections.rows.iter().find(|(c, _, _)| *c == Connection::Bluetooth).unwrap();
    assert!(toggle.on, "pending Off retains last confirmed On");
    let at = toggle.hit_rect().center();
    assert_eq!(tap(&mut d, at), Some(DrawerEvent::Bluetooth(true)));
    let (_, _, toggle) = d.connections.rows.iter().find(|(c, _, _)| *c == Connection::Wifi).unwrap();
    assert!(toggle.enabled);
    let at = toggle.hit_rect().center();
    assert_eq!(tap(&mut d, at), Some(DrawerEvent::Wifi(false)));
}

#[test]
fn child_outside_up_and_escape_restore_exactly_one_level() {
    for screen in [Rect::new(0, 0, 360, 480), Rect::new(0, 0, 480, 360)] {
        let t = Theme::for_dpi(300);
        let mut d = TopDrawer::new(
            &t,
            screen,
            Orientation::Portrait,
            false,
            Some(LIGHT),
            LightRange::default(),
            net(Some(true), false),
            vec![Tile::Orientation, Tile::Connections, Tile::Refresh],
            None,
            Instant::now(),
        );
        let parent = d.rect();
        for child in [Tile::Orientation, Tile::Connections] {
            assert_eq!(tap_tile(&mut d, child), None);
            let outside = if screen.w > screen.h { Point::new(10, 50) } else { Point::new(50, screen.h - 1) };
            assert_eq!(tap(&mut d, outside), None, "outside restores parent and consumes tap");
            assert_eq!(d.rect(), parent);
            assert!(!d.rotation_open && !d.connections_open);
            tap_tile(&mut d, child);
            assert!(d.dismiss_child(), "Escape consumes the active child");
            assert!(!d.dismiss_child(), "parent dismissal is a separate action");
            tap_tile(&mut d, child);
            let from = d.rect().center();
            d.on_gesture(&Gesture::Down(from));
            assert_eq!(d.on_gesture(&Gesture::Swipe { dir: Direction::Up, from, to: Point::new(from.x, 0) }), None);
            assert_eq!(d.rect(), parent);
        }
        let outside = if screen.w > screen.h { Point::new(10, 50) } else { Point::new(50, screen.h - 1) };
        assert_eq!(tap(&mut d, outside), Some(DrawerEvent::Close));
    }
}

#[test]
fn orientation_child_has_four_complete_manual_targets_and_conditional_auto_owner() {
    for screen in [Rect::new(0, 0, 360, 480), Rect::new(0, 0, 480, 360)] {
        let t = Theme::for_dpi(300).with_reference(ReferenceViewport::new(screen));
        let mut d = TopDrawer::new(
            &t,
            screen,
            Orientation::Portrait,
            false,
            None,
            LightRange::default(),
            net(None, false),
            vec![Tile::Orientation, Tile::Refresh, Tile::Sleep],
            None,
            Instant::now(),
        );
        tap_tile(&mut d, Tile::Orientation);
        assert!(d.rotation.auto.is_none());
        assert_eq!(d.rect().h, if screen.w > screen.h { 261 } else { 176 });
        for (edge, to) in [
            (Edge::Right, Orientation::LandscapeFlipped),
            (Edge::Bottom, Orientation::PortraitFlipped),
            (Edge::Left, Orientation::Landscape),
        ] {
            let rect = d.rotation_arrow(edge).unwrap();
            assert!(rect.w >= 44 && rect.h >= 44);
            assert!(d.rect().contains_rect(&rect));
            assert_eq!(tap(&mut d, rect.center()), Some(DrawerEvent::Orientation(to)));
        }
        d = d.with_auto_rotate(&t, Some(AutoRotate::All));
        let targets = [Edge::Left, Edge::Bottom, Edge::Right].map(|e| d.rotation_arrow(e).unwrap());
        for pair in targets.windows(2) {
            if screen.w > screen.h {
                assert_eq!(pair[0].x, pair[1].x);
                assert!(pair[0].bottom() < pair[1].y);
            } else {
                assert_eq!(pair[0].y, pair[1].y);
                assert!(pair[0].right() < pair[1].x);
            }
        }
        assert_eq!(d.rect().h, if screen.w > screen.h { 343 } else { 265 });
        for mode in AutoRotate::ALL {
            let rect = d.auto_rotate_choice(mode).unwrap();
            assert_eq!(rect.h, 44);
            assert_eq!(tap(&mut d, rect.center()), Some(DrawerEvent::AutoRotate(mode)));
            assert_eq!(d.auto_rotate, Some(mode));
            assert!(d.rotation_open, "policy choice stays in the child");
        }
        d.set_auto_rotate(AutoRotate::All);
        assert_eq!(d.auto_rotate, Some(AutoRotate::All));
    }
}

#[test]
fn sliders_use_native_integer_ranges_and_preserve_warmth_at_zero_light() {
    let screen = Rect::new(0, 0, 480, 360);
    let t = Theme::for_dpi(300).with_reference(ReferenceViewport::new(screen));
    let mut d = TopDrawer::new(
        &t,
        screen,
        Orientation::Landscape,
        false,
        Some(LIGHT),
        LightRange { brightness: 10, warmth: 5 },
        net(None, false),
        vec![],
        None,
        Instant::now(),
    );
    let light = row_parts(&t, d.layout.sliders[0], true).slider;
    let left = Point::new(light.x, light.center().y);
    assert_eq!(
        d.on_gesture(&Gesture::Down(left)),
        Some(DrawerEvent::Light(Frontlight { brightness: 0, warmth: Some(5) }))
    );
    d.on_gesture(&Gesture::Tap(left));
    let right = Point::new(light.right() - 1, light.center().y);
    assert_eq!(
        d.on_gesture(&Gesture::Down(right)),
        Some(DrawerEvent::Light(Frontlight { brightness: 10, warmth: Some(5) }))
    );
    d.on_gesture(&Gesture::Tap(right));
    assert_eq!(d.warmth.as_ref().unwrap().value, 5.);
}

#[test]
fn vertical_slider_dismissal_restores_before_touch_even_without_move_event() {
    let (t, mut d) = drawer(net(Some(true), false));
    let t = t.with_reference(ReferenceViewport::new(d.screen));
    let light = row_parts(&t, d.layout.sliders[0], false).slider;
    let from = Point::new(light.right() - 1, light.center().y);
    let original = Frontlight { brightness: 12, warmth: Some(6) };
    assert_eq!(
        d.on_gesture(&Gesture::Down(from)),
        Some(DrawerEvent::Light(Frontlight { brightness: 24, warmth: Some(6) }))
    );
    assert_eq!(
        d.on_gesture(&Gesture::Swipe { dir: Direction::Up, from, to: Point::new(from.x, 0) }),
        Some(DrawerEvent::LightAndClose(original))
    );
    assert_eq!(d.light.as_ref().unwrap().value, 12.);
    d.on_gesture(&Gesture::Down(from));
    let to = Point::new(from.x, from.y - t.px(20.));
    assert_eq!(d.on_gesture(&Gesture::Move(to)), Some(DrawerEvent::Light(original)));
    assert_eq!(
        d.on_gesture(&Gesture::Swipe { dir: Direction::Up, from, to: Point::new(from.x, 0) }),
        Some(DrawerEvent::Close)
    );
}

#[test]
fn horizontal_slider_drag_retains_release_ownership_after_vertical_motion() {
    let (t, mut d) = drawer(net(Some(true), false));
    let t = t.with_reference(ReferenceViewport::new(d.screen));
    let light = row_parts(&t, d.layout.sliders[0], false).slider;
    let from = light.center();
    d.on_gesture(&Gesture::Down(from));
    let moved = Point::new(from.x + t.px(20.), from.y);
    d.on_gesture(&Gesture::Move(moved));
    let outcome = d.on_gesture(&Gesture::Swipe { dir: Direction::Up, from, to: Point::new(moved.x, 0) });
    assert!(
        matches!(outcome, Some(DrawerEvent::Light(_))),
        "horizontal ownership survives upward release: {outcome:?}"
    );
}

#[test]
fn dismissing_a_child_clears_pressed_targets_before_reopening() {
    let (_, mut d) = drawer(net(Some(true), false));
    tap_tile(&mut d, Tile::Orientation);
    let arrow = d.rotation_arrow(Edge::Bottom).unwrap();
    d.on_gesture(&Gesture::Down(arrow.center()));
    assert!(d.rotation.presses[1].is_down());
    let from = arrow.center();
    d.on_gesture(&Gesture::Swipe { dir: Direction::Up, from, to: Point::new(from.x, 0) });
    tap_tile(&mut d, Tile::Orientation);
    assert!(d.rotation.presses.iter().all(|p| !p.is_down()));
}

#[test]
fn all_twelve_relative_reading_directions_use_confirmed_orientation() {
    let (t, mut d) = drawer(net(Some(true), false));
    for current in Orientation::ALL {
        d.orientation = current;
        for edge in [Edge::Left, Edge::Bottom, Edge::Right] {
            d.open_rotation();
            let hit = d.rotation_arrow(edge).unwrap();
            assert_eq!(tap(&mut d, hit.center()), Some(DrawerEvent::Orientation(current.with_top(edge))));
        }
        d = d.with_auto_rotate(&t, None);
        assert_eq!(d.tile_view(Tile::Orientation).3, if current.is_landscape() { "Landscape" } else { "Portrait" });
        d = d.with_auto_rotate(&t, Some(AutoRotate::All));
        assert_eq!(d.tile_view(Tile::Orientation).3, "Auto");
    }
}

#[test]
fn compact_connectivity_status_never_ellipsizes_diagnostics_or_implies_pending_off() {
    let (t, mut d) = drawer(NetState {
        bluetooth: Some(true),
        bluetooth_pending: Some(false),
        wifi_failure: Some("File transfer cleanup failed. Retry cleanup there; restart Verso if blocked."),
        ..net(Some(true), false)
    });
    assert_eq!(d.tile_view(Tile::Wifi).3, "Failed");
    assert_eq!(d.tile_view(Tile::Bluetooth).0, TileState::Pending);
    assert_eq!(d.tile_view(Tile::Bluetooth).3, "Turning off…");
    assert!(d.net.bluetooth == Some(true));
    assert_eq!(tap_tile(&mut d, Tile::Bluetooth), Some(DrawerEvent::Bluetooth(true)));
    d.set_net(
        &t,
        NetState { wifi_recovery: Some(true), wifi_pending: Some(true), ..net(Some(false), false) },
        Instant::now(),
    );
    assert_eq!(
        tap_tile(&mut d, Tile::Wifi),
        Some(DrawerEvent::Wifi(false)),
        "Manual Off cancels a pending recovery even while actual radio is Off"
    );
}

#[test]
fn connections_file_transfer_and_policy_keep_context_and_guard_unsupported_intent() {
    let (t, mut d) = drawer(NetState { bluetooth: Some(false), ..net(Some(true), false) });
    d.open_connections();
    let transfer_center = d.connections.transfer.0.center();
    assert_eq!(tap(&mut d, transfer_center), Some(DrawerEvent::Transfer));
    d.set_wifi_policy(&t, true, true, false);
    let target = d.connections.policy.hit_rect().center();
    assert_eq!(tap(&mut d, target), Some(DrawerEvent::AutomaticWifi(false)));
    assert!(d.connections_open && d.policy.saved, "intent leaves panel and confirmed preference untouched");
    d.set_wifi_policy(&t, true, false, false);
    assert_eq!(tap(&mut d, target), None);
    assert!(d.policy.saved);
    d.set_wifi_policy(&t, true, true, true);
    assert_eq!(tap(&mut d, target), None, "conflicting pending preference writes are disabled");
}

#[test]
fn reopening_with_known_bluetooth_capability_preserves_unknown_row_and_widget() {
    let (t, mut d) = drawer(net(Some(true), false));
    assert!(!d.tile_kinds().contains(&Tile::Bluetooth), "unobserved capability is not invented");
    d = d.with_bluetooth_capability(&t, true);
    assert!(d.tile_kinds().contains(&Tile::Bluetooth));
    assert_eq!(d.tile_view(Tile::Bluetooth).0, TileState::Unknown);
    assert_eq!(d.tile_view(Tile::Bluetooth).3, "Unknown");
    d.open_connections();
    let row = d.connections.rows.iter().find(|(connection, _, _)| *connection == Connection::Bluetooth).unwrap();
    assert_eq!(d.net.connection(Connection::Bluetooth).confirmed, None);
    assert!(!row.2.enabled);
    let target = row.2.hit_rect().center();
    assert_eq!(tap(&mut d, target), None);
    assert_eq!(d.net.bluetooth, None, "capability is not a fabricated reading");
}
