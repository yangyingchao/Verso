//! Top Drawer customization keeps saved order separate from capability projection.
//! Independent row controls edit only valid 3–9 configurations. One asynchronous
//! Store write publishes after acknowledgement; failures retain confirmed values
//! and the current tab/page. Legacy originals remain inspectable without repair.
use crate::geom::Rect;
use crate::gfx::{HAlign, Icon, Weight};
use crate::platform::{KeyAction, TextInput};
use crate::screens::top_drawer::{Tile, TileSupport};
use crate::screens::{Action, EventCx, RelayoutState, Screen};
use crate::store::{DrawerConfiguration, MAX_DRAWER_TILES, Store};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, INK2, PAPER, RULE, Theme};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::{Button, ButtonKind, IconButton, Toggle};
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use super::{Env, PageId, SettingsScreen, pagination, shell};

fn support(store: &Store) -> TileSupport {
    TileSupport {
        bluetooth: store.has_bluetooth(),
        page_animation: store.has_page_animation(),
        page_buttons: store.has_page_buttons(),
        sync: store.settings().progress_sync.on,
    }
}

pub(super) fn summary(store: &Store) -> String {
    let configuration = store.drawer_configuration();
    if configuration.compatibility.is_some() {
        return "Needs attention".into();
    }
    if !configuration.enabled {
        return "Off · widgets kept".into();
    }
    let support = support(store);
    let count = configuration.tiles.iter().filter(|&&tile| tile != Tile::Settings && support.has(tile)).count();
    format!("{count} widgets")
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Mutation {
    enabled: bool,
    tiles: Vec<Tile>,
    moved: Option<Tile>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawerResume {
    first: usize,
    available: bool,
    retry: Option<Mutation>,
    error: Option<String>,
    indeterminate: bool,
}

struct Pending {
    change: Mutation,
    result: Receiver<Result<(), String>>,
}
struct Entry {
    index: usize,
    rect: Rect,
    remove_add: Button,
    up: IconButton,
    down: IconButton,
}

pub(super) struct DrawerScreen {
    env: Env,
    screen: Rect,
    header: shell::Header,
    confirmed: DrawerConfiguration,
    support: TileSupport,
    settings_seen: u64,
    available: bool,
    tabs: [Button; 2],
    visibility: Toggle,
    visibility_rect: Rect,
    visibility_press: Press,
    pages: pagination::Pages,
    per: usize,
    entries: Vec<Entry>,
    pending: Option<Pending>,
    retry: Option<Mutation>,
    error: Option<String>,
    indeterminate: bool,
    error_height: i32,
    retry_button: Button,
    restored_page: Option<usize>,
    control_touch: bool,
}

impl DrawerScreen {
    #[cfg(test)]
    pub(super) fn new(t: &Theme, screen: Rect, env: Env) -> Self {
        Self::restore(t, screen, env, 1, false)
    }
    pub(super) fn restore(t: &Theme, screen: Rect, env: Env, page: usize, available: bool) -> Self {
        let adapted = shell::theme(t, screen);
        let confirmed = env.store.drawer_configuration();
        let mut this = Self {
            support: support(&env.store),
            settings_seen: env.store.settings_saves(),
            env,
            screen,
            header: shell::Header::new(PageId::TopDrawer.title(), false, screen, &adapted),
            visibility: Toggle::control(confirmed.enabled),
            confirmed,
            available,
            tabs: [Button::control("Selected", ButtonKind::Text), Button::control("Available", ButtonKind::Text)],
            visibility_rect: Rect::default(),
            visibility_press: Press::default(),
            pages: pagination::Pages::new(0x67a),
            per: 1,
            entries: vec![],
            pending: None,
            retry: None,
            error: None,
            indeterminate: false,
            error_height: 0,
            retry_button: Button::control("Retry", ButtonKind::Text),
            restored_page: Some(page),
            control_touch: false,
        };
        this.place(t);
        this
    }
    pub(super) fn restore_resume(t: &Theme, screen: Rect, env: Env, resume: DrawerResume) -> Self {
        let mut this = Self::restore(t, screen, env, 1, resume.available);
        this.retry = resume.retry;
        this.error = resume.error;
        this.indeterminate = resume.indeterminate;
        this.place(t);
        this.pages.anchor = resume.first;
        this.pages.show_first(resume.first.min(this.count().saturating_sub(1)) / this.per);
        this.place(t);
        this
    }
    fn candidates(&self) -> Vec<Tile> {
        Tile::ALL.into_iter().filter(|tile| self.support.has(*tile) && !self.confirmed.tiles.contains(tile)).collect()
    }
    fn count(&self) -> usize {
        if self.available {
            self.candidates().len()
        } else {
            self.confirmed.original_entries.len().max(self.confirmed.tiles.len())
        }
    }
    fn visible_count(&self) -> usize {
        if !self.confirmed.enabled {
            return 0;
        }
        self.confirmed.tiles.iter().filter(|tile| self.support.has(**tile)).count()
    }
    fn notes(&self) -> Vec<String> {
        let mut notes = vec![];
        if self.available && self.confirmed.tiles.len() == 9 {
            notes.push("Remove before adding".into());
        } else if !self.available && self.confirmed.tiles.len() == 3 {
            notes.push("Add before removing".into());
        }
        if self.pending.is_some() {
            notes.push("Saving…".into());
        }
        if !self.confirmed.enabled {
            notes.push("Off · widgets kept".into());
        } else if self.confirmed.tiles.len() != self.visible_count() {
            notes.push(format!("{} configured · {} visible", self.confirmed.tiles.len(), self.visible_count()));
        }
        notes
    }
    fn can_mutate(&self) -> bool {
        self.pending.is_none() && self.confirmed.compatibility.is_none() && !self.indeterminate
    }
    fn first(&self) -> usize {
        self.pages.collection.displayed.saturating_sub(1) * self.per
    }
    fn notice(&self) -> Option<&str> {
        self.error.as_deref().or(self.confirmed.compatibility.as_deref())
    }
    fn place(&mut self, base: &Theme) {
        let t = shell::theme(base, self.screen);
        let s = self.screen;
        let notes = self.notes().len();
        let quick_h = t.px((23. + notes as f32 * 16.).max(44.));
        self.visibility_rect =
            shell::form_column(Rect::new(s.x + t.margin, s.y + t.top_bar, s.w - 2 * t.margin, quick_h), &t);
        self.visibility.on = self.confirmed.enabled;
        self.visibility.enabled = self.can_mutate();
        self.visibility.place_with_hit(
            self.visibility_rect.right(),
            self.visibility_rect.center().y,
            &t,
            self.visibility_rect,
        );
        let tab_y = self.visibility_rect.bottom();
        let width = self.visibility_rect.w / 2;
        let counts = [self.confirmed.original_entries.len().max(self.confirmed.tiles.len()), self.candidates().len()];
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            tab.label = format!("{} · {}", if i == 0 { "Selected" } else { "Available" }, counts[i]);
            tab.place(Rect::new(self.visibility_rect.x + i as i32 * width, tab_y, width, t.px(44.)), &t);
        }
        let notice_h = if self.notice().is_some() { self.error_height.max(t.px(48.)) } else { 0 };
        let top = tab_y + t.px(44.) + notice_h;
        let area = Rect::new(self.visibility_rect.x, top, self.visibility_rect.w, (s.bottom() - top).max(0));
        let count = self.count();
        let plan = pagination::pack(&t, area.h, &vec![pagination::Band::default(); count]);
        let body = if plan.ranges.len() > 1 { area.h - t.px(44.) } else { area.h };
        self.per = (body / plan.row).max(1) as usize;
        self.pages.count_keep_page(area, count.div_ceil(self.per).max(1), self.settings_seen, &t);
        if let Some(page) = self.restored_page.take() {
            self.pages.show_first(page.saturating_sub(1));
        }
        let can = self.can_mutate();
        self.entries = (self.first()..(self.first() + self.per).min(count))
            .enumerate()
            .map(|(slot, index)| {
                let rect = Rect::new(area.x, area.y + slot as i32 * plan.row, area.w, plan.row);
                let mut remove_add = Button::control(if self.available { "+" } else { "−" }, ButtonKind::Text);
                remove_add.enabled = can
                    && if self.available {
                        self.confirmed.tiles.len() < MAX_DRAWER_TILES
                    } else {
                        self.confirmed.tiles.len() > 3
                    };
                // Share rounded edges so adjacent controls never claim the same pixel.
                let action = |i: i32| {
                    let left = rect.right() - t.px(44. * i as f32);
                    let right = rect.right() - t.px(44. * (i - 1) as f32);
                    Rect::new(left, rect.y, right - left, rect.h)
                };
                remove_add.place(action(if self.available { 1 } else { 3 }), &t);
                let mut up = IconButton::control(Icon::ChevronUp);
                up.enabled = can && index > 0;
                up.size = Some(t.px(14.));
                up.place(action(2));
                let mut down = IconButton::control(Icon::ChevronDown);
                down.enabled = can && index + 1 < self.confirmed.tiles.len();
                down.size = Some(t.px(14.));
                down.place(action(1));
                Entry { index, rect, remove_add, up, down }
            })
            .collect();
        self.retry_button.enabled = self.can_mutate() && self.retry.is_some();
        self.retry_button.place(
            Rect::new(
                area.right() - t.px(64.),
                tab_y + t.px(44.) + (notice_h - t.px(44.)).max(0) / 2,
                t.px(64.),
                t.px(44.),
            ),
            &t,
        );
    }
    fn start(&mut self, change: Mutation, t: &Theme) {
        if !self.can_mutate() {
            return;
        }
        let (tx, result) = mpsc::channel();
        let store = self.env.store.clone();
        let waker = self.env.waker.clone();
        let write = change.clone();
        self.error = None;
        self.retry = None;
        match std::thread::Builder::new().name("verso-widget-save".into()).spawn(move || {
            let outcome =
                store.update_drawer_configuration(write.enabled, write.tiles).map(|_| ()).map_err(|e| format!("{e:#}"));
            let _ = tx.send(outcome);
            waker.wake();
        }) {
            Ok(_) => self.pending = Some(Pending { change, result }),
            Err(error) => {
                log::error!("starting widget save: {error}");
                self.retry = Some(change);
                self.error = Some("Couldn’t save widgets. Try again.".into());
            }
        }
        self.place(t);
    }
    fn receive(&mut self, t: &Theme) -> bool {
        let Some(pending) = &self.pending else {
            return false;
        };
        let result = match pending.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => Err("Widget writer stopped before acknowledgement".into()),
        };
        let pending = self.pending.take().unwrap();
        match result {
            Ok(()) => {
                self.confirmed.enabled = pending.change.enabled;
                self.confirmed.tiles = pending.change.tiles;
                self.confirmed.original_entries =
                    self.confirmed.tiles.iter().map(|tile| tile.name().to_owned()).collect();
                self.settings_seen = self.env.store.settings_saves();
                self.place(t);
                if let Some(tile) = pending.change.moved
                    && let Some(index) = self.confirmed.tiles.iter().position(|choice| *choice == tile)
                    && !self.available
                {
                    self.pages.show_first(index / self.per);
                }
            }
            Err(error) => {
                log::error!("saving Top Drawer configuration: {error}");
                self.indeterminate = error.contains("indeterminate");
                self.error = Some(if self.indeterminate {
                    "Save outcome is unknown. Restart before editing again.".into()
                } else if pending.change.enabled != self.confirmed.enabled {
                    "Couldn’t save Quick controls. Try again.".into()
                } else {
                    "Couldn’t save widgets. Try again.".into()
                });
                self.retry = Some(pending.change);
            }
        }
        self.place(t);
        true
    }
}

impl Screen for DrawerScreen {
    fn settings_layer(&self) -> crate::screens::SettingsLayer {
        if self.pending.is_some() {
            crate::screens::SettingsLayer::Blocked
        } else {
            crate::screens::SettingsLayer::Page
        }
    }
    fn name(&self) -> &'static str {
        PageId::TopDrawer.title()
    }
    fn relayout_state(&self, state: &mut RelayoutState) {
        state.settings.push(SettingsScreen::Drawer(DrawerResume {
            first: super::pagination::visible_anchor(
                self.pages.anchor,
                self.first()..(self.first() + self.per).min(self.count()),
            ),
            available: self.available,
            retry: self.retry.clone(),
            error: self.error.clone(),
            indeterminate: self.indeterminate,
        }));
    }
    fn can_auto_turn(&self) -> bool {
        self.pending.is_none() && !self.pages.active()
    }
    fn can_relayout(&self) -> bool {
        self.pending.is_none()
    }
    fn busy(&self) -> bool {
        self.pending.is_some()
    }
    fn on_quit(&mut self) -> anyhow::Result<()> {
        anyhow::ensure!(self.pending.is_none(), "Widget save is still pending");
        Ok(())
    }
    fn draw(&mut self, original: &mut DrawCx) {
        let t = shell::theme(original.theme, self.screen);
        let mut hints = vec![];
        let mut cx = DrawCx::new(original.canvas, original.text, original.icons, &t, &mut hints);
        let error_h = self.notice().map_or(0, |note| {
            let width =
                self.visibility_rect.w - if self.retry.is_some() && !self.indeterminate { t.px(72.) } else { 0 };
            cx.text.measure(note, t.small, Some(width.max(1) as f32)).1.ceil() as i32 + t.px(16.)
        });
        if error_h != self.error_height {
            self.error_height = error_h;
            self.place(original.theme);
        }
        cx.fill(self.screen, PAPER);
        self.header.draw(&mut cx);
        let q = self.visibility_rect;
        let notes = self.notes();
        let text_h = t.px(15. + notes.len() as f32 * 16.);
        let y = q.center().y - text_h / 2;
        cx.line("Quick controls", t.body, Rect::new(q.x, y, q.w - t.px(132.), t.px(15.)), HAlign::Left);
        for (i, note) in notes.iter().enumerate() {
            cx.line(
                note,
                t.small.size(t.px_f32(11.)).gray(INK2),
                Rect::new(q.x, y + t.px(17. + i as f32 * 16.), q.w - t.px(132.), t.px(14.)),
                HAlign::Left,
            );
        }
        cx.line(
            "3–9 widgets",
            t.small.size(t.px_f32(11.)).gray(INK2),
            Rect::new(q.right() - t.px(128.), q.y, t.px(82.), q.h),
            HAlign::Right,
        );
        self.visibility.draw(&mut cx);
        cx.hline(q.bottom(), q.x, q.right(), t.hairline, RULE);
        for (i, tab) in self.tabs.iter().enumerate() {
            let r = tab.rect();
            cx.line(
                &tab.label,
                t.small
                    .weight(if self.available == (i == 1) { Weight::SemiBold } else { Weight::Regular })
                    .gray(if self.available == (i == 1) { INK } else { INK2 }),
                r,
                HAlign::Center,
            );
            cx.hline(
                r.bottom(),
                r.x,
                r.right(),
                if self.available == (i == 1) { t.px(2.) } else { t.hairline },
                if self.available == (i == 1) { INK } else { RULE },
            );
        }
        if let Some(note) = self.notice() {
            let width = q.w - if self.retry.is_some() && !self.indeterminate { t.px(72.) } else { 0 };
            cx.paragraph(
                note,
                t.small.gray(INK2),
                Rect::new(q.x, self.tabs[0].rect().bottom() + t.px(8.), width, self.error_height),
                HAlign::Left,
            );
            if self.retry.is_some() && !self.indeterminate {
                self.retry_button.draw(&mut cx);
            }
        }
        let candidates = self.candidates();
        for entry in &self.entries {
            let r = entry.rect;
            let tile = if self.available {
                candidates.get(entry.index)
            } else if self.confirmed.compatibility.is_none() {
                self.confirmed.tiles.get(entry.index)
            } else {
                None
            };
            let label = if self.available {
                tile.map_or("Unknown", |t| t.name())
            } else {
                self.confirmed
                    .original_entries
                    .get(entry.index)
                    .map_or_else(|| tile.map_or("Unknown", |t| t.name()), String::as_str)
            };
            let label_x = r.x + t.px(26.);
            if self.available {
                if let Some(tile) = tile {
                    cx.icon(tile.icon(), Rect::new(r.x, r.y, t.px(18.), r.h), t.px(18.), INK);
                }
            } else {
                cx.line(
                    &(entry.index + 1).to_string(),
                    t.small.size(t.px_f32(11.)).gray(INK2),
                    Rect::new(r.x, r.y, t.px(18.), r.h),
                    HAlign::Left,
                );
            }
            let note = if !self.available && self.confirmed.compatibility.is_some() {
                Some("Original entry · kept")
            } else if !self.available && (tile.is_none() || tile.is_some_and(|tile| !self.support.has(*tile))) {
                Some("Unavailable here · kept")
            } else if tile == Some(&Tile::Sync) {
                Some("Reading position")
            } else if tile == Some(&Tile::Refresh) {
                Some("Display redraw")
            } else {
                None
            };
            let label_w = r.w - t.px(if self.available { 70. } else { 158. });
            let top = if note.is_some() { r.y + t.px(7.) } else { r.y };
            cx.line(
                label,
                t.small.gray(INK),
                Rect::new(label_x, top, label_w, if note.is_some() { t.px(15.) } else { r.h }),
                HAlign::Left,
            );
            if let Some(note) = note {
                cx.line(
                    note,
                    t.small.size(t.px_f32(10.)).gray(INK2),
                    Rect::new(label_x, r.y + t.px(23.), label_w, t.px(13.)),
                    HAlign::Left,
                );
            }
            entry.remove_add.draw(&mut cx);
            if !self.available {
                entry.up.draw(&mut cx);
                entry.down.draw(&mut cx);
            }
            cx.hline(r.bottom(), r.x, r.right(), t.hairline, RULE);
        }
        self.pages.draw(self.screen, &mut cx);
        for hint in hints {
            original.hint(hint.rect, hint.mode);
        }
    }
    fn on_gesture(&mut self, g: Gesture, original: &mut EventCx) -> Action {
        let t = shell::theme(original.theme, self.screen);
        let mut local = EventCx {
            theme: &t,
            screen: original.screen,
            now: original.now,
            toast: original.toast,
            forced: original.forced,
            needs_redraw: original.needs_redraw,
            swipe: original.swipe,
            battery: original.battery,
            dark: original.dark,
        };
        let cx = &mut local;
        cx.redraw();
        if let Gesture::Down(point) = g {
            self.control_touch = self.entries.iter().any(|entry| {
                entry.remove_add.rect().contains(point)
                    || (!self.available && (entry.up.rect().contains(point) || entry.down.rect().contains(point)))
            });
            if self.control_touch {
                self.pages.cancel_gesture();
            }
        }
        let control_touch = self.control_touch;
        if g.ends_touch() {
            self.control_touch = false;
        }
        if !control_touch && self.pages.gesture(&g, self.screen, self.env.store.settings().pagination_swipe, cx) {
            self.place(&t);
            return Action::None;
        }
        if let Some(action) = self.header.on_gesture(&g) {
            return if self.pending.is_none() { action } else { Action::None };
        }
        for i in 0..2 {
            if self.tabs[i].on_gesture(&g) {
                self.available = i == 1;
                self.pages.show_first(0);
                self.place(&t);
                return Action::None;
            }
        }
        if self.can_mutate()
            && matches!(
                self.visibility_press.on_gesture(&g, self.visibility_rect),
                Some(PressEvent::Tap | PressEvent::LongPressEnd)
            )
        {
            self.start(
                Mutation { enabled: !self.confirmed.enabled, tiles: self.confirmed.tiles.clone(), moved: None },
                &t,
            );
            return Action::None;
        }
        if self.retry_button.on_gesture(&g) {
            if let Some(change) = self.retry.clone() {
                self.start(change, &t);
            }
            return Action::None;
        }
        let candidates = self.candidates();
        for entry in &mut self.entries {
            let mut tiles = self.confirmed.tiles.clone();
            let mut moved = None;
            let changed = if entry.remove_add.on_gesture(&g) {
                if self.available {
                    tiles.push(candidates[entry.index]);
                } else {
                    tiles.remove(entry.index);
                }
                true
            } else if !self.available && entry.up.on_gesture(&g) {
                moved = Some(tiles[entry.index]);
                tiles.swap(entry.index, entry.index - 1);
                true
            } else if !self.available && entry.down.on_gesture(&g) {
                moved = Some(tiles[entry.index]);
                tiles.swap(entry.index, entry.index + 1);
                true
            } else {
                false
            };
            if changed {
                self.start(Mutation { enabled: self.confirmed.enabled, tiles, moved }, &t);
                return Action::None;
            }
        }
        Action::None
    }
    fn on_key(&mut self, key: KeyAction, cx: &mut EventCx) -> Action {
        self.pages.key(key);
        self.place(cx.theme);
        cx.redraw();
        Action::None
    }
    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if !self.pages.active() {
            return false;
        }
        self.pages.text(input, cx);
        self.place(cx.theme);
        true
    }
    fn deadline(&self) -> Option<Instant> {
        self.pages.deadline()
    }
    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if self.pages.tick(cx.now) {
            self.place(cx.theme);
            cx.redraw();
        }
        Action::None
    }
    fn on_background(&mut self, cx: &mut EventCx) {
        let received = self.receive(cx.theme);
        let support = support(&self.env.store);
        if support != self.support {
            self.support = support;
            self.pages.cancel_gesture();
            self.place(cx.theme);
            cx.redraw();
        }
        if !received
            && self.pending.is_none()
            && !self.indeterminate
            && self.env.store.settings_saves() != self.settings_seen
        {
            self.settings_seen = self.env.store.settings_saves();
            self.confirmed = self.env.store.drawer_configuration();
            self.place(cx.theme);
            cx.redraw();
        }
        if received {
            cx.redraw();
        }
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        let rows: Vec<_> = self.entries.iter().map(|entry| serde_json::json!({"index":entry.index,"rect":shell::rect_json(entry.rect),"action":shell::rect_json(entry.remove_add.rect()),"action_enabled":entry.remove_add.enabled,"up":shell::rect_json(entry.up.rect()),"up_enabled":entry.up.enabled,"down":shell::rect_json(entry.down.rect()),"down_enabled":entry.down.enabled})).collect();
        serde_json::json!({"screen":"top-drawer-editor","tab":if self.available {"available"}else{"selected"},"enabled":self.confirmed.enabled,"configured":self.confirmed.tiles,"visible":self.visible_count(),"candidates":self.candidates(),"saving":self.pending.is_some(),"error":self.error,"compatibility":self.confirmed.compatibility,"indeterminate":self.indeterminate,"capacity":self.per,"rows":rows,"pagination":self.pages.capture(),"visibility":shell::rect_json(self.visibility_rect),"tabs":[shell::rect_json(self.tabs[0].rect()),shell::rect_json(self.tabs[1].rect())],"retry":shell::rect_json(self.retry_button.rect())})
    }
}

#[cfg(test)]
mod tests {
    use super::super::screen::tests::{draw, env, tap, with_cx};
    use super::*;
    use crate::geom::Point;
    use crate::store::DRAWER_TILES;

    fn settle(screen: &mut DrawerScreen, t: &Theme, rect: Rect) {
        let due = Instant::now() + std::time::Duration::from_secs(2);
        while screen.pending.is_some() && Instant::now() < due {
            with_cx(t, rect, &mut false, |cx| screen.on_background(cx));
            std::thread::yield_now();
        }
        assert!(screen.pending.is_none(), "widget write must acknowledge");
        draw(screen, t, rect);
    }
    fn tab(screen: &mut DrawerScreen, available: bool, t: &Theme, rect: Rect) {
        let target = screen.tabs[usize::from(available)].rect();
        tap(screen, t, rect, target);
        draw(screen, t, rect);
    }

    #[test]
    fn editor_targets_are_separate_across_displays_and_tabs() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_owned());
        for (w, h, dpi) in crate::ui::fit::touch_screens() {
            let screen = Rect::new(0, 0, w, h);
            let t = Theme::for_dpi(dpi);
            let mut d = DrawerScreen::new(&t, screen, env(&store));
            for available in [false, true] {
                d.available = available;
                d.place(&t);
                let mut targets = vec![d.visibility.hit_rect(), d.tabs[0].hit_rect(), d.tabs[1].hit_rect()];
                assert!(d.visibility_rect.w <= t.mm(140.));
                assert!(!d.entries.is_empty());
                for e in &d.entries {
                    targets.push(e.remove_add.hit_rect());
                    if !available {
                        targets.extend([e.up.rect(), e.down.rect()]);
                        assert_eq!(e.remove_add.hit_rect().right(), e.up.rect().x);
                        assert_eq!(e.up.rect().right(), e.down.rect().x);
                    }
                }
                crate::ui::fit::check_targets(&t, screen, &targets);
            }
        }
    }
    #[test]
    fn selected_available_limits_order_and_visibility_use_confirmed_store() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        let rect = Rect::new(0, 0, 360, 480);
        let t = Theme::for_dpi(167);
        let mut screen = DrawerScreen::new(&t, rect, env(&store));
        draw(&mut screen, &t, rect);
        assert_eq!(screen.confirmed.tiles, DRAWER_TILES);
        assert_eq!(screen.per, 7, "measured portrait unpaged capacity");
        let remove = screen.entries[0].remove_add.rect();
        tap(&mut screen, &t, rect, remove);
        assert_eq!(screen.confirmed.tiles, DRAWER_TILES, "never publish an unacknowledged edit");
        assert!(screen.pending.is_some());
        assert!(screen.on_quit().is_err() && !screen.can_auto_turn() && !screen.can_relayout());
        settle(&mut screen, &t, rect);
        assert_eq!(screen.confirmed.tiles.len(), 3);
        assert!(screen.entries.iter().all(|entry| !entry.remove_add.enabled));
        assert!(!screen.entries[0].up.enabled);
        let config = screen.confirmed.tiles.clone();
        let visibility = screen.visibility_rect;
        tap(&mut screen, &t, rect, visibility);
        settle(&mut screen, &t, rect);
        assert!(!store.settings().drawer_enabled);
        assert_eq!(store.settings().drawer_tiles, config);
        tap(&mut screen, &t, rect, visibility);
        settle(&mut screen, &t, rect);
        assert!(store.settings().drawer_enabled);
        assert_eq!(store.settings().drawer_tiles, config);
        tab(&mut screen, true, &t, rect);
        let add = screen.entries[0].remove_add.rect();
        let candidate = screen.candidates()[0];
        tap(&mut screen, &t, rect, add);
        settle(&mut screen, &t, rect);
        assert!(screen.available, "mutations retain tab");
        assert_eq!(store.settings().drawer_tiles.last(), Some(&candidate));
    }

    #[test]
    fn measured_pagination_reorder_follows_item_and_capabilities_keep_slots() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        let tiles = vec![
            Tile::DarkMode,
            Tile::Orientation,
            Tile::Connections,
            Tile::Refresh,
            Tile::Bluetooth,
            Tile::Sleep,
            Tile::Exit,
            Tile::Report,
            Tile::PageAnimation,
        ];
        store.update_drawer_configuration(true, tiles.clone()).unwrap();
        for (rect, expected) in [(Rect::new(0, 0, 360, 480), 6), (Rect::new(0, 0, 480, 360), 4)] {
            let t = Theme::for_dpi(167);
            let mut screen = DrawerScreen::new(&t, rect, env(&store));
            draw(&mut screen, &t, rect);
            assert_eq!(screen.per, expected);
            assert!(screen.pages.ranges.len() > 1);
            assert_eq!(screen.confirmed.tiles, tiles);
            assert!(screen.visible_count() < tiles.len());
            let adapted = shell::theme(&t, rect);
            for entry in &screen.entries {
                assert!((adapted.px(44.)..=adapted.px(56.)).contains(&entry.rect.h));
                assert_eq!(entry.remove_add.rect().w, adapted.px(44.));
                assert!(entry.rect.bottom() <= screen.pages.list.bottom());
            }
        }
        let rect = Rect::new(0, 0, 480, 360);
        let t = Theme::for_dpi(167);
        let mut screen = DrawerScreen::new(&t, rect, env(&store));
        draw(&mut screen, &t, rect);
        // Independent controls own the entire touch, including a swipe that
        // leaves their target; the collection must not consume its terminal.
        let action = screen.entries[0].remove_add.rect().center();
        let page = screen.pages.collection.displayed;
        with_cx(&t, rect, &mut false, |cx| {
            screen.on_gesture(Gesture::Down(action), cx);
            screen.on_gesture(
                Gesture::Swipe {
                    dir: crate::ui::gesture::Direction::Left,
                    from: action,
                    to: Point::new(action.x - 160, action.y),
                },
                cx,
            );
        });
        assert_eq!(screen.pages.collection.displayed, page, "control swipe cannot paginate");
        assert_eq!(screen.confirmed.tiles, tiles);
        assert!(screen.pending.is_none());
        let moved = screen.confirmed.tiles[screen.per - 1];
        let down = screen.entries.last().unwrap().down.rect();
        tap(&mut screen, &t, rect, down);
        settle(&mut screen, &t, rect);
        assert_eq!(screen.pages.collection.displayed, 2);
        assert!(screen.entries.iter().any(|entry| screen.confirmed.tiles[entry.index] == moved));
        assert!(!screen.available);
        let cfg = store.drawer_configuration();
        store.set_has_bluetooth();
        with_cx(&t, rect, &mut false, |cx| screen.on_background(cx));
        assert_eq!(store.drawer_configuration().tiles, cfg.tiles, "capability changes never save projection");
    }

    #[test]
    fn save_failure_retry_and_legacy_recovery_preserve_context() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        store.update_settings(|s| s.drawer_tiles = DRAWER_TILES.to_vec()).unwrap();
        let rect = Rect::new(0, 0, 360, 480);
        let t = Theme::for_dpi(167);
        let mut screen = DrawerScreen::new(&t, rect, env(&store));
        draw(&mut screen, &t, rect);
        tab(&mut screen, true, &t, rect);
        // Fail before rename by redirecting the authoritative temporary file to a directory.
        let tmp = dir.path().join("settings.json.tmp");
        std::fs::create_dir(&tmp).unwrap();
        let before = store.settings().drawer_tiles;
        let add = screen.entries[0].remove_add.rect();
        tap(&mut screen, &t, rect, add);
        settle(&mut screen, &t, rect);
        assert!(screen.available && screen.error.is_some());
        assert_eq!(screen.confirmed.tiles, before);
        assert_eq!(store.settings().drawer_tiles, before);
        assert!(!screen.indeterminate);
        let mut state = RelayoutState::default();
        screen.relayout_state(&mut state);
        let SettingsScreen::Drawer(resume) = state.settings.pop().unwrap() else {
            panic!("editor snapshot");
        };
        let turned = Rect::new(0, 0, 480, 360);
        let mut rotated = DrawerScreen::restore_resume(&t, turned, env(&store), resume);
        draw(&mut rotated, &t, turned);
        assert_eq!(rotated.error, screen.error);
        assert!(rotated.retry.is_some() && rotated.available);
        assert_eq!(rotated.confirmed.tiles, before);
        assert!(rotated.entries.iter().all(|entry| entry.rect.bottom() <= rotated.pages.list.bottom()));
        std::fs::remove_dir(&tmp).unwrap();
        let retry = rotated.retry_button.rect();
        tap(&mut rotated, &t, turned, retry);
        settle(&mut rotated, &t, turned);
        assert!(rotated.error.is_none() && rotated.available);
        assert_eq!(Store::at(dir.path().to_path_buf()).drawer_configuration().tiles.len(), before.len() + 1);
        let legacy = tempfile::tempdir().unwrap();
        std::fs::write(
            legacy.path().join("settings.json"),
            br#"{"drawer_tiles":["wifi","future",7],"drawer_enabled":false}"#,
        )
        .unwrap();
        let old = Store::at(legacy.path().to_path_buf());
        let mut recovery = DrawerScreen::new(&t, rect, env(&old));
        draw(&mut recovery, &t, rect);
        assert!(recovery.confirmed.compatibility.is_some() && !recovery.can_mutate());
        assert_eq!(recovery.count(), 3);
        assert!(recovery.entries.iter().all(|entry| !entry.remove_add.enabled));
        with_cx(&t, rect, &mut false, |cx| {
            let p = Point::new(340, 20);
            recovery.on_gesture(Gesture::Down(p), cx);
            assert!(matches!(recovery.on_gesture(Gesture::Tap(p), cx), Action::CloseSettings));
        });
    }
}
