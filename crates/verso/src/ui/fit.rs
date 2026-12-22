//! The shared check behind `screens/fit_tests.rs`: every sheet fits every
//! screen. Each screen module builds its sheets in their fullest state in a
//! `#[cfg(test)] fn fit_samples` and describes each one as `Parts`; the sweep
//! runs `check` on every sample at every size in `touch_screens`.

use crate::geom::Rect;
use crate::gfx::{TextRenderer, TextStyle};
use crate::ui::theme::Theme;

/// Both orientations of the Paperwhite (300 dpi) and of a 6" 167 dpi Kindle,
/// as (width, height, dpi).
pub const SCREENS: [(i32, i32, u32); 4] = [(1272, 1696, 300), (1696, 1272, 300), (600, 800, 167), (800, 600, 167)];

/// Distinct display dimensions. Oasis 3 and Colorsoft share one geometry.
pub fn touch_screens() -> impl Iterator<Item = (i32, i32, u32)> {
    [
        (600, 800, 167),
        (758, 1024, 212),
        (1072, 1448, 300),
        (1236, 1648, 300),
        (1264, 1680, 300),
        (1272, 1696, 300),
        (1860, 2480, 300),
    ]
    .into_iter()
    .flat_map(|(w, h, dpi)| [(w, h, dpi), (h, w, dpi)])
}

pub fn touch_minimum(t: &Theme) -> i32 {
    (7.0 * t.dpi / 25.4).ceil() as i32
}

/// Effective touch allocations, after the host has divided any shared rows.
pub fn check_targets(t: &Theme, panel: Rect, targets: &[Rect]) {
    for (i, hit) in targets.iter().enumerate() {
        assert!(
            panel.contains_rect(hit) && hit.w.min(hit.h) >= touch_minimum(t),
            "{panel:?} / {hit:?} at {} dpi",
            t.dpi
        );
        for other in &targets[i + 1..] {
            assert!(hit.intersect(other).is_none(), "{panel:?} / {hit:?} overlaps {other:?}");
        }
    }
}

pub fn sample_points(r: Rect) -> [crate::geom::Point; 5] {
    let p = r.center();
    use crate::geom::Point;
    [p, Point::new(r.x, p.y), Point::new(r.right() - 1, p.y), Point::new(p.x, r.y), Point::new(p.x, r.bottom() - 1)]
}

/// I2.1 changed specimens only; do not broaden incumbent screen acceptance.
pub const FOUNDATION_SCREENS: [(i32, i32, u32); 4] =
    [(1236, 1648, 300), (1648, 1236, 300), (600, 800, 167), (1860, 2480, 300)];

/// One sheet as `check` sees it.
pub struct Parts {
    pub name: &'static str,
    pub panel: Rect,
    /// Touch targets: buttons, rows, sliders.
    pub buttons: Vec<Rect>,
    /// Text areas, each with the height its text needs.
    pub bodies: Vec<(Rect, i32)>,
    pub keyboard: Option<Rect>,
    /// The title's one-line area and the width its text needs.
    pub title: Option<(Rect, i32)>,
    /// Buttons may be lower than a touch target, down to this: rows of a
    /// dense card, whose gaps make up for it.
    pub dense: Option<i32>,
    /// Frozen-reference margins and minimum allocation, for adopted hosts only.
    reference: Option<(f32, f32, f32)>,
}

impl Parts {
    pub fn new(name: &'static str, panel: Rect, buttons: impl IntoIterator<Item = Rect>) -> Self {
        Self {
            name,
            panel,
            buttons: buttons.into_iter().collect(),
            bodies: Vec::new(),
            keyboard: None,
            title: None,
            dense: None,
            reference: None,
        }
    }

    pub fn reference(mut self, leading: f32, trailing: f32, minimum: f32) -> Self {
        self.reference = Some((leading, trailing, minimum));
        self
    }

    pub fn body(mut self, rect: Rect, needed: i32) -> Self {
        self.bodies.push((rect, needed));
        self
    }

    pub fn title(mut self, rect: Rect, needed: i32) -> Self {
        self.title = Some((rect, needed));
        self
    }

    pub fn dense(mut self, height: i32) -> Self {
        self.dense = Some(height);
        self
    }

    pub fn keyboard(mut self, rect: Rect) -> Self {
        self.keyboard = Some(rect);
        self
    }
}

/// The height `text` needs in `style`, wrapped at `width`.
pub fn text_h(text: &mut TextRenderer, s: &str, style: TextStyle, width: i32) -> i32 {
    text.measure(s, style, Some(width as f32)).1.ceil() as i32
}

/// What doesn't fit, one line per broken rule; empty when everything does.
pub fn check(t: &Theme, screen: Rect, p: &Parts) -> Vec<String> {
    let mut errors = Vec::new();
    let mut fail = |what: String| errors.push(format!("{} at {}x{}: {what}", p.name, screen.w, screen.h));
    if !screen.contains_rect(&p.panel) {
        fail(format!("panel {:?} leaves the screen", p.panel));
    }
    let reference = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
    let (leading, trailing, minimum) =
        p.reference.map_or((t.margin, t.margin, p.dense.unwrap_or(t.target)), |(l, r, h)| {
            (reference.px(l), reference.px(r), reference.px_f32(h).floor() as i32)
        });
    let margins = Rect { x: screen.x + leading, w: screen.w - leading - trailing, ..screen };
    let physical = touch_minimum(t);
    let keyboard_y = p.keyboard.map_or(i32::MAX, |k| k.y);
    for (i, b) in p.buttons.iter().enumerate() {
        if !p.panel.contains_rect(b) || !margins.contains_rect(b) {
            fail(format!("button {b:?} leaves the panel {:?} or the margins", p.panel));
        }
        if b.w.min(b.h) < physical {
            fail(format!("button {b:?} needs at least {physical} pixels on both axes"));
        }
        let lowest = minimum;
        if b.h < lowest {
            fail(format!("button {b:?} is lower than a touch target ({lowest})"));
        }
        if b.bottom() > keyboard_y {
            fail(format!("button {b:?} runs under the keyboard at {keyboard_y}"));
        }
        if let Some(other) = p.buttons[i + 1..].iter().find(|o| o.intersect(b).is_some()) {
            fail(format!("buttons {b:?} and {other:?} overlap"));
        }
    }
    if let Some((rect, needed)) = p.title
        && needed > rect.w
    {
        fail(format!("title needs {needed} px, its line {rect:?} has {}", rect.w));
    }
    for &(body, needed) in &p.bodies {
        let text = Rect { h: needed, ..body };
        if needed > body.h {
            fail(format!("text needs {needed} px, its area {body:?} has {}", body.h));
        }
        if !p.panel.contains_rect(&text) || text.bottom() > keyboard_y {
            fail(format!("text {text:?} leaves the panel {:?} or runs under the keyboard", p.panel));
        }
        if let Some(b) = p.buttons.iter().find(|b| b.intersect(&text).is_some()) {
            fail(format!("text {text:?} runs under button {b:?}"));
        }
    }
    errors
}
