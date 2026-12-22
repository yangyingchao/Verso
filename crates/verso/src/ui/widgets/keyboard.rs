//! Bottom keyboard overlay; its owner consumes every touch while it is open.
//! It types in the layouts enabled in Settings → Display → Interface → Keyboard layouts
//! (`Settings::keyboard_layouts`); the Globe key cycles them and is left
//! out, its slot going to Space, when only one is enabled.
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::geom::Rect;
use crate::gfx::{HAlign, Icon, TextStyle, Weight};
use crate::platform::{RefreshMode, TextInput};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, INK_FILL, INK3, LINE, PAPER, Theme};
use crate::ui::widget::{DrawCx, Press, PressEvent};

/// A layout the keyboard can type in, saved by its language code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyboardLayout {
    En,
    De,
    Da,
    No,
    Sv,
    Ru,
    Uk,
    Ar,
    He,
}

impl KeyboardLayout {
    /// Every layout, in the order the Globe key cycles them.
    pub const ALL: [KeyboardLayout; 9] =
        [Self::En, Self::De, Self::Da, Self::No, Self::Sv, Self::Ru, Self::Uk, Self::Ar, Self::He];

    /// Its name on the Space key and in Settings.
    pub fn name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::De => "Deutsch",
            Self::Da => "Dansk",
            Self::No => "Norsk",
            Self::Sv => "Svenska / Suomi",
            Self::Ru => "Русский",
            Self::Uk => "Українська",
            Self::Ar => "العربية",
            Self::He => "עברית",
        }
    }

    /// Half-units across, the three letter rows, the second row's offset
    /// and the width of Shift and Backspace beside the third.
    fn rows(self) -> (i32, &'static str, &'static str, i32, &'static str, i32) {
        match self {
            Self::Ru => (24, "йцукенгшщзхъ", "фывапролджэё", 0, "ячсмитьбю", 3),
            // Ґ sits right of Є, where ISO keyboards have it.
            Self::Uk => (24, "йцукенгшщзхї", "фівапролджєґ", 0, "ячсмитьбю", 3),
            Self::Ar => (24, "ضصثقفغعهخحجد", "شسيبلاتنمكطذ", 0, "ئءؤرىةوزظ", 3),
            Self::He => (24, "קראטוןםפ", "שדגכעיחלךף", 2, "זסבהנמצתץ", 3),
            Self::De => (22, "qwertzuiopü", "asdfghjklöä", 0, "yxcvbnmß", 3),
            Self::Da => (22, "qwertyuiopå", "asdfghjklæø", 0, "zxcvbnm", 4),
            Self::No => (22, "qwertyuiopå", "asdfghjkløæ", 0, "zxcvbnm", 4),
            Self::Sv => (22, "qwertyuiopå", "asdfghjklöä", 0, "zxcvbnm", 4),
            Self::En => (20, "qwertyuiop", "asdfghjkl", 1, "zxcvbnm", 3),
        }
    }
}

/// `layouts` without repeats, in `KeyboardLayout::ALL`'s order; English
/// when none is left.
pub fn fix_keyboard_layouts(layouts: impl IntoIterator<Item = KeyboardLayout>) -> Vec<KeyboardLayout> {
    let mut fixed: Vec<_> = layouts.into_iter().collect();
    fixed.sort();
    fixed.dedup();
    if fixed.is_empty() {
        fixed.push(KeyboardLayout::En);
    }
    fixed
}

/// Maximum interval between two Shift taps to engage Caps Lock.
const SHIFT_DOUBLE_TAP: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Shift {
    #[default]
    Off,
    /// Capitalises the next letter, then turns off.
    Once,
    /// Stays on until Shift is tapped again (or layout changes).
    Locked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum KeyAction {
    /// Types the letter, or its capital while Shift is on.
    Letter(char),
    /// Types the character as it is: digits, punctuation, Space.
    Char(char),
    Input(TextInput),
    Backspace,
    Language,
    Shift,
    Symbols,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyStyle {
    Letter,
    Space,
    Function,
    Active,
    Primary,
}

#[derive(Clone, Copy, Debug)]
enum KeyFace {
    Text(&'static str),
    /// A character key's character (`Key::char`); a letter shows its
    /// capital while Shift is on.
    Char,
    Icon(Icon),
}

/// The character Shift gives `ch`: a one-character capital (so ß stays ß
/// rather than turning into "SS"), or an Arabic hamza/tashkeel alternate.
fn shifted(ch: char) -> char {
    match ch {
        'ا' => 'أ',
        'غ' => 'إ',
        'ى' => 'آ',
        'ض' => '\u{064E}', // fatha
        'ص' => '\u{064B}', // fathatan
        'ث' => '\u{064F}', // damma
        'ق' => '\u{064C}', // dammatan
        'ش' => '\u{0650}', // kasra
        'س' => '\u{064D}', // kasratan
        'ذ' => '\u{0651}', // shadda
        'ء' => '\u{0652}', // sukun
        _ => {
            let mut upper = ch.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(capital), None) => capital,
                _ => ch,
            }
        }
    }
}

struct Key {
    face: KeyFace,
    style: KeyStyle,
    rect: Rect,
    hit: Rect,
    press: Press,
    action: KeyAction,
}

impl Key {
    fn new(face: KeyFace, style: KeyStyle, action: KeyAction, rect: Rect, gap: i32) -> Self {
        // Split each gap once. For odd gaps the leading key owns the extra
        // pixel so adjacent half-open hit rectangles meet without overlap.
        let hit = Rect::new(rect.x - gap / 2, rect.y - gap / 2, rect.w + gap, rect.h + gap);
        Self { face, style, rect, hit, press: Press::default(), action }
    }

    /// The character a character key shows and types.
    fn char(&self, shift: Shift) -> Option<char> {
        match self.action {
            KeyAction::Letter(ch) if shift != Shift::Off => Some(shifted(ch)),
            KeyAction::Letter(ch) | KeyAction::Char(ch) => Some(ch),
            _ => None,
        }
    }

    fn draw(&self, cx: &mut DrawCx, shift: Shift, numeric: bool) {
        let t = cx.theme;
        let (r, radius, border) = (self.rect, t.radius, t.border as f32);
        cx.canvas.fill_rounded_rect(r, radius, PAPER);
        let key_border = crate::ui::theme::RULE;
        let pressed = self.press.is_down();
        // Shift shows its state; letters show their case at draw time, so
        // Shift taps don't lay the keys out again.
        let (style, caps_bar) = match self.action {
            KeyAction::Shift if shift != Shift::Off => (KeyStyle::Active, shift == Shift::Locked),
            _ => (self.style, false),
        };
        let dark = matches!(style, KeyStyle::Active | KeyStyle::Primary);
        let fg = if pressed {
            cx.hint(r, RefreshMode::Fast);
            if dark {
                cx.canvas.stroke_rounded_rect(r, radius, border, key_border);
                INK
            } else {
                cx.canvas.fill_rounded_rect(r, radius, INK_FILL);
                PAPER
            }
        } else {
            match style {
                KeyStyle::Letter | KeyStyle::Function => {
                    cx.canvas.stroke_rounded_rect(r, radius, border, key_border);
                    INK
                }
                KeyStyle::Space => {
                    cx.canvas.stroke_rounded_rect(r, radius, border, key_border);
                    INK3
                }
                KeyStyle::Active | KeyStyle::Primary => {
                    cx.canvas.fill_rounded_rect(r, radius, INK_FILL);
                    PAPER
                }
            }
        };
        let mut buf = [0; 4];
        let label = match self.face {
            KeyFace::Icon(icon) => {
                let size = t.px(match icon {
                    Icon::KeyboardBackspace | Icon::KeyboardEnter => 18.0,
                    Icon::KeyboardLeft | Icon::KeyboardRight => 14.0,
                    Icon::Globe => 15.0,
                    _ => 16.0,
                });
                cx.icon(icon, r, size, fg);
                if caps_bar {
                    cx.fill(Rect::new(r.center().x - t.px(4.0), r.bottom() - t.px(6.0), t.px(8.0), t.hairline), fg);
                }
                return;
            }
            KeyFace::Text(label) => label,
            KeyFace::Char => self.char(shift).unwrap_or_default().encode_utf8(&mut buf),
        };
        let text = Keyboard::reference_style(style, numeric, t).gray(fg);
        cx.line(label, text, r.inset_xy(t.px(1.0), 0), HAlign::Center);
    }
}

/// Editing mode across a host-owned relayout; transient presses are excluded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyboardState {
    language: usize,
    shift: Shift,
    symbols: bool,
}

#[derive(Default)]
pub struct Keyboard {
    pub visible: bool,
    /// The enabled layouts; empty types in English.
    layouts: Vec<KeyboardLayout>,
    /// The current layout's index in `layouts`.
    language: usize,
    shift: Shift,
    shift_at: Option<Instant>,
    symbols: bool,
    rect: Rect,
    screen: Rect,
    keys: Vec<Key>,
    outside: bool,
    numeric: bool,
    active: bool,
    // Only the host knows if it needs an action in the bottom row.
    action: Option<(&'static str, TextInput)>,
}

impl Keyboard {
    /// A panel with its own actions uses None. Searches supply their submit label.
    pub fn reference(layouts: &[KeyboardLayout], submit: Option<&'static str>) -> Self {
        Self::reference_action(layouts, submit.map(|label| (label, TextInput::Submit)))
    }

    /// Multiline editors use Return to insert a newline.
    pub fn reference_action(layouts: &[KeyboardLayout], action: Option<(&'static str, TextInput)>) -> Self {
        Self { layouts: fix_keyboard_layouts(layouts.iter().copied()), action, ..Self::default() }
    }

    /// Contextual digits, Backspace and Enter only. Range and submission belong
    /// to the field's owner; this does not navigate or implement pagination.
    pub fn numeric() -> Self {
        Self { numeric: true, ..Self::default() }
    }

    pub fn state(&self) -> KeyboardState {
        KeyboardState { language: self.language, shift: self.shift, symbols: self.symbols }
    }

    /// Call before place; restoring never manufactures a key or a submit.
    pub fn restore(&mut self, state: &KeyboardState) {
        self.language = state.language.min(self.layouts.len().saturating_sub(1));
        self.shift = state.shift;
        self.symbols = state.symbols;
        self.shift_at = None;
        self.active = false;
    }

    /// The layouts it types in, in their configured order.
    pub fn layouts(&self) -> &[KeyboardLayout] {
        &self.layouts
    }

    fn layout(&self) -> KeyboardLayout {
        self.layouts.get(self.language).copied().unwrap_or(KeyboardLayout::En)
    }

    /// The Globe key shows with more than one layout to cycle.
    fn has_globe(&self) -> bool {
        self.layouts.len() > 1
    }

    /// Starts on the symbols layer, whose first row is the digits, or on
    /// letters; call before `place`.
    pub fn set_symbols(&mut self, on: bool) {
        self.symbols = on;
        self.shift = Shift::Off;
        self.shift_at = None;
    }

    pub fn place(&mut self, screen: Rect, t: &Theme) {
        self.screen = screen;
        self.keys.clear();
        self.outside = true;
        self.active = false; // relayout cancels presses; orphan lifts cannot type
        let wide = screen.w > screen.h;
        let (key_h, pad, gap, h) = if self.numeric {
            (42., 8., 6., 202.)
        } else if wide {
            (32., 5., 5., 153.)
        } else {
            (40., 6., 6., 190.)
        };
        let (key_h, pad, gap, h) = (t.px(key_h), t.px(pad), t.px(gap), t.px(h));
        self.rect = Rect::new(screen.x, screen.bottom() - h, screen.w, h);
        let x0 = screen.x + pad;
        let width = screen.w - 2 * pad;
        let y = self.rect.y + pad;
        if self.numeric {
            for (i, ch) in "123456789⌫0↵".chars().enumerate() {
                let (face, style, action) = match ch {
                    '⌫' => (KeyFace::Icon(Icon::KeyboardBackspace), KeyStyle::Function, KeyAction::Backspace),
                    '↵' => {
                        (KeyFace::Icon(Icon::KeyboardEnter), KeyStyle::Primary, KeyAction::Input(TextInput::Submit))
                    }
                    _ => (KeyFace::Char, KeyStyle::Letter, KeyAction::Char(ch)),
                };
                let row = Rect::new(x0, y + i as i32 / 3 * (key_h + gap), width, key_h);
                self.keys.push(Key::new(face, style, action, row.column(3, gap, i % 3), gap));
            }
        } else {
            self.place_reference_text(x0, y, width, key_h, gap);
        }
    }

    /// Frozen TextKeyboard flex geometry. Language/edit intent still uses the
    /// same Key/Press path as native callers. Other enabled native layouts
    /// retain their rows, using their existing side-key proportion.
    fn place_reference_text(&mut self, x: i32, mut y: i32, width: i32, height: i32, gap: i32) {
        let (total, row1, row2, offset, row3, side) = self.layout().rows();
        let rows = if self.symbols { ["1234567890", "-_\'\".,:;!?", "()/&+@#%="] } else { [row1, row2, row3] };
        for (index, row) in rows.into_iter().enumerate() {
            let inset = if index == 1 && !self.symbols { (width * offset / total).max(0) } else { 0 };
            let side_fraction = match self.layout() {
                KeyboardLayout::En => 0.13,
                KeyboardLayout::Da => 0.18,
                KeyboardLayout::Ru => 0.125,
                _ => side as f32 / total as f32,
            };
            let side_w = (width as f32 * side_fraction).round() as i32;
            let leading = if index == 2 && !self.symbols { side_w + gap } else { 0 };
            let trailing = if index == 2 {
                (if self.symbols { (width as f32 * 0.1).round() as i32 } else { side_w }) + gap
            } else {
                0
            };
            let letters = Rect::new(x + inset + leading, y, width - 2 * inset - leading - trailing, height);
            let count = row.chars().count();
            for (i, ch) in row.chars().enumerate() {
                self.keys.push(Key::new(
                    KeyFace::Char,
                    KeyStyle::Letter,
                    if self.symbols { KeyAction::Char(ch) } else { KeyAction::Letter(ch) },
                    letters.column(count, gap, i),
                    gap,
                ));
            }
            if index == 2 {
                if !self.symbols {
                    self.keys.push(Key::new(
                        KeyFace::Icon(Icon::KeyboardShift),
                        KeyStyle::Function,
                        KeyAction::Shift,
                        Rect::new(x, y, side_w, height),
                        gap,
                    ));
                }
                self.keys.push(Key::new(
                    KeyFace::Icon(Icon::KeyboardBackspace),
                    KeyStyle::Function,
                    KeyAction::Backspace,
                    Rect::new(letters.right() + gap, y, trailing - gap, height),
                    gap,
                ));
            }
            y += height + gap;
        }
        let frac = |p: f32| (width as f32 * p).round() as i32;
        let mut bottom = vec![(
            frac(0.15),
            KeyFace::Text(if self.symbols { "ABC" } else { "123" }),
            KeyStyle::Function,
            KeyAction::Symbols,
        )];
        if self.has_globe() {
            bottom.push((frac(0.09), KeyFace::Icon(Icon::Globe), KeyStyle::Function, KeyAction::Language));
        }
        let submit_w = if self.action.is_some() { frac(0.19) + gap } else { 0 };
        let space_w =
            width - bottom.iter().map(|(w, _, _, _)| w + gap).sum::<i32>() - 2 * (frac(0.09) + gap) - submit_w;
        bottom.extend([
            (space_w, KeyFace::Text(self.layout().name()), KeyStyle::Space, KeyAction::Char(' ')),
            (frac(0.09), KeyFace::Icon(Icon::KeyboardLeft), KeyStyle::Function, KeyAction::Input(TextInput::Left)),
            (frac(0.09), KeyFace::Icon(Icon::KeyboardRight), KeyStyle::Function, KeyAction::Input(TextInput::Right)),
        ]);
        if let Some((label, input)) = &self.action {
            let style = if matches!(input, TextInput::Submit) { KeyStyle::Primary } else { KeyStyle::Function };
            bottom.push((frac(0.19), KeyFace::Text(label), style, KeyAction::Input(input.clone())));
        }
        let mut left = x;
        for (w, face, style, action) in bottom {
            self.keys.push(Key::new(face, style, action, Rect::new(left, y, w, height), gap));
            left += w + gap;
        }
    }

    fn reference_style(style: KeyStyle, numeric: bool, t: &Theme) -> TextStyle {
        let size = if numeric {
            18.0
        } else {
            match style {
                KeyStyle::Letter => 16.0,
                KeyStyle::Space => 12.0,
                _ => 13.0,
            }
        };
        t.text(crate::ui::theme::TypeRole::Body).size(t.px_f32(size)).weight(if numeric {
            Weight::Medium
        } else if matches!(style, KeyStyle::Primary) {
            Weight::SemiBold
        } else {
            Weight::Regular
        })
    }

    /// Adopted hosts report a real key-label conflict, never clip/shrink it.
    pub fn fit_conflict(&self, text: &mut crate::gfx::TextRenderer, t: &Theme) -> Option<String> {
        for key in &self.keys {
            let label = match key.face {
                KeyFace::Text(label) => label.to_owned(),
                KeyFace::Char => key.char(self.shift).unwrap_or_default().to_string(),
                KeyFace::Icon(_) => continue,
            };
            let needed = text.width(&label, Self::reference_style(key.style, self.numeric, t));
            if needed > (key.rect.w - t.px(2.0)) as f32 {
                return Some(format!("Keyboard label does not fit: {label}"));
            }
        }
        None
    }

    /// The area the keyboard covers (when visible).
    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// Snapshot of visible state that gestures can change without returning text input.
    pub fn visual_state(&self) -> (bool, usize, bool, u8, Option<usize>) {
        let shift = match self.shift {
            Shift::Off => 0,
            Shift::Once => 1,
            Shift::Locked => 2,
        };
        let pressed = self.keys.iter().position(|k| k.press.is_down());
        (self.visible, self.language, self.symbols, shift, pressed)
    }

    pub fn on_gesture(&mut self, g: &Gesture, t: &Theme) -> Option<TextInput> {
        self.on_gesture_at(g, t, Instant::now())
    }

    /// Handles a gesture only when the touch started inside the keyboard,
    /// leaving outside touches for the owner's own buttons (e.g. Cancel/Save).
    /// Returns `Some(input)` when the keyboard consumed the gesture, or `None`
    /// when the owner should route it to its own controls. A `Cancel` clears
    /// any pressed key and still returns `None` so the owner can cancel its
    /// controls too.
    pub fn on_gesture_inside(&mut self, g: &Gesture, t: &Theme) -> Option<Option<TextInput>> {
        if let Gesture::Down(p) = g {
            self.outside = !self.rect.contains(*p);
        }
        if self.outside {
            return None;
        }
        let input = self.on_gesture(g, t);
        if matches!(g, Gesture::Cancel(_)) {
            return None;
        }
        Some(input)
    }

    /// Like `on_gesture`, with an explicit timestamp so Shift double-taps can be tested.
    pub fn on_gesture_at(&mut self, g: &Gesture, t: &Theme, now: Instant) -> Option<TextInput> {
        if let Gesture::Down(p) = g {
            self.outside = !self.rect.contains(*p);
            self.active = true;
        }
        if !self.active {
            return None;
        }
        if g.ends_touch() {
            self.active = false;
        }
        if self.outside {
            // Adopted trays share the panel rule: both ends must be outside.
            return matches!(g, Gesture::Tap(p) if !self.rect.contains(*p)).then_some(TextInput::Dismiss);
        }
        let mut fired = None;
        for key in &mut self.keys {
            if let Some(ev) = key.press.on_gesture(g, key.hit) {
                fired = Some((ev, key.action.clone(), key.char(self.shift)));
            }
        }
        let (ev, action, ch) = fired?;
        match action {
            KeyAction::Backspace => match ev {
                PressEvent::Tap => {
                    self.shift_at = None;
                    Some(TextInput::Backspace)
                }
                PressEvent::LongPress => {
                    self.shift_at = None;
                    Some(TextInput::Clear)
                }
                PressEvent::LongPressEnd => None,
            },
            _ if matches!(ev, PressEvent::LongPress) => None,
            KeyAction::Letter(_) | KeyAction::Char(_) => {
                self.shift_at = None;
                if self.shift == Shift::Once && matches!(action, KeyAction::Letter(_)) {
                    self.shift = Shift::Off;
                }
                ch.map(|ch| TextInput::Insert(ch.into()))
            }
            KeyAction::Input(input) => {
                self.shift_at = None;
                Some(input)
            }
            KeyAction::Language => {
                self.language = (self.language + 1) % self.layouts.len().max(1);
                self.symbols = false;
                self.shift = Shift::Off;
                self.shift_at = None;
                self.place(self.screen, t);
                None
            }
            KeyAction::Shift => {
                match self.shift {
                    Shift::Off => {
                        self.shift = Shift::Once;
                        self.shift_at = Some(now);
                    }
                    Shift::Once => {
                        if self.shift_at.is_some_and(|at| now.saturating_duration_since(at) <= SHIFT_DOUBLE_TAP) {
                            self.shift = Shift::Locked;
                        } else {
                            self.shift = Shift::Off;
                        }
                        self.shift_at = None;
                    }
                    Shift::Locked => {
                        self.shift = Shift::Off;
                        self.shift_at = None;
                    }
                }
                None
            }
            KeyAction::Symbols => {
                self.symbols = !self.symbols;
                self.shift = Shift::Off;
                self.shift_at = None;
                self.place(self.screen, t);
                None
            }
        }
    }

    pub fn draw(&self, cx: &mut DrawCx) {
        if !self.visible {
            return;
        }
        cx.fill(self.rect, crate::ui::theme::ROW);
        cx.hline(self.rect.y, self.rect.x, self.rect.right(), cx.theme.hairline, LINE);
        for key in &self.keys {
            key.draw(cx, self.shift, self.numeric);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::geom::Point;

    fn key_center(k: &Keyboard, pred: impl Fn(&Key) -> bool) -> Point {
        k.keys.iter().find(|key| pred(key)).expect("key present").rect.center()
    }

    fn tap_at(k: &mut Keyboard, p: Point, t: &Theme, now: Instant) -> Option<TextInput> {
        assert!(k.on_gesture_at(&Gesture::Down(p), t, now).is_none());
        k.on_gesture_at(&Gesture::Tap(p), t, now)
    }

    /// The label a key shows now.
    fn shown(k: &Keyboard, key: &Key) -> Option<String> {
        match key.face {
            KeyFace::Text(s) => Some(s.into()),
            KeyFace::Char => key.char(k.shift).map(String::from),
            KeyFace::Icon(Icon::KeyboardShift) => Some("⇧".into()),
            KeyFace::Icon(Icon::KeyboardBackspace) => Some("⌫".into()),
            KeyFace::Icon(_) => None,
        }
    }

    fn tap_label(k: &mut Keyboard, label: &str, t: &Theme, now: Instant) -> Option<TextInput> {
        let p = key_center(k, |key| shown(k, key).as_deref() == Some(label));
        tap_at(k, p, t, now)
    }

    fn tap_globe(k: &mut Keyboard, t: &Theme, now: Instant) -> Option<TextInput> {
        let p = key_center(k, |key| matches!(key.face, KeyFace::Icon(Icon::Globe)));
        tap_at(k, p, t, now)
    }

    #[test]
    fn touch_entry_switches_layout_edits_and_submits() {
        let t = Theme::for_dpi(300);
        let t0 = Instant::now();
        use KeyboardLayout::{Da, En, Ru};
        let mut k = Keyboard::reference(&[Ru, En, Da], Some("Search"));
        k.place(Rect::new(0, 0, 1272, 1696), &t);

        assert_eq!(tap_label(&mut k, "q", &t, t0), Some(TextInput::Insert("q".into())));
        // Globe goes in `ALL`'s order, whatever order they were given in: Danish.
        assert_eq!(tap_globe(&mut k, &t, t0), None);
        assert_eq!(tap_label(&mut k, "ø", &t, t0), Some(TextInput::Insert("ø".into())));
        assert_eq!(tap_label(&mut k, "Dansk", &t, t0), Some(TextInput::Insert(" ".into())));

        // Then Russian.
        assert_eq!(tap_globe(&mut k, &t, t0), None);
        assert_eq!(tap_label(&mut k, "ё", &t, t0), Some(TextInput::Insert("ё".into())));
        assert_eq!(tap_label(&mut k, "ъ", &t, t0), Some(TextInput::Insert("ъ".into())));
        // Space shows current language and inserts a space.
        assert_eq!(tap_label(&mut k, "Русский", &t, t0), Some(TextInput::Insert(" ".into())));

        // Shift once: capitalises one letter, then returns to lowercase.
        assert_eq!(tap_label(&mut k, "⇧", &t, t0), None);
        assert_eq!(k.shift, Shift::Once);
        assert_eq!(tap_label(&mut k, "Г", &t, t0), Some(TextInput::Insert("Г".into())));
        assert_eq!(k.shift, Shift::Off);
        assert_eq!(tap_label(&mut k, "г", &t, t0), Some(TextInput::Insert("г".into())));

        // Backspace tap vs long-press clear.
        assert_eq!(tap_label(&mut k, "⌫", &t, t0), Some(TextInput::Backspace));
        let bs = key_center(&k, |key| matches!(key.action, KeyAction::Backspace));
        assert!(k.on_gesture_at(&Gesture::Down(bs), &t, t0).is_none());
        assert_eq!(k.on_gesture_at(&Gesture::LongPress(bs), &t, t0), Some(TextInput::Clear));
        assert_eq!(k.on_gesture_at(&Gesture::End(bs), &t, t0), None);

        // Submit label and custom submit label.
        assert_eq!(tap_label(&mut k, "Search", &t, t0), Some(TextInput::Submit));
        let mut lookup = Keyboard::reference(&[En], Some("Look up"));
        lookup.place(k.screen, &t);
        assert_eq!(tap_label(&mut lookup, "Look up", &t, t0), Some(TextInput::Submit));

        // Tap outside dismisses.
        let p = Point::new(500, 100);
        k.on_gesture_at(&Gesture::Down(p), &t, t0);
        assert_eq!(k.on_gesture_at(&Gesture::Tap(p), &t, t0), Some(TextInput::Dismiss));
    }

    #[test]
    fn shift_once_caps_lock_and_resets() {
        let t = Theme::for_dpi(300);
        let t0 = Instant::now();
        let mut k = Keyboard::reference(&KeyboardLayout::ALL, None);
        k.place(Rect::new(0, 0, 1272, 1696), &t);

        // Slow second tap (> 400 ms) turns Shift off instead of locking.
        tap_label(&mut k, "⇧", &t, t0);
        assert_eq!(k.shift, Shift::Once);
        tap_label(&mut k, "⇧", &t, t0 + Duration::from_millis(500));
        assert_eq!(k.shift, Shift::Off);

        // Double tap within 400 ms engages Caps Lock and stays on across letters.
        tap_label(&mut k, "⇧", &t, t0);
        tap_label(&mut k, "⇧", &t, t0 + Duration::from_millis(200));
        assert_eq!(k.shift, Shift::Locked);
        assert_eq!(tap_label(&mut k, "A", &t, t0 + Duration::from_millis(300)), Some(TextInput::Insert("A".into())));
        assert_eq!(k.shift, Shift::Locked);
        assert_eq!(tap_label(&mut k, "B", &t, t0 + Duration::from_millis(400)), Some(TextInput::Insert("B".into())));
        assert_eq!(k.shift, Shift::Locked);

        // Tapping Shift while locked turns it off.
        tap_label(&mut k, "⇧", &t, t0 + Duration::from_millis(500));
        assert_eq!(k.shift, Shift::Off);

        // Switching language or symbols turns Shift off.
        tap_label(&mut k, "⇧", &t, t0);
        assert_eq!(k.shift, Shift::Once);
        tap_globe(&mut k, &t, t0);
        assert_eq!(k.shift, Shift::Off);

        tap_label(&mut k, "⇧", &t, t0);
        tap_label(&mut k, "⇧", &t, t0 + Duration::from_millis(100));
        assert_eq!(k.shift, Shift::Locked);
        tap_label(&mut k, "123", &t, t0 + Duration::from_millis(200));
        assert_eq!(k.shift, Shift::Off);
        assert!(k.symbols);
        assert_eq!(tap_label(&mut k, "⌫", &t, t0 + Duration::from_millis(300)), Some(TextInput::Backspace));
    }

    #[test]
    fn shift_gives_one_character_capitals_only() {
        let t = Theme::for_dpi(300);
        let t0 = Instant::now();
        let mut k = Keyboard::reference(&[KeyboardLayout::De], None);
        k.place(Rect::new(0, 0, 1272, 1696), &t);
        tap_label(&mut k, "⇧", &t, t0);
        let labels = |k: &Keyboard| k.keys.iter().filter_map(|key| shown(k, key)).collect::<Vec<_>>();
        assert!(labels(&k).contains(&"Ü".to_owned()));
        // ß has no one-character capital ("SS"), so it stays ß, and still
        // uses up the one shifted letter.
        assert_eq!(tap_label(&mut k, "ß", &t, t0), Some(TextInput::Insert("ß".into())));
        assert_eq!(k.shift, Shift::Off);
        assert_eq!(tap_label(&mut k, "ü", &t, t0), Some(TextInput::Insert("ü".into())));
        tap_label(&mut k, "⇧", &t, t0);
        assert_eq!(tap_label(&mut k, "Ü", &t, t0), Some(TextInput::Insert("Ü".into())));
        assert!(labels(&k).contains(&"ü".to_owned()), "lowercase again after one letter");
    }

    #[test]
    fn only_enabled_layouts_cycle_and_one_hides_the_globe() {
        let t = Theme::for_dpi(300);
        let t0 = Instant::now();
        let has_globe = |k: &Keyboard| k.keys.iter().any(|key| key.action == KeyAction::Language);
        let mut k = Keyboard::reference(&crate::store::Settings::default().keyboard_layouts, None);
        k.place(Rect::new(0, 0, 1272, 1696), &t);
        assert!(!has_globe(&k), "English alone by default");
        assert_eq!(tap_label(&mut k, "English", &t, t0), Some(TextInput::Insert(" ".into())));

        let mut k = Keyboard::reference(&[KeyboardLayout::Da, KeyboardLayout::En], None);
        k.place(Rect::new(0, 0, 1272, 1696), &t);
        assert!(has_globe(&k));
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push(k.layout());
            tap_globe(&mut k, &t, t0);
        }
        use KeyboardLayout::{Da, En};
        assert_eq!(seen, [En, Da, En, Da]);
    }

    #[test]
    fn layouts_have_usable_nonoverlapping_keys_and_their_whole_alphabet() {
        let latin = || ('a'..='z').collect::<String>();
        let alphabet = |layout| match layout {
            KeyboardLayout::En => latin(),
            KeyboardLayout::De => latin() + "äöüß",
            KeyboardLayout::Da | KeyboardLayout::No => latin() + "æøå",
            KeyboardLayout::Sv => latin() + "åäö",
            KeyboardLayout::Ru => ('а'..='я').chain(['ё']).collect(),
            KeyboardLayout::Uk => "абвгґдеєжзиіїйклмнопрстуфхцчшщьюя".into(),
            KeyboardLayout::Ar => "ابتثجحخدذرزسشصضطظعغفقكلمنهويءئؤىة".into(),
            KeyboardLayout::He => ('א'..='ת').collect(),
        };
        let alone = KeyboardLayout::ALL.map(|l| [l]);
        let sets: Vec<&[KeyboardLayout]> =
            std::iter::once(&KeyboardLayout::ALL[..]).chain(alone.iter().map(|l| &l[..])).collect();
        for (w, h, dpi) in [(1272, 1696, 300), (600, 800, 167), (1696, 1272, 300), (800, 600, 167)] {
            let t =
                Theme::for_dpi(dpi).with_reference(crate::ui::layout::ReferenceViewport::new(Rect::new(0, 0, w, h)));
            for (layouts, language, symbols) in
                sets.iter().flat_map(|&set| (0..set.len()).map(move |i| (set, i, false)).chain([(set, 0, true)]))
            {
                let mut k = Keyboard::reference(layouts, None);
                k.language = language;
                k.symbols = symbols;
                k.place(Rect::new(0, 0, w, h), &t);
                let language = k.layout();
                let globe = k.keys.iter().any(|key| key.action == KeyAction::Language);
                assert_eq!(globe, layouts.len() > 1, "{layouts:?}");
                // The bottom row still spans the keyboard, Space filling Globe's slot.
                let bottom: Vec<_> = k.keys.iter().filter(|key| key.rect.y == k.keys.last().unwrap().rect.y).collect();
                let span = bottom.last().unwrap().rect.right() - bottom[0].rect.x;
                let gaps = t.px(if w > h { 5. } else { 6. }) * (bottom.len() as i32 - 1);
                let widths: i32 = bottom.iter().map(|key| key.rect.w).sum();
                assert!((span - gaps - widths).abs() <= 1, "{w}x{h} {layouts:?}: bottom row has a hole");
                assert!(k.rect.y > t.top_bar + 2 * t.target + t.mm(10.0), "{w}x{h} {language:?} sym={symbols}");
                let rows: BTreeSet<i32> = k.keys.iter().map(|key| key.rect.y).collect();
                assert_eq!(rows.len(), 4, "{w}x{h} {language:?} sym={symbols} should have 4 rows");
                for (i, key) in k.keys.iter().enumerate() {
                    assert_eq!(key.rect.h, t.px(if w > h { 32. } else { 40. }));
                    assert!(key.hit.w >= (7. * t.dpi / 25.4).ceil() as i32, "{w}x{h} {language:?} {:?}", key.hit);
                    assert!(!matches!(key.face, KeyFace::Text("Clear" | "Hide")), "Clear and Hide are removed");
                    for other in &k.keys[i + 1..] {
                        assert!(key.rect.intersect(&other.rect).is_none());
                        assert!(key.hit.intersect(&other.hit).is_none());
                    }
                }
                if !symbols {
                    for ch in alphabet(language).chars() {
                        let has = |key: &Key| key.action == KeyAction::Letter(ch);
                        assert!(k.keys.iter().any(has), "{language:?} lacks {ch}");
                    }
                }
            }
        }
    }

    #[test]
    fn on_gesture_inside_clears_press_on_drag_and_cancel() {
        let t = Theme::for_dpi(300);
        let mut k = Keyboard::default();
        k.place(Rect::new(0, 0, 1272, 1696), &t);

        let q = key_center(&k, |key| key.action == KeyAction::Letter('q'));
        let outside = Point::new(500, 100);

        // Press a key, then drag outside the keyboard rect: the press clears and is consumed.
        assert_eq!(k.on_gesture_inside(&Gesture::Down(q), &t), Some(None));
        assert!(k.keys.iter().any(|key| key.press.is_down()));
        assert_eq!(k.on_gesture_inside(&Gesture::Move(outside), &t), Some(None));
        assert!(!k.keys.iter().any(|key| key.press.is_down()));
        assert_eq!(k.on_gesture_inside(&Gesture::End(outside), &t), Some(None));

        // Cancel (e.g. sleep or USB) clears any held key and returns None so the owner cancels too.
        assert_eq!(k.on_gesture_inside(&Gesture::Down(q), &t), Some(None));
        assert!(k.keys.iter().any(|key| key.press.is_down()));
        assert_eq!(k.on_gesture_inside(&Gesture::Cancel(Point::default()), &t), None);
        assert!(!k.keys.iter().any(|key| key.press.is_down()));

        // A touch starting outside is left to the owner even if dragged onto the keyboard.
        assert_eq!(k.on_gesture_inside(&Gesture::Down(outside), &t), None);
        assert_eq!(k.on_gesture_inside(&Gesture::Move(q), &t), None);
        assert_eq!(k.on_gesture_inside(&Gesture::End(q), &t), None);
        assert!(!k.keys.iter().any(|key| key.press.is_down()));
    }

    #[test]
    fn arabic_and_hebrew_typing_shifted_alternates_and_globe_cycling() {
        let t = Theme::for_dpi(300);
        let t0 = Instant::now();
        use KeyboardLayout::{Ar, En, He};

        assert_eq!(fix_keyboard_layouts([He, Ar, En, Ar]), [En, Ar, He]);

        let mut k = Keyboard::reference(&[He, En, Ar], None);
        k.place(Rect::new(0, 0, 1272, 1696), &t);

        // Starts in English, then Globe cycles En -> Ar -> He -> En.
        assert_eq!(k.layout(), En);
        tap_globe(&mut k, &t, t0);
        assert_eq!(k.layout(), Ar);
        assert_eq!(tap_label(&mut k, "العربية", &t, t0), Some(TextInput::Insert(" ".into())));
        assert_eq!(tap_label(&mut k, "ش", &t, t0), Some(TextInput::Insert("ش".into())));
        assert_eq!(tap_label(&mut k, "ا", &t, t0), Some(TextInput::Insert("ا".into())));

        // Shift once gives Arabic hamza/tashkeel alternates, then resets.
        tap_label(&mut k, "⇧", &t, t0);
        assert_eq!(k.shift, Shift::Once);
        assert_eq!(tap_label(&mut k, "أ", &t, t0), Some(TextInput::Insert("أ".into())));
        assert_eq!(k.shift, Shift::Off);
        assert_eq!(tap_label(&mut k, "ا", &t, t0), Some(TextInput::Insert("ا".into())));

        // Shift locked lets multiple tashkeel/hamza alternates be typed.
        tap_label(&mut k, "⇧", &t, t0);
        tap_label(&mut k, "⇧", &t, t0 + Duration::from_millis(100));
        assert_eq!(k.shift, Shift::Locked);
        assert_eq!(
            tap_label(&mut k, "\u{064E}", &t, t0 + Duration::from_millis(200)),
            Some(TextInput::Insert("\u{064E}".into()))
        );
        assert_eq!(tap_label(&mut k, "إ", &t, t0 + Duration::from_millis(300)), Some(TextInput::Insert("إ".into())));
        assert_eq!(tap_label(&mut k, "آ", &t, t0 + Duration::from_millis(400)), Some(TextInput::Insert("آ".into())));
        assert_eq!(k.shift, Shift::Locked);

        // Globe cycles to Hebrew and resets Shift.
        tap_globe(&mut k, &t, t0 + Duration::from_millis(500));
        assert_eq!(k.layout(), He);
        assert_eq!(k.shift, Shift::Off);
        assert_eq!(tap_label(&mut k, "עברית", &t, t0), Some(TextInput::Insert(" ".into())));
        assert_eq!(tap_label(&mut k, "ש", &t, t0), Some(TextInput::Insert("ש".into())));
        assert_eq!(tap_label(&mut k, "ם", &t, t0), Some(TextInput::Insert("ם".into())));

        // Globe wraps back to English.
        tap_globe(&mut k, &t, t0);
        assert_eq!(k.layout(), En);
    }
}

#[cfg(test)]
mod panel_input_tests {
    use super::*;
    use crate::geom::Point;
    use crate::ui::layout::ReferenceViewport;
    #[test]
    fn odd_gap_edges_belong_to_exactly_one_letter() {
        let screen = Rect::new(0, 0, 758, 1024);
        let t = Theme::for_dpi(212).with_reference(ReferenceViewport::new(screen));
        for layout in [KeyboardLayout::Ru, KeyboardLayout::Uk, KeyboardLayout::Ar] {
            let mut k = Keyboard::reference(&[layout], None);
            k.place(screen, &t);
            let letters: Vec<_> = k
                .keys
                .iter()
                .filter_map(|key| match key.action {
                    KeyAction::Letter(c) => Some((key.hit, c)),
                    _ => None,
                })
                .collect();
            for pair in letters.windows(2) {
                if pair[0].0.y == pair[1].0.y {
                    assert_eq!(pair[0].0.right(), pair[1].0.x);
                }
            }
            for (r, c) in letters {
                let p = r.center();
                for at in [
                    Point::new(r.x, p.y),
                    Point::new(r.right() - 1, p.y),
                    Point::new(p.x, r.y),
                    Point::new(p.x, r.bottom() - 1),
                ] {
                    k.on_gesture(&Gesture::Down(at), &t);
                    assert_eq!(k.on_gesture(&Gesture::Tap(at), &t), Some(TextInput::Insert(c.to_string())));
                }
            }
        }
    }

    #[test]
    fn physical_targets_and_actions_survive_dense_rows_and_language_changes() {
        let mut text = crate::gfx::TextRenderer::new();
        for (w, h, dpi) in [
            (600, 800, 167),
            (758, 1024, 212),
            (1072, 1448, 300),
            (1236, 1648, 300),
            (1264, 1680, 300),
            (1272, 1696, 300),
            (1860, 2480, 300),
        ] {
            for (w, h) in [(w, h), (h, w)] {
                let screen = Rect::new(0, 0, w, h);
                let t = Theme::for_dpi(dpi).with_reference(ReferenceViewport::new(screen));
                let minimum = (7. * t.dpi / 25.4).ceil() as i32;
                let check = |k: &Keyboard, submits: usize| {
                    assert_eq!(
                        k.keys.iter().filter(|key| key.action == KeyAction::Input(TextInput::Submit)).count(),
                        submits
                    );
                    for (i, key) in k.keys.iter().enumerate() {
                        let hit = key.hit;
                        assert!(k.rect.contains_rect(&hit) && hit.contains_rect(&key.rect));
                        assert!(
                            hit.w.min(hit.h) >= minimum,
                            "{w}x{h} {:?} {:?} {hit:?}, need {minimum}",
                            k.layout(),
                            key.action
                        );
                        assert!(k.keys[i + 1..].iter().all(|other| hit.intersect(&other.hit).is_none()));
                    }
                };
                for action in [None, Some("Search"), Some("Look up")] {
                    let mut k = Keyboard::reference(&KeyboardLayout::ALL, action);
                    for language in 0..KeyboardLayout::ALL.len() {
                        k.language = language;
                        for symbols in [false, true] {
                            k.set_symbols(symbols);
                            k.place(screen, &t);
                            check(&k, usize::from(action.is_some()));
                            assert_eq!(k.fit_conflict(&mut text, &t), None, "{w}x{h} {:?}", k.layout());
                        }
                    }
                }
                let mut digits = Keyboard::numeric();
                digits.place(screen, &t);
                check(&digits, 1);
                let p = digits
                    .keys
                    .iter()
                    .find(|key| key.action == KeyAction::Input(TextInput::Submit))
                    .unwrap()
                    .rect
                    .center();
                digits.on_gesture(&Gesture::Down(p), &t);
                assert_eq!(digits.on_gesture(&Gesture::Tap(p), &t), Some(TextInput::Submit));
            }
        }
    }

    #[test]
    fn adopted_keyboards_fit_dense_grids_and_relayout_cancels_key_ownership() {
        for (w, h, dpi) in [
            (600, 800, 167),
            (800, 600, 167),
            (1236, 1648, 300),
            (1648, 1236, 300),
            (1860, 2480, 300),
            (2480, 1860, 300),
        ] {
            let screen = Rect::new(0, 0, w, h);
            let t = Theme::for_dpi(dpi).with_reference(ReferenceViewport::new(screen));
            for mut k in [Keyboard::numeric(), Keyboard::reference(&[KeyboardLayout::En], None)] {
                k.visible = true;
                k.place(screen, &t);
                assert!(k.rect.y >= 0);
                if k.numeric {
                    assert_eq!(k.rect.h, t.px(202.0));
                } else {
                    assert!(!k.keys.iter().any(|key| matches!(key.action, KeyAction::Input(TextInput::Submit))));
                }
                for (i, key) in k.keys.iter().enumerate() {
                    assert!(key.hit.x >= 0 && key.hit.right() <= w && key.hit.bottom() <= h);
                    for other in &k.keys[i + 1..] {
                        assert!(key.hit.intersect(&other.hit).is_none());
                    }
                }
                let p = k.keys[0].rect.center();
                k.on_gesture(&Gesture::Down(p), &t);
                k.place(screen, &t);
                assert!(k.on_gesture(&Gesture::Tap(p), &t).is_none(), "relayout can't type from an orphan lift");
                let state = k.state();
                k.restore(&state);
                k.place(screen, &t);
                assert_eq!(k.state(), state);
                let outside = Point::new(10, 10);
                k.on_gesture(&Gesture::Down(outside), &t);
                assert_eq!(k.on_gesture(&Gesture::Tap(outside), &t), Some(TextInput::Dismiss));
                k.on_gesture(&Gesture::Down(p), &t);
                assert_eq!(
                    k.on_gesture(&Gesture::Tap(p), &t),
                    Some(TextInput::Insert(if k.numeric { "1" } else { "q" }.into()))
                );
            }
        }
    }
}

#[cfg(test)]
mod contextual_action_tests {
    use super::*;
    #[test]
    fn return_is_editing_input_and_folder_has_no_terminal_action() {
        let t =
            Theme::for_dpi(167).with_reference(crate::ui::layout::ReferenceViewport::new(Rect::new(0, 0, 600, 800)));
        let mut k = Keyboard::reference_action(&[KeyboardLayout::En], Some(("Return", TextInput::Insert("\n".into()))));
        k.place(Rect::new(0, 0, 600, 800), &t);
        let key = k.keys.iter().find(|key| matches!(key.face, KeyFace::Text("Return"))).unwrap();
        assert!(matches!(key.style, KeyStyle::Function));
        let p = key.rect.center();
        k.on_gesture(&Gesture::Down(p), &t);
        assert_eq!(k.on_gesture(&Gesture::Tap(p), &t), Some(TextInput::Insert("\n".into())));
        let mut folder = Keyboard::reference_action(&[KeyboardLayout::En], None);
        folder.place(Rect::new(0, 0, 600, 800), &t);
        assert!(!folder.keys.iter().any(|k| matches!(k.action, KeyAction::Input(TextInput::Submit))));
    }
}
