//! Layout helpers: cutting rectangles into rows, columns and grids, and the
//! arithmetic for splitting long content into pages (there's no scrolling).

use std::ops::Range;

use crate::geom::Rect;

impl Rect {
    /// Splits off a strip of height `h` from the top: (strip, rest).
    pub fn split_top(&self, h: i32) -> (Rect, Rect) {
        let h = h.clamp(0, self.h);
        (Rect::new(self.x, self.y, self.w, h), Rect::new(self.x, self.y + h, self.w, self.h - h))
    }

    /// Splits off a strip of height `h` from the bottom: (strip, rest).
    pub fn split_bottom(&self, h: i32) -> (Rect, Rect) {
        let h = h.clamp(0, self.h);
        (Rect::new(self.x, self.bottom() - h, self.w, h), Rect::new(self.x, self.y, self.w, self.h - h))
    }

    /// Splits off a strip of width `w` from the left: (strip, rest).
    pub fn split_left(&self, w: i32) -> (Rect, Rect) {
        let w = w.clamp(0, self.w);
        (Rect::new(self.x, self.y, w, self.h), Rect::new(self.x + w, self.y, self.w - w, self.h))
    }

    /// Splits off a strip of width `w` from the right: (strip, rest).
    pub fn split_right(&self, w: i32) -> (Rect, Rect) {
        let w = w.clamp(0, self.w);
        (Rect::new(self.right() - w, self.y, w, self.h), Rect::new(self.x, self.y, self.w - w, self.h))
    }

    /// Shrinks by `dx` on the left and right and `dy` on the top and bottom.
    pub fn inset_xy(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w - 2 * dx, self.h - 2 * dy)
    }

    /// A `w` × `h` rectangle centred in this one.
    pub fn center_box(&self, w: i32, h: i32) -> Rect {
        Rect::centered(self.center(), w, h)
    }

    /// Grows around the centre to at least `w` × `h`. Used for touch targets.
    pub fn at_least(&self, w: i32, h: i32) -> Rect {
        let (nw, nh) = (self.w.max(w), self.h.max(h));
        Rect::new(self.x - (nw - self.w) / 2, self.y - (nh - self.h) / 2, nw, nh)
    }

    /// The smallest rectangle containing both.
    pub fn union(&self, other: &Rect) -> Rect {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Rect::new(x, y, self.right().max(other.right()) - x, self.bottom().max(other.bottom()) - y)
    }

    pub fn moved(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    /// `n` equal columns with `gap` between them. Leftover pixels go to the
    /// first columns, so the columns exactly fill the width.
    pub fn columns(&self, n: usize, gap: i32) -> Vec<Rect> {
        (0..n).map(|i| self.column(n, gap, i)).collect()
    }

    /// Column `i` of [`columns`](Self::columns), without the others.
    pub fn column(&self, n: usize, gap: i32, i: usize) -> Rect {
        let (x, w) = span(self.x, self.w, n, gap, i);
        Rect::new(x, self.y, w, self.h)
    }

    /// `n` equal rows with `gap` between them.
    pub fn rows(&self, n: usize, gap: i32) -> Vec<Rect> {
        (0..n)
            .map(|i| {
                let (y, h) = span(self.y, self.h, n, gap, i);
                Rect::new(self.x, y, self.w, h)
            })
            .collect()
    }

    /// A `cols` × `rows` grid of cells, row by row.
    #[cfg(test)]
    pub fn grid(&self, cols: usize, rows: usize, gap_x: i32, gap_y: i32) -> Vec<Rect> {
        (0..cols * rows).map(|i| self.grid_cell(cols, rows, gap_x, gap_y, i)).collect()
    }

    /// Cell `i` of [`grid`](Self::grid), without the others.
    pub fn grid_cell(&self, cols: usize, rows: usize, gap_x: i32, gap_y: i32, i: usize) -> Rect {
        let (x, w) = span(self.x, self.w, cols, gap_x, i % cols.max(1));
        let (y, h) = span(self.y, self.h, rows, gap_y, i / cols.max(1));
        Rect::new(x, y, w, h)
    }
}

/// Span `i` of `n` equal spans with `gap` between them, filling `len`
/// from `start`: (position, size). Leftover pixels go to the first spans.
fn span(start: i32, len: i32, n: usize, gap: i32, i: usize) -> (i32, i32) {
    let (n, i) = (n.max(1) as i32, i as i32);
    let free = (len - gap * (n - 1)).max(0);
    let (base, extra) = (free / n, free % n);
    (start + i * (base + gap) + i.min(extra), base + i32::from(i < extra))
}

/// Uniform transform of the frozen 360×480 / 480×360 design. Pixel edges
/// round from their canonical positions, avoiding accumulated pitch errors.
/// Other aspect ratios fit inside the viewport without stretching or inventing
/// another layout; the unused bands are explicit diagnostic evidence.
#[derive(Clone, Copy, Debug)]
pub struct ReferenceViewport {
    pub logical_width: i32,
    pub logical_height: i32,
    pub scale: f32,
    origin_x: f32,
    origin_y: f32,
}

impl ReferenceViewport {
    pub fn new(bounds: Rect) -> Self {
        let (w, h) = if bounds.w > bounds.h { (480, 360) } else { (360, 480) };
        let scale = (bounds.w as f32 / w as f32).min(bounds.h as f32 / h as f32);
        Self {
            logical_width: w,
            logical_height: h,
            scale,
            origin_x: bounds.x as f32 + (bounds.w as f32 - w as f32 * scale) / 2.0,
            origin_y: bounds.y as f32 + (bounds.h as f32 - h as f32 * scale) / 2.0,
        }
    }

    /// Drawer content keeps uniform scaling, flush with its opening edge.
    pub fn top_or_right(bounds: Rect) -> Self {
        let mut v = Self::new(bounds);
        if bounds.w > bounds.h {
            v.origin_x = bounds.right() as f32 - v.logical_width as f32 * v.scale;
        } else {
            v.origin_y = bounds.y as f32;
        }
        v
    }

    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let left = (self.origin_x + x * self.scale).round() as i32;
        let top = (self.origin_y + y * self.scale).round() as i32;
        let right = (self.origin_x + (x + w) * self.scale).round() as i32;
        let bottom = (self.origin_y + (y + h) * self.scale).round() as i32;
        Rect::new(left, top, right - left, bottom - top)
    }
}

/// Number of complete items that fit an axis. Zero means the host must
/// choose another composition; never draw a partial item to fill the space.
pub fn whole_capacity(available: i32, item: i32, gap: i32) -> usize {
    if item <= 0 || gap < 0 || available < item {
        return 0;
    }
    ((available as i64 + gap as i64) / (item as i64 + gap as i64)) as usize
}

/// Physical width cap, anchored to the trailing edge or centered by the host.
pub fn bounded_panel(parent: Rect, max_width: i32, trailing: bool) -> Rect {
    let w = parent.w.min(max_width.max(0));
    Rect::new(if trailing { parent.right() - w } else { parent.center().x - w / 2 }, parent.y, w, parent.h)
}

/// Reserve adjustment and functional-footer space before measuring content.
/// Opening a child/pager must reuse this reservation, not recompute capacity.
pub fn adjustment_zones(parent: Rect, row_h: i32, footer_h: i32) -> Option<(Rect, Rect, Rect)> {
    if row_h <= 0 || footer_h < 0 || parent.h < row_h + footer_h {
        return None;
    }
    let (footer, rest) = parent.split_bottom(footer_h);
    let (adjustment, content) = rest.split_bottom(row_h);
    Some((content, adjustment, footer))
}

/// Greedy whole-group pages from measured heights. Oversized groups are
/// rejected so their owner can split at whole-item boundaries and repeat a
/// heading; this helper never clips a group or silently scales its contents.
pub fn group_pages(heights: &[i32], available: i32, gap: i32) -> Option<Vec<Range<usize>>> {
    if gap < 0 || heights.iter().any(|h| *h <= 0 || *h > available) {
        return None;
    }
    let mut pages = Vec::new();
    let (mut start, mut used) = (0, 0i64);
    for (i, h) in heights.iter().enumerate() {
        let needed = *h as i64 + if i == start { 0 } else { gap as i64 };
        if used + needed > available as i64 {
            pages.push(start..i);
            start = i;
            used = *h as i64;
        } else {
            used += needed;
        }
    }
    if start < heights.len() {
        pages.push(start..heights.len());
    }
    Some(pages)
}

/// Splitting a list of `items` into pages of `per_page`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paging {
    pub items: usize,
    pub per_page: usize,
}

impl Paging {
    pub fn new(items: usize, per_page: usize) -> Self {
        Self { items, per_page: per_page.max(1) }
    }

    /// Number of pages; an empty list still has one (empty) page.
    pub fn pages(&self) -> usize {
        self.items.div_ceil(self.per_page).max(1)
    }

    /// The items shown on `page` (0-based).
    pub fn range(&self, page: usize) -> Range<usize> {
        let start = (page * self.per_page).min(self.items);
        start..(start + self.per_page).min(self.items)
    }

    /// The page that shows item `index`.
    pub fn page_of(&self, index: usize) -> usize {
        (index / self.per_page).min(self.pages() - 1)
    }

    pub fn clamp(&self, page: usize) -> usize {
        page.min(self.pages() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits() {
        let r = Rect::new(10, 20, 100, 200);
        assert_eq!(r.split_top(30), (Rect::new(10, 20, 100, 30), Rect::new(10, 50, 100, 170)));
        assert_eq!(r.split_bottom(30), (Rect::new(10, 190, 100, 30), Rect::new(10, 20, 100, 170)));
        assert_eq!(r.split_left(40), (Rect::new(10, 20, 40, 200), Rect::new(50, 20, 60, 200)));
        assert_eq!(r.split_right(40), (Rect::new(70, 20, 40, 200), Rect::new(10, 20, 60, 200)));
        // Asking for more than there is takes everything.
        assert_eq!(r.split_top(500).0, r);
        assert!(r.split_top(500).1.is_empty());
    }

    #[test]
    fn columns_fill_the_width_exactly() {
        let cols = Rect::new(0, 0, 103, 10).columns(4, 5);
        assert_eq!(cols.len(), 4);
        assert_eq!(cols[0].x, 0);
        assert_eq!(cols[3].right(), 103);
        let widths: Vec<i32> = cols.iter().map(|c| c.w).collect();
        assert_eq!(widths, vec![22, 22, 22, 22]);
        for pair in cols.windows(2) {
            assert_eq!(pair[1].x - pair[0].right(), 5);
        }
        let uneven = Rect::new(0, 0, 10, 1).columns(3, 0);
        assert_eq!(uneven.iter().map(|c| c.w).collect::<Vec<_>>(), vec![4, 3, 3]);
    }

    #[test]
    fn grid_is_row_major() {
        let cells = Rect::new(0, 0, 100, 50).grid(4, 2, 0, 0);
        assert_eq!(cells.len(), 8);
        assert_eq!(cells[1], Rect::new(25, 0, 25, 25));
        assert_eq!(cells[4], Rect::new(0, 25, 25, 25));
    }

    #[test]
    fn centring_and_touch_targets() {
        let r = Rect::new(0, 0, 100, 60);
        assert_eq!(r.center_box(20, 10), Rect::new(40, 25, 20, 10));
        let small = Rect::new(50, 50, 20, 10);
        assert_eq!(small.at_least(40, 40), Rect::new(40, 35, 40, 40));
        assert_eq!(r.at_least(10, 10), r, "never shrinks");
    }

    #[test]
    fn union() {
        let a = Rect::new(0, 0, 10, 10);
        assert_eq!(a.union(&Rect::new(20, 5, 5, 20)), Rect::new(0, 0, 25, 25));
        assert_eq!(a.union(&Rect::default()), a);
    }

    #[test]
    fn paging() {
        let p = Paging::new(17, 8);
        assert_eq!(p.pages(), 3);
        assert_eq!(p.range(0), 0..8);
        assert_eq!(p.range(2), 16..17);
        assert_eq!(p.range(5), 17..17);
        assert_eq!(p.page_of(8), 1);
        assert_eq!(p.clamp(9), 2);
        assert_eq!(Paging::new(0, 8).pages(), 1);
        assert_eq!(Paging::new(16, 8).pages(), 2);
        assert_eq!(Paging::new(3, 0).pages(), 3, "per_page is at least 1");
    }
}

#[cfg(test)]
mod composition_tests {
    use super::*;
    #[test]
    fn complete_capacity_and_groups_reject_partial_or_oversized_items() {
        assert_eq!(whole_capacity(99, 100, 10), 0);
        assert_eq!(whole_capacity(209, 100, 10), 1);
        assert_eq!(whole_capacity(210, 100, 10), 2);
        assert_eq!(group_pages(&[40, 50, 100], 100, 10), Some(vec![0..2, 2..3]));
        assert_eq!(group_pages(&[101], 100, 0), None);
        assert_eq!(whole_capacity(i32::MAX, 1, i32::MAX), 1);
        let p = Rect::new(20, 30, 500, 600);
        let (content, adjustment, footer) = adjustment_zones(p, 100, 50).unwrap();
        assert_eq!(content.bottom(), adjustment.y);
        assert_eq!(adjustment.bottom(), footer.y);
        assert_eq!(footer.bottom(), p.bottom());
        assert_eq!(bounded_panel(p, 300, true), Rect::new(220, 30, 300, 600));
    }
}

#[cfg(test)]
mod reference_tests {
    use super::*;
    #[test]
    fn reference_edges_round_without_stretching_or_device_specific_compositions() {
        for (w, h) in [(1236, 1648), (1648, 1236), (600, 800), (800, 600), (1860, 2480), (2480, 1860)] {
            let v = ReferenceViewport::new(Rect::new(0, 0, w, h));
            assert_eq!(v.rect(0.0, 0.0, v.logical_width as f32, v.logical_height as f32), Rect::new(0, 0, w, h));
            assert!((v.rect(0.0, 0.0, 36.0, 36.0).w as f32 / v.scale - 36.0).abs() < 1.0);
        }
        let v = ReferenceViewport::new(Rect::new(0, 0, 1000, 1000));
        let reference = v.rect(0.0, 0.0, 360.0, 480.0);
        assert_eq!(
            reference,
            Rect::new(125, 0, 750, 1000),
            "unsupported aspect is letterboxed uniformly, never stretched"
        );
    }
}
