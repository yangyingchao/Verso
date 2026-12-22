//! Touches on the drawer, and the [`DrawerEvent`]s they ask for.

use super::*;

impl TopDrawer {
    pub fn on_gesture(&mut self, g: &Gesture) -> Option<DrawerEvent> {
        if let Gesture::Down(p) = *g {
            self.outside = !self.rect().contains(p);
            self.press_net = Some(self.net.clone());
        }
        if self.rotation_open || self.connections_open {
            if self.outside && matches!(g, Gesture::Tap(_)) || matches!(g, Gesture::Swipe { dir: Direction::Up, .. }) {
                self.dismiss_child();
                return None;
            }
            if self.rotation_open {
                for (i, press) in self.rotation.presses.iter_mut().take(3).enumerate() {
                    if press.on_gesture(g, self.rotation.arrows[i]) == Some(PressEvent::Tap) {
                        let edge = [Edge::Left, Edge::Bottom, Edge::Right][i];
                        return Some(DrawerEvent::Orientation(self.orientation.with_top(edge)));
                    }
                }
                if let Some((_, cells, presses)) = &mut self.rotation.auto {
                    for (i, press) in presses.iter_mut().enumerate() {
                        if press.on_gesture(g, cells[i]) == Some(PressEvent::Tap) {
                            let mode =
                                [AutoRotate::Off, AutoRotate::All, AutoRotate::Portrait, AutoRotate::Landscape][i];
                            self.auto_rotate = Some(mode);
                            return Some(DrawerEvent::AutoRotate(mode));
                        }
                    }
                }
            } else {
                if self.connections.transfer.1.on_gesture(g, self.connections.transfer.0) == Some(PressEvent::Tap)
                    && self.transfer_available()
                {
                    return Some(DrawerEvent::Transfer);
                }
                if self.connections.policy.on_gesture(g).is_some() {
                    self.connections.policy.on = self.policy.saved;
                    return Some(DrawerEvent::AutomaticWifi(!self.policy.saved));
                }
                for (connection, _, toggle) in &mut self.connections.rows {
                    if toggle.on_gesture(g).is_some() {
                        let net = self.press_net.take().unwrap_or_else(|| self.net.clone());
                        // Activation never publishes a guessed successful state.
                        toggle.on = self.net.connection(*connection).confirmed.unwrap_or(false);
                        return net.connection_action(*connection);
                    }
                }
            }
            return None;
        }
        // The native slider owns horizontal drags through release. A vertical
        // cancellation restores its before-touch level even on a terminal Swipe.
        let mut moved = false;
        let mut restored = false;
        if let Some(s) = &mut self.light {
            let event = s.on_gesture(g);
            moved |= event.is_some();
            restored |= matches!(event, Some(crate::ui::widgets::SliderEvent::Moved(_))) && g.ends_touch();
        }
        if !self.light.as_ref().is_some_and(Slider::is_dragging)
            && let Some(s) = &mut self.warmth
        {
            let event = s.on_gesture(g);
            moved |= event.is_some();
            restored |= matches!(event, Some(crate::ui::widgets::SliderEvent::Moved(_))) && g.ends_touch();
        }
        if moved {
            let light = Frontlight {
                brightness: self.light.as_ref().map_or(0, |s| s.value as u8),
                warmth: self.warmth.as_ref().map(|s| s.value as u8),
            };
            return Some(
                if restored
                    && matches!(g, Gesture::Swipe { dir: Direction::Up, .. })
                    && !self.light.as_ref().is_some_and(Slider::is_dragging)
                    && !self.warmth.as_ref().is_some_and(Slider::is_dragging)
                    && matches!(g, Gesture::Swipe { from, to, .. } if (to.y-from.y).abs() > (to.x-from.x).abs())
                {
                    DrawerEvent::LightAndClose(light)
                } else {
                    DrawerEvent::Light(light)
                },
            );
        }
        if self.light.as_ref().is_some_and(Slider::is_dragging) || self.warmth.as_ref().is_some_and(Slider::is_dragging)
        {
            return None;
        }
        if self.outside {
            return matches!(g, Gesture::Tap(_) | Gesture::Swipe { dir: Direction::Up, .. })
                .then_some(DrawerEvent::Close);
        }
        if matches!(g, Gesture::Swipe { dir: Direction::Up, .. }) {
            return Some(DrawerEvent::Close);
        }
        if let Some(home) = &mut self.back
            && home.on_gesture(g)
        {
            return Some(DrawerEvent::CloseBook);
        }
        if self.settings.on_gesture(g) {
            return Some(DrawerEvent::Settings);
        }
        let mut tapped = None;
        for (i, (tile, press)) in self.tiles.iter_mut().enumerate() {
            let area = self.layout.tiles.get(i).copied().unwrap_or_default();
            if press.on_gesture(g, area) == Some(PressEvent::Tap) {
                tapped = Some(*tile);
            }
        }
        self.activate(tapped?)
    }

    fn activate(&mut self, tile: Tile) -> Option<DrawerEvent> {
        let net = &self.press_net.take().unwrap_or_else(|| self.net.clone());
        match tile {
            Tile::Connections => {
                self.open_connections();
                None
            }
            Tile::Wifi => net.connection_action(Connection::Wifi),
            Tile::Bluetooth => net.connection_action(Connection::Bluetooth),
            Tile::Ssh => net.connection_action(Connection::Ssh),
            Tile::DarkMode => Some(DrawerEvent::DarkMode(!self.dark)),
            Tile::Orientation => {
                self.rotation_open = true;
                None
            }
            Tile::Refresh => Some(DrawerEvent::Refresh),
            Tile::Transfer => None,
            Tile::Settings => Some(DrawerEvent::Settings),
            Tile::Sleep => Some(DrawerEvent::Sleep),
            Tile::Exit => Some(DrawerEvent::Exit),
            Tile::Report => Some(DrawerEvent::Report),
            Tile::About => Some(DrawerEvent::About),
            Tile::PageAnimation => {
                let on = !self.page_animation?;
                self.page_animation = Some(on);
                Some(DrawerEvent::PageAnimation(on))
            }
            Tile::SwapPageButtons => {
                let on = !self.swap_page_buttons?;
                self.swap_page_buttons = Some(on);
                Some(DrawerEvent::SwapPageButtons(on))
            }
            Tile::Sync => (!self.sync_busy).then_some(DrawerEvent::Sync),
        }
    }
    /// Escape and outside gestures restore exactly one contextual level.
    pub fn dismiss_child(&mut self) -> bool {
        let active = self.rotation_open || self.connections_open;
        self.rotation_open = false;
        self.connections_open = false;
        self.outside = false;
        self.press_net = None;
        self.rotation.presses = std::array::from_fn(|_| Press::default());
        if let Some((_, _, presses)) = &mut self.rotation.auto {
            *presses = std::array::from_fn(|_| Press::default());
        }
        for (_, _, toggle) in &mut self.connections.rows {
            toggle.on_gesture(&Gesture::Cancel(Point::new(-1, -1)));
        }
        active
    }
}
