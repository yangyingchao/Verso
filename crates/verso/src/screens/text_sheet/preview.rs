//! A temporary comparison. Only Use font emits a family name to the calling editor.
use super::*;
use crate::gfx::{TextRenderer, TextStyle, Weight};
use crate::platform::{KeyAction, TextInput};
use crate::screens::navigation::{Header, Navigation};
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{DIVIDER, TypeRole};
use crate::ui::widgets::{Button, ButtonKind, Keyboard, KeyboardLayout, TextField, text_field::EditState};

const SAMPLES: &[(&str, &str)] = &[
    ("English", "At dusk the river turns silver. A narrow footbridge leads to the old library. 0123456789"),
    ("Tiếng Việt", "Buổi chiều, nắng trải trên những mái ngói cũ. Một chiếc lá khẽ rơi xuống mặt hồ."),
    ("Cyrillic", "Тихий вечер. За окном чуть слышно шелестят листья."),
    ("Greek", "Το φως του ήλιου χαϊδεύει τη θάλασσα."),
    ("Arabic", "يمرّ النسيم بين الأشجار، ويغمر ضوء القمر النهر."),
    ("Japanese", "静かな夜、月の光が山と川を照らす。"),
    ("Chinese", "山間的微風吹過，月光灑在河面上。"),
    ("Symbols", "Æ Ø ß Œ ł ğ Ş İ ñ ă ỗ — “…” € £ ¥ № ¼ ½ ¾"),
];
const STYLES: [&str; 3] = ["Regular", "Bold", "Italic"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Draft {
    pair: [String; 2],
    sample: usize,
    custom: String,
    size: i32,
    style: usize,
    choosing: Option<usize>,
    edit: Option<EditState>,
    keyboard: crate::ui::widgets::keyboard::KeyboardState,
}
pub(crate) enum Outcome {
    Back,
    Close,
    Use(String),
}

struct Card {
    choose: Button,
    use_font: Button,
    sample: Rect,
    note: Rect,
}
fn button(label: &str, kind: ButtonKind, r: Rect, t: &Theme) -> Button {
    let mut b = Button::control(label, kind);
    b.content_padding(t.px(5.));
    b.place_with_hit(r.inset_xy(0, t.px(4.)), r);
    b
}

pub(crate) struct Preview {
    screen: Rect,
    theme: Theme,
    header: Header,
    draft: Draft,
    faces: Vec<FontFace>,
    renderer: TextRenderer,
    cards: Vec<Card>,
    preset: Button,
    edit: Button,
    style: Button,
    smaller: Button,
    larger: Button,
    field: TextField,
    keyboard: Keyboard,
    done: Button,
    list: List,
    pager: Pager,
}

impl Preview {
    pub(crate) fn new(
        base: &Theme,
        screen: Rect,
        fonts: &[FontFace],
        ty: &Typography,
        layouts: &[KeyboardLayout],
    ) -> Option<Box<Self>> {
        // Embedded publisher fonts have no standalone face in the inventory.
        let faces: Vec<_> = fonts.iter().filter(|f| f.name != "Publisher font").cloned().collect();
        let a = faces.iter().position(|f| f.name == ty.font).unwrap_or(0);
        let pair = [faces.get(a)?.name.clone(), faces[(a + 1) % faces.len()].name.clone()];
        let draft = Draft {
            pair,
            sample: 0,
            custom: String::new(),
            size: (ty.size_pt.round() as i32).clamp(8, 18),
            style: 0,
            choosing: None,
            edit: None,
            keyboard: Default::default(),
        };
        let t = base.with_reference(ReferenceViewport::new(screen));
        let header = Header::new("Preview & compare", false, screen, &t);
        let margin = t.margin;
        let width = screen.w - 2 * margin;
        let start = header.rect().bottom() + t.px(5.);
        let row = t.px(44.);
        let gap = t.px(10.);
        let preset =
            button("English", ButtonKind::Secondary, Rect::new(margin, start, width - gap - t.px(89.), row), &t)
                .with_icon(Icon::ChevronRight);
        let edit = button(
            "Edit text",
            ButtonKind::Text,
            Rect::new(screen.right() - margin - t.px(89.), start, t.px(89.), row),
            &t,
        );
        let y = start + row;
        let style = button("Regular", ButtonKind::Secondary, Rect::new(margin, y, width / 2 - gap, row), &t)
            .with_icon(Icon::ChevronRight);
        let smaller = button("−", ButtonKind::Secondary, Rect::new(screen.w / 2, y, row, row), &t);
        let larger = button("+", ButtonKind::Secondary, Rect::new(screen.right() - margin - row, y, row, row), &t);
        let body = Rect::new(margin, y + row + gap, width, screen.bottom() - y - row - 2 * gap);
        let wide = screen.w > screen.h;
        let cards = (0..faces.len().min(2))
            .map(|i| {
                let r = if faces.len() == 1 {
                    body
                } else if wide {
                    let w = (body.w - gap * 2) / 2;
                    Rect { x: body.x + (w + gap * 2) * i as i32, w, ..body }
                } else {
                    let h = (body.h - gap) / 2;
                    Rect { y: body.y + (h + gap) * i as i32, h, ..body }
                };
                let use_w = t.px(76.);
                let choose = button("", ButtonKind::Text, Rect { w: r.w - use_w - gap, h: row, ..r }, &t)
                    .with_icon(Icon::ChevronRight);
                let use_font =
                    button("Use font", ButtonKind::Secondary, Rect::new(r.right() - use_w, r.y, use_w, row), &t);
                let note = Rect { y: r.bottom() - t.px(17.), h: t.px(17.), ..r };
                let sample = Rect { y: r.y + row, h: note.y - r.y - row, ..r };
                Card { choose, use_font, sample, note }
            })
            .collect();
        let mut field = TextField::contextual("Sample text");
        field.limit = Some(240);
        field.focused = true;
        let mut keyboard = Keyboard::reference(layouts, None);
        keyboard.visible = true;
        keyboard.place(screen, &t);
        let actions_y = keyboard.rect().y - row - gap;
        let done = button(
            "Done",
            ButtonKind::Primary,
            Rect::new(screen.right() - margin - t.px(90.), actions_y, t.px(90.), row),
            &t,
        );
        field.place(Rect::new(margin, actions_y - row - gap, width, row));
        let mut list = List::new(faces.iter().map(|_| Row::new("")).collect());
        list.place(Rect::new(margin, start, width, screen.h - start - row), t.px(58.), 0);
        let mut pager = Pager::new(list.paging().pages());
        pager.reference = true;
        pager.place(Rect::new(margin, screen.bottom() - row, width, row), &t);
        let mut view = Box::new(Self {
            screen,
            theme: t,
            header,
            draft,
            faces,
            renderer: TextRenderer::new(),
            cards,
            preset,
            edit,
            style,
            smaller,
            larger,
            field,
            keyboard,
            done,
            list,
            pager,
        });
        view.prepare();
        Some(view)
    }

    fn prepare(&mut self) {
        for (slot, card) in self.cards.iter_mut().enumerate() {
            let name = &self.draft.pair[slot];
            let face = self.faces.iter().find(|f| &f.name == name);
            let available = face.is_some_and(|f| f.file.as_ref().is_none_or(|path| path.is_file()));
            card.use_font.enabled = available;
            card.choose.label = format!("{}   {name}", ["A", "B"][slot]);
            if let Some(f) = face.filter(|_| available) {
                card.use_font.enabled = self.renderer.prepare_comparison(name, f.file.as_deref());
            }
        }
    }

    pub(super) fn state(&self) -> Draft {
        let mut state = self.draft.clone();
        state.keyboard = self.keyboard.state();
        if state.edit.is_some() {
            state.edit = Some(self.field.state());
        }
        state
    }
    pub(super) fn restore(&mut self, draft: &Draft) {
        self.draft = draft.clone();
        self.keyboard.restore(&draft.keyboard);
        self.keyboard.place(self.screen, &self.theme);
        if let Some(state) = &draft.edit {
            self.field.restore(state);
        }
        if let Some(i) = draft.choosing {
            self.browse(i.min(self.cards.len() - 1));
        }
        self.prepare();
    }
    fn browse(&mut self, slot: usize) {
        self.draft.choosing = Some(slot);
        let i = self.faces.iter().position(|f| f.name == self.draft.pair[slot]).unwrap_or(0);
        self.list.page = self.list.page_of_index(i);
        self.pager.set(self.list.page, self.list.paging().pages());
    }
    fn sample(&self) -> (&str, &str) {
        SAMPLES.get(self.draft.sample).copied().unwrap_or(("Custom", &self.draft.custom))
    }
    pub(crate) fn input(&mut self, input: &TextInput) {
        if self.draft.edit.is_none() {
            return;
        }
        match input {
            TextInput::Dismiss => self.draft.edit = None,
            TextInput::Submit => {
                let value = self.field.value().trim();
                if !value.is_empty() {
                    self.draft.custom = value.to_owned();
                    self.draft.sample = SAMPLES.len();
                    self.draft.edit = None;
                }
            }
            _ => {
                self.field.edit(input);
            }
        }
    }
    pub(crate) fn key(&mut self, key: KeyAction) {
        if self.draft.choosing.is_some()
            && let Some(page) = self.pager.on_key(key)
        {
            self.list.page = page;
        }
    }
    pub(crate) fn gesture(&mut self, g: &Gesture) -> Option<Outcome> {
        match self.header.navigation(g) {
            Some(Navigation::Close) => return Some(Outcome::Close),
            Some(Navigation::Back) => {
                if self.draft.edit.take().is_none() && self.draft.choosing.take().is_none() {
                    return Some(Outcome::Back);
                }
                return None;
            }
            None => {}
        }
        if self.draft.edit.is_some() {
            if let Some(key) = self.keyboard.on_gesture_inside(g, &self.theme) {
                if let Some(key) = key {
                    self.input(&key);
                }
            } else if self.done.on_gesture(g) {
                self.input(&TextInput::Submit);
            } else {
                self.field.on_gesture(g);
            }
            return None;
        }
        if let Some(slot) = self.draft.choosing {
            self.pager.on_gesture(g);
            if let Gesture::Swipe { dir, from, .. } = g
                && self.list.body_rect().contains(*from)
            {
                self.pager.on_swipe(*dir);
            }
            self.list.page = self.pager.page;
            if let Some(ListEvent::Tapped(i)) = self.list.on_gesture(g) {
                self.draft.pair[slot] = self.faces[i].name.clone();
                self.draft.choosing = None;
                self.prepare();
            }
            return None;
        }
        if self.edit.on_gesture(g) {
            let text = self.sample().1.to_owned();
            self.field.set_value(&text);
            self.draft.edit = Some(self.field.state());
        } else if self.preset.on_gesture(g) {
            self.draft.sample = (self.draft.sample + 1) % (SAMPLES.len() + usize::from(!self.draft.custom.is_empty()));
        } else if self.smaller.on_gesture(g) {
            self.draft.size = (self.draft.size - 1).max(8);
        } else if self.larger.on_gesture(g) {
            self.draft.size = (self.draft.size + 1).min(18);
        } else if self.style.on_gesture(g) {
            self.draft.style = (self.draft.style + 1) % STYLES.len();
        }
        for i in 0..self.cards.len() {
            if self.cards[i].choose.on_gesture(g) {
                self.browse(i);
                break;
            }
            if self.cards[i].use_font.on_gesture(g) {
                let name = &self.draft.pair[i];
                if self.faces.iter().any(|f| &f.name == name && f.file.as_ref().is_none_or(|p| p.is_file())) {
                    return Some(Outcome::Use(name.clone()));
                }
                self.prepare();
            }
        }
        None
    }

    pub(crate) fn draw(&mut self, cx: &mut DrawCx) {
        let t = &self.theme;
        let cx = &mut cx.with_theme(t);
        cx.fill(self.screen, PAPER);
        self.header.draw(cx);
        let label = t.text(TypeRole::Label).size(t.px_f32(13.));
        let note = t.text(TypeRole::Metadata).size(t.px_f32(10.)).gray(INK2);
        if self.draft.edit.is_some() {
            let r = self.field.rect();
            cx.line("Sample text", label, Rect { y: r.y - t.px(33.), h: t.px(30.), ..r }, HAlign::Left);
            self.field.draw(cx);
            self.done.enabled = !self.field.value().trim().is_empty();
            self.done.draw_with_style(cx, label);
            self.keyboard.draw(cx);
            return;
        }
        let (preset, sample) = SAMPLES.get(self.draft.sample).copied().unwrap_or(("Custom", &self.draft.custom));
        if let Some(slot) = self.draft.choosing {
            for (i, r) in self.list.visible() {
                let f = &self.faces[i];
                let selected = f.name == self.draft.pair[slot];
                let pressed = self.list.is_pressed(i);
                let fg = if selected || pressed {
                    cx.fill(r, INK_FILL);
                    PAPER
                } else {
                    INK
                };
                let family = cx.text.book_family(&f.name, f.file.as_deref());
                let inner = r.inset_xy(t.px(9.), 0);
                cx.line(&f.name, note.gray(fg), Rect { h: t.px(22.), ..inner }, HAlign::Left);
                cx.line(
                    sample,
                    TextStyle::new(t.px_f32(16.), Weight::Regular, family).gray(fg),
                    Rect { y: r.y + t.px(22.), h: t.px(30.), ..inner },
                    HAlign::Left,
                );
                cx.hline(r.bottom() - t.hairline, r.x, r.right(), t.hairline, DIVIDER);
            }
            self.pager.draw(cx);
            return;
        }
        self.preset.label = preset.into();
        self.style.label = STYLES[self.draft.style].into();
        self.smaller.enabled = self.draft.size > 8;
        self.larger.enabled = self.draft.size < 18;
        for b in [&self.preset, &self.edit, &self.style, &self.smaller, &self.larger] {
            b.draw_with_style(cx, label);
        }
        let left = self.smaller.hit_rect();
        cx.line(
            &format!("{} pt", self.draft.size),
            label,
            Rect { x: left.right(), w: self.larger.hit_rect().x - left.right(), ..left },
            HAlign::Center,
        );
        for card in &mut self.cards {
            let r = card.choose.hit_rect();
            cx.hline(r.y, r.x, card.sample.right(), t.hairline, DIVIDER);
            card.choose.draw_with_style(cx, label.weight(Weight::SemiBold));
            card.use_font.draw_with_style(cx, label);
        }
        for (i, card) in self.cards.iter().enumerate() {
            let name = &self.draft.pair[i];
            let Some(f) = self.faces.iter().find(|f| &f.name == name).filter(|_| card.use_font.enabled) else {
                cx.line("Font unavailable", note, card.sample, HAlign::Left);
                continue;
            };
            let family = self.renderer.book_family(name, f.file.as_deref());
            let style = TextStyle {
                italic: self.draft.style == 2,
                ..TextStyle::new(
                    t.pt(self.draft.size as f32),
                    if self.draft.style == 1 { Weight::Bold } else { Weight::Regular },
                    family,
                )
                .leading(1.35)
            };
            let warning = self.renderer.preview_warning(sample, style, card.sample.w);
            let lines = (card.sample.h / style.line_height() as i32).max(1) as usize;
            self.renderer.draw_lines(cx.canvas, sample, style, card.sample, HAlign::Left, lines);
            if let Some(message) = warning {
                cx.line(message, note, card.note, HAlign::Left);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view(w: i32, h: i32, dpi: u32) -> Box<Preview> {
        let faces = ["Publisher font", "Literata", "Inter"].map(|name| FontFace { name: name.into(), file: None });
        Preview::new(&Theme::for_dpi(dpi), Rect::new(0, 0, w, h), &faces, &Typography::default(), &[]).unwrap()
    }

    fn tap(p: &mut Preview, r: Rect) -> Option<Outcome> {
        p.gesture(&Gesture::Down(r.center()));
        p.gesture(&Gesture::Tap(r.center()))
    }

    #[test]
    fn sample_and_style_are_local_only_and_use_returns_just_one_family() {
        let mut p = view(600, 800, 167);
        assert_eq!(p.draft.pair, ["Literata", "Inter"]);
        for r in [p.preset.hit_rect(), p.style.hit_rect(), p.larger.hit_rect(), p.edit.hit_rect()] {
            assert!(tap(&mut p, r).is_none());
        }
        assert_eq!(p.sample().0, "Tiếng Việt");
        assert_eq!((p.draft.style, p.draft.size), (1, 11));
        assert!(p.keyboard.visible && p.draft.edit.is_some());
        p.input(&TextInput::Clear);
        p.input(&TextInput::Insert("Mùa hè".into()));
        let mut wide = view(800, 600, 167);
        wide.restore(&p.state());
        let done = wide.done.hit_rect();
        tap(&mut wide, done);
        assert_eq!(wide.sample(), ("Custom", "Mùa hè"));
        let edit = wide.edit.hit_rect();
        tap(&mut wide, edit);
        wide.input(&TextInput::Clear);
        wide.input(&TextInput::Dismiss);
        assert_eq!(wide.sample().1, "Mùa hè");
        let choose = wide.cards[0].choose.hit_rect();
        tap(&mut wide, choose);
        let row = wide.list.row_rect(1);
        tap(&mut wide, row);
        assert_eq!(wide.draft.pair, ["Inter", "Inter"]);
        let apply = wide.cards[0].use_font.hit_rect();
        assert!(matches!(tap(&mut wide,apply),Some(Outcome::Use(name)) if name=="Inter"));
        let dir = tempfile::tempdir().unwrap();
        wide.faces[1].file = Some(dir.path().join("removed.ttf"));
        assert!(tap(&mut wide, apply).is_none());
        assert!(!wide.cards[0].use_font.enabled);
    }
    #[test]
    fn comparison_controls_and_keyboard_fit_both_orientations() {
        for (w, h, dpi) in [(600, 800, 167), (1072, 1448, 300), (1236, 1648, 300), (1860, 2480, 300)] {
            for (w, h) in [(w, h), (h, w)] {
                let p = view(w, h, dpi);
                let min = (7. * dpi as f32 / 25.4).ceil() as i32;
                for b in [&p.preset, &p.edit, &p.style, &p.smaller, &p.larger, &p.done]
                    .into_iter()
                    .chain(p.cards.iter().flat_map(|c| [&c.choose, &c.use_font]))
                {
                    let r = b.hit_rect();
                    assert!(p.screen.contains_rect(&r) && r.w >= min && r.h >= min, "{w}x{h} {r:?}");
                }
                assert!(p.field.rect().y - p.theme.px(33.) >= p.header.rect().bottom(), "{w}x{h}");
                assert!(p.done.hit_rect().bottom() <= p.keyboard.rect().y);
                for c in &p.cards {
                    assert!(c.sample.h >= p.theme.pt(18.) as i32 * 2 && p.screen.contains_rect(&c.note));
                }
            }
        }
    }
}
