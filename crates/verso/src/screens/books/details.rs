//! Read-only 60C full metadata, whole-row overflow pages and complete paths.
//! Uses the Books thumbnail owner; generic diagnostic text sheets stay legacy.
use super::*;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{DIVIDER, RULE, SECONDARY, TypeRole};
use crate::ui::widgets::pager::{
    collection::{Bounds, Collection},
    gesture::{Outcome, PaginationGesture},
    universal::{Intent, Placement, UniversalPagination, Variant},
};

pub(super) struct BookDetails {
    pub book: Book,
    state: BookState,
    rows: Vec<Vec<(String, String, i32)>>,
    identity: Option<identity::Identity>,
    cover: Rect,
    identity_rect: Rect,
    table: Rect,
    pub collection: Collection,
    pagination: UniversalPagination,
    gesture: PaginationGesture,
    theme: Theme,
    screen: Rect,
    pub swipe: crate::store::PaginationSwipe,
}
impl BookDetails {
    pub fn new(book: &Book, state: &BookState, screen: Rect, base: &Theme) -> Self {
        Self {
            book: book.clone(),
            state: state.clone(),
            rows: Vec::new(),
            identity: None,
            cover: Rect::default(),
            identity_rect: Rect::default(),
            table: Rect::default(),
            collection: Collection::new(0x44455441, 1, Bounds::Known(1), 1),
            pagination: UniversalPagination::new(Variant::PassiveNumeric),
            gesture: PaginationGesture::default(),
            theme: base.with_reference(ReferenceViewport::new(screen)),
            screen,
            swipe: crate::store::PaginationSwipe::Both,
        }
    }
    fn metadata_rows(&self) -> Vec<(String, String)> {
        let s = &self.state;
        let mut rows = vec![(
            "Reading state".into(),
            if s.did_not_finish {
                "Did not finish"
            } else if s.rereading {
                "Rereading"
            } else if s.finished {
                "Finished"
            } else if s.last_opened > 0 || !s.position.0.is_empty() {
                "Reading"
            } else {
                "Unread"
            }
            .into(),
        )];
        if !s.position.0.is_empty() || s.finished {
            rows.push(("Progress".into(), format!("{}%", s.progress.min(10000) / 100)));
        }
        if let Some(series) = self.book.metadata.series_label() {
            rows.push(("Series".into(), series));
        }
        if !self.book.metadata.language.is_empty() || s.language.is_some() {
            rows.push((
                "Language".into(),
                library::language::describe(&self.book.metadata.language, s.language.as_ref()),
            ));
        }
        if let Some(format) = library::format::BookFormat::from_path(&self.book.path) {
            rows.push(("Format".into(), format.extension().to_uppercase()));
        }
        rows.push(("File path".into(), self.book.path.display().to_string()));
        if let Some(stats) = super::text::reading_stats(s) {
            for line in stats.lines().skip(1) {
                if let Some((label, value)) = line.split_once(": ") {
                    rows.push((label.into(), value.into()));
                }
            }
        }
        if let Some(error) = &self.book.error {
            rows.push(("Metadata error".into(), error.clone()));
        }
        rows
    }
    fn prepare(&mut self, sheet: &mut Sheet, text: &mut crate::gfx::TextRenderer) {
        if self.identity.is_some() {
            return;
        }
        let v = ReferenceViewport::new(self.screen);
        let t = &self.theme;
        let landscape = self.screen.w > self.screen.h;
        *sheet = Sheet::fullscreen("Book details", false, self.screen, t, text)
            .expect("Book details header fits canonical viewport");
        self.cover = if landscape { v.rect(16., 61., 82., 123.) } else { v.rect(16., 61., 100., 150.) };
        let (x, width, room) = if landscape { (16., 172., 132.) } else { (131., 212., 150.) };
        let identity = identity::Identity::measure(
            text,
            &self.book,
            t,
            t.px(width),
            t.px(room),
            identity::Context::Details { landscape },
        );
        let y = if landscape {
            self.cover.bottom() + t.px(8.)
        } else {
            self.cover.center().y - (identity.height + t.px(5.)) / 2
        };
        self.identity_rect = Rect::new(v.rect(x, 0., 0., 0.).x, y, t.px(width), identity.height);
        self.table = if landscape {
            v.rect(206., 61., 257., 282.)
        } else {
            let top = self.cover.bottom().max(y + identity.height) + t.px(16.);
            Rect::new(v.rect(16., 0., 0., 0.).x, top, t.px(328.), (v.rect(0., 463., 0., 0.).y - top).max(t.px(44.)))
        };
        // Reserve the footer before making overflow pages, leaving the identity stable.
        let style = t.text(TypeRole::Body).size(t.px_f32(12.)).leading(1.5);
        let value_w = self.table.w - t.px(94.);
        let measure = |text: &mut crate::gfx::TextRenderer, value: &str| {
            text.measure(value, style, Some(value_w as f32)).1.ceil() as i32 + t.px(18.)
        };
        let mut rows = self.metadata_rows();
        rows.extend(identity.overflow());
        let all_h: i32 = rows.iter().map(|(_, val)| measure(text, val)).sum();
        let room = if all_h <= self.table.h { self.table.h } else { self.table.h - t.px(44.) };
        self.rows = vec![Vec::new()];
        let mut used = 0;
        for (label, value) in rows {
            let chunks =
                super::sheets::detail_pages(text, &value, style, Rect::new(0, 0, value_w, (room - t.px(18.)).max(1)));
            for chunk in chunks {
                let h = measure(text, &chunk);
                if used > 0 && used + h > room {
                    self.rows.push(Vec::new());
                    used = 0;
                }
                self.rows.last_mut().unwrap().push((label.clone(), chunk, h));
                used += h;
            }
        }
        self.collection.reconfigure(0x44455441, 1, 1, Bounds::Known(self.rows.len()));
        let footer = Rect::new(self.table.x, self.table.bottom() - t.px(44.), self.table.w, t.px(44.));
        self.pagination.place(
            Placement { owner: footer, parent: self.screen, screen: self.screen, centered: false },
            &self.collection,
            t,
            text,
        );
        self.identity = Some(identity);
    }
}
impl Details {
    #[cfg(feature = "desktop")]
    pub(super) fn capture_book(&self) -> serde_json::Value {
        match &self.book {
            Some(book) => {
                serde_json::json!({"id": book.book.id, "title": book.book.metadata.title, "subtitle": book.book.metadata.subtitle, "author": book.book.metadata.authors, "path": book.book.path, "page": book.collection.displayed, "pages": book.rows.len(), "rows": book.rows, "cover": [book.cover.x, book.cover.y, book.cover.w, book.cover.h]})
            }
            None => serde_json::Value::Null,
        }
    }
    pub(super) fn draw_book(&mut self, cx: &mut DrawCx, store: &Store, thumbnails: &mut Thumbnails) {
        let Some(book) = &mut self.book else {
            self.draw(cx);
            return;
        };
        book.prepare(&mut self.sheet, cx.text);
        let t = &book.theme;
        let mut hints = Vec::new();
        let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, t, &mut hints);
        self.sheet.draw(&mut local);
        super::cover_draw::draw_cover_fit(&mut local, &book.book, book.cover, Fit::Cover, store, thumbnails);
        book.identity.as_ref().unwrap().draw(&mut local, book.identity_rect, HAlign::Left);
        let style = t.text(TypeRole::Body).size(t.px_f32(12.)).leading(1.5);
        let mut y = book.table.y;
        if let Some(rows) = book.rows.get(book.collection.displayed - 1) {
            for (i, (label, value, h)) in rows.iter().enumerate() {
                local.hline(y, book.table.x, book.table.right(), t.hairline, if i == 0 { DIVIDER } else { RULE });
                local.line(
                    label,
                    style.gray(SECONDARY),
                    Rect::new(book.table.x, y + t.px(9.), t.px(86.), t.px(18.)),
                    HAlign::Left,
                );
                local.paragraph(
                    value,
                    style,
                    Rect::new(book.table.x + t.px(94.), y + t.px(9.), book.table.w - t.px(94.), h - t.px(18.)),
                    HAlign::Left,
                );
                y += h;
            }
        }
        local.hline(y, book.table.x, book.table.right(), t.hairline, DIVIDER);
        book.pagination.draw(&mut local, &book.collection);
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
        self.pager.set(book.collection.displayed - 1, book.rows.len());
    }
    pub(super) fn book_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> bool {
        let book = self.book.as_mut().unwrap();
        if self.sheet.on_gesture(g) {
            return true;
        }
        let action = if let Some(intent) = book.pagination.on_gesture(g, &book.collection, book.screen, &book.theme) {
            book.gesture.cancel();
            match intent {
                Intent::Navigate(action) => Some(action),
                _ => None,
            }
        } else {
            match book.gesture.on_gesture(g, book.collection.gesture_owner(book.table), book.swipe) {
                Outcome::Navigate(step) => Some(step.into()),
                _ => None,
            }
        };
        if let Some(action) = action
            && let Some(ticket) = book.collection.navigate(action)
        {
            book.collection.accept(ticket);
        }
        self.pager.set(book.collection.displayed - 1, book.rows.len());
        cx.redraw();
        false
    }
}
