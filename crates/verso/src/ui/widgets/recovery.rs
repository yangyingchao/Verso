//! Measured I2.3 recovery presentation shared by the review host and Reader.
//! The caller owns saves, retry results and navigation; this widget owns no data.
use super::feedback::Feedback;
use super::{Button, ButtonKind, Sheet};
use crate::geom::Rect;
use crate::gfx::{Family, HAlign, Icon, TextRenderer};
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{INK, ROW, RULE, Theme, TypeRole};
use crate::ui::widget::DrawCx;

pub struct Recovery {
    pub sheet: Sheet,
    pub areas: [Rect; 3],
    pub buttons: [Button; 2],
}

impl Recovery {
    pub fn new(
        screen: Rect,
        base: &Theme,
        text: &mut TextRenderer,
        title: &str,
        body: &str,
        rows: usize,
        stay: &str,
    ) -> Option<Self> {
        let v = ReferenceViewport::new(screen);
        let t = base.with_reference(v);
        let width = if screen.w > screen.h { t.px(288.0) } else { screen.w };
        let title_style = t.text(TypeRole::Heading).family(Family::Serif).size(t.px_f32(19.0));
        let heading_h = text.measure(title, title_style, Some((width - t.px(58.0)) as f32)).1.ceil() as i32;
        let body_h =
            text.measure(body, t.text(TypeRole::Body).leading(1.45), Some((width - t.px(32.0)) as f32)).1.ceil() as i32;
        let context_h = t.px(36.0 * rows as f32);
        let height = t.px(16.0 + 8.0 + 12.0 + 16.0 + 60.0) + heading_h + body_h + context_h;
        let sheet = Sheet::docked(height, screen, v, false)?;
        let panel = sheet.rect();
        let heading = Rect::new(panel.x + t.px(42.0), panel.y + t.px(16.0), panel.w - t.px(58.0), heading_h);
        let body = Rect::new(panel.x + t.px(16.0), heading.bottom() + t.px(8.0), panel.w - t.px(32.0), body_h);
        let context = Rect::new(body.x, body.bottom() + t.px(12.0), body.w, context_h);
        let w = (panel.w - t.px(40.0)) / 2;
        let buttons = std::array::from_fn(|i| {
            let mut b = Button::control(
                if i == 0 { stay } else { "Retry saving" },
                if i == 0 { ButtonKind::Secondary } else { ButtonKind::Primary },
            );
            let hit = Rect::new(
                if i == 0 { panel.x + t.px(16.0) } else { panel.right() - t.px(16.0) - w },
                panel.bottom() - t.px(52.0),
                w,
                t.px(44.0),
            );
            b.place_with_hit(hit.center_box(hit.w, t.px(40.0)), hit);
            b
        });
        Some(Self { sheet, areas: [heading, body, context], buttons })
    }

    pub fn body(
        cx: &mut DrawCx,
        sheet: &Sheet,
        areas: [Rect; 3],
        title: &str,
        detail: &str,
        facts: &[(&str, &str)],
    ) -> bool {
        let t = cx.theme;
        let panel = sheet.rect();
        let [heading, body, context] = areas;
        if !Self::heading(cx, sheet, heading, title) {
            return false;
        }
        let Some(f) = Feedback::measured(detail, t.text(TypeRole::Body).leading(1.45), body, cx.text) else {
            return false;
        };
        f.draw(cx);
        if !facts.is_empty() {
            cx.canvas.fill_rounded_rect(context, t.px_f32(3.0), ROW);
            cx.canvas.stroke_rounded_rect(context, t.px_f32(3.0), t.hairline as f32, RULE);
        }
        for (i, (label, value)) in facts.iter().enumerate() {
            let row = Rect::new(
                context.x + t.px(12.0),
                context.y + t.px(36.0 * i as f32),
                context.w - t.px(24.0),
                t.px(36.0),
            );
            cx.line(label, t.text(TypeRole::Secondary), row, HAlign::Left);
            cx.line(value, t.text(TypeRole::Label), row, HAlign::Right);
        }
        sheet.divider(cx, Rect::new(panel.x, panel.bottom() - t.px(60.0), panel.w, t.hairline), RULE);
        true
    }

    /// Standard alert and measured serif heading, shared with paginated Recovery.
    pub fn heading(cx: &mut DrawCx, sheet: &Sheet, heading: Rect, title: &str) -> bool {
        let t = cx.theme;
        let panel = sheet.rect();
        cx.icon(
            Icon::PanelAlert,
            Rect::new(panel.x + t.px(16.0), panel.y + t.px(17.0), t.px(18.0), t.px(18.0)),
            t.px(18.0),
            INK,
        );
        let Some(f) = Feedback::measured(
            title,
            t.text(TypeRole::Heading).family(Family::Serif).size(t.px_f32(19.0)),
            heading,
            cx.text,
        ) else {
            return false;
        };
        f.draw(cx);
        true
    }

    pub fn gesture(&mut self, g: &Gesture) -> Option<usize> {
        self.buttons.iter_mut().enumerate().find_map(|(i, b)| b.on_gesture(g).then_some(i))
    }
}

/// Frozen 18.5. The owner supplies an existing bar/local status allocation,
/// or a page-margin target. Neither allocation nor page geometry is changed.
pub fn persistent(cx: &mut DrawCx, target: Rect, label: bool) -> Rect {
    persistent_label(cx, target, label.then_some("Not saved"))
}

/// The same persistent visual with the actual unresolved operation label.
pub fn persistent_label(cx: &mut DrawCx, target: Rect, message: Option<&str>) -> Rect {
    let label = message.is_some();
    let message = message.unwrap_or("");
    let t = cx.theme.with_reference(ReferenceViewport::new(cx.canvas.bounds()));
    let style = t.text(TypeRole::Label).size(t.px_f32(11.0));
    let width =
        if label { (cx.text.width(message, style).ceil() as i32 + t.px(30.)).max(t.px(88.)) } else { t.px(22.) };
    let bounds = cx.canvas.bounds();
    let visual = target.center_box(width, t.px(22.));
    let visual = Rect::new(
        visual.x.clamp(bounds.x, bounds.right() - visual.w),
        visual.y.clamp(bounds.y, bounds.bottom() - visual.h),
        visual.w,
        visual.h,
    );
    cx.canvas.fill_rounded_rect(visual, t.px_f32(3.), crate::ui::theme::PAPER);
    cx.canvas.stroke_rounded_rect(visual, t.px_f32(3.), t.hairline as f32, INK);
    let icon = if label {
        Rect::new(visual.x + t.px(6.), visual.y + t.px(4.), t.px(14.), t.px(14.))
    } else {
        visual.center_box(t.px(14.), t.px(14.))
    };
    cx.icon(Icon::PanelAlert, icon, t.px(14.), INK);
    if label {
        cx.line(
            message,
            style,
            Rect::new(icon.right() + t.px(4.), visual.y, visual.right() - icon.right() - t.px(8.), visual.h),
            HAlign::Left,
        );
    }
    let hit = target.center_box(if label { width.max(t.px(88.)) } else { t.px(44.) }, t.px(44.));
    let bounds = cx.canvas.bounds();
    Rect::new(
        hit.x.clamp(bounds.x, bounds.right() - hit.w),
        hit.y.clamp(bounds.y, bounds.bottom() - hit.h),
        hit.w,
        hit.h,
    )
}

#[cfg(test)]
mod persistent_tests {
    use super::*;
    #[test]
    fn a_short_bar_near_the_screen_edge_keeps_the_entire_visual_and_touch_target() {
        let (mut canvas, mut text, mut icons) =
            (crate::gfx::Canvas::new(360, 480), TextRenderer::new(), crate::gfx::IconRenderer::default());
        canvas.fill(123);
        let t = Theme::for_dpi(300);
        let mut hints = vec![];
        let hit = persistent(
            &mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints),
            Rect::new(16, 474, 96, 10),
            true,
        );
        assert!(Rect::new(0, 0, 360, 480).contains_rect(&hit));
        assert_eq!(hit.h, 44);
        assert_ne!(
            canvas.gray_data()[(458 * 360 + 64) as usize],
            123,
            "top of the complete22px visual must be painted, not clipped below the short bar"
        );
        assert_ne!(canvas.gray_data()[(479 * 360 + 64) as usize], 123);
    }
}
