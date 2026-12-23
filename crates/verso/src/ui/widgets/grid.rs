//! A paged grid of cells (book covers). The screen draws each cell; the grid
//! does the layout, paging and touch handling.

use crate::geom::{Point, Rect};
use crate::ui::gesture::Gesture;
use crate::ui::layout::Paging;
use crate::ui::widget::{DrawCx, Press, PressEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridEvent {
    Tapped(usize),
    LongPressed(usize),
}

pub struct Grid {
    pub count: usize,
    pub page: usize,
    cols: usize,
    rows: usize,
    rect: Rect,
    gap_x: i32,
    gap_y: i32,
    pressed: Option<usize>,
    press: Press,
}

impl Grid {
    pub fn new(count: usize, cols: usize, rows: usize) -> Self {
        Self {
            count,
            page: 0,
            cols: cols.max(1),
            rows: rows.max(1),
            rect: Rect::default(),
            gap_x: 0,
            gap_y: 0,
            pressed: None,
            press: Press::default(),
        }
    }

    pub fn place(&mut self, rect: Rect, gap_x: i32, gap_y: i32) {
        self.rect = rect;
        self.gap_x = gap_x;
        self.gap_y = gap_y;
        self.page = self.paging().clamp(self.page);
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn dimensions(&self) -> (usize, usize) {
        (self.cols, self.rows)
    }

    pub fn paging(&self) -> Paging {
        Paging::new(self.count, self.cols * self.rows)
    }

    /// Deliberate layout change, measured from complete content/target minima.
    /// Returns false and exposes no cells when even one complete item cannot fit.
    pub fn place_measured(&mut self, rect: Rect, min_w: i32, min_h: i32, gap_x: i32, gap_y: i32) -> bool {
        let anchor = self.paging().range(self.page).start;
        let cols = crate::ui::layout::whole_capacity(rect.w, min_w, gap_x);
        let rows = crate::ui::layout::whole_capacity(rect.h, min_h, gap_y);
        self.cols = cols.max(1);
        self.rows = rows.max(1);
        self.place(if cols == 0 || rows == 0 { Rect::default() } else { rect }, gap_x, gap_y);
        self.page = self.paging().page_of(anchor);
        self.press = Press::default();
        self.pressed = None;
        cols > 0 && rows > 0
    }

    /// The cells on `page`: (item index, rect).
    pub fn cells_for_page(&self, page: usize) -> Vec<(usize, Rect)> {
        self.page_cells(page).collect()
    }

    /// The cells on the current page: (item index, rect).
    pub fn cells(&self) -> Vec<(usize, Rect)> {
        self.cells_for_page(self.page)
    }

    fn page_cells(&self, page: usize) -> impl Iterator<Item = (usize, Rect)> + '_ {
        let range = self.paging().range(page);
        range.clone().filter(|_| !self.rect.is_empty()).map(move |i| (i, self.slot(i - range.start)))
    }

    fn slot(&self, slot: usize) -> Rect {
        self.rect.grid_cell(self.cols, self.rows, self.gap_x, self.gap_y, slot)
    }

    /// Item `i`'s cell, if it is on the current page.
    pub fn cell_rect(&self, i: usize) -> Option<Rect> {
        let range = self.paging().range(self.page);
        (!self.rect.is_empty() && range.contains(&i)).then(|| self.slot(i - range.start))
    }

    /// The uniform base cell size `(width, height)`, ignoring 1 px remainder
    /// pixels distributed to the first columns/rows so every tile on a page
    /// shares one exact cover size.
    pub fn base_cell_size(&self) -> (i32, i32) {
        let w = (self.rect.w - self.gap_x * (self.cols as i32 - 1)).max(0) / self.cols as i32;
        let h = (self.rect.h - self.gap_y * (self.rows as i32 - 1)).max(0) / self.rows as i32;
        (w, h)
    }

    fn cell_at(&self, p: Point) -> Option<usize> {
        self.page_cells(self.page).find(|(_, r)| r.contains(p)).map(|(i, _)| i)
    }

    /// The item a finger is on, if any (draw it pressed).
    pub fn pressed(&self) -> Option<usize> {
        self.pressed.filter(|_| self.press.is_down())
    }

    pub fn on_gesture(&mut self, g: &Gesture) -> Option<GridEvent> {
        if let Gesture::Down(p) = *g {
            self.pressed = self.cell_at(p);
        }
        let i = self.pressed?;
        let area = self.cell_rect(i).unwrap_or_default();
        let event = match self.press.on_gesture(g, area) {
            Some(PressEvent::Tap) => Some(GridEvent::Tapped(i)),
            Some(PressEvent::LongPress) => Some(GridEvent::LongPressed(i)),
            _ => None,
        };
        if !self.press.is_down() {
            self.pressed = None;
        }
        event
    }

    /// Calls `cell(cx, index, rect, pressed)` for each cell on the page.
    pub fn draw(&self, cx: &mut DrawCx, mut cell: impl FnMut(&mut DrawCx, usize, Rect, bool)) {
        let pressed = self.pressed();
        for (i, r) in self.page_cells(self.page) {
            cell(cx, i, r, pressed == Some(i));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_and_hits() {
        let mut g = Grid::new(11, 4, 2);
        g.place(Rect::new(0, 0, 400, 200), 0, 0);
        assert_eq!(g.paging().pages(), 2);
        g.page = 1;
        assert_eq!(g.cells().len(), 3);
        let p = Point::new(150, 50); // second cell → item 9
        g.on_gesture(&Gesture::Down(p));
        assert_eq!(g.pressed(), Some(9));
        assert_eq!(g.on_gesture(&Gesture::Tap(p)), Some(GridEvent::Tapped(9)));
        assert_eq!(g.pressed(), None);
        let empty = Point::new(350, 150);
        g.on_gesture(&Gesture::Down(empty));
        assert_eq!(g.on_gesture(&Gesture::Tap(empty)), None);
    }

    #[test]
    fn cell_rect_equals_cells() {
        // Uneven sizes and gaps, so leftover pixels go to the first cells.
        let mut g = Grid::new(11, 3, 2);
        g.place(Rect::new(7, 9, 403, 211), 5, 3);
        for page in 0..2 {
            g.page = page;
            let cells = g.cells();
            for (i, r) in &cells {
                assert_eq!(g.cell_rect(*i), Some(*r), "item {i}");
            }
            let on_page = |i: &usize| cells.iter().any(|(j, _)| j == i);
            assert!((0..12).filter(|i| !on_page(i)).all(|i| g.cell_rect(i).is_none()), "page {page}");
        }
        assert_eq!(g.cells_for_page(0).iter().map(|(_, r)| *r).collect::<Vec<_>>(), g.rect.grid(3, 2, 5, 3));
    }
}

#[cfg(test)]
mod measured_tests {
    use super::*;
    #[test]
    fn measured_capacity_preserves_context_and_never_exposes_partial_cells() {
        let mut g = Grid::new(20, 1, 1);
        assert!(g.place_measured(Rect::new(0, 0, 310, 210), 100, 100, 5, 10));
        assert_eq!(g.paging().per_page, 6);
        g.page = 1;
        assert!(g.place_measured(Rect::new(0, 0, 210, 310), 100, 100, 10, 5));
        assert!(g.paging().range(g.page).contains(&6));
        assert!(!g.place_measured(Rect::new(0, 0, 99, 210), 100, 100, 5, 10));
        assert!(g.cells().is_empty());
        assert!(g.cell_rect(0).is_none());
    }
}
