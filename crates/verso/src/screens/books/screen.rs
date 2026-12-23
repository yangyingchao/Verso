//! `impl Screen` for `Books`: drawing, keys, ticks, background work,
//! sleep and wake, and the sleep picture or cover.
use super::*;

impl Books {
    /// Library folder header subtitle: `paste_reason()` whenever Paste is
    /// disabled, otherwise `"Scanning…"` or the smart folder/book count
    /// (counting all books in this folder and its subfolders).
    #[cfg(test)]
    pub(super) fn library_subtitle(&self) -> String {
        if let Some(reason) = self.paste_reason() {
            reason.to_owned()
        } else if self.in_groups() {
            self.group_subtitle()
        } else if self.scanning {
            "Scanning…".into()
        } else {
            smart_counts(self.folders.len(), self.collections.book_count(self.navigation.folder.as_deref()))
        }
    }
    /// The next sleep picture, or none (no ready pictures, or the one chosen
    /// doesn't load). In order, its name is saved once it's on the panel,
    /// also when it doesn't load, so the next sleep moves past it.
    fn sleep_picture(&mut self, width: u32, height: u32, settings: &crate::store::Settings) -> Option<SleepArt> {
        let order = settings.sleep_order;
        let pictures = self.library.sleep_pictures();
        let last = match order {
            SleepOrder::InOrder => std::fs::read_to_string(self.store.sleep_cache_dir().join(sleep::LAST)).ok(),
            SleepOrder::Shuffle => None,
        };
        let ready = self.sleep_chooser.next(&pictures.ready, order, last.as_deref().map(str::trim))?;
        if order == SleepOrder::InOrder {
            self.sleep_shown = Some(ready.name.clone());
        }
        match sleep::load(&ready.path, width, height, self.store.color_mode()) {
            Ok(picture) => Some(SleepArt::Picture(picture, settings.sleep_background)),
            Err(e) => {
                log::warn!("sleep picture unavailable: {e:#}");
                None
            }
        }
    }
    /// The open book's cover, or the last-read one, or its title.
    fn sleep_cover(&self, width: u32, height: u32) -> Option<SleepArt> {
        let book = if let Some(reader) = &self.reader {
            if self.browsing_ready {
                self.index.books.iter().find(|b| b.id == reader.book_id() && b.available)?
            } else {
                self.book(reader.book_id())?
            }
        } else if self.is_home() {
            &self
                .home
                .books
                .iter()
                .filter(|e| e.book.available && e.status.last_opened > 0)
                .max_by_key(|e| e.status.last_opened)?
                .book
        } else {
            // Only shown books have cached states. The Home summary holds the
            // most recently opened books, so together they find the newest.
            let summary: HashMap<_, _> =
                self.home.books.iter().map(|e| (e.book.id.as_str(), e.status.last_opened)).collect();
            let opened = |b: &Book| {
                let cached = self.states.get(&b.id).map_or(0, |s| s.last_opened);
                cached.max(summary.get(b.id.as_str()).copied().unwrap_or(0))
            };
            self.index.books.iter().filter(|b| b.available && opened(b) > 0).max_by_key(|b| opened(b))?
        };
        let color = self.store.color_mode();
        let fill = self.store.settings().sleep_cover_fit == crate::store::SleepFit::Fill;
        let key = covers::key(book, color, false);
        let path = covers::sleep_path(&self.store, &key, width, height, fill);
        match covers::load_sleep(&path, width, height, color) {
            Ok(image) => Some(SleepArt::Cover(image)),
            Err(e) => {
                log::debug!("prepared sleep cover unavailable: {e:#}");
                let title = crate::screens::reader::book_title(book);
                Some(SleepArt::Title { title, authors: book.metadata.authors.clone() })
            }
        }
    }
}

/// The dot on the Settings icon while an update is available.
pub(super) fn draw_dot(cx: &mut DrawCx, icon: Rect) {
    let t = cx.theme;
    let r = t.mm(0.9) as f32;
    let c = icon.center();
    let (x, y) = ((c.x + t.icon / 2) as f32 - r * 0.4, (c.y - t.icon / 2) as f32 + r * 0.4);
    // A paper ring keeps it apart from the gear's outline.
    cx.canvas.fill_circle(x, y, r + t.hairline as f32 * 2.0, crate::ui::theme::PAPER);
    cx.canvas.fill_circle(x, y, r, INK);
}
impl Screen for Books {
    fn notice_context(&self) -> u64 {
        if let Some(reader) = &self.reader {
            return reader.notice_context();
        }
        let mut selection = self
            .selection
            .as_ref()
            .map(|s| s.items.iter().map(crate::ui::widgets::toast::context).collect::<Vec<_>>())
            .unwrap_or_default();
        selection.sort_unstable();
        crate::ui::widgets::toast::context((
            self.home_active,
            &self.navigation.folder,
            &self.navigation.group,
            &self.navigation.series,
            self.pager.page,
            selection,
            self.overlay.as_ref().map(std::mem::discriminant),
            self.search.as_ref().map(|s| &s.folded),
            (
                self.settings_seen,
                self.index_revision,
                self.worker_home_revision,
                self.index.books.len(),
                self.store.book_saves(),
            ),
        ))
    }

    fn name(&self) -> &'static str {
        match &self.reader {
            Some(reader) => reader.name(),
            None if self.search.is_some() => "Search",
            None if self.is_home() => "Home",
            None => "Library",
        }
    }
    fn fills_canvas(&self) -> bool {
        self.reader.as_ref().is_some_and(Screen::fills_canvas)
    }
    fn keeps_canvas(&self) -> bool {
        self.reader.as_ref().is_some_and(Screen::keeps_canvas)
    }
    fn take_reader(&mut self) -> Option<KeptReader> {
        let (reader, path) = (self.reader.take()?, self.reader_path.take()?);
        Some(KeptReader { reader, path })
    }
    fn relayout_state(&self, state: &mut RelayoutState) {
        state.reader_advanced_typography = self.reader.as_ref().map(Reader::advanced_typography);
        state.open_book = self.open_book_id().map(str::to_owned);
        state.reader_cover = self
            .reader
            .as_ref()
            .and_then(|reader| Some((reader.book_id().to_owned(), self.reader_path.clone()?, reader.loading_cover()?)));
        state.reader_search = self.reader.as_ref().and_then(Reader::search_resume);
        state.reader_lookup = self.reader.as_ref().and_then(Reader::lookup_resume);
        state.reader_image = self.reader.as_ref().and_then(Reader::image_resume);
        state.reader_notes = self.reader.as_ref().and_then(Reader::notes_resume);
        state.contents = self.reader.as_ref().and_then(Reader::contents_resume);
        state.reader_text = self.reader.as_ref().and_then(Reader::text_resume);
        state.reader_layout = self.reader.as_ref().and_then(Reader::layout_resume);
        state.reader_view = self.reader.as_ref().is_some_and(Reader::view_open);
        state.reader_finished = self.reader.as_ref().is_some_and(Reader::finished_open);
        state.reader_navigation = self.reader.as_ref().and_then(Reader::navigation_resume);
        state.reader_sync_offer = self.reader.as_ref().and_then(Reader::sync_offer_resume);
        state.reader_menu = self.reader.as_ref().is_some_and(Reader::menu_open);
        state.next_book = self.reader.as_ref().and_then(Reader::cached_next_book).cloned();
        state.library_open = self.is_in_library();
        state.library_browsing = self.browsing_resume();
        state.home_reading = self.home_view.reading.clone();
        if let Some(Overlay::Menu(Target::Book(id), menu)) = &self.overlay {
            state.book_menu = Some((id.clone(), menu.first_action()));
        }
        if self.is_home() && self.reader.is_none() {
            state.home_carousel_book = self.books.get(self.grid.page * self.home_view.columns).map(|b| b.id.clone());
        }
        state.book_generation = self.reader.as_ref().map_or(self.generation, Reader::generation);
    }
    /// Home and Library in their normal states: no book, sheet, menu,
    /// search, multi-select or Cut-and-paste.
    fn allows_top_drawer(&self) -> bool {
        if let Some(reader) = &self.reader {
            return reader.allows_top_drawer();
        }
        !self.overlay_open() && self.search.is_none() && self.selection.is_none() && self.carry.is_none()
    }
    fn notice_area(&self, screen: Rect, _theme: &Theme) -> Rect {
        if let Some(reader) = &self.reader {
            return reader.notice_area(screen, _theme);
        }
        if let Some(search) = &self.search
            && search.keyboard.visible
        {
            return Rect { h: search.keyboard.rect().y - screen.y, ..screen };
        }
        screen
    }
    fn draw(&mut self, cx: &mut DrawCx) {
        if let Some(reader) = &mut self.reader {
            reader.draw(cx);
            return;
        }
        let theme = if self.is_home() { cx.theme.clone() } else { self.library_theme(cx.theme) };
        let mut hints = Vec::new();
        let original = cx;
        let mut local = DrawCx::new(original.canvas, original.text, original.icons, &theme, &mut hints);
        let cx = &mut local;
        let t = cx.theme;
        self.thumbnails.home = self.is_home();
        if self.is_home() {
            self.draw_home(cx);
        } else {
            let paste_enabled = self.paste_reason().is_none();
            self.draw_books_top(cx);
            let all_selected = self
                .selection
                .as_ref()
                .is_some_and(|s| !s.items.is_empty() && s.items.len() == self.selectable().len());
            if let Some(selection) = &mut self.selection {
                selection.paste.enabled = paste_enabled;
                selection.all.label = if all_selected { "Clear all" } else { "Select all" }.into();
            }
            if self.search.is_some() {
                self.draw_library_search(cx);
                if self.show_sort() {
                    self.sort_button.draw(cx);
                }
                self.browsing.overflow.draw(cx);
            }
            if !self.is_home() && self.search.is_none() {
                if !self.is_top_level() && (self.selection.is_none() || self.carrying()) {
                    self.back.draw(cx);
                }
                if self.show_browse_close() {
                    self.browsing.close.draw(cx);
                }
                if self.carrying() {
                    let count = self.selection.as_ref().map_or(0, |s| s.items.len());
                    let path = self.navigation.folder.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
                    cx.line(
                        &self.browse_title(),
                        t.text(crate::ui::theme::TypeRole::ScreenTitle),
                        Rect { y: self.path_rect.y + t.px(4.), h: t.px(24.), ..self.path_rect },
                        HAlign::Left,
                    );
                    cx.line(
                        &self
                            .carry_processing()
                            .or_else(|| self.paste_reason())
                            .map_or_else(|| format!("{count} carried · {path}"), str::to_owned),
                        t.text(crate::ui::theme::TypeRole::Metadata)
                            .size(t.px_f32(11.))
                            .weight(crate::gfx::Weight::Medium),
                        Rect { y: self.path_rect.y + t.px(28.), h: t.px(14.), ..self.path_rect },
                        HAlign::Left,
                    );
                } else if self.selection.is_none() {
                    self.draw_browse(cx);
                } else {
                    let v = crate::ui::layout::ReferenceViewport::new(self.screen);
                    cx.line(
                        &self.browse_title(),
                        t.text(crate::ui::theme::TypeRole::ScreenTitle),
                        v.rect(15., 51., if self.screen.w > self.screen.h { 408. } else { 330. }, 24.),
                        HAlign::Left,
                    );
                }
                if self.show_sort() {
                    self.sort_button.draw(cx);
                }
                if self.selection.is_none() || self.carrying() {
                    self.browsing.overflow.draw(cx);
                }
            }
            if self.is_home() {
                self.draw_continue(cx);
            }
            if self.is_home() && !self.books.is_empty() {
                let heading = if self.home.recents(1).is_empty() { "Start reading" } else { "Recent books" };
                cx.line(heading, t.heading, self.header, HAlign::Left);
            }
            let row_status = if self.list() { rows::status_width(cx) } else { 0 };
            // Keep book labels at a readable physical size on larger panels.
            // Header, folders, Search and List retain their own typography.
            let mut tile = t.clone();
            if self.search.is_none() && !self.in_groups() {
                tile.small.size = tile.small.size.min(t.pt(9.));
                tile.caption.size = tile.caption.size.min(t.pt(8.));
                tile.heading.size = tile.heading.size.min(t.pt(12.));
            }
            for (i, cell) in self.grid.cells() {
                if self.list() {
                    self.draw_row(cx, i, cell, row_status);
                    continue;
                }
                if let Some(path) = self.folders.get(i) {
                    let folder = &self.collections.folders[path];
                    let name = collections::name(path);
                    let parent_line = self.shared_names.contains(&name);
                    let r = self.folder_rect(cell, parent_line, t);
                    // Fields, not preview_books, so the cache can be borrowed too.
                    let picks: Vec<&Book> = self
                        .previews
                        .get(path)
                        .unwrap_or_default()
                        .iter()
                        .take(self.folder_preview.slots())
                        .filter_map(|&i| self.index.books.get(i))
                        .collect();
                    let pressed = self.grid.pressed() == Some(i);
                    if self.selected_caption(&Target::Folder(path.clone())) {
                        cx.fill(Rect::new(cell.x, r.bottom() + t.px(3.), cell.w, t.px(12.)), crate::ui::theme::ROW);
                    }
                    let tile = folder_tile::Tile {
                        mode: self.folder_preview,
                        books: &picks,
                        count: (!self.selecting()).then_some(folder.count),
                        r,
                        cell,
                        name: &name,
                        subtitle: folder_subtitle(folder),
                        pressed,
                        // Like book covers: no Ui hint while selecting, so the
                        // checkbox keeps its own mode.
                        ui_hint: !pressed && self.selection.is_none(),
                    };
                    let front = folder_tile::draw_tile(cx, tile, &self.store, &mut self.thumbnails);
                    if parent_line {
                        let context = path.parent().map(|p| p.display().to_string()).unwrap_or_default();
                        let context = path_tail(cx.text, &context, t.caption, cell.w);
                        // Under the name.
                        let y = r.bottom() + t.mm(1.1) + t.mm(3.5);
                        cx.line(&context, t.caption.gray(INK2), Rect::new(cell.x, y, cell.w, t.mm(3.2)), HAlign::Left);
                    }
                    if self.selection.is_some() {
                        self.draw_tick(cx, Target::Folder(path.clone()), cell, front);
                    }
                    continue;
                }
                if self.tile(i).is_some() {
                    self.draw_group_tile(cx, i, cell);
                    continue;
                }
                let book = &self.books[i - self.lead()];
                let cover = self.cover_rect(cell, t);
                let cx = &mut cx.with_theme(&tile);
                let t = cx.theme;
                let selecting = self.selecting();
                let badge = self.series_badges && !selecting;
                let number = library::series_badge(book).filter(|_| badge);
                let state = self.states.get(&book.id);
                let badges = cover_draw::Badges {
                    top: number.is_some() || selecting,
                    bottom: !selecting && state.is_some_and(|s| s.done() || s.rereading || s.did_not_finish),
                };
                draw_cover(cx, book, cover, &self.store, &mut self.thumbnails, badges);
                if self.grid.pressed() == Some(i) {
                    cx.canvas.stroke_rounded_rect(cover, 0.0, (2 * t.border) as f32, INK);
                    cx.hint(cover, RefreshMode::Fast);
                } else if self.selection.is_none() {
                    cx.hint(cover, RefreshMode::Ui);
                }
                // While selecting, the cover takes the default grayscale mode; a
                // Ui hint would override the fast tick box drawn over its corner.
                let home_entry =
                    self.is_home().then(|| self.home.books.iter().find(|e| e.book.id == book.id)).flatten();
                let finished = state.map_or_else(|| home_entry.is_some_and(|e| e.status.finished), |s| s.done());
                let did_not_finish = state.is_some_and(|s| s.did_not_finish);
                if !selecting {
                    cover_draw::draw_library_state(cx, cover, state);
                }
                if home_entry.is_some_and(|e| e.is_pinned()) {
                    draw_pinned_badge(cx, cover);
                }
                if let Some(number) = &number {
                    draw_number_badge(cx, cover, number);
                }
                let title_style = if finished || did_not_finish {
                    t.small.weight(Weight::SemiBold).gray(FINISHED_TITLE)
                } else {
                    t.small.weight(Weight::SemiBold)
                };
                // Home shows no progress bars or ticks.
                let fill = progress::Fill::of(self.states.get(&book.id), self.progress).filter(|_| !self.is_home());
                if let Some(fill) = fill {
                    // A solid bar being read sits flush under the cover; a
                    // finished one, and dots always, leave a paper gap the
                    // outline's width so they stay apart from dark covers.
                    let flush = self.progress.style == ProgressStyle::Solid && fill != progress::Fill::Done;
                    let y = cover.bottom() + if flush { 0 } else { cover_outline(t) };
                    let bar = Rect::new(cover.x, y, cover.w, progress::height(t));
                    progress::draw(cx, bar, book.metadata.length, fill, self.progress, false);
                }
                let y = cover.bottom() + t.px(3.);
                let height = (cell.bottom() - y).min(t.px(64.));
                let area = Rect::new(cell.x, y, cell.w, height);
                if self.selected_caption(&Target::Book(book.id.clone())) {
                    cx.fill(area, crate::ui::theme::ROW);
                }
                let mut caption = super::captions::Caption::for_line(book, cx.text, title_style, cell.w);
                if number.is_some() {
                    caption = caption.with_badge();
                }
                caption.draw(
                    cx,
                    area,
                    &super::captions::title(book),
                    title_style.leading(1.12),
                    t.caption.gray(INK2).leading(1.12),
                    None,
                );
                if !self.is_home() && self.selection.is_some() {
                    self.draw_tick(cx, Target::Book(book.id.clone()), cell, cover);
                }
            }
            if !self.is_home() && self.books.is_empty() && self.folders.is_empty() && self.tiles.is_empty() {
                if self.search.is_none()
                    && self.scanning
                    && (self.in_groups() || (self.is_top_level() && !self.missing_shown()))
                {
                    let area =
                        Rect::new(t.margin, self.grid.rect().y, self.screen.w - 2 * t.margin, self.grid.rect().h);
                    self.scanning_dots.draw_notice(cx, "Finding books", area);
                    if !self.in_groups() && !self.roots.is_empty() {
                        let roots = self.roots.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(" • ");
                        let sub_y = area.y + area.h / 2 + (t.heading.line_height() / 2.0).ceil() as i32 + t.mm(2.0);
                        let sub_h = ((t.small.line_height() * 2.0).ceil() as i32).min((area.bottom() - sub_y).max(0));
                        if sub_h > 0 {
                            cx.paragraph(
                                &roots,
                                t.small.gray(INK2),
                                Rect::new(area.x, sub_y, area.w, sub_h),
                                HAlign::Center,
                            );
                        }
                    }
                } else {
                    let message = if let Some(search) = &self.search {
                        if search.folded.is_empty() {
                            "No books in this scope.".into()
                        } else {
                            "No matching books. Try another title, author or filename.".into()
                        }
                    } else if self.missing_shown() {
                        missing_message(&self.missing_roots)
                    } else if !self.errors.is_empty() && !self.scanning {
                        "Library scan failed. Rescan library to retry; saved data is kept.".into()
                    } else if !self.index.scan_complete
                        || !self.index.uncertain_paths.is_empty()
                        || !self.errors.is_empty()
                    {
                        "Library scan is incomplete. Some folders may be unavailable.".into()
                    } else if self.in_groups() {
                        self.groups_empty_message()
                    } else {
                        "No supported books in this folder.".into()
                    };
                    let missing = self.missing_shown();
                    let area = self.grid.rect();
                    let text = if missing {
                        self.home_view.prompt
                    } else {
                        Rect::centered(area.center(), area.w, area.h.min(t.px(88.)))
                    };
                    cx.paragraph(&message, t.body.gray(INK2), text, HAlign::Center);
                    if missing {
                        self.home_view.folders.enabled = !Store::library_folders_overridden();
                        self.home_view.folders.draw(cx);
                    }
                }
            }
            if self.is_home() {
                self.draw_home_footer(cx);
            }
            if let Some(search) = &self.search {
                search.keyboard.draw(cx);
            }
        }
        if !self.is_home() && self.search.is_none() && self.selection.is_none() {
            let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(self.screen));
            let mut hints = Vec::new();
            let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, &t, &mut hints);
            self.draw_primary_navigation(&mut local);
            for hint in hints {
                cx.hint(hint.rect, hint.mode);
            }
        }
        if !self.is_home() {
            self.draw_browsing_panes(cx);
            if let Some(selection) = &mut self.selection {
                selection.draw(cx);
            }
        }
        match &mut self.overlay {
            Some(
                Overlay::Menu(_, menu)
                | Overlay::Sort(menu)
                | Overlay::Browse(menu)
                | Overlay::HomeProgress(menu)
                | Overlay::LibraryOptions(menu)
                | Overlay::SearchScope(menu),
            ) => menu.draw_adaptive(cx),
            Some(Overlay::Details(details)) => details.draw_book(cx, &self.store, &mut self.thumbnails),
            Some(Overlay::Synopsis(synopsis)) => synopsis.draw(cx),
            Some(Overlay::Confirm(confirm)) => confirm.draw(cx),
            Some(Overlay::Clash(clash)) => clash.draw(cx),
            Some(Overlay::Name(sheet)) => sheet.draw(cx),
            Some(Overlay::Offer(offer)) => offer.draw(cx),
            Some(Overlay::Crash(sheet)) => sheet.draw(cx),
            None => {}
        }
        if !self.thumbnails.requests.is_empty() {
            self.library.repair(std::mem::take(&mut self.thumbnails.requests));
        }
        if let Some((id, w, h)) = self.thumbnails.take_hero_request() {
            self.library.request_hero(id, w, h);
        }
        let sizes = self.thumbnails.take_new_sizes();
        if !sizes.is_empty() {
            self.library.drew_cover_sizes(sizes);
        }
        // Home's own covers and the warm-up's own the prefetcher there.
        if !self.is_home() && std::mem::take(&mut self.neighbours_due) {
            let neighbours = self.neighbour_covers(t);
            self.thumbnails.prefetch(neighbours);
        }
        for hint in hints {
            original.hint(hint.rect, hint.mode);
        }
    }
    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        self.handle_gesture(g, cx)
    }
    fn begin_batch(&mut self) {
        if let Some(reader) = &mut self.reader {
            reader.begin_batch();
        }
    }
    fn finish_batch(&mut self, cx: &mut EventCx) {
        if let Some(reader) = &mut self.reader {
            reader.finish_batch(cx);
        }
    }
    /// Page buttons turn an open book's pages; in the library they page the
    /// browsing grid or a details sheet as a swipe would.
    fn on_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) -> Action {
        self.last_input = cx.now;
        if let Some(reader) = &mut self.reader {
            return reader.on_key(key, cx);
        }
        match &mut self.overlay {
            Some(Overlay::Details(details)) => details.on_key(key, cx),
            Some(Overlay::Crash(crash)) => crash.view.key(key, cx),
            Some(Overlay::Name(sheet)) => sheet.error_key(key, cx),
            Some(Overlay::Synopsis(synopsis)) => {
                if synopsis.on_key(key) {
                    refresh_sheet_page(synopsis.sheet.rect(), cx);
                }
            }
            Some(Overlay::Offer(offer)) => {
                if offer.on_key(key) {
                    cx.redraw();
                }
            }
            Some(_) => {}
            None => {
                if !self.is_home() && self.pager.on_key(key).is_some() {
                    self.go_to_page(self.pager.page, cx);
                }
            }
        }
        Action::None
    }
    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if self.reader.is_none() && matches!(&self.overlay,Some(Overlay::Details(d)) if d.recovery_owner) {
            return true;
        }
        if let Some(reader) = &mut self.reader {
            return reader.on_text_input(input, cx);
        }
        if let Some(Overlay::Crash(crash)) = &mut self.overlay {
            crash.view.input(input, cx);
            cx.redraw();
            return true;
        }
        if let Some(Overlay::Offer(sheet)) = &mut self.overlay {
            if sheet.input(input, cx) {
                let Some(Overlay::Offer(sheet)) = self.overlay.take() else { unreachable!() };
                sheet.apply(&crate::screens::update::OfferEvent::Close, &self.updates);
            }
            cx.redraw();
            return true;
        }
        if let Some(Overlay::Name(sheet)) = &mut self.overlay {
            let event = sheet.edit(input);
            if matches!(event, Some(NameEvent::Submit)) {
                self.submit_name(cx);
            }
            cx.redraw();
            return true;
        }
        if matches!(self.overlay, Some(Overlay::Confirm(_))) || self.carrying() {
            return true;
        }
        if self.library_pager_active() {
            self.pagination_input(input, cx);
            return true;
        }
        if self.search.is_none() {
            return false;
        }
        // Entry overlays retain ownership until their touch is released.
        if self.overlay.is_some() || self.touching {
            return true;
        }
        if !self.search.as_ref().is_some_and(|s| s.field.focused) {
            return false;
        }
        self.edit_search(input, cx);
        self.apply_pending(cx);
        true
    }
    /// Scripted screenshots also wait for a running update check or search debounce.
    fn busy(&self) -> bool {
        self.reader.as_ref().map_or(
            self.working
                || !self.pending_marks.is_empty()
                || !self.pending_deletes.is_empty()
                || self.updates.checking()
                || self.search.as_ref().is_some_and(|s| s.debounce_at.is_some()),
            Screen::busy,
        )
    }
    fn has_pending_work(&self) -> bool {
        self.reader.is_none()
            && self.pending_deletes.is_empty()
            && self.pending_marks.is_empty()
            && matches!(&self.overlay, Some(Overlay::Confirm(c)) if c.working)
    }
    fn run_pending_work(&mut self, cx: &mut EventCx) -> Action {
        if !self.pending_deletes.is_empty() || !self.pending_marks.is_empty() {
            return Action::None;
        }
        let Some(Overlay::Confirm(confirm)) = &self.overlay else {
            return Action::None;
        };
        if !confirm.working {
            return Action::None;
        }
        let request = confirm.target.clone();
        match request {
            ConfirmRequest::CountItem(_) | ConfirmRequest::CountSelection(_) => self.count_delete_target(request),
            _ => self.delete_target(request, cx),
        }
        Action::None
    }
    fn deadline(&self) -> Option<std::time::Instant> {
        // A failed navigation write is reported at the next tick.
        if self.navigation_error.is_some() {
            return Some(std::time::Instant::now());
        }
        if let Some(reader) = &self.reader {
            return reader.deadline();
        }
        let scanning_dots = self.showing_finding_notice().then(|| self.scanning_dots.deadline()).flatten();
        [
            self.search.as_ref().and_then(|s| s.debounce_at),
            self.prelayout_at(),
            self.warm_at(),
            scanning_dots,
            self.browsing.main.collection.deadline(),
            self.browsing.empty.collection.deadline(),
            self.overlay.as_ref().and_then(|o| match o {
                Overlay::Offer(s) => s.deadline(),
                Overlay::Crash(s) => s.view.deadline(),
                _ => None,
            }),
        ]
        .into_iter()
        .flatten()
        .min()
    }
    fn has_idle_work(&self) -> bool {
        self.reader.as_ref().is_some_and(Screen::has_idle_work)
    }
    fn on_idle(&mut self, text: &mut crate::gfx::TextRenderer) -> bool {
        self.reader.as_mut().is_some_and(|r| r.on_idle(text))
    }
    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if let Some(Overlay::Offer(s)) = &mut self.overlay {
            s.tick(cx);
        }
        if let Some(Overlay::Crash(s)) = &mut self.overlay {
            s.view.tick(cx);
        }
        if let Some(error) = self.navigation_error.take() {
            cx.toast(error, None);
        }
        if let Some(reader) = &mut self.reader {
            // Finished's checked direct-open reply completes asynchronously.
            // Reader is embedded in Books, so Pop returns through this owner,
            // exactly like a synchronous Reader gesture, before opening Next.
            return match reader.on_tick(cx) {
                Action::Pop => {
                    self.returned(cx);
                    Action::None
                }
                action => action,
            };
        }
        for pane in [&mut self.browsing.main, &mut self.browsing.empty] {
            if let Some(ticket) = pane.collection.on_tick(cx.now) {
                pane.collection.accept(ticket);
            }
        }
        if !self.is_home() {
            self.apply_pane_pages(cx);
        }
        if self.search.as_ref().and_then(|s| s.debounce_at).is_some_and(|at| cx.now >= at) {
            self.apply_search(cx);
        }
        if self.warm_at().is_some_and(|at| cx.now >= at) {
            self.warm_library(cx.theme);
        }
        if self.prelayout_at().is_some_and(|at| cx.now >= at) {
            self.start_prelayout(cx);
        }
        if self.showing_finding_notice() {
            self.scanning_dots.ensure_started(cx.now);
            if self.scanning_dots.on_tick(cx.now) {
                cx.redraw();
            }
        } else {
            self.scanning_dots.stop();
        }
        Action::None
    }
    fn top_drawer_book(&self) -> Option<TopDrawerBook> {
        self.reader.as_ref().and_then(Screen::top_drawer_book)
    }
    fn on_top_drawer_book(&mut self, action: TopDrawerBookAction, cx: &mut EventCx) -> Action {
        if let Some(reader) = &mut self.reader {
            match reader.on_top_drawer_book(action, cx) {
                Action::Pop => self.returned(cx),
                action => return action,
            }
        } else if action == TopDrawerBookAction::CloseBook {
            self.open_home(cx);
        }
        Action::None
    }
    fn top_drawer_opened(&mut self) {
        self.flush_navigation();
        if let Some(reader) = &mut self.reader {
            reader.top_drawer_opened();
        }
    }
    /// Back from Settings or Wi-Fi transfer: take in the KOReader import's
    /// states, and leave a book whose file the transfer deleted.
    fn close_origin_tool(&mut self) {
        if let Some(reader) = &mut self.reader {
            reader.close_origin_tool();
        }
    }

    fn on_return(&mut self, cx: &mut EventCx) {
        self.reload_bulk_states(cx);
        self.reload_stats_card();
        while let Some(result) = self.library.take_mark_finished() {
            self.apply_mark_finished(result, cx);
        }
        while let Some(result) = self.library.take_delete() {
            self.apply_delete(result, cx);
        }
        let Some(reader) = &mut self.reader else { return };
        if self.reader_path.as_ref().is_none_or(|path| path.exists()) {
            reader.on_return(cx);
            return;
        }
        log::info!("open book removed: {:?}", self.reader_path);
        if matches!(reader.close_for_destination(Leave::Back, cx), Action::Pop) {
            self.returned(cx);
            cx.contextual_toast("Book was removed", None);
        }
    }
    fn on_background(&mut self, cx: &mut EventCx) {
        self.present_failure_report();
        self.probe_destination();
        if let Some(e) = self.navigation_writer.errors().last() {
            self.navigation_failed(e);
        }
        // Before the Home the same pass left first: a status taken here never
        // announces a finished scan whose Home isn't in hand.
        let status = self.library.take_status();
        self.scanned = self.library.scanned();
        let started_scan = self.apply_settings_changes(cx);
        if let Some((mut home, revision)) = self.library.take_home() {
            // Reading records can change after the worker assembled this summary.
            for entry in &mut home.books {
                entry.status = library::home::Entry::new(&entry.book, &self.store.book(&entry.book.id)).status;
            }
            self.pending_home = Some(home);
            self.pending_home_revision = revision;
            self.worker_home_revision = revision;
            self.prune_changes();
        }
        if self.library.take_opened_changed() {
            self.previews.forget_order();
            self.opened_touched = true;
            if self.is_home() {
                if self.sort == Sort::RecentlyRead || self.folder_preview != FolderPreview::Icon {
                    self.warm_seq = self.warm_seq.wrapping_add(1);
                    self.warm_due = true;
                }
            } else {
                self.pending_opened = true;
            }
        }
        while let Some(result) = self.library.take_mark_finished() {
            self.apply_mark_finished(result, cx);
        }
        while let Some(result) = self.library.take_delete() {
            self.apply_delete(result, cx);
        }
        if let Some(warm) = self.library.take_warm() {
            let waiting = self.status_waiting();
            self.apply_warm(warm, cx.theme);
            if self.relabel_mark_all() {
                cx.redraw();
            }
            if waiting && self.reader.is_none() && !self.is_home() {
                let old_grid = self.grid.rect();
                self.refresh(cx.theme);
                self.refresh_grid(cx, old_grid);
            }
        }
        let repaired = self.library.take_repaired();
        if !repaired.is_empty() {
            // Pixels change in place; no item moves beneath a touch or overlay.
            self.thumbnails.repaired(&repaired);
            // A repaired neighbour is decoded off the UI thread, not at the page turn.
            self.neighbours_due = true;
            if self.reader.is_none() {
                cx.redraw();
            }
        }
        let heroes = self.library.take_hero_ready();
        if !heroes.is_empty() {
            self.thumbnails.hero_ready(&heroes);
            if self.reader.is_none() && self.is_home() {
                cx.redraw();
            }
        }
        self.apply_pending(cx);
        if let Some(r) = &mut self.reader {
            r.on_background(cx);
        }
        // Status only redraws when the displayed scanning label actually changes.
        if let Some(status) = status {
            self.browsing.status = status.clone();
            let was_scanning = self.scanning;
            // An earlier pass ending doesn't end the asked rescan or a folder/text-file change.
            let asked = self.manual_rescan.filter(|&asked| status.rescan < asked);
            let waiting_roots = self.library_counts_scanning && self.scanned.as_ref() != Some(&self.roots);
            self.scanning = status.scanning || asked.is_some() || started_scan || waiting_roots;
            self.working = status.working || asked.is_some() || started_scan || waiting_roots;
            if self.reader.is_none() && !self.is_home() && !self.touching && !self.overlay_open() {
                self.refresh(cx.theme);
                cx.redraw();
            }
            if !self.scanning && self.pending_home.is_none() && self.scanned.as_ref() == Some(&self.roots) {
                self.library_counts_scanning = false;
            }
            if self.reader.is_none() && was_scanning != self.scanning && !self.is_home() && self.search.is_none() {
                cx.redraw();
            }
            // A wake's rescan repeats what is already known; Refresh announces it all.
            let shown = self.wake_rescan.as_ref().filter(|_| self.manual_rescan.is_none()).map(|(_, e)| e);
            // A visible empty state already presents the failure and its action.
            // Retain diagnostics and notify when books or overlays hide that state.
            let inline = self.reader.is_none()
                && self.overlay.is_none()
                && self.search.is_none()
                && self.selection.is_none()
                && self.books.is_empty()
                && self.home_view.continue_id.is_none()
                && (self.is_home() || (self.is_top_level() && !self.in_groups() && self.folders.is_empty()))
                && (!status.missing.is_empty() || !self.scanning);
            for error in &status.errors {
                if !self.errors.contains(error) && !shown.is_some_and(|shown| shown.contains(error)) {
                    log::warn!("{error}");
                    if !inline {
                        cx.toast("Library scan needs attention. Open Library options → Scan diagnostics.", None);
                    }
                }
            }
            if !status.scanning && self.wake_rescan.as_ref().is_some_and(|&(asked, _)| status.rescan >= asked) {
                self.wake_rescan = None;
            }
            if was_scanning && !self.scanning && self.manual_rescan.is_some() {
                self.manual_rescan = None;
                if status.errors.is_empty() {
                    cx.toast("Library updated", None);
                }
            }
            if status.missing != self.missing_roots {
                self.missing_roots = status.missing;
                if self.reader.is_none() {
                    self.refresh(cx.theme);
                    cx.redraw();
                }
            }
            self.errors = status.errors;
        }
        self.finish_name_save(cx);
        self.redraw_home_status(cx);
        if let Some(snapshot) = self.library.take() {
            self.receive(snapshot, cx);
        }
        self.sync_scanning_dots(cx.now);
        for reply in self.worker.drain() {
            match reply {
                Reply::Fonts(fonts) => {
                    self.fonts = fonts.clone();
                    if let Some(r) = &mut self.reader {
                        r.set_fonts(fonts, cx.theme);
                    }
                }
                Reply::Error { generation: 0, message } => {
                    self.engine_error = Some(message.clone());
                    cx.toast(message, None);
                    if self.reader.is_some() {
                        self.worker.send(Command::Close);
                        self.returned(cx);
                    }
                }
                reply => self.reader_reply(reply, cx),
            }
        }
    }
    fn after_present(&mut self) {
        self.persist_navigation();
        if let Some(r) = &mut self.reader {
            r.after_present();
        }
    }
    fn set_covered(&mut self, covered: bool) {
        if let Some(r) = &mut self.reader {
            r.set_covered(covered);
        }
    }
    fn take_page_turn(&mut self) -> bool {
        self.reader.as_mut().is_some_and(|r| r.take_page_turn())
    }
    fn on_sleep(&mut self) {
        // A clash sheet can wait through sleep, and power can fail meanwhile.
        self.persist_paste();
        self.flush_navigation();
        self.touching = false;
        // Nothing runs while asleep; it starts over after waking.
        self.worker.send(Command::StopPrelayout);
        self.prelayout_due = true;
        if let Some(r) = &mut self.reader {
            r.on_sleep();
        }
    }
    fn on_wake(&mut self, now: std::time::Instant) {
        // Waking is usually for reading: wait for the idle delay again.
        self.last_input = now;
        // A library folder that went missing may be back (a computer
        // restored it, or the storage is ready now).
        if !self.missing_roots.is_empty() {
            // A wake during an earlier wake's pass finds the errors cleared
            // by its start, so it keeps what that wake had shown.
            let mut shown = self.wake_rescan.take().map(|(_, shown)| shown).unwrap_or_default();
            for error in &self.errors {
                if !shown.contains(error) {
                    shown.push(error.clone());
                }
            }
            self.wake_rescan = Some((self.library.rescan_without_retry(), shown));
        }
        // A new day or week since the card was drawn.
        self.reload_stats_card();
        // The open book asks the server for its position after a wake.
        if let Some(r) = &mut self.reader {
            r.on_wake(now);
        }
    }
    fn set_dark(&mut self, dark: bool, cx: &mut EventCx) {
        self.worker.set_dark(dark);
        if let Some(reader) = &mut self.reader {
            reader.set_dark(dark, cx);
        }
    }
    fn waiting_for_dark(&self) -> bool {
        self.reader.as_ref().is_some_and(Screen::waiting_for_dark)
    }
    /// Plain reading, or Home or Library with nothing open over them.
    fn can_relayout(&self) -> bool {
        !matches!(&self.overlay, Some(Overlay::Crash(_)))
            && !matches!(&self.overlay,Some(Overlay::Details(d)) if d.recovery_owner)
            && !self.failure_report_active
            && self.failure_reports.is_empty()
            && !self.pasting()
            && self.pending_deletes.is_empty()
            && self.reader.as_ref().is_none_or(|r| r.can_relayout())
    }
    fn can_auto_turn(&self) -> bool {
        match &self.reader {
            Some(reader) => reader.can_auto_turn(),
            None => self.allows_top_drawer(),
        }
    }
    fn sleep_art(&mut self, width: u32, height: u32) -> Option<SleepArt> {
        let settings = self.store.settings();
        let picture = match settings.sleep_show {
            SleepShow::BookCover => false,
            SleepShow::Pictures => true,
            SleepShow::CoverWhileReading => self.reader.is_none(),
        };
        if picture && let Some(art) = self.sleep_picture(width, height, &settings) {
            return Some(art);
        }
        self.sleep_cover(width, height)
    }
    fn after_sleep_present(&mut self) {
        if let Some(name) = self.sleep_shown.take() {
            let path = self.store.sleep_cache_dir().join(sleep::LAST);
            if let Err(e) = crate::store::atomic_bytes(&path, name.as_bytes()) {
                log::warn!("saving the last sleep picture: {e:#}");
            }
        }
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        if let Some(reader) = &self.reader {
            return reader.capture_state();
        }
        let rect = |r: Rect| [r.x, r.y, r.w, r.h];
        let t = Theme::for_dpi(300);
        let mut state = serde_json::json!({"screen": self.name(), "viewport": [self.screen.w, self.screen.h],
            "library_page": self.pager.page + 1,
            "navigation": { "home": rect(self.home_view.home_tab), "library": rect(self.home_view.library_card), "clock": rect(self.battery_rect), "search": rect(self.search_action.rect()), "stats": rect(self.home_view.stats_card), "refresh": rect(self.rescan_action.rect()), "transfer":rect(self.transfer_action.rect()), "open_library":rect(self.home_view.open_library.hit_rect()), "quit": rect(self.exit.rect()) }});
        state["crash_notice"] = serde_json::json!(self.crash_notice.as_ref().map(|n| &n.filename));
        if let Some(Overlay::Crash(crash)) = &self.overlay {
            state["crash_recovery"] = serde_json::json!({"content":crash.message,"ack":rect(crash.view.delete.rect()),"later":rect(crash.view.cancel.rect())});
        }
        if !self.is_home() {
            state["library"] = serde_json::json!({
                "browse":self.navigation.browse.label(),"folder":self.navigation.folder,"group":self.navigation.group,"series":self.navigation.series,
                "view":if self.list(){"List"}else{"Tiles"},"sort":self.sort.label(),"page":self.browsing.main.collection.displayed,"pages":self.browsing.main.collection.bounds.total(),"available":self.browsing.main.collection.bounds.available(),"capacity":self.grid.paging().per_page,
                "close":self.show_browse_close().then(||rect(self.browsing.close.rect())),
                "body":rect(self.grid.rect()),"header":rect(self.path_rect),"sort_target":rect(self.sort_button.rect()),"overflow":rect(self.browsing.overflow.rect()),"pager":rect(self.browsing.main.pagination.geometry.counter),"previous":rect(self.browsing.main.pagination.geometry.previous),"next":rect(self.browsing.main.pagination.geometry.next),"expanded":rect(self.browsing.main.pagination.geometry.bar),"return":rect(self.browsing.main.pagination.geometry.return_hit),
                "visible":self.grid.cells().iter().map(|(i,r)|serde_json::json!({"target":format!("{:?}",self.folders.get(*i).map(|p|Target::Folder(p.clone())).or_else(||self.tile(*i).map(|g|Target::Group(g.group.clone(),g.series.clone()))).or_else(||self.grid_book(*i).map(|b|Target::Book(b.id.clone())))),"id":self.grid_book(*i).map(|b|&b.id),"name":self.grid_book(*i).map(|b|b.metadata.title.clone()).or_else(||self.folders.get(*i).map(|p|collections::name(p))).or_else(||self.tile(*i).map(|g|g.name.clone())),"count":self.folders.get(*i).map(|p|self.collections.folders[p].count).or_else(||self.tile(*i).map(|g|g.books.len())),"cell":rect(*r),"cover":rect(self.cover_rect(*r,&self.library_theme(&t)))})).collect::<Vec<_>>(),
                "empty":{"accessible_name":"Empty folders","page":self.browsing.empty.collection.displayed,"pages":self.browsing.empty.collection.bounds.total(),"count":self.browsing.empty_paths.len(),"body":rect(self.browsing.empty.body),"pager":rect(self.browsing.empty.pagination.geometry.counter),"visible":self.browsing.empty_grid.cells().iter().map(|(i,r)|serde_json::json!({"path":self.browsing.empty_paths[*i],"cell":rect(*r)})).collect::<Vec<_>>()},
                "search":self.search.as_ref().map(|s|serde_json::json!({"query":s.field.value(),"applied":s.folded,"pending":s.debounce_at.is_some(),"scope":format!("{:?}",s.scope),"count":self.books.len(),"complete":self.search_results_complete(),"keyboard":s.keyboard.visible,"keyboard_rect":rect(s.keyboard.rect()),"field":rect(s.field.rect()),"scope_selector":rect(s.scope_button.rect()),"scope_selector_label":s.scope_button.label,"scope_name":library_search::scope_name(&s.scope),"origin_scope":s.here.as_ref().map(library_search::scope_name),"clear":rect(s.field.clear_rect()),"footer":rect(self.header),"scope_fit_error":s.scope_fit_error})),
                "temporary_reveal":self.browsing.saved_navigation.is_some(),"scanning":self.scanning,"fit_error":self.browsing.main.pagination.fit_error,
            });
        }
        if let Some(selection) = &self.selection {
            state["management"] = serde_json::json!({"selected":selection.items.len(),"carrying":selection.carrying,
                "all":rect(selection.all.rect()),"move":rect(selection.move_items.rect()),"delete":rect(selection.delete.rect()),"cancel":rect(selection.cancel.rect()),"paste":rect(selection.paste.rect()),"paste_reason":self.paste_reason(),"pending":self.pending_deletes.len(),"items":selection.items.iter().map(|t|format!("{t:?}")).collect::<Vec<_>>()});
        }
        if let Some(Overlay::Menu(Target::Folder(path), menu)) = &self.overlay {
            state["folder_menu"] = serde_json::json!({"path":path,"panel":rect(menu.rect()),"page":menu.page(),"actions":menu.items.iter().zip(menu.item_rects(&self.library_theme(&t))).map(|((_,label),r)|serde_json::json!({"label":label,"rect":rect(r)})).collect::<Vec<_>>()});
        }
        if let Some(Overlay::Name(s)) = &self.overlay {
            state["name_editor"] = serde_json::json!({"panel":rect(s.sheet.rect()),"draft":s.field.value(),"field":rect(s.field.rect()),"keyboard":s.keyboard.visible,"keyboard_rect":rect(s.keyboard.rect()),"submit":rect(s.submit.rect()),"submit_enabled":s.submit.enabled,"cancel":rect(s.cancel.rect()),"error":s.error,"working":s.working});
        }
        if let Some(Overlay::Confirm(c)) = &self.overlay {
            state["delete_confirmation"] = serde_json::json!({"panel":rect(c.sheet.rect()),"message":c.message,"impact":c.impact,"working":c.working,"delete":rect(c.delete.rect()),"cancel":rect(c.cancel.rect())});
        }
        if let Some(Overlay::Clash(c)) = &self.overlay {
            state["conflict"] = c.capture();
        }
        if let Some(Overlay::Browse(menu)) = &self.overlay {
            state["browse_picker"] = serde_json::json!({"panel":rect(menu.rect()),"rows":menu.item_rects(&self.library_theme(&t)).iter().map(|r|rect(*r)).collect::<Vec<_>>()});
        }
        if let Some(Overlay::LibraryOptions(menu)) = &self.overlay {
            state["library_options"] = serde_json::json!({"panel":rect(menu.rect()),
                "actions":menu.items.iter().zip(menu.item_rects(&self.library_theme(&t))).map(|((icon,label),r)|serde_json::json!({"icon":icon.map(|i|format!("{i:?}")),"label":label,"rect":rect(r)})).collect::<Vec<_>>()});
        }
        if let Some(Overlay::SearchScope(menu)) = &self.overlay {
            state["scope_picker"] = serde_json::json!({"panel":rect(menu.rect()),"rows":menu.item_rects(&self.library_theme(&t)).iter().map(|r|rect(*r)).collect::<Vec<_>>()});
        }
        if let Some(Overlay::Sort(menu)) = &self.overlay {
            state["sort_view"] = serde_json::json!({"panel":rect(menu.rect()),"rows":menu.item_rects(&self.library_theme(&t)).iter().map(|r|rect(*r)).collect::<Vec<_>>(),"view":menu.choice_rect().map(rect)});
        }
        if self.is_home() {
            state["home"] = serde_json::json!({
                "page": self.home_view.collection.displayed, "pages": self.home_view.collection.bounds.total(),
                "capacity": self.home_view.columns, "candidates": self.books.iter().map(|b| &b.id).collect::<Vec<_>>(),
                "visible": self.grid.cells().iter().map(|(i, r)| serde_json::json!({"id": self.books[*i].id, "cell": rect(*r), "cover": rect(self.cover_rect(*r, &t))})).collect::<Vec<_>>(),
                "featured": self.featured_book().map(|b| serde_json::json!({"id": b.id, "title": b.metadata.title, "subtitle": b.metadata.subtitle, "author": b.metadata.authors, "full_metadata": self.full_book(&b.id).is_some(), "cover": rect(self.home_view.continue_cover)})),
                "body": rect(self.home_view.shelf_body), "dots": rect(self.home_view.pagination.geometry.counter),
                "prompt_rect":rect(self.home_view.prompt),"choose_folders":rect(self.home_view.folders.hit_rect()),"file_transfer":rect(self.home_view.transfer.hit_rect()),
                "first_use_body":rect(self.home_view.first_use_body),"first_use_text":rect(self.home_view.first_use_text),
                "open_library_enabled": self.home_view.open_library.enabled, "prompt": self.home_message().map(|m| m.text()), "complete": self.home.complete,
                "reader_context": self.home_view.reading.as_ref().map(|r| serde_json::json!({"id":r.id,"chapter":r.chapter,"book":r.book,"chapter_values":r.chapter_values})),
                "progress_hit": rect(self.home_view.progress_hit), "metadata_snapshot_books": self.pending.as_ref().map(|s| s.index.books.len()), "browsing_ready": self.browsing_ready, "index_books": self.index.books.len()
            });
        }
        if let Some(Overlay::Menu(Target::Book(id), menu)) = &self.overlay {
            state["book_menu"] = serde_json::json!({"id": id, "page": menu.page(), "panel": rect(menu.rect()), "actions": menu.items.iter().zip(menu.item_rects(&t)).map(|((_, label), r)| serde_json::json!({"label": label, "rect": rect(r)})).collect::<Vec<_>>()});
        }
        if let Some(Overlay::Details(details)) = &self.overlay {
            state["details"] = details.capture_book();
        }
        if let Some(Overlay::HomeProgress(menu)) = &self.overlay {
            state["progress_menu"] = serde_json::json!({"panel":rect(menu.rect()),"display":menu.item_rects(&self.library_theme(&t)).into_iter().map(rect).collect::<Vec<_>>(),"scope":menu.choice_rect().map(rect)});
        }
        if let Some(Overlay::Synopsis(synopsis)) = &self.overlay {
            state["synopsis"] = serde_json::json!({"page": synopsis.text.pager.page + 1, "pages": synopsis.text.pager.pages, "body": rect(synopsis.text.body())});
        }
        state
    }
    fn before_settings(&mut self) -> anyhow::Result<()> {
        if let Some(r) = &mut self.reader {
            r.before_settings()?;
        }
        self.flush_navigation();
        Ok(())
    }
    fn on_relayout(&mut self) -> anyhow::Result<()> {
        self.persist_paste();
        self.flush_navigation();
        if let Some(r) = &mut self.reader {
            r.on_relayout()?;
        }
        Ok(())
    }
    fn owns_save_recovery(&self) -> bool {
        (self.reader.is_none()
            && (self.failure_report_active || matches!(&self.overlay,Some(Overlay::Details(d)) if d.recovery_owner)))
            || self.reader.as_ref().is_some_and(|r| r.owns_save_recovery())
    }
    fn on_quit(&mut self) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.pending_deletes.is_empty() && self.pending_marks.is_empty(),
            "A Library operation is still running. Wait and retry."
        );
        anyhow::ensure!(
            !self.failure_report_active && self.failure_reports.is_empty(),
            "Review and close the Library operation report before exiting."
        );
        self.persist_paste();
        self.library.check_mutations_saved()?;
        // A failed navigation save is shown but doesn't keep the app open.
        self.flush_navigation();
        if let Some(r) = &mut self.reader {
            r.on_quit()?;
        }
        Ok(())
    }
}
