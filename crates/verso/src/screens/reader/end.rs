//! Frozen Finished V2 (23A/23D), over the retained final page. This view only
//! emits typed actions; Reader owns queries, undo and durable exits. Landscape
//! flex belongs before the shortcut/footer group, never between content blocks.
use crate::geom::Rect;
use crate::gfx::{Family, HAlign, Icon, TextRenderer, TextStyle, Weight};
use crate::library::{Book, collections::LibraryDestination, covers::CoverImage, finished, worker::FinishedReply};
use crate::screens::books::captions::{self, Caption};
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{INK, PAPER, RULE, SECONDARY, Theme, TypeRole};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind, Sheet};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum EndEvent {
    Close,
    Undo,
    Next(usize),
    Home,
    Library(LibraryDestination),
}
pub(super) struct EndSheet {
    theme: Theme,
    screen: Rect,
    sheet: Sheet,
    current: Book,
    read: Option<String>,
    books: Vec<Book>,
    covers: Vec<Option<CoverImage>>,
    cover: Option<CoverImage>,
    numbered: bool,
    loading: bool,
    incomplete: bool,
    all_finished: bool,
    undo: Button,
    home: Button,
    cards: Vec<Button>,
    shortcuts: Vec<(LibraryDestination, Button)>,
    summary: Rect,
    read_next: Rect,
    message: Rect,
    footer: Rect,
}
pub(super) fn read_line(stats: &crate::stats::BookStats) -> Option<String> {
    (stats.read_secs >= 60)
        .then(|| format!("Reading time · {}", crate::reader::speed::format_duration(stats.read_secs as f32)))
}
impl EndSheet {
    pub fn new(
        base: &Theme,
        screen: Rect,
        current: &Book,
        read: Option<String>,
        reply: Option<&FinishedReply>,
        cover: Option<&CoverImage>,
        loading: bool,
    ) -> Self {
        let t = base.with_reference(ReferenceViewport::new(screen));
        let books = reply.map_or_else(Vec::new, |r| r.selection.books.clone());
        let series = crate::library::groups::explicit_series_key(current);
        let numbered =
            series.is_some() && books.iter().any(|b| crate::library::groups::explicit_series_key(b) == series);
        let mut shortcuts = Vec::new();
        if !books.is_empty() {
            if let Some(key) = reply.and_then(|r| r.selection.series.clone()) {
                shortcuts.push((LibraryDestination::Series(key), Button::control("Series", ButtonKind::Text)));
            }
            if let Some(key) = reply.and_then(|r| r.selection.author.clone()) {
                shortcuts.push((LibraryDestination::Author(key), Button::control("Author", ButtonKind::Text)));
            }
            shortcuts.push((LibraryDestination::Root, Button::control("Library", ButtonKind::Text)));
        }
        let mut s = Self {
            sheet: Sheet::docked(t.px(200.), screen, ReferenceViewport::new(screen), true).expect("Finished shell"),
            screen,
            current: current.clone(),
            read,
            cover: cover.cloned(),
            cards: books.iter().map(|_| Button::control("", ButtonKind::Text)).collect(),
            books,
            covers: reply.map_or_else(Vec::new, |r| r.covers.clone()),
            numbered,
            loading,
            incomplete: reply.is_some_and(|r| r.selection.incomplete),
            all_finished: reply.is_some_and(|r| r.selection.all_finished),
            undo: Button::control("", ButtonKind::Text),
            home: Button::control("Home", ButtonKind::Primary),
            shortcuts,
            summary: Rect::default(),
            read_next: Rect::default(),
            message: Rect::default(),
            footer: Rect::default(),
            theme: t,
        };
        s.place(None);
        s
    }
    fn title_style(&self, completed: bool) -> TextStyle {
        self.theme
            .text(TypeRole::Heading)
            .family(if completed { Family::Serif } else { Family::SerifMedium })
            .size(self.theme.px_f32(if completed { 16. } else { 13. }))
            .leading(if completed { 1.2 } else { 16. / 13. })
            .weight(if completed { Weight::SemiBold } else { Weight::Medium })
    }
    fn place(&mut self, mut text: Option<&mut TextRenderer>) {
        let t = &self.theme;
        let wide = self.screen.w > self.screen.h;
        let width = if wide { t.px(288.) } else { self.screen.w };
        let content = width - t.px(32.);
        let title_w = content - t.px(52.);
        let height = text.as_deref_mut().map_or(t.px(20.), |text| {
            text.measure(&self.current.metadata.title, self.title_style(true), Some(title_w as f32)).1.ceil() as i32
        });
        let metadata = Caption::new(&self.current, "").count() * t.px(15.);
        // A landscape pair shares the remaining height with the summary.
        let stacked = wide && self.books.len() == 2;
        let summary_h = (height + metadata).clamp(t.px(60.), t.px(if stacked { 66. } else { 112. }));
        let card_h = if wide {
            t.px(if stacked { 54. } else { 74. })
        } else {
            // Narrow portrait cards can wrap both credits. Keep short books compact.
            let width = if self.books.len() == 1 { content } else { (content - t.px(12.)) / 2 } - t.px(44.);
            let mut height = t.px(54.);
            if let Some(text) = text.as_deref_mut() {
                for book in &self.books {
                    let title =
                        text.measure(&captions::title(book), self.title_style(false), Some(width as f32)).1.ceil()
                            as i32;
                    let credits = Caption::new(book, "").credits(
                        text,
                        t.caption.size(t.px_f32(11.)).leading(1.24),
                        width,
                        t.px(56.),
                    );
                    height = height.max(title.min(t.px(32.)) + credits.height());
                }
            }
            height
        };
        let cards_h =
            if self.books.is_empty() { 0 } else { t.px(22.) + if stacked { card_h * 2 + t.px(8.) } else { card_h } };
        let message_h = if self.books.is_empty() {
            let message = if self.all_finished {
                "You've finished every book in your library!"
            } else if self.loading {
                "Checking your library…"
            } else {
                "No books to recommend right now."
            };
            text.map_or(t.px(if self.all_finished { 34. } else { 17. }), |text| {
                text.measure(message, t.caption.size(t.px_f32(12.)).gray(SECONDARY), Some(content as f32)).1.ceil()
                    as i32
            }) + t.px(8.)
        } else {
            0
        };
        let shortcut_h = if self.shortcuts.is_empty() { 0 } else { t.px(44.) };
        let desired = t.px(42.)
            + summary_h
            + t.px(8.)
            + cards_h
            + if cards_h > 0 { t.px(8.) } else { 0 }
            + message_h
            + shortcut_h
            + t.px(52.);
        let sheet = Sheet::docked(desired.min(self.screen.h), self.screen, ReferenceViewport::new(self.screen), true)
            .expect("bounded Finished shell");
        if sheet.rect() != self.sheet.rect() {
            self.sheet = sheet;
        }
        let p = self.sheet.rect();
        self.summary = Rect::new(p.x + t.px(16.), p.y + t.px(42.), content, summary_h);
        self.read_next = Rect::new(self.summary.x, self.summary.bottom() + t.px(8.), content, t.px(16.));
        let count = self.cards.len();
        for (i, b) in self.cards.iter_mut().enumerate() {
            let w = if wide || count == 1 { content } else { (content - t.px(12.)) / 2 };
            let r = Rect::new(
                self.summary.x + if wide { 0 } else { i as i32 * (w + t.px(12.)) },
                self.read_next.bottom() + t.px(6.) + if wide { i as i32 * (card_h + t.px(8.)) } else { 0 },
                w,
                card_h,
            );
            b.place(r, t);
        }
        self.message = Rect::new(self.summary.x, self.summary.bottom() + t.px(8.) + cards_h, content, message_h);
        self.footer = Rect::new(p.x, p.bottom() - t.px(52.), p.w, t.px(52.));
        let hw = t.px(if wide { 64. } else { 88. });
        self.home.place(Rect::new(p.right() - t.px(16.) - hw, self.footer.y + t.px(6.), hw, t.px(40.)), t);
        let home_visual = self.home.rect();
        self.home.place_with_hit(home_visual, home_visual.at_least(home_visual.w, t.px(44.)));
        self.undo.place(Rect::new(p.x + t.px(8.), self.footer.y + t.px(4.), t.px(132.), t.px(44.)), t);
        let count = self.shortcuts.len();
        for (i, (_, b)) in self.shortcuts.iter_mut().enumerate() {
            let gap = t.px(8.);
            let w = (content - gap * (count as i32 - 1)) / count as i32;
            b.place(Rect::new(self.summary.x + i as i32 * (w + gap), self.footer.y - t.px(44.), w, t.px(44.)), t);
        }
    }
    fn number(&self, book: &Book) -> Option<u64> {
        (self.numbered
            && crate::library::groups::explicit_series_key(book)
                == crate::library::groups::explicit_series_key(&self.current))
        .then(|| finished::index(book))
        .flatten()
    }
    fn draw_identity(&self, cx: &mut DrawCx, book: &Book, area: Rect, completed: bool) {
        let meta = self
            .theme
            .text(TypeRole::Body)
            .size(self.theme.px_f32(if completed { 12. } else { 11. }))
            .leading(1.21)
            .gray(SECONDARY);
        let heading = self.title_style(completed);
        Caption::for_line(book, cx.text, heading, area.w).draw(
            cx,
            area,
            &captions::title(book),
            heading,
            meta,
            (completed || self.screen.w > self.screen.h || self.books.len() == 1).then_some(HAlign::Left),
        );
    }
    fn draw_cover(&self, cx: &mut DrawCx, book: &Book, image: Option<&CoverImage>, r: Rect) {
        if let Some(image) = image {
            // Scaling only bounded cached artwork; no disk/engine reads here.
            let image = crate::library::covers::tile(image, r.w as u32, r.h as u32);
            image.blit(cx.canvas, r);
        } else {
            cx.fill(r, PAPER);
            cx.text.draw_lines(
                cx.canvas,
                &book.metadata.title,
                self.theme.caption.family(Family::Serif).size(self.theme.px_f32(6.)),
                r.inset_xy(self.theme.px(3.), self.theme.px(5.)),
                HAlign::Center,
                4,
            );
        }
        cx.canvas.stroke_rounded_rect(r, 0., self.theme.hairline as f32, INK);
    }
    #[cfg(test)]
    pub fn read(&self) -> Option<&str> {
        self.read.as_deref()
    }
    #[cfg(test)]
    pub fn rect(&self) -> Rect {
        self.sheet.rect()
    }
    #[cfg(test)]
    pub fn buttons(&self) -> (Rect, Rect, Option<Rect>) {
        (self.undo.rect(), self.home.rect(), self.cards.first().map(Button::rect))
    }
    pub fn visual_state(&self) -> Vec<bool> {
        [self.sheet.is_pressed(), self.undo.is_pressed(), self.home.is_pressed()]
            .into_iter()
            .chain(self.cards.iter().map(Button::is_pressed))
            .chain(self.shortcuts.iter().map(|(_, b)| b.is_pressed()))
            .collect()
    }
    pub fn on_gesture(&mut self, g: &Gesture) -> Option<EndEvent> {
        use crate::ui::widgets::sheet::PanelGesture;
        match self.sheet.route(g) {
            PanelGesture::Dismiss => return Some(EndEvent::Close),
            PanelGesture::Consumed => return None,
            PanelGesture::Content => {}
        }
        if self.undo.on_gesture(g) {
            return Some(EndEvent::Undo);
        }
        if self.home.on_gesture(g) {
            return Some(EndEvent::Home);
        }
        for (i, b) in self.cards.iter_mut().enumerate() {
            if b.on_gesture(g) {
                return Some(EndEvent::Next(i));
            }
        }
        for (d, b) in &mut self.shortcuts {
            if b.on_gesture(g) {
                return Some(EndEvent::Library(d.clone()));
            }
        }
        None
    }
    pub fn draw(&mut self, cx: &mut DrawCx) {
        self.place(Some(cx.text));
        let t = &self.theme;
        let mut hints = vec![];
        let mut c = DrawCx::new(cx.canvas, cx.text, cx.icons, t, &mut hints);
        let p = self.sheet.rect();
        self.sheet.draw(&mut c);
        c.icon(Icon::Finished, Rect::new(p.x + t.px(16.), p.y + t.px(10.), t.px(18.), t.px(20.)), t.px(18.), INK);
        c.line(
            "Finished",
            t.text(TypeRole::Heading).family(Family::Serif).size(t.px_f32(20.)),
            Rect::new(p.x + t.px(42.), p.y + t.px(10.), t.px(110.), t.px(20.)),
            HAlign::Left,
        );
        if let Some(read) = &self.read {
            c.line(
                read.strip_prefix("Reading time · ").unwrap_or(read),
                t.caption.size(t.px_f32(12.)).gray(SECONDARY),
                Rect::new(p.x + t.px(158.), p.y + t.px(10.), p.w - t.px(174.), t.px(20.)),
                HAlign::Right,
            );
        }
        self.draw_cover(
            &mut c,
            &self.current,
            self.cover.as_ref(),
            Rect { w: t.px(40.), h: t.px(60.), ..self.summary },
        );
        let r = Rect::new(self.summary.x + t.px(52.), self.summary.y, self.summary.w - t.px(52.), self.summary.h);
        self.draw_identity(&mut c, &self.current, r, true);
        if !self.books.is_empty() {
            c.line(
                if self.incomplete { "Read next · Partial results" } else { "Read next" },
                t.text(TypeRole::Label).size(t.px_f32(13.)).weight(Weight::SemiBold),
                self.read_next,
                HAlign::Left,
            );
            for (i, book) in self.books.iter().enumerate() {
                let card = &self.cards[i];
                let r = card.rect();
                if card.is_pressed() {
                    c.fill(r, crate::ui::theme::ROW);
                }
                let cover = Rect {
                    w: t.px(36.),
                    h: t.px(54.),
                    y: if self.screen.w <= self.screen.h && self.books.len() == 2 {
                        r.y
                    } else {
                        r.center().y - t.px(27.)
                    },
                    ..r
                };
                self.draw_cover(&mut c, book, self.covers.get(i).and_then(Option::as_ref), cover);
                let area = Rect { x: r.x + t.px(44.), w: r.w - t.px(44.), ..r };
                self.draw_identity(&mut c, book, area, false);
            }
        }
        if self.message.h > 0 {
            let message = if self.loading {
                "Checking your library…"
            } else if self.books.is_empty() {
                if self.all_finished {
                    "You've finished every book in your library!"
                } else {
                    "No books to recommend right now."
                }
            } else {
                "Some library books couldn't be checked."
            };
            c.paragraph(message, t.caption.size(t.px_f32(12.)).gray(SECONDARY), self.message, HAlign::Left);
        }
        if let Some((_, b)) = self.shortcuts.first() {
            c.hline(b.rect().y, p.x, p.right(), t.hairline, RULE);
        }
        for (destination, b) in &self.shortcuts {
            let label = match destination {
                LibraryDestination::Root => "Library",
                LibraryDestination::Series(_) => "Series",
                LibraryDestination::Author(_) => "Author",
            };
            let r = b.rect();
            if b.is_pressed() {
                c.fill(r, crate::ui::theme::ROW);
            }
            c.line(label, t.text(TypeRole::Label).size(t.px_f32(13.)), Rect { w: r.w - t.px(14.), ..r }, HAlign::Left);
            c.icon(Icon::ChevronRight, Rect { x: r.right() - t.px(12.), w: t.px(12.), ..r }, t.px(12.), INK);
        }
        c.hline(self.footer.y, p.x, p.right(), t.hairline, RULE);
        self.undo.draw(&mut c);
        c.line(
            "Mark unfinished",
            t.text(TypeRole::Label).size(t.px_f32(13.)).gray(if self.undo.is_pressed() { PAPER } else { INK }),
            self.undo.rect().inset_xy(t.px(8.), 0),
            HAlign::Left,
        );
        self.home.draw(&mut c);
        self.sheet.draw_border(&mut c);
        for h in hints {
            cx.hint(h.rect, h.mode);
        }
    }
    pub fn capture(&self) -> serde_json::Value {
        let rect = |r: Rect| [r.x, r.y, r.w, r.h];
        serde_json::json!({"panel":rect(self.sheet.rect()),"title":self.current.metadata.title,
            "recommendations":self.books.iter().zip(&self.cards).map(|(b,c)|serde_json::json!({"id":b.id,"title":b.metadata.title,"rect":rect(c.rect()),"number":self.number(b)})).collect::<Vec<_>>(),
            "shortcuts":self.shortcuts.iter().map(|(d,b)|serde_json::json!({"destination":format!("{d:?}"),"rect":rect(b.rect())})).collect::<Vec<_>>(),
            "numbered":self.numbered,"current_number":self.number(&self.current),"loading":self.loading,"incomplete":self.incomplete,"all_finished":self.all_finished,
            "footer":rect(self.footer),"undo":rect(self.undo.rect()),"home":rect(self.home.rect())})
    }
}
#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect) -> Vec<crate::ui::fit::Parts> {
    let book = crate::library::finished::sample_book("finished");
    let s = EndSheet::new(t, screen, &book, None, None, None, false);
    vec![crate::ui::fit::Parts::new("EndSheet", s.rect(), [s.undo.rect(), s.home.rect()]).reference(8., 16., 40.)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{
        finished::{Selection, sample_book},
        worker::fixture_reply,
    };
    #[test]
    fn adaptive_cards_shortcuts_numbering_and_footer_use_frozen_geometry() {
        let mut current = sample_book("current");
        current.metadata.series = "Saga".into();
        current.metadata.series_index = "1".into();
        current.metadata.authors = "An exceptionally long authoritative creator credit with several more names".into();
        let mut next = sample_book("next");
        next.metadata.series = "Saga".into();
        next.metadata.series_index = "2".into();
        next.metadata.title = "A long recommendation title requiring two lines with an ellipsis at the end".into();
        next.metadata.authors = current.metadata.authors.clone();
        for wide in [false, true] {
            let screen = if wide { Rect::new(0, 0, 480, 360) } else { Rect::new(0, 0, 360, 480) };
            let mut footer = None;
            for count in 0..=2 {
                let mut unrelated = sample_book("other");
                unrelated.metadata.series = "Unrelated".into();
                unrelated.metadata.series_index = "9".into();
                let selection = Selection {
                    books: [next.clone(), unrelated].into_iter().take(count).collect(),
                    series: Some("saga".into()),
                    author: Some("author".into()),
                    ..Default::default()
                };
                let reply = fixture_reply(selection);
                let mut s = EndSheet::new(&Theme::for_dpi(167), screen, &current, None, Some(&reply), None, false);
                let mut canvas = crate::gfx::Canvas::new(screen.w as u32, screen.h as u32);
                let mut text = TextRenderer::new();
                let mut icons = crate::gfx::IconRenderer::default();
                s.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &s.theme.clone(), &mut vec![]));
                assert!(s.cards.iter().all(|card|card.rect().bottom()<=s.shortcuts.first().map_or(s.footer.y,|(_,b)|b.rect().y)));
                assert_eq!(s.cards.len(), count);
                assert_eq!(s.shortcuts.len(), if count == 0 { 0 } else { 3 });
                assert_eq!(s.number(&current), if count == 0 { None } else { Some(1) });
                if count == 2 {
                    assert_eq!(s.number(&s.books[1]), None);
                }
                if count == 1 {
                    assert_eq!(s.cards[0].rect().w, s.sheet.rect().w - s.theme.px(32.));
                }
                if count == 2 {
                    assert_eq!(s.cards[0].rect().y == s.cards[1].rect().y, !wide);
                }
                if wide {
                    assert_eq!(*footer.get_or_insert(s.footer), s.footer);
                    assert!(s.summary.y < s.footer.y);
                }
                // A Down/redraw/Tap retains the sheet's routing and press owner.
                let p = s.home.rect().center();
                s.on_gesture(&Gesture::Down(p));
                s.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &s.theme.clone(), &mut vec![]));
                assert_eq!(s.on_gesture(&Gesture::Tap(p)), Some(EndEvent::Home));
            }
        }
    }
}
