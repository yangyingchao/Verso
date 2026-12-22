//! [smaller] value [larger]. Legacy controls use a pill outline; adopted
//! controls retain the frozen separated 36 px squares in 40 px allocations.
//! Holding a side repeats; visual geometry never depends on physical minima.

use std::time::{Duration, Instant};

use crate::geom::{Point, Rect};
use crate::gfx::{HAlign, TextStyle};
use crate::platform::RefreshMode;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{DISABLED_BORDER, DISABLED_TEXT, INK, INK_FILL, INK3, LINE, PAPER, Theme, TypeRole};
use crate::ui::widget::DrawCx;

/// Time between repeats while a side is held.
const REPEAT: Duration = Duration::from_millis(350);
/// Inset of the pressed side pill inside its half.
const PILL_INSET_MM: f32 = 0.7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Less,
    More,
}

/// What each side shows: some text in a style (e.g. a small and a big "A").
pub struct SideLabel {
    pub text: String,
    pub style: TextStyle,
}

pub struct Stepper {
    pub less: SideLabel,
    pub more: SideLabel,
    /// The current value, as shown in the middle.
    pub value: String,
    pub can_less: bool,
    pub can_more: bool,
    foundation: bool,
    rect: Rect,
    side_w: i32,
    value_w: i32,
    pressed: Option<Step>,
    repeat_at: Option<Instant>,
}

impl Stepper {
    pub fn new(less: SideLabel, more: SideLabel, value: impl Into<String>) -> Self {
        Self {
            less,
            more,
            value: value.into(),
            can_less: true,
            can_more: true,
            foundation: false,
            rect: Rect::default(),
            side_w: 0,
            value_w: 0,
            pressed: None,
            repeat_at: None,
        }
    }

    /// Frozen separated minus/value/plus geometry. Reuses repeat/gesture ownership.
    pub fn control(value: impl Into<String>, t: &Theme) -> Self {
        let label = || SideLabel { text: String::new(), style: t.text(TypeRole::Label) };
        Self { foundation: true, ..Self::new(label(), label(), value) }
    }

    /// Frozen 40 px side allocations, 44 px value and two 8 px gaps.
    /// Physical size is reported by the host, never enforced over the design.
    pub fn control_size(t: &Theme) -> (i32, i32) {
        (t.px(140.0), t.px(40.0))
    }

    pub fn place_control(&mut self, area: Rect, t: &Theme) -> bool {
        let (w, h) = Self::control_size(t);
        if area.w < w || area.h < h {
            self.rect = Rect::default();
            self.pressed = None;
            self.repeat_at = None;
            return false;
        }
        self.place_control_row(area.center_box(w, h), t.px(40.), t);
        true
    }

    /// The host supplies a complete row for both controls, including hit padding.
    pub fn place_control_row(&mut self, row: Rect, side: i32, t: &Theme) {
        self.value_w = t.px(44.);
        self.place(row, side);
    }

    /// `side_w` is the width of each tappable side.
    pub fn place(&mut self, rect: Rect, side_w: i32) {
        // Repainting the same row during a hold must keep its repeat timer.
        // A moved/resized target cannot inherit the previous finger.
        if self.rect != rect || self.side_w != side_w {
            self.pressed = None;
            self.repeat_at = None;
        }
        self.rect = rect;
        self.side_w = side_w;
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn pressed(&self) -> Option<Step> {
        self.pressed
    }

    /// The smaller side, the value and the larger side.
    pub fn parts(&self) -> (Rect, Rect, Rect) {
        self.sides()
    }

    fn sides(&self) -> (Rect, Rect, Rect) {
        let (less, rest) = self.rect.split_left(self.side_w);
        let (more, middle) = rest.split_right(self.side_w);
        (less, if self.foundation { middle.center_box(self.value_w, middle.h) } else { middle }, more)
    }

    fn side_at(&self, p: Point) -> Option<Step> {
        let (less, _, more) = self.sides();
        if less.contains(p) && self.can_less {
            Some(Step::Less)
        } else if more.contains(p) && self.can_more {
            Some(Step::More)
        } else {
            None
        }
    }

    pub fn on_gesture(&mut self, g: &Gesture) -> Option<Step> {
        match *g {
            Gesture::Down(p) => {
                self.pressed = self.side_at(p);
                None
            }
            Gesture::Tap(p) => {
                self.repeat_at = None;
                self.pressed.take().filter(|step| !self.foundation || self.side_at(p) == Some(*step))
            }
            Gesture::LongPress(_) => {
                // Step now, then keep stepping until the finger lifts.
                let step = self.pressed?;
                if self.foundation && ((step == Step::Less && !self.can_less) || (step == Step::More && !self.can_more))
                {
                    self.pressed = None;
                    self.repeat_at = None;
                    return None;
                }
                self.repeat_at = Some(Instant::now() + REPEAT);
                Some(step)
            }
            Gesture::End(_) | Gesture::Move(_) | Gesture::Swipe { .. } | Gesture::Cancel(_) => {
                self.pressed = None;
                self.repeat_at = None;
                None
            }
        }
    }

    /// When `on_tick` wants to be called (while a side is held).
    pub fn deadline(&self) -> Option<Instant> {
        self.repeat_at
    }

    pub fn on_tick(&mut self, now: Instant) -> Option<Step> {
        let at = self.repeat_at?;
        if now < at {
            return None;
        }
        let step = self.pressed?;
        let can = match step {
            Step::Less => self.can_less,
            Step::More => self.can_more,
        };
        if !can {
            self.repeat_at = None;
            return None;
        }
        self.repeat_at = Some(now + REPEAT);
        Some(step)
    }

    pub fn draw(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        if self.rect.is_empty() {
            return;
        }
        if self.foundation {
            let (less, middle, more) = self.sides();
            for (side, step, enabled) in [(less, Step::Less, self.can_less), (more, Step::More, self.can_more)] {
                let visual = side.center_box(t.control_height(), t.control_height());
                let pressed = self.pressed == Some(step) && enabled;
                if pressed {
                    cx.canvas.fill_rounded_rect(visual, t.control_radius(), INK_FILL);
                    cx.hint(visual, RefreshMode::Fast);
                } else {
                    cx.canvas.stroke_rounded_rect(
                        visual,
                        t.control_radius(),
                        t.px_f32(1.25),
                        if enabled { INK } else { DISABLED_BORDER },
                    );
                }
                let gray = if pressed {
                    PAPER
                } else if enabled {
                    INK
                } else {
                    DISABLED_TEXT
                };
                let c = visual.center();
                let d = t.px(9.0);
                cx.fill(Rect::new(c.x - d / 2, c.y - t.border / 2, d, t.border), gray);
                if step == Step::More {
                    cx.fill(Rect::new(c.x - t.border / 2, c.y - d / 2, t.border, d), gray);
                }
            }
            cx.line(
                &self.value,
                t.text(TypeRole::Value).size(t.px(18.0) as f32).leading(1.0).gray(if self.can_less || self.can_more {
                    INK
                } else {
                    DISABLED_TEXT
                }),
                middle,
                HAlign::Center,
            );
            return;
        }
        let radius = self.rect.h as f32 / 2.0;
        cx.canvas.fill_rounded_rect(self.rect, radius, PAPER);
        let (less, middle, more) = self.sides();
        let inset = t.mm(PILL_INSET_MM);
        for (side, step, label, enabled) in
            [(less, Step::Less, &self.less, self.can_less), (more, Step::More, &self.more, self.can_more)]
        {
            let fg = if self.pressed == Some(step) {
                let pill = side.inset(inset);
                cx.canvas.fill_rounded_rect(pill, pill.h as f32 / 2.0, INK_FILL);
                cx.hint(side, RefreshMode::Fast);
                PAPER
            } else if enabled {
                INK
            } else {
                INK3
            };
            cx.line(&label.text, label.style.gray(fg), side, HAlign::Center);
        }
        let div_inset = self.rect.h / 4;
        let divider =
            |x: i32| Rect::new(x - t.hairline / 2, self.rect.y + div_inset, t.hairline, self.rect.h - 2 * div_inset);
        cx.fill(divider(less.right()), LINE);
        cx.fill(divider(more.x), LINE);
        cx.line(&self.value, t.button, middle, HAlign::Center);
        cx.canvas.stroke_rounded_rect(self.rect, radius, t.border as f32, INK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::{Family, Weight};

    fn stepper() -> Stepper {
        let style = TextStyle::new(30.0, Weight::Regular, Family::Serif);
        let mut s = Stepper::new(
            SideLabel { text: "A".into(), style },
            SideLabel { text: "A".into(), style: style.size(45.0) },
            "10 pt",
        );
        s.place(Rect::new(0, 0, 600, 100), 150);
        s
    }

    #[test]
    fn tap_each_side() {
        let mut s = stepper();
        let (l, m) = (Point::new(20, 50), Point::new(580, 50));
        s.on_gesture(&Gesture::Down(l));
        assert_eq!(s.on_gesture(&Gesture::Tap(l)), Some(Step::Less));
        s.on_gesture(&Gesture::Down(m));
        assert_eq!(s.on_gesture(&Gesture::Tap(m)), Some(Step::More));
        let mid = Point::new(300, 50);
        s.on_gesture(&Gesture::Down(mid));
        assert_eq!(s.on_gesture(&Gesture::Tap(mid)), None, "the value in the middle isn't a button");
    }

    #[test]
    fn holding_repeats_until_lifted() {
        let mut s = stepper();
        let p = Point::new(580, 50);
        s.on_gesture(&Gesture::Down(p));
        assert_eq!(s.on_gesture(&Gesture::LongPress(p)), Some(Step::More));
        let first = s.deadline().expect("repeating");
        assert_eq!(s.on_tick(first - Duration::from_millis(1)), None);
        assert_eq!(s.on_tick(first), Some(Step::More));
        assert!(s.deadline().unwrap() > first);
        s.on_gesture(&Gesture::End(p));
        assert_eq!(s.deadline(), None);
        assert_eq!(s.on_tick(first + Duration::from_secs(5)), None);
    }

    #[test]
    fn a_disabled_side_does_nothing() {
        let mut s = stepper();
        s.can_less = false;
        let p = Point::new(20, 50);
        s.on_gesture(&Gesture::Down(p));
        assert_eq!(s.on_gesture(&Gesture::Tap(p)), None);
    }

    #[test]
    fn pressed_side_draws_inset_pill_with_fast_hint() {
        let t = crate::ui::theme::Theme::for_dpi(300);
        let (mut canvas, mut text, mut icons) =
            (crate::gfx::Canvas::new(600, 200), crate::gfx::TextRenderer::new(), crate::gfx::IconRenderer::default());
        let mut s = Stepper::new(
            SideLabel { text: "−".into(), style: t.button },
            SideLabel { text: "+".into(), style: t.button },
            "10 pt",
        );
        let rect = Rect::new(20, 20, 500, t.button_h);
        s.place(rect, t.mm(12.0));
        let (less, _, more) = s.parts();

        s.on_gesture(&Gesture::Down(less.center()));
        assert_eq!(s.pressed(), Some(Step::Less));
        let mut hints = Vec::new();
        s.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
        assert!(hints.iter().any(|u| u.rect == less && u.mode == RefreshMode::Fast));

        let at = |c: &crate::gfx::Canvas, x: i32, y: i32| c.gray_data()[y as usize * 600 + x as usize];
        let inset = t.mm(PILL_INSET_MM);
        assert_eq!(at(&canvas, less.center().x, less.y + t.border + 1), PAPER);
        assert_eq!(at(&canvas, less.center().x, less.y + inset + 4), INK_FILL);
        assert_eq!(at(&canvas, less.right(), rect.center().y), LINE);
        assert_eq!(at(&canvas, more.x, rect.center().y), LINE);
        assert_eq!(at(&canvas, more.x, rect.y + rect.h / 4 - 2), PAPER);

        s.on_gesture(&Gesture::End(less.center()));
        assert_eq!(s.pressed(), None);
        hints.clear();
        s.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
        assert!(hints.is_empty());
    }
}

#[cfg(test)]
mod control_tests {
    use super::*;
    #[test]
    fn separated_controls_accept_edges_repeats_and_cancel_on_relocation() {
        for (w, h, dpi) in crate::ui::fit::touch_screens() {
            let screen = Rect::new(0, 0, w, h);
            let t = Theme::for_dpi(dpi).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
            let mut s = Stepper::control("10", &t);
            assert!(s.place_control(screen, &t));
            let (less, _, more) = s.parts();
            crate::ui::fit::check_targets(&t, screen, &[less, more]);
            for (r, step) in [(less, Step::Less), (more, Step::More)] {
                for p in crate::ui::fit::sample_points(r) {
                    s.on_gesture(&Gesture::Down(p));
                    assert_eq!(s.on_gesture(&Gesture::Tap(p)), Some(step));
                }
                for x in [less.right(), more.x - 1] {
                    let p = Point::new(x, r.center().y);
                    s.on_gesture(&Gesture::Down(p));
                    assert_eq!(s.on_gesture(&Gesture::Tap(p)), None);
                }
                let p = r.center();
                s.on_gesture(&Gesture::Down(p));
                assert_eq!(s.on_gesture(&Gesture::LongPress(p)), Some(step));
                assert!(s.place_control(screen, &t));
                assert_eq!(s.on_tick(s.deadline().unwrap()), Some(step));
                assert!(s.place_control(screen.moved(0, 5), &t));
                assert_eq!(s.deadline(), None);
                assert_eq!(s.on_gesture(&Gesture::Tap(p)), None);
                assert!(s.place_control(screen, &t));
            }
        }
    }

    #[test]
    fn boundary_changes_cancel_tap_hold_and_repeats() {
        let t = Theme::for_dpi(300);
        let mut s = Stepper::control("10", &t);
        let (w, h) = Stepper::control_size(&t);
        assert!(s.place_control(Rect::new(0, 0, w, h), &t));
        let p = s.parts().0.center();
        s.on_gesture(&Gesture::Down(p));
        s.can_less = false;
        assert_eq!(s.on_gesture(&Gesture::Tap(p)), None);
        s.can_less = true;
        s.on_gesture(&Gesture::Down(p));
        s.can_less = false;
        assert_eq!(s.on_gesture(&Gesture::LongPress(p)), None);
        assert_eq!(s.deadline(), None);
        assert!(!s.place_control(Rect::new(0, 0, w - 1, h), &t));
        assert!(s.rect().is_empty());
    }
}
