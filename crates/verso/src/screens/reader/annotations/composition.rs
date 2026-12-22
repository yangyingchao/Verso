//! Measured rows and fixed frozen allocations. Expanding collection navigation
//! overlays the body without changing membership or row capacity.
use super::*;
use crate::gfx::{Family, TextStyle};
use crate::ui::theme::{INK, RULE, SECONDARY, TypeRole};
use crate::ui::widgets::pager::{
    collection::{Bounds, Navigation},
    universal::{Intent, Placement},
};

impl View {
    pub(super) fn style(&self, size: f32, serif: bool) -> TextStyle {
        self.theme.text(TypeRole::Body).size(self.theme.px_f32(size)).family(if serif {
            Family::Serif
        } else {
            Family::Sans
        })
    }
    fn row_content(&self, a: &Annotation) -> String {
        if a.kind == Kind::Highlight { format!("“{}”", a.quotation) } else { bookmark_label(&a.quotation) }
    }
    fn row_heights(&self, cx: &mut DrawCx, a: &Annotation) -> (i32, i32) {
        let t = &self.theme;
        let width = self.list_rect.w - t.px(48.);
        let quote = self.style(13., true).leading(18. / 13.);
        let note = self.style(11.5, false).leading(15. / 11.5);
        let q = cx.text.line_starts(&self.row_content(a), quote, width).len().min(if a.kind == Kind::Bookmark {
            1
        } else {
            3
        }) as i32;
        let n = a
            .note
            .as_ref()
            .filter(|s| !self.subset && !s.is_empty())
            .map_or(0, |s| cx.text.line_starts(s, note, width).len().min(2)) as i32;
        (q * quote.line_height() as i32, n * note.line_height() as i32)
    }
    pub(super) fn paginate_rows(&mut self, cx: &mut DrawCx, state: &State) {
        if self.measured {
            return;
        }
        let t = &self.theme;
        let anchor = self
            .list_anchor
            .as_ref()
            .and_then(|id| state.visible_records().iter().position(|a| &a.id == id))
            .or_else(|| self.rows.first().map(|(i, _)| *i))
            .or(self.row_down.take());
        self.row_pages = vec![vec![]];
        let mut used = 0;
        for &i in &self.ids {
            let Some(a) = state.visible_records().get(i) else { continue };
            let (q, n) = self.row_heights(cx, a);
            let h = (t.px(31.) + q + if n > 0 { t.px(3.) + n } else { 0 }).max(t.px(56.));
            if used + h > self.list_rect.h && !self.row_pages.last().unwrap().is_empty() {
                self.row_pages.push(vec![]);
                used = 0;
            }
            self.row_pages.last_mut().unwrap().push((i, h.min(self.list_rect.h)));
            used += h;
        }
        let page = anchor
            .and_then(|i| self.row_pages.iter().position(|p| p.iter().any(|(j, _)| *j == i)))
            .unwrap_or(self.navigation.displayed.saturating_sub(1));
        self.navigation.reconfigure(44, self.revision, 1, Bounds::Known(self.row_pages.len()));
        if let Some(ticket) = self.navigation.navigate(Navigation::Page(page + 1)) {
            self.navigation.accept(ticket);
        }
        self.measured = true;
    }
    pub(super) fn place_universal(&mut self, cx: &mut DrawCx) {
        let t = &self.theme;
        let surface = if self.subset { self.picker } else { self.screen };
        let footer = Rect::new(surface.x, surface.bottom() - t.px(44.), surface.w, t.px(44.));
        let owner = if self.subset {
            footer.inset_xy(t.px(16.), 0)
        } else {
            Rect::new(self.screen.right() - t.px(152.), footer.y, t.px(136.), footer.h)
        };
        self.universal.place(
            Placement { owner, parent: footer, screen: self.screen, centered: !self.subset },
            &self.navigation,
            t,
            cx.text,
        );
    }
    pub(super) fn intent(&mut self, intent: Intent) {
        match intent {
            Intent::Open => self.navigation.open(),
            Intent::Collapse => self.navigation.collapse(),
            Intent::Navigate(n) => {
                if let Some(ticket) = self.navigation.navigate(n) {
                    self.list_anchor = None;
                    self.navigation.accept(ticket);
                }
            }
            Intent::Slide(p) => {
                if let Some(ticket) = self.navigation.navigate(Navigation::Page(p)) {
                    self.list_anchor = None;
                    self.navigation.accept(ticket);
                }
            }
            _ => {}
        }
    }
    pub(super) fn header(&mut self, cx: &mut DrawCx, title: &str, meta: Option<String>) {
        let t = &self.theme;
        let surface = if self.subset && matches!(self.mode, Mode::List) { self.picker } else { self.screen };
        let left = if self.has_parent() {
            self.back.draw(cx);
            self.back.rect().right() + t.px(6.)
        } else {
            surface.x + t.px(16.)
        };
        let end =
            if !self.subset && matches!(self.mode, Mode::List) { self.overflow.rect().x } else { self.close.rect().x };
        let title_rect = Rect::new(left, surface.y, end - left - t.px(6.), t.px(44.));
        cx.line(title, t.text(TypeRole::Heading).family(Family::Serif).size(t.px_f32(20.)), title_rect, HAlign::Left);
        if let Some(meta) = meta {
            let width = cx.text.width(title, self.style(20., true)).ceil() as i32;
            cx.line(
                &meta,
                self.style(12., false).gray(SECONDARY),
                Rect::new(
                    title_rect.x + width + t.px(10.),
                    title_rect.y,
                    title_rect.w - width - t.px(10.),
                    title_rect.h,
                ),
                HAlign::Left,
            );
        }
        self.close.draw(cx);
        cx.fill(Rect::new(surface.x, surface.y + t.px(44.) - t.hairline, surface.w, t.hairline), RULE);
    }
    pub(super) fn draw_list(&mut self, cx: &mut DrawCx, state: &State, numbering: PageNumbering<'_>) {
        self.paginate_rows(cx, state);
        self.place_universal(cx);
        self.header(
            cx,
            if self.subset { "Highlights" } else { "Notes" },
            Some(format!("{} {}", self.ids.len(), if self.ids.len() == 1 { "entry" } else { "entries" })),
        );
        let t = &self.theme;
        if !self.subset {
            self.overflow.draw(cx);
            let wide = self.screen.w > self.screen.h;
            let widths = FILTERS.map(|s| {
                (cx.text.width(s, self.style(13., false).weight(crate::gfx::Weight::SemiBold)).ceil() as i32 + t.px(8.))
                    .max(t.px(44.))
            });
            let total = widths.iter().sum::<i32>() + t.px(4.);
            let mut x = self.screen.x + (self.screen.w - total) / 2;
            let rail = self.screen.right() - t.px(88.);
            for i in 0..3 {
                let r = if wide {
                    Rect::new(rail, self.screen.center().y - t.px(68.) + i as i32 * t.px(46.), t.px(88.), t.px(44.))
                } else {
                    Rect::new(x, self.screen.bottom() - t.px(44.), widths[i], t.px(44.))
                };
                self.tabs[i] = r;
                let selected = self.filter.selected == i;
                let label = if wide { Rect { w: r.w - t.px(10.), ..r } } else { r };
                cx.line(
                    FILTERS[i],
                    self.style(13., false)
                        .weight(if selected { crate::gfx::Weight::SemiBold } else { crate::gfx::Weight::Regular })
                        .gray(if selected { INK } else { SECONDARY }),
                    label,
                    if wide { HAlign::Right } else { HAlign::Center },
                );
                if selected {
                    cx.fill(
                        if wide {
                            Rect::new(r.right() - t.px(4.), r.y + t.px(5.), t.px(2.), r.h - t.px(10.))
                        } else {
                            Rect::new(r.x, r.bottom() - t.px(2.), r.w, t.px(2.))
                        },
                        INK,
                    );
                }
                x += r.w + t.px(2.);
            }
        }
        self.rows.clear();
        let mut y = self.list_rect.y;
        let pages = state.pages();
        if let Some(rows) = self.row_pages.get(self.navigation.displayed.saturating_sub(1)) {
            for &(i, h) in rows {
                let Some(a) = state.visible_records().get(i) else { continue };
                let r = Rect::new(self.list_rect.x, y, self.list_rect.w, h);
                self.rows.push((i, r));
                let x = r.x + t.px(16.);
                let width = r.w - t.px(48.);
                let mut meta =
                    vec![if a.kind == Kind::Highlight { "Highlight".to_string() } else { "Bookmark".to_string() }];
                if !a.chapter.trim().is_empty() {
                    meta.push(a.chapter.clone());
                }
                if state.resolving {
                    meta.push("Locating…".into());
                } else if let Some(p) = pages.get(i).copied().flatten() {
                    meta.push(format_page_status(p, numbering));
                } else {
                    meta.push("Unresolved".into());
                }
                cx.icon(
                    if a.kind == Kind::Bookmark { Icon::BookmarkFilled } else { Icon::Highlighter },
                    Rect::new(x, y + t.px(7.), t.px(13.), t.px(14.)),
                    t.px(13.),
                    SECONDARY,
                );
                cx.line(
                    &meta.join(" · "),
                    self.style(11., false).gray(SECONDARY),
                    Rect::new(
                        x + t.px(19.),
                        y + t.px(7.),
                        width - t.px(19.) - if a.note.is_some() && !self.subset { t.px(50.) } else { 0 },
                        t.px(14.),
                    ),
                    HAlign::Left,
                );
                if a.note.is_some() && !self.subset {
                    let nr = Rect::new(x + width - t.px(43.), y + t.px(7.), t.px(43.), t.px(14.));
                    cx.icon(Icon::SelectionNote, Rect::new(nr.x, nr.y, t.px(12.), nr.h), t.px(12.), SECONDARY);
                    cx.line(
                        "Note",
                        self.style(11., false).gray(SECONDARY),
                        Rect::new(nr.x + t.px(16.), nr.y, nr.w - t.px(16.), nr.h),
                        HAlign::Left,
                    );
                }
                let qy = y + t.px(24.);
                let (qh, nh) = self.row_heights(cx, a);
                cx.paragraph(
                    &self.row_content(a),
                    self.style(13., true).leading(18. / 13.),
                    Rect::new(x, qy, width, qh),
                    HAlign::Left,
                );
                if let Some(note) = &a.note
                    && !self.subset
                {
                    cx.paragraph(
                        note,
                        self.style(11.5, false).leading(15. / 11.5).gray(SECONDARY),
                        Rect::new(x, qy + qh + t.px(3.), width, nh),
                        HAlign::Left,
                    );
                }
                cx.icon(
                    Icon::ChevronRight,
                    Rect::new(r.right() - t.px(24.), r.center().y - t.px(7.), t.px(14.), t.px(14.)),
                    t.px(14.),
                    SECONDARY,
                );
                cx.fill(Rect::new(r.x, r.bottom() - t.hairline, r.w, t.hairline), RULE);
                y += h;
            }
        }
        if self.ids.is_empty() {
            let empty = match self.filter.selected {
                1 => "No highlights yet",
                2 => "No bookmarks yet",
                _ => "No highlights or bookmarks yet",
            };
            cx.paragraph(
                &state.load_error.as_ref().map_or_else(|| if state.ready { empty.into() } else { "Loading notes…".into() },
                    |cause| format!("Couldn’t load notes: {cause}\nClose and reopen this book to retry. Existing annotation files are retained; editing stays unavailable.")),
                self.style(14., false),
                self.list_rect.inset(t.px(16.)),
                HAlign::Left,
            );
        }
        cx.fill(Rect::new(self.list_rect.x, self.list_rect.bottom(), self.list_rect.w, t.hairline), RULE);
        self.import.enabled = state.can_save() && !state.resolving;
        self.export.enabled = state.can_export();
        self.universal.draw(cx, &self.navigation);
        if let Some(menu) = &mut self.menu {
            menu.draw(cx);
        }
    }
}

impl View {
    pub(super) fn detail_style(&self, kind: u8) -> TextStyle {
        match kind {
            0 => self.style(11., false).leading(15. / 11.).gray(SECONDARY),
            1 => self.style(16., true).leading(23. / 16.),
            2 => self.style(12., false),
            3 => self.style(13., false).leading(18. / 13.),
            _ => self.style(22., true).leading(29. / 22.),
        }
    }
    pub(super) fn layout_detail(&mut self, cx: &mut DrawCx, a: &Annotation, location: Option<String>) {
        let t = &self.theme;
        let meta = [Some(a.chapter.trim()), location.as_deref()]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let mut blocks = vec![];
        if a.kind == Kind::Bookmark {
            if !a.chapter.trim().is_empty() {
                blocks.push((a.chapter.clone(), 4));
            }
            if let Some(location) = location {
                blocks.push((location, 3));
            }
            blocks.push((bookmark_label(&a.quotation), 3));
        } else {
            if !meta.is_empty() {
                blocks.push((meta, 0));
            }
            blocks.push((format!("“{}”", a.quotation), 1));
        }
        if !a.created.trim().is_empty() {
            blocks.insert(
                if a.kind == Kind::Bookmark { blocks.len() } else { usize::from(!a.chapter.trim().is_empty()) },
                (crate::annotations::created_local(&a.created), 0),
            );
        }
        if let Some(note) = &a.note {
            blocks.push(("Note".into(), 2));
            blocks.push((note.clone(), 3));
        }
        let width = self.detail_body.w - t.px(12.);
        let total = blocks
            .iter()
            .map(|(s, k)| {
                if *k == 2 {
                    t.px(44.)
                } else {
                    cx.text.measure(s, self.detail_style(*k), Some(width as f32)).1.ceil() as i32 + t.px(8.)
                }
            })
            .sum::<i32>();
        let capacity = self.detail_body.h - if total > self.detail_body.h { t.px(44.) } else { 0 };
        self.detail_segments = vec![vec![]];
        let mut used = 0;
        for (text, kind) in blocks {
            if kind == 2 {
                let h = t.px(44.);
                if used + h > capacity && used > 0 {
                    self.detail_segments.push(vec![]);
                    used = 0;
                }
                self.detail_segments.last_mut().unwrap().push((text, kind, h));
                used += h;
                continue;
            }
            let style = self.detail_style(kind);
            let lh = style.line_height().ceil() as i32;
            let starts = cx.text.line_starts(&text, style, width);
            let mut start = 0;
            while start < starts.len() {
                let room = ((capacity - used - t.px(8.)) / lh).max(0) as usize;
                if room == 0 {
                    self.detail_segments.push(vec![]);
                    used = 0;
                    continue;
                }
                let end = (start + room).min(starts.len());
                let part = text[starts[start]..starts.get(end).copied().unwrap_or(text.len())].to_string();
                let h = (end - start) as i32 * lh + t.px(8.);
                self.detail_segments.last_mut().unwrap().push((part, kind, h));
                used += h;
                start = end;
            }
        }
        self.detail_pages = self
            .detail_segments
            .iter()
            .map(|p| p.iter().map(|(s, _, _)| s.as_str()).collect::<Vec<_>>().join("\n"))
            .collect();
        self.pager
            .place(Rect::new(t.px(16.), self.screen.bottom() - t.px(104.), self.screen.w - t.px(32.), t.px(44.)), t);
    }
}

impl View {
    /// Read-only detail pages retain buttons-only input while using the shared
    /// pagination presentation. PassiveNumeric never starts an editor or swipe.
    pub(super) fn detail_collection(&self) -> crate::ui::widgets::pager::collection::Collection {
        crate::ui::widgets::pager::collection::Collection::new(
            45,
            1,
            Bounds::Known(self.detail_pages.len()),
            self.pager.page + 1,
        )
    }
    pub(super) fn draw_detail_pagination(&mut self, cx: &mut DrawCx) {
        let c = self.detail_collection();
        let owner = self.pager.rect();
        self.detail_pagination.place(
            Placement { owner, parent: owner, screen: self.screen, centered: true },
            &c,
            &self.theme,
            cx.text,
        );
        self.detail_pagination.draw(cx, &c);
    }
    pub(super) fn detail_pagination_gesture(&mut self, g: &Gesture) {
        let mut c = self.detail_collection();
        if let Some(Intent::Navigate(n)) = self.detail_pagination.on_gesture(g, &c, self.screen, &self.theme)
            && let Some(ticket) = c.navigate(n)
        {
            self.pager.set(ticket.page - 1, self.detail_pages.len());
        }
    }
}
