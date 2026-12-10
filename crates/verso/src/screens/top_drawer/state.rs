//! The open drawer's state: building and placing it, and what changes it
//! apart from touches (settings, the frontlight, the network and the clock).

use super::*;

impl TopDrawer {
    pub fn rotation_is_open(&self) -> bool {
        self.panel == DrawerPanel::Orientation
    }
    pub fn open_rotation(&mut self) {
        self.reset_child();
        self.panel = DrawerPanel::Orientation;
    }
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        t: &Theme,
        screen: Rect,
        orientation: Orientation,
        dark: bool,
        light: Option<Frontlight>,
        range: LightRange,
        net: NetState,
        tiles: Vec<Tile>,
        book: Option<TopDrawerBook>,
        now: Instant,
    ) -> Self {
        let mut drawer = Self {
            connections_measured_font: None,
            policy: WifiPolicy { saved: net.wifi_auto, available: true, saving: false },
            range,
            chosen: tiles,
            screen,
            orientation,
            dark,
            _book: book,
            back: None,
            settings: IconButton::control(Icon::Settings),
            quick_controls: true,
            legacy_projection: false,
            bluetooth_seen: net.bluetooth.is_some(),
            layout: DrawerLayout::new(screen, 0, 7),
            light: None,
            warmth: None,
            light_icon: Rect::default(),
            tiles: Vec::new(),
            rotation: RotationPanel::new(screen, None),
            connections: ConnectionsPanel {
                panel: screen,
                rows: Vec::new(),
                transfer: (Rect::default(), Press::default()),
                policy_heading: Rect::default(),
                policy_row: Rect::default(),
                policy: Toggle::control(false),
                handle: Rect::default(),
                content_bottom: 0,
                ssh_endpoint: None,
            },
            panel: DrawerPanel::Controls,
            auto_rotate: None,
            page_animation: None,
            swap_page_buttons: None,
            sync: false,
            sync_busy: false,
            net,
            clock: None,
            clock_due: now,
            outside: false,
            press_net: None,
            ssh_recheck: SshRecheck::new(now),
        };
        drawer.read_clock(now);
        if let Some(light) = light {
            drawer.make_sliders(light);
        }
        drawer.place(t);
        drawer
    }

    /// Retain successfully observed session capability when a new current
    /// reading is missing. Capability never changes the confirmed radio value.
    pub fn with_bluetooth_capability(mut self, t: &Theme, known: bool) -> Self {
        self.bluetooth_seen |= known;
        self.place(t);
        self
    }

    /// On devices with a motion sensor: auto-rotate's mode.
    pub fn with_auto_rotate(mut self, t: &Theme, auto_rotate: Option<AutoRotate>) -> Self {
        self.auto_rotate = auto_rotate;
        self.place(t);
        self
    }

    /// Where the display can: whether the page turn animation is on.
    pub fn with_page_animation(mut self, t: &Theme, page_animation: Option<bool>) -> Self {
        self.page_animation = page_animation;
        self.place(t);
        self
    }

    pub fn set_sync_busy(&mut self, busy: bool) -> bool {
        let changed = self.sync_busy != busy;
        self.sync_busy = busy;
        changed
    }

    /// Puts the tile back after a failed save.
    pub fn set_page_animation(&mut self, on: bool) {
        if self.page_animation.is_some() {
            self.page_animation = Some(on);
        }
    }

    /// With page buttons: whether they are swapped.
    pub fn with_swap_page_buttons(mut self, t: &Theme, swapped: Option<bool>) -> Self {
        self.swap_page_buttons = swapped;
        self.place(t);
        self
    }

    /// Shows the Sync tile: progress sync isn't Off.
    pub fn with_sync(mut self, t: &Theme, sync: bool) -> Self {
        self.sync = sync;
        self.place(t);
        self
    }

    /// Puts the tile back after a failed save.
    pub fn set_swap_page_buttons(&mut self, on: bool) {
        if self.swap_page_buttons.is_some() {
            self.swap_page_buttons = Some(on);
        }
    }

    /// Puts the choice back after a failed save.
    pub fn set_auto_rotate(&mut self, mode: AutoRotate) {
        if self.auto_rotate.is_some() {
            self.auto_rotate = Some(mode);
        }
    }

    /// The Auto-rotate mode's segment, while the panel is open.
    #[cfg(test)]
    pub fn auto_rotate_choice(&self, mode: AutoRotate) -> Option<Rect> {
        let i = ROTATION_POLICIES.iter().position(|&m| m == mode)?;
        let (_, cells, _) = self.rotation.auto.as_ref().filter(|_| self.rotation_is_open())?;
        Some(cells[i])
    }

    pub fn set_wifi_policy(&mut self, t: &Theme, saved: bool, available: bool, saving: bool) -> bool {
        let policy = WifiPolicy { saved, available, saving };
        if policy == self.policy {
            return false;
        }
        self.policy = policy;
        let t = t.with_reference(ReferenceViewport::new(self.screen));
        self.place_connections(&t);
        true
    }

    pub fn open_connections(&mut self) {
        self.reset_child();
        self.panel = DrawerPanel::Connections;
        // A second touch can arrive in the same batch, before draw measures
        // with the actual interface font. Keep immediate targets available.
        if self.connections_measured_font.is_none() {
            self.place_connections(&Theme::for_dpi(300).with_reference(ReferenceViewport::new(self.screen)));
        }
    }

    pub(super) fn transfer_available(&self) -> bool {
        self.net.wifi_pending.is_none() && self.net.ssh_pending.is_none()
    }

    pub(super) fn clock_rect(&self, t: &Theme) -> Rect {
        let s = self.layout.status;
        Rect::new(s.center().x - t.px(18.), s.y, t.px(36.), s.h)
    }

    pub(super) fn battery_rect(t: &Theme, clock: Rect) -> Rect {
        let size = t.px(24.);
        Rect::new(clock.right() + t.px(4.), clock.center().y - size / 2, size, size)
    }

    /// The visible panel.
    pub fn rect(&self) -> Rect {
        match self.panel {
            DrawerPanel::Controls => self.layout.panel,
            DrawerPanel::Orientation => self.rotation.panel,
            DrawerPanel::Connections => self.connections.panel,
        }
    }

    #[cfg(feature = "desktop")]
    pub fn capture_state(&self) -> serde_json::Value {
        let rect = |r: Rect| [r.x, r.y, r.w, r.h];
        let t = Theme::for_dpi(300).with_reference(ReferenceViewport::new(self.screen));
        let clock = self.clock_rect(&t);
        let child = match self.panel {
            DrawerPanel::Controls => "none",
            DrawerPanel::Orientation => "orientation",
            DrawerPanel::Connections => "connections",
        };
        // Desktop snapshots retain the historical empty fourth slot.
        let [left, bottom, right] = self.rotation.choices.map(rect);
        serde_json::json!({"rect":rect(self.rect()),"parent":rect(self.layout.panel),
            "child":child,
            "wifi_radio":self.net.wifi,"wifi_joined":self.net.wifi_joined,"wifi_auto":self.net.wifi_auto,"wifi_operation":self.net.wifi_operation,
            "quick_controls":self.quick_controls,"home":self.back.as_ref().map(|b|rect(b.rect())),"settings":rect(self.settings.rect()),
            "clock":{"rect":rect(clock),"value":self.clock},"battery_rect":rect(Self::battery_rect(&t,clock)),
            "handle":rect(self.layout.handle),"sliders":self.layout.sliders.iter().map(|r|rect(*r)).collect::<Vec<_>>(),
            "light":self.light.as_ref().map(|s|s.value),"warmth":self.warmth.as_ref().map(|s|s.value),
            "tiles":self.tile_kinds().iter().zip(&self.layout.tiles).map(|(tile,r)|{
                let (state,_,label,detail)=self.tile_view(*tile);
                serde_json::json!({"id":tile,"rect":rect(*r),"state":format!("{state:?}"),"label":label,"detail":detail})
            }).collect::<Vec<_>>(),
            "file_transfer":{"row":rect(self.connections.transfer.0),"enabled":self.transfer_available()},
            "automatic_wifi":{"saved":self.policy.saved,"available":self.policy.available,"saving":self.policy.saving,"row":rect(self.connections.policy_row),"target":rect(self.connections.policy.hit_rect()),"enabled":self.connections.policy.enabled},
            "connections_handle":rect(self.connections.handle),"connections_content_bottom":self.connections.content_bottom,
            "orientation_arrows":[left, bottom, right, rect(Rect::default())],
            "connections":self.connections.rows.iter().map(|(c,r,t)|{
                let view=self.net.connection(*c);
                serde_json::json!({"service":c.name(),"row":rect(*r),"target":rect(t.hit_rect()),"confirmed":view.confirmed,"pending":view.pending,"enabled":view.enabled,"detail":view.detail,"display_detail":self.panel_detail(*c)})
            }).collect::<Vec<_>>()})
    }

    pub fn net(&self) -> &NetState {
        &self.net
    }

    /// Press feedback and panel changes can need a redraw without an event.
    pub(crate) fn visual_state(&self) -> (u64, DrawerPanel) {
        let mut bits = u64::from(self.back.as_ref().is_some_and(IconButton::is_pressed));
        bits |= u64::from(self.settings.is_pressed()) << 1;
        for (i, (_, press)) in self.tiles.iter().enumerate() {
            if press.is_down() {
                bits |= 1 << (i + 2);
            }
        }
        for (i, press) in self.rotation.presses.iter().enumerate() {
            if press.is_down() {
                bits |= 1 << (i + 20);
            }
        }
        if let Some((_, _, presses)) = &self.rotation.auto {
            for (i, press) in presses.iter().enumerate() {
                if press.is_down() {
                    bits |= 1 << (i + 24);
                }
            }
        }
        (bits, self.panel)
    }

    #[cfg(test)]
    pub fn rotation_arrow(&self, edge: Edge) -> Option<Rect> {
        let index = ROTATION_EDGES.iter().position(|&candidate| candidate == edge)?;
        self.rotation_is_open().then_some(self.rotation.choices[index])
    }

    #[cfg(test)]
    pub fn layout(&self) -> &DrawerLayout {
        &self.layout
    }

    #[cfg(test)]
    pub fn back_rect(&self) -> Option<Rect> {
        self.back.as_ref().map(IconButton::rect)
    }

    #[cfg(test)]
    pub fn settings_rect(&self) -> Option<Rect> {
        Some(self.settings.rect())
    }

    /// The saved tiles in their order, without those the device can't use
    /// (Bluetooth until a reading finds it), as `shown_tiles`.
    pub fn tile_kinds(&self) -> Vec<Tile> {
        let support = TileSupport {
            bluetooth: self.bluetooth_seen,
            page_animation: self.page_animation.is_some(),
            page_buttons: self.swap_page_buttons.is_some(),
            sync: self.sync,
        };
        if !self.quick_controls {
            return Vec::new();
        }
        let mut visible = shown_tiles(&self.chosen, support);
        // Incumbent fallback only for incompatible raw records: the historical
        // drawer showed seven configurable choices plus Settings. Keep its
        // visible prefix while preserving every saved entry; editor writes are
        // deferred until legacy reconciliation has an approved durable path.
        if self.legacy_projection {
            visible.truncate(7);
        }
        visible
    }

    /// One step per powerd step, like the Kindle's own sliders.
    fn make_sliders(&mut self, light: Frontlight) {
        let (b, w) = (self.range.brightness as f32, self.range.warmth as f32);
        self.light = Some(native_slider(b, light.brightness));
        self.warmth = light.warmth.map(|v| native_slider(w, v));
    }

    /// Visibility is independent from the preserved ordered configuration.
    pub fn with_quick_controls(mut self, t: &Theme, enabled: bool) -> Self {
        self.quick_controls = enabled;
        self.place(t);
        self
    }

    pub fn with_legacy_projection(mut self, t: &Theme, legacy: bool) -> Self {
        self.legacy_projection = legacy;
        self.place(t);
        self
    }

    pub(super) fn place(&mut self, t: &Theme) {
        let t = t.with_reference(ReferenceViewport::new(self.screen));
        let kinds = self.tile_kinds();
        let sliders = usize::from(self.light.is_some()) + usize::from(self.warmth.is_some());
        self.layout = DrawerLayout::new(self.screen, sliders, kinds.len());
        let s = self.layout.status;
        let mut home = IconButton::control(Icon::Home);
        home.size = Some(t.px(18.));
        home.place(Rect::new(s.x + t.px(3.), s.y, t.px(44.), t.px(44.)));
        self.back = Some(home);
        self.settings = IconButton::control(Icon::Settings);
        self.settings.size = Some(t.px(18.));
        self.settings.place(Rect::new(s.right() - t.px(47.), s.y, t.px(44.), t.px(44.)));
        self.tiles = kinds.into_iter().map(|k| (k, Press::default())).collect();
        self.rotation = RotationPanel::new(self.screen, self.auto_rotate);
        for (slider, row) in [&mut self.light, &mut self.warmth].into_iter().zip(&self.layout.sliders) {
            if let Some(s) = slider {
                s.place_pagination(row_parts(&t, *row).slider, &t);
            }
        }
        self.light_icon = match self.layout.sliders.first() {
            Some(row) if self.light.is_some() => row_parts(&t, *row).icon.at_least(t.target, t.target),
            _ => Rect::default(),
        };
        self.place_connections(&t);
    }

    fn place_connections(&mut self, t: &Theme) {
        self.connections_measured_font = None;
        // Capability projection and background probes can relayout the parent
        // many times. Don't load fonts or shape text for an invisible child.
        if self.panel == DrawerPanel::Connections {
            self.place_connections_measured(t, &mut crate::gfx::TextRenderer::new());
        }
    }

    pub(super) fn place_connections_measured(&mut self, t: &Theme, text: &mut crate::gfx::TextRenderer) {
        self.place_connections_endpoint(t, text, None);
        if (self.connections.content_bottom > self.connections.handle.y
            || self.connections.panel.bottom() > self.screen.bottom())
            && self.net.ssh.running
            && self.net.ssh.hostname.is_some()
        {
            // Owner-approved measured adaptation: an actual shorter endpoint,
            // never a truncated hostname or a fabricated address. Settings
            // retains the full host. Without an observed IP, say so explicitly.
            let endpoint = self
                .net
                .ssh
                .address
                .as_ref()
                .map(|address| format!("{address}:{}", ssh::PORT))
                .unwrap_or_else(|| format!("No IP address · :{}", ssh::PORT));
            self.place_connections_endpoint(t, text, Some(endpoint));
        }
    }

    pub(super) fn panel_detail(&self, connection: Connection) -> String {
        if connection == Connection::Ssh
            && let Some(endpoint) = &self.connections.ssh_endpoint
        {
            return endpoint.clone();
        }
        self.net.connection_panel_detail(connection)
    }

    fn place_connections_endpoint(
        &mut self,
        t: &Theme,
        text: &mut crate::gfx::TextRenderer,
        ssh_endpoint: Option<String>,
    ) {
        let v = ReferenceViewport::top_or_right(self.screen);
        let wide = v.logical_width == 480;
        let (x, width) = if wide { (192., 288.) } else { (0., 360.) };
        // A rounded 44-unit toggle may be one pixel taller than a row whose
        // top and bottom were rounded independently. Budget its whole hit area.
        let min_row = 44_f32.max(t.control_target() as f32 / v.scale);
        let mut y = 36.;
        let mut rows = Vec::new();
        for connection in Connection::ALL {
            if connection == Connection::Bluetooth && !self.bluetooth_seen {
                continue;
            }
            let view = self.net.connection(connection);
            let detail = if connection == Connection::Ssh {
                ssh_endpoint.clone().unwrap_or_else(|| self.net.connection_panel_detail(connection))
            } else {
                self.net.connection_panel_detail(connection)
            };
            let style = t.text(TypeRole::Metadata).size(t.px_f32(10.)).leading(1.5);
            let text_width = t.px_f32(width - 32. - 78.);
            let secondary =
                if detail.is_empty() { 0. } else { text.measure(&detail, style, Some(text_width)).1.ceil() / v.scale };
            let height = (32. + secondary).max(min_row);
            let row = v.rect(x + 16., y, width - 32., height);
            let mut toggle = Toggle::control(view.confirmed.unwrap_or(false));
            toggle.enabled = view.enabled;
            let hit = Rect::new(row.right() - t.px(44.), row.y + (row.h - t.px(44.)) / 2, t.px(44.), t.px(44.));
            toggle.place_with_hit(row.right(), hit.center().y, t, hit);
            rows.push((connection, row, toggle));
            y += height;
        }
        let transfer = (v.rect(x + 16., y, width - 32., 44.), Press::default());
        y += 44.;
        let policy_heading = v.rect(x + 16., y, width - 32., 28.);
        y += 28.;
        let policy_note =
            if !self.policy.available { "Unavailable with this launcher · saved preference retained." } else { "" };
        let policy_secondary = if policy_note.is_empty() {
            0.
        } else {
            text.measure(
                policy_note,
                t.text(TypeRole::Metadata).size(t.px_f32(10.)).leading(1.5),
                Some(t.px_f32(width - 32. - 52.)),
            )
            .1
            .ceil()
                / v.scale
        };
        let policy_height = (32. + policy_secondary).max(min_row);
        let policy_row = v.rect(x + 16., y, width - 32., policy_height);
        let mut policy = Toggle::control(self.policy.saved);
        policy.enabled = self.policy.available && !self.policy.saving && self.transfer_available();
        let hit = Rect::new(
            policy_row.right() - t.px(44.),
            policy_row.y + (policy_row.h - t.px(44.)) / 2,
            t.px(44.),
            t.px(44.),
        );
        policy.place_with_hit(policy_row.right(), hit.center().y, t, hit);
        y += policy_height;
        let content_bottom = v.rect(x, y, 0., 0.).y;
        let bottom = if wide { 360. } else { y + 12. };
        let handle = v.rect(x + (width - 36.) / 2., bottom - 7., 36., 3.);
        self.connections = ConnectionsPanel {
            panel: layout::dock_panel(self.screen, v.rect(x, 0., width, bottom)),
            rows,
            transfer,
            policy_heading,
            policy_row,
            policy,
            handle,
            content_bottom,
            ssh_endpoint,
        };
    }

    /// Moves the light slider to `brightness`, clamped to the model's top step.
    pub fn set_light_level(&mut self, brightness: u8) {
        if let Some(s) = &mut self.light {
            s.value = (brightness as f32).min(s.max);
        }
    }

    /// Adds the light controls if the drawer opened before the startup
    /// frontlight reading arrived. True if the drawer changed.
    pub fn set_frontlight(&mut self, t: &Theme, light: Frontlight) -> bool {
        if self.light.is_none() {
            self.make_sliders(light);
        } else if self.warmth.is_none() && light.warmth.is_some() {
            self.warmth = light.warmth.map(|v| native_slider(self.range.warmth as f32, v));
        } else {
            return false;
        }
        self.place(t);
        true
    }

    /// New Wi-Fi/SSH state from the worker.
    pub fn set_net(&mut self, t: &Theme, net: NetState, now: Instant) {
        let finished = net.finished != self.net.finished;
        let before = self.tile_kinds();
        self.bluetooth_seen |= net.bluetooth.is_some();
        self.net = net;
        if self.tile_kinds() != before {
            self.place(t);
        } else {
            self.place_connections(&t.with_reference(ReferenceViewport::new(self.screen)));
        }
        if finished {
            // A switch just finished: Wi-Fi may still be connecting.
            self.ssh_recheck.reset(now);
        }
    }

    fn read_clock(&mut self, now: Instant) {
        self.clock = crate::clock::LocalTime::now().map(|t| t.h24());
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        self.clock_due = now + Duration::from_secs(60 - unix % 60);
    }

    /// The next minute (for the clock), or the next SSH re-read.
    pub fn deadline(&self) -> Option<Instant> {
        Some(self.ssh_recheck.due(&self.net).map_or(self.clock_due, |d| d.min(self.clock_due)))
    }

    /// Updates the clock and re-reads an incomplete SSH status when due.
    /// True if anything visible changed.
    pub fn on_tick(&mut self, now: Instant, worker: &DrawerWorker) -> bool {
        let mut changed = false;
        if now >= self.clock_due {
            let before = self.clock.clone();
            self.read_clock(now);
            changed |= self.clock != before;
        }
        if self.ssh_recheck.take_due(now, &self.net) {
            let ssh = worker.read_ssh();
            if ssh != self.net.ssh {
                self.net.ssh = ssh;
                self.place_connections(&Theme::for_dpi(300).with_reference(ReferenceViewport::new(self.screen)));
                changed = true;
            }
        }
        changed
    }
}

fn native_slider(max: f32, value: u8) -> Slider {
    let mut slider = Slider::pagination();
    slider.max = max;
    slider.step = 1.;
    slider.value = (value as f32).min(max);
    slider
}
