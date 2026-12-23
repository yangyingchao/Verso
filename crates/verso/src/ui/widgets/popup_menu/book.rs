//! Adaptive book and folder action sheets. Whole rows and shared pagination own their input.
use super::*;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{DIVIDER, ROW, RULE, TypeRole};
use crate::ui::widgets::pager::{
    collection::{Bounds, Collection},
    gesture::{Outcome, PaginationGesture},
    universal::{Intent, Placement, UniversalPagination, Variant},
};

pub(super) struct BookLayout {
    title: String,
    folder: bool,
    theme: Theme,
    collection: Collection,
    pagination: UniversalPagination,
    gesture: PaginationGesture,
    header: Rect,
    body: Rect,
    footer: Rect,
    screen: Rect,
    top: i32,
    landscape: bool,
    swipe: crate::store::PaginationSwipe,
}
impl PopupMenu {
    pub fn book(
        items: Vec<(Option<Icon>, String)>,
        title: String,
        screen: Rect,
        top: i32,
        base: &Theme,
        swipe: crate::store::PaginationSwipe,
    ) -> Self {
        let v = ReferenceViewport::new(screen);
        let t = base.with_reference(v);
        let mut menu = Self::open(items, screen.center(), screen, &t);
        let landscape = screen.w > screen.h;
        let available = if landscape { screen.h - t.px(2.) } else { screen.bottom() - top - t.px(1.) };
        let fixed = t.px(14. + 22. + 8.);
        let rows = if fixed + menu.items.len() as i32 * t.px(44.) <= available {
            menu.items.len().max(1)
        } else {
            ((available - fixed - t.px(44.)) / t.px(44.)).max(1) as usize
        };
        menu.row_h = t.px(44.);
        menu.rows = rows;
        let collection = Collection::new(0x424f4f4b, rows, Bounds::Known(menu.items.len().div_ceil(rows)), 1);
        menu.adaptive = Some(BookLayout {
            title,
            folder: false,
            theme: t,
            collection,
            pagination: UniversalPagination::new(Variant::Standard),
            gesture: PaginationGesture::default(),
            header: Rect::default(),
            body: Rect::default(),
            footer: Rect::default(),
            screen,
            top,
            landscape,
            swipe,
        });
        let mut text = crate::gfx::TextRenderer::new();
        menu.place_book(&mut text);
        menu
    }
    /// 60B reuses the same measured capacity and pagination owner as 60A.
    pub fn folder(
        items: Vec<(Option<Icon>, String)>,
        title: String,
        screen: Rect,
        top: i32,
        base: &Theme,
        swipe: crate::store::PaginationSwipe,
    ) -> Self {
        let mut menu = Self::book(items, title, screen, top, base, swipe);
        menu.adaptive.as_mut().unwrap().folder = true;
        menu.place_book(&mut crate::gfx::TextRenderer::new());
        menu
    }
    fn place_book(&mut self, text: &mut crate::gfx::TextRenderer) {
        let Some(a) = &mut self.adaptive else {
            return;
        };
        let t = &a.theme;
        let title_style = context_title(t, a.folder);
        let title_h = if a.folder { 24. } else { 22. };
        let available = if a.landscape { a.screen.h - t.px(2.) } else { a.screen.bottom() - a.top - t.px(1.) };
        let fixed = t.px(14. + title_h + 8.);
        let rows = if fixed + self.items.len() as i32 * self.row_h <= available {
            self.items.len().max(1)
        } else {
            ((available - fixed - t.px(44.)) / self.row_h).max(1) as usize
        };
        let first = (a.collection.displayed - 1) * self.rows;
        self.rows = rows;
        a.collection.reconfigure(0x424f4f4b, 1, rows, Bounds::Known(self.items.len().div_ceil(rows)));
        if let Some(ticket) =
            a.collection.navigate(crate::ui::widgets::pager::collection::Navigation::Page(first / rows + 1))
        {
            a.collection.accept(ticket);
        }
        let w = if a.landscape {
            (text.width(&a.title, title_style).ceil() as i32 + t.px(32.)).clamp(t.px(288.), t.px(336.))
        } else {
            a.screen.w
        };
        let start = (a.collection.displayed - 1) * self.rows;
        let count = (self.items.len() - start).min(self.rows);
        let footer_h = if a.collection.bounds.available() > 1 { t.px(44.) } else { 0 };
        let fixed = t.px(14. + title_h + 8.);
        let h = if a.landscape {
            a.screen.h
        } else {
            (fixed + count as i32 * self.row_h + footer_h + if footer_h == 0 { t.px(8.) } else { 0 })
                .min(a.screen.bottom() - a.top)
        };
        self.rect = Rect::new(a.screen.right() - w, a.screen.bottom() - h, w, h);
        a.header = Rect::new(self.rect.x + t.px(16.), self.rect.y + t.px(14.), w - t.px(32.), t.px(title_h));
        a.body = Rect::new(a.header.x, a.header.bottom() + t.px(8.), a.header.w, count as i32 * self.row_h);
        a.footer = Rect::new(self.rect.x + t.px(16.), self.rect.bottom() - footer_h, w - t.px(32.), footer_h);
        if footer_h > 0 {
            a.body.h = a.footer.y - a.body.y;
        }
        a.pagination.place(
            Placement { owner: a.footer, parent: self.rect, screen: a.screen, centered: false },
            &a.collection,
            t,
            text,
        );
    }
    pub fn first_action(&self) -> usize {
        self.adaptive.as_ref().map_or(0, |a| (a.collection.displayed - 1) * self.rows)
    }
    pub fn restore_action(&mut self, action: usize) {
        if let Some(a) = &mut self.adaptive {
            let page = (action / self.rows + 1).min(a.collection.bounds.available().max(1));
            if let Some(ticket) = a.collection.navigate(crate::ui::widgets::pager::collection::Navigation::Page(page)) {
                a.collection.accept(ticket);
            }
            self.place_book(&mut crate::gfx::TextRenderer::new());
        }
    }
    pub fn page(&self) -> usize {
        self.adaptive.as_ref().map_or(0, |a| a.collection.displayed)
    }
    pub(super) fn book_item_rect(&self, k: usize) -> Rect {
        self.action_rect(self.adaptive.as_ref().unwrap(), k)
    }
    fn action_rect(&self, a: &BookLayout, k: usize) -> Rect {
        let start = (a.collection.displayed - 1) * self.rows;
        if k < start || k >= start + self.rows {
            return Rect::default();
        }
        let count = (self.items.len() - start).min(self.rows) as i32;
        let slot = (k - start) as i32;
        // Spare space on a short last page still accepts swipes, never taps on actions.
        let height = a.body.h.min(count * self.row_h);
        let y = a.body.y + height * slot / count;
        let bottom = a.body.y + height * (slot + 1) / count;
        Rect::new(a.body.x, y, a.body.w, bottom - y)
    }
    pub(super) fn book_gesture(&mut self, g: &Gesture) -> Option<MenuEvent> {
        let a = self.adaptive.as_mut().unwrap();
        let mut navigation = None;
        if let Some(intent) = a.pagination.on_gesture(g, &a.collection, a.screen, &a.theme) {
            a.gesture.cancel();
            if let Intent::Navigate(action) = intent {
                navigation = Some(action);
            }
        } else {
            let result = a.gesture.on_gesture(g, a.collection.gesture_owner(a.body), a.swipe);
            if let Outcome::Navigate(step) = result {
                navigation = Some(step.into());
            }
        }
        if let Some(action) = navigation {
            if let Some(ticket) = a.collection.navigate(action) {
                a.collection.accept(ticket);
            }
            self.pressed = None;
            self.press = Press::default();
            self.place_book(&mut crate::gfx::TextRenderer::new());
            return None;
        }
        // Long-press release from the underlying book has no owned Down here.
        if let Gesture::Down(p) = *g {
            self.outside = !self.rect.contains(p);
            self.pressed = (0..self.items.len()).find(|&k| self.book_item_rect(k).contains(p));
        }
        if self.outside {
            let dismissed = matches!(g, Gesture::Tap(p) if !self.rect.contains(*p));
            if g.ends_touch() {
                self.outside = false;
            }
            return dismissed.then_some(MenuEvent::Dismissed);
        }
        let i = self.pressed?;
        if !self.enabled[i] {
            return None;
        }
        let area = self.book_item_rect(i);
        let chosen = self.press.on_gesture(g, area) == Some(PressEvent::Tap);
        if !self.press.is_down() {
            self.pressed = None;
        }
        chosen.then_some(MenuEvent::Chosen(i))
    }
    pub(super) fn draw_book(&mut self, cx: &mut DrawCx) {
        self.place_book(cx.text);
        let mut a = self.adaptive.take().unwrap();
        let t = &a.theme;
        let mut hints = Vec::new();
        let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, t, &mut hints);
        local.fill(self.rect, PAPER);
        local.canvas.stroke_rounded_rect(self.rect, 0., t.hairline as f32, DIVIDER);
        local.line(&a.title, context_title(t, a.folder), a.header, HAlign::Left);
        let start = (a.collection.displayed - 1) * self.rows;
        for (row, k) in (start..self.items.len().min(start + self.rows)).enumerate() {
            let r = self.action_rect(&a, k);
            if row > 0 {
                local.fill(Rect { h: t.hairline, ..r }, RULE);
            }
            if self.pressed == Some(k) && self.press.is_down() {
                local.fill(r, ROW);
            }
            let (icon, label) = &self.items[k];
            let fg = if self.enabled[k] { INK } else { crate::ui::theme::DISABLED_TEXT };
            let mut content = r.inset_xy(t.px(10.), 0);
            if let Some(icon) = icon {
                local.icon(*icon, Rect { w: t.px(16.), ..content }, t.px(16.), fg);
                content.x += t.px(26.);
                content.w -= t.px(26.);
            }
            local.line(
                label,
                t.text(TypeRole::Body).size(t.px_f32(13.)).leading(18. / 13.).gray(fg),
                content,
                HAlign::Left,
            );
        }
        if a.footer.h > 0 {
            local.hline(a.footer.y, self.rect.x, self.rect.right(), t.hairline, DIVIDER);
        }
        a.pagination.draw(&mut local, &a.collection);
        for h in hints {
            cx.hint(h.rect, h.mode);
        }
        self.adaptive = Some(a);
    }
}

fn context_title(t: &Theme, folder: bool) -> crate::gfx::TextStyle {
    crate::gfx::TextStyle::new(
        t.px_f32(if folder { 19. } else { 17. }),
        if folder { crate::gfx::Weight::SemiBold } else { crate::gfx::Weight::Medium },
        if folder { crate::gfx::Family::Serif } else { crate::gfx::Family::SerifMedium },
    )
    .leading(if folder { 24. / 19. } else { 22. / 17. })
    .tracking(-0.015)
}
