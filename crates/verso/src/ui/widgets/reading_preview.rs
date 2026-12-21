//! Shared Aa screen preview. Only reading content turns; outline stays fixed.
use crate::geom::Rect;
use crate::gfx::{HAlign, Weight};
use crate::ui::theme::{INK, PAPER, TypeRole};
use crate::ui::widget::DrawCx;

/// Counter-clockwise content quarter turns in a fixed screen frame. This is
/// drawing only; callers retain their existing absolute/relative policy owners.
pub fn draw(cx: &mut DrawCx, frame: Rect, turns: usize, scale: f32, ink: u8, paper: u8) {
    let t = cx.theme;
    let (w, h) = (frame.w, frame.h);
    let sideways = turns & 1 != 0;
    let (cw, ch) = if sideways { (h, w) } else { (w, h) };
    let mut content = crate::gfx::Canvas::with_mode(cw as u32, ch as u32, crate::gfx::ColorMode::Gray8);
    content.fill(PAPER);
    let mut hints = Vec::new();
    let mut preview = DrawCx::new(&mut content, cx.text, cx.icons, t, &mut hints);
    preview.line(
        "Aa",
        t.text(TypeRole::ScreenTitle).size(t.px_f32(24. * scale)).weight(Weight::SemiBold).gray(INK),
        Rect::new(t.px(6. * scale), t.px(6. * scale), cw - t.px(12. * scale), t.px(27. * scale)),
        HAlign::Left,
    );
    for (i, ratio) in [1., 0.73, 0.92, 0.61].into_iter().enumerate() {
        preview.fill(
            Rect::new(
                t.px(6. * scale),
                t.px((36. + i as f32 * 4.) * scale),
                ((cw - t.px(12. * scale)) as f32 * ratio).round() as i32,
                t.px(1.5 * scale).max(1),
            ),
            INK,
        );
    }
    let mut src = vec![PAPER; (cw * ch) as usize];
    content.copy_gray(Rect::new(0, 0, cw, ch), &mut src, cw as usize, false);
    let mut turned = vec![paper; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = match turns % 4 {
                0 => (x, y),
                1 => (cw - 1 - y, x),
                2 => (cw - 1 - x, ch - 1 - y),
                _ => (y, ch - 1 - x),
            };
            turned[(y * w + x) as usize] = if src[(sy * cw + sx) as usize] < 128 { ink } else { paper };
        }
    }
    cx.canvas.blit_gray(frame, &turned, w as usize);
    cx.canvas.stroke_rounded_rect(frame, 0., t.px_f32(1. * scale).max(1.), ink);
}
