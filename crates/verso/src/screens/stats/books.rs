//! Frozen 65A–C. Eligibility/order/lifetime totals remain aggregate-owned.
//! Cached Library metadata enriches stable IDs only; retained journal names win.
use super::*;
use crate::library::{self, covers};
use crate::stats::aggregate::{BookLine, Filter};
use pagination::Pages;
use std::collections::HashMap;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Metadata {
    pub books: HashMap<String, library::Book>,
    covers: HashMap<String, covers::CoverImage>,
}
impl Metadata {
    pub fn load(store: &Store) -> Self {
        let mut result = Self::default();
        // Enrichment is optional and bounded; never classify history from it.
        if std::fs::metadata(store.root().join("library.json")).is_ok_and(|m| m.len() <= 8 * 1024 * 1024) {
            for book in store.library().books.into_iter().take(10_000) {
                if result.covers.len() < 128
                    && let library::Cover::Ready(key) = &book.cover
                    && let Ok(image) = covers::load_small(store, key)
                {
                    result.covers.insert(book.id.clone(), image);
                }
                result.books.insert(book.id.clone(), book);
            }
        }
        result
    }
}
pub(super) struct BooksTab {
    pub filter: Filter,
    pub selected: Option<String>,
    pub metadata: std::sync::Arc<Metadata>,
    pub pages: Pages,
    pub detail_pages: Pages,
    pub anchor: Option<usize>,
    pub detail_anchor: Option<usize>,
    filters: [Press; 2],
    filter_rects: [Rect; 2],
    back: Press,
    back_rect: Rect,
    row_press: Press,
    down: Option<String>,
    identity_scroll: i32,
    identity_rect: Rect,
    identity_height: i32,
}
impl BooksTab {
    pub fn new() -> Self {
        Self {
            filter: Filter::All,
            selected: None,
            metadata: Default::default(),
            pages: Pages::new(0x6500),
            detail_pages: Pages::new(0x6501),
            anchor: None,
            detail_anchor: None,
            filters: Default::default(),
            filter_rects: [Rect::default(); 2],
            back: Press::default(),
            back_rect: Rect::default(),
            row_press: Press::default(),
            down: None,
            identity_scroll: 0,
            identity_rect: Rect::default(),
            identity_height: 0,
        }
    }
    pub fn reconcile(&mut self, h: &History) {
        if self.selected.as_ref().is_some_and(|id| h.book(id).is_none()) {
            self.selected = None;
        }
        self.down = None;
        self.row_press = Press::default();
    }
    fn available(&self, id: &str) -> bool {
        self.metadata.books.get(id).is_some_and(|b| b.available)
    }
    pub fn gesture(
        &mut self,
        g: &Gesture,
        screen: Rect,
        h: &History,
        mode: crate::store::PaginationSwipe,
        cx: &mut EventCx,
    ) {
        if self.selected.is_some() {
            // The bounded identity scroll owns gestures starting in its pane.
            if let Gesture::Swipe { dir, from, .. } = g
                && self.identity_rect.contains(*from)
            {
                use crate::ui::gesture::Direction;
                let delta = match dir {
                    Direction::Up => cx.theme.px(44.),
                    Direction::Down => -cx.theme.px(44.),
                    _ => 0,
                };
                self.identity_scroll =
                    (self.identity_scroll + delta).clamp(0, (self.identity_height - self.identity_rect.h).max(0));
                return;
            }
            if self.detail_pages.gesture(g, screen, mode, cx) {
                return;
            }
            if self.back.on_gesture(g, self.back_rect) == Some(PressEvent::Tap) {
                self.selected = None;
            }
            return;
        }
        for (i, filter) in [Filter::All, Filter::Finished].iter().enumerate() {
            if self.filters[i].on_gesture(g, self.filter_rects[i]) == Some(PressEvent::Tap) {
                if self.filter != *filter {
                    self.filter = *filter;
                    self.anchor = Some(0);
                }
                return;
            }
        }
        if self.pages.gesture(g, screen, mode, cx) {
            self.down = None;
            self.row_press = Press::default();
            return;
        }
        let books = h.books(self.filter);
        if let Gesture::Down(p) = g {
            self.down = self
                .pages
                .rows()
                .iter()
                .find(|(_, r)| r.contains(*p))
                .and_then(|(i, _)| books.get(*i))
                .map(|b| b.id.clone());
        }
        if let Some(id) = self.down.clone()
            && let Some((_, r)) = self.pages.rows().iter().find(|(i, _)| books[*i].id == id)
            && self.row_press.on_gesture(g, *r) == Some(PressEvent::Tap)
        {
            self.selected = Some(id);
            self.detail_anchor = Some(0);
            self.identity_scroll = 0;
        }
    }
    pub fn draw(&mut self, cx: &mut DrawCx, area: Rect, screen: Rect, h: &History) {
        if let Some(id) = self.selected.clone() {
            if let Some(book) = h.book(&id) {
                self.draw_detail(cx, area, screen, h, book);
                return;
            }
            self.selected = None;
        }
        let t = cx.theme;
        let wide = screen.w > screen.h;
        let toolbar = Rect { h: t.px(if wide { 44. } else { 48. }), ..area };
        self.filter_rects =
            [Rect { w: t.px(44.), ..toolbar }, Rect::new(area.x + t.px(56.), area.y, t.px(68.), toolbar.h)];
        for (i, label) in ["All", "Finished"].iter().enumerate() {
            let active = matches!((i, self.filter), (0, Filter::All) | (1, Filter::Finished));
            let r = self.filter_rects[i];
            cx.line(label, sans(t, 12., if active { Weight::SemiBold } else { Weight::Regular }), r, HAlign::Left);
            if active {
                let width = cx.text.width(label, sans(t, 12., Weight::SemiBold)).ceil() as i32;
                cx.fill(Rect::new(r.x, r.bottom() - t.px(5.), width, t.px(2.)), INK);
            }
        }
        let books = h.books(self.filter);
        if !books.is_empty() {
            let count = if books.len() == 1 { "1 book".to_owned() } else { format!("{} books", books.len()) };
            cx.line(&count, sans(t, 11., Weight::Regular).gray(INK2), toolbar, HAlign::Right);
        }
        let list = Rect::new(area.x, toolbar.bottom(), area.w, area.bottom() - toolbar.bottom());
        let heights = books.iter().map(|b| self.row_height(cx, b, list.w, wide)).collect();
        self.pages.layout(list, heights, if self.filter == Filter::All { 0 } else { 1 }, t);
        if let Some(first) = self.anchor.take() {
            self.pages.show_first(first);
        }
        if books.is_empty() {
            cx.line(
                match (h.provenance.health == Health::Complete, self.filter == Filter::All) {
                    (false, true) => "No books in the available history.",
                    (false, false) => "No finished books in the available history.",
                    (true, true) => "No books read yet.",
                    (true, false) => "No books finished yet.",
                },
                sans(t, 12., Weight::Regular).gray(INK2),
                Rect { h: t.px(60.), ..list },
                HAlign::Center,
            );
        }
        let rows = self.pages.rows();
        for (k, (i, r)) in rows.iter().enumerate() {
            self.draw_row(cx, *r, books[*i], h.provenance.health != Health::Complete, k + 1 < rows.len());
        }
        self.pages.draw(screen, cx);
    }
    fn series(&self, b: &BookLine) -> Option<String> {
        self.metadata
            .books
            .get(&b.id)
            .filter(|book| book.available && !book.metadata_pending && book.metadata.title.trim() == b.title.trim())
            .and_then(|book| book.metadata.series_label())
    }
    fn row_metadata(&self, b: &BookLine) -> Vec<String> {
        let mut lines = Vec::new();
        if !b.authors.is_empty() {
            lines.push(b.authors.clone());
        }
        if let Some(series) = self.series(b) {
            lines.push(series);
        }
        if self.filter == Filter::Finished {
            lines.push(match b.finished_dates.last() {
                Some(d) => format!("Last finished {}", long_date(*d)),
                None => "Last finished — · date unknown".into(),
            });
        }
        if !self.available(&b.id) {
            lines.push("Removed from library".into());
        }
        lines
    }
    fn row_height(&self, cx: &mut DrawCx, b: &BookLine, width: i32, wide: bool) -> i32 {
        let t = cx.theme;
        let left_w = width - t.px(44.) - t.px(110.);
        let title_h =
            (cx.text.measure(title(b), serif(t, 14., Weight::Medium).leading(19. / 14.), Some(left_w as f32)).1.ceil()
                as i32)
                .min(t.px(38.));
        let metadata = self.row_metadata(b);
        let meta_h = metadata.len() as i32 * t.px(12.);
        (title_h + meta_h + t.px(16.)).max(t.px(if wide { 66. } else { 78. }))
    }
    fn draw_row(&self, cx: &mut DrawCx, r: Rect, b: &BookLine, partial: bool, divider: bool) {
        let t = cx.theme;
        if divider {
            cx.fill(Rect::new(r.x, r.bottom() - t.hairline, r.w, t.hairline), LINE);
        }
        let cover = Rect::new(r.x, r.center().y - t.px(22.), t.px(30.), t.px(44.));
        if let Some(image) = self.metadata.covers.get(&b.id) {
            covers::resize(image, cover.w as u32, cover.h as u32).blit(cx.canvas, cover);
        } else {
            cx.fill(cover, 0xee);
            cx.fill(Rect { w: t.px(3.), ..cover }, LINE);
        }
        let left = Rect::new(r.x + t.px(44.), r.y + t.px(8.), r.w - t.px(44.) - t.px(110.), r.h - t.px(16.));
        let style = serif(t, 14., Weight::Medium).leading(19. / 14.);
        let height = (cx.text.measure(title(b), style, Some(left.w as f32)).1.ceil() as i32).min(t.px(38.));
        crate::screens::books::captions::Field::fit(cx.text, title(b).to_owned(), style, left.w, height).draw(
            cx,
            left,
            HAlign::Left,
        );
        let mut y = left.y + height;
        for meta in self.row_metadata(b) {
            let mh = t.px(12.).min((left.bottom() - y).max(0));
            let style = crate::screens::books::captions::fit_inline(
                cx.text,
                &meta,
                sans(t, 10., Weight::Regular).gray(INK2),
                left.w,
            );
            cx.line(&meta, style, Rect::new(left.x, y, left.w, mh), HAlign::Left);
            y += mh;
        }
        let right = Rect::new(r.right() - t.px(108.), r.center().y - t.px(20.), t.px(108.), t.px(40.));
        let time = if b.totals.secs > 0 {
            duration(b.totals.secs)
        } else if partial {
            "—".into()
        } else {
            "No time recorded".into()
        };
        cx.line(
            &time,
            if b.totals.secs == 0 { sans(t, 11., Weight::Regular) } else { serif(t, 14., Weight::Medium) },
            Rect { h: t.px(22.), ..right },
            HAlign::Right,
        );
        cx.line(
            status(b),
            sans(t, 10., Weight::Regular).gray(INK2),
            Rect { y: right.y + t.px(22.), h: t.px(18.), ..right },
            HAlign::Right,
        );
    }
    fn draw_detail(&mut self, cx: &mut DrawCx, area: Rect, screen: Rect, h: &History, b: &BookLine) {
        let t = cx.theme;
        let wide = screen.w > screen.h;
        let partial = h.provenance.health != Health::Complete;
        self.back_rect = ReferenceViewport::new(screen).rect(6., 0., 44., 44.);
        child_back(cx, self.back_rect, area, "Books");
        cx.line("All-time", sans(t, 10., Weight::Regular).gray(INK2), Rect { h: t.px(44.), ..area }, HAlign::Right);
        let content = Rect::new(area.x, area.y + t.px(44.), area.w, area.h - t.px(44.));
        let identity_w = if wide { t.px(162.) } else { content.w };
        self.identity_rect = Rect::new(content.x, content.y, identity_w, t.px(if wide { 92. } else { 90. }));
        let identity = identity_text(b, &self.metadata);
        let mut title_style = serif(t, if wide { 25. } else { 28. }, Weight::SemiBold).tracking(-0.025).leading(1.12);
        let subtitle_style = serif(t, 14., Weight::Regular).leading(18. / 14.);
        let sub_h = if identity.1.is_empty() {
            0
        } else {
            cx.text.measure(&identity.1, subtitle_style, Some(identity_w as f32)).1.ceil() as i32 + t.px(2.)
        };
        let author = match self.series(b) {
            Some(series) if b.authors.is_empty() => series,
            Some(series) => format!("{}\n{series}", b.authors),
            None => b.authors.clone(),
        };
        let author_h = if author.is_empty() {
            0
        } else {
            cx.text.measure(&author, sans(t, 11., Weight::Regular), Some(identity_w as f32)).1.ceil() as i32 + t.px(5.)
        };
        let mut title_h = 0;
        for size in (18..=if wide { 25 } else { 28 }).rev() {
            title_style = title_style.size(t.px_f32(size as f32));
            title_h = cx.text.measure(&identity.0, title_style, Some(identity_w as f32)).1.ceil() as i32;
            if title_h + sub_h + author_h <= self.identity_rect.h - t.px(4.) {
                break;
            }
        }
        self.identity_height = title_h + sub_h + author_h + t.px(4.);
        self.identity_rect.h = self.identity_rect.h.min(self.identity_height);
        self.identity_scroll = self.identity_scroll.clamp(0, (self.identity_height - self.identity_rect.h).max(0));
        let mut y = self.identity_rect.y + t.px(4.) - self.identity_scroll;
        cx.text.draw_scrolled(cx.canvas, &identity.0, title_style, self.identity_rect, y);
        y += title_h;
        if sub_h > 0 {
            cx.text.draw_scrolled(cx.canvas, &identity.1, subtitle_style, self.identity_rect, y);
            y += sub_h;
        }
        if author_h > 0 {
            cx.text.draw_scrolled(
                cx.canvas,
                &author,
                sans(t, 11., Weight::Regular).gray(INK2),
                self.identity_rect,
                y + t.px(5.),
            );
        }

        let metric_area =
            Rect::new(content.x, self.identity_rect.bottom(), identity_w, t.px(if wide { 94. } else { 50. }));
        if b.totals.secs == 0 && !partial {
            let note = format!(
                "{}\nNo reading time was recorded in Verso. Imported or finished before recording began.",
                match b.finished_dates.last() {
                    Some(d) => format!("Marked finished {}.", long_date(*d)),
                    None => "Marked finished · date unknown.".into(),
                }
            );
            cx.paragraph(
                &note,
                sans(t, 11., Weight::Regular).leading(1.4),
                Rect::new(content.x, metric_area.y, identity_w, content.bottom() - metric_area.y),
                HAlign::Left,
            );
            return;
        }
        let unknown = partial && b.totals.secs == 0;
        let cells = [
            (
                if unknown { "—".into() } else { duration(b.totals.secs) },
                if partial { "Recorded time" } else { "Time read" },
            ),
            (if unknown { "—".into() } else { grouped(b.totals.pages) }, "Pages read"),
            (if unknown { "—".into() } else { b.days_read.to_string() }, "Reading days"),
        ];
        let metric_slots = if wide {
            vec![
                Rect { h: t.px(50.), ..metric_area },
                Rect::new(metric_area.x, metric_area.y + t.px(50.), metric_area.w / 2, t.px(44.)),
                Rect::new(metric_area.x + metric_area.w / 2, metric_area.y + t.px(50.), metric_area.w / 2, t.px(44.)),
            ]
        } else {
            metric_area.columns(3, 0)
        };
        for (i, ((value, label), r)) in cells.iter().zip(metric_slots).enumerate() {
            let value_h = t.px(if wide && i > 0 { 24. } else { 30. });
            cx.paragraph(
                value,
                serif(t, if wide && i > 0 { 18. } else { 22. }, Weight::Medium),
                Rect { h: value_h, ..r },
                if wide { HAlign::Left } else { HAlign::Center },
            );
            cx.line(
                label,
                sans(t, 10., Weight::Regular).gray(INK2),
                Rect { y: r.y + value_h, h: t.px(20.), ..r },
                if wide { HAlign::Left } else { HAlign::Center },
            );
        }
        let mut dates = Rect::new(content.x, metric_area.bottom(), identity_w, t.px(24.));
        let first = b.first_read.map_or("—".into(), long_date);
        let ever_finished = b.finished || !b.finished_dates.is_empty();
        let last =
            if ever_finished { b.finished_dates.last().copied() } else { b.last_read }.map_or("—".into(), long_date);

        let first_text = format!("First read {first}");
        let last_text = format!("{} {last}", if ever_finished { "Last finished" } else { "Last read" });
        dates.h = (cx
            .text
            .measure(&first_text, sans(t, 10., Weight::Regular), Some((dates.w / 2) as f32))
            .1
            .max(cx.text.measure(&last_text, sans(t, 10., Weight::Regular), Some((dates.w / 2) as f32)).1)
            .ceil() as i32)
            .max(t.px(24.));
        let half = dates.w / 2;
        cx.paragraph(
            &format!("First read {first}"),
            sans(t, 10., Weight::Regular).gray(INK2),
            Rect { w: half, ..dates },
            HAlign::Left,
        );
        cx.paragraph(
            &format!("{} {last}", if ever_finished { "Last finished" } else { "Last read" }),
            sans(t, 10., Weight::Regular).gray(INK2),
            Rect { x: dates.x + half, w: dates.w - half, ..dates },
            HAlign::Right,
        );
        let sessions = h.sessions_of(&b.id);
        let history_area = if wide {
            Rect::new(content.x + t.px(182.), content.y, content.w - t.px(182.), content.h)
        } else {
            Rect::new(content.x, dates.bottom(), content.w, content.bottom() - dates.bottom())
        };
        let heading = Rect { h: t.px(if wide { 31. } else { 24. }), ..history_area };
        cx.line("Reading history", serif(t, 15., Weight::Medium), heading, HAlign::Left);
        cx.line(
            &counted(sessions.len(), "session", "sessions"),
            sans(t, 11., Weight::Regular).gray(INK2),
            heading,
            HAlign::Right,
        );
        let list =
            Rect::new(history_area.x, heading.bottom(), history_area.w, history_area.bottom() - heading.bottom());
        // Landscape footer spans the full workspace; session rows keep the right pane.
        let height = t.px(48.);
        let heights = vec![height; sessions.len()];
        self.detail_pages.layout(list, heights, 0, t);
        if let Some(first) = self.detail_anchor.take() {
            self.detail_pages.show_first(first);
        }
        for (i, r) in self.detail_pages.rows() {
            let e = sessions[i];
            let (a, z) = e.times();
            if i != self.detail_pages.first() {
                cx.fill(Rect { h: t.hairline, ..r }, LINE);
            }
            cx.line(&long_date(e.day), serif(t, 13., Weight::Regular), Rect { h: t.px(24.), ..r }, HAlign::Left);
            cx.line(&duration(e.session.secs), sans(t, 11., Weight::Medium), Rect { h: t.px(24.), ..r }, HAlign::Right);
            let meta = Rect { y: r.y + t.px(24.), h: t.px(20.), ..r };
            cx.line(
                &format!("{} – {}", a.h24(), z.h24()),
                sans(t, 10., Weight::Regular).gray(INK2),
                meta,
                HAlign::Left,
            );
            cx.line(&pages(e.session.pages), sans(t, 10., Weight::Regular).gray(INK2), meta, HAlign::Right);
        }
        if wide {
            self.detail_pages.footer_width(area);
        }

        self.detail_pages.draw_history(screen, cx, sessions.len());
    }
    #[cfg(feature = "desktop")]
    pub fn capture(&self, h: &History) -> serde_json::Value {
        serde_json::json!({"filter":format!("{:?}",self.filter),"selected":self.selected,"filter_rects":self.filter_rects.iter().map(|r|rect_json(*r)).collect::<Vec<_>>(),"list":self.pages.capture(),"detail":self.detail_pages.capture(),"back":rect_json(self.back_rect),"books":h.books(self.filter).iter().map(|b|serde_json::json!({"id":b.id,"title":b.title,"secs":b.totals.secs,"pages":b.totals.pages,"days":b.days_read,"sessions":b.sessions,"finished":b.finished,"dates":b.finished_dates.iter().map(|d|d.to_string()).collect::<Vec<_>>(),"available":self.available(&b.id)})).collect::<Vec<_>>()})
    }
}
fn title(b: &BookLine) -> &str {
    if b.title.trim().is_empty() { "Untitled" } else { &b.title }
}
fn status(b: &BookLine) -> &'static str {
    match (b.finished, b.finished_dates.is_empty()) {
        (true, _) => "Finished",
        (false, true) => "Reading",
        (false, false) => "Reading again",
    }
}
fn identity_text(b: &BookLine, metadata: &Metadata) -> (String, String) {
    let mut m = metadata.books.get(&b.id).map(|b| b.metadata.clone()).unwrap_or_default();
    m.title = title(b).into();
    m.authors = b.authors.clone();
    let title = m.current_title();
    (title.title.to_string(), title.subtitle.unwrap_or_default().to_string())
}

#[cfg(test)]
mod refinement_tests {
    use super::*;
    #[test]
    fn long_row_metadata_is_bounded_without_changing_authoritative_identity() {
        for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
            let t = stats_theme(&Theme::for_dpi(300), screen);
            let b = BookLine {
                id: "retained".into(),
                title: "Long retained title ".repeat(200),
                authors: "Long creator ".repeat(200),
                totals: Default::default(),
                sessions: 0,
                days_read: 0,
                first_read: None,
                last_read: None,
                finished_dates: vec![Day::parse("2026-12-01").unwrap()],
                finished: true,
            };
            let before = b.clone();
            let mut tab = BooksTab::new();
            tab.filter = Filter::Finished;
            let mut canvas = crate::gfx::Canvas::new(screen.w as u32, screen.h as u32);
            let mut text = crate::gfx::TextRenderer::new();
            let mut icons = crate::gfx::IconRenderer::default();
            let mut hints = Vec::new();
            let mut cx = DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints);
            let height = tab.row_height(&mut cx, &b, t.px(330.), screen.w > screen.h);
            assert!(height <= t.px(92.));
            tab.draw_row(&mut cx, Rect::new(0, 0, t.px(330.), height), &b, false, false);
            assert_eq!(b, before);
            assert!(!identity_text(&b, &tab.metadata).0.is_empty());
        }
    }
}
