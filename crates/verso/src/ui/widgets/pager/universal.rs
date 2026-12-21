//! Frozen Universal Pagination presentation and typed intents. The host owns
//! Collection; this widget owns only geometry, presses and an unconfirmed field.
//! UP01 moves only the bar to a safe parent; UP02 measures exact numbers; UP03
//! never fabricates an unknown maximum. Legacy Pager callers remain unchanged.
use super::collection::{Collection, Navigation};
use crate::geom::Rect;
use crate::gfx::{HAlign, Icon, TextRenderer, TextStyle};
use crate::platform::TextInput;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{DISABLED_BORDER, DISABLED_TEXT, DIVIDER, INK, PAPER, SECONDARY, Theme, TypeRole};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::{IconButton, Keyboard, Slider, SliderEvent, TextField};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Variant {
    #[default]
    Standard,
    Compact,
    Rail,
    PassiveNumeric,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    Consumed,
    Open,
    Collapse,
    Navigate(Navigation),
    Slide(usize),
    Invalid(String),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Touch {
    #[default]
    None,
    Bar,
    Outside,
    Keyboard,
    Collapsed,
}
/// Safe drawing allocations supplied by the collection host.
#[derive(Clone, Copy)]
pub struct Placement {
    pub owner: Rect,
    pub parent: Rect,
    pub screen: Rect,
    pub centered: bool,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Geometry {
    pub collapsed: Rect,
    pub counter: Rect,
    pub bar: Rect,
    pub level: Option<u8>,
    pub field: Rect,
    pub field_hit: Rect,
    pub total: Rect,
    pub return_hit: Rect,
    pub slider: Rect,
    pub previous: Rect,
    pub next: Rect,
    pub first: Rect,
    pub last: Rect,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisualState {
    editing: bool,
    draft: String,
    pressed: [bool; 6],
    dragging: bool,
    keyboard: Option<(bool, usize, bool, u8, Option<usize>)>,
}
pub struct UniversalPagination {
    pub variant: Variant,
    pub geometry: Geometry,
    pub fit_error: Option<String>,
    pub field: TextField,
    keyboard: Option<Keyboard>,
    previous: IconButton,
    next: IconButton,
    first: IconButton,
    last: IconButton,
    slider: Slider,
    counter_press: Press,
    return_press: Press,
    touch: Touch,
    editing: bool,
    dots: bool,
    can_expand: bool,
    wrap_compact: bool,
    trailing_dots: bool,
    collapsed_arrows: bool,
}
impl Default for UniversalPagination {
    fn default() -> Self {
        Self::new(Variant::Standard)
    }
}
impl UniversalPagination {
    pub fn new(variant: Variant) -> Self {
        Self {
            variant,
            geometry: Geometry::default(),
            fit_error: None,
            field: TextField::contextual(""),
            keyboard: None,
            previous: IconButton::control(Icon::PaginationPrevious),
            next: IconButton::control(Icon::PaginationNext),
            first: IconButton::control(Icon::PaginationFirst),
            last: IconButton::control(Icon::PaginationLast),
            slider: Slider::pagination(),
            counter_press: Press::default(),
            return_press: Press::default(),
            touch: Touch::None,
            editing: false,
            dots: false,
            can_expand: false,
            wrap_compact: false,
            trailing_dots: false,
            collapsed_arrows: false,
        }
    }
    /// A host such as Notes can retain arrows without changing passive Home/Library docks.
    pub fn with_collapsed_arrows(mut self) -> Self {
        self.collapsed_arrows = true;
        self
    }
    /// Compact hosts with a fixed slot may reuse the rail's exact-number line wrapping.
    /// This does not move the collapsed owner or invoke expanded UP01 fallback.
    pub fn with_compact_wrap(mut self) -> Self {
        self.wrap_compact = true;
        self
    }
    /// Home/Library portrait docks align passive ink to the content trailing inset.
    /// Numeric targets keep centered text and the accepted intrinsic sizing.
    pub fn with_trailing_dots(mut self) -> Self {
        self.trailing_dots = true;
        self
    }
    /// Hosts may share the widget across ordinary dock and temporary Search.
    pub fn set_trailing_dots(&mut self, trailing: bool) {
        self.trailing_dots = trailing;
    }
    fn style(t: &Theme, size: f32, strong: bool) -> TextStyle {
        t.text(if strong { TypeRole::Value } else { TypeRole::Body })
            .size(t.px_f32(size))
            .leading(1.0)
            .tabular_numbers()
    }
    pub(super) fn indicator_width(t: &Theme, text: &mut TextRenderer, page: usize, total: Option<usize>) -> i32 {
        let max = total.unwrap_or(page).max(page);
        let width = if max >= 100 {
            text.width(
                &format!("{max} / {}", total.map_or_else(|| "…".into(), |n| n.to_string())),
                Self::style(t, 12., true),
            )
            .ceil() as i32
                + t.px(6.)
        } else {
            0
        };
        t.px(if max >= 100 { 64. } else { 48. }).max(width)
    }
    pub fn draft(&self) -> Option<crate::ui::widgets::text_field::EditState> {
        self.editing.then(|| self.field.state())
    }
    pub fn restore_draft(
        &mut self,
        draft: &Option<crate::ui::widgets::text_field::EditState>,
        c: &Collection,
        screen: Rect,
        t: &Theme,
    ) {
        if let Some(draft) = draft
            && c.expanded
        {
            self.edit(c, screen, t);
            self.field.restore(draft);
        }
    }
    pub fn editing(&self) -> bool {
        self.editing
    }
    pub fn visual_state(&self) -> VisualState {
        VisualState {
            editing: self.editing,
            draft: self.field.value().to_owned(),
            pressed: [
                self.previous.is_pressed(),
                self.next.is_pressed(),
                self.first.is_pressed(),
                self.last.is_pressed(),
                self.counter_press.is_down(),
                self.return_press.is_down(),
            ],
            dragging: self.slider.is_dragging(),
            keyboard: self.keyboard.as_ref().map(Keyboard::visual_state),
        }
    }
    fn rail_lines(label: &str, width: i32, t: &Theme, text: &mut TextRenderer) -> Option<Vec<String>> {
        let style = Self::style(t, 12.0, true);
        let mut lines = Vec::new();
        let mut line = String::new();
        for word in label.split_whitespace() {
            if text.width(word, style).ceil() as i32 > width {
                return None;
            }
            let next = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if text.width(&next, style).ceil() as i32 > width {
                lines.push(line);
                line = word.to_owned();
            } else {
                line = next;
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        (lines.len() as i32 * t.px(12.0) <= t.px(44.0)).then_some(lines)
    }
    /// All rectangles are native pixels, from the host's uniform reference theme.
    /// Safe parent and owner are explicit allocations, never inferred screen ownership.
    pub fn place(&mut self, placement: Placement, c: &Collection, t: &Theme, text: &mut TextRenderer) {
        let Placement { owner, parent, screen, centered } = placement;
        let old = self.geometry;
        self.geometry = Geometry::default();
        self.fit_error = None;
        let total = c.bounds.total();
        if total.is_some_and(|n| n <= 1) {
            self.cancel_edit();
            return;
        }
        let compact = matches!(self.variant, Variant::Compact | Variant::Rail);
        let arrows = !compact || self.collapsed_arrows;
        self.dots = self.variant != Variant::PassiveNumeric && total.is_some_and(|n| n <= 3);
        self.can_expand = self.variant != Variant::PassiveNumeric && !self.dots && total.is_some();
        if !self.can_expand {
            self.counter_press = Press::default();
        }
        if !c.return_enabled() {
            self.return_press = Press::default();
        }
        let max = total.unwrap_or(c.requested).max(c.requested);
        let label = format!("{max} / {}", total.map_or_else(|| "…".into(), |n| n.to_string()));
        let measured = text.width(&label, Self::style(t, 12.0, true)).ceil() as i32 + t.px(6.0);
        let center_w = if self.variant == Variant::Compact && self.dots && self.trailing_dots {
            let n = total.unwrap_or(2);
            t.px(6. * n as f32 + 7. * (n - 1) as f32)
        } else if compact {
            if self.variant == Variant::Rail {
                t.px(46.0)
            } else {
                if self.wrap_compact {
                    t.px(64.0).max(measured).min(owner.w - if arrows { t.px(72.) } else { 0 })
                } else {
                    t.px(64.0).max(measured)
                }
            }
        } else {
            Self::indicator_width(t, text, c.requested, total)
        };
        let width = center_w + if arrows { t.px(72.0) } else { 0 };
        let collapsed = if centered {
            owner.center_box(width, t.px(44.0))
        } else {
            Rect::new(owner.right() - width, owner.bottom() - t.px(44.0), width, t.px(44.0))
        };
        let rail_fits = !(self.variant == Variant::Rail || (self.variant == Variant::Compact && self.wrap_compact))
            || Self::rail_lines(&label, center_w, t, text).is_some();
        if !rail_fits {
            self.fit_error = Some("Exact numbers cannot fit the fixed Library rail at the approved typography".into());
        } else if width > owner.w || owner.h < t.px(44.0) {
            self.fit_error = Some("Exact pagination does not fit the owning allocation".into());
        } else {
            self.geometry.collapsed = collapsed;
            self.geometry.counter =
                Rect::new(collapsed.x + if arrows { t.px(36.0) } else { 0 }, collapsed.y, center_w, collapsed.h);
            if arrows {
                self.geometry.previous = Rect::new(collapsed.x, collapsed.y, t.px(36.0), collapsed.h);
                self.geometry.next = Rect::new(collapsed.right() - t.px(36.0), collapsed.y, t.px(36.0), collapsed.h);
            }
        }
        if c.expanded && self.can_expand {
            let origin = c.origin.unwrap_or(c.displayed);
            let value_style = Self::style(t, 16.0, true);
            let field_w = t.px(52.0).max(text.width(&max.to_string(), value_style).ceil() as i32 + t.px(16.0));
            let total_w = t.px(34.0).max(text.width(&format!("/ {max}"), Self::style(t, 13.0, false)).ceil() as i32);
            let region = field_w + t.px(6.0) + total_w;
            let return_extra = (text.width(&origin.to_string(), Self::style(t, 13.0, true))
                - text.width("999", Self::style(t, 13.0, true)))
            .ceil()
            .max(0.0) as i32;
            let extra = region - t.px(92.0) + return_extra;
            let level = |w: i32| {
                [(1, 422.0), (2, 354.0), (3, 266.0)]
                    .into_iter()
                    .find(|(_, min)| w >= t.px(*min) + extra)
                    .map(|(n, _)| n)
            };
            let surface = if level(owner.w).is_some() {
                Some(owner)
            } else if level(parent.w).is_some() {
                Some(parent)
            } else {
                None
            };
            if let Some(surface) = surface {
                let level = level(surface.w).unwrap();
                let bottom = if self.editing {
                    self.keyboard.as_ref().map_or(surface.bottom(), |k| k.rect().y)
                } else {
                    surface.bottom()
                };
                let bar = Rect::new(surface.x, bottom - t.px(93.0), surface.w, t.px(93.0));
                if bar.y < screen.y {
                    self.fit_error = Some("Expanded pagination and keyboard exceed safe height".into());
                } else {
                    self.geometry.bar = bar;
                    self.geometry.level = Some(level);
                    let row_y = bar.y + t.px(47.0);
                    let mut x = bar.right() - t.px(2.0);
                    let button = t.px(44.0);
                    if level != 3 {
                        x -= button;
                        self.geometry.last = Rect::new(x, row_y, button, button);
                    }
                    x -= button;
                    self.geometry.next = Rect::new(x, row_y, button, button);
                    x -= region;
                    self.geometry.field_hit = Rect::new(x, row_y, field_w, button);
                    self.geometry.field = self.geometry.field_hit.center_box(field_w, t.px(34.0));
                    self.geometry.total = Rect::new(x + field_w + t.px(6.0), row_y, total_w, button);
                    x -= button;
                    self.geometry.previous = Rect::new(x, row_y, button, button);
                    if level != 3 {
                        x -= button;
                        self.geometry.first = Rect::new(x, row_y, button, button);
                    }
                    self.geometry.return_hit = Rect::new(
                        bar.x + t.px(6.0),
                        row_y,
                        t.px(if level == 1 { 132.0 } else { 64.0 }) + return_extra,
                        button,
                    );
                    let max_w = t.px(28.0).max(text.width(&max.to_string(), Self::style(t, 11.0, false)).ceil() as i32);
                    self.geometry.slider = Rect::new(
                        bar.x + t.px(56.0) - t.px(6.5),
                        bar.y + t.px(1.0),
                        bar.w - t.px(56.0 + 28.0) + t.px(13.0) - max_w,
                        t.px(44.0),
                    );
                }
            } else {
                self.fit_error = Some("Neither owner nor safe parent fits expanded pagination".into());
            }
        }
        if old.bar != self.geometry.bar || old.collapsed != self.geometry.collapsed {
            self.touch = Touch::None;
            self.counter_press = Press::default();
            self.return_press = Press::default();
            self.previous = IconButton::control(Icon::PaginationPrevious);
            self.next = IconButton::control(Icon::PaginationNext);
            self.first = IconButton::control(Icon::PaginationFirst);
            self.last = IconButton::control(Icon::PaginationLast);
            self.slider = Slider::pagination();
        }
        self.previous.place(self.geometry.previous);
        self.next.place(self.geometry.next);
        self.first.place(self.geometry.first);
        self.last.place(self.geometry.last);
        let expanded = !self.geometry.bar.is_empty();
        for b in [&mut self.previous, &mut self.next, &mut self.first, &mut self.last] {
            b.size = Some(t.px(if expanded { 16.0 } else { 15.0 }));
        }
        self.previous.enabled = c.requested > 1;
        self.first.enabled = c.requested > 1;
        self.next.enabled = c.requested < c.bounds.available();
        self.last.enabled = self.next.enabled;
        if expanded {
            self.field.place_with_hit(self.geometry.field, self.geometry.field_hit);
            self.slider.place_pagination(self.geometry.slider, t);
            if !self.slider.is_dragging() {
                self.slider.value = (c.requested - 1) as f32 / (c.bounds.available().max(2) - 1) as f32;
            }
        }
    }
    pub fn cancel_edit(&mut self) {
        self.editing = false;
        self.keyboard = None;
        self.field.focused = false;
    }
    fn edit(&mut self, c: &Collection, screen: Rect, t: &Theme) {
        self.field.limit = Some(c.bounds.available().to_string().len());
        self.field.set_value(&c.requested.to_string());
        self.field.focused = true;
        self.editing = true;
        let mut keyboard = Keyboard::numeric();
        keyboard.visible = true;
        keyboard.place(screen, t);
        self.keyboard = Some(keyboard);
    }
    pub fn input(&mut self, input: &TextInput, c: &Collection) -> Option<Intent> {
        if !self.editing {
            return None;
        }
        match input {
            TextInput::Dismiss => {
                self.cancel_edit();
                Some(Intent::Consumed)
            }
            TextInput::Submit => {
                let page = self.field.integer(1, c.bounds.total().unwrap_or(0) as u64);
                self.cancel_edit();
                Some(page.map_or_else(
                    || Intent::Invalid(format!("Enter a page from 1 to {}", c.bounds.available())),
                    |p| Intent::Navigate(Navigation::Page(p as usize)),
                ))
            }
            _ => {
                self.field.edit(input);
                Some(Intent::Consumed)
            }
        }
    }
    /// A touch is latched on Down. Keyboard/outside dismissal consumes the
    /// complete sequence, even if its lift crosses another layer's control.
    pub fn on_gesture(&mut self, g: &Gesture, c: &Collection, screen: Rect, t: &Theme) -> Option<Intent> {
        if let Gesture::Down(p) = g {
            self.touch = if self.editing {
                Touch::Keyboard
            } else if !self.geometry.bar.is_empty() {
                if self.geometry.bar.contains(*p) { Touch::Bar } else { Touch::Outside }
            } else if self.geometry.collapsed.contains(*p) {
                Touch::Collapsed
            } else {
                Touch::None
            };
        }
        let touch = self.touch;
        if g.ends_touch() {
            self.touch = Touch::None;
        }
        match touch {
            Touch::Keyboard => {
                let input = self.keyboard.as_mut().and_then(|k| k.on_gesture(g, t));
                input.and_then(|i| self.input(&i, c)).or(Some(Intent::Consumed))
            }
            Touch::Outside => Some(if matches!(g, Gesture::Tap(p) if !self.geometry.bar.contains(*p)) {
                Intent::Collapse
            } else {
                Intent::Consumed
            }),
            Touch::None => None,
            Touch::Bar | Touch::Collapsed => {
                if touch == Touch::Bar {
                    if let Some(event) = self.slider.on_gesture(g) {
                        let value = match event {
                            SliderEvent::Moved(v) | SliderEvent::Released(v) => v,
                        };
                        let page =
                            1 + ((c.bounds.available().saturating_sub(1)) as f64 * value as f64).round() as usize;
                        return Some(Intent::Slide(page));
                    }
                    if self.field.on_gesture(g) {
                        self.edit(c, screen, t);
                        return Some(Intent::Consumed);
                    }
                    if c.return_enabled()
                        && self.return_press.on_gesture(g, self.geometry.return_hit) == Some(PressEvent::Tap)
                    {
                        return Some(Intent::Navigate(Navigation::Return));
                    }
                    if !self.geometry.first.is_empty() && self.first.on_gesture(g) {
                        return Some(Intent::Navigate(Navigation::First));
                    }
                    if !self.geometry.last.is_empty() && self.last.on_gesture(g) {
                        return Some(Intent::Navigate(Navigation::Last));
                    }
                } else if self.can_expand
                    && self.counter_press.on_gesture(g, self.geometry.counter) == Some(PressEvent::Tap)
                {
                    return Some(if c.expanded { Intent::Collapse } else { Intent::Open });
                }
                if self.previous.on_gesture(g) {
                    return Some(Intent::Navigate(Navigation::Previous));
                }
                if self.next.on_gesture(g) {
                    return Some(Intent::Navigate(Navigation::Next));
                }
                Some(Intent::Consumed)
            }
        }
    }
    /// One collapsed indicator shared by collections and whole-line text sheets.
    pub(super) fn draw_indicator(cx: &mut DrawCx, rect: Rect, page: usize, total: Option<usize>, dots: bool) {
        let t = cx.theme;
        if dots {
            let count = total.unwrap_or(0);
            let pitch = t.px(13.);
            let start = rect.center().x - (count.saturating_sub(1) as i32 * pitch) / 2;
            for i in 0..count {
                let x = (start + i as i32 * pitch) as f32;
                let y = rect.center().y as f32;
                cx.canvas.fill_circle(x, y, t.px_f32(3.), if i + 1 == page { INK } else { PAPER });
                cx.canvas.stroke_circle(x, y, t.px_f32(3.), t.px_f32(1.25), INK);
            }
        } else {
            let label = format!("{page} / {}", total.map_or_else(|| "…".into(), |n| n.to_string()));
            cx.line(&label, Self::style(t, 12., true), rect, HAlign::Center);
        }
    }
    pub fn draw(&mut self, cx: &mut DrawCx, c: &Collection) {
        let t = cx.theme;
        let geo = self.geometry;
        if !geo.bar.is_empty() {
            cx.fill(geo.bar, PAPER);
            cx.fill(Rect::new(geo.bar.x, geo.bar.y, geo.bar.w, t.px(1.0)), DIVIDER);
            self.slider.draw(cx);
            let row = Rect::new(geo.bar.x + t.px(16.0), geo.slider.y, t.px(28.0), geo.slider.h);
            cx.line("1", Self::style(t, 11.0, false).gray(SECONDARY), row, HAlign::Left);
            cx.line(
                &c.bounds.available().to_string(),
                Self::style(t, 11.0, false).gray(SECONDARY),
                Rect::new(
                    geo.slider.right() + t.px(5.5),
                    row.y,
                    geo.bar.right() - t.px(16.0) - geo.slider.right() - t.px(5.5),
                    row.h,
                ),
                HAlign::Right,
            );
            if !geo.first.is_empty() {
                self.first.draw(cx);
                self.last.draw(cx);
            }
            self.previous.draw(cx);
            self.next.draw(cx);
            cx.canvas.stroke_rounded_rect(
                geo.field,
                t.px_f32(3.0),
                t.px_f32(if self.editing { 2.0 } else { 1.25 }),
                INK,
            );
            let value = if self.editing { self.field.value().to_owned() } else { c.requested.to_string() };
            cx.line(&value, Self::style(t, 16.0, true), geo.field, HAlign::Center);
            if self.editing {
                let w = cx.text.width(&value, Self::style(t, 16.0, true)).ceil() as i32;
                cx.fill(
                    Rect::new(
                        geo.field.center().x + w / 2 + t.px(2.0),
                        geo.field.center().y - t.px(9.0),
                        t.px(1.5),
                        t.px(18.0),
                    ),
                    INK,
                );
            }
            cx.line(
                &format!("/ {}", c.bounds.available()),
                Self::style(t, 13.0, false).gray(SECONDARY),
                geo.total,
                HAlign::Center,
            );
            let enabled = c.return_enabled();
            let icon = Rect::new(geo.return_hit.x + t.px(10.0), geo.return_hit.y, t.px(16.0), geo.return_hit.h);
            cx.icon(Icon::PaginationReturn, icon, t.px(16.0), if enabled { INK } else { DISABLED_BORDER });
            let label = if geo.level == Some(1) {
                format!("Return to {}", c.origin.unwrap_or(c.displayed))
            } else {
                c.origin.unwrap_or(c.displayed).to_string()
            };
            let x = icon.right() + t.px(if geo.level == Some(1) { 7.0 } else { 5.0 });
            cx.line(
                &label,
                Self::style(t, 13.0, geo.level != Some(1)).gray(if enabled { INK } else { DISABLED_TEXT }),
                Rect::new(x, icon.y, geo.return_hit.right() - x, icon.h),
                HAlign::Left,
            );
            if c.pending.is_some() {
                let message = "Loading page…";
                let st = Self::style(t, 11.0, false).gray(SECONDARY);
                let w = cx.text.width(message, st).ceil() as i32 + t.px(8.0);
                let rect = Rect::new(geo.bar.right() - w, geo.bar.y - t.px(18.0), w, t.px(18.0));
                cx.fill(rect, PAPER);
                cx.line(message, st, rect, HAlign::Center);
            }
        } else if !geo.collapsed.is_empty() {
            if !matches!(self.variant, Variant::Compact | Variant::Rail) || self.collapsed_arrows {
                self.previous.draw(cx);
                self.next.draw(cx);
            }
            if self.dots {
                Self::draw_indicator(cx, geo.counter, c.displayed, c.bounds.total(), true);
            } else {
                let label =
                    format!("{} / {}", c.requested, c.bounds.total().map_or_else(|| "…".into(), |n| n.to_string()));
                if self.variant == Variant::Rail || (self.variant == Variant::Compact && self.wrap_compact) {
                    if let Some(lines) = Self::rail_lines(&label, geo.counter.w, t, cx.text) {
                        let h = t.px(12.0);
                        let y = geo.counter.center().y - lines.len() as i32 * h / 2;
                        for (i, line) in lines.iter().enumerate() {
                            cx.line(
                                line,
                                Self::style(t, 12.0, true),
                                Rect::new(geo.counter.x, y + i as i32 * h, geo.counter.w, h),
                                HAlign::Center,
                            );
                        }
                    }
                } else {
                    Self::draw_indicator(cx, geo.counter, c.requested, c.bounds.total(), false);
                }
            }
        }
        if let Some(k) = &self.keyboard {
            k.draw(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::collection::Bounds;
    use super::*;
    use crate::geom::Point;
    use crate::ui::layout::ReferenceViewport;
    fn theme(w: i32, h: i32, dpi: u32) -> Theme {
        Theme::for_dpi(dpi).with_reference(ReferenceViewport::new(Rect::new(0, 0, w, h)))
    }
    fn layout(p: &mut UniversalPagination, c: &Collection, t: &Theme, width: f32, parent: f32) {
        let mut text = TextRenderer::new();
        let screen = Rect::new(0, 0, t.px(parent), t.px(480.0));
        p.place(
            Placement { owner: Rect::new(0, 0, t.px(width), screen.h), parent: screen, screen, centered: false },
            c,
            t,
            &mut text,
        );
    }
    #[test]
    fn numeric_ink_centers_in_its_region_without_consumer_offsets() {
        use crate::gfx::Canvas;
        let t = theme(360, 480, 300);
        let mut text = TextRenderer::new();
        for label in
            ["1 / 9", "1 / 68", "12 / 68", "1 / 999", "111 / 999", "888 / 999", "1000 / 12000", "1234567 / 1234567"]
        {
            let mut canvas = Canvas::new(300, 60);
            let style = UniversalPagination::style(&t, 12., true);
            text.line(&mut canvas, label, style, Rect::new(0, 0, 300, 60), HAlign::Center);
            let gray = canvas.gray_data();
            let xs: Vec<_> = (0..300).filter(|x| (0..60).any(|y| gray[y * 300 + x] < 128)).collect();
            let center = (*xs.first().unwrap() + *xs.last().unwrap()) as f32 / 2.;
            assert!((center - 150.).abs() <= 1., "{label}: {center}");
            println!(
                "ALIGN {}",
                serde_json::json!({"label":label,"advance":text.width(label,style),"ink":[xs.first(),xs.last()]})
            );
        }
    }
    #[test]
    fn counter_regions_use_actual_navigation_centerlines_and_stable_tiers() {
        for (w, h, dpi) in [(360, 480, 300), (480, 360, 300), (600, 800, 167), (1236, 1648, 300), (1648, 1236, 300)] {
            let t = theme(w, h, dpi);
            for host in [264., 280., 360., 480.] {
                for total in [9, 68, 100, 999, 12000, 1234567] {
                    let mut p = UniversalPagination::default();
                    let mut prior = None;
                    for current in [1, 9, 10, 111, total].into_iter().filter(|n| *n <= total) {
                        let mut c = Collection::new(1, 6, Bounds::Known(total), current);
                        layout(&mut p, &c, &t, host, 480.);
                        let g = p.geometry;
                        assert!((2 * g.counter.center().x - g.previous.center().x - g.next.center().x).abs() <= 2);
                        if total >= 100 {
                            assert!(g.counter.w >= t.px(64.));
                        }
                        if let Some(old) = prior {
                            assert_eq!(g.counter, old);
                        }
                        prior = Some(g.counter);
                        c.open();
                        layout(&mut p, &c, &t, host, 480.);
                        let e = p.geometry;
                        if !e.bar.is_empty() {
                            let center = (e.field_hit.x + e.total.right()) as f32 / 2.;
                            let arrows = (e.previous.center().x + e.next.center().x) as f32 / 2.;
                            assert!((center - arrows).abs() <= 1.5);
                        }
                        println!(
                            "P01_GEOMETRY {}",
                            serde_json::json!({"viewport":[w,h,dpi],"host":host,"total":total,"current":current,"counter":[g.counter.x,g.counter.w],"previous_center":g.previous.center().x,"next_center":g.next.center().x,"expanded_level":e.level,"field":[e.field.x,e.field.w],"suffix":[e.total.x,e.total.w],"fit_error":p.fit_error})
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn counts_dots_numeric_boundaries_and_exact_growth_share_chevron_anchors() {
        let t = theme(360, 480, 300);
        let mut p = UniversalPagination::default();
        let mut previous = None;
        for n in [0, 1, 2, 3, 4, 68, 99, 100, 999, 1200, 1234567] {
            let c = Collection::new(1, 6, Bounds::Known(n), 1);
            layout(&mut p, &c, &t, 360.0, 360.0);
            if n < 2 {
                assert!(p.geometry.collapsed.is_empty());
                continue;
            }
            assert_eq!(p.dots, n < 4);
            assert_eq!(p.can_expand, n >= 4);
            assert!(!p.previous.enabled);
            assert!(p.next.enabled);
            println!(
                "PAGINATION_COUNTER {}",
                serde_json::json!({"pages":n,"center_width":p.geometry.counter.w,"previous_center":p.geometry.previous.center().x,"next_center":p.geometry.next.center().x})
            );
            assert_eq!(p.geometry.next.right(), t.px(360.0));
            if n < 100 {
                if let Some(anchor) = previous {
                    assert_eq!(p.geometry.previous, anchor);
                }
                previous = Some(p.geometry.previous);
            } else {
                assert!(p.geometry.counter.w >= t.px(64.0));
            }
            assert!(p.geometry.previous.right() <= p.geometry.counter.x);
            assert!(p.geometry.counter.right() <= p.geometry.next.x);
        }
        let c = Collection::new(1, 6, Bounds::Known(1200), 1200);
        layout(&mut p, &c, &t, 360.0, 360.0);
        assert!(!p.next.enabled);
        assert!(p.previous.enabled);
    }
    #[test]
    fn measured_adaptation_parent_fallback_and_large_fields_keep_independent_targets() {
        let t = theme(480, 360, 300);
        let mut p = UniversalPagination::default();
        let mut c = Collection::new(1, 6, Bounds::Known(68), 12);
        c.open();
        for (width, parent, expected, bar_width) in [
            (480., 480., Some(1), 480.),
            (360., 480., Some(2), 360.),
            (288., 480., Some(3), 288.),
            (264., 480., Some(1), 480.),
            (264., 265., None, 0.),
        ] {
            layout(&mut p, &c, &t, width, parent);
            assert_eq!(p.geometry.level, expected);
            assert_eq!(p.geometry.bar.w, t.px(bar_width));
            if expected.is_some() {
                assert!(
                    p.geometry.return_hit.right() + t.px(8.0)
                        <= if expected == Some(3) { p.geometry.previous.x } else { p.geometry.first.x }
                );
                assert_eq!(p.geometry.field.h, t.px(34.0));
                assert_eq!(p.geometry.field_hit.h, t.px(44.0));
                assert!(p.geometry.previous.right() <= p.geometry.field_hit.x);
                assert!(p.geometry.field_hit.right() <= p.geometry.total.x);
                assert!(p.geometry.total.right() <= p.geometry.next.x);
                assert_eq!(p.geometry.first.is_empty(), expected == Some(3));
            }
        }
        c.reconfigure(1, 0, 6, Bounds::Known(12000));
        layout(&mut p, &c, &t, 360., 480.);
        assert_eq!(p.geometry.level, Some(3));
        assert!(p.geometry.field.w > t.px(52.0));
    }
    #[test]
    fn correction_respects_host_specific_collapsed_arrow_presentation() {
        let t = theme(360, 480, 300);
        let c = Collection::new(1, 6, Bounds::Known(68), 1);
        for variant in [Variant::Compact, Variant::Rail, Variant::Standard] {
            let mut passive = UniversalPagination::new(variant);
            layout(&mut passive, &c, &t, 136., 360.);
            assert_eq!(passive.geometry.previous.is_empty(), variant != Variant::Standard);
            assert_eq!(passive.geometry.next.is_empty(), variant != Variant::Standard);
            assert_eq!(passive.geometry.collapsed.bottom(), t.px(480.));
        }
        let mut notes = UniversalPagination::new(Variant::Compact).with_compact_wrap().with_collapsed_arrows();
        layout(&mut notes, &c, &t, 136., 360.);
        assert!(notes.fit_error.is_none());
        assert_eq!(notes.geometry.previous.w, t.px(36.));
        assert_eq!(notes.geometry.counter.w, t.px(64.));
        assert_eq!(notes.geometry.next.h, t.px(44.));
    }

    #[test]
    fn compact_rail_passive_numeric_and_unknown_do_not_invent_actions() {
        let t = theme(360, 480, 300);
        for variant in [Variant::Compact, Variant::Rail, Variant::PassiveNumeric, Variant::Standard] {
            let mut p = UniversalPagination::new(variant);
            for bounds in [Bounds::Known(2), Bounds::Known(68), Bounds::Unknown { available: 12 }] {
                let c = Collection::new(1, 6, bounds, 12);
                layout(&mut p, &c, &t, 360., 360.);
                assert!(p.geometry.bar.is_empty());
                assert_eq!(p.can_expand, variant != Variant::PassiveNumeric && bounds == Bounds::Known(68));
                assert_eq!(p.dots, variant != Variant::PassiveNumeric && bounds == Bounds::Known(2));
                assert_eq!(p.geometry.previous.is_empty(), matches!(variant, Variant::Compact | Variant::Rail));
                if bounds.total().is_none() {
                    assert!(!p.next.enabled);
                    assert_eq!(c.target(Navigation::Last), None);
                }
            }
        }
    }
    #[test]
    fn integer_validation_draft_isolation_cancel_and_keyboard_first_consumption() {
        let t = theme(360, 480, 300);
        let screen = Rect::new(0, 0, 360, 480);
        let mut c = Collection::new(1, 6, Bounds::Known(12000), 12);
        c.open();
        let mut p = UniversalPagination::default();
        layout(&mut p, &c, &t, 360., 360.);
        for draft in ["", "0", "12001", "1.5", "-1", "18446744073709551616"] {
            p.edit(&c, screen, &t);
            p.field.set_value(draft);
            assert_eq!(c.requested, 12);
            assert!(matches!(p.input(&TextInput::Submit, &c), Some(Intent::Invalid(_))));
            assert!(!p.editing());
        }
        // A real numeric-key press changes visual state before it edits.
        p.edit(&c, screen, &t);
        p.field.set_value("");
        let key = Point::new(60, 310);
        let before = p.visual_state();
        p.on_gesture(&Gesture::Down(key), &c, screen, &t);
        assert_ne!(p.visual_state(), before);
        p.on_gesture(&Gesture::Tap(key), &c, screen, &t);
        assert_eq!(p.field.value(), "1");
        p.edit(&c, screen, &t);
        p.field.set_value("1000");
        assert_eq!(p.input(&TextInput::Submit, &c), Some(Intent::Navigate(Navigation::Page(1000))));
        p.edit(&c, screen, &t);
        p.field.set_value("99");
        layout(&mut p, &c, &t, 360., 360.);
        let outside = Point::new(10, 10);
        assert_eq!(p.on_gesture(&Gesture::Down(outside), &c, screen, &t), Some(Intent::Consumed));
        assert_eq!(p.on_gesture(&Gesture::Tap(outside), &c, screen, &t), Some(Intent::Consumed));
        assert!(!p.editing());
        assert!(c.expanded);
        assert_eq!(c.requested, 12);
        layout(&mut p, &c, &t, 360., 360.);
        p.on_gesture(&Gesture::Down(outside), &c, screen, &t);
        assert_eq!(p.on_gesture(&Gesture::Tap(outside), &c, screen, &t), Some(Intent::Collapse));
    }
    #[test]
    fn reference_scaling_is_uniform_across_six_viewports() {
        for (w, h, dpi) in [
            (600, 800, 167),
            (800, 600, 167),
            (1236, 1648, 300),
            (1648, 1236, 300),
            (1860, 2480, 300),
            (2480, 1860, 300),
        ] {
            let t = theme(w, h, dpi);
            let mut c = Collection::new(1, 6, Bounds::Known(1200), 1000);
            c.open();
            let mut p = UniversalPagination::default();
            let width = if w > h { 480.0 } else { 360.0 };
            layout(&mut p, &c, &t, width, width);
            println!(
                "PAGINATION_GEOMETRY {}",
                serde_json::json!({"viewport":[w,h,dpi],"bar_height":p.geometry.bar.h,"level":p.geometry.level,"field":[p.geometry.field.w,p.geometry.field.h],"field_hit":[p.geometry.field_hit.w,p.geometry.field_hit.h],"counter_width":p.geometry.counter.w,"return_width":p.geometry.return_hit.w,"chevron_hit_width":p.geometry.next.w})
            );
            assert!(p.fit_error.is_none());
            assert_eq!(p.geometry.bar.h, t.px(93.0));
            assert!((p.geometry.field_hit.h as f32 / t.px_f32(44.0) - 1.0).abs() < 0.02);
        }
    }
}
