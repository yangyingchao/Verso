//! Frozen Settings composition, scoped to the Settings shell and Reading pages.
use crate::geom::Rect;
use crate::gfx::{HAlign, Icon, Weight};
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{Theme, TypeRole};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{IconButton, TopBar};

pub(in crate::screens) fn theme(base: &Theme, screen: Rect) -> Theme {
    let mut t = base.with_reference(ReferenceViewport::new(screen));
    t.top_bar = t.px(44.);
    t.row = t.px(44.);
    t.row2 = t.px(44.);
    t.body = t.text(TypeRole::Body).size(t.px_f32(13.));
    t.button = t.body;
    t.small = t.text(TypeRole::Secondary).size(t.px_f32(12.));
    t.caption = t.small;
    t.title = t.text(TypeRole::ScreenTitle).size(t.px_f32(20.));
    t.section = t.body.weight(Weight::SemiBold);
    t
}

pub(in crate::screens) struct Header {
    top: TopBar,
    navigation: IconButton,
}
impl Header {
    pub fn new(title: &str, root: bool, screen: Rect, t: &Theme) -> Self {
        let mut top = TopBar::new(title, false);
        top.border = false;
        top.trailing = t.px(44.);
        top.place(screen, t);
        let mut navigation = IconButton::new(if root { Icon::Close } else { Icon::ArrowLeft });
        navigation.place(Rect::new(screen.right() - t.px(50.), screen.y, t.px(44.), t.px(44.)));
        Self { top, navigation }
    }
    pub fn draw(&self, cx: &mut DrawCx) {
        self.top.draw(cx);
        let r = self.top.rect();
        cx.hline(r.bottom(), r.x, r.right(), cx.theme.hairline, crate::ui::theme::DIVIDER);
        self.navigation.draw(cx);
    }
    pub fn on_gesture(&mut self, g: &Gesture) -> bool {
        self.navigation.on_gesture(g)
    }
    pub fn is_pressed(&self) -> bool {
        self.navigation.is_pressed()
    }
}

pub(in crate::screens) fn heading(label: &str, r: Rect, cx: &mut DrawCx) {
    let t = cx.theme;
    cx.line(label, t.section.gray(0x1f), Rect { y: r.bottom() - t.px(20.), h: t.px(16.), ..r }, HAlign::Left);
}

pub(in crate::screens) fn mark(r: Rect, cx: &mut DrawCx) {
    cx.fill(r, crate::ui::theme::FILL);
}

#[cfg(feature = "desktop")]
pub(in crate::screens) fn rect_json(r: Rect) -> serde_json::Value {
    serde_json::json!({"x":r.x,"y":r.y,"w":r.w,"h":r.h})
}

/// Intrinsic outlined action with a 38px visual inside its independent 44px target.
pub(in crate::screens) fn place_action(
    button: &mut crate::ui::widgets::Button,
    x: i32,
    y: i32,
    t: &Theme,
    text: &mut crate::gfx::TextRenderer,
) -> i32 {
    let width = (text.width(&button.label, t.body.weight(Weight::SemiBold)).ceil() as i32 + t.px(26.)).max(t.px(44.));
    button.place_with_hit(Rect::new(x, y + t.px(3.), width, t.px(38.)), Rect::new(x, y, width, t.px(44.)));
    width
}

/// Shared search presentation only; hosts retain filtering, request and keyboard ownership.
pub(in crate::screens) fn place_search(
    field: &mut crate::ui::widgets::TextField,
    clear: &mut IconButton,
    s: Rect,
    t: &Theme,
) {
    field.place(Rect::new(s.x + t.px(43.), s.y + t.px(44.), s.w - t.px(93.), t.px(44.)));
    clear.place(Rect::new(s.right() - t.px(50.), s.y + t.px(44.), t.px(44.), t.px(44.)));
}
pub(in crate::screens) fn draw_search(
    field: &crate::ui::widgets::TextField,
    clear: &IconButton,
    s: Rect,
    cx: &mut DrawCx,
) {
    let t = cx.theme;
    field.draw_plain(cx);
    if !field.value().is_empty() {
        clear.draw(cx);
    }
    cx.icon(
        Icon::Search,
        Rect::new(s.x + t.px(16.), s.y + t.px(44.), t.px(17.), t.px(44.)),
        t.px(17.),
        crate::ui::theme::INK2,
    );
    cx.hline(s.y + t.px(88.), s.x + t.px(16.), s.right() - t.px(16.), t.hairline, crate::ui::theme::INK2);
}

pub(super) struct Picker {
    pub id: super::model::RowId,
    pub title: String,
    sheet: crate::ui::widgets::Sheet,
    rows: Vec<crate::ui::widgets::Button>,
    selected: Option<usize>,
    note: Option<String>,
    variants: Vec<String>,
    screen: Rect,
    fit_preview: bool,
    pager: crate::ui::widgets::Pager,
    capacity: usize,
}
impl Picker {
    pub fn new(row: &super::model::Row, screen: Rect, t: &Theme) -> Self {
        let super::model::Kind::Picker { options, selected } = &row.kind else { unreachable!("picker row") };
        let rows = options
            .iter()
            .map(|o| crate::ui::widgets::Button::control(o.name, crate::ui::widgets::ButtonKind::Text))
            .collect::<Vec<_>>();
        let height = t.px(63. + rows.len() as f32 * 44.).min(screen.h);
        let sheet = crate::ui::widgets::Sheet::docked(height, screen, ReferenceViewport::new(screen), true)
            .expect("bounded Settings picker fits");
        let mut pager = crate::ui::widgets::Pager::new(1);
        pager.reference = true;
        Self {
            id: row.id,
            title: row.label.clone(),
            sheet,
            rows,
            selected: *selected,
            note: row.note.clone(),
            variants: row.variants.clone(),
            screen,
            fit_preview: false,
            pager,
            capacity: options.len().max(1),
        }
    }
    pub fn with_fit_preview(mut self, fit: bool) -> Self {
        self.fit_preview = fit;
        self
    }
    fn visible(&self) -> std::ops::Range<usize> {
        let first = self.pager.page * self.capacity;
        first..(first + self.capacity).min(self.rows.len())
    }
    pub fn draw(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;

        let heading = t.px(if self.id == "lookup_position" { 44. } else { 51. });
        let width = if self.screen.w > self.screen.h { t.px(288.) } else { self.screen.w };
        // Measure every explanation once per layout so changing the selected value
        // cannot move the panel during an owned contact.
        let help = self
            .note
            .iter()
            .chain(&self.variants)
            .map(|n| cx.text.measure(n, t.small, Some((width - t.px(32.)) as f32)).1.ceil() as i32 + t.px(12.))
            .max()
            .unwrap_or(0);
        let fixed = heading + t.px(12.) + help;
        let bands = vec![
            super::pagination::Band { fixed: self.fit_preview.then(|| t.px(80.)), ..Default::default() };
            self.rows.len()
        ];
        let plan = super::pagination::pack(t, self.screen.h - fixed, &bands);
        let row_h = if self.fit_preview { t.px(80.) } else { plan.row };
        let paged = plan.ranges.len() > 1;
        let footer = if paged { t.px(44.) } else { 0 };
        self.capacity = plan.ranges[0].len().max(1);
        self.pager.set(self.pager.page, self.rows.len().div_ceil(self.capacity));
        let visible = self.visible();
        let height = if paged { self.screen.h } else { fixed + visible.len() as i32 * row_h };
        if let Some(sheet) =
            crate::ui::widgets::Sheet::docked(height, self.screen, ReferenceViewport::new(self.screen), true)
            && sheet.rect() != self.sheet.rect()
        {
            self.sheet = sheet;
        }
        let r = self.sheet.rect();

        for (i, b) in self.rows.iter_mut().enumerate() {
            b.place(
                if visible.contains(&i) {
                    Rect::new(
                        r.x + t.px(16.),
                        r.y + heading + (i - visible.start) as i32 * row_h,
                        r.w - t.px(32.),
                        row_h,
                    )
                } else {
                    Rect::default()
                },
                t,
            );
        }
        self.sheet.draw(cx);
        cx.line(
            &self.title,
            if self.id == "lookup_position" { t.title.size(t.px_f32(17.)) } else { t.body.weight(Weight::SemiBold) },
            Rect::new(r.x + t.px(16.), r.y + t.px(12.), r.w - t.px(32.), t.px(23.)),
            HAlign::Left,
        );
        for i in visible.clone() {
            let b = &self.rows[i];
            let selected = self.selected == Some(i);
            let (bg, fg) = crate::ui::theme::selection_colors(selected, true);
            cx.fill(b.rect(), if b.is_pressed() && !selected { crate::ui::theme::ROW } else { bg });
            let at = b.rect();
            let label = if self.fit_preview {
                Rect::new(at.x + t.px(8.), at.y + t.px(16.), at.w - t.px(80.), t.px(23.))
            } else {
                at.inset_xy(t.px(8.), 0)
            };
            cx.line(
                &b.label,
                t.body.weight(if selected { Weight::SemiBold } else { Weight::Regular }).gray(fg),
                label,
                if self.fit_preview { HAlign::Left } else { HAlign::Center },
            );
            if self.fit_preview {
                cx.line(
                    if i == 0 { "Whole image" } else { "Centered crop" },
                    t.small.gray(fg),
                    Rect { y: label.bottom(), ..label },
                    HAlign::Left,
                );
                // The image sample remains a white page, including on a selected row.
                let preview = Rect::new(at.right() - t.px(56.), at.y + t.px(10.), t.px(48.), t.px(60.));
                cx.fill(preview, crate::ui::theme::PAPER);
                super::sleep::draw_fit_preview(cx, preview, i == 1);
            }
            cx.hline(at.bottom(), at.x, at.right(), t.hairline, crate::ui::theme::RULE);
        }
        let bottom = r.y + heading + visible.len() as i32 * row_h;
        if let Some(note) = self.selected.and_then(|i| self.variants.get(i)).or(self.note.as_ref()) {
            cx.paragraph(
                note,
                t.small.gray(crate::ui::theme::INK2),
                Rect::new(r.x + t.px(16.), bottom + t.px(6.), r.w - t.px(32.), help),
                HAlign::Left,
            );
        }
        self.pager.place(Rect::new(r.x + t.px(16.), r.bottom() - footer, r.w - t.px(32.), footer), t);
        self.pager.draw(cx);
    }
    pub fn gesture(&mut self, g: &Gesture) -> Option<Option<usize>> {
        use crate::ui::widgets::sheet::PanelGesture;
        match self.sheet.route(g) {
            PanelGesture::Dismiss => return Some(None),
            PanelGesture::Consumed => return None,
            PanelGesture::Content => {}
        }
        if self.pager.on_gesture(g).is_some() {
            return None;
        }
        for i in self.visible() {
            if self.rows[i].on_gesture(g) {
                return Some(Some(i));
            }
        }
        None
    }
    #[cfg(test)]
    pub fn option_rect(&self, index: usize) -> Rect {
        self.rows[index].rect()
    }
    #[cfg(feature = "desktop")]
    pub fn capture(&self) -> serde_json::Value {
        serde_json::json!({"title":self.title,"panel":rect_json(self.sheet.rect()),"page":self.pager.page + 1,"pages":self.pager.pages,
            "options":self.visible().map(|i|serde_json::json!({"index":i,"label":self.rows[i].label,"rect":rect_json(self.rows[i].rect())})).collect::<Vec<_>>()})
    }
}

#[cfg(test)]
mod batch2_tests {
    use super::*;
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};

    #[test]
    fn long_picker_reaches_every_option_at_full_height_in_both_orientations() {
        for (w, h) in [(360, 480), (480, 360)] {
            let screen = Rect::new(0, 0, w, h);
            let t = theme(&Theme::for_dpi(167), screen);
            let row = super::super::model::Row::picker("test", "Options", vec!["Choice"; 20], Some(0))
                .note("An explanation.");
            let mut picker = Picker::new(&row, screen, &t);
            let (mut canvas, mut text, mut icons) =
                (Canvas::new(w as u32, h as u32), TextRenderer::new(), IconRenderer::default());
            let mut seen = Vec::new();
            loop {
                picker.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]));
                assert!(screen.contains_rect(&picker.sheet.rect()));
                assert_eq!(picker.pager.rect().bottom(), screen.bottom(), "pager stays at panel bottom");
                if picker.pager.page == 0 {
                    let r = picker.rows[0].rect();
                    let white_x: Vec<_> = (r.y..r.bottom() - 1)
                        .flat_map(|y| (r.x..r.right()).map(move |x| (x, y)))
                        .filter_map(|(x, y)| {
                            (canvas.gray_data()[(y * w + x) as usize] == crate::ui::theme::PAPER).then_some(x)
                        })
                        .collect();
                    let ink_center = (white_x.iter().min().unwrap() + white_x.iter().max().unwrap()) / 2;
                    assert!((ink_center - r.center().x).abs() <= t.px(3.), "selected label stays centered");
                }
                for i in picker.visible() {
                    let r = picker.rows[i].rect();
                    assert!(picker.sheet.rect().contains_rect(&r));
                    assert!(r.h >= t.px(44.));
                    seen.push(i);
                }
                if picker.pager.page + 1 == picker.pager.pages {
                    break;
                }
                // Exercise the existing arrow owner, not synthetic option selection.
                let point = crate::geom::Point::new(
                    picker.sheet.rect().right() - t.px(34.),
                    picker.sheet.rect().bottom() - t.px(34.),
                );
                picker.gesture(&Gesture::Down(point));
                picker.gesture(&Gesture::Tap(point));
                assert_eq!(picker.pager.page, seen.len() / picker.capacity);
            }
            assert_eq!(seen, (0..20).collect::<Vec<_>>());
            let i = 19;
            let point = picker.rows[i].rect().center();
            assert_eq!(picker.gesture(&Gesture::Tap(point)), None, "a stale release has no owned Down");
            picker.gesture(&Gesture::Down(point));
            assert_eq!(picker.gesture(&Gesture::Tap(point)), Some(Some(i)));
        }
    }
}
