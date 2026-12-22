//! The Progress sync and Server pages: the directions save and survive
//! Off, the password saves only as its MD5, switching servers keeps the
//! login, and Test connection and Sync now answer on their pages, Sync now
//! checking the book the reader has open.
use super::*;
use crate::platform::TextInput;
use crate::screens::Screen;
use crate::screens::settings::screen::SettingsPage;
use crate::screens::settings::screen::tests::{draw, env, settle, tap, with_cx};
use crate::store::Store;
use crate::sync::service::Reply;
use crate::sync::service::tests::setup_with;
use crate::sync::{Config, Direction, WifiRule};

fn page(store: &Store) -> (Theme, Rect, SettingsPage<ProgressSyncPage>) {
    let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
    let mut page = SettingsPage::new(&t, screen, store.clone(), ProgressSyncPage::new(env(store)));
    draw(&mut page, &t, screen);
    (t, screen, page)
}

fn choose<P: Page>(page: &mut SettingsPage<P>, t: &Theme, screen: Rect, id: RowId, index: usize) {
    // Selection behavior and persistence at the page owner; shared picker hit,
    // drawing and pagination have their own production-widget regression suite.
    with_cx(t, screen, &mut false, |cx| {
        page.page.on_row(id, RowEvent::Choose(index), cx);
    });
    draw(page, t, screen);
}

fn server_page(store: &Store) -> (Theme, Rect, SettingsPage<SyncServerPage>) {
    let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
    let mut page = SettingsPage::new(&t, screen, store.clone(), SyncServerPage::new(screen, env(store)));
    draw(&mut page, &t, screen);
    (t, screen, page)
}

fn options_page(store: &Store) -> (Theme, Rect, SettingsPage<SyncOptionsPage>) {
    let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
    let mut page = SettingsPage::new(&t, screen, store.clone(), SyncOptionsPage::new(store.clone()));
    draw(&mut page, &t, screen);
    (t, screen, page)
}

/// Whether row `id` is enabled on `page`.
fn enabled<P: Page>(page: &SettingsPage<P>, id: RowId) -> bool {
    let sections = page.page.sections();
    sections.iter().flat_map(|s| &s.rows).find(|r| r.id == id).expect(id).enabled
}

/// The note under row `id`.
fn note<P: Page>(page: &SettingsPage<P>, id: RowId) -> Option<String> {
    let sections = page.page.sections();
    sections.iter().flat_map(|s| &s.rows).find(|r| r.id == id).and_then(|r| r.note.clone())
}

/// Types `text` into the open panel and presses the keyboard's Done; the toast.
fn type_and_save(page: &mut SettingsPage<SyncServerPage>, t: &Theme, screen: Rect, text: &str) -> Option<String> {
    let mut redraw = false;
    with_cx(t, screen, &mut redraw, |cx| {
        assert!(page.on_text_input(&TextInput::Clear, cx));
        assert!(page.on_text_input(&TextInput::Insert(text.into()), cx));
        assert!(page.on_text_input(&TextInput::Submit, cx));
    })
}

fn save_profile(page: &mut SettingsPage<SyncServerPage>, t: &Theme, screen: Rect) -> Option<String> {
    with_cx(t, screen, &mut false, |cx| {
        page.page.on_row("save_profile", RowEvent::Tap, cx);
    });
    settle(page, t, screen).or_else(|| page.page.failure.as_ref().map(|failure| failure.message.clone()))
}
#[test]
fn profile_drafts_are_obscured_cancelable_and_saved_as_one_transaction() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("data"));
    let (t, screen, mut page) = server_page(&store);
    let password = page.control("password");
    tap(&mut page, &t, screen, password);
    assert_eq!(page.page.editing.as_ref().unwrap().1.field.value(), "");
    type_and_save(&mut page, &t, screen, "synthetic-password");
    assert!(store.settings().progress_sync.key.is_empty(), "field editing is only a draft");
    draw(&mut page, &t, screen);
    let address = page.control("address");
    tap(&mut page, &t, screen, address);
    assert_eq!(
        type_and_save(&mut page, &t, screen, "sync.example.lan").as_deref(),
        Some("Start the address with https:// or http://")
    );
    assert!(page.page.has_overlay());
    type_and_save(&mut page, &t, screen, " http://sync.example.lan:3000 ");
    assert!(store.settings().progress_sync.address.is_empty());
    assert_eq!(save_profile(&mut page, &t, screen).as_deref(), Some("Profile saved."));
    assert_eq!(store.settings().progress_sync.address, "http://sync.example.lan:3000");
    assert_eq!(store.settings().progress_sync.key, crate::sync::password_key("synthetic-password"));
    assert!(!std::fs::read_to_string(store.root().join("settings.json")).unwrap().contains("synthetic-password"));
    assert!(store.sync_started().is_none());
    draw(&mut page, &t, screen);
    assert!(page.row_ids().contains(&"http_warning"));
    let password = page.control("password");
    tap(&mut page, &t, screen, password);
    with_cx(&t, screen, &mut false, |cx| {
        page.on_text_input(&TextInput::Insert("discard".into()), cx);
    });
    assert_eq!(page.page.editing.as_ref().unwrap().1.field.state().value, "");
    page.page.on_sleep();
    assert!(!page.page.has_overlay());
}

/// Each direction saves on its own, and turning sync Off hides every other
/// row but keeps both directions for turning it On again (§2 of the plan).
#[test]
fn off_keeps_server_options_test_and_saved_directions() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("data"));
    let (t, screen, mut page) = page(&store);
    assert_eq!(
        page.row_ids(),
        ["sync", "server", "options", "test", "inspect_retained"],
        "Off retains configuration and Test"
    );
    let on = page.control("sync");
    tap(&mut page, &t, screen, on);
    draw(&mut page, &t, screen);
    assert_eq!(page.row_ids()[..3], ["sync", "check", "send"]);

    choose(&mut page, &t, screen, "check", 1);
    let sync = store.settings().progress_sync;
    assert_eq!((sync.check, sync.send), (Direction::Manual, Direction::Automatic));
    assert_eq!(PageId::ProgressSync.summary(&store), "BookOrbit · send only");
    draw(&mut page, &t, screen);
    choose(&mut page, &t, screen, "send", 1);
    assert_eq!(store.settings().progress_sync.send, Direction::Manual);
    assert_eq!(PageId::ProgressSync.summary(&store), "BookOrbit · Manual");
    draw(&mut page, &t, screen);
    choose(&mut page, &t, screen, "check", 0);
    assert_eq!(PageId::ProgressSync.summary(&store), "BookOrbit · check only");

    draw(&mut page, &t, screen);
    let off = page.control("sync");
    tap(&mut page, &t, screen, off);
    draw(&mut page, &t, screen);
    assert_eq!(page.row_ids(), ["sync", "server", "options", "test", "inspect_retained"]);
    assert_eq!(PageId::ProgressSync.summary(&store), "Off");
    tap(&mut page, &t, screen, on);
    let sync = store.settings().progress_sync;
    assert!(sync.on);
    assert_eq!((sync.check, sync.send), (Direction::Automatic, Direction::Manual), "kept through Off");
}

#[test]
fn changed_preset_without_new_password_preserves_the_committed_profile() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("data"));
    let login = Config {
        on: true,
        preset: Preset::BookOrbit,
        address: "https://books.example".into(),
        username: "reader".into(),
        key: "synthetic-key".into(),
        ..Config::default()
    };
    store.update_settings(|s| s.progress_sync = login.clone()).unwrap();
    let (t, screen, mut page) = server_page(&store);
    choose(&mut page, &t, screen, "preset", 1);
    assert_eq!(store.settings().progress_sync, login);
    assert!(save_profile(&mut page, &t, screen).unwrap().contains("new password"));
    assert_eq!(store.settings().progress_sync, login);
    draw(&mut page, &t, screen);
    assert!(!page.row_ids().contains(&"address"));
}

#[test]
fn test_connection_and_sync_now_answer_on_the_page() {
    let sync = setup_with(Some(Direction::Manual), Box::new(|_, _, _| Ok(None)));
    let store = Store::at(sync.data.clone()).with_sync(sync.service.clone());
    store
        .update_settings(|s| {
            s.progress_sync =
                // The service's login, so its result shows as this login's.
                Config {
                    on: true,
                    check: Direction::Manual,
                    send: Direction::Manual,
                    preset: Preset::Other,
                    username: "reader".into(),
                    key: "5f4d".into(),
                    ..Config::default()
                }
        })
        .unwrap();
    store.update_settings(|s| s.progress_sync.address = "https://sync.example".into()).unwrap();
    let request = sync.service.ask(Asker::Settings, Ask::Check);
    sync.service.wait_idle();
    assert_eq!(sync.service.answer(request), Some(Ok(())));
    assert_eq!(sync.fake.requests(), ["check"]);

    // The reader's open book is checked too.
    sync.service.set_open(sync.book.clone(), 3);
    let (t, screen, mut page) = page(&store);
    let sync_now = page.control("actions");
    tap(&mut page, &t, screen, sync_now);
    assert_eq!(
        settle(&mut page, &t, screen),
        None,
        "the confirmed visible status owns this result without a duplicate notice"
    );
    assert_eq!(sync.fake.requests(), ["check", "GET a.epub"]);
    assert!(matches!(&sync.service.take_pulls()[..], [Reply::Pulled { generation: 3, .. }]));
    assert_eq!(note(&page, "actions").as_deref(), Some("Synced just now."));
    // "just now" moves on with the clock: the page ticks within a minute and redraws.
    let due = page.deadline().expect("the page ticks while it shows when it synced");
    assert!(due <= Instant::now() + std::time::Duration::from_secs(60));
    // It stays put, so it comes due: one worked out afresh on every call
    // would stay ahead of the clock and never tick.
    std::thread::sleep(std::time::Duration::from_millis(2));
    assert_eq!(page.deadline(), Some(due), "the deadline is stored, not recomputed");
    let mut redraw = false;
    with_cx(&t, screen, &mut redraw, |cx| {
        page.on_tick(cx);
    });
    assert!(redraw);
    store.update_settings(|s| s.progress_sync.username = "other".into()).unwrap();
    let idle = "Sends positions not sent yet and checks the open book.";
    assert_eq!(note(&page, "actions").as_deref(), Some(idle), "another login's result isn't shown");
    assert_eq!(page.deadline(), None, "no time shown, no tick");
}

/// A 401's note shows while either direction is Automatic: that one waits
/// for a new login. With both Manual, nothing waits.
#[test]
fn the_stopped_note_shows_while_either_direction_is_automatic() {
    use Direction::{Automatic as A, Manual as M};
    let login = Config { address: "https://sync.example".into(), username: "reader".into(), ..Config::default() };
    let status = Status { stopped: Some(login.login()), ..Status::default() };
    for (check, send, stopped) in [(A, M, true), (M, A, true), (M, M, false)] {
        let sync = Config { on: true, check, send, ..login.clone() };
        let note = status_note(Some(&status), &sync, 0);
        assert_eq!(note.starts_with("Wrong username"), stopped, "{check:?} checking, {send:?} sending: {note}");
    }
    // Network errors stay concise rather than embedding raw transport text.
    let net_status = Status {
        last: Some((100, Err(crate::sync::SyncError::Network("dns error: very long transport detail".into())))),
        last_login: Some(login.login()),
        stopped: None,
    };
    let sync = Config { on: true, ..login };
    assert_eq!(status_note(Some(&net_status), &sync, 110), "Couldn't reach the server. Tried just now.");
}

/// Each option row saves its field, and the link's summary reflects changes.
#[test]
fn sync_options_save_each_field_and_summarize() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("data"));
    let (t, screen, mut page) = options_page(&store);
    assert!(page.row_ids().contains(&"sync_off"));
    assert_eq!(PageId::ProgressSyncOptions.summary(&store), "Default");
    assert!(note(&page, "check_on_wake").is_none());

    let open = page.control("check_on_open");
    tap(&mut page, &t, screen, open);
    assert!(!store.settings().progress_sync.check_on_open);
    assert_eq!(PageId::ProgressSyncOptions.summary(&store), "Wake only");

    draw(&mut page, &t, screen);
    let wake = page.control("check_on_wake");
    tap(&mut page, &t, screen, wake);
    assert!(!store.settings().progress_sync.check_on_wake);
    assert!(
        note(&page, "check_on_wake").as_deref().is_some_and(|n| n.contains("Manual")),
        "both checks off shows the Manual note"
    );

    draw(&mut page, &t, screen);
    choose(&mut page, &t, screen, "send_every", 3);
    assert_eq!(store.settings().progress_sync.send_every, 15);

    draw(&mut page, &t, screen);
    choose(&mut page, &t, screen, "wifi", 0);
    assert_eq!(store.settings().progress_sync.wifi, WifiRule::Never);
    assert_eq!(PageId::ProgressSyncOptions.summary(&store), "Checks off · every 15 min · Wi-Fi never");

    draw(&mut page, &t, screen);
    tap(&mut page, &t, screen, open);
    draw(&mut page, &t, screen);
    choose(&mut page, &t, screen, "send_every", 0);
    assert_eq!(PageId::ProgressSyncOptions.summary(&store), "Open only · no reading send · Wi-Fi never");
    for (send_every, wifi, want) in [
        (1, WifiRule::Battery10, "Open only · every 1 min · Wi-Fi 10%+"),
        (5, WifiRule::Battery30, "Open only · Wi-Fi 30%+"),
        (5, WifiRule::Always, "Open only · Wi-Fi always"),
    ] {
        store.update_settings(|s| (s.progress_sync.send_every, s.progress_sync.wifi) = (send_every, wifi)).unwrap();
        assert_eq!(PageId::ProgressSyncOptions.summary(&store), want);
    }
}

/// Disabled states follow the check/send directions and Automatic Wi-Fi, each
/// with a note explaining why; search still reaches the page and its rows.
#[test]
fn sync_options_disabled_states_and_search() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("data"));
    let (t, screen, mut page) = options_page(&store);
    for id in ["check_on_open", "check_on_wake", "send_every", "wifi"] {
        assert!(enabled(&page, id), "{id} enabled by default");
    }

    store
        .update_settings(|s| {
            s.progress_sync.check = Direction::Manual;
            s.progress_sync.send = Direction::Manual;
            s.wifi_auto = false;
        })
        .unwrap();
    draw(&mut page, &t, screen);
    for id in ["check_on_open", "check_on_wake", "send_every", "wifi"] {
        assert!(!enabled(&page, id), "{id} disabled");
    }
    assert!(note(&page, "check_on_wake").as_deref().is_some_and(|n| n.contains("Check the server")));
    assert!(note(&page, "send_every").as_deref().is_some_and(|n| n.contains("Send my position")));
    assert!(note(&page, "wifi").as_deref().is_some_and(|n| n.contains("Automatic Wi-Fi")));

    // Tapping disabled controls leaves settings untouched.
    let open = page.control("check_on_open");
    tap(&mut page, &t, screen, open);
    let wake = page.control("check_on_wake");
    tap(&mut page, &t, screen, wake);
    let send_off = page.control("send_every");
    tap(&mut page, &t, screen, send_off);
    let wifi_always = page.control("wifi");
    tap(&mut page, &t, screen, wifi_always);
    let sync = store.settings().progress_sync;
    assert!(sync.check_on_open && sync.check_on_wake && sync.send_every == 5 && sync.wifi == WifiRule::Battery20);

    // Search follows the actual visible service configuration; hidden Off children
    // are not reintroduced through a second registry.
    let idx = crate::screens::settings::search::index(&t, screen, &env(&store));
    let pages = |q: &str| {
        crate::screens::settings::search::find(&idx, q)
            .into_iter()
            .map(|i| (idx[i].page, idx[i].row))
            .collect::<Vec<_>>()
    };
    assert!(!pages("sync options").is_empty(), "saved configuration remains inspectable while Off");
    assert!(!pages("turn wifi on to sync").is_empty());
    assert!(!pages("send while reading").is_empty());
    store.update_settings(|s| s.progress_sync.on = true).unwrap();
    let idx = crate::screens::settings::search::index(&t, screen, &env(&store));
    let rows = |q: &str| {
        crate::screens::settings::search::find(&idx, q)
            .into_iter()
            .map(|i| (idx[i].page, idx[i].row))
            .collect::<Vec<_>>()
    };
    assert!(rows("sync options").contains(&(PageId::ProgressSync, Some("options"))));
    assert!(rows("turn wifi on to sync").contains(&(PageId::ProgressSyncOptions, Some("wifi"))));
    assert!(rows("send while reading").contains(&(PageId::ProgressSyncOptions, Some("send_every"))));
}

#[test]
fn production_sync_actions_are_available_without_creating_a_service() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::at(root.path().join("data"));
    store
        .update_settings(|settings| {
            settings.progress_sync = Config {
                on: true,
                address: "https://synthetic.invalid".into(),
                username: "synthetic-reader".into(),
                key: "synthetic-key".into(),
                ..Config::default()
            }
        })
        .unwrap();
    let original = store.settings().progress_sync;
    let (_, _, page) = page(&store);
    let (_, _, server) = server_page(&store);
    assert!(enabled(&page, "actions"));
    assert!(!server.row_ids().contains(&"test"));
    assert!(note(&page, "actions").as_deref().is_some_and(|text| text.contains("Sends positions")));
    assert!(server.row_ids().contains(&"username") && server.row_ids().contains(&"password"));
    assert!(store.sync_started().is_none(), "Settings presentation cannot create demand or worker");
    assert_eq!(store.settings().progress_sync, original);
}

#[test]
fn asynchronous_trust_completion_never_tests_a_fresh_or_changed_profile() {
    for changed in [false, true] {
        let sync = setup_with(Some(Direction::Manual), Box::new(|_, _, _| Ok(None)));
        let store = Store::at(sync.data.clone()).with_sync(sync.service.clone());
        store.update_settings(|s| s.progress_sync = sync.config.lock().unwrap().clone()).unwrap();
        let (t, screen, mut page) = page(&store);
        let revision = store.settings_saves();
        let (done, result) = std::sync::mpsc::channel();
        page.page.trusting = Some(result);
        done.send(Ok(revision)).unwrap();
        if changed {
            store.update_settings(|s| s.progress_sync.username = "another account".into()).unwrap();
        }
        with_cx(&t, screen, &mut false, |cx| page.on_background(cx));
        sync.service.wait_idle();
        assert!(sync.fake.requests().is_empty(), "Trust completion is not fresh Test authorization");
        assert!(page.page.testing.id.is_none());
    }
}

#[test]
fn sleeping_invalidates_the_exact_history_decision_before_another_account_is_reviewed() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("data"));
    let (t, screen, mut host) = page(&store);
    let (mut profile, auth, _) = store.sync_authorized_snapshot();
    profile.username = "reviewed-account-A".into();
    host.page.history = Some((profile, auth));
    draw(&mut host, &t, screen);
    assert!(
        host.page.history_view.as_ref().unwrap().capture()["message"].as_str().unwrap().contains("reviewed-account-A")
    );
    host.page.on_sleep();
    assert!(host.page.history.is_none() && host.page.history_view.is_none());
    let (mut next, auth, _) = store.sync_authorized_snapshot();
    next.username = "reviewed-account-B".into();
    host.page.history = Some((next, auth));
    draw(&mut host, &t, screen);
    let captured = host.page.history_view.as_ref().unwrap().capture();
    assert!(captured["message"].as_str().unwrap().contains("reviewed-account-B"));
    assert!(!captured["message"].as_str().unwrap().contains("reviewed-account-A"));
}

#[test]
fn inspect_positions_reports_verified_empty_or_unreadable_without_enabling_sync() {
    for broken in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let file = store.root().join("sync-state.json");
        if broken {
            std::fs::create_dir_all(store.root()).unwrap();
            std::fs::write(&file, b"{").unwrap();
        }
        let (t, screen, mut page) = page(&store);
        assert!(!enabled(&page, "test"));
        assert_eq!(note(&page, "inspect_retained").as_deref(), Some("On this device only."));
        let review = page.control("inspect_retained");
        tap(&mut page, &t, screen, review);
        assert!(!enabled(&page, "inspect_retained"));
        settle(&mut page, &t, screen);
        draw(&mut page, &t, screen);
        assert!(enabled(&page, "inspect_retained"));
        let expected = if broken {
            "Couldn’t verify saved positions. Try again."
        } else {
            "No queued positions on this device."
        };
        assert_eq!(note(&page, "inspect_retained").as_deref(), Some(expected));
        assert!(!store.settings().progress_sync.on);
        if broken {
            assert_eq!(std::fs::read(&file).unwrap(), b"{");
        }
    }
}

#[test]
fn basic_landscape_profile_action_stays_available_after_field_submission() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("data"));
    let (t, screen) = (Theme::for_dpi(167), Rect::new(0, 0, 800, 600));
    let mut page = SettingsPage::new(&t, screen, store.clone(), SyncServerPage::new(screen, env(&store)));
    draw(&mut page, &t, screen);
    let address = page.control("address");
    tap(&mut page, &t, screen, address);
    type_and_save(&mut page, &t, screen, "https://sync.example.lan");
    draw(&mut page, &t, screen);
    assert!(store.settings().progress_sync.address.is_empty());
    assert_eq!(note(&page, "save_profile").as_deref(), Some("Unsaved changes"));
    let first_save = page.control("save_profile");
    for (field, value) in [("username", "test-user"), ("password", "synthetic-password")] {
        let rect = page.control(field);
        tap(&mut page, &t, screen, rect);
        type_and_save(&mut page, &t, screen, value);
        draw(&mut page, &t, screen);
        assert!(store.settings().progress_sync.address.is_empty());
    }
    let save = page.control("save_profile");
    assert_eq!(save, first_save);
    let adapted = crate::screens::settings::shell::theme(&t, screen);
    assert!(save.h >= adapted.px(44.) && save.bottom() <= screen.bottom());
    assert!(page.fit_errors(&t, screen).is_empty());
    tap(&mut page, &t, screen, save);
    assert_eq!(settle(&mut page, &t, screen).as_deref(), Some("Profile saved. Test connection to verify."));
    assert_eq!(store.settings().progress_sync.address, "https://sync.example.lan");
    assert!(!store.settings().progress_sync.on);
    assert!(note(&page, "save_profile").is_none());
}

#[test]
fn reviewing_unowned_positions_does_not_count_them_as_another_account() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("data"));
    std::fs::create_dir_all(store.root()).unwrap();
    let file = store.root().join("sync-state.json");
    let saved = br#"{"pending":{"example":{"position":"p1","progress":500,"at":123}}}"#;
    std::fs::write(&file, saved).unwrap();
    let (t, screen, mut page) = page(&store);
    let review = page.control("inspect_retained");
    tap(&mut page, &t, screen, review);
    settle(&mut page, &t, screen);
    draw(&mut page, &t, screen);
    assert_eq!(note(&page, "inspect_retained").as_deref(), Some("Pending 0 · Other accounts 0 · Unknown owner 1"));
    assert!(page.row_ids().contains(&"legacy_recovery"));
    assert!(!page.row_ids().contains(&"queue_recovery"));
    assert_eq!(std::fs::read(file).unwrap(), saved);
}
