//! Reference typography, outlined widget treatment and contextual child panels.

use super::*;

// Raw canvas grays are inverted by the existing output owner in dark mode.
// Map this approved drawer scope to the nearest native 16-level shades;
// global palette and INK_FILL anti-ghosting policy remain unchanged.
struct DrawerColors {
    label: u8,
    secondary: u8,
    row: u8,
    divider: u8,
    disabled_text: u8,
    disabled_border: u8,
    outline: u8,
}

impl TopDrawer {
    fn colors(&self) -> DrawerColors {
        if self.dark {
            DrawerColors {
                label: INK,
                secondary: 0x44,
                row: 0xdd,
                divider: 0x99,
                disabled_text: 0x77,
                disabled_border: 0x99,
                outline: 0x44,
            }
        } else {
            DrawerColors {
                label: crate::ui::theme::LABEL,
                secondary: crate::ui::theme::SECONDARY,
                row: FILL,
                divider: DIVIDER,
                disabled_text: DISABLED_TEXT,
                disabled_border: DISABLED_BORDER,
                outline: crate::ui::theme::SECONDARY,
            }
        }
    }

    pub fn tile_view(&self, tile: Tile) -> (TileState, Icon, &'static str, Cow<'static, str>) {
        let control = match tile {
            Tile::Wifi => Some(Connection::Wifi),
            Tile::Bluetooth => Some(Connection::Bluetooth),
            Tile::Ssh => Some(Connection::Ssh),
            _ => None,
        };
        if let Some(connection) = control {
            let view = self.net.connection(connection);
            let state = if view.pending.is_some() {
                TileState::Pending
            } else if view.unavailable {
                TileState::Unavailable
            } else if view.confirmed.is_none() {
                TileState::Unknown
            } else if view.confirmed == Some(true) {
                TileState::On
            } else {
                TileState::Off
            };
            // Compact widgets carry status, while Connections/Settings retain
            // the complete actionable diagnostic and actual endpoint.
            let detail = match (connection, view.pending) {
                (Connection::Ssh, Some(true)) => "Starting…",
                (Connection::Ssh, Some(false)) => "Stopping…",
                (_, Some(true)) => "Turning on…",
                (_, Some(false)) => "Turning off…",
                _ if view.unavailable => "Unavailable",
                _ if view.confirmed.is_none() => "Unknown",
                (Connection::Wifi, _) if self.net.wifi_failure.is_some() => "Failed",
                (Connection::Ssh, _) if self.net.ssh.running && !view.detail.is_empty() => ":2222",
                _ => "",
            }
            .into();
            return (state, connection.icon(), connection.name(), detail);
        }
        let off = TileState::Off;
        match tile {
            Tile::Connections => (off, tile.icon(), "Connections", "".into()),
            Tile::DarkMode => (if self.dark { TileState::On } else { off }, tile.icon(), "Dark mode", "".into()),
            Tile::Orientation => (
                if self.auto_rotate.is_some_and(AutoRotate::is_on) { TileState::On } else { off },
                tile.icon(),
                "Orientation",
                if self.auto_rotate.is_some_and(AutoRotate::is_on) {
                    "Auto"
                } else if self.orientation.is_landscape() {
                    "Landscape"
                } else {
                    "Portrait"
                }
                .into(),
            ),
            Tile::Refresh => (off, tile.icon(), "Refresh", "".into()),
            Tile::Transfer => (TileState::Unavailable, tile.icon(), "Transfer", "Unavailable".into()),
            Tile::Sync => (
                if self.sync_busy { TileState::Pending } else { off },
                tile.icon(),
                "Sync",
                if self.sync_busy { "Syncing…" } else { "Sync now" }.into(),
            ),
            Tile::Sleep => (off, tile.icon(), "Sleep", "".into()),
            Tile::Exit => (off, tile.icon(), "Exit", format!("To {}", crate::platform::device_name()).into()),
            Tile::Report => (off, tile.icon(), "Report", "".into()),
            Tile::PageAnimation => (
                if self.page_animation == Some(true) { TileState::On } else { off },
                tile.icon(),
                "Animation",
                "".into(),
            ),
            Tile::SwapPageButtons => (
                if self.swap_page_buttons == Some(true) { TileState::On } else { off },
                tile.icon(),
                "Swap keys",
                "".into(),
            ),
            Tile::Settings => (off, tile.icon(), "Settings", "".into()),
            Tile::About => (off, tile.icon(), "About", "".into()),
            Tile::Wifi | Tile::Bluetooth | Tile::Ssh => unreachable!(),
        }
    }

    pub fn draw(&mut self, cx: &mut DrawCx) {
        let t = cx.theme.with_reference(ReferenceViewport::new(self.screen));
        if self.connections_open && self.connections_measured_font != Some(cx.text.ui_font_changes()) {
            self.place_connections_measured(&t, cx.text);
            self.connections_measured_font = Some(cx.text.ui_font_changes());
        }
        let mut hints = Vec::new();
        let mut scoped = DrawCx::new(cx.canvas, cx.text, cx.icons, &t, &mut hints);
        scoped.battery = cx.battery;
        self.draw_scoped(&mut scoped);
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
    }

    fn draw_scoped(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        let colors = self.colors();
        let r = self.rect();
        cx.fill(r, PAPER);
        if self.rotation_open {
            self.draw_rotation(cx);
        } else if self.connections_open {
            self.draw_connections(cx);
        } else {
            self.draw_status(cx);
            self.draw_sliders(cx);
            for i in 0..self.tiles.len() {
                self.draw_tile(cx, i);
            }
            let h = self.layout.handle;
            cx.canvas.fill_rounded_rect(h, h.h as f32 / 2., colors.disabled_border);
        }
        // Structural free edge is last so children cannot overwrite its pixels.
        if self.screen.w > self.screen.h {
            cx.fill(Rect::new(r.x, r.y, t.px(1.).max(1), r.h), INK);
        } else {
            cx.fill(Rect::new(r.x, r.bottom() - t.px(1.).max(1), r.w, t.px(1.).max(1)), INK);
        }
    }

    fn draw_status(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        let colors = self.colors();
        let s = self.layout.status;
        if let Some(home) = &self.back {
            home.draw(cx);
        }
        self.settings.draw(cx);
        let clock = Rect::new(s.center().x - t.px(18.), s.y, t.px(36.), s.h);
        if let Some(value) = &self.clock {
            cx.line(
                value,
                t.text(TypeRole::Metadata)
                    .size(t.px_f32(11.))
                    .weight(Weight::Medium)
                    .tabular_numbers()
                    .gray(crate::ui::theme::LABEL),
                clock,
                HAlign::Center,
            );
        }
        if let Some(battery) = cx.battery {
            let r = Rect::new(clock.right() + t.px(5.), s.y + t.px(15.), t.px(22.), t.px(14.));
            let body = Rect::new(r.x, r.y + t.px(2.), t.px(18.), t.px(10.));
            cx.canvas.stroke_rounded_rect(body, t.px_f32(1.), t.px_f32(1.5), colors.secondary);
            cx.fill(Rect::new(r.x + t.px(20.), r.y + t.px(5.), t.px(2.).max(1), t.px(4.)), colors.secondary);
            let fill = (t.px(14.) as f32 * battery.percent.min(100) as f32 / 100.).round() as i32;
            if fill > 0 {
                cx.fill(Rect::new(r.x + t.px(2.), r.y + t.px(4.), fill, t.px(6.)), colors.secondary);
            }
            if battery.charging {
                let points = [(11., 2.), (7., 7.), (10., 7.), (8., 12.), (14., 5.), (11., 5.)]
                    .map(|(x, y)| (r.x as f32 + t.px_f32(x), r.y as f32 + t.px_f32(y)));
                // Clear a local badge so the reported charging mark stays
                // legible at every fill level, including an empty battery.
                cx.fill(Rect::new(r.x + t.px(6.), r.y + t.px(1.), t.px(9.), t.px(12.)), PAPER);
                cx.canvas.fill_polygon(&points, INK);
            }
        }
    }

    fn draw_sliders(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        let colors = self.colors();
        for ((icon, label, slider), row) in [(Icon::Sun, "Light", &self.light), (Icon::Flame, "Warmth", &self.warmth)]
            .into_iter()
            .zip(&self.layout.sliders)
        {
            let Some(slider) = slider else { continue };
            let p = row_parts(t, *row, false);
            cx.icon(icon, p.icon, t.px(16.), INK);
            cx.line(label, t.text(TypeRole::Label).size(t.px_f32(13.)).gray(colors.label), p.label, HAlign::Left);
            slider.draw_with_track(cx, colors.divider);
            cx.line(
                &format!("{}", slider.value.round() as i32),
                t.text(TypeRole::Value).size(t.px_f32(13.)),
                p.value,
                HAlign::Right,
            );
        }
    }

    fn draw_rotation(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        let colors = self.colors();
        let r = &self.rotation;
        cx.line("Orientation", t.text(TypeRole::ScreenTitle).size(t.px_f32(16.)), r.title, HAlign::Left);
        cx.fill(Rect::new(r.panel.x, r.title.bottom(), r.panel.w, t.px(1.)), colors.divider);
        for (i, option) in r.arrows.iter().take(3).enumerate() {
            self.draw_reading_preview(cx, *option, i);
        }
        if let Some((label, cells, presses)) = &r.auto {
            cx.fill(Rect::new(label.x, label.y - t.px(9.), label.w, t.px(1.)), colors.divider);
            cx.line(
                "Auto-rotate",
                t.text(TypeRole::Label).size(t.px_f32(12.)).gray(colors.label),
                *label,
                HAlign::Left,
            );
            for (i, mode) in
                [AutoRotate::Off, AutoRotate::All, AutoRotate::Portrait, AutoRotate::Landscape].into_iter().enumerate()
            {
                let active = self.auto_rotate == Some(mode);
                let style = t.text(TypeRole::Metadata).size(t.px_f32(11.)).weight(if active {
                    Weight::SemiBold
                } else {
                    Weight::Regular
                });
                if presses[i].is_down() {
                    cx.fill(cells[i], colors.row);
                    cx.hint(cells[i], RefreshMode::Fast);
                }
                cx.line(mode.label(), style, cells[i], HAlign::Center);
                if active {
                    let w = cx.text.width(mode.label(), style).ceil() as i32;
                    cx.fill(Rect::new(cells[i].center().x - w / 2, cells[i].center().y + t.px(10.), w, t.px(1.)), INK);
                }
            }
        }
    }

    fn draw_reading_preview(&self, cx: &mut DrawCx, option: Rect, index: usize) {
        let t = cx.theme;
        let wide = self.screen.w > self.screen.h;
        let (w, h) = (t.px(if wide { 76. } else { 72. }), t.px(if wide { 57. } else { 96. }));
        let frame = Rect::centered(option.center(), w, h);
        cx.fill(frame, PAPER);
        cx.canvas.stroke_rounded_rect(frame, 0., t.px_f32(1.), INK);
        let sideways = index != 1;
        let (cw, ch) = if sideways { (h, w) } else { (w, h) };
        let mut content = crate::gfx::Canvas::with_mode(cw as u32, ch as u32, crate::gfx::ColorMode::Gray8);
        content.fill(PAPER);
        let mut hints = Vec::new();
        let mut preview = DrawCx::new(&mut content, cx.text, cx.icons, t, &mut hints);
        preview.line(
            "Aa",
            t.text(TypeRole::ScreenTitle).size(t.px_f32(24.)).weight(Weight::SemiBold).gray(INK),
            Rect::new(t.px(6.), t.px(6.), cw - t.px(12.), t.px(27.)),
            HAlign::Left,
        );
        for (i, ratio) in [1., 0.73, 0.92, 0.61].into_iter().enumerate() {
            preview.fill(
                Rect::new(
                    t.px(6.),
                    t.px(36. + i as f32 * 4.),
                    ((cw - t.px(12.)) as f32 * ratio).round() as i32,
                    t.px(1.5).max(1),
                ),
                INK,
            );
        }
        let mut src = vec![PAPER; (cw * ch) as usize];
        content.copy_gray(Rect::new(0, 0, cw, ch), &mut src, cw as usize, false);
        let mut turned = vec![PAPER; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let (sx, sy) = match index {
                    0 => (cw - 1 - y, x),
                    1 => (cw - 1 - x, ch - 1 - y),
                    _ => (y, ch - 1 - x),
                };
                turned[(y * w + x) as usize] = if src[(sy * cw + sx) as usize] < 128 { INK } else { PAPER };
            }
        }
        cx.canvas.blit_gray(frame, &turned, w as usize);
        cx.canvas.stroke_rounded_rect(frame, 0., t.px_f32(1.), INK);
    }

    fn draw_connections(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        let colors = self.colors();
        let r = self.connections.panel;
        cx.line(
            "Connections",
            t.text(TypeRole::ScreenTitle).size(t.px_f32(16.)),
            Rect::new(r.x + t.px(16.), r.y, r.w - t.px(32.), t.px(36.)),
            HAlign::Left,
        );
        cx.fill(Rect::new(r.x, r.y + t.px(36.), r.w, t.px(1.)), colors.divider);
        for (connection, row, toggle) in &self.connections.rows {
            let view = self.net.connection(*connection);
            let detail = self.panel_detail(*connection);
            let ink = if view.unavailable { colors.disabled_text } else { INK };
            let icon = Rect::new(row.x, row.y, t.px(18.), t.px(44.));
            cx.icon(connection.icon(), icon, t.px(18.), ink);
            let label = Rect::new(
                row.x + t.px(26.),
                row.y,
                row.w - t.px(78.),
                if detail.is_empty() { row.h } else { t.px(28.) },
            );
            cx.line(connection.name(), t.text(TypeRole::Label).size(t.px_f32(13.)).gray(ink), label, HAlign::Left);
            if !detail.is_empty() {
                cx.paragraph(
                    &detail,
                    t.text(TypeRole::Metadata).size(t.px_f32(10.)).leading(1.5).gray(colors.secondary),
                    Rect::new(label.x, label.bottom() - t.px(1.), label.w, row.bottom() - label.bottom() + t.px(1.)),
                    HAlign::Left,
                );
            }
            toggle.draw_with_availability(cx, toggle.enabled && view.pending.is_none(), colors.disabled_border);
            cx.fill(Rect::new(row.x, row.bottom() - t.px(1.), row.w, t.px(1.)), colors.divider);
        }
        let row = self.connections.transfer.0;
        let ink = if self.transfer_available() { INK } else { colors.disabled_text };
        cx.icon(Icon::Transfer, Rect::new(row.x, row.y, t.px(18.), row.h), t.px(18.), ink);
        cx.line(
            "File transfer",
            t.text(TypeRole::Label).size(t.px_f32(13.)).gray(ink),
            Rect::new(row.x + t.px(26.), row.y, row.w - t.px(78.), row.h),
            HAlign::Left,
        );
        cx.icon(Icon::ChevronRight, Rect::new(row.right() - t.px(44.), row.y, t.px(44.), row.h), t.px(13.), ink);
        cx.fill(Rect::new(row.x, row.bottom() - t.px(1.), row.w, t.px(1.)), colors.divider);
        cx.line(
            "Wi-Fi policy",
            t.text(TypeRole::Label).size(t.px_f32(12.)).weight(Weight::SemiBold),
            self.connections.policy_heading,
            HAlign::Left,
        );
        let row = self.connections.policy_row;
        let note =
            if !self.policy.available { "Unavailable with this launcher · saved preference retained." } else { "" };
        let label = Rect::new(row.x, row.y, row.w - t.px(52.), if note.is_empty() { row.h } else { t.px(28.) });
        cx.line("Automatic Wi-Fi", t.text(TypeRole::Label).size(t.px_f32(13.)), label, HAlign::Left);
        if !note.is_empty() {
            cx.paragraph(
                note,
                t.text(TypeRole::Metadata).size(t.px_f32(10.)).leading(1.5).gray(colors.secondary),
                Rect::new(label.x, label.bottom() - t.px(1.), label.w, row.bottom() - label.bottom() + t.px(1.)),
                HAlign::Left,
            );
        }
        self.connections.policy.draw_with_availability(cx, self.connections.policy.enabled, colors.disabled_border);
        let handle = self.connections.handle;
        cx.canvas.fill_rounded_rect(handle, handle.h as f32 / 2., colors.disabled_border);
    }

    fn draw_tile(&self, cx: &mut DrawCx, i: usize) {
        let t = cx.theme;
        let colors = self.colors();
        let (tile, press) = &self.tiles[i];
        let Some(&rect) = self.layout.tiles.get(i) else { return };
        let (state, icon, title, sub) = self.tile_view(*tile);
        let pressed =
            press.is_down() && !matches!(state, TileState::Pending | TileState::Unavailable | TileState::Unknown);
        let inverted = (state == TileState::On) != pressed;
        let (fill, ink, secondary, border) = if state == TileState::Unavailable {
            (colors.row, colors.disabled_text, colors.disabled_text, colors.disabled_border)
        } else if state == TileState::Pending {
            (colors.row, colors.secondary, colors.secondary, colors.disabled_border)
        } else if state == TileState::Unknown {
            (PAPER, colors.secondary, colors.secondary, colors.secondary)
        } else if inverted {
            (INK_FILL, PAPER, PAPER, INK)
        } else {
            (PAPER, INK, colors.secondary, colors.outline)
        };
        cx.canvas.fill_rounded_rect(rect, t.px_f32(3.), fill);
        if matches!(state, TileState::Unknown | TileState::Pending) {
            cx.canvas.stroke_dashed_rounded_rect(
                rect,
                t.px_f32(3.),
                t.px_f32(1.),
                t.px_f32(if state == TileState::Unknown { 1. } else { 3. }),
                border,
            );
        } else {
            cx.canvas.stroke_rounded_rect(rect, t.px_f32(3.), t.px_f32(1.), border);
        }
        let group_height = t.px(if sub.is_empty() { 34. } else { 46. });
        let top = rect.center().y - group_height / 2;
        cx.icon(icon, Rect::new(rect.x, top, rect.w, t.px(18.)), t.px(18.), ink);
        let inner = Rect::new(rect.x + t.px(3.), top + t.px(22.), rect.w - t.px(6.), t.px(12.));
        cx.line(
            title,
            t.text(TypeRole::Metadata).size(t.px_f32(11.)).weight(Weight::Medium).gray(ink),
            inner,
            HAlign::Center,
        );
        if !sub.is_empty() {
            cx.line(
                &sub,
                t.text(TypeRole::Metadata).size(t.px_f32(10.)).gray(secondary),
                Rect::new(inner.x, inner.bottom(), inner.w, t.px(12.)),
                HAlign::Center,
            );
        }
        if pressed {
            cx.hint(rect, RefreshMode::Fast);
        }
    }
}
