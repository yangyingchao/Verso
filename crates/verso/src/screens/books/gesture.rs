//! Touches: `handle_gesture` (the body of `Screen::on_gesture`) routes them
//! to the open book, an overlay or the search keyboard; `normal_gesture`
//! handles Home, Library and Search and opens the settings screens.
use super::*;

impl Books {
    /// What `normal_gesture` can change on Home, Library or Search without
    /// calling `cx.refresh` or returning a stack action. Each part's owner
    /// lists its own presses, next to the widgets it adds.
    fn normal_visual_state(&self) -> NormalVisual {
        let header = [
            &self.settings_action,
            &self.transfer_action,
            &self.search_action,
            &self.exit,
            &self.rescan_action,
            &self.home_action,
            &self.new_folder,
            &self.sort_button,
            &self.back,
        ];
        NormalVisual {
            header: header.map(IconButton::is_pressed),
            browse: self.browse_press.is_down(),
            home: self.home_view.visual_state(),
            scanning: self.scanning,
            overlay: self.overlay_open(),
            selection: self.selection.as_ref().map(Selection::visual_state),
            search: self.search.as_ref().map(SearchSession::visual_state),
            pager: self.pager.visual_state(),
            grid: self.grid.pressed(),
            empty_grid: self.browsing.empty_grid.pressed(),
        }
    }

    fn normal_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Action {
        if self.selection.is_none()
            && self.home_view.stats_card_press.on_gesture(g, self.home_view.stats_card) == Some(PressEvent::Tap)
        {
            self.flush_navigation();
            return Action::Push(Box::new(crate::screens::stats::StatsScreen::new(
                cx.theme,
                self.screen,
                self.store.clone(),
                self.worker.waker(),
            )));
        }
        if let Some(action) = self.home_controls(g, cx) {
            return action;
        }
        if !(self.is_home() && self.crash_notice.is_some())
            && self.allows_top_drawer()
            && self.battery_press.on_gesture(g, self.battery_rect) == Some(PressEvent::Tap)
        {
            self.flush_navigation();
            return Action::OpenTopDrawer;
        }
        if self.selection_controls(g, cx) {
            return Action::None;
        }
        if self.selection.is_none() && self.settings_action.on_gesture(g) {
            self.flush_navigation();
            return Action::OpenSettings(None);
        }
        if self.selection.is_none() && self.transfer_action.on_gesture(g) {
            self.flush_navigation();
            self.overlay = Some(Overlay::TransferPrompt(ConfirmDelete::with_action(
                cx.theme,
                self.screen,
                (),
                "File transfer",
                "Start a Wi-Fi file-transfer session? This may turn on Wi-Fi and make Verso available on your local network.".into(),
                "Start transfer",
                Icon::Transfer,
            )));
            return Action::None;
        }
        if self.selection.is_none() && self.search_action.on_gesture(g) {
            self.toggle_search(cx);
            self.apply_pending(cx);
            return Action::None;
        }
        if self.is_home()
            && self.selection.is_none()
            && (self.crash_notice.is_some() || self.notice.is_some())
            && let Some(PressEvent::Tap) = self
                .home_view
                .notice_press
                .on_gesture(g, if self.crash_notice.is_some() { self.battery_rect } else { self.home_view.notice_rect })
        {
            if let Some(crash) = self.crash_notice.clone() {
                self.overlay = Some(Overlay::Crash(CrashSheet::new(cx.theme, self.screen, crash)));
            } else if let Some(offer) = &self.notice {
                self.overlay = Some(Overlay::Offer(OfferSheet::new(cx.theme, self.screen, offer.clone())));
            }
            return Action::None;
        }
        let search_anchor = self.visible_target();
        if let Some(search) = &mut self.search {
            if search.field.on_gesture(g) {
                search.keyboard.visible = true;
                search.field.focused = true;
                if search.field.value().is_empty() && !search.folded.is_empty() {
                    self.apply_search(cx);
                }
                self.refresh(cx.theme);
                self.restore_visible_target(search_anchor, cx.theme);
                self.apply_pending(cx);
                return Action::None;
            }
            if search.scope_button.on_gesture(g) {
                self.open_search_scope(cx.theme);
                cx.redraw();
                return Action::None;
            }
        }

        if self.selection.is_none() && self.exit.on_gesture(g) {
            return Action::Pop;
        }
        if self.selection.is_none() && self.rescan_action.on_gesture(g) {
            cx.refresh(self.screen, RefreshMode::Clean);
            return Action::None;
        }
        if !self.is_home() && self.search.is_none() && self.selection.is_none() && self.home_action.on_gesture(g) {
            self.open_home(cx);
            self.apply_pending(cx);
            return Action::None;
        }
        if self.is_home()
            && self.selection.is_none()
            && let Some(PressEvent::Tap) = self.home_view.library_card_press.on_gesture(g, self.home_view.library_card)
        {
            self.open_library(cx);
            self.apply_pending(cx);
            return Action::None;
        }
        if self.is_home()
            && self.home_reading_stats
            && self.selection.is_none()
            && let Some(PressEvent::Tap) = self.home_view.stats_card_press.on_gesture(g, self.home_view.stats_card)
        {
            self.flush_navigation();
            let stats =
                crate::screens::stats::StatsScreen::new(cx.theme, self.screen, self.store.clone(), self.worker.waker());
            return Action::Push(Box::new(stats));
        }
        let message = if self.is_home() && self.selection.is_none() { self.home_message() } else { None };
        let no_books = message == Some(HomeMessage::NoBooks);
        self.home_view.open_library.enabled = message == Some(HomeMessage::OpenLibrary);
        if self.home_view.open_library.on_gesture(g) {
            self.open_library(cx);
            self.apply_pending(cx);
            return Action::None;
        }
        let choose = no_books
            || message == Some(HomeMessage::FolderMissing)
            || (self.selection.is_none() && self.missing_shown());
        self.home_view.transfer.enabled = no_books;
        self.home_view.folders.enabled = choose && !Store::library_folders_overridden();
        if self.home_view.transfer.on_gesture(g) {
            self.flush_navigation();
            return Action::Push(Box::new(crate::screens::transfer::TransferScreen::new(
                cx.theme,
                self.screen,
                self.store.clone(),
                self.worker.waker(),
            )));
        }
        if self.home_view.folders.on_gesture(g) {
            self.flush_navigation();
            return Action::OpenSettings(Some(crate::screens::settings::PageId::Library));
        }
        if self.show_browse() && self.browse_press.on_gesture(g, self.browse_rect) == Some(PressEvent::Tap) {
            self.open_browse_menu(cx.theme);
            return Action::None;
        }
        if !self.is_home() && (self.selection.is_none() || self.carrying()) && self.browsing.overflow.on_gesture(g) {
            let t = self.library_theme(cx.theme);
            let mut items = if self.carrying() {
                Vec::new()
            } else {
                vec![
                    (Some(Icon::Settings), "Library preferences".into()),
                    (Some(Icon::Folder), "Show empty folders".into()),
                    (Some(Icon::Refresh), "Rescan library".into()),
                ]
            };
            if !self.errors.is_empty() {
                items.push((Some(Icon::Info), "Scan diagnostics".into()));
            }
            if self.search.is_none() && !self.in_groups() && self.navigation.folder.is_some() {
                items.push((Some(Icon::Folder), "Folder path".into()));
                if self.new_folder.enabled {
                    items.push((Some(Icon::FolderPlus), "New folder…".into()));
                }
            }
            let mut menu = PopupMenu::reference(items, self.browsing.overflow.rect(), self.screen, &t)
                .with_reference_icons(self.screen, &t);
            menu.set_checked(
                menu.items
                    .iter()
                    .position(|(_, label)| label == "Show empty folders")
                    .filter(|_| self.store.settings().show_empty_folders),
            );
            self.overlay = Some(Overlay::LibraryOptions(menu));
            return Action::None;
        }
        if self.show_sort() && self.sort_button.on_gesture(g) {
            self.open_sort_menu(cx.theme);
            return Action::None;
        }
        if !self.is_home() && self.search.is_none() {
            if self.selection.is_some()
                && self.show_new_folder()
                && let Some(path) = self.navigation.folder.clone()
                && self.new_folder.on_gesture(g)
            {
                self.start_name(NameOperation::Create(path), cx.theme);
                return Action::None;
            }
            if !self.is_top_level() && self.back.on_gesture(g) {
                if self.selection.is_some() && !self.carrying() {
                    self.end_selection(cx);
                    return Action::None;
                }
                if self.in_groups() {
                    self.group_back(cx);
                    self.apply_pending(cx);
                    return Action::None;
                }
                let parent = self
                    .navigation
                    .folder
                    .as_ref()
                    .and_then(|p| self.collections.folders.get(p))
                    .and_then(|f| f.parent.clone());
                self.navigate(parent, cx);
                self.apply_pending(cx);
                return Action::None;
            }
            if matches!(self.path_press.on_gesture(g, self.path_rect), Some(PressEvent::LongPress))
                && !self.in_groups()
                && let Some(path) = &self.navigation.folder
            {
                self.overlay = Some(Overlay::Details(Details::from_text(
                    cx.theme,
                    self.screen,
                    "Folder path",
                    path.display().to_string(),
                )));
                return Action::None;
            }
        }
        if !self.is_home() && self.browsing_pagination_gesture(g, cx) {
            return Action::None;
        }
        if !self.is_home() && matches!(g, Gesture::Swipe { .. }) {
            return Action::None;
        }
        let mut selected = None;
        if let Some(event) = self.grid.on_gesture(g) {
            let (i, long) = match event {
                GridEvent::Tapped(i) => (i, false),
                GridEvent::LongPressed(i) => (i, true),
            };
            if self.carrying() {
                if !long {
                    if let Some(path) = self.folders.get(i).cloned() {
                        self.navigate(Some(path), cx);
                    } else {
                        cx.contextual_toast("Paste or cancel first", None);
                    }
                }
                self.apply_pending(cx);
                return Action::None;
            }
            if self.selection.is_some() {
                if !long {
                    self.toggle_selection(i);
                }
                self.apply_pending(cx);
                return Action::None;
            }
            if let Some(path) = self.folders.get(i).cloned() {
                if long {
                    self.open_folder_menu(path, g.pos(), cx.theme);
                } else {
                    self.navigate(Some(path), cx);
                }
                self.apply_pending(cx);
                return Action::None;
            }
            if let Some(tile) = self.tile(i) {
                if long {
                    self.open_group_menu(i, g.pos(), cx.theme);
                } else {
                    let (group, series) = (tile.group.clone(), tile.series.clone());
                    self.open_group(Some(group), series, cx);
                }
                self.apply_pending(cx);
                return Action::None;
            }
            selected = self.grid_book(i).map(|b| (b.id.clone(), long));
        }
        if let Some(event) = self.home_view.continue_press.on_gesture(g, self.home_view.continue_rect)
            && let Some(id) = &self.home_view.continue_id
        {
            match event {
                PressEvent::Tap => selected = Some((id.clone(), false)),
                PressEvent::LongPress => selected = Some((id.clone(), true)),
                _ => {}
            }
        }
        if let Some((id, long)) = selected {
            if long {
                self.open_menu(id, g.pos(), cx.theme);
            } else {
                self.open(id, cx);
            }
        }
        Action::None
    }
    /// The body of `Screen::on_gesture`, which calls it: an inherent
    /// `on_gesture` would shadow the trait method at every call site.
    pub(super) fn handle_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        self.last_input = cx.now;
        if matches!(g, Gesture::Down(_)) {
            self.touching = true;
        }
        if g.ends_touch() {
            self.touching = false;
        }
        let search_header_touch = self.search_header_contact(&g);
        if self.overlay_open() {
            self.cancel_browsing_gestures();
        }
        if let Some(reader) = &mut self.reader {
            match reader.on_gesture(g, cx) {
                Action::Pop => self.returned(cx),
                action => return action,
            }
            return Action::None;
        }
        if let Some(Overlay::Crash(sheet)) = &mut self.overlay {
            if let Some(acknowledge) = sheet.view.reference_gesture(&g, cx, self.store.settings().pagination_swipe) {
                if !acknowledge {
                    self.overlay = None;
                    cx.redraw();
                    return Action::None;
                }
                match crate::report::dismiss_crash(&self.store.root(), &sheet.notice.filename) {
                    Ok(()) => {
                        self.overlay = None;
                        self.crash_notice = None;
                    }
                    Err(e) => {
                        log::warn!("dismissing crash notice: {e:#}");
                        cx.toast("Couldn't acknowledge crash report. Close report to retry.", None);
                    }
                }
            }
            cx.redraw();
        } else if let Some(Overlay::Offer(offer)) = &mut self.overlay {
            let before = offer.visual_state();
            if let Some(event) = offer.on_gesture(&g, cx, self.store.settings().pagination_swipe) {
                let Some(Overlay::Offer(offer)) = self.overlay.take() else { unreachable!() };
                offer.apply(&event, &self.updates);
                cx.redraw();
                if event == OfferEvent::Update {
                    let (updates, waker) = (self.updates.clone(), self.worker.waker());
                    let job = Job::Update(offer.offer.version.clone());
                    return Action::Push(Box::new(UpdateScreen::new(cx.theme, self.screen, updates, waker, job, cx)));
                }
            } else if offer.visual_state() != before {
                cx.redraw();
            }
        } else if let Some(Overlay::Name(sheet)) = &mut self.overlay {
            if sheet.error_gesture(&g, cx) {
                return Action::None;
            }
            let before = (
                sheet.keyboard.visual_state(),
                sheet.sheet.is_pressed(),
                sheet.cancel.is_pressed(),
                sheet.submit.is_pressed(),
                sheet.field.focused,
                sheet.field.value().to_owned(),
                sheet.error.clone(),
            );
            let event = sheet.on_gesture(&g, cx.theme);
            let changed = event.is_some()
                || (
                    sheet.keyboard.visual_state(),
                    sheet.sheet.is_pressed(),
                    sheet.cancel.is_pressed(),
                    sheet.submit.is_pressed(),
                    sheet.field.focused,
                    sheet.field.value().to_owned(),
                    sheet.error.clone(),
                ) != before;
            match event {
                Some(NameEvent::Cancel) => self.overlay = None,
                Some(NameEvent::Submit) => self.submit_name(cx),
                None => {}
            }
            if changed {
                cx.redraw();
            }
        } else if let Some(Overlay::Clash(clash)) = &mut self.overlay {
            let before = clash.visual_state();
            if let Some(answer) = clash.on_gesture(&g) {
                self.overlay = None;
                cx.redraw();
                match answer {
                    Some(choice) => self.continue_paste(Some(choice), cx),
                    None => self.finish_paste(PasteEnd::Cancelled, cx),
                }
            } else if clash.visual_state() != before {
                cx.redraw();
            }
        } else if let Some(Overlay::Confirm(confirm)) = &mut self.overlay {
            let before =
                (confirm.sheet.is_pressed(), confirm.cancel.is_pressed(), confirm.delete.is_pressed(), confirm.working);
            let answer = confirm.on_gesture(&g);
            if answer.is_some()
                || (
                    confirm.sheet.is_pressed(),
                    confirm.cancel.is_pressed(),
                    confirm.delete.is_pressed(),
                    confirm.working,
                ) != before
            {
                cx.redraw();
            }
            match answer {
                // A selection, a folder tree or a folder's books can be large:
                // show progress first, then act in `run_pending_work` once
                // that frame is on screen.
                Some(true) if !matches!(confirm.target, ConfirmRequest::Item(Target::Book(_))) => {
                    confirm.start_working()
                }
                Some(true) => {
                    let Some(Overlay::Confirm(confirm)) = self.overlay.take() else { unreachable!() };
                    let target = confirm.target;
                    self.delete_target(target, cx);
                }
                Some(false) => self.overlay = None,
                None => {}
            }
        } else if let Some(Overlay::Synopsis(synopsis)) = &mut self.overlay {
            let (before, page) = (synopsis.visual_state(), synopsis.text.pager.page);
            if synopsis.on_gesture(&g).is_some() {
                self.overlay = None;
                cx.redraw();
            } else if synopsis.text.pager.page != page {
                refresh_sheet_page(synopsis.sheet.rect(), cx);
            } else if synopsis.visual_state() != before {
                cx.redraw();
            }
        } else if let Some(Overlay::TransferPrompt(prompt)) = &mut self.overlay {
            if let Some(start) = prompt.on_gesture(&g) {
                self.overlay = None;
                cx.redraw();
                if start {
                    return Action::OpenTransfer;
                }
            } else {
                cx.redraw();
            }
        } else if let Some(Overlay::Details(details)) = &mut self.overlay {
            let before = (details.sheet.is_pressed(), details.pager.visual_state());
            if let Some(book) = &mut details.book {
                book.swipe = self.store.settings().pagination_swipe;
            }
            if details.on_gesture(&g, cx) {
                let reset = details.book.is_some() && !self.home_active && self.search.is_none();
                self.overlay = None;
                if self.failure_report_active {
                    self.acknowledge_failure_report();
                }
                if reset {
                    self.navigation.reset_page();
                    self.pager.page = 0;
                    self.refresh(cx.theme);
                    self.save_navigation();
                }
                cx.redraw();
            } else if (details.sheet.is_pressed(), details.pager.visual_state()) != before {
                cx.redraw();
            }
        } else if let Some(Overlay::LibraryOptions(menu)) = &mut self.overlay {
            let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(self.screen));
            if let Some(event) = menu.on_gesture(&g, &t) {
                let label = if let MenuEvent::Chosen(i) = event { menu.items[i].1.clone() } else { String::new() };
                self.overlay = None;
                match label.as_str() {
                    "Show empty folders" => {
                        match self.store.update_settings(|s| s.show_empty_folders = !s.show_empty_folders) {
                            Ok(_) => self.refresh(cx.theme),
                            Err(e) => cx.toast(format!("Couldn't save Show empty folders: {e:#}"), None),
                        }
                    }
                    "Library preferences" => {
                        self.flush_navigation();
                        return Action::OpenSettings(Some(crate::screens::settings::PageId::Library));
                    }
                    "Scan diagnostics" => {
                        self.overlay = Some(Overlay::Details(Details::from_text(
                            cx.theme,
                            self.screen,
                            "Scan diagnostics",
                            format!(
                                "{}\n\nCheck the named folders and access, then use Library options → Rescan library. Existing books remain available.",
                                self.errors.join("\n\n")
                            ),
                        )));
                    }
                    "Rescan library" => {
                        self.manual_rescan = Some(self.library.rescan());
                        self.scanning = true;
                        self.working = true;
                        self.library_counts_scanning = true;
                        self.refresh(cx.theme);
                    }
                    "Folder path" => {
                        if let Some(path) = &self.navigation.folder {
                            self.overlay = Some(Overlay::Details(Details::from_text(
                                cx.theme,
                                self.screen,
                                "Folder path",
                                path.display().to_string(),
                            )));
                        }
                    }
                    "New folder…" => {
                        if let Some(path) = self.navigation.folder.clone() {
                            self.start_name(NameOperation::Create(path), cx.theme);
                        }
                    }
                    _ => {}
                }
                cx.redraw();
            }
        } else if matches!(self.overlay, Some(Overlay::SearchScope(_))) {
            let t = self.library_theme(cx.theme);
            let event =
                if let Some(Overlay::SearchScope(menu)) = &mut self.overlay { menu.on_gesture(&g, &t) } else { None };
            if let Some(event) = event {
                self.overlay = None;
                if let MenuEvent::Chosen(i) = event {
                    self.change_search_scope(i == 1, cx);
                }
            }
            cx.redraw();
        } else if let Some(Overlay::Browse(menu)) = &mut self.overlay {
            let before = menu.is_pressed();
            let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(self.screen));
            let event = menu.on_gesture(&g, &t);
            if let Some(event) = event {
                self.overlay = None;
                if let MenuEvent::Chosen(i) = event {
                    self.set_browse(library::groups::Browse::ALL[i], cx);
                }
                cx.redraw();
            } else if menu.is_pressed() != before {
                cx.redraw();
            }
        } else if let Some(Overlay::HomeProgress(menu)) = &mut self.overlay {
            if let Some(event) = menu.on_gesture(&g, cx.theme) {
                if let MenuEvent::Chosen(i) = event
                    && i <= 4
                {
                    match self.store.update_settings(|s| match i {
                        0..=2 => s.home_progress_mode = i,
                        3 => s.home_chapter_scope = true,
                        4 => s.home_chapter_scope = false,
                        _ => {}
                    }) {
                        Ok(_) => {
                            let s = self.store.settings();
                            self.home_view.progress_mode = s.home_progress_mode.min(2);
                            self.home_view.chapter_scope = s.home_chapter_scope;
                        }
                        Err(e) => cx.toast(format!("Couldn't save Home progress: {e:#}"), None),
                    }
                }
                self.overlay = None;
                cx.redraw();
            }
        } else if let Some(Overlay::Sort(menu)) = &mut self.overlay {
            let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(self.screen));
            let event = menu.on_gesture(&g, &t);
            if let Some(event) = event {
                match event {
                    MenuEvent::Chosen(i) => {
                        self.set_sort(Sort::ALL[i], cx);
                        self.open_sort_menu(cx.theme);
                    }
                    MenuEvent::Switched(i) => {
                        self.set_view(LibraryView::ALL[i], cx);
                        self.open_sort_menu(cx.theme);
                    }
                    MenuEvent::Dismissed => self.overlay = None,
                }
            }
            cx.redraw();
        } else if let Some(Overlay::Menu(target, menu)) = &mut self.overlay {
            let before = (menu.is_pressed(), menu.page());
            let event = menu.on_gesture(&g, cx.theme);
            let delete_index = menu.items.len() - 1;
            let select_index =
                menu.items.iter().position(|(_, label)| label == "Select" || label == "Select in Library");
            let move_index = menu.items.iter().position(|(_, label)| label == "Move");
            let chosen = match &event {
                Some(MenuEvent::Chosen(i)) => menu.items.get(*i).map(|(_, label)| label.clone()),
                _ => None,
            };
            // A folder's or group's Mark all does what its label said, even
            // if the states that would relabel it arrived since.
            let mark_finished = chosen.as_deref() == Some("Mark all finished");
            let target = target.clone();
            if let Some(event) = event {
                self.overlay = None;
                if matches!(event, MenuEvent::Chosen(i) if Some(i) == select_index) {
                    if self.is_home()
                        && let Target::Book(id) = &target
                        && !self.reveal_book(id, cx)
                    {
                        cx.contextual_toast("This book is no longer available in Library", None);
                        return Action::None;
                    }
                    if let Target::Book(id) = &target
                        && let Some(i) = self.books.iter().position(|b| &b.id == id)
                    {
                        self.go_to_page(i / self.grid.paging().per_page, cx);
                    }
                    self.start_selection(target, cx);
                    return Action::None;
                }
                if matches!(event, MenuEvent::Chosen(i) if Some(i) == move_index) {
                    self.start_move(vec![target], cx);
                    return Action::None;
                }
                match (target, event) {
                    // Book menu items vary with the book, so they go by label.
                    (Target::Book(id), event) => match chosen.as_deref().unwrap_or_default() {
                        "Open" => self.open(id, cx),
                        "Details" => {
                            // Home entries are stripped summaries; show the full record.
                            if let Some(book) = self.full_book(&id).cloned() {
                                self.overlay = Some(Overlay::Details(Details::new(
                                    cx.theme,
                                    self.screen,
                                    &book,
                                    &self.store.book(&id),
                                )));
                            } else {
                                self.library.refresh_home();
                                cx.contextual_toast("Book details are still loading. Try again shortly.", None);
                            }
                        }
                        "Synopsis" => self.show_synopsis(&id, cx),
                        "Mark finished" => self.mark_book(&id, true, cx),
                        "Mark unfinished" => self.mark_book(&id, false, cx),
                        "Mark did not finish" => self.mark_did_not_finish(&id, cx),
                        _ if matches!(event, MenuEvent::Chosen(index) if index == delete_index) => {
                            if let Some(book) = self.book(&id) {
                                let _ = book;
                                let mut confirm = ConfirmDelete::management(
                                    cx.theme,
                                    self.screen,
                                    ConfirmRequest::CountSelection(vec![Target::Book(id)]),
                                    "Delete book?",
                                    String::new(),
                                );
                                confirm.start_counting();
                                self.overlay = Some(Overlay::Confirm(confirm));
                            }
                        }
                        "Pin to Home" => self.set_pinned(&id, true, cx),
                        "Unpin from Home" => self.set_pinned(&id, false, cx),
                        "Remove from Home" => self.hide_from_continue(&id, cx),
                        _ => {}
                    },
                    (Target::Group(group, series), MenuEvent::Chosen(i)) => {
                        self.group_menu_chosen(group, series, i, mark_finished, cx)
                    }
                    (Target::Group(..), _) => {}
                    (Target::Folder(path), event) => match event {
                        MenuEvent::Chosen(0) => self.navigate(Some(path), cx),
                        MenuEvent::Chosen(1) => self.folder_details(&path, cx.theme),
                        MenuEvent::Chosen(2) => {
                            self.toggle_search(cx);
                            if let Some(search) = &mut self.search {
                                search.scope = Scope::Collection(path.clone());
                                search.here = Some(Scope::Collection(path));
                            }
                            self.refresh(cx.theme);
                        }
                        MenuEvent::Chosen(3) => self.ask_mark_folder(path, mark_finished, cx),
                        MenuEvent::Chosen(4) => self.start_name(NameOperation::Create(path), cx.theme),
                        MenuEvent::Chosen(7) => self.start_name(NameOperation::Rename(path), cx.theme),
                        MenuEvent::Chosen(8) => self.ask_delete_folder(path, cx),
                        _ => {}
                    },
                }
                if self.reader.is_none() {
                    cx.redraw();
                }
            } else if (menu.is_pressed(), menu.page()) != before {
                cx.redraw();
            }
        } else if !self.is_home() && self.library_pager_active() {
            self.browsing_pagination_gesture(&g, cx);
        } else if self.search.as_ref().is_some_and(|s| s.keyboard.visible) && !search_header_touch {
            let before = self.search.as_ref().map(|s| (s.keyboard.rect(), s.keyboard.visual_state()));
            let theme = self.library_theme(cx.theme);
            let input = self.search.as_mut().and_then(|s| s.keyboard.on_gesture(&g, &theme));
            let after = self.search.as_ref().map(|s| (s.keyboard.rect(), s.keyboard.visual_state()));
            if after.as_ref().map(|a| a.0) != before.as_ref().map(|b| b.0) {
                // Another language can add a row of keys.
                self.refresh(cx.theme);
            }
            if let Some(input) = input {
                self.edit_search(&input, cx);
                cx.redraw();
            } else if after != before {
                cx.redraw();
            }
        } else {
            let before = self.normal_visual_state();
            let action = self.normal_gesture(&g, cx);
            // Opening a book defers "Opening book…" in `Reader` so cached opens
            // land directly on the first page without an intermediate redraw.
            if self.reader.is_none() && self.normal_visual_state() != before {
                cx.redraw();
            }
            if !matches!(action, Action::None) {
                return action;
            }
        }
        self.apply_pending(cx);
        Action::None
    }
}
