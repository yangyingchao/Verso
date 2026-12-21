//! The approved 62A Library & Home slice. Settings/roots, the shared Library
//! worker, folder picker and Universal Pagination retain their existing owners.
use super::*;
use crate::gfx::{HAlign, Icon};
use crate::screens::folders::FolderPicker;
use crate::screens::{Action, RelayoutState};
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{DIVIDER, INK, TypeRole};
use crate::ui::widgets::pager::{
    collection::{Bounds, Collection},
    gesture::{Outcome, PaginationGesture},
    universal::{Intent, Placement, UniversalPagination, Variant},
};
use crate::ui::widgets::{Button, ButtonKind, IconButton, Toggle, TopBar};
use crate::ui::{gesture::Gesture, widget::DrawCx};

#[derive(Clone)]
enum Control {
    Root(std::path::PathBuf),
    Add,
    Empty,
    Series,
    Style,
    Length,
    Recent,
    Progress,
    TextFiles,
    ProgressImport,
}

impl Control {
    fn id(&self) -> RowId {
        match self {
            Self::Root(_) => "roots",
            Self::Add => "add",
            Self::Empty => "empty",
            Self::Series => "series",
            Self::Style => "style",
            Self::Length => "length",
            Self::Recent => "recent",
            Self::Progress => "progress",
            Self::TextFiles => "text_files",
            Self::ProgressImport => "progress_import",
        }
    }

    fn group(&self) -> u8 {
        match self {
            Self::Root(_) | Self::Add => 0,
            Self::TextFiles | Self::ProgressImport => 1,
            Self::Empty | Self::Series | Self::Style | Self::Length => 2,
            Self::Recent | Self::Progress => 3,
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Root(p) => p.display().to_string(),
            Self::Add => "Add Library folder".into(),
            Self::Empty => "Show empty folders".into(),
            Self::Series => "Series badges".into(),
            Self::Style => "Progress style".into(),
            Self::Length => "Progress by book length".into(),
            Self::Recent => "Show recent books on Home".into(),
            Self::Progress => "Home progress".into(),
            Self::TextFiles => "Text files".into(),
            Self::ProgressImport => "Import KOReader reading progress".into(),
        }
    }
}

fn controls(store: &Store) -> Vec<Control> {
    let mut controls: Vec<_> = store.library_folders().into_iter().map(Control::Root).collect();
    controls.extend([
        Control::Add,
        Control::TextFiles,
        Control::ProgressImport,
        Control::Empty,
        Control::Series,
        Control::Style,
        Control::Length,
        Control::Recent,
        Control::Progress,
    ]);
    controls
}

/// Search describes the accepted 62A owner, using its exact control IDs and labels.
/// Discovery/import links share this owner; removed Home/Covers editors stay absent.
pub(super) fn sections(store: &Store) -> Vec<Section> {
    let s = store.settings();
    let rows = controls(store)
        .into_iter()
        .filter(|c| !matches!(c, Control::Root(_)))
        .map(|c| {
            let label = c.label();
            match c {
                Control::Empty => model::Row::switch(c.id(), &label, s.show_empty_folders),
                Control::Series => model::Row::switch(c.id(), &label, s.series_badges),
                Control::Length => model::Row::switch(c.id(), &label, s.library_progress_by_length),
                Control::Recent => model::Row::switch(c.id(), &label, s.home_recent_books),
                Control::Style => model::Row::link(c.id(), label).value(
                    if s.library_progress_style == crate::store::ProgressStyle::Solid { "Solid" } else { "Dotted" },
                ),
                Control::TextFiles => {
                    model::Row::link(c.id(), label).value(PageId::TextFiles.summary(store)).opens(PageId::TextFiles)
                }
                Control::ProgressImport => model::Row::link(c.id(), label).opens(PageId::ProgressImport),
                Control::Progress => model::Row::link(c.id(), label)
                    .value(["Page position", "Pages left", "Time left"][s.home_progress_mode.min(2)])
                    .keywords(&["page position", "pages left", "time left", "remaining"]),
                _ => model::Row::link(c.id(), label),
            }
        })
        .collect();
    vec![Section::new(rows)]
}
pub(super) struct LibraryManagement {
    env: Env,
    screen: Rect,
    top: TopBar,
    back: IconButton,
    controls: Vec<(Control, Button)>,
    capacity: usize,
    roots: Vec<std::path::PathBuf>,
    collection: Collection,
    pager: UniversalPagination,
    gesture: PaginationGesture,
    body: Rect,
    slot: Rect,
    remove: Vec<(std::path::PathBuf, IconButton)>,
    progress: Option<crate::ui::widgets::PopupMenu>,
    focus: Option<RowId>,
}
impl LibraryManagement {
    #[cfg(test)]
    pub fn new(t: &Theme, screen: Rect, env: Env) -> Self {
        Self::restore(t, screen, env, 1, None)
    }

    pub(super) fn restore(t: &Theme, screen: Rect, env: Env, page: usize, focus: Option<RowId>) -> Self {
        let mut top = TopBar::new("Library & Home", false);
        let mut reference = t.with_reference(ReferenceViewport::new(screen));
        reference.top_bar = reference.px(44.);
        top.trailing = reference.px(50.);
        top.border = false;
        top.place(screen, &reference);
        let mut back = IconButton::new(Icon::ArrowLeft);
        back.place(Rect::new(screen.right() - reference.px(50.), screen.y, reference.px(44.), reference.px(44.)));
        let mut this = Self {
            env,
            screen,
            top,
            back,
            controls: Vec::new(),
            capacity: 1,
            roots: Vec::new(),
            collection: Collection::new(0x623A, 1, Bounds::Known(1), 1),
            pager: UniversalPagination::new(Variant::Standard),
            gesture: PaginationGesture::default(),
            body: Rect::default(),
            slot: Rect::default(),
            remove: Vec::new(),
            progress: None,
            focus,
        };
        this.reload(t);
        let destination = focus
            .and_then(|id| this.controls.iter().position(|(c, _)| c.id() == id))
            .map(|index| index / this.capacity + 1)
            .unwrap_or(page);
        if let Some(ticket) = this.collection.navigate(crate::ui::widgets::pager::collection::Navigation::Page(
            destination.min(this.collection.bounds.available()).max(1),
        )) {
            this.collection.accept(ticket);
            this.reload(t);
        }
        this
    }
    fn theme(&self, t: &Theme) -> Theme {
        let mut t = t.with_reference(ReferenceViewport::new(self.screen));
        t.top_bar = t.px(44.);
        t.body = t.text(TypeRole::Body).size(t.px_f32(13.));
        t.button = t.body;
        t.title = t.title.size(t.px_f32(20.));
        t
    }
    fn reload(&mut self, base: &Theme) {
        let t = self.theme(base);
        self.roots = self.env.store.library_folders();
        let controls = controls(&self.env.store);
        let top = self.screen.y + t.px(52.);
        let available = self.screen.bottom() - top;
        let row_h = t.px(44.);
        let gap = t.px(12.);
        let height = |rows: &[Control]| {
            rows.len() as i32 * row_h + rows.windows(2).filter(|p| p[0].group() != p[1].group()).count() as i32 * gap
        };
        let pages = height(&controls) > available;
        let budget = available - if pages { t.px(44.) } else { 0 };
        // Four related Library preferences stay together in the standard narrow body.
        // Collection keeps its existing fixed-capacity page/navigation ownership.
        let mut capacity = (budget / row_h).max(1) as usize;
        if pages {
            capacity = capacity.min(if self.screen.w > self.screen.h { 4 } else { 8 });
            while capacity > 1 && controls.chunks(capacity).any(|rows| height(rows) > budget) {
                capacity -= 1;
            }
        }
        self.capacity = capacity;
        let page = self.collection.displayed;
        self.collection.reconfigure(
            0x623A,
            self.env.store.settings_saves(),
            capacity,
            Bounds::Known(controls.len().div_ceil(capacity)),
        );
        if let Some(ticket) = self.collection.navigate(crate::ui::widgets::pager::collection::Navigation::Page(
            page.min(self.collection.bounds.available()).max(1),
        )) {
            self.collection.accept(ticket);
        }
        self.body = Rect::new(self.screen.x + t.px(16.), top, self.screen.w - t.px(32.), capacity as i32 * t.px(44.));
        self.slot =
            Rect::new(self.body.x, self.screen.bottom() - t.px(44.), self.body.w, if pages { t.px(44.) } else { 0 });
        self.controls = controls
            .into_iter()
            .map(|control| {
                let label = control.label();
                (control, Button::control(label, ButtonKind::Text))
            })
            .collect();
        self.remove.clear();
        let start = (self.collection.displayed - 1) * capacity;
        self.body.h = available - self.slot.h;
        let mut y = self.body.y;
        let mut previous = None;
        for (control, button) in self.controls.iter_mut().skip(start).take(capacity) {
            if previous.is_some_and(|group| group != control.group()) {
                y += gap;
            }
            let rect = Rect::new(self.body.x, y, self.body.w, row_h);
            previous = Some(control.group());
            y = rect.bottom();
            button.place(rect, &t);
            if let Control::Root(path) = control {
                button.enabled = false;
                let mut remove = IconButton::new(Icon::Close);
                remove.place(Rect::new(rect.right() - t.px(44.), rect.center().y - t.px(22.), t.px(44.), t.px(44.)));
                remove.enabled = !Store::library_folders_overridden()
                    && self.roots.iter().any(|p| p != path && std::fs::read_dir(p).is_ok());
                self.remove.push((path.clone(), remove));
            }
        }
    }
}
impl Screen for LibraryManagement {
    fn notice_context(&self) -> u64 {
        crate::ui::widgets::toast::context((
            &self.roots,
            self.env.store.settings_saves(),
            self.collection.displayed,
            self.collection.expanded,
            self.collection.bounds.available(),
        ))
    }

    fn name(&self) -> &'static str {
        "Library & Home"
    }
    fn can_auto_turn(&self) -> bool {
        self.progress.is_none()
    }
    fn relayout_state(&self, state: &mut RelayoutState) {
        state.settings.push(SettingsScreen::PageState {
            id: PageId::Library,
            page: self.collection.displayed,
            focus: self.focus,
        });
    }
    fn on_return(&mut self, cx: &mut EventCx) {
        self.reload(cx.theme);
        cx.redraw();
    }
    fn draw(&mut self, original: &mut DrawCx) {
        let t = self.theme(original.theme);
        let mut hints = Vec::new();
        let mut cx = DrawCx::new(original.canvas, original.text, original.icons, &t, &mut hints);
        self.top.draw(&mut cx);
        self.back.draw(&mut cx);
        cx.hline(self.screen.y + t.px(44.), self.screen.x, self.screen.right(), t.hairline, DIVIDER);
        let s = self.env.store.settings();
        let capacity = self.capacity;
        let start = (self.collection.displayed - 1) * capacity;
        for (slot, (control, button)) in self.controls.iter().skip(start).take(capacity).enumerate() {
            let r = button.rect();
            if self.focus == Some(control.id()) {
                cx.fill(Rect::new(r.x - t.px(6.), r.y + t.px(8.), t.px(2.), r.h - t.px(16.)), INK);
            }
            if slot + 1 < capacity
                && let Some((next, _)) = self.controls.get(start + slot + 1)
                && (control.group() != next.group() || matches!((control, next), (Control::Root(_), Control::Root(_))))
            {
                cx.hline(r.bottom(), r.x, r.right(), t.hairline, DIVIDER);
            }
            match control {
                Control::Root(p) => {
                    cx.icon(Icon::Folder, Rect { w: t.px(16.), ..r }, t.px(16.), crate::ui::theme::INK);
                    cx.line(
                        &p.display().to_string(),
                        t.body,
                        Rect::new(r.x + t.px(24.), r.y, r.w - t.px(68.), r.h),
                        HAlign::Left,
                    );
                }
                Control::Empty | Control::Series | Control::Length | Control::Recent => {
                    let on = match control {
                        Control::Empty => s.show_empty_folders,
                        Control::Series => s.series_badges,
                        Control::Length => s.library_progress_by_length,
                        _ => s.home_recent_books,
                    };
                    cx.line(&button.label, t.body, Rect { w: r.w - t.px(52.), ..r }, HAlign::Left);
                    let mut toggle = Toggle::new(on);
                    toggle.place(r.right(), r.center().y, &t);
                    toggle.draw(&mut cx);
                }
                Control::Add => {
                    cx.line("+", t.body.size(t.px_f32(20.)), Rect { w: t.px(16.), ..r }, HAlign::Center);
                    cx.line(
                        &button.label,
                        t.body.weight(crate::gfx::Weight::SemiBold),
                        Rect { x: r.x + t.px(24.), w: r.w - t.px(24.), ..r },
                        HAlign::Left,
                    );
                }
                Control::Style | Control::Progress => {
                    cx.line(&button.label, t.body, Rect { w: r.w - t.px(110.), ..r }, HAlign::Left);
                    let value = if matches!(control, Control::Style) {
                        if s.library_progress_style == crate::store::ProgressStyle::Solid { "Solid" } else { "Dotted" }
                    } else {
                        ["Page position", "Pages left", "Time left"][s.home_progress_mode.min(2)]
                    };
                    let progress = matches!(control, Control::Progress);
                    if progress {
                        cx.icon(
                            Icon::ChevronRight,
                            Rect::new(r.right() - t.px(12.), r.y, t.px(12.), r.h),
                            t.px(12.),
                            INK,
                        );
                    }
                    cx.line(
                        value,
                        t.body.weight(if matches!(control, Control::Style) {
                            crate::gfx::Weight::SemiBold
                        } else {
                            crate::gfx::Weight::Regular
                        }),
                        Rect { w: r.w - if progress { t.px(16.) } else { 0 }, ..r },
                        HAlign::Right,
                    );
                }
                Control::TextFiles | Control::ProgressImport => {
                    cx.line(&button.label, t.body, Rect { w: r.w - t.px(20.), ..r }, HAlign::Left);
                    cx.icon(Icon::ChevronRight, Rect::new(r.right() - t.px(16.), r.y, t.px(16.), r.h), t.px(12.), INK);
                }
            }
        }
        for (_, remove) in &self.remove {
            remove.draw(&mut cx);
        }
        self.pager.place(
            Placement { owner: self.slot, parent: self.screen, screen: self.screen, centered: false },
            &self.collection,
            &t,
            cx.text,
        );
        self.pager.draw(&mut cx, &self.collection);
        if let Some(menu) = &mut self.progress {
            menu.draw_adaptive(&mut cx);
        }
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        let rect = |r: Rect| [r.x, r.y, r.w, r.h];
        serde_json::json!({"screen":self.name(),"progress_picker":self.progress.as_ref().map(|m|serde_json::json!({"panel":rect(m.rect()),"scope":m.choice_rect().map(rect),"actions":m.items.iter().zip(m.item_rects(&self.theme(&Theme::for_dpi(300)))).map(|((_,label),r)|serde_json::json!({"label":label,"rect":rect(r)})).collect::<Vec<_>>()})),"roots":self.roots,"page":self.collection.displayed,"pages":self.collection.bounds.total(),"controls":self.controls.iter().skip((self.collection.displayed-1)*self.capacity).take(self.capacity).map(|(_,b)|serde_json::json!({"label":b.label,"rect":rect(b.rect())})).collect::<Vec<_>>(),"removal":self.remove.iter().map(|(p,b)|serde_json::json!({"path":p,"rect":rect(b.rect()),"enabled":b.enabled})).collect::<Vec<_>>()})
    }
    fn on_text_input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) -> bool {
        if !self.collection.expanded {
            return false;
        }
        if let Some(intent) = self.pager.input(input, &self.collection) {
            match intent {
                Intent::Navigate(n) => {
                    if let Some(ticket) = self.collection.navigate(n) {
                        self.collection.accept(ticket);
                        self.reload(cx.theme);
                    }
                }
                Intent::Collapse => self.collection.collapse(),
                Intent::Invalid(error) => cx.contextual_toast(error, None),
                _ => {}
            }
        }
        cx.redraw();
        true
    }
    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        cx.redraw();
        self.focus = None;
        if let Some(menu) = &mut self.progress {
            if let Some(event) = menu.on_gesture(&g, cx.theme) {
                if matches!(
                    event,
                    crate::ui::widgets::MenuEvent::Chosen(0..=2) | crate::ui::widgets::MenuEvent::Switched(0..=1)
                ) && let Err(e) = self.env.store.update_settings(|s| match event {
                    crate::ui::widgets::MenuEvent::Chosen(i) => s.home_progress_mode = i,
                    crate::ui::widgets::MenuEvent::Switched(i) => s.home_chapter_scope = i == 0,
                    _ => {}
                }) {
                    cx.toast(format!("Couldn't save Home progress: {e:#}"), None);
                }
                self.progress = None;
            }
            return Action::None;
        }
        if self.back.on_gesture(&g) {
            return Action::Pop;
        }
        let t = self.theme(cx.theme);
        let intent = self.pager.on_gesture(&g, &self.collection, self.screen, &t);
        match intent {
            Some(Intent::Open) => {
                self.collection.open();
                return Action::None;
            }
            Some(Intent::Collapse) => {
                self.collection.collapse();
                return Action::None;
            }
            Some(Intent::Consumed) => return Action::None,
            Some(Intent::Invalid(ref error)) => {
                cx.contextual_toast(error.clone(), None);
                return Action::None;
            }
            _ => {}
        }
        let step = if let Some(Intent::Navigate(n)) = intent {
            Some(n)
        } else {
            match self.gesture.on_gesture(
                &g,
                self.collection.gesture_owner(self.body),
                self.env.store.settings().pagination_swipe,
            ) {
                Outcome::Navigate(s) => Some(s.into()),
                _ => None,
            }
        };
        if let Some(n) = step {
            if let Some(ticket) = self.collection.navigate(n) {
                self.collection.accept(ticket);
                self.reload(cx.theme);
            }
            return Action::None;
        }
        for (path, remove) in &mut self.remove {
            if remove.on_gesture(&g) {
                let next: Vec<_> = self.roots.iter().filter(|p| *p != path).cloned().collect();
                if let Err(e) = self.env.store.save_library_folders_checked(&self.roots, next) {
                    cx.toast(format!("Couldn't remove watch coverage: {e:#}"), None);
                }
                self.reload(cx.theme);
                return Action::None;
            }
        }
        let control = self.controls.iter_mut().find_map(|(c, b)| b.on_gesture(&g).then(|| c.clone()));
        if let Some(control) = control {
            match control {
                Control::Add => {
                    return Action::Push(Box::new(FolderPicker::new(
                        &t,
                        self.screen,
                        self.env.store.clone(),
                        self.roots.clone(),
                    )));
                }
                Control::TextFiles | Control::ProgressImport => {
                    self.focus = Some(control.id());
                    let page =
                        if matches!(control, Control::TextFiles) { PageId::TextFiles } else { PageId::ProgressImport };
                    return Action::Push(page.open(cx.theme, cx.screen, &self.env));
                }
                Control::Progress => {
                    let anchor = self.controls.iter().find(|(c, _)| matches!(c, Control::Progress)).unwrap().1.rect();
                    let settings = self.env.store.settings();
                    self.progress = Some(crate::ui::widgets::PopupMenu::home_progress(
                        anchor,
                        self.screen,
                        &t,
                        settings.home_progress_mode,
                        settings.home_chapter_scope,
                    ));
                }
                Control::Root(_) => {}
                _ => {
                    if let Err(e) = self.env.store.update_settings(|s| match control {
                        Control::Empty => s.show_empty_folders = !s.show_empty_folders,
                        Control::Series => s.series_badges = !s.series_badges,
                        Control::Style => {
                            s.library_progress_style = if s.library_progress_style == crate::store::ProgressStyle::Solid
                            {
                                crate::store::ProgressStyle::Dotted
                            } else {
                                crate::store::ProgressStyle::Solid
                            }
                        }
                        Control::Length => s.library_progress_by_length = !s.library_progress_by_length,
                        Control::Recent => s.home_recent_books = !s.home_recent_books,
                        _ => {}
                    }) {
                        cx.toast(format!("Couldn't save Library preferences: {e:#}"), None);
                    }
                }
            }
            self.reload(cx.theme);
        }
        Action::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::settings::screen::tests::{env, tap};

    #[test]
    fn physical_qa_progress_groups_save_independently_and_outside_tap_stays_owned() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let store = Store::at(temp.path().join("state"));
        for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
            for mode in 0..3 {
                for chapter in [false, true] {
                    store.update_settings(|s| {
                        s.home_progress_mode = (mode + 1) % 3;
                        s.home_chapter_scope = !chapter;
                    })?;
                    let t = Theme::for_dpi(300);
                    let mut page = LibraryManagement::restore(&t, screen, env(&store), 1, Some("progress"));
                    let trigger = page.controls.iter().find(|(c, _)| c.id() == "progress").unwrap().1.rect();
                    tap(&mut page, &t, screen, trigger);
                    let r = page.progress.as_ref().unwrap().item_rects(&page.theme(&t))[mode];
                    tap(&mut page, &t, screen, r);
                    assert!(page.progress.is_none());
                    assert_eq!(store.settings().home_progress_mode, mode);
                    assert_eq!(store.settings().home_chapter_scope, !chapter);
                    tap(&mut page, &t, screen, trigger);
                    let r = page.progress.as_ref().unwrap().choice_rect().unwrap();
                    let scope = usize::from(!chapter);
                    let r = Rect::new(r.x + scope as i32 * r.w / 2, r.y, r.w / 2, r.h);
                    tap(&mut page, &t, screen, r);
                    assert!(page.progress.is_none());
                    assert_eq!(store.settings().home_progress_mode, mode);
                    assert_eq!(store.settings().home_chapter_scope, chapter);
                    tap(&mut page, &t, screen, trigger);
                    tap(&mut page, &t, screen, r);
                    assert!(page.progress.is_none(), "choosing the current Scope also closes promptly");
                    assert_eq!(store.settings().home_progress_mode, mode);
                    assert_eq!(store.settings().home_chapter_scope, chapter);
                    tap(&mut page, &t, screen, trigger);
                    let back = page.back.rect();
                    assert!(matches!(tap(&mut page, &t, screen, back).0, Action::None));
                    assert!(page.progress.is_none());
                    assert!(matches!(tap(&mut page, &t, screen, back).0, Action::Pop));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn correction_keeps_settings_arrows_at_bottom_and_intrinsic_last_page_rows() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::at(temp.path().join("state"));
        store
            .update_settings(|s| s.library_folders = Some((0..13).map(|i| format!("/source/{i}").into()).collect()))
            .unwrap();
        let t = Theme::for_dpi(300);
        for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
            let mut page = LibraryManagement::new(&t, screen, env(&store));
            let ticket = page.collection.navigate(crate::ui::widgets::pager::collection::Navigation::Last).unwrap();
            page.collection.accept(ticket);
            page.reload(&t);
            super::super::screen::tests::draw(&mut page, &t, screen);
            assert_eq!(page.slot.bottom(), screen.bottom());
            assert_eq!(page.body.bottom(), page.slot.y);
            assert!(!page.pager.geometry.previous.is_empty() && !page.pager.geometry.next.is_empty());
            let start = (page.collection.displayed - 1) * page.capacity;
            let buttons: Vec<_> = page.controls.iter().skip(start).take(page.capacity).map(|(_, b)| b.rect()).collect();
            assert!(buttons.iter().all(|r| screen.contains_rect(r)));
            assert!(buttons.iter().all(|r| r.h == page.theme(&t).px(44.)));
            assert!(buttons.last().unwrap().bottom() <= page.body.bottom());
            assert!(
                buttons.last().unwrap().bottom() < page.slot.y - page.theme(&t).px(24.),
                "short pages retain intentional whitespace"
            );
        }
    }

    #[test]
    fn search_and_rotation_restore_the_accepted_preference_owner() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::at(temp.path().join("state"));
        store.update_settings(|s| s.library_folders = Some(["/a", "/b", "/c", "/d"].map(Into::into).to_vec())).unwrap();
        let t = Theme::for_dpi(300);
        let portrait = Rect::new(0, 0, 1236, 1648);
        let landscape = Rect::new(0, 0, 1648, 1236);
        let mut page = LibraryManagement::restore(&t, portrait, env(&store), 1, Some("progress"));
        assert_eq!(page.collection.displayed, 2);
        let mut state = RelayoutState::default();
        page.relayout_state(&mut state);
        assert_eq!(
            state.settings,
            [SettingsScreen::PageState { id: PageId::Library, page: 2, focus: Some("progress") }]
        );
        let wide = LibraryManagement::restore(&t, landscape, env(&store), 2, Some("progress"));
        let index = wide.controls.iter().position(|(c, _)| c.id() == "progress").unwrap();
        assert_eq!(wide.collection.displayed, index / wide.capacity + 1);
        let registry = sections(&store);
        let registered: Vec<_> = registry.iter().flat_map(|s| &s.rows).map(|r| r.id).collect();
        let actual: Vec<_> =
            page.controls.iter().filter(|(c, _)| !matches!(c, Control::Root(_))).map(|(c, _)| c.id()).collect();
        assert_eq!(registered, actual);
        let button = page.controls.iter().find(|(c, _)| c.id() == "progress").unwrap().1.rect();
        tap(&mut page, &t, portrait, button);
        assert!(page.progress.is_some());
        assert!(page.focus.is_none());
    }

    #[test]
    fn preference_slice_removes_watch_coverage_only_and_preserves_last_valid_root() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = std::fs::canonicalize(temp.path())?;
        let a = root.join("A");
        let b = root.join("B");
        std::fs::create_dir(&a)?;
        std::fs::create_dir(&b)?;
        std::fs::write(a.join("sentinel.epub"), b"owner data fixture")?;
        let store = Store::at(root.join("state"));
        store.save_library_folders(vec![a.clone(), b.clone()])?;
        store.save_book("kept", &crate::store::BookState { progress: 7800, ..Default::default() })?;
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1236, 1648);
        let mut page = LibraryManagement::new(&t, screen, env(&store));
        assert!(!store.settings().show_empty_folders);
        let remove = page.remove.iter().find(|(p, _)| p == &a).unwrap().1.rect();
        tap(&mut page, &t, screen, remove);
        assert_eq!(store.library_folders().as_slice(), std::slice::from_ref(&b));
        assert!(a.join("sentinel.epub").exists());
        assert_eq!(store.book("kept").progress, 7800);
        assert!(!page.remove[0].1.enabled);
        let disabled = page.remove[0].1.rect();
        tap(&mut page, &t, screen, disabled);
        assert_eq!(store.library_folders().as_slice(), std::slice::from_ref(&b));
        assert!(a.join("sentinel.epub").exists());
        // Reveal the actual owning page; discovery rows may add later pages.
        let progress_page =
            page.controls.iter().position(|(c, _)| matches!(c, Control::Progress)).unwrap() / page.capacity + 1;
        page.collection
            .navigate(crate::ui::widgets::pager::collection::Navigation::Page(progress_page))
            .map(|ticket| page.collection.accept(ticket));
        page.reload(&t);
        let progress = page.controls.iter().find(|(c, _)| matches!(c, Control::Progress)).unwrap().1.rect();
        tap(&mut page, &t, screen, Rect { w: 1, ..progress });
        assert!(page.progress.is_some(), "the complete value row opens the incumbent picker");
        let choice = page.progress.as_ref().unwrap().item_rects(&page.theme(&t))[1];
        tap(&mut page, &t, screen, choice);
        assert!(page.progress.is_none());
        assert_eq!(store.settings().home_progress_mode, 1);
        let before = page.collection.displayed;
        store.update_settings(|s| s.series_badges = !s.series_badges)?;
        page.reload(&t);
        assert_eq!(page.collection.displayed, before);
        Ok(())
    }
}
