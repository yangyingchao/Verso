//! The drawer worker: Wi-Fi, SSH and Bluetooth switches, automatic Wi-Fi,
//! status rereads and the claimed hostname.

use super::*;

#[test]
fn incomplete_ssh_status_is_reread_for_a_while() {
    let ops = Arc::new(FakeNet::new(true, true));
    let worker = worker(&ops, Waker::new(|| {}));
    let mut state = net(Some(true), true);
    state.ssh.address = None;
    state.ssh.hostname = None;
    let (t, mut d) = drawer(state);
    let now = Instant::now();
    d.ssh_recheck = SshRecheck::new(now);
    let due = d.ssh_recheck.due(&d.net).expect("rechecking");
    assert!(due <= now + SSH_RECHECK);
    assert!(d.deadline().unwrap() <= due);
    assert!(d.on_tick(due, &worker), "the address arrived");
    assert_eq!(d.net().ssh.hostname.as_deref(), Some("verso-2"));
    assert!(d.ssh_recheck.due(&d.net).is_none(), "complete: no more re-reads");
    // Past the window it stops re-reading, until a switch finishes.
    d.net.ssh.address = None;
    d.ssh_recheck.read_at = d.ssh_recheck.until;
    assert!(d.ssh_recheck.due(&d.net).is_none());
    let mut finished = d.net.clone();
    finished.finished += 1;
    d.set_net(&t, finished, now);
    assert!(d.ssh_recheck.due(&d.net).is_some());
}

/// A waker that counts and lets the test wait for the next wake.
fn waker() -> (Waker, Arc<AtomicUsize>, mpsc::Receiver<()>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let count = Arc::new(AtomicUsize::new(0));
    let counted = count.clone();
    let waker = Waker::new(move || {
        counted.fetch_add(1, Ordering::SeqCst);
        let _ = tx.lock().unwrap().send(());
    });
    (waker, count, rx)
}

fn woken(rx: &mpsc::Receiver<()>) {
    rx.recv_timeout(Duration::from_secs(10)).expect("the worker wakes the UI");
}

/// Waits until the worker and the keeper are done.
fn settle(worker: &DrawerWorker) {
    let start = Instant::now();
    while worker.busy() {
        assert!(start.elapsed() < Duration::from_secs(10), "{:?}", worker.state());
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn until(worker: &DrawerWorker, done: impl Fn(&NetState) -> bool) {
    let start = Instant::now();
    while !done(&worker.state()) {
        assert!(start.elapsed() < Duration::from_secs(10), "{:?}", worker.state());
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn worker(ops: &Arc<FakeNet>, waker: Waker) -> DrawerWorker {
    DrawerWorker::new(ops.clone(), ops.keeper(), waker)
}

#[test]
fn worker_probes_then_turns_wifi_off_after_stopping_ssh() {
    let ops = Arc::new(FakeNet::new(true, true));
    let (waker, wakes, rx) = waker();
    let worker = worker(&ops, waker);
    let state = worker.state();
    assert_eq!((state.wifi, state.ssh.running), (None, true), "SSH is read at once, Wi-Fi in the background");
    worker.probe();
    // The fake can finish before this thread reads the state. Both an
    // outstanding probe and its completed reply establish that it was queued.
    let probing = worker.state();
    assert!(probing.probing || probing.finished > 0);
    woken(&rx);
    settle(&worker);
    let state = worker.state();
    assert_eq!((state.wifi, state.probing, state.finished), (Some(true), false, 1));
    assert!(wakes.load(Ordering::SeqCst) >= 1);
    let gate = ops.gated();
    assert!(worker.set_wifi(false));
    assert_eq!(worker.state().wifi_pending, Some(false));
    assert!(!worker.set_wifi(true), "one Wi-Fi switch at a time");
    worker.probe();
    assert!(!worker.state().probing, "no reading while switching");
    gate.send(()).unwrap();
    gate.send(()).unwrap();
    settle(&worker);
    assert_eq!(ops.calls(), ["ssh stop", "wifi false"]);
    let state = worker.state();
    assert_eq!((state.wifi, state.wifi_pending, state.ssh.running), (Some(false), None, false));
    assert!(worker.take_errors().is_empty());
}

#[test]
fn worker_leaves_wifi_on_when_ssh_wont_stop_and_reports_failures() {
    let ops = Arc::new(FakeNet::new(true, true));
    ops.fail_stop.store(true, Ordering::SeqCst);
    let (waker, _, _rx) = waker();
    let worker = worker(&ops, waker);
    worker.probe();
    settle(&worker);
    worker.set_wifi(false);
    settle(&worker);
    assert_eq!(ops.calls(), ["ssh stop"], "Wi-Fi is left alone");
    let state = worker.state();
    assert_eq!((state.wifi, state.ssh.running, state.wifi_pending), (Some(true), true, None));
    assert_eq!(worker.take_errors(), ["SSH didn't stop. Stop SSH, then retry Wi-Fi Off."]);
    assert!(worker.take_errors().is_empty(), "each failure is shown once");
    ops.fail_wifi.store(true, Ordering::SeqCst);
    ops.fail_stop.store(false, Ordering::SeqCst);
    *ops.ssh.lock().unwrap() = false;
    worker.set_wifi(false);
    settle(&worker);
    assert_eq!(worker.take_errors(), ["Wi-Fi Off not confirmed. Check radio state, then retry."]);
    assert_eq!(worker.state().wifi, Some(true));
}

#[test]
fn worker_runs_switches_in_order_and_keeps_them_pending_until_done() {
    let ops = Arc::new(FakeNet::new(true, false));
    let (waker, _, _rx) = waker();
    let worker = worker(&ops, waker);
    worker.probe();
    settle(&worker);
    let (gate, started) = ops.gated_with_start();
    assert!(worker.set_ssh(true, "verso-2".into()));
    assert!(!worker.set_ssh(false, "verso-2".into()), "one SSH switch at a time");
    assert_eq!(started.recv_timeout(Duration::from_secs(5)).unwrap(), "ssh start verso-2");
    assert!(worker.set_wifi(false));
    let state = worker.state();
    assert_eq!((state.ssh_pending, state.wifi_pending), (Some(true), Some(false)));
    // While the first switch waits, nothing has changed.
    assert!(ops.calls().is_empty());
    gate.send(()).unwrap();
    until(&worker, |s| s.ssh_pending.is_none());
    let state = worker.state();
    assert_eq!((state.ssh_pending, state.ssh.running), (None, true));
    assert_eq!(state.ssh.hostname.as_deref(), Some("verso-2"));
    assert_eq!(state.wifi_pending, Some(false), "Wi-Fi waits its turn");
    gate.send(()).unwrap();
    gate.send(()).unwrap();
    settle(&worker);
    assert_eq!(ops.calls(), ["ssh start verso-2", "ssh stop", "wifi false"]);
    let state = worker.state();
    assert_eq!((state.wifi, state.ssh.running, state.finished), (Some(false), false, 3));
}

#[test]
fn a_running_ssh_server_holds_wifi_in_automatic_mode() {
    let ops = Arc::new(FakeNet::new(false, false));
    let keeper = Arc::new(wifi::Keeper::new(ops.clone(), true));
    let (waker, _, _rx) = waker();
    let worker = DrawerWorker::new(ops.clone(), keeper.clone(), waker);
    // The first reading first: before it, the hold's switch isn't pending yet.
    worker.probe();
    settle(&worker);
    worker.set_ssh(true, "verso".into());
    settle(&worker);
    assert!(keeper.held());
    assert_eq!(worker.state().wifi, Some(true));
    // A sleep turns Wi-Fi off; a server found running holds it again.
    keeper.sleep();
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    assert!(!keeper.held());
    keeper.resume();
    worker.probe();
    settle(&worker);
    assert!(keeper.held());
    worker.set_ssh(false, "verso".into());
    settle(&worker);
    assert!(!keeper.held(), "stopping it lets go");
    assert_eq!(ops.calls(), ["wifi true", "ssh start verso", "wifi false", "wifi true", "ssh stop"]);
}

#[test]
fn shared_direct_wifi_preserves_automatic_and_new_ssh_demand_joins_before_start() {
    let ops = Arc::new(FakeNet::new(false, false));
    let keeper = Arc::new(wifi::Keeper::new(ops.clone(), true));
    let worker = DrawerWorker::new(ops.clone(), keeper.clone(), Waker::new(|| {}));
    worker.probe();
    settle(&worker);
    assert!(worker.set_connection(Connection::Wifi, true, String::new()));
    settle(&worker);
    assert_eq!(worker.state().wifi, Some(true));
    assert!(keeper.auto());
    let (t, mut d) = drawer(worker.state());
    assert_eq!(tap_tile(&mut d, Tile::Wifi), Some(DrawerEvent::Wifi(false)));
    assert!(worker.set_connection(Connection::Wifi, false, String::new()));
    settle(&worker);
    d.set_net(&t, worker.state(), Instant::now());
    assert_eq!(d.tile_view(Tile::Wifi).0, TileState::Off);
    assert!(worker.set_connection(Connection::Ssh, true, "reader".into()));
    settle(&worker);
    assert!(worker.state().ssh.running);
    assert_eq!(worker.state().wifi_joined, Some(true));
    assert_eq!(ops.calls(), ["wifi true", "ssh stop", "wifi false", "wifi true", "ssh start reader"]);
    assert!(worker.set_connection(Connection::Ssh, false, "reader".into()));
    settle(&worker);
    assert!(!keeper.held());
}

#[test]
fn bluetooth_safe_adapter_keeps_confirmed_on_until_reversal_readback() {
    let ops = Arc::new(FakeNet::new(true, false));
    *ops.bluetooth.lock().unwrap() = Some(true);
    let worker = worker(&ops, Waker::new(|| {}));
    worker.probe();
    settle(&worker);
    let gate = ops.gated();
    assert!(worker.set_connection(Connection::Bluetooth, false, String::new()));
    let view = worker.state().connection(Connection::Bluetooth);
    assert_eq!((view.confirmed, view.pending, view.enabled), (Some(true), Some(false), true));
    assert!(worker.set_connection(Connection::Bluetooth, true, String::new()));
    assert!(!worker.set_connection(Connection::Bluetooth, true, String::new()));
    gate.send(()).unwrap();
    gate.send(()).unwrap();
    settle(&worker);
    assert_eq!(worker.state().bluetooth, Some(true));
    assert_eq!(ops.calls(), ["bluetooth false", "bluetooth true"]);
    *ops.bluetooth.lock().unwrap() = None;
    worker.probe();
    settle(&worker);
    assert_eq!(worker.state().connection(Connection::Bluetooth).confirmed, None, "missing read becomes Unknown");
}

#[test]
fn a_late_probe_cannot_overwrite_a_newer_bluetooth_switch() {
    struct SlowProbe {
        ops: Arc<FakeNet>,
        first: AtomicBool,
        started: mpsc::Sender<()>,
        release: Mutex<mpsc::Receiver<()>>,
    }
    impl NetOps for SlowProbe {
        fn bluetooth_enabled(&self) -> Option<bool> {
            let read = self.ops.bluetooth_enabled();
            if self.first.swap(false, Ordering::SeqCst) {
                self.started.send(()).unwrap();
                self.release.lock().unwrap().recv_timeout(Duration::from_secs(10)).unwrap();
            }
            read
        }
        fn set_bluetooth(&self, on: bool) -> anyhow::Result<()> {
            self.ops.set_bluetooth(on)
        }
        fn ssh_status(&self) -> ssh::Status {
            self.ops.ssh_status()
        }
        fn ssh_start(&self, hostname: &str) -> anyhow::Result<()> {
            self.ops.ssh_start(hostname)
        }
        fn ssh_stop(&self) -> anyhow::Result<()> {
            self.ops.ssh_stop()
        }
    }
    let ops = Arc::new(FakeNet::new(true, false));
    *ops.bluetooth.lock().unwrap() = Some(false);
    let (started, ready) = mpsc::channel();
    let (release, permits) = mpsc::channel();
    let slow =
        Arc::new(SlowProbe { ops: ops.clone(), first: AtomicBool::new(true), started, release: Mutex::new(permits) });
    let worker = DrawerWorker::new(slow, ops.keeper(), Waker::new(|| {}));
    worker.probe();
    ready.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(worker.set_bluetooth(true));
    until(&worker, |state| state.bluetooth_pending.is_none() && state.bluetooth == Some(true));
    release.send(()).unwrap();
    settle(&worker);
    assert_eq!(worker.state().bluetooth, Some(true), "stale pre-switch reading rejected");
}

#[test]
fn shutting_the_keeper_down_lets_a_switch_finish() {
    let ops = Arc::new(FakeNet::new(false, false));
    let keeper = ops.keeper();
    keeper.refresh();
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    let gate = ops.gated();
    keeper.turn_on();
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        gate.send(()).unwrap();
    });
    keeper.shutdown();
    release.join().unwrap();
    assert_eq!(ops.calls(), ["wifi true"]);
    assert!(*ops.wifi.lock().unwrap());
}

#[test]
fn bluetooth_switches_without_holding_up_wifi() {
    let ops = Arc::new(FakeNet::new(true, false));
    *ops.bluetooth.lock().unwrap() = Some(false);
    let (waker, _, _rx) = waker();
    let worker = worker(&ops, waker);
    worker.probe();
    settle(&worker);
    assert_eq!(worker.state().bluetooth, Some(false));
    let gate = ops.gated();
    assert!(worker.set_bluetooth(true));
    assert!(!worker.set_bluetooth(false), "one Bluetooth switch at a time");
    assert!(worker.busy());
    // The Bluetooth switch is still waiting, yet a reading gets through.
    worker.probe();
    until(&worker, |s| !s.probing);
    let state = worker.state();
    assert_eq!((state.probing, state.bluetooth_pending), (false, Some(true)));
    gate.send(()).unwrap();
    until(&worker, |s| s.bluetooth_pending.is_none());
    let state = worker.state();
    assert_eq!((state.bluetooth, state.bluetooth_pending), (Some(true), None));
    assert_eq!(ops.calls(), ["bluetooth true"]);

    // Turned back on while still turning off: sent after the "off" is done.
    assert!(worker.set_bluetooth(false));
    assert!(worker.set_bluetooth(true));
    assert!(!worker.set_bluetooth(false));
    gate.send(()).unwrap();
    gate.send(()).unwrap();
    until(&worker, |s| s.bluetooth_pending.is_none());
    let state = worker.state();
    assert_eq!((state.bluetooth, state.bluetooth_pending), (Some(true), None));
    assert_eq!(ops.calls(), ["bluetooth true", "bluetooth false", "bluetooth true"]);
}

#[test]
fn claimed_hostname_is_remembered() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path().to_path_buf());
    let before = store.settings().hostname;
    store.remember_hostname(status(true, false).hostname.as_deref());
    assert_eq!(store.settings().hostname, before, "no name yet: nothing saved");
    store.remember_hostname(status(true, true).hostname.as_deref());
    assert_eq!(store.settings().hostname, "verso-2");
    Ok(())
}

/// The actual production dependency transaction, with deterministic request-drain
/// timeout and injected owners. No timer is used to confirm a service or radio.
#[test]
fn dependency_shutdown_matrix_preserves_partial_stops_and_actual_state() {
    for (ssh_fails, transfer_fails, cancellation_fails, radio_fails) in [
        (false, false, false, false),
        (true, false, false, false),
        (false, true, false, false),
        (false, false, true, false),
        (false, false, false, true),
        (true, true, false, false),
    ] {
        let ops = Arc::new(FakeNet::new(true, true));
        ops.fail_stop.store(ssh_fails, Ordering::SeqCst);
        ops.fail_wifi.store(radio_fails, Ordering::SeqCst);
        let keeper = Arc::new(wifi::Keeper::new(ops.clone(), true));
        keeper.refresh();
        assert!(keeper.wait_idle(Duration::from_secs(5)));
        keeper.keep(ssh::SSH_HOLD, true);
        let transfer_running = Arc::new(AtomicBool::new(true));
        let stopped = transfer_running.clone();
        let recorded = ops.clone();
        let _registration = keeper.register_service(
            "Wi-Fi transfer",
            Arc::new(move || {
                recorded.calls.lock().unwrap().push("transfer stop".into());
                anyhow::ensure!(!transfer_fails, "simulated Transfer cleanup failure");
                stopped.store(false, Ordering::SeqCst);
                Ok(())
            }),
        );
        let lease = keeper.request("noninterruptible socket", keeper.generation(), true).unwrap();
        let old_epoch = keeper.generation();
        let id = keeper.begin_shutdown().unwrap();
        assert!(lease.cancelled());
        assert!(keeper.request("concurrent demand", keeper.generation(), true).is_none());
        assert!(!keeper.turn_on());
        let outstanding = cancellation_fails.then_some(lease);
        if let Some(ref lease) = outstanding {
            assert!(lease.cancelled());
        }
        let ssh = super::super::worker::shutdown_dependencies(&*ops, &keeper, id, Duration::ZERO);
        assert!(keeper.wait_idle(Duration::from_secs(5)));
        let failure = ssh_fails || transfer_fails || cancellation_fails || radio_fails;
        assert_eq!(keeper.confirmed_enabled(), Some(failure));
        assert_eq!(ssh.running, ssh_fails);
        assert_eq!(transfer_running.load(Ordering::SeqCst), transfer_fails);
        assert_eq!(&ops.calls()[..2], ["ssh stop", "transfer stop"]);
        assert_eq!(ops.calls().contains(&"wifi false".into()), !(ssh_fails || transfer_fails || cancellation_fails));
        assert_eq!(keeper.snapshot().failure.is_some(), failure);
        assert!(keeper.auto());
        assert!(keeper.request("old retry", old_epoch, true).is_none());
        let new = keeper.request("new foreground request", keeper.generation(), true).unwrap();
        assert!(!new.cancelled());
        drop(outstanding);
        drop(new);
    }
}

#[test]
fn shutdown_cannot_switch_radio_before_service_acknowledgement_or_accept_racing_demand() {
    let ops = Arc::new(FakeNet::new(true, false));
    let keeper = Arc::new(wifi::Keeper::new(ops.clone(), true));
    keeper.refresh();
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    let (started, waiting) = mpsc::channel();
    let (release, permits) = mpsc::channel();
    let permits = Mutex::new(permits);
    let _registration = keeper.register_service(
        "Wi-Fi transfer",
        Arc::new(move || {
            started.send(()).unwrap();
            permits.lock().unwrap().recv_timeout(Duration::from_secs(5)).unwrap();
            Ok(())
        }),
    );
    let worker = DrawerWorker::new(ops.clone(), keeper.clone(), Waker::new(|| {}));
    assert!(worker.set_wifi(false));
    waiting.recv_timeout(Duration::from_secs(5)).unwrap();
    let identity = worker.state().wifi_operation;
    assert_eq!(ops.calls(), ["ssh stop"], "radio waits for actual service acknowledgement");
    assert_eq!(worker.state().wifi, Some(true));
    assert_eq!(worker.state().wifi_pending, Some(false));
    assert!(!worker.set_wifi(false));
    assert!(!worker.set_wifi(true));
    assert!(keeper.request("new demand during shutdown", keeper.generation(), true).is_none());
    release.send(()).unwrap();
    settle(&worker);
    assert_eq!(worker.state().wifi, Some(false));
    assert_eq!(worker.state().wifi_operation, identity);
    let new = keeper.request("new demand after shutdown", keeper.generation(), true).unwrap();
    assert_eq!(new.wait_connected(Duration::from_secs(5)), Ok(()));
    assert_eq!(ops.calls(), ["ssh stop", "wifi false", "wifi true"]);
}

fn connectivity_receipt(name: &str, state: NetState) {
    use crate::ui::layout::ReferenceViewport;
    let Some(folder) = std::env::var_os("VERSO_CONNECTIVITY_FIXTURE_OUT") else { return };
    let folder = std::path::PathBuf::from(folder);
    std::fs::create_dir_all(&folder).unwrap();
    for (wide, dark) in [(false, false), (true, true)] {
        let screen = if wide { Rect::new(0, 0, 1440, 1080) } else { Rect::new(0, 0, 1080, 1440) };
        let t = Theme::for_dpi(300).with_reference(ReferenceViewport::new(screen));
        let mut drawer = TopDrawer::new(
            &t,
            screen,
            if wide { Orientation::Landscape } else { Orientation::Portrait },
            dark,
            Some(LIGHT),
            LightRange::default(),
            state.clone(),
            vec![Tile::Wifi, Tile::Bluetooth, Tile::Ssh],
            None,
            Instant::now(),
        );
        let mut canvas = Canvas::new(screen.w as u32, screen.h as u32);
        canvas.fill(PAPER);
        let (mut text, mut icons, mut hints) = (TextRenderer::new(), IconRenderer::default(), Vec::new());
        for (child, suffix) in [(true, "panel"), (false, "widgets")] {
            drawer.panel = if child { DrawerPanel::Connections } else { DrawerPanel::Controls };
            drawer.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
            let stem = format!("{name}-{suffix}-{}", if wide { "wide-dark" } else { "portrait" });
            if dark {
                canvas.invert_rect(screen);
            } // Match the native output polarity, not hardware acceptance.
            crate::gfx::save_gray_png(
                &folder.join(format!("{stem}.png")),
                screen.w as u32,
                screen.h as u32,
                canvas.gray_data(),
            )
            .unwrap();
            std::fs::write(
                folder.join(format!("{stem}.json")),
                serde_json::to_vec_pretty(&drawer.capture_state()).unwrap(),
            )
            .unwrap();
            canvas.fill(PAPER);
        }
    }
}

#[test]
fn source_owned_pending_unknown_failure_and_lost_prerequisites_share_every_projection() {
    let ops = Arc::new(FakeNet::new(true, true));
    *ops.bluetooth.lock().unwrap() = Some(true);
    let keeper = Arc::new(wifi::Keeper::new(ops.clone(), true));
    let worker = DrawerWorker::new(ops.clone(), keeper.clone(), Waker::new(|| {}));
    worker.probe();
    settle(&worker);
    *ops.unavailable.lock().unwrap() = Some("SSH binary unavailable");
    worker.probe();
    settle(&worker);
    assert!(worker.state().ssh.running);
    assert_eq!(
        worker.state().connection_action(Connection::Ssh),
        Some(DrawerEvent::Ssh(false)),
        "lost startup prerequisites do not prevent stop"
    );
    assert!(worker.set_connection(Connection::Ssh, false, String::new()));
    settle(&worker);
    assert!(!worker.state().connection(Connection::Ssh).enabled);
    ops.fail_read.store(true, Ordering::SeqCst);
    worker.probe();
    settle(&worker);
    assert_eq!(worker.state().wifi, None);
    assert!(!worker.state().connection(Connection::Wifi).enabled);
    connectivity_receipt("unknown-unavailable", worker.state());
    ops.fail_read.store(false, Ordering::SeqCst);
    worker.probe();
    settle(&worker);
    assert_eq!(worker.state().wifi, Some(true));
    let (started, ready) = mpsc::channel();
    let (release, permits) = mpsc::channel();
    let permits = Mutex::new(permits);
    let registration = keeper.register_service(
        "Wi-Fi transfer",
        Arc::new(move || {
            started.send(()).unwrap();
            permits.lock().unwrap().recv_timeout(Duration::from_secs(5)).unwrap();
            Ok(())
        }),
    );
    assert!(worker.set_wifi(false));
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    let pending = worker.state();
    assert_eq!((pending.wifi, pending.wifi_pending), (Some(true), Some(false)));
    assert!(!pending.connection(Connection::Wifi).enabled);
    connectivity_receipt("pending-off", pending);
    ops.fail_wifi.store(true, Ordering::SeqCst);
    release.send(()).unwrap();
    settle(&worker);
    drop(registration);
    let failure = worker.state();
    assert_eq!((failure.wifi, failure.wifi_pending), (Some(true), None));
    assert_eq!(failure.connection(Connection::Wifi).detail, "Wi-Fi Off not confirmed. Check radio state, then retry.");
    connectivity_receipt("failure", failure);
    assert!(!worker.state().ssh.running, "stopped services never restart after radio failure");
    let gate = ops.gated();
    assert!(worker.set_connection(Connection::Bluetooth, false, String::new()));
    assert_eq!(worker.state().bluetooth, Some(true));
    assert!(worker.state().connection(Connection::Bluetooth).enabled);
    connectivity_receipt("bluetooth-reversible", worker.state());
    assert!(worker.set_connection(Connection::Bluetooth, true, String::new()));
    gate.send(()).unwrap();
    gate.send(()).unwrap();
    settle(&worker);
    assert_eq!(worker.state().bluetooth, Some(true));
}

#[test]
fn aborted_ssh_intent_cannot_reactivate_wifi_after_sleep_wake() {
    let ops = Arc::new(FakeNet::new(true, true));
    ops.fail_stop.store(true, Ordering::SeqCst);
    let keeper = Arc::new(wifi::Keeper::new(ops.clone(), true));
    let worker = DrawerWorker::new(ops.clone(), keeper.clone(), Waker::new(|| {}));
    worker.probe();
    settle(&worker);
    assert!(worker.set_wifi(false));
    settle(&worker);
    assert!(worker.state().ssh.running);
    keeper.sleep();
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    keeper.resume();
    worker.probe();
    settle(&worker);
    assert_eq!(worker.state().wifi, Some(false));
    assert!(worker.state().ssh.running);
    assert!(!ops.calls().contains(&"wifi true".into()), "old surviving SSH intent has no activation authority");
    let fresh = keeper.request("new foreground request", keeper.generation(), true).unwrap();
    assert_eq!(fresh.wait_connected(Duration::from_secs(5)), Ok(()));
}

#[test]
fn airplane_off_and_independent_bluetooth_work_have_atomic_conflict_guards() {
    let ops = Arc::new(FakeNet::new(true, false));
    *ops.bluetooth.lock().unwrap() = Some(true);
    let keeper = ops.keeper();
    let worker = DrawerWorker::new(ops.clone(), keeper.clone(), Waker::new(|| {}));
    worker.probe();
    settle(&worker);
    let gate = ops.gated();
    assert!(worker.set_bluetooth(false));
    assert!(!worker.set_wifi(false));
    assert!(keeper.begin_shutdown().is_none());
    assert!(worker.set_bluetooth(true), "supported reversal stays with the same BT owner");
    gate.send(()).unwrap();
    gate.send(()).unwrap();
    settle(&worker);
    let (started, ready) = mpsc::channel();
    let (release, permits) = mpsc::channel();
    let permits = Mutex::new(permits);
    let _registration = keeper.register_service(
        "test dependency",
        Arc::new(move || {
            started.send(()).unwrap();
            permits.lock().unwrap().recv_timeout(Duration::from_secs(5)).unwrap();
            Ok(())
        }),
    );
    assert!(worker.set_wifi(false));
    gate.send(()).unwrap(); // Idempotent SSH discovery cleanup precedes dependencies.
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(!worker.set_bluetooth(false), "a newer BT intent is not accepted into an unsafe airplane operation");
    release.send(()).unwrap();
    gate.send(()).unwrap();
    settle(&worker);
    assert_eq!(worker.state().wifi, Some(false));
    assert_eq!(worker.state().bluetooth, Some(true));
}

#[test]
fn airplane_restore_pending_and_completion_reprobe_the_same_bluetooth_owner() {
    struct RestoringRadio {
        ops: Arc<FakeNet>,
        started: mpsc::Sender<()>,
        permit: Mutex<mpsc::Receiver<()>>,
        missing: bool,
    }
    impl wifi::Radio for RestoringRadio {
        fn link(&self) -> anyhow::Result<wifi::Link> {
            self.ops.link()
        }
        fn bluetooth_staying_on(&self) -> bool {
            *self.ops.bluetooth.lock().unwrap() == Some(true)
        }
        fn set_wifi(&self, on: bool) -> anyhow::Result<()> {
            self.ops.set_wifi(on)?;
            if !on {
                *self.ops.bluetooth.lock().unwrap() = Some(false);
            }
            Ok(())
        }
        fn restore_bluetooth(&self, asked: &dyn Fn()) {
            asked();
            self.started.send(()).unwrap();
            self.permit.lock().unwrap().recv_timeout(Duration::from_secs(5)).unwrap();
            *self.ops.bluetooth.lock().unwrap() = if self.missing { None } else { Some(true) };
        }
    }
    for missing in [false, true] {
        let ops = Arc::new(FakeNet::new(true, false));
        *ops.bluetooth.lock().unwrap() = Some(true);
        let (started, ready) = mpsc::channel();
        let (release, permits) = mpsc::channel();
        let radio = Arc::new(RestoringRadio { ops: ops.clone(), started, permit: Mutex::new(permits), missing });
        let keeper = Arc::new(wifi::Keeper::new(radio, true));
        let worker = DrawerWorker::new(ops.clone(), keeper.clone(), Waker::new(|| {}));
        worker.probe();
        settle(&worker);
        assert!(worker.set_wifi(false));
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        let state = worker.state();
        assert_eq!(state.bluetooth, Some(true), "pending restore retains last confirmed radio");
        assert!(state.bluetooth_restoring);
        assert_eq!(state.connection(Connection::Bluetooth).pending, Some(true));
        assert!(!worker.set_bluetooth(false), "conflicting intent is rejected, never overwritten by restore");
        release.send(()).unwrap();
        until(&worker, |state| {
            !state.bluetooth_restoring && !state.probing && state.bluetooth == if missing { None } else { Some(true) }
        });
        assert_eq!(worker.state().connection(Connection::Bluetooth).confirmed, if missing { None } else { Some(true) });
        if missing {
            assert!(worker.take_errors().contains(&"Bluetooth restoration not confirmed"));
        }
    }
}

#[test]
fn unexpected_recovery_keeps_service_ownership_then_cleans_up_once_on_second_loss() {
    let ops = Arc::new(FakeNet::new(true, true));
    let keeper = Arc::new(wifi::Keeper::new(ops.clone(), true));
    keeper.refresh();
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    keeper.keep(ssh::SSH_HOLD, true);
    let transfer_running = Arc::new(AtomicBool::new(true));
    let stopped = transfer_running.clone();
    let calls = ops.clone();
    let _registration = keeper.register_service(
        "Wi-Fi transfer",
        Arc::new(move || {
            calls.calls.lock().unwrap().push("transfer stop".into());
            stopped.store(false, Ordering::SeqCst);
            Ok(())
        }),
    );
    let request = keeper.transfer_request(keeper.generation()).unwrap();
    let worker = DrawerWorker::new(ops.clone(), keeper.clone(), Waker::new(|| {}));
    let wait_for = |predicate: &dyn Fn() -> bool| {
        let until = Instant::now() + Duration::from_secs(5);
        while !predicate() {
            assert!(Instant::now() < until, "owner transition");
            std::thread::yield_now();
        }
    };
    *ops.wifi.lock().unwrap() = false;
    keeper.refresh();
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    worker.poll_recovery();
    wait_for(&|| !worker.busy());
    assert!(ops.ssh_status().running && transfer_running.load(Ordering::SeqCst));
    assert!(!request.cancelled());
    assert_eq!(ops.calls().iter().filter(|s| *s == "wifi true").count(), 1);
    assert!(
        !ops.calls().iter().any(|s| s.ends_with(" stop")),
        "recovery never restarts or stops valid owners on success"
    );
    *ops.wifi.lock().unwrap() = false;
    keeper.refresh();
    wait_for(&|| request.cancelled());
    drop(request); // real socket owner acknowledgement; not a fabricated cancellation
    worker.poll_recovery();
    wait_for(&|| !ops.ssh_status().running && !transfer_running.load(Ordering::SeqCst));
    wait_for(&|| keeper.status().pending.is_none());
    assert_eq!(ops.calls().iter().filter(|s| *s == "wifi true").count(), 1);
    assert!(!ops.calls().iter().any(|s| s == "wifi false"), "recovery cleanup is not another radio cycle");
    assert!(ops.calls().windows(2).any(|s| s == ["ssh stop", "transfer stop"]));
}

#[test]
fn shared_automatic_preference_transaction_preserves_saved_state_on_failure_and_retry() {
    let dir = tempfile::tempdir().unwrap();
    let ops = Arc::new(FakeNet::new(true, false));
    let keeper = Arc::new(wifi::Keeper::new(ops.clone(), true));
    let store = Store::at(dir.path().join("data")).with_wifi(keeper.clone());
    store.save_settings(&store.settings()).unwrap();
    let worker = DrawerWorker::new(ops, keeper.clone(), Waker::new(|| {}));
    let path = store.root().join("settings.json");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap(); // deterministic durable-write failure
    assert!(worker.set_automatic(&store, false).is_err());
    assert!(store.settings().wifi_auto && keeper.auto());
    assert!(!worker.automatic_saving());
    std::fs::remove_dir(&path).unwrap();
    worker.set_automatic(&store, false).unwrap();
    assert!(!store.settings().wifi_auto && !keeper.auto());
    worker.set_automatic(&store, true).unwrap();
    assert!(store.settings().wifi_auto && keeper.auto());
    assert_eq!(keeper.snapshot().active_requests, 0);
}

#[test]
fn source_owned_recovery_pending_retains_services_and_actual_off_reading() {
    let ops = Arc::new(FakeNet::new(true, true));
    *ops.bluetooth.lock().unwrap() = Some(true);
    let keeper = Arc::new(wifi::Keeper::new(ops.clone(), true));
    let worker = DrawerWorker::new(ops.clone(), keeper.clone(), Waker::new(|| {}));
    worker.probe();
    settle(&worker);
    keeper.keep(ssh::SSH_HOLD, true);
    let (permit, started) = ops.gated_with_start();
    *ops.wifi.lock().unwrap() = false;
    keeper.refresh();
    assert_eq!(started.recv_timeout(Duration::from_secs(5)).unwrap(), "wifi true");
    let pending = worker.state();
    assert_eq!((pending.wifi, pending.wifi_recovery, pending.wifi_pending), (Some(false), Some(true), Some(true)));
    assert!(pending.ssh.running);
    assert_eq!(pending.connection_action(Connection::Wifi), Some(DrawerEvent::Wifi(false)));
    connectivity_receipt("recovering", pending);
    permit.send(()).unwrap();
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    worker.poll_recovery();
    settle(&worker);
    assert!(worker.state().ssh.running);
    assert!(!ops.calls().iter().any(|call| call == "ssh stop"));
}

/// A previous stop can remove the listener before discovery acknowledges stop.
#[test]
fn known_off_listener_does_not_bypass_failed_discovery_cleanup_on_radio_retry() {
    let ops = Arc::new(FakeNet::new(true, false));
    let keeper = Arc::new(wifi::Keeper::new(ops.clone(), false));
    keeper.refresh();
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    ops.fail_stop.store(true, Ordering::SeqCst);
    let first = keeper.begin_shutdown().unwrap();
    let status = super::super::worker::shutdown_dependencies(&*ops, &keeper, first, Duration::ZERO);
    assert!(!status.running && status.known);
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    assert_eq!(keeper.confirmed_enabled(), Some(true));
    assert_eq!(ops.calls(), ["ssh stop"]);
    ops.fail_stop.store(false, Ordering::SeqCst);
    let second = keeper.begin_shutdown().unwrap();
    super::super::worker::shutdown_dependencies(&*ops, &keeper, second, Duration::ZERO);
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    assert_eq!(keeper.confirmed_enabled(), Some(false));
    assert_eq!(ops.calls(), ["ssh stop", "ssh stop", "wifi false"]);
}
