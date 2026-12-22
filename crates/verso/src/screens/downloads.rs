//! Optional modules reuse the native Updates catalog/staging owner. Whole module
//! rows use the shared Settings shell and Universal Pagination; checks and
//! dictionary packs retain their independent native services.
use crate::geom::Rect;
use crate::gfx::{HAlign, Icon};
use crate::platform::Waker;
use crate::screens::dictionaries::confirm::Confirmation;
use crate::screens::get_dictionaries::GetDictionaries;
use crate::screens::settings::{pagination, shell};
use crate::screens::update::UpdateScreen;
use crate::screens::{Action, EventCx, Screen};
use crate::store::Store;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, INK2, RULE, Theme};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::{Button, ButtonKind};
use crate::update::{Job, Status, Updates, file_size};
use std::sync::Arc;
use verso_update::check::{Module, ModuleState};

fn row_note(module: &Module, state: ModuleState, status: &Status) -> String {
    match state {
        ModuleState::Installed => "Installed".into(),
        ModuleState::Available => format!("Available · {}", file_size(module.download)),
        ModuleState::UpdateFirst => module
            .min_app
            .as_ref()
            .into_iter()
            .chain(status.update().map(|offer| &offer.version))
            .max()
            .map_or_else(|| "Update Verso before installing".into(), |version| format!("Requires Verso {version}")),
    }
}
fn module_name(module: &Module) -> &str {
    [&module.name, &module.description].into_iter().find(|s| !s.is_empty()).unwrap_or(&module.id)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadsResume {
    pub page: usize,
}

pub struct DownloadsScreen {
    top: shell::Header,
    store: Store,
    updates: Arc<Updates>,
    waker: Waker,
    screen: Rect,
    status: Status,
    dict_row: Rect,
    dict_press: Press,
    check_row: Rect,
    check_press: Press,
    status_rect: Rect,
    rows: Vec<(Module, ModuleState)>,
    buttons: Vec<Button>,
    row_rects: Vec<Rect>,
    pages: pagination::Pages,
    sheet: Option<ModuleSheet>,
    guidance: Rect,
    modules_heading: Rect,
    dictionaries_heading: Rect,
    restored_page: Option<usize>,
}
impl DownloadsScreen {
    pub fn new(base: &Theme, screen: Rect, store: Store, waker: Waker) -> Self {
        Self::create(base, screen, store, waker, true)
    }
    pub fn restore(base: &Theme, screen: Rect, store: Store, waker: Waker, resume: DownloadsResume) -> Self {
        let mut this = Self::create(base, screen, store, waker, false);
        this.restored_page = Some(resume.page);
        this
    }
    fn create(base: &Theme, screen: Rect, store: Store, waker: Waker, check: bool) -> Self {
        let t = shell::theme(base, screen);
        let updates = store.updates();
        // Retain the incumbent refresh-on-entry as well as explicit Check.
        if check {
            updates.check_now(&waker);
        }
        let mut this = Self {
            top: shell::Header::new("Downloads", false, screen, &t),
            store,
            status: updates.status(),
            updates,
            waker,
            screen,
            dict_row: Rect::default(),
            dict_press: Press::default(),
            check_row: Rect::default(),
            check_press: Press::default(),
            status_rect: Rect::default(),
            rows: Vec::new(),
            buttons: Vec::new(),
            row_rects: Vec::new(),
            pages: pagination::Pages::new(0x444f574e),
            sheet: None,
            guidance: Rect::default(),
            modules_heading: Rect::default(),
            dictionaries_heading: Rect::default(),
            restored_page: None,
        };
        this.reload();
        this
    }
    fn reload(&mut self) {
        self.status = self.updates.status();
        self.rows = self.updates.modules();
        self.buttons = self
            .rows
            .iter()
            .map(|(_, state)| {
                Button::control(
                    if *state == ModuleState::Installed { "Remove" } else { "Install" },
                    ButtonKind::Secondary,
                )
            })
            .collect();
        self.row_rects = vec![Rect::default(); self.rows.len()];
    }
    fn note_text(&self) -> String {
        if !self.updates.available() {
            return format!(
                "Downloads are unavailable in this development build.{}",
                self.status.problem.as_ref().map(|e| format!(" {}", e.plain())).unwrap_or_default()
            );
        }
        if self.status.checking {
            return "Checking for downloads…".into();
        }
        if let Some(problem) = &self.status.problem {
            return problem.plain();
        }
        if let Some(error) = &self.status.state.error {
            return error.clone();
        }
        if self.status.update().is_some() {
            return "Update Verso before installing modules from the newest release.".into();
        }
        String::new()
    }
    fn layout(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let r = Rect::new(
            self.screen.x + t.px(16.),
            self.screen.y + t.px(44.),
            self.screen.w - t.px(32.),
            self.screen.h - t.px(44.),
        );
        self.check_row = Rect { h: t.px(44.), ..r };
        let status = self.note_text();
        let h = if status.is_empty() {
            0
        } else {
            cx.text.measure(&status, t.small, Some(r.w as f32)).1.ceil() as i32 + t.px(8.)
        };
        self.status_rect = Rect { y: self.check_row.bottom(), h, ..r };
        let show_modules = !self.rows.is_empty() || self.updates.available();
        self.modules_heading = Rect::new(r.x, self.status_rect.bottom(), r.w, if show_modules { t.px(32.) } else { 0 });
        let top = self.modules_heading.bottom();
        let note = "Optional modules need a Verso restart.";
        let note_h = cx.text.measure(note, t.small, Some(r.w as f32)).1.ceil() as i32 + t.px(12.);
        let note_h = if self.rows.is_empty() { 0 } else { note_h };
        self.guidance = Rect::new(r.x, r.bottom() - t.px(76.) - note_h, r.w, note_h);
        self.dictionaries_heading = Rect::new(r.x, self.guidance.bottom(), r.w, t.px(32.));
        self.dict_row = Rect::new(r.x, self.dictionaries_heading.bottom(), r.w, t.px(44.));
        let area = Rect::new(r.x, top, r.w, (self.guidance.y - top).max(0));
        let heights: Vec<i32> = self
            .rows
            .iter()
            .map(|(m, state)| {
                let w = (r.w - t.px(90.)).max(1);
                let name = cx.text.measure(module_name(m), t.body, Some(w as f32)).1.ceil() as i32;
                let note = cx.text.measure(&row_note(m, *state, &self.status), t.small, Some(w as f32)).1.ceil() as i32;
                t.px(64.).max(name + note + t.px(12.))
            })
            .collect();
        let ranges = |capacity: i32| {
            let mut ranges = Vec::new();
            let mut first = 0;
            let mut used = 0;
            for (i, h) in heights.iter().enumerate() {
                if used > 0 && used + h > capacity {
                    ranges.push(first..i);
                    first = i;
                    used = 0;
                }
                used += h;
            }
            ranges.push(first..heights.len());
            ranges
        };
        let mut groups = ranges(area.h);
        if groups.len() > 1 {
            groups = ranges((area.h - t.px(44.)).max(0));
        }
        self.pages.count_keep_page(area, groups.len(), self.status.revision, t);
        self.pages.ranges = groups;
        self.pages.heights = heights;
        if let Some(page) = self.restored_page.take() {
            self.pages.show_first(page.saturating_sub(1).min(self.pages.ranges.len() - 1));
        }
        let mut y = top;
        for i in self.visible() {
            let h = self.pages.heights[i];
            self.row_rects[i] = Rect::new(r.x, y, r.w, h);
            let b = Rect::new(r.right() - t.px(80.), y + (h - t.px(44.)) / 2, t.px(80.), t.px(44.));
            self.buttons[i].place(b, t);
            self.buttons[i].enabled = self.rows[i].1 != ModuleState::UpdateFirst && self.updates.available();
            y += h;
        }
        if self.pages.ranges.len() == 1 {
            let empty_h = if self.rows.is_empty() && self.updates.available() {
                cx.text.measure("No optional modules in the current catalog.", t.body, Some(r.w as f32)).1.ceil() as i32
                    + t.px(8.)
            } else {
                0
            };
            self.guidance.y = y + empty_h + if self.rows.is_empty() { 0 } else { t.px(3.) };
            self.dictionaries_heading.y = self.guidance.bottom();
            self.dict_row.y = self.dictionaries_heading.bottom();
        }
    }
    fn visible(&self) -> std::ops::Range<usize> {
        self.pages.ranges[self.pages.collection.displayed - 1].clone()
    }
}
impl Screen for DownloadsScreen {
    fn settings_layer(&self) -> crate::screens::SettingsLayer {
        crate::screens::SettingsLayer::Page
    }
    fn relayout_state(&self, state: &mut crate::screens::RelayoutState) {
        state.settings.push(crate::screens::settings::SettingsScreen::Downloads(DownloadsResume {
            page: self.pages.collection.displayed,
        }));
    }
    fn name(&self) -> &'static str {
        "Downloads"
    }
    fn draw(&mut self, cx: &mut DrawCx) {
        let t = shell::theme(cx.theme, self.screen);
        let mut hints = Vec::new();
        let mut cx = DrawCx::new(cx.canvas, cx.text, cx.icons, &t, &mut hints);
        self.layout(&mut cx);
        self.top.draw(&mut cx);
        if self.modules_heading.h > 0 {
            shell::heading("Optional modules", self.modules_heading, &mut cx);
        }
        shell::heading("Dictionaries", self.dictionaries_heading, &mut cx);
        let fg = if self.status.checking || !self.updates.available() { INK2 } else { INK };
        if self.check_press.is_down() {
            shell::mark(self.check_row, &mut cx);
        }
        cx.icon(Icon::Refresh, Rect::new(self.check_row.x, self.check_row.y, t.px(18.), t.px(44.)), t.px(18.), fg);
        cx.line(
            "Check for downloads",
            t.body.gray(fg),
            Rect { x: self.check_row.x + t.px(30.), w: self.check_row.w - t.px(30.), ..self.check_row },
            HAlign::Left,
        );
        cx.paragraph(&self.note_text(), t.small.gray(INK2), self.status_rect, HAlign::Left);
        for i in self.visible() {
            let r = self.row_rects[i];
            let (module, state) = &self.rows[i];
            let w = r.w - t.px(92.);
            let name_h = cx.text.measure(module_name(module), t.body, Some(w as f32)).1.ceil() as i32;
            cx.paragraph(module_name(module), t.body, Rect::new(r.x, r.y + t.px(6.), w, name_h), HAlign::Left);
            cx.paragraph(
                &row_note(module, *state, &self.status),
                t.small.gray(INK2),
                Rect::new(r.x, r.y + t.px(6.) + name_h, w, r.h - name_h - t.px(6.)),
                HAlign::Left,
            );
            if *state != ModuleState::UpdateFirst {
                self.buttons[i].draw(&mut cx);
            }
            cx.hline(r.bottom(), r.x, r.right(), t.hairline, RULE);
        }
        if self.rows.is_empty() && self.updates.available() {
            cx.paragraph(
                "No optional modules in the current catalog.",
                t.body.gray(INK2),
                Rect { h: self.guidance.y - self.pages.list.y, ..self.pages.list },
                HAlign::Left,
            );
        }
        self.pages.draw(self.screen, &mut cx);
        if !self.rows.is_empty() {
            cx.paragraph("Optional modules need a Verso restart.", t.small.gray(INK2), self.guidance, HAlign::Left);
        }
        if self.dict_press.is_down() {
            shell::mark(self.dict_row, &mut cx);
        }
        cx.line("Get dictionaries", t.body, self.dict_row, HAlign::Left);
        cx.icon(
            Icon::ChevronRight,
            Rect::new(self.dict_row.right() - t.px(18.), self.dict_row.y, t.px(18.), self.dict_row.h),
            t.px(18.),
            INK2,
        );
        if let Some(sheet) = &mut self.sheet {
            sheet.draw(&mut cx);
        }
    }
    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        cx.redraw();
        let t = shell::theme(cx.theme, self.screen);
        let mut local = EventCx {
            theme: &t,
            screen: cx.screen,
            now: cx.now,
            battery: cx.battery,
            dark: cx.dark,
            toast: cx.toast,
            forced: cx.forced,
            needs_redraw: cx.needs_redraw,
            swipe: cx.swipe,
        };
        if let Some(sheet) = &mut self.sheet {
            match sheet.on_gesture(&g, &mut local, self.store.settings().pagination_swipe) {
                Some(true) => {
                    let job = sheet.job();
                    self.sheet = None;
                    return Action::Push(Box::new(UpdateScreen::new(
                        &t,
                        self.screen,
                        self.updates.clone(),
                        self.waker.clone(),
                        job,
                        &local,
                    )));
                }
                Some(false) => self.sheet = None,
                None => {}
            }
            return Action::None;
        }
        if self.pages.active() {
            self.pages.gesture(&g, self.screen, self.store.settings().pagination_swipe, &mut local);
            return Action::None;
        }
        if let Some(action) = self.top.on_gesture(&g) {
            return action;
        }
        if self.updates.available()
            && !self.status.checking
            && self.check_press.on_gesture(&g, self.check_row) == Some(PressEvent::Tap)
        {
            self.updates.check_now(&self.waker);
            self.reload();
            return Action::None;
        }
        if self.dict_press.on_gesture(&g, self.dict_row) == Some(PressEvent::Tap) {
            return Action::Push(Box::new(GetDictionaries::new(
                &t,
                self.screen,
                self.store.clone(),
                self.waker.clone(),
            )));
        }
        for i in self.visible() {
            if self.rows[i].1 != ModuleState::UpdateFirst && self.buttons[i].on_gesture(&g) {
                self.sheet = Some(ModuleSheet::new(
                    &t,
                    self.screen,
                    self.rows[i].0.clone(),
                    self.rows[i].1 == ModuleState::Installed,
                ));
                return Action::None;
            }
        }
        self.pages.gesture(&g, self.screen, self.store.settings().pagination_swipe, &mut local);
        Action::None
    }
    fn on_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) -> Action {
        if let Some(sheet) = &mut self.sheet {
            sheet.key(key, cx);
        } else {
            self.pages.key(key);
            cx.redraw();
        }
        Action::None
    }
    fn on_text_input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) -> bool {
        if let Some(sheet) = &mut self.sheet {
            if sheet.input(input, cx) {
                self.sheet = None;
            }
            return true;
        }
        if self.pages.active() {
            self.pages.text(input, cx);
            true
        } else {
            false
        }
    }
    fn deadline(&self) -> Option<std::time::Instant> {
        [self.pages.deadline(), self.sheet.as_ref().and_then(|s| s.deadline())].into_iter().flatten().min()
    }
    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if let Some(sheet) = &mut self.sheet {
            sheet.tick(cx);
        }
        if self.pages.tick(cx.now) {
            cx.redraw();
        }
        Action::None
    }
    fn can_relayout(&self) -> bool {
        self.can_auto_turn()
    }
    fn can_auto_turn(&self) -> bool {
        self.sheet.is_none() && !self.pages.active()
    }
    fn on_return(&mut self, cx: &mut EventCx) {
        self.reload();
        cx.redraw();
    }
    fn on_background(&mut self, cx: &mut EventCx) {
        if self.updates.revision() != self.status.revision {
            self.reload();
            cx.redraw();
        }
    }
    fn busy(&self) -> bool {
        self.status.checking
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"screen":"downloads","check":shell::rect_json(self.check_row),"get_dictionaries":shell::rect_json(self.dict_row),"pagination":self.pages.capture(),"checking":self.status.checking,"service_available":self.updates.available(),"status":self.note_text(),"confirmation":self.sheet.as_ref().map(|s| s.decision.capture()),"modules_heading":shell::rect_json(self.modules_heading),"restart_guidance":shell::rect_json(self.guidance),"modules":self.visible().map(|i|serde_json::json!({"id":self.rows[i].0.id,"name":module_name(&self.rows[i].0),"state":row_note(&self.rows[i].0,self.rows[i].1,&self.status),"row":shell::rect_json(self.row_rects[i]),"action":shell::rect_json(self.buttons[i].rect()),"compatible":self.rows[i].1!=ModuleState::UpdateFirst,"action_enabled":self.buttons[i].enabled})).collect::<Vec<_>>()})
    }
}

/// Install or Remove, confirmed: the module, its sizes, what happens next
/// and, for fonts, that books lay out again.
pub struct ModuleSheet {
    module: Module,
    remove: bool,
    decision: Confirmation<()>,
}

impl ModuleSheet {
    pub fn new(t: &Theme, screen: Rect, module: Module, remove: bool) -> Self {
        let name = module_name(&module).to_owned();
        // The description, unless it is the title already.
        let about = if module.name.is_empty() || module.description.is_empty() {
            String::new()
        } else {
            format!("{}. ", module.description.trim_end_matches('.'))
        };
        let (title, mut message) = if remove {
            (
                format!("Remove {name}?"),
                format!(
                    "Verso restarts to Home to remove it. Its {} of files are deleted with the next update or download.",
                    file_size(module.unpacked)
                ),
            )
        } else {
            (
                name,
                format!(
                    "{about}{} download, {} once installed. Verso restarts to Home to install it.",
                    file_size(module.download),
                    file_size(module.unpacked)
                ),
            )
        };
        if module.has_fonts() {
            message.push_str(
                " Books then lay out again: recent ones in the background, others the first time you open them.",
            );
        }
        let blocked = super::update::install_blocked(remove);
        if let Some(why) = blocked {
            message.push_str(&format!("\n\n{why}"));
        }
        let mut decision = Confirmation::new(t, screen, (), &title, message);
        decision.delete.label = if remove { "Remove" } else { "Install" }.into();
        decision.delete.enabled = blocked.is_none();
        Self { module, remove, decision }
    }
    pub fn key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) {
        self.decision.key(key, cx);
    }
    pub fn input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) -> bool {
        self.decision.input(input, cx)
    }
    pub fn deadline(&self) -> Option<std::time::Instant> {
        self.decision.deadline()
    }
    pub fn tick(&mut self, cx: &mut EventCx) {
        self.decision.tick(cx);
    }
    pub fn draw(&mut self, cx: &mut DrawCx) {
        self.decision.draw_reference(cx);
    }

    /// What confirming starts.
    pub fn job(&self) -> Job {
        let id = self.module.id.clone();
        if self.remove { Job::RemoveModule(id) } else { Job::InstallModule(id) }
    }

    /// Some(true) to go ahead, Some(false) to close.
    pub fn on_gesture(&mut self, g: &Gesture, cx: &mut EventCx, mode: crate::store::PaginationSwipe) -> Option<bool> {
        self.decision.reference_gesture(g, cx, mode)
    }
}

/// The install sheet for a font pack and the remove sheet, for
/// `screens/fit_tests.rs`. Outside the launcher (as in tests) both carry
/// the line saying why the button is off, their tallest form.
#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect, text: &mut crate::gfx::TextRenderer) -> Vec<crate::ui::fit::Parts> {
    let module = Module {
        id: "fonts-serif".into(),
        name: "Serif fonts".into(),
        description: "Charis, Source Serif 4 and EB Garamond".into(),
        download: 4_200_000,
        unpacked: 9_800_000,
        min_app: None,
        hash: String::new(),
        install: "verso/fonts/serif".into(),
    };
    [("ModuleSheet install", false), ("ModuleSheet remove", true)]
        .into_iter()
        .map(|(name, remove)| {
            let mut s = ModuleSheet::new(t, screen, module.clone(), remove);
            s.decision.fit_parts(&shell::theme(t, screen), text, name)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::platform::Waker;

    fn draw_page(page: &mut DownloadsScreen, t: &Theme, r: Rect) {
        let mut canvas = crate::gfx::Canvas::new(r.w as u32, r.h as u32);
        page.draw(&mut DrawCx::new(
            &mut canvas,
            &mut crate::gfx::TextRenderer::new(),
            &mut crate::gfx::IconRenderer::default(),
            t,
            &mut Vec::new(),
        ));
    }
    #[test]
    fn modules_keep_whole_rows_and_compatibility_in_both_orientations() {
        for (w, h) in [(1072, 1448), (1448, 1072)] {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::at(dir.path().join("data"));
            let t = Theme::for_dpi(300);
            let rect = Rect::new(0, 0, w, h);
            let mut page = DownloadsScreen::restore(&t, rect, store, Waker::new(|| {}), DownloadsResume { page: 1 });
            page.rows = (0..8)
                .map(|i| {
                    (
                        Module {
                            id: format!("test-{i}"),
                            name: format!("Long optional module name {i} with complete words"),
                            description: String::new(),
                            download: 1_000_000,
                            unpacked: 2_000_000,
                            min_app: Some("99.0.0".parse().unwrap()),
                            hash: String::new(),
                            install: format!("verso/fonts/test-{i}"),
                        },
                        if i == 0 {
                            ModuleState::UpdateFirst
                        } else if i == 1 {
                            ModuleState::Installed
                        } else {
                            ModuleState::Available
                        },
                    )
                })
                .collect();
            page.buttons = page
                .rows
                .iter()
                .map(|(_, state)| {
                    Button::control(
                        if *state == ModuleState::Installed { "Remove" } else { "Install" },
                        ButtonKind::Secondary,
                    )
                })
                .collect();
            page.row_rects = vec![Rect::default(); page.rows.len()];
            assert_eq!(
                row_note(&page.rows[1].0, page.rows[1].1, &page.status),
                "Installed",
                "catalog size is not proof of installed-version size"
            );
            draw_page(&mut page, &t, rect);
            assert!(page.pages.ranges.len() > 1);
            assert!(!page.buttons[0].enabled);
            let local = shell::theme(&t, rect);
            let mut covered = Vec::new();
            for (n, range) in page.pages.ranges.clone().into_iter().enumerate() {
                page.pages.show_first(n);
                draw_page(&mut page, &t, rect);
                for i in range {
                    let row = page.row_rects[i];
                    assert!(row.h >= local.px(64.));
                    assert!(row.bottom() <= page.pages.list.bottom());
                    assert!(page.buttons[i].rect().h >= local.px(44.));
                    covered.push(i);
                }
            }
            assert_eq!(covered, (0..8).collect::<Vec<_>>());
            let mut state = crate::screens::RelayoutState::default();
            page.relayout_state(&mut state);
            assert!(
                matches!(state.settings.last(),Some(crate::screens::settings::SettingsScreen::Downloads(resume)) if resume.page==page.pages.collection.displayed)
            );
        }
    }

    #[test]
    fn get_dictionaries_row_opens_get_dictionaries() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, rect) = (Theme::for_dpi(300), Rect::new(0, 0, 1072, 1448));
        let mut screen = DownloadsScreen::new(&t, rect, store, Waker::new(|| {}));
        assert!(!screen.updates.available());
        assert!(screen.note_text().contains("development build"));
        let (mut toast, mut forced, mut needs_redraw) = (None, Vec::new(), false);
        let mut cx = EventCx {
            theme: &t,
            screen: rect,
            now: Instant::now(),
            battery: None,
            dark: false,
            toast: &mut toast,
            forced: &mut forced,
            needs_redraw: &mut needs_redraw,
            swipe: &mut None,
        };
        let mut canvas = crate::gfx::Canvas::new(rect.w as u32, rect.h as u32);
        screen.draw(&mut DrawCx::new(
            &mut canvas,
            &mut crate::gfx::TextRenderer::new(),
            &mut crate::gfx::IconRenderer::default(),
            &t,
            &mut Vec::new(),
        ));
        assert_eq!(screen.modules_heading.h, 0);
        assert_eq!(screen.guidance.h, 0);
        assert!(screen.dict_row.bottom() < rect.h / 2, "unavailable empty content stays compact");
        let p = screen.dict_row.center();
        assert!(matches!(screen.on_gesture(Gesture::Down(p), &mut cx), Action::None));
        match screen.on_gesture(Gesture::Tap(p), &mut cx) {
            Action::Push(next) => assert_eq!(next.name(), "Get dictionaries"),
            _ => panic!("tapping the Get dictionaries row should push GetDictionaries"),
        }
    }
}
