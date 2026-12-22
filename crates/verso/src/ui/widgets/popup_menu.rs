//! A small menu that pops up next to what was long-pressed: a white card with
//! a black border and a flat gray offset. Tap an item, or tap outside to close.
//! A menu can end with a labelled segmented choice (the sort menu's View).

mod book;

use crate::geom::{Point, Rect};
use crate::gfx::{HAlign, Icon};
use crate::platform::RefreshMode;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, INK_FILL, PAPER, Theme};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::Segmented;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuEvent {
    Chosen(usize),
    /// Another segment of the choice under the items was tapped.
    Switched(usize),
    Dismissed,
}

/// A labelled segmented control in its own row under a menu's items.
struct Choice {
    label: String,
    control: Segmented,
    /// The row, label and control together.
    rect: Rect,
    /// The current touch started on the control.
    touched: bool,
}

pub struct PopupMenu {
    pub items: Vec<(Option<Icon>, String)>,
    rect: Rect,
    row_h: i32,
    rows: usize,
    pressed: Option<usize>,
    press: Press,
    /// A touch started outside the card.
    outside: bool,
    enabled: Vec<bool>,
    /// The current choice, marked with a check at the right.
    checked: Option<usize>,
    choice: Option<Choice>,
    reference: bool,
    reference_icons: bool,
    library_sort: bool,
    browse_picker: bool,
    scope_name: Option<String>,
    adaptive: Option<book::BookLayout>,
    home_progress: bool,
}

impl PopupMenu {
    /// Opens the menu just below `anchor`, or above it if there's no room.
    /// If it fits neither (a short landscape screen), it opens beside the
    /// anchor instead. Always kept inside the screen margins.
    pub fn open(items: Vec<(Option<Icon>, String)>, anchor: Point, screen: Rect, theme: &Theme) -> Self {
        Self::open_with_row(items, anchor, screen, theme, theme.row)
    }

    /// [`open`](Self::open) with rows at most `row` tall.
    pub fn open_with_row(
        items: Vec<(Option<Icon>, String)>,
        anchor: Point,
        screen: Rect,
        theme: &Theme,
        row: i32,
    ) -> Self {
        Self::open_with_choice(items, anchor, screen, theme, row, None)
    }

    /// [`open_with_row`](Self::open_with_row) with `choice`, a label and
    /// its segmented control, in a touch-target-high row under the items.
    pub fn open_with_choice(
        items: Vec<(Option<Icon>, String)>,
        anchor: Point,
        screen: Rect,
        theme: &Theme,
        row: i32,
        choice: Option<(String, Segmented)>,
    ) -> Self {
        let m = theme.margin;
        let choice_h = if choice.is_some() { theme.target } else { 0 };
        let gap = theme.mm(2.0);
        let available_h = screen.h - 2 * m - 2 * theme.mm(1.0) - choice_h;
        // Add columns instead of shrinking a long menu's touch targets.
        let capacity = (available_h / row).max(1) as usize;
        let columns = items.len().max(1).div_ceil(capacity);
        let rows = items.len().max(1).div_ceil(columns);
        let w = theme.mm(70.0 * columns as f32).min(screen.w - 2 * m);
        let row_h = row;
        let h = row_h * rows as i32 + 2 * theme.mm(1.0) + choice_h;
        let centered = (anchor.x - w / 2).clamp(screen.x + m, screen.right() - m - w);
        let (below, above) = (anchor.y + gap, anchor.y - gap - h);
        let (x, y) = if below + h <= screen.bottom() - m {
            (centered, below)
        } else if above >= screen.y + m {
            (centered, above)
        } else {
            let right = anchor.x + gap;
            let x = if right + w <= screen.right() - m { right } else { anchor.x - gap - w };
            let y = (anchor.y - h / 2).clamp(screen.y + m, (screen.bottom() - m - h).max(screen.y + m));
            (x.clamp(screen.x + m, screen.right() - m - w), y)
        };
        let enabled = vec![true; items.len()];
        let choice = choice.map(|(label, mut control)| {
            let rect = Rect::new(x + theme.border, y + h - theme.mm(1.0) - choice_h, w - 2 * theme.border, choice_h);
            let inner = rect.inset_xy(theme.mm(4.0) - theme.border, theme.mm(1.0));
            let control_w = inner.w * 3 / 5;
            control.place(Rect::new(inner.right() - control_w, inner.y, control_w, inner.h));
            Choice { label, control, rect, touched: false }
        });
        Self {
            items,
            rect: Rect::new(x, y, w, h),
            row_h,
            rows,
            pressed: None,
            press: Press::default(),
            outside: false,
            enabled,
            checked: None,
            choice,
            reference: false,
            reference_icons: false,
            library_sort: false,
            browse_picker: false,
            scope_name: None,
            adaptive: None,
            home_progress: false,
        }
    }

    /// Frozen overflow geometry, sharing item availability, press ownership and dismissal.
    pub fn reference(items: Vec<(Option<Icon>, String)>, anchor: Rect, screen: Rect, theme: &Theme) -> Self {
        let mut menu = Self::open_with_row(items, anchor.center(), screen, theme, theme.px(44.));
        let w = theme.px(184.);
        menu.rect = Rect::new(
            (anchor.right() - w).max(screen.x + theme.px(8.)),
            anchor.bottom(),
            w,
            theme.px(8.) + menu.rows as i32 * theme.px(44.),
        );
        menu.row_h = theme.px(44.);
        menu.reference = true;
        menu.fit_reference(screen, theme);
        menu.place_adjacent(anchor, screen, theme);
        menu
    }

    fn place_adjacent(&mut self, anchor: Rect, screen: Rect, t: &Theme) {
        let top = screen.y + t.px(44.);
        let bottom = screen.bottom() - t.px(44.);
        let gap = t.px(3.);
        // A trigger may be inside the header/footer itself. Constrain both
        // candidate edges before testing how much space they leave.
        let below = (anchor.bottom() + gap).max(top);
        let above = (anchor.y - gap).min(bottom);
        self.rect.y = if below + self.rect.h <= bottom {
            below
        } else if above - self.rect.h >= top {
            above - self.rect.h
        } else {
            let right = anchor.right() + gap;
            let left = anchor.x - gap - self.rect.w;
            if right + self.rect.w <= screen.right() - t.px(8.) {
                self.rect.x = right;
            } else if left >= screen.x + t.px(8.) {
                self.rect.x = left;
            }
            anchor.y.clamp(top, (bottom - self.rect.h).max(top))
        };
    }

    /// The existing independent Home values, grouped without changing storage.
    pub fn home_progress(anchor: Rect, screen: Rect, t: &Theme, mode: usize, chapter: bool) -> Self {
        let mut menu = Self::reference(
            ["Page position", "Pages left", "Time left"].map(|s| (None, s.into())).into(),
            anchor,
            screen,
            t,
        );
        menu.home_progress = true;
        menu.checked = Some(mode.min(2));
        menu.rows = 3;
        menu.rect.h = 4 * menu.row_h + 2 * t.px(1.5);
        let gap = t.px(3.);
        let fits_below = anchor.bottom() + gap + menu.rect.h <= screen.bottom() - t.px(44.);
        let fits_above = anchor.y - gap - menu.rect.h >= screen.y + t.px(44.);
        let side = (anchor.x - screen.x - t.px(8.) - gap).max(screen.right() - t.px(8.) - anchor.right() - gap);
        if !fits_below && !fits_above && side >= t.px(160.) {
            menu.rect.w = menu.rect.w.min(side);
        }
        menu.place_adjacent(anchor, screen, t);
        let mut control = Segmented::control(&["Chapter", "Book"], usize::from(!chapter));
        let inset = t.px(1.5);
        let rect =
            Rect::new(menu.rect.x + inset, menu.rect.y + inset + 3 * menu.row_h, menu.rect.w - 2 * inset, menu.row_h);
        control.place(rect);
        menu.choice = Some(Choice { label: "Scope".into(), control, rect, touched: false });
        menu
    }

    /// Library quick actions keep the shared row/positioning rules, with room
    /// for a leading icon and trailing check. Other pickers keep their width.
    pub fn with_reference_icons(mut self, screen: Rect, theme: &Theme) -> Self {
        self.reference_icons = true;
        let right = self.rect.right();
        self.rect.w = theme.px(208.);
        self.rect.x = right - self.rect.w;
        self.fit_reference(screen, theme);
        self
    }

    /// Approved six-row Library picker, anchored to the leading browse title.
    pub fn browse(items: Vec<(Option<Icon>, String)>, anchor: Rect, screen: Rect, t: &Theme) -> Self {
        let mut menu = Self::reference(items, anchor, screen, t);
        menu.rect = Rect::new(screen.x + t.px(15.), anchor.bottom() + t.px(3.), t.px(176.), t.px(266.));
        menu.rows = menu.items.len();
        menu.browse_picker = true;
        menu.fit_reference(screen, t);
        menu
    }
    /// Transient local/global Search choice, preserving the originating identity.
    pub fn search_scope(local: &str, name: &str, anchor: Rect, screen: Rect, t: &Theme) -> Self {
        let items = vec![(None, local.into()), (None, "All books".into())];
        let mut menu = Self::reference(items, anchor, screen, t);
        let w = t.px(256.).min(screen.w - 2 * t.px(15.));
        menu.rect = Rect::new((anchor.right() - w).max(screen.x + t.px(15.)), anchor.bottom(), w, t.px(134.));
        menu.row_h = t.px(66.);
        menu.rows = 2;
        menu.browse_picker = true;
        menu.scope_name = Some(name.into());
        menu.fit_reference(screen, t);
        menu
    }
    /// Floating dropdowns share the usable body, including a reserved footer.
    /// Reflow whole rows into columns when needed; never compress their height.
    fn fit_reference(&mut self, screen: Rect, t: &Theme) {
        let safe = Rect::new(screen.x + t.px(8.), screen.y + t.px(44.), screen.w - t.px(16.), screen.h - 2 * t.px(44.));
        let capacity = ((safe.h - t.px(8.)) / self.row_h).max(1) as usize;
        let columns = self.items.len().max(1).div_ceil(capacity);
        self.rows = self.items.len().max(1).div_ceil(columns);
        self.rect.w = (self.rect.w * columns as i32).min(safe.w);
        self.rect.h = self.rows as i32 * self.row_h + t.px(8.);
        self.rect.x = self.rect.x.clamp(safe.x, (safe.right() - self.rect.w).max(safe.x));
        self.rect.y = self.rect.y.clamp(safe.y, (safe.bottom() - self.rect.h).max(safe.y));
    }

    /// Adaptive Sort & view. Changes stay live while this panel is open.
    pub fn sort_view(items: Vec<(Option<Icon>, String)>, screen: Rect, t: &Theme, view: usize) -> Self {
        let landscape = screen.w > screen.h;
        let width = if landscape { t.px(288.) } else { screen.w };
        let height = if landscape { screen.h } else { t.px(337.) };
        let mut menu = Self::reference(items, Rect::default(), screen, t);
        menu.library_sort = true;
        menu.rect = Rect::new(screen.right() - width, screen.bottom() - height, width, height);
        menu.rows = menu.items.len();
        let r = Rect::new(
            menu.rect.x + t.px(16.),
            menu.rect.y + t.px(18. + 23. + 10. + 220. + 18.),
            width - t.px(32.),
            t.px(44.),
        );
        let mut control = Segmented::control(&["Tiles", "List"], view);
        control.place(r);
        menu.choice = Some(Choice { label: String::new(), control, rect: r, touched: false });
        menu
    }
    /// Marks `item` as the current choice.
    pub fn set_checked(&mut self, item: Option<usize>) {
        self.checked = item;
    }

    #[cfg(test)]
    pub fn checked(&self) -> Option<usize> {
        self.checked
    }

    pub fn set_enabled(&mut self, item: usize, enabled: bool) {
        if let Some(value) = self.enabled.get_mut(item) {
            *value = enabled;
        }
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn is_pressed(&self) -> Option<usize> {
        self.pressed.filter(|_| self.press.is_down())
    }

    /// The area the menu covers, including its shadow.
    pub fn bounds(&self, theme: &Theme) -> Rect {
        self.rect.union(&self.rect.moved(theme.mm(1.0), theme.mm(1.0)))
    }

    fn columns(&self) -> usize {
        self.items.len().max(1).div_ceil(self.rows)
    }
    /// Which of item `k`'s corners (top-left, top-right, bottom-left,
    /// bottom-right) lie in a corner of the card. Items fill column by column.
    fn card_corners(&self, k: usize) -> [bool; 4] {
        let (row, column) = (k % self.rows, k / self.rows);
        let (first, last) = (column == 0, column + 1 == self.columns());
        let (top, bottom) = (row == 0, row + 1 == self.rows);
        [top && first, top && last, bottom && first, bottom && last]
    }

    /// Where each item is, for routing taps (and tests).
    pub fn item_rects(&self, theme: &Theme) -> Vec<Rect> {
        (0..self.items.len()).map(|k| self.item_rect(k, theme)).collect()
    }

    /// Where item `k` is.
    fn item_rect(&self, k: usize, theme: &Theme) -> Rect {
        if self.adaptive.is_some() {
            return self.book_item_rect(k);
        }
        if self.reference {
            let inset = if self.library_sort {
                theme.px(16.)
            } else if self.home_progress {
                theme.px(1.5)
            } else {
                theme.hairline
            };
            let columns = if self.library_sort { 1 } else { self.columns() };
            let width = (self.rect.w - 2 * inset) / columns as i32;
            return Rect::new(
                self.rect.x + inset + (k / self.rows) as i32 * width,
                self.rect.y
                    + theme.px(if self.library_sort {
                        51.
                    } else if self.home_progress {
                        1.5
                    } else {
                        1.
                    })
                    + (k % self.rows) as i32 * self.row_h,
                width,
                self.row_h,
            );
        }
        let width = (self.rect.w - 2 * theme.border) / self.columns() as i32;
        Rect::new(
            self.rect.x + theme.border + (k / self.rows) as i32 * width,
            self.rect.y + theme.mm(1.0) + (k % self.rows) as i32 * self.row_h,
            width,
            self.row_h,
        )
    }

    /// The segmented control's rect, if the menu has a choice.
    pub fn choice_rect(&self) -> Option<Rect> {
        self.choice.as_ref().map(|c| c.control.rect())
    }

    pub fn on_gesture(&mut self, g: &Gesture, theme: &Theme) -> Option<MenuEvent> {
        if self.adaptive.is_some() {
            return self.book_gesture(g);
        }
        if let Gesture::Down(p) = *g {
            self.outside = !self.rect.contains(p);
            self.pressed = (0..self.items.len()).find(|&k| self.item_rect(k, theme).contains(p));
            if let Some(choice) = &mut self.choice {
                choice.touched = choice.rect.contains(p);
            }
        }
        if self.outside {
            // Cancellation and swipes are consumed by the owner, never a choice
            // or an implicit outside tap. The whole sequence stays at this layer.
            let dismissed = matches!(g, Gesture::Tap(p) if !self.rect.contains(*p));
            if g.ends_touch() {
                self.outside = false;
            }
            return dismissed.then_some(MenuEvent::Dismissed);
        }
        if let Some(choice) = self.choice.as_mut().filter(|c| c.touched) {
            choice.touched = !g.ends_touch();
            if self.home_progress {
                return choice.control.tapped(g).map(|i| {
                    choice.control.selected = i;
                    MenuEvent::Switched(i)
                });
            }
            return choice.control.on_gesture(g).map(MenuEvent::Switched);
        }
        let i = self.pressed?;
        if !self.enabled[i] {
            if g.ends_touch() {
                self.pressed = None;
            }
            return None;
        }
        let event = match self.press.on_gesture(g, self.item_rect(i, theme)) {
            Some(PressEvent::Tap | PressEvent::LongPressEnd) => Some(MenuEvent::Chosen(i)),
            _ => None,
        };
        if !self.press.is_down() {
            self.pressed = None;
        }
        event
    }

    pub fn draw_adaptive(&mut self, cx: &mut DrawCx) {
        if self.adaptive.is_some() {
            self.draw_book(cx);
        } else {
            self.draw(cx);
        }
    }
    pub fn draw(&self, cx: &mut DrawCx) {
        if self.reference {
            let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(cx.bounds()));
            cx.fill(self.rect, PAPER);
            cx.canvas.stroke_rounded_rect(
                self.rect,
                if self.browse_picker { t.px_f32(3.) } else { 0. },
                t.hairline as f32,
                if self.browse_picker { INK } else { crate::ui::theme::DIVIDER },
            );
            if self.library_sort {
                cx.line(
                    "Sort & view",
                    t.text(crate::ui::theme::TypeRole::ScreenTitle).size(t.px_f32(19.)),
                    Rect::new(self.rect.x + t.px(16.), self.rect.y + t.px(18.), self.rect.w - t.px(32.), t.px(23.)),
                    HAlign::Left,
                );
            }
            for (k, (icon, label)) in self.items.iter().enumerate() {
                let r = self.item_rect(k, &t);
                if k > 0 && !self.home_progress {
                    cx.fill(
                        Rect::new(
                            r.x + if self.browse_picker || self.library_sort { 0 } else { t.px(16.) },
                            r.y,
                            r.w - if self.browse_picker || self.library_sort { 0 } else { t.px(32.) },
                            t.hairline,
                        ),
                        crate::ui::theme::RULE,
                    );
                }
                let selected = self.checked == Some(k);
                let (bg, fg) = crate::ui::theme::selection_colors(selected, self.enabled[k]);
                cx.fill(
                    r,
                    if !selected && self.pressed == Some(k) && self.press.is_down() {
                        crate::ui::theme::ROW
                    } else {
                        bg
                    },
                );
                if self.checked == Some(k) {
                    if self.library_sort {
                        cx.fill(Rect::new(r.x, r.y, t.px(3.), r.h), INK);
                    } else {
                        cx.icon(Icon::Check, Rect::new(r.right() - t.px(28.), r.y, t.px(16.), r.h), t.px(14.), fg);
                    }
                }
                if k == 0
                    && let Some(name) = &self.scope_name
                {
                    let inner = r.inset_xy(t.px(12.), 0);
                    cx.line(
                        label,
                        t.text(crate::ui::theme::TypeRole::Label).gray(fg),
                        Rect { y: inner.y + t.px(6.), h: t.px(20.), ..inner },
                        HAlign::Left,
                    );
                    cx.line(
                        name,
                        t.text(crate::ui::theme::TypeRole::Metadata).size(t.px_f32(10.)).gray(if selected {
                            PAPER
                        } else {
                            crate::ui::theme::SECONDARY
                        }),
                        Rect { y: inner.y + t.px(26.), h: t.px(28.), w: inner.w - t.px(24.), ..inner },
                        HAlign::Left,
                    );
                    continue;
                }
                let label_rect = if self.reference_icons {
                    if let Some(icon) = icon {
                        cx.icon(*icon, Rect::new(r.x + t.px(16.), r.y, t.px(16.), r.h), t.px(16.), fg);
                    }
                    Rect::new(r.x + t.px(40.), r.y, r.w - t.px(68.), r.h)
                } else {
                    r.inset_xy(t.px(if self.library_sort || self.browse_picker { 12. } else { 16. }), 0)
                };
                cx.line(
                    label,
                    t.text(crate::ui::theme::TypeRole::Label)
                        .size(t.px_f32(if self.library_sort { 13. } else { 12. }))
                        .weight(if self.checked == Some(k) {
                            crate::gfx::Weight::SemiBold
                        } else {
                            crate::gfx::Weight::Regular
                        })
                        .gray(fg),
                    label_rect,
                    HAlign::Left,
                );
            }
            if let Some(choice) = &self.choice {
                if self.home_progress {
                    choice.control.draw_joined_in_popup(cx);
                    cx.hline(choice.rect.y, choice.rect.x, choice.rect.right(), t.hairline, INK);
                } else {
                    choice.control.draw_joined(cx);
                }
            }
            // Draw last so selected and pressed rows cannot cover an edge.
            // Sort & view is a docked sheet and keeps its existing treatment.
            if !self.library_sort {
                cx.popup_border(self.rect, if self.browse_picker { t.px_f32(3.) } else { 0. });
            }
            return;
        }
        let t = cx.theme;
        let r = self.rect;
        cx.canvas.fill_rounded_rect(r.moved(t.mm(1.0), t.mm(1.0)), t.radius_sheet, cx.shadow_gray());
        cx.canvas.fill_rounded_rect(r, t.radius_sheet, PAPER);
        cx.canvas.stroke_rounded_rect(r, t.radius_sheet, t.border as f32, INK);
        for (k, item) in self.items.iter().enumerate() {
            let ir = self.item_rect(k, t);
            let fg = if !self.enabled[k] {
                crate::ui::theme::INK3
            } else if self.checked == Some(k) || self.pressed == Some(k) && self.press.is_down() {
                // Round only the corners that sit in a corner of the card.
                cx.canvas.fill_rounded_rect(ir, t.radius_sheet - t.border as f32, INK_FILL);
                let [top_left, top_right, bottom_left, bottom_right] = self.card_corners(k);
                let c = (t.radius_sheet.ceil() as i32).min(ir.w / 2).min(ir.h / 2);
                for (rounded, x, y) in [
                    (top_left, ir.x, ir.y),
                    (top_right, ir.right() - c, ir.y),
                    (bottom_left, ir.x, ir.bottom() - c),
                    (bottom_right, ir.right() - c, ir.bottom() - c),
                ] {
                    if !rounded {
                        cx.fill(Rect::new(x, y, c, c), INK_FILL);
                    }
                }
                cx.hint(ir, RefreshMode::Fast);
                PAPER
            } else {
                INK
            };
            let mut text_x = ir.x + t.mm(4.0) - t.border;
            if let Some(icon) = item.0 {
                cx.icon(icon, Rect::new(text_x, ir.y, t.icon_small, ir.h), t.icon_small, fg);
                text_x += t.icon_small + t.mm(3.0);
            }
            let mut right = ir.right() - t.mm(3.0);
            if self.checked == Some(k) {
                cx.icon(Icon::Check, Rect::new(right - t.icon_small, ir.y, t.icon_small, ir.h), t.icon_small, fg);
                right -= t.icon_small + t.mm(2.0);
            }
            let text = Rect::new(text_x, ir.y, right - text_x, ir.h);
            cx.line(&item.1, t.body.gray(fg), text, HAlign::Left);
        }
        if let Some(choice) = &self.choice {
            let c = choice.rect;
            cx.hline(c.y, c.x, c.right(), t.hairline, crate::ui::theme::LINE);
            let label = Rect::new(c.x + t.mm(4.0) - t.border, c.y, choice.control.rect().x - c.x, c.h);
            cx.line(&choice.label, t.body, label, HAlign::Left);
            choice.control.draw(cx);
        }
        cx.popup_border(r, t.radius_sheet);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_qa_grouped_progress_preserves_six_combinations_targets_and_dismissal() {
        for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
            let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
            for mode in 0..3 {
                for chapter in [false, true] {
                    let anchor = Rect::new(screen.w / 2, t.px(60.), t.px(120.), t.px(44.));
                    let mut menu = PopupMenu::home_progress(anchor, screen, &t, mode, chapter);
                    assert_eq!(menu.checked, Some(mode));
                    assert_eq!(menu.choice.as_ref().unwrap().control.selected, usize::from(!chapter));
                    assert_eq!(menu.items.len(), 3);
                    assert!(screen.contains_rect(&menu.rect()));
                    assert!(menu.rect().intersect(&anchor).is_none(), "prefer an adjacent placement when it fits");
                    for (i, r) in menu.item_rects(&t).into_iter().enumerate() {
                        assert!(r.h >= t.px(44.) && menu.rect().contains_rect(&r));
                        menu.on_gesture(&Gesture::Down(r.center()), &t);
                        assert_eq!(menu.on_gesture(&Gesture::Tap(r.center()), &t), Some(MenuEvent::Chosen(i)));
                    }
                    let scope = menu.choice_rect().unwrap();
                    assert!(scope.h >= t.px(44.) && menu.rect().contains_rect(&scope));
                    let opposite = 1 - usize::from(!chapter);
                    let p = Point::new(scope.x + (2 * opposite as i32 + 1) * scope.w / 4, scope.center().y);
                    menu.on_gesture(&Gesture::Down(p), &t);
                    assert_eq!(menu.on_gesture(&Gesture::Tap(p), &t), Some(MenuEvent::Switched(opposite)));
                    let p = Point::new(screen.x + 1, screen.y + 1);
                    menu.on_gesture(&Gesture::Down(p), &t);
                    assert_eq!(menu.on_gesture(&Gesture::Tap(p), &t), Some(MenuEvent::Dismissed));
                }
            }
        }
    }

    #[test]
    fn physical_qa_all_floating_menu_edges_stay_black_inside_viewport() {
        use crate::gfx::{Canvas, IconRenderer, TextRenderer};
        for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
            let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
            for anchor in [Rect::new(0, 0, 151, 151), Rect::new(screen.w - 151, screen.h - 151, 151, 151)] {
                let items = vec![(None, "Option".into()); 3];
                let mut plain = PopupMenu::reference(items.clone(), anchor, screen, &t);
                plain.set_checked(Some(0));
                let menus = [
                    PopupMenu::open(items, anchor.center(), screen, &t),
                    PopupMenu::home_progress(anchor, screen, &t, 2, true),
                    PopupMenu::reference(vec![(None, "Action".into()); 6], anchor, screen, &t)
                        .with_reference_icons(screen, &t),
                    plain,
                ];
                for menu in menus {
                    assert!(screen.contains_rect(&menu.rect()));
                    let (mut canvas, mut text, mut icons, mut hints) = (
                        Canvas::new(screen.w as u32, screen.h as u32),
                        TextRenderer::new(),
                        IconRenderer::default(),
                        vec![],
                    );
                    menu.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
                    let r = menu.rect();
                    for p in [
                        Point::new(r.x + 1, r.center().y),
                        Point::new(r.right() - 2, r.center().y),
                        Point::new(r.center().x, r.y + 1),
                        Point::new(r.center().x, r.bottom() - 2),
                    ] {
                        assert_eq!(canvas.gray_data()[(p.y * screen.w + p.x) as usize], INK, "edge at {p:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn owner_layout_progress_uses_one_outer_border_and_two_scope_dividers() {
        use crate::gfx::{Canvas, IconRenderer, TextRenderer};
        let screen = Rect::new(0, 0, 1236, 1648);
        let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        for chapter in [false, true] {
            let menu = PopupMenu::home_progress(Rect::new(600, 200, 200, 151), screen, &t, 0, chapter);
            let (mut canvas, mut text, mut icons, mut hints) =
                (Canvas::new(1236, 1648), TextRenderer::new(), IconRenderer::default(), vec![]);
            menu.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
            let pixel = |x: i32, y: i32| canvas.gray_data()[(y * screen.w + x) as usize];
            let scope = menu.choice_rect().unwrap();
            let white = if chapter { scope.x + 3 * scope.w / 4 } else { scope.x + scope.w / 4 };
            assert_eq!(pixel(white, scope.bottom() - 2), PAPER, "no inner bottom border");
            assert_eq!(
                pixel(if chapter { scope.right() - 2 } else { scope.x + 1 }, scope.center().y),
                PAPER,
                "no inner side border"
            );
            assert_eq!(pixel(white, scope.y), INK, "one horizontal divider");
            assert_eq!(pixel(scope.center().x, scope.y + scope.h / 4), INK, "one vertical divider");
            let rows = menu.item_rects(&t);
            assert_eq!(pixel(rows[2].x + t.px(20.), rows[2].y), PAPER, "no divider between display options");
            assert_eq!(scope.y, rows[2].bottom(), "no heading gap");
            assert!(menu.rect.h < t.px(185.));
        }
    }

    fn menu(theme: &Theme) -> PopupMenu {
        let items = vec![(Some(Icon::BookOpen), "Open".into()), (None, "Details".into())];
        PopupMenu::open(items, Point::new(600, 400), Rect::new(0, 0, 1272, 1696), theme)
    }

    #[test]
    fn six_and_eight_actions_keep_touch_targets_and_route_both_columns() {
        for (w, h, dpi) in [(1272, 1696, 300), (1696, 1272, 300), (600, 800, 167), (800, 600, 167)] {
            let t = Theme::for_dpi(dpi);
            let area = Rect::new(0, t.top_bar, w, h - t.top_bar);
            for n in [6, 8] {
                let mut menu = PopupMenu::open(vec![(None, "Action".into()); n], area.center(), area, &t);
                assert!(menu.row_h >= t.target, "{w}x{h}: {} < {}", menu.row_h, t.target);
                assert!(menu.rect().y >= area.y && menu.rect().bottom() <= area.bottom() - t.margin);
                for (i, rect) in menu.item_rects(&t).into_iter().enumerate() {
                    assert!(rect.w >= t.target);
                    let p = rect.center();
                    menu.on_gesture(&Gesture::Down(p), &t);
                    assert_eq!(menu.on_gesture(&Gesture::Tap(p), &t), Some(MenuEvent::Chosen(i)));
                    menu.set_enabled(i, false);
                    menu.on_gesture(&Gesture::Down(p), &t);
                    assert_eq!(menu.on_gesture(&Gesture::Tap(p), &t), None);
                }
            }
        }
    }

    #[test]
    fn pressed_items_round_only_the_cards_corners() {
        let t = Theme::for_dpi(300);
        let mut menu =
            PopupMenu::open(vec![(None, "Action".into()); 3], Point::new(600, 400), Rect::new(0, 0, 1272, 1696), &t);
        assert_eq!(menu.card_corners(0), [true, true, false, false]);
        assert_eq!(menu.card_corners(1), [false; 4]);
        assert_eq!(menu.card_corners(2), [false, false, true, true]);
        // Two columns of four: corners go to the outer items of each column.
        menu.items = vec![(None, "Action".into()); 8];
        menu.rows = 4;
        let corners: Vec<_> = (0..8).map(|k| menu.card_corners(k)).collect();
        assert_eq!(corners[0], [true, false, false, false]);
        assert_eq!(corners[3], [false, false, true, false]);
        assert_eq!(corners[4], [false, true, false, false]);
        assert_eq!(corners[7], [false, false, false, true]);
        assert!([1, 2, 5, 6].iter().all(|&k| corners[k] == [false; 4]));
        // A shorter last column leaves the bottom-right corner empty.
        menu.items.pop();
        assert_eq!(menu.card_corners(6), [false; 4]);
    }

    #[test]
    fn choose_an_item() {
        let theme = Theme::for_dpi(300);
        let mut m = menu(&theme);
        let second = m.item_rects(&theme)[1].center();
        m.on_gesture(&Gesture::Down(second), &theme);
        assert_eq!(m.on_gesture(&Gesture::Tap(second), &theme), Some(MenuEvent::Chosen(1)));
    }

    #[test]
    fn a_choice_under_the_items_switches_without_choosing_an_item() {
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1272, 1696);
        let items = vec![(None, "A".to_string()); 3];
        let choice = Segmented::texts(&["Tiles", "List"], 0);
        let mut m = PopupMenu::open_with_choice(
            items,
            Point::new(600, 400),
            screen,
            &t,
            t.mm(6.0),
            Some(("View".into(), choice)),
        );
        let control = m.choice_rect().unwrap();
        let last = m.item_rects(&t)[2];
        assert!(control.y >= last.bottom() && control.bottom() <= m.rect().bottom(), "under the items, in the card");
        let list = Point::new(control.right() - control.w / 4, control.center().y);
        m.on_gesture(&Gesture::Down(list), &t);
        assert_eq!(m.on_gesture(&Gesture::Tap(list), &t), Some(MenuEvent::Switched(1)));
        let a = m.item_rects(&t)[0].center();
        m.on_gesture(&Gesture::Down(a), &t);
        assert_eq!(m.on_gesture(&Gesture::Tap(a), &t), Some(MenuEvent::Chosen(0)), "items still choose");
    }

    #[test]
    fn tapping_outside_dismisses() {
        let theme = Theme::for_dpi(300);
        let mut m = menu(&theme);
        let outside = Point::new(10, 10);
        assert_eq!(m.on_gesture(&Gesture::Down(outside), &theme), None);
        assert_eq!(m.on_gesture(&Gesture::Tap(outside), &theme), Some(MenuEvent::Dismissed));
    }

    #[test]
    fn stays_on_screen() {
        let theme = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1272, 1696);
        let items = vec![(None, "A".to_string()); 4];
        let m = PopupMenu::open(items, Point::new(1260, 1650), screen, &theme);
        assert!(m.rect().right() <= screen.right() - theme.margin);
        assert!(m.rect().bottom() < 1650, "opens above the finger when there's no room below");
    }

    #[test]
    fn opens_beside_the_finger_on_a_short_screen() {
        let theme = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1696, 1272);
        let items = vec![(None, "A".to_string()); 5];
        for finger in [Point::new(240, 700), Point::new(1500, 700)] {
            let m = PopupMenu::open(items.clone(), finger, screen, &theme);
            assert!(!m.rect().contains(finger), "the long-pressed book stays visible");
            assert!(m.rect().y >= theme.margin && m.rect().bottom() <= screen.bottom() - theme.margin);
            assert!(m.rect().x >= theme.margin && m.rect().right() <= screen.right() - theme.margin);
        }
    }
}

#[cfg(test)]
mod dismissal_tests {
    use super::*;
    #[test]
    fn outside_swipes_and_cancellation_never_choose_or_dismiss() {
        let t = Theme::for_dpi(167);
        let mut m = PopupMenu::open(vec![(None, "Action".into())], Point::new(300, 400), Rect::new(0, 0, 600, 800), &t);
        let p = Point::new(1, 1);
        for end in [
            Gesture::Cancel(p),
            Gesture::End(p),
            Gesture::Swipe { dir: crate::ui::gesture::Direction::Down, from: p, to: Point::new(1, 100) },
        ] {
            m.on_gesture(&Gesture::Down(p), &t);
            assert_eq!(m.on_gesture(&end, &t), None);
        }
    }
}

#[cfg(test)]
mod batch4_tests {
    use super::*;
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};

    #[test]
    fn floating_containers_share_the_library_outline_without_changing_geometry() {
        let screen = Rect::new(0, 0, 1236, 1648);
        let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        for library in [false, true] {
            let menu = PopupMenu::reference(
                vec![(Some(Icon::Folder), "Choice".into()); 3],
                Rect::new(900, 200, 150, 150),
                screen,
                &t,
            );
            let menu = if library { menu.with_reference_icons(screen, &t) } else { menu };
            let before = (menu.rect(), menu.item_rects(&t));
            let mut canvas = Canvas::new(1236, 1648);
            let (mut text, mut icons, mut hints) = (TextRenderer::new(), IconRenderer::default(), Vec::new());
            menu.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
            let panel = menu.rect();
            let pixel = canvas.gray_data()[(panel.center().y * 1236 + panel.x) as usize];
            assert_eq!(pixel, INK);
            assert_eq!((menu.rect(), menu.item_rects(&t)), before);
        }
    }

    #[test]
    fn quick_action_icons_render_with_selection_contrast_and_all_six_targets_fit() {
        for (w, h) in [(1236, 1648), (1648, 1236)] {
            let screen = Rect::new(0, 0, w, h);
            let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
            let labels = [
                "Library preferences",
                "Show empty folders",
                "Rescan library",
                "Scan diagnostics",
                "Folder path",
                "New folder…",
            ];
            let items = [Icon::Settings, Icon::Folder, Icon::Refresh, Icon::Info, Icon::Folder, Icon::FolderPlus]
                .into_iter()
                .zip(labels)
                .map(|(icon, label)| (Some(icon), label.into()))
                .collect();
            let mut menu =
                PopupMenu::reference(items, Rect::new(w - t.px(44.), h - t.px(44.), t.px(44.), t.px(44.)), screen, &t)
                    .with_reference_icons(screen, &t);
            menu.set_checked(Some(1));
            let mut canvas = Canvas::new(w as u32, h as u32);
            let (mut text, mut icons, mut hints) = (TextRenderer::new(), IconRenderer::default(), Vec::new());
            menu.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
            assert!(screen.contains_rect(&menu.rect));
            assert!(menu.rect.bottom() <= h - t.px(44.));
            for (i, r) in menu.item_rects(&t).into_iter().enumerate() {
                let style = t.text(crate::ui::theme::TypeRole::Label).size(t.px_f32(12.)).weight(if i == 1 {
                    crate::gfx::Weight::SemiBold
                } else {
                    crate::gfx::Weight::Regular
                });
                assert!(
                    text.width(labels[i], style) <= (r.w - t.px(68.)) as f32,
                    "complete label fits beside icon/check"
                );
                let icon = Rect::new(r.x + t.px(16.), r.center().y - t.px(8.), t.px(16.), t.px(16.));
                assert!(menu.rect.contains_rect(&r) && r.h >= t.px(44.));
                let pixels: Vec<_> = (icon.y..icon.bottom())
                    .flat_map(|y| (icon.x..icon.right()).map(move |x| (x, y)))
                    .map(|(x, y)| canvas.gray_data()[(y * w + x) as usize])
                    .collect();
                assert!(pixels.iter().any(|p| if i == 1 { *p == PAPER } else { *p == INK }));
                menu.on_gesture(&Gesture::Down(r.center()), &t);
                assert_eq!(menu.on_gesture(&Gesture::Tap(r.center()), &t), Some(MenuEvent::Chosen(i)));
            }
        }
    }
}

#[cfg(test)]
mod batch2_tests {
    use super::*;
    #[test]
    fn floating_reference_dropdowns_keep_all_rows_above_the_footer() {
        for (w, h) in [(360, 480), (480, 360), (1236, 1648), (1648, 1236)] {
            let screen = Rect::new(0, 0, w, h);
            let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
            for count in [2, 6, 12] {
                for anchor in [Rect::new(0, 0, 44, 44), Rect::new(w - 44, h - 44, 44, 44)] {
                    let mut menu = PopupMenu::reference(vec![(None, "Choice".into()); count], anchor, screen, &t);
                    assert!(screen.contains_rect(&menu.rect));
                    assert!(menu.rect.y >= screen.y + t.px(44.));
                    assert!(menu.rect.bottom() <= screen.bottom() - t.px(44.));
                    for (i, r) in menu.item_rects(&t).into_iter().enumerate() {
                        assert!(menu.rect.contains_rect(&r));
                        assert!(r.h >= t.px(44.) && r.w >= t.px(44.));
                        let p = r.center();
                        menu.on_gesture(&Gesture::Down(p), &t);
                        assert_eq!(menu.on_gesture(&Gesture::Tap(p), &t), Some(MenuEvent::Chosen(i)));
                    }
                }
            }
        }
    }
    #[test]
    fn long_legacy_dropdown_retains_targets_instead_of_compressing_rows() {
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1648, 1236);
        let mut menu = PopupMenu::open(vec![(None, "Choice".into()); 24], screen.center(), screen, &t);
        assert!(screen.contains_rect(&menu.rect));
        for (i, r) in menu.item_rects(&t).into_iter().enumerate() {
            assert!(menu.rect.contains_rect(&r));
            assert!(r.h >= t.target && r.w >= t.target);
            menu.on_gesture(&Gesture::Down(r.center()), &t);
            assert_eq!(menu.on_gesture(&Gesture::Tap(r.center()), &t), Some(MenuEvent::Chosen(i)));
        }
    }
}
