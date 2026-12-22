//! Frozen per-book PDF/comic View overlay. Reader owns engine changes and durable
//! settings; the unchanged document viewport remains behind this headerless shell.
use crate::document::pdf::{PdfView, View};
use crate::geom::Rect;
use crate::gfx::{HAlign, Icon};
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{DIVIDER, INK, RULE, SECONDARY, Theme, TypeRole};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, Sheet, Step, Stepper, ToggleCell};
use std::time::Instant;

pub enum PageViewEvent {
    Close,
    Changed,
}
const VIEWS: [View; 3] = [View::Page, View::Width, View::Columns];
pub struct PageViewSheet {
    theme: Theme,
    sheet: Sheet,
    heading: Rect,
    modes: [Button; 3],
    crop: ToggleCell,
    contrast: Stepper,
    adjustment: Rect,
    footer: Rect,
    caption: Option<Rect>,
    selected: usize,
}
impl PageViewSheet {
    pub fn new(base: &Theme, screen: Rect, pdf: &PdfView) -> Self {
        let v = ReferenceViewport::new(screen);
        let t = base.with_reference(v);
        let wide = screen.w > screen.h;
        let sheet = Sheet::docked(t.px(257.), screen, v, true).expect("View fits reference viewport");
        let panel = sheet.rect();
        let at =
            |x, y, w, h| Rect::new(panel.x + t.px(x), panel.y + t.px(y), t.px(x + w) - t.px(x), t.px(y + h) - t.px(y));
        let width = if wide { 288. } else { 360. };
        let heading = at(16., if wide { 33. } else { 9. }, width - 32., 28.);
        let selected = VIEWS.iter().position(|v| *v == pdf.view).unwrap_or(0);
        let modes = std::array::from_fn(|i| {
            let mut b = Button::choice("", i == selected);
            let w = (width - 48.) / 3.;
            b.place(at(16. + i as f32 * (w + 8.), if wide { 69. } else { 37. }, w, if wide { 72. } else { 64. }), &t);
            b
        });
        let crop = ToggleCell::control(
            "Crop margins",
            pdf.crop,
            at(16., if wide { 216. } else { 113. }, width - 32., 44.),
            &t,
        );
        let adjustment = at(0., if wide { 260. } else { 157. }, width, 56.);
        let mut contrast = Stepper::control("0", &t);
        let (w, h) = Stepper::control_size(&t);
        contrast.place_control(Rect::new(panel.right() - t.margin - w, adjustment.y + t.px(9.), w, h), &t);
        let footer = at(0., if wide { 316. } else { 213. }, width, 44.);
        let caption = wide.then(|| at(16., 149., 256., 34.));
        let mut s = Self { theme: t, sheet, heading, modes, crop, contrast, adjustment, footer, caption, selected };
        s.sync(pdf);
        s
    }
    pub(crate) fn sheet_rect(&self) -> Rect {
        self.sheet.rect()
    }

    fn sync(&mut self, pdf: &PdfView) {
        let v = PdfView::CONTRAST.clamp(pdf.contrast);
        self.selected = VIEWS.iter().position(|p| *p == pdf.view).unwrap_or(0);
        for (i, b) in self.modes.iter_mut().enumerate() {
            b.selected = i == self.selected;
        }
        self.contrast.value = if v < 0 {
            format!("−{}", -v)
        } else if v > 0 {
            format!("+{v}")
        } else {
            "0".into()
        };
        self.contrast.can_less = v > PdfView::CONTRAST.min;
        self.contrast.can_more = v < PdfView::CONTRAST.max;
    }
    fn step(&mut self, s: Step, pdf: &mut PdfView) {
        pdf.contrast = PdfView::CONTRAST.next(pdf.contrast, s == Step::More);
        self.sync(pdf);
    }
    pub fn deadline(&self) -> Option<Instant> {
        self.contrast.deadline()
    }
    pub fn on_tick(&mut self, now: Instant, pdf: &mut PdfView) -> bool {
        if let Some(s) = self.contrast.on_tick(now) {
            self.step(s, pdf);
            true
        } else {
            false
        }
    }
    pub fn visual_state(&self) -> (bool, Option<Step>, [bool; 3], bool) {
        (
            self.sheet.is_pressed(),
            self.contrast.pressed(),
            self.modes.each_ref().map(|b| b.is_pressed()),
            self.crop.press.is_down(),
        )
    }
    pub fn on_gesture(&mut self, g: &Gesture, pdf: &mut PdfView) -> Option<PageViewEvent> {
        use crate::ui::widgets::sheet::PanelGesture;
        match self.sheet.route(g) {
            PanelGesture::Dismiss => return Some(PageViewEvent::Close),
            PanelGesture::Consumed => return None,
            PanelGesture::Content => {}
        }
        let before = pdf.clone();
        for (i, b) in self.modes.iter_mut().enumerate() {
            if b.on_gesture(g) {
                pdf.view = VIEWS[i];
            }
        }
        if let Some(on) = self.crop.on_gesture(g) {
            pdf.crop = on;
        }
        if let Some(s) = self.contrast.on_gesture(g) {
            self.step(s, pdf);
        }
        self.sync(pdf);
        (before != *pdf).then_some(PageViewEvent::Changed)
    }
    pub fn draw(&mut self, cx: &mut DrawCx) {
        let t = self.theme.clone();
        let mut hints = vec![];
        let mut c = DrawCx::new(cx.canvas, cx.text, cx.icons, &t, &mut hints);
        self.sheet.draw(&mut c);
        c.line("View mode", t.text(TypeRole::Heading).size(t.px_f32(14.)), self.heading, HAlign::Left);
        for (i, b) in self.modes.iter().enumerate() {
            b.draw(&mut c);
            let ink = if b.selected || b.is_pressed() { crate::ui::theme::PAPER } else { INK };
            let r = b.rect();
            c.icon(
                [Icon::ViewPage, Icon::ViewWidth, Icon::ViewColumns][i],
                Rect::new(r.x, r.y + t.px(7.), r.w, t.px(27.)),
                t.px(36.),
                ink,
            );
            c.line(
                ["Page", "Width", "Columns"][i],
                t.text(TypeRole::Label).gray(ink),
                Rect::new(r.x, r.bottom() - t.px(27.), r.w, t.px(22.)),
                HAlign::Center,
            );
        }
        if let Some(r) = self.caption {
            c.paragraph(
                [
                    "Shows the whole page on screen.",
                    "Fits the page width. Tall pages are read in parts, top to bottom.",
                    "Reads the left column, then the right, each in parts.",
                ][self.selected],
                t.text(TypeRole::Body).size(t.px_f32(12.)).leading(1.4).gray(SECONDARY),
                r,
                HAlign::Left,
            );
        }
        self.sheet.divider(&mut c, Rect { h: t.hairline, ..self.crop.visual_rect() }, RULE);
        self.crop.draw(&mut c);
        let a = self.adjustment;
        self.sheet.divider(&mut c, Rect { h: t.hairline, ..a }, RULE);
        c.line(
            "Contrast",
            t.text(TypeRole::Body).weight(crate::gfx::Weight::SemiBold).gray(INK),
            Rect::new(a.x + t.px(16.), a.y, t.px(160.), a.h),
            HAlign::Left,
        );
        self.contrast.draw(&mut c);
        self.sheet.divider(&mut c, Rect { h: t.hairline, ..self.footer }, DIVIDER);
        c.line(
            "Per-book settings",
            t.text(TypeRole::Body).size(t.px_f32(12.)).gray(SECONDARY),
            self.footer.inset_xy(t.px(16.), 0),
            HAlign::Left,
        );
        self.sheet.draw_border(&mut c);
        for h in hints {
            cx.hint(h.rect, h.mode);
        }
    }
    #[cfg(test)]
    pub fn mode_rect(&self, i: usize) -> Rect {
        self.modes[i].rect()
    }
}
#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect) -> Vec<crate::ui::fit::Parts> {
    let s = PageViewSheet::new(t, screen, &PdfView::default());
    let (less, _, more) = s.contrast.parts();
    vec![
        crate::ui::fit::Parts::new(
            "PageViewSheet",
            s.sheet.rect(),
            s.modes.iter().map(Button::hit_rect).chain([s.crop.cell, less, more]),
        )
        .reference(16., 15., 36.),
    ]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_view_changes_without_changing_page_coordinates_and_clamps_contrast() {
        for screen in [Rect::new(0, 0, 600, 800), Rect::new(0, 0, 800, 600)] {
            let mut pdf = PdfView::default();
            let mut s = PageViewSheet::new(&Theme::for_dpi(167), screen, &pdf);
            let p = s.modes[2].rect().center();
            s.on_gesture(&Gesture::Down(p), &mut pdf);
            assert!(matches!(s.on_gesture(&Gesture::Tap(p), &mut pdf), Some(PageViewEvent::Changed)));
            assert_eq!(pdf.view, View::Columns);
            for _ in 0..20 {
                s.step(Step::More, &mut pdf);
            }
            assert_eq!(pdf.contrast, 5);
            for _ in 0..20 {
                s.step(Step::Less, &mut pdf);
            }
            assert_eq!(pdf.contrast, -3);
        }
    }
}
