//! Frozen 57A–C Home composition and bounded, transient shelf carousel.
//! Summary eligibility/order remains in library::home. Full featured metadata
//! comes from the existing worker snapshot, never filesystem reads in draw/layout.
use super::cover_draw::draw_cover_fit;
use super::*;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::SECONDARY;
use crate::ui::theme::{DIVIDER, TypeRole};
use crate::ui::widgets::pager::{
    collection::{Bounds, Collection},
    gesture::{Outcome, PaginationGesture},
    universal::{Placement, UniversalPagination, Variant},
};

/// Home's layout and touch state.
pub(super) struct HomeView {
    /// The book Continue reading shows.
    pub continue_id: Option<String>,
    pub continue_rect: Rect,
    /// Where the Continue reading cover sits inside `continue_rect`.
    pub continue_cover: Rect,
    /// Portrait solo mode (Recent books hidden): title above, big cover, progress below.
    pub continue_stacked: bool,
    pub continue_press: Press,
    /// The line under Continue reading, when Recent books follow.
    pub divider_y: Option<i32>,
    pub library_card: Rect,
    pub library_card_press: Press,
    /// The Reading stats card, beside the Library card.
    pub stats_card: Rect,
    pub stats_card_press: Press,
    /// Its subtitle, from `stats/summary.json`; see `reload_stats_card`.
    pub stats_subtitle: String,
    /// Where Home's message goes, and the two ways to get books under it.
    pub prompt: Rect,
    pub first_use_text: Rect,
    pub first_use_body: Rect,
    pub transfer: Button,
    pub folders: Button,
    pub open_library: Button,
    /// Home's message and Library subtitle as last drawn.
    pub drawn: Option<(Option<HomeMessage>, String)>,
    /// The notice's spot, kept free on Home whether or not there is one.
    pub notice_rect: Rect,
    pub notice_press: Press,
    pub collection: Collection,
    pub pagination: UniversalPagination,
    pub gesture: PaginationGesture,
    pub shelf_body: Rect,
    pub pager_slot: Rect,
    pub home_tab: Rect,
    pub progress_hit: Rect,
    pub progress_press: Press,
    pub progress_mode: usize,
    pub chapter_scope: bool,
    pub reading: Option<crate::screens::reader::HomeReading>,
    pub columns: usize,
    pub membership: Vec<String>,
}
impl HomeView {
    /// Its cards, notice and buttons, pressed, for `NormalVisual`.
    pub fn visual_state(&self) -> [bool; 7] {
        [
            self.notice_press.is_down(),
            self.library_card_press.is_down(),
            self.stats_card_press.is_down(),
            self.continue_press.is_down(),
            self.transfer.is_pressed(),
            self.folders.is_pressed(),
            self.open_library.is_pressed(),
        ]
    }
    pub fn new() -> Self {
        Self {
            continue_id: None,
            continue_rect: Rect::default(),
            continue_cover: Rect::default(),
            continue_stacked: false,
            continue_press: Press::default(),
            divider_y: None,
            library_card: Rect::default(),
            library_card_press: Press::default(),
            stats_card: Rect::default(),
            stats_card_press: Press::default(),
            stats_subtitle: String::new(),
            prompt: Rect::default(),
            first_use_text: Rect::default(),
            first_use_body: Rect::default(),
            transfer: Button::control("File transfer", ButtonKind::Primary).with_icon(Icon::Transfer),
            folders: Button::control("Choose folders", ButtonKind::Secondary).with_icon(Icon::Folder),
            open_library: Button::control("Open Library", ButtonKind::Primary).with_icon(Icon::Folder),
            drawn: None,
            notice_rect: Rect::default(),
            notice_press: Press::default(),
            collection: Collection::new(0x484f4d45, 4, Bounds::Known(0), 1),
            pagination: UniversalPagination::new(Variant::Compact).with_trailing_dots(),
            gesture: PaginationGesture::default(),
            shelf_body: Rect::default(),
            pager_slot: Rect::default(),
            home_tab: Rect::default(),
            progress_hit: Rect::default(),
            progress_press: Press::default(),
            progress_mode: 0,
            chapter_scope: false,
            reading: None,
            columns: 4,
            membership: Vec::new(),
        }
    }
}

impl Books {
    /// Subtitle for Home's Library card from cached counts, without touching the index.
    pub(super) fn library_card_subtitle(&self) -> String {
        if self.manual_rescan.is_some() {
            "Rescanning…".into()
        } else if self.library_counts_scanning {
            "Scanning…".into()
        } else if self.home.library_folders > 0 || self.home.library_books > 0 {
            smart_counts(self.home.library_folders, self.home.library_books)
        } else if self.scanning || self.home_message() == Some(HomeMessage::Finding) {
            "Scanning…".into()
        } else {
            "Empty".into()
        }
    }
    /// What Home says when it has no book to show. The worker marks the Home
    /// of an unscanned, empty index complete, and the Library counts include
    /// empty folders: only a finished scan of these folders says there are no
    /// books.
    pub(super) fn home_message(&self) -> Option<HomeMessage> {
        if self.home_view.continue_id.is_some() || !self.books.is_empty() {
            return None;
        }
        if !self.scanning && !self.missing_roots.is_empty() {
            return Some(HomeMessage::FolderMissing);
        }
        if !self.scanning && !self.errors.is_empty() {
            return Some(HomeMessage::ScanFailed);
        }
        if !self.home.books.is_empty() {
            return Some(HomeMessage::OpenLibrary);
        }
        // Building Home failed: nothing is known either way.
        if !self.home.complete && !self.scanning && self.pending_home.is_none() {
            return Some(HomeMessage::OpenLibrary);
        }
        let scanned = !self.scanning && self.scanned.as_ref() == Some(&self.roots);
        let unapplied = self.changes.last().is_some_and(|(revision, _)| *revision > self.worker_home_revision);
        Some(if scanned && self.pending_home.is_none() && !unapplied {
            if self.missing_roots.is_empty() { HomeMessage::NoBooks } else { HomeMessage::FolderMissing }
        } else {
            HomeMessage::Finding
        })
    }
    #[cfg(test)]
    pub(super) fn library_card_fallback(&self) -> String {
        self.library_card_subtitle()
    }
    /// Reads `stats/summary.json` again for the Reading stats card, at
    /// startup, back on Home and on waking (today may have changed). Not
    /// while a book is open: its writer updates the file when it goes idle,
    /// so it is current only once the reader is dropped.
    pub(super) fn reload_stats_card(&mut self) {
        if self.reader.is_none() && self.home_reading_stats {
            let summary = crate::stats::store::read_summary(&self.store.root());
            self.home_view.stats_subtitle = stats_subtitle(summary.as_ref(), crate::stats::Day::today());
        }
    }
    pub(super) fn home_status(&self) -> (Option<HomeMessage>, String) {
        (self.home_message(), self.library_card_subtitle())
    }
    /// Scan results change Home's message and subtitle without changing its
    /// books.
    pub(super) fn redraw_home_status(&self, cx: &mut EventCx) {
        if self.is_home()
            && self.reader.is_none()
            && self.home_view.drawn.as_ref().is_some_and(|d| *d != self.home_status())
        {
            cx.redraw();
        }
    }
    /// Home's grid: recent priority with eligible unread backfill after real history.
    pub(super) fn home_grid_books(&self, recents: usize, shelf: usize) -> Vec<Book> {
        if !self.home.books.iter().any(|entry| entry.status.last_opened > 0) {
            return Vec::new();
        }
        let entries = self.home.recommendations(recents.max(shelf));
        entries.iter().map(|e| e.book.clone()).collect()
    }
    pub(super) fn refresh_home(&mut self, base: &Theme) {
        let v = ReferenceViewport::new(self.screen);
        let t = base.with_reference(v);
        let landscape = self.screen.w > self.screen.h;
        let columns = if landscape { 5 } else { 4 };
        let anchor = self.books.get(self.grid.page * self.home_view.columns).map(|b| b.id.clone());
        let old_page = self.home_view.collection.displayed;
        self.books = if self.home_recent_books { self.home_grid_books(columns * 3, columns * 3) } else { Vec::new() };
        let membership: Vec<_> = self.books.iter().map(|b| b.id.clone()).collect();
        let page = if columns != self.home_view.columns {
            anchor.and_then(|id| membership.iter().position(|x| x == &id)).map_or(old_page, |i| i / columns + 1)
        } else {
            old_page
        };
        if membership != self.home_view.membership || columns != self.home_view.columns {
            self.home_view.collection.reconfigure(
                0x484f4d45,
                self.home_view.collection.gesture_owner(Rect::default()).revision + 1,
                columns,
                Bounds::Known(self.books.len().div_ceil(columns)),
            );
            self.home_view.membership = membership;
            self.home_view.columns = columns;
        }
        if let Some(ticket) =
            self.home_view.collection.navigate(crate::ui::widgets::pager::collection::Navigation::Page(
                page.min(self.books.len().div_ceil(columns).max(1)),
            ))
        {
            self.home_view.collection.accept(ticket);
        }
        self.folders.clear();
        self.shared_names.clear();
        self.tiles.clear();
        self.home_view.continue_id = self.home.resume().map(|e| e.book.id.clone());
        let featured = self.home_view.continue_id.is_some();
        let shelf = !self.books.is_empty();
        let solo = featured && !shelf;
        self.home_view.continue_stacked = solo && !landscape;
        self.home_view.continue_cover = if !featured {
            Rect::default()
        } else if solo && !landscape {
            v.rect(105., 71.3, 150., 225.)
        } else if solo {
            v.rect(15., 99., 148., 222.)
        } else if landscape {
            v.rect(15., 61.5, 91., 136.5)
        } else {
            v.rect(15., 58., 131., 196.5)
        };
        self.home_view.continue_rect = if !featured {
            Rect::default()
        } else if solo && !landscape {
            v.rect(24., 51., 312., 383.)
        } else if solo {
            v.rect(15., 46., 393., 313.)
        } else if landscape {
            v.rect(15., 54., 393., 151.5)
        } else {
            v.rect(15., 58., 328., 196.5)
        };
        let shelf_y = if !featured {
            if landscape { 54. } else { 58. }
        } else if landscape {
            217.5
        } else {
            283.5
        };
        self.home_view.divider_y =
            (shelf && featured).then(|| v.rect(0., shelf_y - if landscape { 6. } else { 12. }, 0., 0.).y);
        let shelf_rect = if landscape { v.rect(15., shelf_y, 393., 137.) } else { v.rect(15., shelf_y, 328., 146.) };
        self.grid = Grid::new(self.books.len(), columns, 1);
        self.grid.place(if shelf { shelf_rect } else { Rect::default() }, t.px(if landscape { 10. } else { 8. }), 0);
        self.grid.page = self.home_view.collection.displayed - 1;
        self.home_view.shelf_body = if shelf {
            let floor = if landscape { v.rect(0., 359., 0., 0.).y } else { v.rect(0., 435., 0., 0.).y };
            Rect { h: (floor - shelf_rect.y).max(0), ..shelf_rect }
        } else {
            Rect::default()
        };
        self.header = Rect::default();
        self.home_view.pager_slot =
            super::browsing::dock_slot(self.screen, self.home_view.collection.bounds.total(), &t);
        self.place_books_shell(base);
        self.home_view.first_use_body =
            if landscape { v.rect(0., 45., 420., 315.) } else { v.rect(0., 45., 360., 390.) };
        self.place_home_prompt(base);
        self.prioritize();
    }

    // Scan completion can change the available actions without changing the grid.
    pub(super) fn place_home_prompt(&mut self, base: &Theme) {
        let t = base.with_reference(ReferenceViewport::new(self.screen));
        let body = self.home_view.first_use_body;
        let message = self.home_message();
        let two = message == Some(HomeMessage::NoBooks);
        let group = Rect::centered(body.center(), t.px(280.), t.px(if two { 132. } else { 80. }));
        let first = Rect::new(group.x, group.y + t.px(36.), group.w, t.px(44.));
        let last = Rect { y: group.bottom() - first.h, ..first };
        let view = &mut self.home_view;
        view.first_use_text = Rect { h: t.px(24.), ..group };
        view.prompt = match message {
            Some(HomeMessage::Finding | HomeMessage::ScanFailed) => Rect::centered(body.center(), group.w, t.px(70.)),
            _ => view.first_use_text,
        };
        view.open_library.place_with_hit(first, first);
        view.transfer.place_with_hit(first, first);
        view.folders.place_with_hit(last, last);
    }
    pub(super) fn place_books_shell(&mut self, _base: &Theme) {
        let v = ReferenceViewport::new(self.screen);
        let landscape = self.screen.w > self.screen.h;
        self.home_view.home_tab = if landscape { v.rect(428., 136., 46., 44.) } else { v.rect(109., 435., 70., 44.) };
        self.home_view.library_card =
            if landscape { v.rect(428., 180., 46., 44.) } else { v.rect(181., 435., 70., 44.) };
        self.home_action.place(self.home_view.home_tab);
        self.home_view.stats_card = if landscape { v.rect(342., 1., 44., 44.) } else { v.rect(222., 1., 44., 44.) };
        self.home_view.notice_rect =
            v.rect(15., if landscape { 45. } else { 435. }, if landscape { 393. } else { 90. }, 0.);
        self.battery_rect = v.rect(15., 1., 68., 44.);
        self.search_action.place(if landscape { v.rect(298., 1., 44., 44.) } else { v.rect(178., 1., 44., 44.) });
        let adjacent = if landscape { v.rect(386., 1., 44., 44.) } else { v.rect(266., 1., 44., 44.) };
        self.rescan_action.place(Rect::default());
        self.transfer_action.place(adjacent);
        self.exit.place(if landscape { v.rect(430., 1., 44., 44.) } else { v.rect(310., 1., 44., 44.) });
        self.settings_action.place(Rect::default());
    }
    pub(super) fn reset_home_page(&mut self) {
        if let Some(ticket) =
            self.home_view.collection.navigate(crate::ui::widgets::pager::collection::Navigation::First)
        {
            self.home_view.collection.accept(ticket);
        }
        self.grid.page = 0;
        self.home_view.gesture.cancel();
    }
    /// Full metadata is borrowed from the existing published index. No IO here.
    pub(super) fn featured_book(&self) -> Option<&Book> {
        let id = self.home_view.continue_id.as_deref()?;
        self.full_book(id).or_else(|| self.book(id))
    }
    /// Home stores short summaries. Only enrich a visible tile from a
    /// matching published record, without preparing the browsing index.
    pub(super) fn shelf_book<'a>(&'a self, shown: &'a Book) -> &'a Book {
        self.full_book_for(shown).unwrap_or(shown)
    }

    pub(super) fn home_covers(&self, t: &Theme) -> Vec<CoverSpec> {
        if !self.is_home() {
            return Vec::new();
        }
        let mut specs = Vec::new();
        if let Some(book) = self.featured_book() {
            let cover = self.home_view.continue_cover;
            specs.extend(CoverSpec::of(&book.id, &book.cover, cover, continue_cover_fit(cover)));
        }
        for (i, cell) in self.grid.cells() {
            if let Some(book) = self.grid_book(i) {
                specs.extend(CoverSpec::of(&book.id, &book.cover, self.cover_rect(cell, t), Fit::Cover));
            }
        }
        specs
    }
    pub(super) fn home_controls(&mut self, g: &Gesture, cx: &mut EventCx) -> Option<Action> {
        if !self.is_home() {
            return None;
        }
        if self.rescan_action.on_gesture(g) {
            cx.refresh(self.screen, RefreshMode::Clean);
            return Some(Action::None);
        }
        if self.home_view.progress_press.on_gesture(g, self.home_view.progress_hit) == Some(PressEvent::Tap) {
            let t = cx.theme.with_reference(ReferenceViewport::new(self.screen));
            let settings = self.store.settings();
            let menu = PopupMenu::home_progress(
                self.home_view.progress_hit,
                self.screen,
                &t,
                settings.home_progress_mode,
                settings.home_chapter_scope,
            );
            self.overlay = Some(Overlay::HomeProgress(menu));
            self.home_view.gesture.cancel();
            self.home_view.continue_press = Press::default();
            return Some(Action::None);
        }
        let outcome = self.home_view.gesture.on_gesture(
            g,
            self.home_view.collection.gesture_owner(self.home_view.shelf_body),
            self.store.settings().pagination_swipe,
        );
        if outcome != Outcome::Ignored {
            self.grid.on_gesture(&Gesture::Cancel(g.pos()));
            self.home_view.continue_press = Press::default();
            if let Outcome::Navigate(step) = outcome
                && let Some(ticket) = self.home_view.collection.navigate(step.into())
            {
                self.home_view.collection.accept(ticket);
                self.grid.page = self.home_view.collection.displayed - 1;
                self.prioritize();
                cx.refresh(self.grid.rect(), RefreshMode::Ui);
                cx.redraw();
            }
            return Some(Action::None);
        }
        None
    }
    pub(super) fn draw_home(&mut self, cx: &mut DrawCx) {
        let v = ReferenceViewport::new(self.screen);
        let t = cx.theme.with_reference(v);
        let mut hints = Vec::new();
        let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, &t, &mut hints);
        self.draw_home_reference(&mut local);
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
    }
    fn draw_home_reference(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let landscape = self.screen.w > self.screen.h;
        self.draw_books_top(cx);
        self.draw_continue(cx);
        if let Some(y) = self.home_view.divider_y {
            cx.hline(y, self.grid.rect().x, self.grid.rect().right(), t.hairline, DIVIDER);
        }
        for (i, cell) in self.grid.cells() {
            let book = &self.books[i];
            let cover = self.cover_rect(cell, t);
            let entry = self.home.books.iter().find(|e| e.book.id == book.id);
            let badges = super::cover_draw::Badges {
                top: entry.is_some_and(|e| e.is_pinned()),
                bottom: entry.is_some_and(|e| e.status.finished && !e.status.rereading),
            };
            let pinned = badges.top;
            let finished = badges.bottom;
            super::cover_draw::draw_cover(cx, book, cover, &self.store, &mut self.thumbnails, badges);
            if self.grid.pressed() == Some(i) {
                cx.canvas.stroke_rounded_rect(cover, 0., t.hairline as f32, INK);
            }
            if pinned {
                draw_pinned_badge(cx, cover);
            }
            if finished {
                draw_finished_badge(cx, cover);
            }
            let book = self.shelf_book(book);
            let y = cover.bottom() + t.px(2.);
            let heading = t.text(TypeRole::Body).size(t.px_f32(10.)).weight(Weight::SemiBold);
            super::captions::Caption::for_line(book, cx.text, heading, cell.w).draw(
                cx,
                Rect::new(cell.x, y, cell.w, cell.bottom() - y),
                &super::captions::title(book),
                heading.leading(1.12),
                t.text(TypeRole::Metadata).size(t.px_f32(9.)).leading(1.12),
                None,
            );
            cx.hint(cover, RefreshMode::Ui);
        }
        self.draw_home_footer(cx);
        self.home_view.pagination.variant = if landscape { Variant::Rail } else { Variant::Compact };
        self.home_view.pagination.place(
            Placement {
                owner: self.home_view.pager_slot,
                parent: self.screen,
                screen: self.screen,
                centered: landscape,
            },
            &self.home_view.collection,
            t,
            cx.text,
        );
        self.home_view.pagination.draw(cx, &self.home_view.collection);
    }
    pub(super) fn draw_books_top(&self, cx: &mut DrawCx) {
        let v = ReferenceViewport::new(self.screen);
        let t = cx.theme.with_reference(v);
        let style = t.text(TypeRole::Body).size(t.px_f32(13.));
        let clock = crate::clock::LocalTime::now().map_or_else(|| "--:--".into(), |time| time.h24());
        cx.line(
            if self.is_home() && self.crash_notice.is_some() { "Crash report" } else { &clock },
            if self.is_home() && self.crash_notice.is_some() { style.size(t.px_f32(11.)) } else { style },
            self.battery_rect,
            HAlign::Left,
        );
        if (self.update_dot || self.crash_notice.is_some()) && !(self.is_home() && self.crash_notice.is_some()) {
            super::screen::draw_dot(cx, self.battery_rect);
        }
        for (icon, rect) in [
            (self.search_action.icon, self.search_action.rect()),
            (Icon::BarChart, self.home_view.stats_card),
            (Icon::Transfer, self.transfer_action.rect()),
            (Icon::Exit, self.exit.rect()),
        ] {
            cx.icon(
                icon,
                rect,
                t.px(17.),
                if self.selection.is_some() { crate::ui::theme::DISABLED_TEXT } else { INK },
            );
        }
        cx.hline(v.rect(0., 45., 0., 0.).y, self.screen.x, self.screen.right(), t.hairline, DIVIDER);
    }
    pub(super) fn draw_continue(&mut self, cx: &mut DrawCx) {
        let Some(book) = self.featured_book().cloned() else {
            self.home_view.progress_hit = Rect::default();
            return;
        };
        let t = cx.theme;
        let v = ReferenceViewport::new(self.screen);
        let landscape = self.screen.w > self.screen.h;
        let solo = self.books.is_empty();
        let cover = self.home_view.continue_cover;
        let (x, width, room) = if solo && !landscape {
            (v.rect(24., 0., 0., 0.).x, t.px(312.), t.px(116.) - t.px(26.))
        } else {
            (
                cover.right() + t.px(if landscape { 16. } else { 15. }),
                self.home_view.continue_rect.right() - cover.right() - t.px(if landscape { 16. } else { 15. }),
                cover.h - t.px(31.),
            )
        };
        let reading = self.home_view.reading.as_ref().filter(|r| {
            r.id == book.id
                && self.home.resume().is_some_and(|e| e.status.page == r.page && e.status.progress == r.progress)
        });
        let chapter = reading.and_then(|r| r.chapter.as_deref()).filter(|_| landscape);
        let chapter_h = if chapter.is_some() { t.px(24.) } else { 0 };
        let identity = super::identity::Identity::measure(
            cx.text,
            &book,
            t,
            width,
            room - chapter_h,
            super::identity::Context::Home { landscape, solo },
        );
        let block_h = identity.height + chapter_h + t.px(26.);
        let y = if solo && !landscape {
            let total = cover.h + t.px(8.) + block_h;
            let top = v.rect(0., 46. + (389. - total as f32 / v.scale) / 2. + 5., 0., 0.).y;
            self.home_view.continue_cover.y = top;
            top + cover.h + t.px(8.)
        } else {
            cover.center().y - (block_h + t.px(5.)) / 2
        };
        let cover = self.home_view.continue_cover;
        draw_cover_fit(cx, &book, cover, continue_cover_fit(cover), &self.store, &mut self.thumbnails);
        cx.hint(cover, RefreshMode::Ui);
        let align = if solo && !landscape { HAlign::Center } else { HAlign::Left };
        identity.draw(cx, Rect::new(x, y, width, identity.height), align);
        if let Some(chapter) = chapter {
            cx.line(
                chapter,
                t.text(TypeRole::Body).size(t.px_f32(12.)),
                Rect::new(x, y + identity.height + t.px(5.), width, t.px(15.)),
                HAlign::Left,
            );
        }
        let track_y = y + identity.height + chapter_h + t.px(8.);
        let settings = self.store.settings();
        self.home_view.progress_mode = settings.home_progress_mode.min(2);
        self.home_view.chapter_scope = settings.home_chapter_scope;
        let progress = self.home.resume().map_or(0, |e| e.status.progress).min(10000);
        cx.fill(Rect::new(x, track_y, width, t.px(2.)), LINE);
        cx.fill(Rect::new(x, track_y, (width as i64 * progress as i64 / 10000) as i32, t.px(2.)), INK);
        let stat = self.home.resume().map(|e| &e.status);
        let label = match (self.home_view.progress_mode, stat) {
            (0, Some(s)) if s.has_position => format!("Page {}", s.page + 1),
            (2, Some(s)) if s.seconds_left.is_some() => {
                format!("~{} left in book", crate::reader::speed::format_duration(s.seconds_left.unwrap() as f32))
            }
            _ => "Reading".into(),
        };
        let label = reading
            .and_then(|r| {
                if self.home_view.chapter_scope {
                    r.chapter.as_ref()?;
                    r.chapter_values[self.home_view.progress_mode].as_ref()
                } else {
                    r.book[self.home_view.progress_mode].as_ref()
                }
            })
            .cloned()
            .unwrap_or(label);
        let stats = Rect::new(x, track_y + t.px(6.), width, t.px(14.));
        let pct_w = t.px(38.);
        let text_style = t.text(TypeRole::Body).size(t.px_f32(10.));
        let selector_style = text_style.gray(SECONDARY);
        cx.line(&label, selector_style, Rect { w: (width - pct_w - t.px(12.)).max(0), ..stats }, HAlign::Left);
        let label_w = (cx.text.width(&label, text_style).ceil() as i32).min(width - pct_w - t.px(12.));
        cx.icon(
            Icon::ChevronDown,
            Rect::new(x + label_w + t.px(4.), stats.y, t.px(11.), stats.h),
            t.px(11.),
            SECONDARY,
        );
        cx.line(&format!("{}%", progress / 100), text_style.weight(Weight::SemiBold), stats, HAlign::Right);
        self.home_view.progress_hit = Rect::new(x, stats.center().y - t.px(22.), (width - pct_w).max(0), t.px(44.));
    }
    pub(super) fn draw_primary_navigation(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let landscape = self.screen.w > self.screen.h;
        for (icon, label, area) in [
            (Icon::Home, "Home", self.home_view.home_tab),
            (Icon::LibraryShelf, "Library", self.home_view.library_card),
        ] {
            let size = t.px(15.);
            let label_style = t
                .text(TypeRole::Body)
                .size(t.px_f32(11.))
                .weight(if (label == "Home") == self.is_home() { Weight::Navigation } else { Weight::Regular });
            if landscape {
                cx.icon(icon, Rect::new(area.x, area.y + t.px(5.), area.w, size), size, INK);
                cx.line(label, label_style, Rect::new(area.x, area.y + t.px(23.), area.w, t.px(14.)), HAlign::Center);
            } else {
                let w = size + t.px(5.) + cx.text.width(label, label_style).ceil() as i32;
                let x = area.center().x - w / 2;
                cx.icon(icon, Rect::new(x, area.y, size, area.h), size, INK);
                cx.line(
                    label,
                    label_style,
                    Rect::new(x + size + t.px(5.), area.y, w - size - t.px(5.), area.h),
                    HAlign::Left,
                );
            }
        }
        let active = if self.is_home() { self.home_view.home_tab } else { self.home_view.library_card };
        if landscape {
            cx.fill(
                Rect::new(self.screen.right() - t.px(4.), active.y + t.px(5.), t.px(2.), active.h - t.px(10.)),
                INK,
            );
        } else {
            cx.fill(Rect::new(active.x + t.px(15.), active.bottom() - t.px(7.), active.w - t.px(30.), t.px(2.)), INK);
        }
    }
    pub(super) fn draw_home_footer(&mut self, cx: &mut DrawCx) {
        self.draw_primary_navigation(cx);
        let t = cx.theme;
        if let Some(message) = self.home_message() {
            self.place_home_prompt(t);
            let text = self.home_view.prompt;
            if message == HomeMessage::Finding {
                self.scanning_dots.draw_notice(cx, "Finding your books", text);
            } else {
                cx.paragraph(message.text(), t.text(TypeRole::Body), text, HAlign::Center);
            }
            if message == HomeMessage::NoBooks {
                self.home_view.transfer.enabled = true;
                self.home_view.transfer.draw(cx);
            }
            if message == HomeMessage::OpenLibrary {
                self.home_view.open_library.enabled = true;
                self.home_view.open_library.draw(cx);
            }
            if matches!(message, HomeMessage::NoBooks | HomeMessage::FolderMissing) {
                self.home_view.folders.enabled = !Store::library_folders_overridden();
                self.home_view.folders.draw(cx);
            }
        }
        self.home_view.drawn = Some(self.home_status());
    }
}

/// What Home says in place of books.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HomeMessage {
    Finding,
    NoBooks,
    FolderMissing,
    OpenLibrary,
    ScanFailed,
}
impl HomeMessage {
    pub(super) fn text(self) -> &'static str {
        match self {
            Self::Finding => "Finding your books…",
            Self::NoBooks => "Your library is empty.",
            Self::FolderMissing => "Library folder not found.",
            Self::ScanFailed => "Library scan failed. Open Library options for scan diagnostics.",
            Self::OpenLibrary => "Choose your first book.",
        }
    }
}
pub(super) fn continue_cover_fit(rect: Rect) -> Fit {
    if crate::library::covers::needs_hero(rect.w.max(1) as u32, rect.h.max(1) as u32) { Fit::Hero } else { Fit::Cover }
}
pub(super) fn home_recent_cover_rect(grid: &Grid, cell: Rect, base: &Theme) -> Rect {
    // The grid is already in reference coordinates; derive scale from its pitch.
    let (width, _) = grid.base_cell_size();
    let landscape = grid.paging().per_page == 5;
    let cover_w = if landscape { width.min(base.px(70.)) } else { width };
    Rect::new(cell.x, cell.y, cover_w, cover_w * 3 / 2)
}

/// The Reading stats card's subtitle as of `today`: today's time, else this
/// week's. A summary from an earlier day or week counts for nothing there.
pub(super) fn stats_subtitle(
    summary: Option<&crate::stats::store::StatsSummary>,
    today: Option<crate::stats::Day>,
) -> String {
    use crate::screens::stats::short_duration;
    use crate::stats::Day;
    let Some(summary) = summary else { return "No reading yet".into() };
    let on = |date: &str, day: Option<Day>| day.is_some() && Day::parse(date) == day;
    if on(&summary.date, today) && summary.today_secs > 0 {
        format!("{} today", short_duration(summary.today_secs))
    } else if on(&summary.week_start, today.map(Day::monday)) && summary.week_secs > 0 {
        format!("{} this week", short_duration(summary.week_secs))
    } else {
        "None this week".into()
    }
}

/// Explanation sheet shown when tapping Home's crash notice.
pub(super) struct CrashSheet {
    pub notice: crate::report::CrashNotice,
    pub view: crate::screens::dictionaries::confirm::Confirmation<()>,
    #[cfg(feature = "desktop")]
    pub message: String,
}

impl CrashSheet {
    pub(super) fn new(t: &Theme, screen: Rect, notice: crate::report::CrashNotice) -> Self {
        let message = format!(
            "A local crash report is available:\n{}\n\nCopy the original over USB. Files → Reports in Wi-Fi transfer provides a diagnostic copy with some details omitted. Create a separate problem report in Settings → System & support. Review reports before sharing; nothing is uploaded automatically.",
            notice.display_path(),
        );
        let mut view = crate::screens::dictionaries::confirm::Confirmation::new(
            t,
            screen,
            (),
            "Verso closed unexpectedly",
            message.clone(),
        )
        .recovery();
        view.cancel.label = "Later".into();
        view.delete.label = "Close report".into();
        Self {
            notice,
            view,
            #[cfg(feature = "desktop")]
            message,
        }
    }
    pub(super) fn draw(&mut self, cx: &mut DrawCx) {
        self.view.draw_reference(cx);
    }
}
