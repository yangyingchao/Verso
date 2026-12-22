//! Settings → Updates & downloads: while an update is available, a card
//! offering it; the installed version (tap it five times for developer
//! mode); Check for updates with when it last checked; What's new; the
//! automatic check; Go back to the previous version; and Downloads.
use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::clock::LocalDateTime;
use crate::geom::Rect;
use crate::gfx::{HAlign, Icon, TextRenderer, Weight};
use crate::platform::{RefreshMode, awake};
use crate::screens::downloads::DownloadsScreen;
use crate::screens::update::{GoBackSheet, OfferEvent, OfferSheet, UpdateScreen, WhatsNewSheet};
use crate::screens::{Action, EventCx};
use crate::store::{Settings, Store};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{FILL, INK, INK2, Theme};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::{Button, ButtonKind};
use crate::update::{self, Job, Updates};
use verso_update::Version;
use verso_update::check::{CHECK_EVERY, Offer};

use super::layout::CONTROL_MM;
use super::model::{Page, Row, RowEvent, RowId, Section};
use super::{Env, PageId, join, relabel_due, save};

/// The version line's height.
const VERSION_HEIGHT: f32 = 96.0;

pub(super) fn summary(s: &Settings, store: &Store) -> String {
    let status = store.updates().status();
    if let Some(offer) = status.update() {
        return format!("Verso {} is available", offer.version);
    }
    let check = if !store.updates().available() {
        "updates unavailable in this development build"
    } else if s.check_updates && status.dev {
        "automatic checks disabled for development installs"
    } else if s.check_updates {
        "checks automatically"
    } else {
        "checks when you ask"
    };
    join(&[Some(format!("Verso {}", status.current)), Some(check.into())])
}

/// When something happened, as "2 hours ago".
fn since(at: u64) -> String {
    match (LocalDateTime::at(at), LocalDateTime::at(update::unix_now())) {
        (Some(at), Some(now)) => at.since(now),
        _ => "earlier".into(),
    }
}

pub(super) struct UpdatesPage {
    env: Env,
    updates: Arc<Updates>,
    status: update::Status,
    /// The installed version and the previous one, while "Go back" can
    /// restore it.
    go_back: Option<(Version, Version)>,
    /// The card's Update button, and a press on the rest of the card.
    update: Button,
    card_press: Press,
    /// Taps on the version line: five in a row turn developer mode on or
    /// off (more access in Wi-Fi transfer's Files).
    version_press: Press,
    check_press: Press,
    version_taps: (u8, Instant),
    offer: Option<OfferSheet>,
    go_back_sheet: Option<GoBackSheet>,
    whats_new_sheet: Option<WhatsNewSheet>,
    /// When "Checked …" next changes. Stored, not worked out from now in
    /// `deadline`: a deadline recomputed on every call never comes due.
    relabel_at: Cell<Option<Instant>>,
}

impl UpdatesPage {
    pub(super) fn new(env: Env) -> Self {
        let updates = env.store.updates();
        Self {
            status: updates.status(),
            go_back: updates.previous(),
            updates,
            env,
            update: Button::new("Update", ButtonKind::Primary),
            card_press: Press::default(),
            version_press: Press::default(),
            check_press: Press::default(),
            version_taps: (0, Instant::now()),
            offer: None,
            go_back_sheet: None,
            whats_new_sheet: None,
            relabel_at: Cell::new(None),
        }
    }

    /// "Checked today at 14:02" becomes "yesterday" at midnight: the next
    /// whole minute of the clock, while the page shows when it checked.
    fn schedule_relabel(&self) {
        let state = &self.status.state;
        self.relabel_at.set(state.checked.or(state.attempted).map(|_| relabel_due(0, update::unix_now())));
    }

    fn refresh(&mut self) {
        self.status = self.updates.status();
        self.go_back = self.updates.previous();
    }

    /// The card's parts at `rect`: the card, its title and sub line, and
    /// the Update button on the right.
    fn card(&self, t: &Theme, text: &mut TextRenderer, rect: Rect, offer: &Offer) -> Card {
        let (pad_x, pad_y, gap_x) = (t.mm(3.0), t.mm(2.2), t.mm(3.0));
        let button_h = t.mm(CONTROL_MM);
        let widest = text.width("Update", t.button).ceil() as i32 + t.mm(8.0);
        let button_w = widest.min((rect.w - 2 * pad_x) / 2);
        let text_w = (rect.w - 2 * pad_x - button_w - gap_x).max(0);
        let title = format!("Verso {} is available", offer.version);
        let mut sub = format!("{} download", update::file_size(offer.download));
        if self.status.state.is_skipped(&offer.version) {
            sub.push_str(" · Skipped");
        } else if let Some(at) = self.status.state.checked {
            sub.push_str(&format!(" · Checked {}", since(at)));
        }
        let title_h = text.measure(&title, t.button, Some(text_w as f32)).1.ceil() as i32;
        let sub_h = text.measure(&sub, t.small.gray(INK2), Some(text_w as f32)).1.ceil() as i32;
        let text_gap = t.mm(0.6);
        let text_h = title_h + text_gap + sub_h;
        let card = Rect { h: text_h.max(button_h) + 2 * pad_y, ..rect };
        let (x, y) = (card.x + pad_x, card.y + (card.h - text_h) / 2);
        Card {
            card,
            title_rect: Rect::new(x, y, text_w, title_h),
            sub_rect: Rect::new(x, y + title_h + text_gap, text_w, sub_h),
            button: Rect::new(card.right() - pad_x - button_w, card.y + (card.h - button_h) / 2, button_w, button_h),
            title,
            sub,
        }
    }

    /// Five taps on the version, each within 1.5 s of the last. Leaving
    /// developer mode turns off what its screen turned on: no switch is
    /// left for it.
    fn tap_version(&mut self, cx: &mut EventCx) {
        let (count, last) = self.version_taps;
        let count = if cx.now.duration_since(last) < Duration::from_millis(1500) { count + 1 } else { 1 };
        self.version_taps = (count, cx.now);
        if count < 5 {
            return;
        }
        self.version_taps.0 = 0;
        let store = &self.env.store;
        let developer = !store.settings().developer;
        if !save(store, cx, "settings", |s| s.developer = developer) {
            return;
        }
        let text = if developer { "Developer mode on" } else { "Developer mode off" };
        if !developer
            && awake::kept_awake().unwrap_or(false)
            && let Err(e) = awake::keep_awake(false)
        {
            log::error!("turning off keep-awake: {e:#}");
            cx.toast(
                format!("Developer mode off. Restart the {} to let it sleep.", crate::platform::device_name()),
                None,
            );
            return;
        }
        cx.toast(text, None);
    }

    fn open_offer(&mut self, cx: &EventCx) {
        if let Some(offer) = self.status.update() {
            self.offer = Some(OfferSheet::new(cx.theme, cx.screen, offer.clone()));
        }
    }

    #[cfg(test)]
    pub(super) fn set_status(&mut self, status: update::Status, go_back: Option<(Version, Version)>) {
        (self.status, self.go_back) = (status, go_back);
    }
}

struct Card {
    card: Rect,
    title_rect: Rect,
    sub_rect: Rect,
    button: Rect,
    title: String,
    sub: String,
}

impl Page for UpdatesPage {
    fn id(&self) -> PageId {
        PageId::Updates
    }

    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"version":self.status.current.to_string(),"build":env!("VERSO_GIT_COMMIT"),"checking":self.status.checking,"service_available":self.updates.available(),"rollback":self.go_back.as_ref().map(|(_,p)|p.to_string())})
    }

    fn sections(&self) -> Vec<Section> {
        self.schedule_relabel();
        let mut sections = Vec::new();
        let available = self.status.update().is_some();
        if available {
            sections.push(Section::new(vec![Row::custom("update_card", "Update").search("Install update")]));
        }
        let mut rows = vec![Row::custom("version", "Version").keywords(&["about", "build"])];
        rows.push(
            Row::custom("check", "Check for updates")
                .keywords(&["upgrade", "new version"])
                .enabled(!self.status.checking && self.updates.available()),
        );
        rows.push(Row::text(
            "check_note",
            if self.updates.available() {
                self.status.note(since)
            } else {
                format!(
                    "Updates are unavailable in this development build. Your preference is saved.{}",
                    self.status.problem.as_ref().map(|e| format!(" {}", e.plain())).unwrap_or_default()
                )
            },
        ));
        sections.push(Section::new(rows));
        let every = format!("Every {} hours, at start or wake with Wi-Fi on.", CHECK_EVERY / 3600);
        let on = self.env.store.settings().check_updates;
        let auto = if !on {
            "Off. Verso checks only when you ask.".to_owned()
        } else if self.status.dev {
            "Automatic checks are disabled for development installs.".to_owned()
        } else {
            every
        };
        let mut preference =
            Row::switch("auto_check", "Check automatically", on).search("Check for updates automatically");
        if self.updates.available() {
            preference = preference.note(auto);
        }
        sections.push(Section::new(vec![preference]));
        let mut links = vec![Row::link("whats_new", "What’s new").keywords(&["release notes", "changes"])];
        if let Some((_, previous)) = &self.go_back {
            links.push(Row::link("go_back", format!("Go back to previous version · {previous}")).keywords(&[
                "downgrade",
                "rollback",
                "previous version",
            ]));
        }

        sections.push(Section::labelled("Release information", links));
        sections
    }

    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        match (id, event) {
            ("check", RowEvent::Tap) => {
                self.updates.check_now(&self.env.waker);
                self.refresh();
            }
            ("whats_new", RowEvent::Tap) => {
                self.whats_new_sheet = Some(WhatsNewSheet::for_version(cx.theme, cx.screen, &update::app_version()));
            }
            ("auto_check", RowEvent::Switch(on)) => {
                save(&self.env.store, cx, "update checks", |s| s.check_updates = on);
            }
            ("go_back", RowEvent::Tap) => {
                if let Some((current, previous)) = &self.go_back {
                    self.go_back_sheet = Some(GoBackSheet::new(cx.theme, cx.screen, current, previous));
                }
            }
            ("downloads", RowEvent::Tap) => {
                let (store, waker) = (self.env.store.clone(), self.env.waker.clone());
                return Action::Push(Box::new(DownloadsScreen::new(cx.theme, cx.screen, store, waker)));
            }
            _ => {}
        }
        Action::None
    }

    fn custom_height(&self, id: RowId, w: i32, t: &Theme, text: &mut TextRenderer) -> i32 {
        match (id, self.status.update()) {
            ("update_card", Some(offer)) => self.card(t, text, Rect::new(0, 0, w, 0), offer).card.h,
            ("check", _) => t.px(44.),
            _ => t.px(VERSION_HEIGHT),
        }
    }

    fn draw_custom(&mut self, id: RowId, rect: Rect, cx: &mut DrawCx) {
        let t = cx.theme;
        match (id, self.status.update().cloned()) {
            ("update_card", Some(offer)) => {
                let card = self.card(t, cx.text, rect, &offer);
                if self.card_press.is_down() {
                    cx.canvas.fill_rounded_rect(card.card, t.radius, FILL);
                    cx.hint(card.card, RefreshMode::Fast);
                }
                cx.canvas.stroke_rounded_rect(card.card, t.radius, t.border as f32, INK);
                cx.paragraph(&card.title, t.button.gray(INK), card.title_rect, HAlign::Left);
                cx.paragraph(&card.sub, t.small.gray(INK2), card.sub_rect, HAlign::Left);
                self.update.place(card.button, t);
                self.update.draw(cx);
            }
            ("check", _) => {
                let fg = if self.status.checking || !self.updates.available() { INK2 } else { INK };
                if self.check_press.is_down() {
                    cx.fill(rect, FILL);
                }
                cx.icon(Icon::Refresh, Rect::new(rect.x, rect.y, t.px(18.), rect.h), t.px(18.), fg);
                cx.line(
                    "Check for updates",
                    t.body.gray(fg),
                    Rect { x: rect.x + t.px(30.), w: rect.w - t.px(30.), ..rect },
                    HAlign::Left,
                );
            }
            _ => {
                // Canonical centered 32px group heading and 64px version block.
                cx.line("Verso", t.section, Rect { y: rect.y + t.px(12.), h: t.px(16.), ..rect }, HAlign::Center);
                cx.line(
                    &format!("Version {}", self.status.current),
                    t.body.size(t.px_f32(22.)).weight(Weight::SemiBold).leading(26. / 22.),
                    Rect { y: rect.y + t.px(40.), h: t.px(26.), ..rect },
                    HAlign::Center,
                );
                cx.line(
                    &format!("Build {}", env!("VERSO_GIT_COMMIT")),
                    t.small.leading(1.5).gray(INK2),
                    Rect { y: rect.y + t.px(70.), h: t.px(18.), ..rect },
                    HAlign::Center,
                );
            }
        }
    }

    fn custom_pressed(&self) -> u32 {
        u32::from(self.card_press.is_down()) | u32::from(self.update.is_pressed()) << 1
    }

    /// The download checks again anyway, so the card offers the update
    /// rather than checking.
    fn custom_gesture(&mut self, id: RowId, rect: Rect, g: &Gesture, cx: &mut EventCx) -> Action {
        if id == "check" {
            if self.updates.available()
                && !self.status.checking
                && self.check_press.on_gesture(g, rect) == Some(PressEvent::Tap)
            {
                self.updates.check_now(&self.env.waker);
                self.refresh();
            }
            return Action::None;
        }
        if id == "version" {
            if self.version_press.on_gesture(g, rect) == Some(PressEvent::Tap) {
                self.tap_version(cx);
            }
            return Action::None;
        }
        if id != "update_card" {
            return Action::None;
        }
        let body = Rect { w: (self.update.rect().x - rect.x).max(0), ..rect };
        let tapped = self.update.on_gesture(g);
        if tapped || self.card_press.on_gesture(g, body) == Some(PressEvent::Tap) {
            self.open_offer(cx);
        }
        Action::None
    }

    fn has_overlay(&self) -> bool {
        self.offer.is_some() || self.go_back_sheet.is_some() || self.whats_new_sheet.is_some()
    }

    fn draw_overlay(&mut self, cx: &mut DrawCx) {
        if let Some(offer) = &mut self.offer {
            offer.draw(cx);
        }
        if let Some(sheet) = &mut self.go_back_sheet {
            sheet.draw(cx);
        }
        if let Some(sheet) = &mut self.whats_new_sheet {
            sheet.draw(cx);
        }
    }

    /// The open sheet's notes turn, as a swipe would turn them.
    fn overlay_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) {
        let turned = match (&mut self.whats_new_sheet, &mut self.go_back_sheet, &mut self.offer) {
            (Some(sheet), _, _) => sheet.on_key(key),
            (None, Some(sheet), _) => {
                sheet.key(key, cx);
                true
            }
            (None, None, Some(offer)) => offer.on_key(key),
            (None, None, None) => false,
        };
        if turned {
            cx.redraw();
        }
    }

    fn overlay_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Action {
        if let Some(sheet) = &mut self.whats_new_sheet {
            if sheet.gesture(g, cx, self.env.store.settings().pagination_swipe) {
                self.whats_new_sheet = None;
            }
            return Action::None;
        }
        if let Some(sheet) = &mut self.go_back_sheet {
            if sheet.on_gesture(g, cx, self.env.store.settings().pagination_swipe) == Some(false) {
                self.go_back_sheet = None;
            }
            return Action::None;
        }
        if let Some(offer) = &mut self.offer
            && let Some(event) = offer.on_gesture(g, cx, self.env.store.settings().pagination_swipe)
        {
            let offer = self.offer.take().expect("open");
            offer.apply(&event, &self.updates);
            self.refresh();
            if event == OfferEvent::Update {
                let (updates, waker) = (self.updates.clone(), self.env.waker.clone());
                let job = Job::Update(offer.offer.version.clone());
                return Action::Push(Box::new(UpdateScreen::new(cx.theme, cx.screen, updates, waker, job, cx)));
            }
        }
        Action::None
    }

    fn on_text_input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) -> bool {
        if let Some(s) = &mut self.go_back_sheet {
            if s.input(input, cx) {
                self.go_back_sheet = None;
            }
            cx.redraw();
            return true;
        }
        if let Some(s) = &mut self.whats_new_sheet {
            s.input(input, cx);
            cx.redraw();
            return true;
        }
        if let Some(s) = &mut self.offer {
            if s.input(input, cx) {
                let s = self.offer.take().expect("open offer");
                s.apply(&OfferEvent::Close, &self.updates);
                self.refresh();
            }
            cx.redraw();
            return true;
        }
        false
    }

    /// The update check finished.
    fn on_background(&mut self, cx: &mut EventCx) {
        if self.updates.revision() != self.status.revision {
            self.refresh();
            cx.redraw();
        }
    }

    /// Back from updating or Downloads.
    fn on_return(&mut self, _cx: &mut EventCx) {
        self.refresh();
    }

    fn deadline(&self) -> Option<Instant> {
        [
            self.relabel_at.get(),
            self.offer.as_ref().and_then(|s| s.deadline()),
            self.go_back_sheet.as_ref().and_then(|s| s.deadline()),
            self.whats_new_sheet.as_ref().and_then(|s| s.deadline()),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        self.schedule_relabel();
        if let Some(s) = &mut self.offer {
            s.tick(cx);
        }
        if let Some(s) = &mut self.go_back_sheet {
            s.tick(cx);
        }
        if let Some(s) = &mut self.whats_new_sheet {
            s.tick(cx);
        }
        cx.redraw();
        Action::None
    }

    fn has_pending_work(&self) -> bool {
        self.go_back_sheet.as_ref().is_some_and(|s| s.exit().is_some())
    }

    /// "Going back…" is on screen: the launcher does the rest.
    fn run_pending_work(&mut self, _cx: &mut EventCx) -> Action {
        self.go_back_sheet.as_ref().and_then(GoBackSheet::exit).unwrap_or(Action::None)
    }

    fn exit_refused(&mut self) {
        self.go_back_sheet = None;
        self.whats_new_sheet = None;
    }

    /// Scripted screenshots wait for a running check.
    fn busy(&self) -> bool {
        self.status.checking
    }
}

#[cfg(test)]
mod tests {
    use super::super::advanced::AdvancedPage;
    use super::super::screen::SettingsPage;
    use super::super::screen::tests::{draw, env, tap};
    use super::super::tests::offer;
    use super::*;
    use crate::screens::Screen;

    /// The card heads the page while an update is available and offers it;
    /// without one, Check for updates checks, and What's new and Go back
    /// open their sheets, which hold a turn of the screen.
    #[test]
    fn update_card_and_buttons() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        let mut page = SettingsPage::new(&t, screen, store.clone(), UpdatesPage::new(env(&store)));
        let mut status = store.updates().status();
        status.state.available = Some(offer());
        let go_back = Some(("0.2.0".parse().unwrap(), "0.1.0".parse().unwrap()));
        page.page.set_status(status.clone(), go_back);
        draw(&mut page, &t, screen);
        let card = page.control("update_card");
        assert!(card.y >= super::super::shell::theme(&t, screen).top_bar, "the card heads the page");
        assert!(page.row_ids().contains(&"check"), "manual check remains a separate action");
        tap(&mut page, &t, screen, Rect { w: t.mm(10.0), ..card });
        assert!(page.page.offer.is_some() && !page.can_auto_turn());
        page.page.offer = None;
        let update = page.page.update.rect();
        tap(&mut page, &t, screen, update);
        assert!(page.page.offer.is_some());
        page.page.offer = None;

        status.state.available = None;
        page.page.status = status;
        draw(&mut page, &t, screen);
        let check = page.control("check");
        assert!(!page.page.updates.available());
        let rows = page.page.sections().into_iter().flat_map(|s| s.rows).collect::<Vec<_>>();
        assert!(!rows.iter().find(|r| r.id == "check").unwrap().enabled);
        assert!(
            rows.iter().find(|r| r.id == "check_note").unwrap().note.as_deref().unwrap().contains("development build")
        );
        assert!(rows.iter().find(|r| r.id == "auto_check").unwrap().note.is_none());
        assert!(
            rows.iter()
                .find(|r| r.id == "check_note")
                .unwrap()
                .note
                .as_deref()
                .unwrap()
                .contains("preference is saved")
        );
        assert!(summary(&store.settings(), &store).contains("unavailable"));
        assert_eq!(check.y, page.control("version").bottom(), "manual check follows the complete version block");
        super::super::screen::tests::with_cx(&t, screen, &mut false, |cx| {
            page.page.on_row("whats_new", RowEvent::Tap, cx);
        });
        assert!(page.page.whats_new_sheet.is_some() && !page.can_auto_turn());
        page.page.whats_new_sheet = None;
        super::super::screen::tests::with_cx(&t, screen, &mut false, |cx| {
            page.page.on_row("go_back", RowEvent::Tap, cx);
        });
        assert!(page.page.go_back_sheet.is_some());
        page.exit_refused();
        assert!(page.page.go_back_sheet.is_none() && page.can_auto_turn());
    }

    /// Five taps on the version turn developer mode off, and the Developer
    /// screen's keep-awake with it; Advanced links to that screen only in
    /// developer mode.
    #[test]
    fn five_taps_on_the_version_switch_developer_mode() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        store.update_settings(|s| s.developer = true).unwrap();
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1264, 1680));
        let mut advanced = SettingsPage::new(&t, screen, store.clone(), AdvancedPage::new(store.clone()));
        draw(&mut advanced, &t, screen);
        let link = advanced.control("developer");
        let (Action::Push(mut developer), _) = tap(&mut advanced, &t, screen, link) else { panic!("no Developer") };
        // Its switch, below the top bar: keep awake.
        draw(developer.as_mut(), &t, screen);
        let x = screen.w - t.margin - t.mm(5.0);
        let y = t.top_bar + t.margin + t.mm(6.0);
        assert!(matches!(tap(developer.as_mut(), &t, screen, Rect::new(x, y, 1, 1)).0, Action::None));
        assert!(awake::kept_awake().unwrap());
        let mut updates = SettingsPage::new(&t, screen, store.clone(), UpdatesPage::new(env(&store)));
        draw(&mut updates, &t, screen);
        let version = updates.control("version");
        for _ in 0..5 {
            tap(&mut updates, &t, screen, version);
        }
        assert!(!store.settings().developer && !awake::kept_awake().unwrap());
        assert!(!advanced.row_ids().contains(&"developer"));
    }
    #[test]
    fn offer_page_editor_receives_settings_host_input_and_dismissal() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1080, 1440));
        let mut owner = UpdatesPage::new(env(&store));
        let mut value = offer();
        value.notes = "A release note paragraph that wraps across several lines.\n\n".repeat(40);
        owner.offer = Some(OfferSheet::new(&t, screen, value));
        let mut page = SettingsPage::new(&t, screen, store, owner);
        draw(&mut page, &t, screen);
        let (state, _) = page.page.offer.as_ref().unwrap().test_notes();
        let rect = |v: &serde_json::Value| {
            Rect::new(
                v["x"].as_i64().unwrap() as i32,
                v["y"].as_i64().unwrap() as i32,
                v["w"].as_i64().unwrap() as i32,
                v["h"].as_i64().unwrap() as i32,
            )
        };
        tap(&mut page, &t, screen, rect(&state["counter"]));
        draw(&mut page, &t, screen);
        let (state, field) = page.page.offer.as_ref().unwrap().test_notes();
        assert_eq!(state["expanded"], true);
        tap(&mut page, &t, screen, field);
        draw(&mut page, &t, screen);
        super::super::screen::tests::with_cx(&t, screen, &mut false, |cx| {
            for input in [
                crate::platform::TextInput::Clear,
                crate::platform::TextInput::Insert("2".into()),
                crate::platform::TextInput::Submit,
            ] {
                assert!(page.on_text_input(&input, cx));
            }
        });
        draw(&mut page, &t, screen);
        assert_eq!(page.page.offer.as_ref().unwrap().test_notes().0["page"], 2);
        super::super::screen::tests::with_cx(&t, screen, &mut false, |cx| {
            page.on_text_input(&crate::platform::TextInput::Dismiss, cx);
        });
        assert!(page.page.offer.is_some(), "first Dismiss collapses child pagination");
        super::super::screen::tests::with_cx(&t, screen, &mut false, |cx| {
            page.on_text_input(&crate::platform::TextInput::Dismiss, cx);
        });
        assert!(page.page.offer.is_none(), "second Dismiss means Later");
    }
}
