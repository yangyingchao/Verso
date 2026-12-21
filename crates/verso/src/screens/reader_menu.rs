//! Frozen 44A/44B menu inside the production Reader. The page keeps its full
//! viewport; only this headerless shell covers it. Shared Sheet owns outside
//! gestures and Slider owns scrubbing. Reader owns all document/navigation state.
//! Numeric drafts and slider timing are scoped to Reader's document identity.
//! Return occupies a row only while an exploration origin exists.
mod navigation;
use crate::document::PageNumbering;
use crate::geom::Rect;
use crate::gfx::{Family, HAlign, Icon, TextStyle, Weight};
use crate::platform::RefreshMode;
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{INK, INK_FILL, INK3, LABEL, PAPER, ROW, Theme, TypeRole};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::sheet::PanelGesture;
use crate::ui::widgets::{IconButton, Sheet, Slider, SliderEvent};
use navigation::Navigation;
pub use navigation::{Identity, Resume};
use std::time::{Duration, Instant};

const SWIPE_SETTLE: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuEvent {
    Close,
    Contents,
    Search,
    Bookmark,
    Notes,
    Text,
    Layout,
    Page(usize),
    Chapter(isize),
    Return,
    ClearReturn,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookKind {
    Text,
    Pdf,
    Comic,
}

pub struct MenuBook<'a> {
    pub chapter: &'a str,
    pub page: usize,
    pub pages: usize,
    pub percent: Option<u32>,
    pub pages_ready: bool,
    pub pages_stale: bool,
    pub numbering: PageNumbering<'a>,
    pub identity: Identity,
    pub return_reference: Option<&'a str>,
    pub pending: bool,
    pub previous_chapter: bool,
    pub next_chapter: bool,
}

struct Tool {
    event: MenuEvent,
    icon: Option<Icon>,
    label: &'static str,
    rect: Rect,
    press: Press,
}

pub struct ReaderMenu {
    theme: Theme,
    shell: Sheet,
    wide: bool,
    heading: Rect,
    meta: Rect,
    bookmark: IconButton,
    search: IconButton,
    pub progress: Slider,
    prev: IconButton,
    next: IconButton,
    rtl: bool,
    return_row: Rect,
    tools: Vec<Tool>,
    settled_at: Option<Instant>,
    ignoring: bool,
    tap_owner: Option<Rect>,
    scrub_origin: Option<f32>,
    kind: BookKind,
    capabilities: [bool; 2],
    screen: Rect,
    has_return: bool,
    book_mode: bool,
    nav: Navigation,
}
impl ReaderMenu {
    pub fn new(t: &Theme, screen: Rect, page: usize, pages: usize, kind: BookKind, rtl: bool) -> Self {
        Self::compose(t, screen, page, pages, kind, rtl, false, false)
    }
    #[allow(clippy::too_many_arguments)]
    fn compose(
        t: &Theme,
        screen: Rect,
        page: usize,
        pages: usize,
        kind: BookKind,
        rtl: bool,
        has_return: bool,
        book_mode: bool,
    ) -> Self {
        let v = ReferenceViewport::new(screen);
        let t = t.with_reference(v);
        let wide = screen.w > screen.h;
        // Frozen active Return geometry; the owner removes its absent 44 px row.
        // Book mode adds the separate R04 reference line, as in the frozen adapter.
        let extra = if book_mode { 23.0 } else { 0.0 };
        let return_height = if has_return { 44.0 } else { 0.0 };
        let panel = if wide {
            screen.split_right(t.px(216.0)).0
        } else {
            screen.split_bottom(t.px(160.0 + return_height + extra)).0
        };
        let shell = Sheet::contextual(panel, screen, true).expect("Reader Menu fits the reference viewport");
        let at = |x: f32, y: f32, w: f32, h: f32| Rect::new(panel.x + t.px(x), panel.y + t.px(y), t.px(w), t.px(h));
        let width = if wide { 216.0 } else { 360.0 };
        let heading_h = if wide { 17.5 } else { 18.75 };
        let heading =
            at(16.0, (44.0 - heading_h) / 2.0, width - if kind == BookKind::Comic { 56.0 } else { 88.0 }, heading_h);
        let meta = at(16.0, if wide { 52.0 } else { 48.0 }, width - 32.0, 20.0 + extra);
        let mut bookmark = IconButton::control(Icon::ReaderBookmark);
        bookmark.size = Some(t.px(if wide { 17.0 } else { 18.0 }));
        bookmark.place(at(width - 40.0, 0.0, 32.0, 44.0));
        let mut search = IconButton::control(Icon::ReaderSearch);
        search.size = bookmark.size;
        search.place(at(width - 72.0, 0.0, 32.0, 44.0));
        let scrub_top = (if wide { 76.0 } else { 72.0 }) + extra;
        let mut progress = Slider::control(0.0, pages.saturating_sub(1) as f32, 1.0, page as f32).with_rtl(rtl);
        // Shared slider includes its thumb in the rect; extend by its radius
        // so the canonical track endpoints remain x=48 and width-48.
        progress.place(at(42.5, scrub_top, width - 85.0, 32.0), &t);
        let mut prev = IconButton::control(Icon::ReaderPreviousChapter);
        prev.size = Some(t.px(15.0));
        prev.place(at(8.0, scrub_top, 32.0, 32.0));
        let mut next = IconButton::control(Icon::ReaderNextChapter);
        next.size = Some(t.px(15.0));
        next.place(at(width - 40.0, scrub_top, 32.0, 32.0));
        let return_row = at(0.0, scrub_top + 32.0, width, return_height);
        let actions_top = return_row.bottom().max(progress.bounds().bottom());
        let definitions = [
            (MenuEvent::Contents, Some(Icon::ReaderContents), "Contents"),
            (MenuEvent::Notes, Some(Icon::ReaderNotes), "Notes"),
            (
                MenuEvent::Text,
                (kind != BookKind::Text).then_some(Icon::ReaderView),
                if kind == BookKind::Text { "Text" } else { "View" },
            ),
            (MenuEvent::Layout, Some(Icon::ReaderLayout), "Layout"),
        ];
        let visible: Vec<_> = definitions
            .into_iter()
            .filter(|(event, _, _)| {
                kind != BookKind::Comic || !matches!(event, MenuEvent::Search | MenuEvent::Contents)
            })
            .collect();
        let allocation = Rect::new(panel.x, actions_top, panel.w, panel.bottom() - actions_top);
        let slots = if wide {
            allocation.rows(visible.len(), 0)
        } else {
            allocation.inset_xy(t.px(8.0), 0).columns(visible.len(), 0)
        };
        let tools = visible
            .into_iter()
            .zip(slots)
            .map(|((event, icon, label), rect)| Tool { event, icon, label, rect, press: Press::default() })
            .collect();
        Self {
            theme: t,
            shell,
            wide,
            heading,
            meta,
            bookmark,
            search,
            progress,
            prev,
            next,
            rtl,
            return_row,
            tools,
            settled_at: None,
            ignoring: false,
            tap_owner: None,
            scrub_origin: None,
            kind,
            capabilities: [kind != BookKind::Comic; 2],
            screen,
            has_return,
            book_mode,
            nav: Navigation::default(),
        }
    }
    #[cfg(any(test, feature = "desktop"))]
    pub fn navigation_rects(&self) -> [Rect; 3] {
        self.test_navigation_rects()
    }
    /// Remove unsupported document actions and reallocate the same toolbar.
    pub fn set_capabilities(&mut self, search: bool, contents: bool) {
        if self.capabilities == [search, contents] || self.progress.is_dragging() {
            return;
        }
        let fresh = Self::compose(
            &self.theme,
            self.screen,
            self.progress.value as usize,
            self.progress.max as usize + 1,
            self.kind,
            self.rtl,
            self.has_return,
            self.book_mode,
        );
        self.tools = fresh.tools;
        self.capabilities = [search, contents];
        self.heading.w = self.bookmark.rect().x - self.heading.x - if search { self.theme.px(32.) } else { 0 };
        self.tools.retain(|tool| match tool.event {
            MenuEvent::Search => search,
            MenuEvent::Contents => contents,
            _ => true,
        });
        let top = self.return_row.bottom().max(self.progress.bounds().bottom());
        let panel = self.shell.rect();
        let area = Rect::new(panel.x, top, panel.w, panel.bottom() - top);
        let slots = if self.wide {
            area.rows(self.tools.len(), 0)
        } else {
            area.inset_xy(self.theme.px(8.), 0).columns(self.tools.len(), 0)
        };
        for (tool, rect) in self.tools.iter_mut().zip(slots) {
            tool.rect = rect;
        }
    }
    #[cfg(feature = "desktop")]
    pub fn capture_header(&self) -> serde_json::Value {
        let rect = |r: Rect| [r.x, r.y, r.w, r.h];
        serde_json::json!({"search":self.capabilities[0].then(||rect(self.search.rect())),"bookmark":rect(self.bookmark.rect()),"title":rect(self.heading),"scale":self.theme.px_f32(1.),"navigation":self.navigation_rects().map(rect),"tools":self.tools.iter().map(|t|serde_json::json!({"label":t.label,"rect":rect(t.rect)})).collect::<Vec<_>>()})
    }
    #[cfg(feature = "desktop")]
    pub fn capture_actions(&self) -> Vec<&'static str> {
        self.tools.iter().map(|t| t.label).collect()
    }
    pub fn set_rtl(&mut self, rtl: bool) {
        self.rtl = rtl;
        self.progress.rtl = rtl;
    }
    pub fn opened_by_swipe(&mut self, now: Instant) {
        self.settled_at = Some(now + SWIPE_SETTLE);
    }
    pub fn ignores(&mut self, g: &Gesture, now: Instant) -> bool {
        if matches!(g, Gesture::Down(_)) {
            self.ignoring = self.settled_at.is_some_and(|t| now < t);
        }
        self.ignoring
    }
    pub fn set_bookmark(&mut self, on: bool, ready: bool) {
        self.bookmark.icon = if on { Icon::ReaderBookmarkFilled } else { Icon::ReaderBookmark };
        self.bookmark.dimmed = !ready;
    }
    #[cfg(test)]
    pub fn bookmark_rect(&self) -> Rect {
        self.bookmark.rect()
    }
    #[cfg(test)]
    pub fn bookmark_filled(&self) -> bool {
        self.bookmark.icon == Icon::ReaderBookmarkFilled
    }
    #[cfg(test)]
    pub fn bookmark_dimmed(&self) -> bool {
        self.bookmark.dimmed
    }
    #[cfg(test)]
    pub fn panel(&self) -> Rect {
        self.shell.rect()
    }
    /// Stable semantic lookup for tests; presentation order follows 44A/B.
    #[cfg(test)]
    pub fn button_rects(&self) -> Vec<Rect> {
        [MenuEvent::Contents, MenuEvent::Notes, MenuEvent::Text, MenuEvent::Layout]
            .into_iter()
            .filter_map(|event| self.tools.iter().find(|t| t.event == event).map(|t| t.rect))
            .collect()
    }
    pub fn draw(&mut self, cx: &mut DrawCx, book: &MenuBook<'_>) {
        self.prepare(book);
        let theme = self.theme.clone();
        let t = &theme;
        // Shell/control drawing uses the accepted reference theme only here.
        let mut hints = Vec::new();
        {
            let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, t, &mut hints);
            let cx = &mut local;
            self.shell.draw(cx);
            let heading = t
                .text(TypeRole::Heading)
                .family(Family::Serif)
                .size(t.px_f32(if self.wide { 14.0 } else { 15.0 }))
                .tracking(0.0);
            cx.line(book.chapter, heading, self.heading, HAlign::Left);
            self.draw_navigation(cx, book);
            self.bookmark.draw(cx);
            if self.capabilities[0] {
                self.search.draw(cx);
            }
            if book.pages_ready {
                self.progress.draw(cx);
            } else {
                cx.line("Laying out…", t.text(TypeRole::Metadata), self.progress.bounds(), HAlign::Center);
            }
            self.prev.enabled = book.pages_ready && book.previous_chapter;
            self.next.enabled = book.pages_ready && book.next_chapter;
            self.prev.draw(cx);
            self.next.draw(cx);
            let divider_y = self.return_row.bottom();
            self.shell.divider(cx, Rect::new(self.shell.rect().x, divider_y, self.shell.rect().w, t.px(1.0)), ROW);
            for (i, tool) in self.tools.iter().enumerate() {
                let r = tool.rect;
                let fg = if tool.press.is_down() {
                    cx.fill(r, INK_FILL);
                    cx.hint(r, RefreshMode::Fast);
                    PAPER
                } else {
                    INK
                };
                let icon = if self.wide {
                    Rect::new(r.x + t.px(16.0), r.center().y - t.px(9.0), t.px(18.0), t.px(18.0))
                } else {
                    Rect::new(r.center().x - t.px(9.0), r.center().y - t.px(16.5), t.px(18.0), t.px(18.0))
                };
                if let Some(glyph) = tool.icon {
                    cx.icon(glyph, icon, t.px(18.0), fg);
                } else {
                    cx.line(
                        "Aa",
                        TextStyle::new(t.px_f32(12.5), Weight::SemiBold, Family::Serif).gray(fg).tracking(-0.03),
                        icon,
                        HAlign::Center,
                    );
                }
                let text = if self.wide {
                    Rect::new(r.x + t.px(46.0), r.y, r.w - t.px(78.0), r.h)
                } else {
                    Rect::new(r.x, r.center().y + t.px(5.5), r.w, t.px(11.0))
                };
                let style = t
                    .text(TypeRole::Label)
                    .size(t.px_f32(if self.wide { 13.0 } else { 11.0 }))
                    .gray(if tool.press.is_down() { PAPER } else { LABEL });
                cx.line(tool.label, style, text, if self.wide { HAlign::Left } else { HAlign::Center });
                if self.wide {
                    cx.icon(
                        Icon::ReaderChevron,
                        Rect::new(r.right() - t.px(29.0), r.y, t.px(13.0), r.h),
                        t.px(13.0),
                        if tool.press.is_down() { PAPER } else { INK3 },
                    );
                    if i > 0 {
                        self.shell.divider(cx, Rect { h: t.px(1.0), ..r }, ROW);
                    }
                }
            }
            self.shell.draw_border(cx);
            self.draw_editor(cx, book);
        }
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
    }
    pub fn visual_state(&self) -> (Vec<bool>, u32, navigation::VisualState) {
        (
            std::iter::once(self.bookmark.is_pressed())
                .chain([self.search.is_pressed(), self.prev.is_pressed(), self.next.is_pressed()])
                .chain(self.tools.iter().map(|t| t.press.is_down()))
                .collect(),
            self.progress.value.to_bits(),
            self.nav.visual_state(self.progress.is_dragging()),
        )
    }
    pub fn on_gesture(&mut self, g: &Gesture, pages_ready: bool) -> Option<MenuEvent> {
        if self.nav.owns_keyboard(g) {
            return self.editor_gesture(g);
        }
        match self.shell.route(g) {
            PanelGesture::Dismiss => return Some(MenuEvent::Close),
            PanelGesture::Consumed => return None,
            PanelGesture::Content => {}
        }
        if let Gesture::Down(p) = g {
            self.scrub_origin = self.progress.bounds().contains(*p).then_some(self.progress.value);
            self.tap_owner = self
                .navigation_hits()
                .into_iter()
                .chain(std::iter::once(self.bookmark.rect()))
                .chain(self.capabilities[0].then_some(self.search.rect()))
                .chain([self.prev.rect(), self.next.rect(), self.progress.bounds()])
                .chain(self.tools.iter().map(|t| t.rect))
                .find(|r| r.contains(*p));
        }
        // Press is shared with legacy callers; this adopted host checks both
        // endpoints without changing those callers or allowing cross-control taps.
        let cancelled = match g {
            Gesture::Tap(p) if self.tap_owner.is_none_or(|r| !r.contains(*p)) => Some(Gesture::Cancel(*p)),
            _ => None,
        };
        let g = cancelled.as_ref().unwrap_or(g);
        if let Some(event) = self.navigation_gesture(g, pages_ready) {
            return Some(event);
        }
        if self.capabilities[0] && self.search.on_gesture(g) {
            return Some(MenuEvent::Search);
        }
        if self.bookmark.on_gesture(g) {
            return Some(MenuEvent::Bookmark);
        }
        for tool in &mut self.tools {
            if tool.press.on_gesture(g, tool.rect) == Some(PressEvent::Tap) {
                return Some(tool.event);
            }
        }
        self.prev.enabled &= pages_ready;
        self.next.enabled &= pages_ready;
        if self.prev.on_gesture(g) {
            self.cancel_slide();
            return Some(MenuEvent::Chapter(if self.rtl { 1 } else { -1 }));
        }
        if self.next.on_gesture(g) {
            self.cancel_slide();
            return Some(MenuEvent::Chapter(if self.rtl { -1 } else { 1 }));
        }
        if matches!(g, Gesture::Cancel(_)) {
            // Slider's legacy cancel path reports Released; cancellation is never
            // document navigation in this adopted host. Restore only its draft.
            let _ = self.progress.on_gesture(g);
            self.nav.slide = None;
            if let Some(value) = self.scrub_origin.take() {
                self.progress.value = value;
            }
            return None;
        }
        if pages_ready && let Some(event) = self.progress.on_gesture(g) {
            let v = match event {
                SliderEvent::Moved(v) | SliderEvent::Released(v) => v,
            };
            self.nav.slide(v as usize, self.nav.now);
        }
        None
    }
}

#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect, text: &mut crate::gfx::TextRenderer) -> Vec<crate::ui::fit::Parts> {
    use crate::ui::fit::Parts;
    let m = ReaderMenu::new(t, screen, 10, 100, BookKind::Text, false);
    // Generic fit's legacy physical target/margin floors cannot describe
    // frozen edge-docked controls. Their exact hit/allocation geometry is checked
    // below across all six reference viewports; this sweep checks text widths.
    let mut samples = Vec::new();
    for tool in &m.tools {
        let style = m.theme.text(TypeRole::Label).size(m.theme.px_f32(if m.wide { 13.0 } else { 11.0 }));
        let title = if m.wide { Rect { w: tool.rect.w - m.theme.px(78.0), ..tool.rect } } else { tool.rect };
        samples.push(
            Parts::new("ReaderMenu label", m.shell.rect(), [])
                .title(title, text.width(tool.label, style).ceil() as i32),
        );
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;
    use crate::ui::gesture::Direction;
    fn tap(menu: &mut ReaderMenu, p: Point) -> Option<MenuEvent> {
        menu.on_gesture(&Gesture::Down(p), true);
        menu.on_gesture(&Gesture::Tap(p), true)
    }
    #[test]
    fn frozen_composition_and_actions_fit_each_profile_without_physical_resizing() {
        for (w, h, dpi) in [(600, 800, 167), (1236, 1648, 300), (1860, 2480, 300)] {
            for wide in [false, true] {
                let screen = Rect::new(0, 0, if wide { h } else { w }, if wide { w } else { h });
                let t = Theme::for_dpi(dpi);
                let mut menu = ReaderMenu::new(&t, screen, 10, 100, BookKind::Text, false);
                let expected = [MenuEvent::Contents, MenuEvent::Notes, MenuEvent::Text, MenuEvent::Layout];
                assert_eq!(menu.tools.iter().map(|t| t.event).collect::<Vec<_>>(), expected);
                assert_eq!(menu.return_row.h, 0);
                assert_eq!(menu.search.rect().w, menu.theme.px(32.));
                assert_eq!(menu.bookmark.rect().h, menu.theme.px(44.));
                assert_eq!(menu.search.rect().right(), menu.bookmark.rect().x);
                let search_center = menu.search.rect().center();
                assert_eq!(tap(&mut menu, search_center), Some(MenuEvent::Search));
                let bookmark = menu.bookmark.rect();
                let width = menu.heading.w;
                menu.set_capabilities(false, true);
                assert_eq!(menu.bookmark.rect(), bookmark);
                assert_eq!(menu.heading.w, width + menu.theme.px(32.));
                menu.set_capabilities(true, true);

                assert_eq!(
                    if wide { menu.panel().w } else { menu.panel().h },
                    menu.theme.px(if wide { 216.0 } else { 160.0 })
                );
                let controls: Vec<_> = std::iter::once(menu.bookmark.rect())
                    .chain([menu.prev.rect(), menu.progress.bounds(), menu.next.rect()])
                    .chain(menu.tools.iter().map(|t| t.rect))
                    .collect();
                for (i, a) in controls.iter().enumerate() {
                    assert!(menu.panel().contains_rect(a), "{screen:?}: {a:?}");
                    for b in &controls[i + 1..] {
                        assert!(a.intersect(b).is_none(), "{a:?} / {b:?}");
                    }
                }
                for (i, event) in expected.into_iter().enumerate() {
                    let p = menu.tools[i].rect.center();
                    assert_eq!(tap(&mut menu, p), Some(event));
                }
                let ribbon = menu.bookmark_rect().center();
                menu.set_bookmark(true, false);
                assert!(menu.bookmark_filled() && menu.bookmark_dimmed());
                assert_eq!(tap(&mut menu, ribbon), Some(MenuEvent::Bookmark));
                let mut comic = ReaderMenu::new(&t, screen, 0, 10, BookKind::Comic, false);
                assert_eq!(
                    comic.tools.iter().map(|t| t.event).collect::<Vec<_>>(),
                    [MenuEvent::Notes, MenuEvent::Text, MenuEvent::Layout]
                );
                let view = comic.tools[1].rect.center();
                assert_eq!(tap(&mut comic, view), Some(MenuEvent::Text));
                let mut text = crate::gfx::TextRenderer::new();
                for parts in fit_samples(&t, screen, &mut text) {
                    assert!(crate::ui::fit::check(&t, screen, &parts).is_empty());
                }
            }
        }
    }
    #[test]
    fn shell_consumes_crossing_cancel_swipe_and_long_press_without_dismissing_or_activating() {
        let t = Theme::for_dpi(300);
        let mut menu = ReaderMenu::new(&t, Rect::new(0, 0, 1236, 1648), 10, 100, BookKind::Text, false);
        let outside = Point::new(300, 300);
        let inside = menu.tools[3].rect.center();
        for (from, to) in [(outside, inside), (inside, outside)] {
            assert_eq!(menu.on_gesture(&Gesture::Down(from), true), None);
            assert_eq!(menu.on_gesture(&Gesture::Tap(to), true), None);
        }
        for end in [
            Gesture::Cancel(outside),
            Gesture::Swipe { dir: Direction::Up, from: outside, to: outside },
            Gesture::End(outside),
        ] {
            menu.on_gesture(&Gesture::Down(outside), true);
            assert_eq!(menu.on_gesture(&end, true), None);
        }
        menu.on_gesture(&Gesture::Down(inside), true);
        menu.on_gesture(&Gesture::LongPress(inside), true);
        assert_eq!(menu.on_gesture(&Gesture::End(inside), true), None);
        assert_eq!(tap(&mut menu, outside), Some(MenuEvent::Close));
    }
    #[test]
    fn swipe_settling_and_legacy_rtl_scrubbing_keep_their_ownership() {
        let t = Theme::for_dpi(300);
        let mut m = ReaderMenu::new(&t, Rect::new(0, 0, 1236, 1648), 10, 100, BookKind::Text, true);
        let now = Instant::now();
        m.opened_by_swipe(now);
        let p = m.progress.rect().center();
        assert!(m.ignores(&Gesture::Down(p), now));
        assert!(m.ignores(&Gesture::Tap(p), now + SWIPE_SETTLE));
        assert!(!m.ignores(&Gesture::Down(p), now + SWIPE_SETTLE));
        m.synchronize(Identity { layout: 1, page_map: 1, ..Identity::default() }, 100, true, now);
        let prev = m.prev.rect().center();
        assert_eq!(tap(&mut m, prev), Some(MenuEvent::Chapter(1)));
        let left = Point::new(m.progress.rect().x + 10, p.y);
        assert_eq!(tap(&mut m, left), None);
        assert!(m.on_tick(now + Duration::from_millis(250)).is_some_and(|e| matches!(e, MenuEvent::Page(p) if p > 50)));
    }
}
