//! Selection belongs to one browsing list; only the page may change.
use super::*;
use crate::ui::theme::{INK_FILL, PAPER};

/// The checkbox is visual only. The entire cell remains the tap target.
pub(super) fn badge_rect(front: Rect, t: &Theme) -> Rect {
    let size = t.mm(4.4);
    let inset = t.mm(1.0);
    Rect::new(front.right() - size - inset, front.y + inset, size, size)
}

pub(super) fn row_badge_rect(cell: Rect, t: &Theme) -> Rect {
    let size = t.mm(4.4);
    Rect::new(cell.right() - size - t.mm(1.5), cell.center().y - size / 2, size, size)
}

pub(super) fn draw_checkbox(cx: &mut DrawCx, badge: Rect, selected: bool) {
    let t = cx.theme;
    let radius = t.mm(0.85) as f32;
    let halo = 2 * t.border;
    cx.canvas.fill_rounded_rect(badge.inset(-halo), radius + halo as f32, PAPER);
    if selected {
        cx.canvas.fill_rounded_rect(badge, radius, INK_FILL);
        cx.icon(Icon::Check, badge, t.mm(3.), PAPER);
    } else {
        cx.canvas.stroke_rounded_rect(badge, radius, t.border as f32, INK);
    }
}

pub(super) struct Selection {
    pub(super) items: HashSet<Target>,
    count: Rect,
    pub(super) all: Button,
    pub(super) delete: Button,
    pub(super) move_items: Button,
    pub(super) paste: Button,
    pub(super) carrying: bool,
    pub(super) cancel: Button,
    /// False in Browse by's groups, where nothing moves.
    pub(super) can_move: bool,
}
impl Selection {
    /// Carrying, the count and the bar's buttons, for `NormalVisual`.
    pub(super) fn visual_state(&self) -> (bool, usize, [bool; 5]) {
        let buttons = [&self.cancel, &self.paste, &self.move_items, &self.all, &self.delete];
        (self.carrying, self.items.len(), buttons.map(Button::is_pressed))
    }
    pub(super) fn new(t: &Theme, screen: Rect, target: Target) -> Self {
        let t = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let mut result = Self {
            items: HashSet::from([target]),
            count: Rect::default(),
            all: Button::control("Select all", ButtonKind::Text),
            delete: Button::control("Delete", ButtonKind::Text),
            move_items: Button::control("Move", ButtonKind::Text),
            paste: Button::control("Paste here", ButtonKind::Secondary),
            cancel: Button::control("Cancel", ButtonKind::Text),
            carrying: false,
            can_move: true,
        };
        result.place(&t, screen);
        result
    }
    fn without_move(&mut self, _t: &Theme) {
        self.can_move = false;
        self.move_items.enabled = false;
    }
    pub(super) fn place(&mut self, t: &Theme, screen: Rect) {
        let v = crate::ui::layout::ReferenceViewport::new(screen);
        self.count = v.rect(15., 47., if screen.w > screen.h { 408. } else { 330. }, 44.);
        if screen.w > screen.h {
            for (i, button) in
                [&mut self.all, &mut self.move_items, &mut self.delete, &mut self.cancel].into_iter().enumerate()
            {
                button.place(v.rect(428., 89. + i as f32 * 46., 48., 44.), t);
            }
            if self.carrying {
                self.paste.place(v.rect(416., 135., 60., 44.), t);
                self.cancel.place(v.rect(416., 181., 60., 44.), t);
            }
        } else {
            for (i, button) in
                [&mut self.all, &mut self.move_items, &mut self.delete, &mut self.cancel].into_iter().enumerate()
            {
                button.place(v.rect(5. + i as f32 * 69.25, 435., 69.25, 44.), t);
            }
            self.paste.place(v.rect(5., 435., 138.5, 44.), t);
            if self.carrying {
                self.cancel.place(v.rect(143.5, 435., 138.5, 44.), t);
            }
        }
    }
    pub(super) fn reserve_pager(&mut self, t: &Theme, screen: Rect, left: i32) {
        if screen.w > screen.h {
            return;
        }
        let start = screen.x + t.px(5.);
        let width = (left - start).max(0);
        let y = self.cancel.rect().y;
        if self.carrying {
            for (i, button) in [&mut self.paste, &mut self.cancel].into_iter().enumerate() {
                button.place(Rect::new(start + width * i as i32 / 2, y, width / 2, t.px(44.)), t);
            }
        } else {
            for (i, button) in
                [&mut self.all, &mut self.move_items, &mut self.delete, &mut self.cancel].into_iter().enumerate()
            {
                button.place(
                    Rect::new(start + width * i as i32 / 4, screen.bottom() - t.px(45.), width / 4, t.px(44.)),
                    t,
                );
            }
        }
    }
    pub(super) fn draw(&mut self, cx: &mut DrawCx) {
        self.delete.enabled = !self.items.is_empty();
        self.move_items.enabled = self.can_move && !self.items.is_empty();
        if !self.carrying {
            let t = cx.theme;
            let rect = Rect { y: self.count.y + t.px(28.), h: t.px(14.), ..self.count };
            cx.line(
                &format!("{} selected", self.items.len()),
                t.body.size(t.px_f32(10.)).gray(INK2),
                rect,
                HAlign::Left,
            );
        }
        if self.carrying {
            draw_action(cx, &self.paste, Some(Icon::FolderInput), true, self.count.w > cx.theme.px(350.));
        } else {
            let landscape = self.count.w > cx.theme.px(350.);
            draw_action(cx, &self.all, None, false, landscape);
            draw_action(cx, &self.move_items, Some(Icon::FolderInput), false, landscape);
            draw_action(cx, &self.delete, Some(Icon::Trash), false, landscape);
        }
        draw_action(cx, &self.cancel, Some(Icon::Close), false, self.count.w > cx.theme.px(350.));
    }
}
impl Books {
    pub(super) fn selectable(&self) -> Vec<Target> {
        if self.is_home() {
            return Vec::new();
        }
        // Folders holding a library folder can be neither deleted nor moved.
        self.folders
            .iter()
            .chain(self.browsing.empty_paths.iter())
            .filter(|p| !self.folder_protected(p))
            .cloned()
            .map(Target::Folder)
            .chain(self.books.iter().map(|b| Target::Book(b.id.clone())))
            .collect()
    }
    pub(super) fn retain_selection(&mut self) {
        if self.selection.as_ref().is_none_or(|s| s.carrying) {
            return;
        }
        let available: HashSet<_> = self.selectable().into_iter().collect();
        if let Some(selection) = &mut self.selection {
            selection.items.retain(|item| available.contains(item) || matches!(item, Target::Folder(path) if self.collections.folders.contains_key(path) && !self.roots.iter().any(|root| root.starts_with(path))));
        }
    }
    pub(super) fn start_selection(&mut self, target: Target, cx: &mut EventCx) {
        if !self.selectable().contains(&target) {
            return;
        }
        if let Some(search) = &mut self.search {
            search.field.focused = false;
            search.keyboard.visible = false;
        }
        let t = self.library_theme(cx.theme);
        let mut selection = Selection::new(&t, self.screen, target);
        if self.search.is_none() && self.in_groups() {
            selection.without_move(cx.theme);
        }
        self.selection = Some(selection);
        self.update_header_rect(cx.theme);
        cx.refresh(self.screen, RefreshMode::Ui);
    }
    pub(super) fn end_selection(&mut self, cx: &mut EventCx) {
        // Never drop a paste midway: its finished moves must reach the index
        // and the paused library worker must resume.
        if self.mutation_waiting() {
            self.cancel_after_move();
            cx.redraw();
            return;
        }
        if self.pasting() {
            self.finish_paste(PasteEnd::Cancelled, cx);
            return;
        }
        self.carry = None;
        if self.selection.take().is_some() {
            self.update_header_rect(cx.theme);
            cx.refresh(self.screen, RefreshMode::Ui);
        }
    }
    pub(super) fn toggle_selection(&mut self, index: usize) {
        let target = self
            .folders
            .get(index)
            .cloned()
            .map(Target::Folder)
            .or_else(|| self.grid_book(index).map(|b| Target::Book(b.id.clone())));
        if let Some(target) = target.filter(|item| !matches!(item, Target::Folder(p) if self.folder_protected(p)))
            && let Some(selection) = &mut self.selection
            && !selection.items.remove(&target)
        {
            selection.items.insert(target);
        }
    }
    pub(super) fn selecting(&self) -> bool {
        self.selection.as_ref().is_some_and(|s| !s.carrying)
    }
    /// The caption surface follows the existing selection identity, never carry or protected items.
    pub(super) fn selected_caption(&self, target: &Target) -> bool {
        self.selection.as_ref().is_some_and(|s| !s.carrying && s.items.contains(target))
            && !matches!(target, Target::Folder(p) if self.folder_protected(p))
    }
    pub(super) fn draw_tick(&self, cx: &mut DrawCx, target: Target, cell: Rect, front: Rect) {
        let Some(selection) = &self.selection else { return };
        if matches!(&target, Target::Folder(p) if self.folder_protected(p)) {
            return;
        }
        if selection.carrying {
            if matches!(target, Target::Book(_)) {
                cx.canvas.fade_rect(cell);
            }
            return;
        }
        let badge = if self.list() { row_badge_rect(cell, cx.theme) } else { badge_rect(front, cx.theme) };
        draw_checkbox(cx, badge, selection.items.contains(&target));
    }
    pub(super) fn selection_controls(&mut self, g: &Gesture, cx: &mut EventCx) -> bool {
        let paste_enabled = self.paste_reason().is_none();
        let Some(selection) = &mut self.selection else { return false };
        if selection.cancel.on_gesture(g) {
            self.end_selection(cx);
            return true;
        }
        if selection.carrying {
            selection.paste.enabled = paste_enabled;
            if selection.paste.on_gesture(g) {
                self.start_paste(cx);
            }
            return !matches!(g, Gesture::Swipe { .. }) && self.selection_region(g.pos(), cx.theme);
        }
        selection.move_items.enabled = !selection.items.is_empty();
        if selection.can_move && selection.move_items.on_gesture(g) {
            let targets = self.selected_targets();
            self.start_move(targets, cx);
            return true;
        }
        if selection.all.on_gesture(g) {
            let available: HashSet<_> = self.selectable().into_iter().collect();
            let selection = self.selection.as_mut().unwrap();
            if selection.items == available {
                selection.items.clear();
            } else {
                selection.items = available;
            }
            return true;
        }
        // Enabled state also follows input before the next draw (scripted input).
        selection.delete.enabled = !selection.items.is_empty();
        if selection.delete.on_gesture(g) {
            self.ask_delete_selection(cx);
            return true;
        }
        // Hidden ordinary header buttons must never receive this touch.
        !matches!(g, Gesture::Swipe { .. }) && self.selection_region(g.pos(), cx.theme)
    }
    fn selection_region(&self, point: Point, _t: &Theme) -> bool {
        let v = crate::ui::layout::ReferenceViewport::new(self.screen);
        if self.screen.w > self.screen.h {
            v.rect(424., 46., 56., 314.).contains(point)
        } else {
            v.rect(0., 435., 282., 45.).contains(point)
        }
    }
    pub(super) fn toggle_target(&mut self, target: Target) {
        if !self.selectable().contains(&target) {
            return;
        }
        if let Some(selection) = &mut self.selection
            && !selection.carrying
            && !selection.items.remove(&target)
        {
            selection.items.insert(target);
        }
    }
    fn selected_targets(&self) -> Vec<Target> {
        // Use list order, not hash order, for reproducible deletion and reports.
        self.selectable()
            .into_iter()
            .filter(|item| self.selection.as_ref().is_some_and(|s| s.items.contains(item)))
            .collect()
    }
    pub(super) fn delete_items(&self, targets: &[Target]) -> Vec<files::DeleteItem> {
        targets
            .iter()
            .filter_map(|target| match target {
                Target::Book(id) => self.book(id).map(files::DeleteItem::book),
                Target::Folder(path) => Some(files::DeleteItem::Folder(path.clone())),
                Target::Group(..) => None,
            })
            .collect()
    }
    fn ask_delete_selection(&mut self, cx: &mut EventCx) {
        let targets = self.selected_targets();
        if targets.is_empty() {
            return;
        }
        let mut confirm = ConfirmDelete::management(
            cx.theme,
            self.screen,
            ConfirmRequest::CountSelection(targets),
            "Delete selection?",
            String::new(),
        );
        confirm.start_counting();
        self.overlay = Some(Overlay::Confirm(confirm));
    }
    pub(super) fn delete_selection(&mut self, targets: Vec<Target>, cx: &mut EventCx) {
        // Selection already excludes these; roots can't change during a confirmation.
        if targets.iter().any(|t| matches!(t, Target::Folder(p) if self.folder_protected(p))) {
            if self.overlay.take().is_some() {
                cx.redraw();
            }
            return;
        }
        self.request_delete(DeleteOperation::Selection(self.delete_items(&targets)));
    }
    pub(super) fn apply_selection_delete(
        &mut self,
        item_count: usize,
        result: files::BatchDeletion,
        changes: Vec<(u64, PathChange)>,
        save_error: Option<String>,
        cx: &mut EventCx,
    ) {
        self.overlay.take_if(
            |o| matches!(o, Overlay::Confirm(c) if c.working && matches!(c.target, ConfirmRequest::Selection(_))),
        );
        let failed = !result.errors.is_empty();
        if !failed {
            self.selection = None;
        }
        for id in &result.removed_books {
            self.forget_deleted(id);
        }
        if !changes.is_empty() {
            self.apply_changes(changes, cx);
        } else {
            self.update_header_rect(cx.theme);
            cx.refresh(self.screen, RefreshMode::Clean);
        }
        if failed {
            let items: HashSet<_> = result
                .remaining
                .iter()
                .map(|item| match item {
                    files::DeleteItem::Book { id, .. } => Target::Book(id.clone()),
                    files::DeleteItem::Folder(path) => Target::Folder(path.clone()),
                })
                .collect();
            if let Some(first) = items.iter().next().cloned() {
                let mut selection = Selection::new(&self.library_theme(cx.theme), self.screen, first);
                selection.items = items;
                self.selection = Some(selection);
                self.update_header_rect(cx.theme);
            }
        }
        let sidecars = result.sidecar_errors.len();
        let mut persistence = result.state_errors;
        if let Some(error) = save_error
            && !persistence.contains(&error)
        {
            persistence.push(error);
        }
        let save_error = (!persistence.is_empty()).then(|| persistence.join("\n"));
        if result.errors.is_empty() && sidecars == 0 && save_error.is_none() {
            cx.toast(format!("Deleted {}", counted(result.deleted, "item")), None);
        } else {
            if !result.errors.is_empty() {
                self.library.rescan();
            }
            let mut report = format!(
                "Deleted {} of {}.\nRemaining: {}.\n\n{}",
                result.deleted,
                item_count,
                result.remaining.len(),
                result.errors.join("\n\n")
            );
            if sidecars > 0 {
                report.push_str("\n\nDeleted, but their KOReader data stayed behind:\n\n");
                report.push_str(&result.sidecar_errors.join("\n\n"));
            }
            if let Some(error) = save_error
                && !report.contains(&error)
            {
                report.push_str("\n\nPersistence: ");
                report.push_str(&error);
            }
            report.push_str("\n\nCompleted deletions stay in place. Close this report and review remaining items. Delete remaining items only through a fresh confirmation. Rescan Library to retry derived cleanup; review named KOReader paths separately.");
            if failed {
                self.retain_existing_failure_report("Deletion incomplete", report, cx);
            } else {
                self.retain_failure_report("Deletion cleanup incomplete", report, cx);
            }
        }
    }
}

/// Names what a selection delete removes, counting what is inside its folders.
pub(super) fn selection_delete_message(contents: &files::Contents, has_folders: bool) -> String {
    let mut parts = Vec::new();
    if contents.books > 0 {
        let progress = if contents.books == 1 { "its" } else { "their" };
        parts.push(format!("{} and {progress} reading progress", counted(contents.books, "book")));
    }
    if contents.folders > 0 {
        parts.push(counted(contents.folders, "folder"));
    }
    if contents.other_files > 0 {
        parts.push(counted(contents.other_files, "other file"));
    }
    if has_folders {
        format!("The selection and everything in its folders will be removed from this device: {}.", parts.join(", "))
    } else {
        format!("{} will be removed from this device.", parts.join(", "))
    }
}

/// Paint the approved horizontal/vertical contextual controls over the same
/// native Button owners and their disjoint 44 px input allocations.
fn draw_action(cx: &mut DrawCx, button: &Button, icon: Option<Icon>, primary: bool, landscape: bool) {
    let t = cx.theme;
    let r = button.rect();
    let fg = if button.enabled { INK } else { crate::ui::theme::DISABLED_TEXT };
    if primary {
        cx.canvas.stroke_rounded_rect(
            r,
            t.px_f32(3.),
            t.px_f32(1.),
            if button.enabled { INK } else { crate::ui::theme::DIVIDER },
        );
    }
    if button.is_pressed() {
        cx.fill(r, crate::ui::theme::ROW);
    }
    let style = t.body.size(t.px_f32(10.)).gray(fg);
    let width = cx.text.width(&button.label, style).ceil() as i32;
    if landscape {
        if let Some(icon) = icon {
            cx.icon(icon, Rect::new(r.x, r.y + t.px(5.), r.w, t.px(16.)), t.px(14.), fg);
        }
        cx.line(
            &button.label,
            style,
            Rect::new(
                r.x,
                r.y + if icon.is_some() { t.px(22.) } else { 0 },
                r.w,
                if icon.is_some() { t.px(16.) } else { r.h },
            ),
            HAlign::Center,
        );
    } else {
        let group = width + if icon.is_some() { t.px(18.) } else { 0 };
        let x = r.x + (r.w - group) / 2;
        if let Some(icon) = icon {
            cx.icon(icon, Rect::new(x, r.y, t.px(14.), r.h), t.px(13.), fg);
        }
        cx.line(
            &button.label,
            style,
            Rect::new(x + if icon.is_some() { t.px(18.) } else { 0 }, r.y, width, r.h),
            HAlign::Center,
        );
    }
}
