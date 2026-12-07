//! Phase 4 seven-slot toolbar, sharing the accepted selection glyphs and
//! action owners. Nested and edited visits retain disabled original-action slots.
use super::*;
const ACTIONS: [(Icon, &str); 4] = [
    (Icon::SelectionHighlight, "Highlight"),
    (Icon::SelectionNote, "Note"),
    (Icon::SelectionSearch, "Search"),
    (Icon::SelectionExtend, "Extend"),
];
pub(super) fn cell(cx: &mut DrawCx, r: Rect, icon: Icon, label: &str, active: bool, pressed: bool, vertical: bool) {
    if r.is_empty() {
        return;
    }
    let t = cx.theme;
    if active || pressed {
        cx.fill(r, if pressed { INK_FILL } else { crate::ui::theme::ROW });
    }
    let ink = if pressed { PAPER } else { INK };
    let cy = r.center().y;
    cx.icon(icon, Rect::new(r.x, cy - t.px(18.), r.w, t.px(20.)), t.px(18.), ink);
    cx.line(
        label,
        t.text(crate::ui::theme::TypeRole::Label).size(t.px_f32(10.)).gray(ink),
        Rect::new(r.x, cy + t.px(5.), r.w, t.px(14.)),
        HAlign::Center,
    );
    if active {
        cx.fill(
            if vertical { Rect { w: t.px(3.), ..r } } else { Rect::new(r.x, r.bottom() - t.px(3.), r.w, t.px(3.)) },
            INK_FILL,
        );
    }
}
impl Lookup {
    pub(super) fn place_toolbar(&mut self, t: &Theme) {
        let r = self.toolbar;
        let wide = self.landscape();
        let cells = if wide { r.rows(7, 0) } else { r.columns(7, 0) };
        // The card only looks words up: the tabs take no room and no tap reaches them.
        self.tabs.place(Rect::default(), &self.query);
        let indices = if wide { [6, 5, 3, 4] } else { [3, 2, 0, 1] };
        let shown = self.actions_shown() && !r.is_empty();
        for (b, i) in self.actions.iter_mut().zip(indices) {
            let target = if !r.is_empty() { cells[i] } else { Rect::default() };
            b.place(target, t);
            b.enabled = shown;
        }
        if !shown {
            self.style_picker = None;
        }
        if let Some(picker) = &mut self.style_picker {
            picker.place(t, r);
        }
    }
    pub(super) fn draw_toolbar(&self, cx: &mut DrawCx) {
        let r = self.toolbar;
        if r.is_empty() {
            return;
        }
        let t = cx.theme;
        let wide = self.landscape();
        if wide {
            cx.fill(Rect { w: t.hairline, ..r }, LINE);
        } else {
            cx.fill(Rect { h: t.hairline, ..r }, LINE);
        }
        self.tabs.draw(cx);
        if let Some(picker) = &self.style_picker {
            picker.draw(cx);
            return;
        }
        for (b, (icon, label)) in self.actions.iter().zip(ACTIONS) {
            if b.enabled {
                cell(cx, b.rect(), icon, label, false, b.is_pressed(), wide);
            } else {
                let r = b.rect();
                let cy = r.center().y;
                cx.icon(
                    icon,
                    Rect::new(r.x, cy - t.px(18.), r.w, t.px(20.)),
                    t.px(18.),
                    crate::ui::theme::DISABLED_TEXT,
                );
                cx.line(
                    label,
                    t.text(crate::ui::theme::TypeRole::Label).size(t.px_f32(10.)).gray(crate::ui::theme::DISABLED_TEXT),
                    Rect::new(r.x, cy + t.px(5.), r.w, t.px(14.)),
                    HAlign::Center,
                );
            }
        }
    }
}
