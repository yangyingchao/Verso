//! Reference-scaled top/right composition and complete adaptive widget rows.

use super::*;

/// Fill any leftover pixels on the cross axis without stretching the controls.
pub(super) fn dock_panel(screen: Rect, panel: Rect) -> Rect {
    if screen.w > screen.h {
        Rect { y: screen.y, h: screen.h, ..panel }
    } else {
        Rect { x: screen.x, w: screen.w, ..panel }
    }
}

/// Balanced rows with the approved portrait four / landscape three columns.
/// Capability projections of zero, one and two retain their exact size.
pub(super) fn tile_rows(tiles: usize, landscape: bool) -> Vec<usize> {
    if tiles == 0 {
        return Vec::new();
    }
    let count = tiles.div_ceil(if landscape { 3 } else { 4 });
    (0..count).map(|i| tiles / count + usize::from(i < tiles % count)).collect()
}

impl DrawerLayout {
    pub fn new(_t: &Theme, screen: Rect, sliders: usize, tiles: usize, _book: bool, _ssh_note: bool) -> Self {
        let v = ReferenceViewport::top_or_right(screen);
        let wide = v.logical_width == 480;
        let width = if wide { 288.0 } else { 360.0 };
        let x = if wide { 192.0 } else { 0.0 };
        let status = v.rect(x, 0., width, 44.);
        let mut y = 44. + if sliders + tiles > 0 { 4. } else { 0. };
        let mut rows = Vec::new();
        for _ in 0..sliders {
            rows.push(v.rect(x + 16., y, width - 32., 44.));
            y += 44.;
        }
        if sliders > 0 && tiles > 0 {
            y += 6.;
        }
        let mut rects = Vec::with_capacity(tiles);
        for (r, count) in tile_rows(tiles, wide).into_iter().enumerate() {
            if r > 0 {
                y += 6.;
            }
            let free = width - 32. - 6. * (count - 1) as f32;
            for i in 0..count {
                rects.push(v.rect(x + 16. + i as f32 * (free / count as f32 + 6.), y, free / count as f32, 56.));
            }
            y += 56.;
        }
        let handle_y = if wide { 352. } else { y };
        let panel = dock_panel(screen, v.rect(x, 0., width, if wide { 360. } else { y + 9. }));
        let mut handle = v.rect(x + (width - 32.) / 2., handle_y + 2.5, 32., 3.);
        // Round the independent centered glyph against the already rounded
        // panel, rather than accumulating opposite half-pixel edge rounding.
        handle.x = panel.center().x - handle.w / 2;
        Self {
            panel,
            status,
            ssh_note: None,
            dividers: Vec::new(),
            sliders: rows,
            tiles: rects,
            rotation: dock_panel(screen, v.rect(x, 0., width, if wide { 360. } else { 208. })),
            handle,
        }
    }
}

impl RotationPanel {
    pub(super) fn new(_t: &Theme, screen: Rect, _orientation: Orientation, auto_rotate: Option<AutoRotate>) -> Self {
        let v = ReferenceViewport::top_or_right(screen);
        let wide = v.logical_width == 480;
        let (x, width) = if wide { (192., 288.) } else { (0., 360.) };
        let auto = auto_rotate.map(|_| {
            let label = v.rect(x + 16., if wide { 262. } else { 184. }, width - 32., 18.);
            let cells = std::array::from_fn(|i| {
                v.rect(x + 16. + i as f32 * (width - 32.) / 4., if wide { 286. } else { 208. }, (width - 32.) / 4., 44.)
            });
            (label, cells, std::array::from_fn(|_| Press::default()))
        });
        Self {
            panel: dock_panel(
                screen,
                v.rect(
                    x,
                    0.,
                    width,
                    if wide {
                        360.
                    } else if auto.is_some() {
                        265.
                    } else {
                        176.
                    },
                ),
            ),
            title: v.rect(x + 16., 0., width - 32., 36.),
            arrows: std::array::from_fn(|i| {
                if i == 3 {
                    return Rect::default();
                }
                if wide {
                    let bottom = if auto.is_some() { 250. } else { 348. };
                    let gap = 8.;
                    let row = (bottom - 44. - gap * 2.) / 3.;
                    return v.rect(x + 16., 44. + i as f32 * (row + gap), width - 32., row);
                }
                let cell = (width - 32. - 12.) / 3.;
                v.rect(x + 16. + i as f32 * (cell + 6.), 47., cell, if wide { 88. } else { 112. })
            }),
            presses: std::array::from_fn(|_| Press::default()),
            auto,
        }
    }
}

pub(super) fn row_parts(t: &Theme, row: Rect, _wide: bool) -> RowParts {
    let icon = Rect::new(row.x, row.y, t.px(16.), row.h);
    let label = Rect::new(row.x + t.px(24.), row.y, t.px(52.), row.h);
    let value = Rect::new(row.right() - t.px(24.), row.y, t.px(24.), row.h);
    let x = row.x + t.px(84.);
    let slider = Rect::new(x, row.y, value.x - t.px(8.) - x, row.h);
    RowParts { icon, label, slider, value }
}
