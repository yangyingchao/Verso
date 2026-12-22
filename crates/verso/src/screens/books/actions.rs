//! Book, folder and group menus, marking finished, naming folders, and
//! deleting books and folders.
use super::selection::selection_delete_message;
use super::*;

impl Books {
    fn can_select_in_library(&self, id: &str) -> bool {
        !self.is_home()
            || self.full_book(id).is_some_and(|b| b.available && self.roots.iter().any(|root| b.path.starts_with(root)))
    }
    pub(super) fn open_menu(&mut self, id: String, anchor: Point, t: &Theme) {
        let state = match self.states.get(&id) {
            Some(state) => state.clone(),
            None if self.states_loaded => BookState::default(),
            None => self.store.book(&id),
        };
        let mut items = vec![(Some(Icon::BookOpen), "Open".into()), (Some(Icon::Info), "Details".into())];
        if self.book(&id).is_some_and(|b| b.metadata.synopsis == Some(true)) {
            items.push((Some(Icon::List), "Synopsis".into()));
        }
        if state.finished {
            items.push((Some(Icon::Unfinished), "Mark unfinished".into()));
        } else if state.did_not_finish {
            items.push((Some(Icon::Finished), "Mark finished".into()));
            items.push((Some(Icon::Unfinished), "Mark unfinished".into()));
        } else {
            items.push((Some(Icon::Finished), "Mark finished".into()));
            if !state.position.0.is_empty() || state.last_opened > 0 {
                items.push((Some(Icon::DidNotFinish), "Mark did not finish".into()));
            }
        }
        // Pinning never changes a reading status: did-not-finish books can't be
        // pinned, and with Recent books off a pin would show nowhere.
        if state.pinned() {
            items.push((Some(Icon::PinOff), "Unpin from Home".into()));
        } else if !state.did_not_finish && self.home_recent_books {
            items.push((Some(Icon::Pin), "Pin to Home".into()));
        }
        if self.is_home()
            && (state.continues()
                || state.pinned()
                || (state.last_opened > 0
                    && !state.hidden_from_continue
                    && !state.did_not_finish
                    && (!state.finished || state.rereading)))
        {
            items.push((Some(Icon::RemoveFromHome), "Remove from Home".into()));
        }
        if self.can_select_in_library(&id) {
            items.push((Some(Icon::SquareCheck), if self.is_home() { "Select in Library" } else { "Select" }.into()));
        }
        // Moving is about folders: not in Search's or Browse by's groups.
        if !self.is_home() && !(self.search.is_none() && self.in_groups()) {
            items.push((Some(Icon::FolderInput), "Move".into()));
        }
        items.push((Some(Icon::Trash), "Delete…".into()));
        // Keep the top bar readable; on a short screen the menu opens beside the book.
        let v = crate::ui::layout::ReferenceViewport::new(self.screen);
        let top = if self.is_home() { v.rect(0., 46., 0., 0.).y } else { self.path_rect.bottom() };
        let title =
            self.full_book(&id).or_else(|| self.book(&id)).map(|b| b.metadata.title.clone()).unwrap_or_default();
        let menu = PopupMenu::book(items, title, self.screen, top, t, self.store.settings().pagination_swipe);
        self.overlay = Some(Overlay::Menu(Target::Book(id), menu));
        self.home_view.gesture.cancel();
        self.home_view.continue_press = Press::default();
        self.grid.on_gesture(&Gesture::Cancel(anchor));
    }
    /// Reads the book's synopsis from its file and shows it.
    pub(super) fn show_synopsis(&mut self, id: &str, cx: &mut EventCx) {
        let Some(book) = self.book(id) else { return };
        let started = std::time::Instant::now();
        match library::read_synopsis(&book.path) {
            Ok(Some(text)) => {
                let html = synopsis_html(&text);
                let mut synopsis = Synopsis::new(cx.theme, self.screen, &html, &book.metadata.title);
                synopsis.swipe = self.store.settings().pagination_swipe;
                self.overlay = Some(Overlay::Synopsis(synopsis));
                log::debug!("synopsis read in {:?}", started.elapsed());
            }
            Ok(None) => cx.toast("This book has no synopsis", None),
            Err(e) => cx.toast(format!("Couldn't read the synopsis: {e:#}"), None),
        }
    }
    /// Whether the reading states of `ids` are all cached. A few missing
    /// records are read here; more are left to a worker warm-up, since a
    /// large folder's reads would hold the UI thread, and callers make do
    /// without them until it lands (`relabel_mark_all`).
    pub(super) fn ensure_states(&mut self, ids: &[String]) -> bool {
        if self.states_loaded {
            return true;
        }
        let mut missing: Vec<_> = ids.iter().map(String::as_str).filter(|id| !self.states.contains_key(*id)).collect();
        missing.sort_unstable();
        missing.dedup();
        if missing.len() > LISTED_STATES {
            self.request_states(missing.len());
            return false;
        }
        for id in missing {
            self.states.insert(id.to_owned(), self.store.book(id));
        }
        true
    }
    /// Whether a book is finished, from the cached states: call
    /// `ensure_states` first.
    pub(super) fn is_finished(&self, id: &str) -> bool {
        self.states.get(id).is_some_and(|state| state.finished)
    }
    /// A folder or group menu's "Mark all" item for its books `ids`. Until
    /// their states are known it offers Mark all finished.
    pub(super) fn mark_all_item(&mut self, ids: &[String]) -> (Option<Icon>, String) {
        if self.ensure_states(ids) && !ids.is_empty() && ids.iter().all(|id| self.is_finished(id)) {
            (Some(Icon::Unfinished), "Mark all unfinished".into())
        } else {
            (Some(Icon::Finished), "Mark all finished".into())
        }
    }
    /// Corrects an open folder or group menu's "Mark all" item once every
    /// state is loaded; true when it changed.
    pub(super) fn relabel_mark_all(&mut self) -> bool {
        if !self.states_loaded {
            return false;
        }
        let Some(Overlay::Menu(target, menu)) = &self.overlay else { return false };
        let Some(i) = menu.items.iter().position(|(_, label)| label.starts_with("Mark all ")) else { return false };
        let ids = match target {
            Target::Folder(path) => self.folder_book_ids(path),
            Target::Group(group, series) => {
                match self.tiles.iter().find(|t| &t.group == group && &t.series == series) {
                    Some(tile) => self.tile_ids(tile),
                    None => return false,
                }
            }
            _ => return false,
        };
        let item = self.mark_all_item(&ids);
        let Some(Overlay::Menu(_, menu)) = &mut self.overlay else { return false };
        if menu.items[i] == item {
            return false;
        }
        menu.items[i] = item;
        true
    }
    pub(super) fn mark_book(&mut self, id: &str, finished: bool, cx: &mut EventCx) {
        let Some(book) = self.index.books.iter().find(|b| b.id == id).or_else(|| self.book(id)) else {
            cx.toast("Book unavailable. Rescan Library.", None);
            return;
        };
        self.store.select_home_book(book);
        if book.fingerprint.len() == 64 {
            let title = book.metadata.title.clone();
            self.queue_marks(&title, &[id.to_owned()], finished, false);
            return;
        }
        let at = crate::update::unix_now();
        let result = self.store.library_status(book, true, |state| {
            state.mark_finished(finished, at);
            Ok(())
        });
        match result {
            Ok((_, state, history)) => {
                self.set_book_state(id.to_owned(), state);
                self.state_changed(cx);
                if let Some(notice) = history.notice() {
                    cx.toast(notice, None);
                } else if !finished {
                    cx.toast("Marked unfinished. Reading history kept.", None);
                } else if !self.status_result_visible(id) {
                    cx.toast("Marked finished", None);
                }
            }
            Err(e) => cx.toast(format!("Couldn't save book status: {e}"), None),
        }
    }
    pub(super) fn mark_did_not_finish(&mut self, id: &str, cx: &mut EventCx) {
        let Some(book) = self.index.books.iter().find(|b| b.id == id).or_else(|| self.book(id)) else {
            cx.toast("Book unavailable. Rescan Library.", None);
            return;
        };
        self.store.select_home_book(book);
        if book.fingerprint.len() == 64 {
            let title = book.metadata.title.clone();
            self.queue_marks(&title, &[id.to_owned()], false, true);
            return;
        }
        let at = crate::update::unix_now();
        let result = self.store.library_status(book, false, |state| {
            state.mark_did_not_finish(true, at);
            Ok(())
        });
        match result {
            Ok((_, state, _)) => {
                self.set_book_state(id.to_owned(), state);
                self.state_changed(cx);
                if !self.status_result_visible(id) {
                    cx.toast("Marked did not finish", None);
                }
            }
            Err(e) => cx.toast(format!("Couldn't save book status: {e}"), None),
        }
    }
    /// Both counts can fall short (a partial Home before its first rebuild,
    /// states still warming up), so the cap takes the larger.
    pub(super) fn pinned_count(&self) -> usize {
        let known = self
            .index
            .books
            .iter()
            .filter(|b| b.available && self.states.get(&b.id).is_some_and(BookState::pinned))
            .count();
        known.max(self.home.pinned_count())
    }
    pub(super) fn set_pinned(&mut self, id: &str, pinned: bool, cx: &mut EventCx) {
        if let Some(book) = self.book(id) {
            self.store.select_home_book(book);
        }
        let current = match self.store.book_to_edit(id) {
            Ok(state) => state,
            Err(e) => {
                cx.toast(format!("Couldn't save book status: {e:#}"), None);
                return;
            }
        };
        if pinned && current.did_not_finish {
            return;
        }
        if pinned && !current.pinned() && self.pinned_count() >= library::home::MAX_PINNED {
            cx.toast(format!("Up to {} books can be pinned. Unpin one first.", library::home::MAX_PINNED), None);
            return;
        }
        let count = self.pinned_count();
        let max_pinned = self.home.books.iter().map(|e| e.status.pinned_at).max().unwrap_or(0);
        let result = self.store.update_book(id, |state| {
            anyhow::ensure!(!pinned || !state.did_not_finish, "This book is marked did not finish");
            anyhow::ensure!(
                !pinned || state.pinned() || count < library::home::MAX_PINNED,
                "Up to {} books can be pinned. Unpin one first.",
                library::home::MAX_PINNED
            );
            if pinned {
                state.pinned_at = crate::update::unix_now().max(max_pinned + 1);
                state.hidden_from_continue = false;
            } else {
                state.pinned_at = 0;
            }
            Ok(())
        });
        match result {
            Ok((_, state)) => {
                self.set_book_state(id.to_owned(), state);
                self.state_changed(cx);
                cx.toast(if pinned { "Pinned to Home" } else { "Unpinned from Home" }, None);
            }
            Err(e) => cx.toast(format!("Couldn't save book status: {e}"), None),
        }
    }
    pub(super) fn hide_from_continue(&mut self, id: &str, cx: &mut EventCx) {
        if let Some(book) = self.book(id) {
            self.store.select_home_book(book);
        }
        let result = self.store.update_book(id, |state| {
            state.hidden_from_continue = true;
            state.pinned_at = 0;
            Ok(())
        });
        match result {
            Ok((_, state)) => {
                self.set_book_state(id.to_owned(), state);
                self.state_changed(cx);
                cx.toast("Removed from Home", None);
            }
            Err(e) => cx.toast(format!("Couldn't save book status: {e}"), None),
        }
    }
    /// After the KOReader import wrote many states (and rebuilt Home and the
    /// opened order): forget every cached state and reload what's shown. A
    /// warm-up still under way would bring old states back, so it's dropped.
    pub(super) fn reload_bulk_states(&mut self, cx: &mut EventCx) {
        let saves = self.store.bulk_saves();
        if saves == self.bulk_saves_seen {
            return;
        }
        self.bulk_saves_seen = saves;
        self.states.clear();
        self.states_loaded = false;
        self.index_states_changed();
        self.warm_seq = self.warm_seq.wrapping_add(1);
        self.warm_due = true;
        self.previews.forget_order();
        self.opened_touched = true;
        // A summary the worker is about to leave predates the import: the
        // fresh one asked for follows it.
        self.reload_home();
        self.library.refresh_home();
        // An open book's return to the library reloads the rest then.
        if self.reader.is_none() {
            self.apply_pending(cx);
            self.refresh(cx.theme);
        }
    }
    /// Home and the open list follow a finished or hidden flag.
    fn state_changed(&mut self, cx: &mut EventCx) {
        self.reload_home();
        self.library.refresh_home();
        self.apply_pending(cx);
        if self.reader.is_none() && !self.overlay_open() {
            self.refresh(cx.theme);
        }
    }
    /// Ids of the available books in `folder` and its subfolders.
    pub(super) fn folder_book_ids(&self, folder: &std::path::Path) -> Vec<String> {
        self.index.books.iter().filter(|b| b.available && b.path.starts_with(folder)).map(|b| b.id.clone()).collect()
    }
    pub(super) fn ask_mark_folder(&mut self, path: PathBuf, finished: bool, cx: &mut EventCx) {
        let ids = self.folder_book_ids(&path);
        self.ask_mark_books(collections::name(&path), ids, finished, true, cx);
    }
    /// Asks before marking `ids`, the books of the folder or group `name`
    /// (a folder's include its subfolders').
    pub(super) fn ask_mark_books(
        &mut self,
        name: String,
        ids: Vec<String>,
        finished: bool,
        folder: bool,
        cx: &mut EventCx,
    ) {
        // The choice follows the menu's label; without the states (the
        // worker still loading them) the count is left out.
        let count = if self.ensure_states(&ids) {
            counted(ids.iter().filter(|id| self.is_finished(id) != finished).count(), "book")
        } else {
            "the books".into()
        };
        let place = if folder { format!("“{name}” and its subfolders") } else { format!("“{name}”") };
        let (title, message, action, icon) = if finished {
            (
                if folder { "Mark folder finished?" } else { "Mark all finished?" },
                format!("Mark {count} in {place} as finished? Reading positions are kept."),
                "Mark finished",
                Icon::Finished,
            )
        } else {
            (
                if folder { "Mark folder unfinished?" } else { "Mark all unfinished?" },
                format!("Mark {count} in {place} as unfinished? They return to where you stopped reading."),
                "Mark unfinished",
                Icon::Unfinished,
            )
        };
        self.overlay = Some(Overlay::Confirm(ConfirmDelete::with_action(
            cx.theme,
            self.screen,
            ConfirmRequest::Mark(name, ids, finished),
            title,
            message,
            action,
            icon,
        )));
    }
    /// Dispatches the whole batch to the library worker. Only titles are
    /// resolved here; all directory and record I/O belongs to the worker.
    pub(super) fn mark_books(&mut self, name: &str, ids: &[String], finished: bool) {
        self.queue_marks(name, ids, finished, false);
    }
    fn queue_marks(&mut self, name: &str, ids: &[String], finished: bool, did_not_finish: bool) {
        // A folder's subfolders and a group's books aren't all shown: name
        // them from the index for the reading statistics.
        let indexed: HashMap<&str, &Book> = self.index.books.iter().map(|b| (b.id.as_str(), b)).collect();
        let sources = ids
            .iter()
            .filter_map(|id| {
                indexed.get(id.as_str()).copied().or_else(|| self.book(id)).map(|book| {
                    (id.clone(), (book.path.clone(), book.fingerprint.clone(), crate::stats::Title::of(book)))
                })
            })
            .collect();
        self.mark_seq = self.mark_seq.wrapping_add(1);
        self.pending_marks.push_back(self.mark_seq);
        self.library.mark_finished(MarkFinishedRequest {
            seq: self.mark_seq,
            name: name.to_owned(),
            ids: ids.to_vec(),
            finished,
            did_not_finish,
            sources,
            since: self.store.book_saves(),
            occurred_at: crate::update::unix_now(),
        });
    }
    /// Applies a finished-state worker reply on the UI thread, including the
    /// states written before a partial failure.
    pub(super) fn apply_mark_finished(&mut self, result: MarkFinishedResult, cx: &mut EventCx) {
        if self.pending_marks.front() != Some(&result.seq) {
            return;
        }
        self.pending_marks.pop_front();
        let closed = self
            .overlay
            .take_if(|o| matches!(o, Overlay::Confirm(c) if c.working && matches!(c.target, ConfirmRequest::Mark(..))))
            .is_some();
        let MarkFinishedResult { name, finished, did_not_finish, history_kept, history, changed, error, .. } = result;
        let count = changed.len();
        for (id, state) in changed {
            self.set_book_state(id, state);
        }
        if count > 0 {
            self.state_changed(cx);
        }
        if closed {
            cx.redraw();
        }
        let word = if did_not_finish {
            "did not finish"
        } else if finished {
            "finished"
        } else {
            "unfinished"
        };
        if let Some(error) = error {
            let report = format!(
                "Couldn't save book status: {error:#}. {} marked.\n{}\nGroup: {name}\nCompleted changes stay saved. Close this report and review the current book states before explicitly marking the remaining books again.",
                counted(count, "book"),
                history.notice().unwrap_or("")
            );
            self.retain_failure_report("Book status incomplete", report, cx);
        } else if let Some(notice) = history.notice() {
            self.retain_failure_report("Reading history incomplete", format!("{notice}\n\n{} marked {word}.\nGroup: {name}\nDo not mark the books again just to retry history. No automatic recovery is pending.", counted(count, "book")), cx);
        } else {
            let kept = if history_kept { ". Reading history kept." } else { "" };
            cx.toast(format!("Marked {} in “{name}” {word}{kept}", counted(count, "book")), None);
        }
    }
    pub(super) fn folder_protected(&self, path: &std::path::Path) -> bool {
        self.roots.iter().any(|r| r.starts_with(path))
    }
    /// A new folder must land inside a library folder, or no scan would ever
    /// show it. A folder that only contains a root lies outside every one,
    /// and nothing can be made in a library folder that is missing.
    pub(super) fn folder_creatable(&self, path: &std::path::Path) -> bool {
        self.roots.iter().any(|r| path.starts_with(r) && !self.missing_roots.contains(r))
    }
    pub(super) fn open_folder_menu(&mut self, path: PathBuf, anchor: Point, t: &Theme) {
        let ids = self.folder_book_ids(&path);
        let mark_all = self.mark_all_item(&ids);
        let items = vec![
            (Some(Icon::Folder), "Open".into()),
            (Some(Icon::Info), "Details".into()),
            (Some(Icon::Search), "Search in this folder".into()),
            mark_all,
            (Some(Icon::FolderPlus), "New folder…".into()),
            (Some(Icon::SquareCheck), "Select".into()),
            (Some(Icon::FolderInput), "Move".into()),
            (Some(Icon::Pencil), "Rename…".into()),
            (Some(Icon::Trash), "Delete…".into()),
        ];
        let v = crate::ui::layout::ReferenceViewport::new(self.screen);
        let mut menu = PopupMenu::folder(
            items,
            collections::name(&path),
            self.screen,
            v.rect(0., 92., 0., 0.).y,
            t,
            self.store.settings().pagination_swipe,
        );
        let protected = self.folder_protected(&path);
        menu.set_enabled(3, !ids.is_empty());
        menu.set_enabled(4, self.folder_creatable(&path));
        menu.set_enabled(5, !protected);
        menu.set_enabled(6, !protected);
        menu.set_enabled(7, !protected);
        menu.set_enabled(8, !protected);
        self.overlay = Some(Overlay::Menu(Target::Folder(path), menu));
        self.grid.on_gesture(&Gesture::Cancel(anchor));
        self.browsing.empty_grid.on_gesture(&Gesture::Cancel(anchor));
    }
    pub(super) fn folder_details(&mut self, path: &std::path::Path, t: &Theme) {
        let count = self.collections.folders.get(path).map_or(0, |f| f.count);
        self.overlay = Some(Overlay::Details(Details::from_text(
            t,
            self.screen,
            "Folder details",
            format!(
                "{}\n\n{}, including subfolders\n\n{}",
                collections::name(path),
                counted(count, "book"),
                path.display()
            ),
        )));
    }
    pub(super) fn start_name(&mut self, operation: NameOperation, t: &Theme) {
        self.overlay =
            Some(Overlay::Name(NameSheet::new(t, self.screen, operation, &self.store.settings().keyboard_layouts)));
    }
    pub(super) fn submit_name(&mut self, cx: &mut EventCx) {
        let Some(Overlay::Name(sheet)) = &self.overlay else { return };
        if sheet.working {
            return;
        }
        if sheet.pending_save {
            self.library.rescan();
            if let Some(Overlay::Name(sheet)) = &mut self.overlay {
                sheet.error = "Retrying Library save…".into();
            }
            self.finish_name_save(cx);
            cx.redraw();
            return;
        }
        if files::folder_name(sheet.field.value()).is_err() {
            return;
        }
        let Some(identity) = sheet.identity.clone() else {
            if let Some(Overlay::Name(sheet)) = &mut self.overlay {
                sheet.error = "This folder no longer exists".into();
            }
            cx.redraw();
            return;
        };
        let request = DeleteOperation::Name {
            operation: sheet.operation.clone(),
            name: sheet.field.value().to_owned(),
            identity,
        };
        if let Some(Overlay::Name(sheet)) = &mut self.overlay {
            sheet.working = true;
            sheet.error = "Saving…".into();
            sheet.submit.enabled = false;
            sheet.cancel.enabled = false;
        }
        self.request_delete(request);
        cx.redraw();
    }
    pub(super) fn apply_name(
        &mut self,
        result: anyhow::Result<PathBuf>,
        changes: Vec<(u64, PathChange)>,
        save_error: Option<String>,
        cx: &mut EventCx,
    ) {
        let message = if matches!(&self.overlay, Some(Overlay::Name(s)) if matches!(s.operation, NameOperation::Create(_)))
        {
            "Folder created"
        } else {
            "Folder renamed"
        };
        match result {
            Ok(_) => {
                self.apply_changes(changes, cx);
                if let Some(error) = save_error {
                    if let Some(Overlay::Name(sheet)) = &mut self.overlay {
                        sheet.pending_save = true;
                        sheet.working = false;
                        sheet.error = error;
                        sheet.submit.label = "Retry saving".into();
                        sheet.submit.content_padding(0);
                        sheet.submit.enabled = true;
                        sheet.cancel.enabled = true;
                        sheet.keyboard.visible = false;
                        sheet.field.focused = false;
                    }
                } else {
                    self.overlay = None;
                    cx.toast(message, None);
                }
                cx.redraw();
            }
            Err(e) => {
                if !changes.is_empty() {
                    self.apply_changes(changes, cx);
                }
                if let Some(Overlay::Name(sheet)) = &mut self.overlay {
                    if let Some(incomplete) = e.downcast_ref::<files::IncompleteMove>() {
                        sheet.operation = NameOperation::Rename(incomplete.target.clone());
                        sheet.identity = files::Identity::read(&incomplete.target).ok();
                    }
                    sheet.working = false;
                    sheet.error = format!("{e:#}");
                    sheet.submit.enabled = true;
                    sheet.cancel.enabled = true;
                }
                cx.redraw();
            }
        }
    }
    pub(super) fn finish_name_save(&mut self, cx: &mut EventCx) {
        if matches!(&self.overlay,Some(Overlay::Name(sheet)) if sheet.pending_save)
            && self.library.check_mutations_saved().is_ok()
        {
            self.overlay = None;
            cx.toast("Folder change saved", None);
            cx.redraw();
        }
    }
    /// Applies queued edits to this view. A Home delete before browsing leaves
    /// the index unloaded; `prepare_browsing` replays the edits when it loads.
    pub(super) fn apply_changes(&mut self, changes: Vec<(u64, PathChange)>, cx: &mut EventCx) {
        self.warm_seq = self.warm_seq.wrapping_add(1);
        let text_files = self.store.settings().text_files();
        for (_, change) in &changes {
            change.apply_home(&mut self.home, &self.roots, &text_files);
            if self.browsing_ready {
                change.apply(&mut self.index);
            }
            if let PathChange::Move(from, to) = change {
                self.navigation.move_path(from, to);
            }
        }
        if self.browsing_ready
            && let Some(revision) = changes.iter().map(|(r, _)| *r).max()
        {
            self.index_revision = self.index_revision.max(revision);
        }
        self.changes.extend(changes);
        if self.browsing_ready {
            self.rebuild_collections();
            self.navigation.folder = self.collections.restore_for(self.navigation.folder.as_deref(), &self.roots);
            self.navigation.folder_pages.retain(|p, _| self.collections.folders.contains_key(p));
            self.restore_group();
            self.home.set_library_counts(self.collections.top_level_counts(&self.roots));
            if let Some(search) = &mut self.search {
                search.cache.sync(&self.index);
            }
        }
        let old_grid = self.grid.rect();
        self.refresh(cx.theme);
        self.save_navigation();
        if self.is_home() {
            cx.refresh(self.screen, RefreshMode::Clean);
        } else {
            self.refresh_grid(cx, old_grid);
        }
    }
    pub(super) fn ask_delete_folder(&mut self, path: PathBuf, cx: &mut EventCx) {
        if self.folder_protected(&path) {
            return;
        }
        let mut confirm = ConfirmDelete::management(
            cx.theme,
            self.screen,
            ConfirmRequest::CountItem(Target::Folder(path)),
            "Delete folder?",
            String::new(),
        );
        confirm.start_counting();
        self.overlay = Some(Overlay::Confirm(confirm));
    }
    pub(super) fn request_delete(&mut self, operation: DeleteOperation) {
        self.delete_seq = self.delete_seq.wrapping_add(1);
        self.pending_deletes.push_back(self.delete_seq);
        let receipt = match &self.overlay {
            Some(Overlay::Confirm(c)) => c.receipt.clone(),
            _ => None,
        };
        self.library.delete_files(DeleteRequest { seq: self.delete_seq, operation, receipt });
    }
    pub(super) fn count_delete_target(&mut self, request: ConfirmRequest) {
        let text_files = self.store.settings().text_files();
        let operation = match request {
            ConfirmRequest::CountItem(Target::Folder(path)) => DeleteOperation::CountFolder { path, text_files },
            ConfirmRequest::CountSelection(targets) => {
                DeleteOperation::CountSelection { items: self.delete_items(&targets), text_files }
            }
            _ => unreachable!("only a new folder or selection delete counts first"),
        };
        self.request_delete(operation);
    }
    /// Applies one ordered worker reply. A stale or duplicate reply changes nothing.
    pub(super) fn apply_delete(&mut self, result: DeleteResult, cx: &mut EventCx) {
        if self.pending_deletes.front() != Some(&result.seq()) {
            return;
        }
        self.pending_deletes.pop_front();
        match result {
            DeleteResult::Destination { path, result, .. } => self.apply_destination(path, result, cx),
            DeleteResult::Named { result, changes, save_error, .. } => self.apply_name(result, changes, save_error, cx),
            DeleteResult::Moved { result, changes, save_error, .. } => self.apply_move(result, changes, save_error, cx),
            DeleteResult::Rejected { error, .. } => {
                if self.mutation_waiting() {
                    self.apply_move(Err(anyhow::anyhow!(error)), Vec::new(), None, cx);
                } else if let Some(Overlay::Name(sheet)) = &mut self.overlay {
                    sheet.working = false;
                    sheet.submit.enabled = true;
                    sheet.cancel.enabled = true;
                    sheet.error = error;
                } else {
                    let context = match &self.overlay {
                        Some(Overlay::Confirm(c)) => c.message.clone(),
                        _ => "Reviewed deletion request".into(),
                    };
                    // The rejected receipt cannot be restored as a working confirmation.
                    self.overlay = None;
                    self.retain_failure_report("Deletion not performed", format!("{error}\n\n{context}\n\nClose this report, review the target and request a fresh confirmation. No destructive consent is retained."), cx);
                }
                cx.redraw();
            }
            DeleteResult::Contents { result, .. } => self.apply_delete_contents(result, cx),
            DeleteResult::Folder { path, deletion, changes, save_error, .. } => {
                self.apply_folder_delete(path, deletion, changes, save_error, cx)
            }
            DeleteResult::Selection { item_count, result, changes, save_error, .. } => {
                self.apply_selection_delete(item_count, result, changes, save_error, cx)
            }
        }
    }
    fn apply_delete_contents(
        &mut self,
        result: anyhow::Result<(files::Contents, files::DeleteReceipt)>,
        cx: &mut EventCx,
    ) {
        let request = match &self.overlay {
            Some(Overlay::Confirm(confirm))
                if confirm.working
                    && matches!(confirm.target, ConfirmRequest::CountItem(_) | ConfirmRequest::CountSelection(_)) =>
            {
                confirm.target.clone()
            }
            _ => return,
        };
        let (contents, receipt) = match result {
            Ok(preview) => preview,
            Err(e) => {
                let targets = match &request {
                    ConfirmRequest::CountItem(target) => vec![target.clone()],
                    ConfirmRequest::CountSelection(targets) => targets.clone(),
                    _ => vec![],
                };
                let context = targets
                    .iter()
                    .map(|target| match target {
                        Target::Folder(path) => path.display().to_string(),
                        Target::Book(id) => self
                            .book(id)
                            .map_or_else(|| id.clone(), |b| format!("{} · {}", b.metadata.title, b.path.display())),
                        Target::Group(name, _) => name.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                self.overlay = None;
                self.retain_failure_report("Couldn’t review deletion", format!("{e:#}\n\nTargets:\n{context}\n\nClose this report, check the target and choose Delete again to review a fresh count. Nothing was deleted."), cx);
                return;
            }
        };
        let (request, message) = match request {
            ConfirmRequest::CountItem(Target::Folder(path)) => {
                let message = folder_delete_message(&collections::name(&path), &contents);
                (ConfirmRequest::Item(Target::Folder(path)), message)
            }
            ConfirmRequest::CountSelection(targets) => {
                let has_folders = targets.iter().any(|t| matches!(t, Target::Folder(_)));
                let message = selection_delete_message(&contents, has_folders);
                (ConfirmRequest::Selection(targets), message)
            }
            _ => unreachable!("only folders and selections have their contents counted"),
        };
        let one = match &request {
            ConfirmRequest::Item(target) => Some(target),
            ConfirmRequest::Selection(targets) if targets.len() == 1 => targets.first(),
            _ => None,
        };
        let name = match one {
            Some(Target::Folder(path)) => Some(collections::name(path)),
            Some(Target::Book(id)) => self.book(id).map(|b| b.metadata.title.clone()),
            _ => None,
        };
        let intro = name.map(|name| format!("“{name}” will be permanently deleted."));
        let Some(Overlay::Confirm(confirm)) = &mut self.overlay else { return };
        let message = format!(
            "{message}\n\nHidden folder contents and applicable KOReader sidecars are removed. Verso annotations are kept."
        );
        let has_folders = match &request {
            ConfirmRequest::Item(Target::Folder(_)) => true,
            ConfirmRequest::Selection(targets) => targets.iter().any(|t| matches!(t, Target::Folder(_))),
            _ => false,
        };
        let folders = contents.folders + usize::from(matches!(&request, ConfirmRequest::Item(Target::Folder(_))));
        confirm.management_intro = intro;
        confirm.impact = Some((contents.books, folders, contents.other_files, has_folders));
        confirm.receipt = Some(receipt);
        confirm.finish_counting(request, message);
        cx.redraw();
    }
    pub(super) fn delete_target(&mut self, request: ConfirmRequest, cx: &mut EventCx) {
        let target = match request {
            ConfirmRequest::Item(target) => target,
            ConfirmRequest::Selection(targets) => {
                self.delete_selection(targets, cx);
                return;
            }
            ConfirmRequest::Mark(name, ids, finished) => {
                self.mark_books(&name, &ids, finished);
                return;
            }
            ConfirmRequest::CountItem(_) | ConfirmRequest::CountSelection(_) => return,
        };
        match target {
            Target::Book(id) => {
                self.overlay = None;
                self.delete(&id, cx);
            }
            Target::Group(..) => {
                if self.overlay.take().is_some() {
                    cx.redraw();
                }
            }
            Target::Folder(path) => {
                if !self.folder_protected(&path) {
                    self.request_delete(DeleteOperation::Folder(path));
                } else if self.overlay.take().is_some() {
                    cx.redraw();
                }
            }
        }
    }
    fn apply_folder_delete(
        &mut self,
        path: PathBuf,
        deletion: files::Deletion,
        changes: Vec<(u64, PathChange)>,
        save_error: Option<String>,
        cx: &mut EventCx,
    ) {
        let closed = self
            .overlay
            .take_if(|o| {
                matches!(o, Overlay::Confirm(c) if c.working && matches!(c.target, ConfirmRequest::Item(Target::Folder(_))))
            })
            .is_some();
        for (id, _) in &deletion.books {
            self.forget_deleted(id);
        }
        let mut persistence_causes = deletion.state_errors;
        if let Some(error) = save_error
            && !persistence_causes.contains(&error)
        {
            persistence_causes.push(error);
        }
        let persistence_error = (!persistence_causes.is_empty()).then(|| persistence_causes.join("\n"));
        match deletion.error {
            None => {
                self.apply_changes(changes, cx);
                if let Some(error) = persistence_error {
                    self.retain_failure_report("Folder cleanup not saved",format!("{error}\n\nFolder: {}\nRemoved books: {}. Physical deletions remain in place. Close this report and Rescan Library to retry derived cleanup; inspect the remaining folder before any newly confirmed deletion.",path.display(),deletion.books.len()),cx);
                    return;
                }
                cx.toast(format!("Deleted “{}”", collections::name(&path)), None);
            }
            Some(e) => {
                // remove_dir_all can stop partway. Drop the books already
                // gone now; the rescan settles subfolders and the rest.
                let removed = deletion.books.len();
                if removed > 0 {
                    self.apply_changes(changes, cx);
                } else if closed {
                    cx.redraw();
                }
                self.library.rescan();
                let state_errors = persistence_error.unwrap_or_default();
                self.retain_failure_report("Folder deletion incomplete",format!("{e:#}\n\nFolder: {}\n{} removed before it stopped.\n{state_errors}\n\nCompleted deletions stay in place. Close this report, review the remaining folder and choose Delete again only after fresh confirmation. Rescan Library to retry derived state cleanup.",path.display(),counted(removed,"book")),cx);
            }
        }
    }
    /// Deletes the book file and its reading state. The library worker drops it
    /// from the index and removes its cached cover; this view updates at once.
    pub(super) fn delete(&mut self, id: &str, cx: &mut EventCx) {
        let Some(book) = self.book(id).cloned() else { return };
        let deletion = match files::delete_book(&book.id, &book.path, &self.store) {
            Ok(deletion) => deletion,
            Err(e) => {
                log::warn!("deleting {}: {e:#}", book.path.display());
                self.retain_failure_report("Book deletion failed",format!("Couldn't delete the book: {e:#}\n\nFile: {}\nNothing was confirmed deleted. Close this report, review the book, then choose Delete again for fresh confirmation.",book.path.display()),cx);
                return;
            }
        };
        let mut causes = Vec::new();
        if let Some(error) = deletion.state_error {
            causes.push(format!("Reading-state cleanup failed: {error:#}"));
        }
        if let Some(error) = deletion.sidecar_error {
            causes.push(format!("KOReader sidecar cleanup failed: {error:#}"));
        }
        let changes = self.library.change_paths(deletion.changes);
        self.forget_deleted(&book.id);
        self.apply_changes(changes, cx);
        let title = crate::gfx::isolate_bidi(&book.metadata.title);
        if causes.is_empty() {
            cx.toast(format!("Deleted “{title}”"), None);
        } else {
            self.retain_failure_report("Book cleanup incomplete",format!("Book removed: {title}\nOriginal file: {}\n\n{}\n\nThe book deletion stays in place. Close this report and review the named reading-state or KOReader data. Rescan Library to retry derived cleanup; do not repeat the completed deletion blindly.",book.path.display(),causes.join("\n\n")),cx);
        }
    }
}

impl Books {
    pub(super) fn retain_failure_report(&mut self, title: &str, body: String, cx: &mut EventCx) {
        let t = self.library_theme(cx.theme);
        self.failure_reports.push_back(Details::failure(&t, self.screen, title, body));
        self.present_failure_report();
        cx.redraw();
    }
    pub(super) fn retain_existing_failure_report(&mut self, title: &str, body: String, cx: &mut EventCx) {
        self.failure_reports.push_back(Details::from_text(cx.theme, self.screen, title, body).recovery());
        self.present_failure_report();
        cx.redraw();
    }
    pub(super) fn present_failure_report(&mut self) {
        if self.failure_report_active || self.reader.is_some() {
            return;
        }
        if let Some(report) = self.failure_reports.pop_front() {
            self.failure_return = self.overlay.take();
            self.overlay = Some(Overlay::Details(report));
            self.failure_report_active = true;
        }
    }
    pub(super) fn acknowledge_failure_report(&mut self) {
        self.failure_report_active = false;
        self.overlay = self.failure_return.take();
        self.present_failure_report();
    }
}

impl Books {
    fn status_result_visible(&self, id: &str) -> bool {
        self.list()
            && self.search.is_none()
            && self.navigation.browse == Browse::Folders
            && self.visible_book_ids().iter().any(|visible| visible == id)
    }
}

#[cfg(test)]
mod retained_failure_tests {
    use super::*;
    #[test]
    fn combined_physical_and_index_save_failures_both_survive_in_one_retained_report() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1236, 1648);
        let mut books = Books::with_library(&t, screen, Rc::new(Worker::stub()), store, Some(LibraryWorker::stub()));
        super::super::tests::with_cx(&t, screen, |cx| {
            books.apply_folder_delete(
                dir.path().join("remaining"),
                files::Deletion {
                    books: vec![],
                    error: Some(anyhow::anyhow!("physical removal failed")),
                    state_errors: vec!["reading state cleanup failed".into()],
                },
                vec![],
                Some("index save failed".into()),
                cx,
            );
            let Some(Overlay::Details(report)) = &books.overlay else {
                panic!("retained operation failure");
            };
            for cause in ["physical removal failed", "reading state cleanup failed", "index save failed"] {
                assert!(report.content.contains(cause), "{cause}");
            }
            assert!(books.owns_save_recovery() && !books.can_relayout());
        });
    }
}
