//! The approved 62A Library & Home slice. Settings/roots, the shared Library
//! worker, folder picker and Universal Pagination retain their existing owners.
use super::*;
use crate::gfx::{HAlign, Icon};
use crate::screens::folders::FolderPicker;
use crate::screens::{Action, RelayoutState};
use crate::store::{GridDensity, LibraryView};
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{DIVIDER, INK, TypeRole};
use crate::ui::widgets::pager::{
    collection::{Bounds, Collection},
    gesture::{Outcome, PaginationGesture},
    universal::{Intent, Placement, UniversalPagination, Variant},
};
use crate::ui::widgets::{Button, ButtonKind, IconButton, Toggle};
use crate::ui::{gesture::Gesture, widget::DrawCx};

#[derive(Clone)]
enum Control {
    Root(std::path::PathBuf),
    Add,
    Empty,
    Density,
    Series,
    Style,
    Length,
    Recent,
    TextFiles,
    ProgressImport,
}

impl Control {
    fn id(&self) -> RowId {
        match self {
            Self::Root(_) => "roots",
            Self::Add => "add",
            Self::Empty => "empty",
            Self::Density => "library_grid",
            Self::Series => "series",
            Self::Style => "style",
            Self::Length => "length",
            Self::Recent => "recent",
            Self::TextFiles => "text_files",
            Self::ProgressImport => "progress_import",
        }
    }

    fn group(&self) -> u8 {
        match self {
            Self::Root(_) | Self::Add => 0,
            Self::TextFiles | Self::ProgressImport => 1,
            Self::Empty | Self::Density | Self::Series | Self::Style | Self::Length => 2,
            Self::Recent => 3,
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Root(p) => p.display().to_string(),
            Self::Add => "Add Library folder".into(),
            Self::Empty => "Show empty folders".into(),
            Self::Density => "Library grid".into(),
            Self::Series => "Series badges".into(),
            Self::Style => "Progress style".into(),
            Self::Length => "Progress by book length".into(),
            Self::Recent => "Show recent books on Home".into(),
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
        Control::Density,
        Control::Series,
        Control::Style,
        Control::Length,
        Control::Recent,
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
                Control::Density => density_row(s.library_grid),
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
                _ => model::Row::link(c.id(), label),
            }
        })
        .collect();
    vec![Section::new(rows)]
}
fn density_row(selected: GridDensity) -> model::Row {
    model::Row::picker(
        Control::Density.id(),
        &Control::Density.label(),
        GridDensity::ALL.into_iter().map(GridDensity::label).collect(),
        GridDensity::ALL.iter().position(|d| *d == selected),
    )
}

fn density_label(density: GridDensity, screen: Rect, t: &Theme) -> String {
    let grid = crate::screens::books::Books::browsing_grid_for(screen, 0, LibraryView::Tiles, density, t);
    let (cols, rows) = grid.dimensions();
    format!("{} · {cols} × {rows}", density.label())
}

pub(super) struct LibraryManagement {
    picker: Option<shell::Picker>,
    env: Env,
    screen: Rect,
    header: shell::Header,
    controls: Vec<(Control, Button)>,
    ranges: Vec<std::ops::Range<usize>>,
    roots: Vec<std::path::PathBuf>,
    collection: Collection,
    pager: UniversalPagination,
    gesture: PaginationGesture,
    body: Rect,
    slot: Rect,
    remove: Vec<(std::path::PathBuf, IconButton)>,
    anchor: usize,
    focus: Option<RowId>,
}
impl LibraryManagement {
    #[cfg(test)]
    pub fn new(t: &Theme, screen: Rect, env: Env) -> Self {
        Self::restore(t, screen, env, 1, None)
    }

    pub(super) fn restore(t: &Theme, screen: Rect, env: Env, page: usize, focus: Option<RowId>) -> Self {
        let reference = shell::theme(t, screen);
        let mut this = Self {
            picker: None,
            env,
            screen,
            header: shell::Header::new("Library & Home", false, screen, &reference),
            controls: Vec::new(),
            ranges: Vec::new(),
            roots: Vec::new(),
            collection: Collection::new(0x623A, 1, Bounds::Known(1), 1),
            pager: UniversalPagination::new(Variant::Standard),
            gesture: PaginationGesture::default(),
            body: Rect::default(),
            slot: Rect::default(),
            anchor: 0,
            remove: Vec::new(),
            focus,
        };
        this.reload(t);
        let destination = focus
            .and_then(|id| this.controls.iter().position(|(c, _)| c.id() == id))
            .map(|index| this.page_for(index))
            .unwrap_or(page);
        if let Some(ticket) = this.collection.navigate(crate::ui::widgets::pager::collection::Navigation::Page(
            destination.min(this.collection.bounds.available()).max(1),
        )) {
            this.collection.accept(ticket);
            this.reload(t);
        }
        this
    }
    pub(super) fn reveal(&mut self, t: &Theme, index: usize) {
        self.anchor = index;
        let page = self.page_for(index.min(self.controls.len().saturating_sub(1)));
        if let Some(ticket) = self.collection.navigate(crate::ui::widgets::pager::collection::Navigation::Page(page)) {
            self.collection.accept(ticket);
            self.reload(t);
        }
    }
    fn visible_range(&self) -> std::ops::Range<usize> {
        self.ranges[self.collection.displayed - 1].clone()
    }
    fn page_for(&self, index: usize) -> usize {
        self.ranges.iter().position(|r| r.contains(&index)).unwrap_or(0) + 1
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
        let top = self.screen.y + t.px(44.);
        let available = self.screen.bottom() - top;
        let gap = t.px(8.);
        let bands: Vec<_> = controls
            .iter()
            .enumerate()
            .map(|(i, c)| super::pagination::Band {
                gap: if i > 0 && controls[i - 1].group() != c.group() { gap } else { 0 },
                ..Default::default()
            })
            .collect();
        let plan = super::pagination::pack(&t, available, &bands);
        let row_h = plan.row;
        self.ranges = plan.ranges;
        let pages = self.ranges.len() > 1;
        let budget = available - if pages { t.px(44.) } else { 0 };
        let page = self.collection.displayed;
        self.collection.reconfigure(0x623A, self.env.store.settings_saves(), 1, Bounds::Known(self.ranges.len()));
        if let Some(ticket) = self.collection.navigate(crate::ui::widgets::pager::collection::Navigation::Page(
            page.min(self.collection.bounds.available()).max(1),
        )) {
            self.collection.accept(ticket);
        }
        self.body = Rect::new(self.screen.x + t.px(16.), top, self.screen.w - t.px(32.), budget);
        self.slot = Rect::new(
            self.body.x,
            self.screen.bottom() - if pages { t.px(44.) } else { 0 },
            self.body.w,
            if pages { t.px(44.) } else { 0 },
        );
        self.controls = controls
            .into_iter()
            .map(|control| {
                let label = control.label();
                (control, Button::control(label, ButtonKind::Text))
            })
            .collect();
        self.remove.clear();
        let range = self.visible_range();
        self.body.h = available - self.slot.h;
        let mut y = self.body.y;
        let mut previous = None;
        for (control, button) in self.controls[range].iter_mut() {
            if previous.is_some_and(|group| group != control.group()) {
                y += gap;
            }
            let rect = Rect::new(self.body.x, y, self.body.w, row_h);
            previous = Some(control.group());
            y = rect.bottom();
            button.place(rect, &t);
            if let Control::Root(path) = control {
                button.enabled = false;
                let mut remove = IconButton::new(Icon::FolderMinus);
                remove.place(rect.split_right(t.target).0.center_box(t.target, t.target));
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
            self.picker.is_some(),
            self.collection.bounds.available(),
        ))
    }

    fn settings_layer(&self) -> crate::screens::SettingsLayer {
        if self.picker.is_some() { crate::screens::SettingsLayer::Blocked } else { crate::screens::SettingsLayer::Page }
    }
    fn name(&self) -> &'static str {
        "Library & Home"
    }
    fn can_auto_turn(&self) -> bool {
        self.picker.is_none()
    }
    fn relayout_state(&self, state: &mut RelayoutState) {
        let first = super::pagination::visible_anchor(self.anchor, self.visible_range());
        if self.focus.is_none() && first > 0 {
            state.settings.push(SettingsScreen::Rows { id: PageId::Library, first });
            return;
        }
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
        let mut cx = original.with_theme(&t);
        self.header.draw(&mut cx);
        let s = self.env.store.settings();
        let range = self.visible_range();
        let start = range.start;
        let capacity = range.len();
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
                Control::Density => {
                    let label = density_label(s.library_grid, self.screen, &t);
                    cx.line(&button.label, t.body, Rect { w: r.w / 2, ..r }, HAlign::Left);
                    cx.line(&label, t.body.weight(crate::gfx::Weight::SemiBold), r, HAlign::Right);
                }
                Control::Style => {
                    cx.line(&button.label, t.body, Rect { w: r.w - t.px(110.), ..r }, HAlign::Left);
                    let value =
                        if s.library_progress_style == crate::store::ProgressStyle::Solid { "Solid" } else { "Dotted" };
                    cx.line(value, t.body.weight(crate::gfx::Weight::SemiBold), r, HAlign::Right);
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
        if let Some(picker) = &mut self.picker {
            picker.draw(&mut cx);
        }
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        let rect = |r: Rect| [r.x, r.y, r.w, r.h];
        serde_json::json!({"screen":self.name(),"picker":self.picker.as_ref().map(|p|p.capture()),"roots":self.roots,"page":self.collection.displayed,"pages":self.collection.bounds.total(),"controls":self.controls[self.visible_range()].iter().map(|(_,b)|serde_json::json!({"label":b.label,"rect":rect(b.rect())})).collect::<Vec<_>>(),"removal":self.remove.iter().map(|(p,b)|serde_json::json!({"path":p,"rect":rect(b.rect()),"enabled":b.enabled})).collect::<Vec<_>>()})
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
        if let Some(picker) = &mut self.picker {
            if let Some(result) = picker.gesture(&g) {
                self.picker = None;
                if let Some(i) = result {
                    let density = GridDensity::ALL[i];
                    if let Err(e) = self.env.store.update_settings(|s| s.library_grid = density) {
                        cx.toast(format!("Couldn't save Library preferences: {e:#}"), None);
                    }
                }
            }
            return Action::None;
        }
        self.focus = None;
        if let Some(action) = self.header.on_gesture(&g) {
            return action;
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
                Control::Density => {
                    let row = density_row(self.env.store.settings().library_grid);
                    let labels = GridDensity::ALL.map(|d| density_label(d, self.screen, &t));
                    self.picker = Some(shell::Picker::new(&row, self.screen, &t).with_option_labels(labels));
                    return Action::None;
                }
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
    fn grid_picker_dismisses_without_tap_through_and_saves_only_the_chosen_density() -> anyhow::Result<()> {
        use crate::screens::settings::screen::tests::draw;
        for (w, h) in [(600, 800), (800, 600)] {
            let dir = tempfile::tempdir()?;
            let path = dir.path().join("state");
            let store = Store::at(path.clone());
            let t = Theme::for_dpi(167);
            let screen = Rect::new(0, 0, w, h);
            let mut page = LibraryManagement::restore(&t, screen, env(&store), 1, Some("library_grid"));
            let hit = page.controls.iter().find(|(c, _)| matches!(c, Control::Density)).unwrap().1.rect();
            assert!(!hit.is_empty());
            tap(&mut page, &t, screen, hit);
            draw(&mut page, &t, screen);
            assert!(page.picker.is_some());
            let (result, _) = tap(&mut page, &t, screen, Rect::new(0, 0, 50, 50));
            assert!(matches!(result, Action::None) && page.picker.is_none());
            assert_eq!(store.settings().library_grid, GridDensity::Auto);
            tap(&mut page, &t, screen, hit);
            draw(&mut page, &t, screen);
            let option = page.picker.as_ref().unwrap().option_rect(2);
            crate::ui::fit::check_targets(&t, screen, &[option]);
            tap(&mut page, &t, screen, option);
            assert!(page.picker.is_none());
            assert_eq!(Store::at(path).settings().library_grid, GridDensity::MoreBooks);
        }
        Ok(())
    }

    #[test]
    fn owner_packing_fills_each_page_without_splitting_rows_or_changing_order() -> anyhow::Result<()> {
        for n in [1, 2, 8, 13] {
            let dir = tempfile::tempdir()?;
            let store = Store::at(dir.path().join("state"));
            store.update_settings(|s| {
                s.library_folders = Some((0..n).map(|i| format!("/library/{i}").into()).collect())
            })?;
            let before = serde_json::to_value(store.settings())?;
            for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
                let base = Theme::for_dpi(300);
                let mut page = LibraryManagement::new(&base, screen, env(&store));
                let t = page.theme(&base);
                let mut seen = Vec::new();
                let standard = page.controls[0].1.rect().h;
                for number in 1..=page.ranges.len() {
                    if let Some(ticket) =
                        page.collection.navigate(crate::ui::widgets::pager::collection::Navigation::Page(number))
                    {
                        page.collection.accept(ticket);
                    }
                    page.reload(&base);
                    let range = page.visible_range();
                    let visible = &page.controls[range.clone()];
                    assert!(!visible.is_empty());
                    for (i, (_, b)) in visible.iter().enumerate() {
                        assert_eq!(b.rect().h, standard);
                        assert!(b.rect().h >= t.px(44.) && b.rect().h <= t.px(56.));
                        assert!(page.body.contains_rect(&b.rect()));
                        seen.push(range.start + i);
                    }
                    if let Some((next, _)) = page.controls.get(range.end) {
                        let (last, b) = visible.last().unwrap();
                        let extra = standard + if last.group() != next.group() { t.px(8.) } else { 0 };
                        assert!(
                            b.rect().bottom() + extra > page.body.bottom(),
                            "complete next row must fit before advancing"
                        );
                    }
                    for (path, remove) in &page.remove {
                        let row = page.controls[page.visible_range()]
                            .iter()
                            .find(|(c, _)| matches!(c,Control::Root(p) if p==path))
                            .unwrap()
                            .1
                            .rect();
                        crate::ui::fit::check_targets(&t, row, &[remove.rect()]);
                    }
                    assert_eq!(page.slot.bottom(), screen.bottom());
                }
                assert_eq!(seen, (0..page.controls.len()).collect::<Vec<_>>());
                if n == 1 && screen.w > screen.h {
                    assert_eq!(page.ranges.len(), 2);
                }
            }
            assert_eq!(serde_json::to_value(store.settings())?, before);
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
        for (w, h, dpi) in crate::ui::fit::touch_screens() {
            let t = Theme::for_dpi(dpi);
            let screen = Rect::new(0, 0, w, h);
            let mut page = LibraryManagement::new(&t, screen, env(&store));
            let ticket = page.collection.navigate(crate::ui::widgets::pager::collection::Navigation::Last).unwrap();
            page.collection.accept(ticket);
            page.reload(&t);
            super::super::screen::tests::draw(&mut page, &t, screen);
            assert_eq!(page.slot.bottom(), screen.bottom());
            assert_eq!(page.body.bottom(), page.slot.y);
            assert!(!page.pager.geometry.previous.is_empty() && !page.pager.geometry.next.is_empty());
            let buttons: Vec<_> = page.controls[page.visible_range()].iter().map(|(_, b)| b.rect()).collect();
            assert!(buttons.iter().all(|r| screen.contains_rect(r)));
            assert!(buttons.iter().all(|r| r.h >= page.theme(&t).px(44.)));
            assert!(buttons.last().unwrap().bottom() <= page.body.bottom());
        }
    }

    #[test]
    fn repeated_turns_keep_the_same_folder_visible() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::at(temp.path().join("state"));
        store
            .update_settings(|s| s.library_folders = Some((0..18).map(|i| format!("/library/{i}").into()).collect()))
            .unwrap();
        let base = Theme::for_dpi(300);
        let first = 11;
        for (w, h) in [(1236, 1648), (1648, 1236)].into_iter().cycle().take(6) {
            let mut page = LibraryManagement::new(&base, Rect::new(0, 0, w, h), env(&store));
            page.reveal(&base, first);
            assert!(page.visible_range().contains(&first));
            let mut state = RelayoutState::default();
            page.relayout_state(&mut state);
            assert_eq!(state.settings, [SettingsScreen::Rows { id: PageId::Library, first }]);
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
        let mut page = LibraryManagement::restore(&t, portrait, env(&store), 1, Some("recent"));
        assert_eq!(page.collection.displayed, 2);
        let mut state = RelayoutState::default();
        page.relayout_state(&mut state);
        assert_eq!(state.settings, [SettingsScreen::PageState { id: PageId::Library, page: 2, focus: Some("recent") }]);
        let wide = LibraryManagement::restore(&t, landscape, env(&store), 2, Some("recent"));
        let index = wide.controls.iter().position(|(c, _)| c.id() == "recent").unwrap();
        assert_eq!(wide.collection.displayed, wide.page_for(index));
        let registry = sections(&store);
        let registered: Vec<_> = registry.iter().flat_map(|s| &s.rows).map(|r| r.id).collect();
        let actual: Vec<_> =
            page.controls.iter().filter(|(c, _)| !matches!(c, Control::Root(_))).map(|(c, _)| c.id()).collect();
        assert_eq!(registered, actual);
        let button = page.controls.iter().find(|(c, _)| c.id() == "recent").unwrap().1.rect();
        tap(&mut page, &t, portrait, button);
        assert!(!store.settings().home_recent_books);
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
        // The remaining complete value row still owns its entire target.
        let style_page = page.page_for(page.controls.iter().position(|(c, _)| matches!(c, Control::Style)).unwrap());
        page.collection
            .navigate(crate::ui::widgets::pager::collection::Navigation::Page(style_page))
            .map(|ticket| page.collection.accept(ticket));
        page.reload(&t);
        let style = page.controls.iter().find(|(c, _)| matches!(c, Control::Style)).unwrap().1.rect();
        let old_style = store.settings().library_progress_style;
        tap(&mut page, &t, screen, Rect { w: 1, ..style });
        assert!(store.settings().library_progress_style != old_style);
        let before = page.collection.displayed;
        store.update_settings(|s| s.series_badges = !s.series_badges)?;
        page.reload(&t);
        assert_eq!(page.collection.displayed, before);
        Ok(())
    }
}
