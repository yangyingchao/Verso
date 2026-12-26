//! Lookup is an overlay over the unchanged cached book page: a card for
//! looking words up. This file holds the card's state (`Lookup`, `new`, the
//! `with_*` builders and accessors); `content.rs` what it shows and its
//! state types, `placing.rs` its layout, `lookups.rs` asking, the chain of
//! words and choosing, `input.rs` touches and keys, and `draw.rs` drawing.
//! `picker.rs` the dictionary picker, `passage_bar.rs` the bar beside a
//! passage and `style_picker.rs` the highlight style picker both open on a
//! long-press on Highlight.
mod content;
mod draw;
mod input;
mod lookups;
mod passage_bar;
mod picker;
mod pickers;
mod placing;
mod style_picker;

pub use content::LookupEvent;
pub(crate) use content::styled_blocks;
pub use passage_bar::{SelectionAction, SelectionActions};
pub use style_picker::style_icon;

use crate::{
    dictionary::{
        Block, BlockKind, Dictionary, Source, Style,
        languages::{Script, word_script},
        sets::Set,
        worker::{Match, State, Worker},
    },
    geom::{Point, Rect},
    gfx::{
        HAlign, Icon, SpanStyle, StyledBlock, StyledPagination, StyledParagraph, StyledSpan, StyledWordHit,
        TextRenderer, TextStyle, Weight,
    },
    platform::{RefreshMode, TextInput},
    screens::EventCx,
    ui::{
        gesture::Gesture,
        theme::{INK, INK_FILL, INK2, LINE, PAPER, Theme},
        widget::{DrawCx, Press, PressEvent},
        widgets::{Button, ButtonKind, IconButton, Keyboard, KeyboardLayout, Pager, Row, Sheet, TextField},
    },
    update::file_size,
};
use content::{Snapshot, Visit, WordPress, one_line};
use picker::{DictionaryPicker, PickerEvent};
use pickers::DropDown;
use std::rc::Rc;
use style_picker::{Picked, StylePicker};
use verso_update::check::Module;

/// The most characters the lookup field takes.
const QUERY_LIMIT: usize = 300;

/// Whether a query is too long for the field, and stays unedited.
fn too_long(query: &str) -> bool {
    query.trim().chars().count() > QUERY_LIMIT
}

/// The keyboard's submit key.
const SUBMIT: &str = "Look up";

pub struct Lookup {
    screen: Rect,
    /// Where the looked-up text is on the book page: the card stands away
    /// from it.
    word: Option<Rect>,
    /// Portrait only: the compact card was expanded to 80% height.
    expanded: bool,
    /// The card already grew once by itself for content that needed it.
    grew: bool,
    sheet: Sheet,
    worker: Rc<Worker>,
    request: u64,
    selection: crate::dictionary::sets::Selection,
    active_set: String,
    /// Whether `active_set` came from a worker reply rather than the placeholder.
    set_known: bool,
    /// The last submitted query, shown as the card's title. The field may
    /// have been edited since.
    query: String,
    pending: bool,
    complete: bool,
    /// The dictionaries were asked for `query`: only once their tab shows.
    asked: bool,
    preparing: Option<String>,
    matches: Vec<Match>,
    sets: Vec<Set>,
    revision: u64,
    picker: Option<DictionaryPicker>,
    /// Earlier lookups of a chain, newest last. Depth 0 (empty) is the
    /// word from the book.
    history: Vec<Visit>,
    /// The page to show once the content is laid out, after Back.
    restore_page: Option<usize>,
    /// The worker's session (which `open` reads) is this lookup's query.
    /// Not after Back restored a cached reply: switching dictionaries then
    /// asks again.
    session_live: bool,
    word_press: Option<WordPress>,
    /// ← at depth 1 and deeper.
    back: IconButton,
    /// The tappable query in the header row, which opens query editing.
    heading: Rect,
    heading_press: Press,
    expand: IconButton,
    close: IconButton,
    previous: Button,
    /// The dictionary switcher between ‹ and ›, which opens the picker.
    switcher: DropDown,
    next: Button,
    /// The Russian word-forms pack, when a hint may offer it, and its
    /// Download button beside Manage on a Russian miss.
    forms_offer: Option<Module>,
    download: Button,
    /// The divider under the header rows, and the one above the action
    /// strip while it shows.
    divider: i32,
    actions_divider: Option<i32>,
    field: TextField,
    keyboard: Keyboard,
    search: Button,
    manage: Button,
    /// Highlight, Note, Search, Extend.
    actions: [Button; 4],
    /// In the action strip's place after a long-press on Highlight.
    style_picker: Option<StylePicker>,
    returning: bool,
    catalog: Vec<Dictionary>,
    sources: Vec<Source>,
    /// Search diagnostics, shown as an incomplete notice only on a miss.
    warnings: Vec<String>,
    selected: Option<String>,
    state: State,
    /// A reply consumed during drawing still needs its save failure shown by
    /// the next event pass, which can create an app toast.
    pending_save_error: Option<String>,
    /// No frame has been drawn for the current request yet; only that draw
    /// waits briefly for its reply.
    first_frame: bool,
    /// When the current request was sent; the search status appears only
    /// after a short delay so a fast reply does not refresh the status strip.
    request_at: std::time::Instant,
    /// The search-status suffix last drawn, compared with the next one when a
    /// reply arrives so only a visible change asks for a redraw.
    suffix_shown: Option<&'static str>,
    pages: Option<StyledPagination>,
    /// When the current pagination started and the layout time spent on it,
    /// for the completion debug log.
    layout_timing: (std::time::Instant, std::time::Duration),
    layout_error: Option<String>,
    /// How far down the first page's text goes.
    text_height: Option<i32>,
    pager: Pager,
    /// The pager shows: the content needs more than one page.
    paged: bool,
    /// The definition area without the pager row, and with it.
    body_full: Rect,
    body_paged: Rect,
    body: Rect,
}
impl Lookup {
    /// `word` is where the looked-up text is on the page. The compact card
    /// Opens on the half of the screen away from it (the bottom half when
    /// unknown, which is how the at-bottom setting keeps it there), so the
    /// word, its sentence and the selection handles stay visible; in
    /// landscape it stands at the side away from the word.
    pub fn new(
        query: &str,
        worker: Rc<Worker>,
        t: &Theme,
        screen: Rect,
        word: Option<Rect>,
        selection: crate::dictionary::sets::Selection,
    ) -> Self {
        let mut field = TextField::new("Word");
        field.limit = Some(QUERY_LIMIT);
        field.edit(&TextInput::Insert(one_line(query)));
        let asked = true;
        let request = worker.lookup_in(query.into(), false, selection.clone());
        let mut keyboard = Keyboard::default();
        keyboard.set_submit(SUBMIT);
        keyboard.place(screen, t);
        let revision = worker.revision();
        let action = |label| Button::new(label, ButtonKind::Secondary);
        let mut lookup = Self {
            screen,
            word,
            expanded: false,
            grew: false,
            sheet: Sheet::panel(Rect::default(), screen),
            worker,
            request,
            selection,
            active_set: crate::dictionary::sets::DEFAULT.into(),
            set_known: false,
            query: query.into(),
            pending: true,
            complete: false,
            asked,
            preparing: None,
            matches: vec![],
            sets: vec![],
            revision,
            picker: None,
            history: Vec::new(),
            restore_page: None,
            session_live: true,
            word_press: None,
            back: IconButton::new(Icon::ArrowLeft),
            heading: Rect::default(),
            heading_press: Press::default(),
            expand: IconButton::new(Icon::Expand),
            close: IconButton::new(Icon::Close),
            previous: Button::new("‹", ButtonKind::Secondary),
            switcher: DropDown::default(),
            next: Button::new("›", ButtonKind::Secondary),
            forms_offer: None,
            download: Button::new("Download", ButtonKind::Secondary),
            divider: 0,
            actions_divider: None,
            field,
            keyboard,
            search: Button::new("Look up", ButtonKind::Primary),
            manage: Button::new("Manage dictionaries", ButtonKind::Secondary),
            actions: [action("Highlight"), action("Note"), action("Search"), action("Extend")],
            style_picker: None,
            returning: false,
            catalog: Vec::new(),
            sources: Vec::new(),
            warnings: Vec::new(),
            selected: None,
            state: State::NoResult,
            pending_save_error: None,
            first_frame: true,
            request_at: std::time::Instant::now(),
            suffix_shown: None,
            pages: None,
            layout_timing: (std::time::Instant::now(), std::time::Duration::ZERO),
            layout_error: None,
            text_height: None,
            pager: Pager::new(1),
            paged: false,
            body_full: Rect::default(),
            body_paged: Rect::default(),
            body: Rect::default(),
        };
        lookup.place(t);
        lookup
    }
    /// Opens expanded, as ⤢ last left the card.
    pub fn expanded(mut self, t: &Theme) -> Self {
        self.expanded = true;
        self.place(t);
        self
    }
    /// Types in `layouts` (`Settings::keyboard_layouts`), not English alone.
    pub fn with_keyboard_layouts(mut self, layouts: &[KeyboardLayout], t: &Theme) -> Self {
        let visible = self.keyboard.visible;
        self.keyboard = Keyboard::new(layouts);
        self.keyboard.set_submit(SUBMIT);
        self.keyboard.visible = visible;
        self.keyboard.place(self.screen, t);
        self
    }
    /// Offers `module`, the Russian word-forms pack, under Russian misses.
    pub fn with_forms_offer(mut self, module: Option<Module>, t: &Theme) -> Self {
        if let Some(module) = &module {
            self.download.label = format!("Download ({})", file_size(module.download));
        }
        self.forms_offer = module;
        self.place(t);
        self
    }
    /// The card's rectangle on screen. Touches outside it belong to the book
    /// page (a selection handle) or close the card.
    pub fn rect(&self, t: &Theme) -> Rect {
        self.frame(t)
    }
    /// Whether the book selection's handles can be dragged beside the card:
    /// only on the plain card, not while picking a dictionary or typing.
    pub fn allows_handles(&self) -> bool {
        !self.picking() && !self.keyboard.visible && self.history.is_empty()
    }
    /// How many looked-up words lead back to the book's word.
    #[cfg(test)]
    pub(crate) fn depth(&self) -> usize {
        self.history.len()
    }
    /// The middle of ⤢ (⤡ while expanded).
    #[cfg(test)]
    pub(crate) fn expand_point(&self) -> crate::geom::Point {
        self.expand.rect().center()
    }
    /// The middle of an action strip button (Highlight, Note, Search, Extend).
    #[cfg(test)]
    pub(crate) fn action_point(&self, index: usize) -> crate::geom::Point {
        self.actions[index].rect().center()
    }
    /// Shows the style picker in the action strip's place, `mark`
    /// selected; `color` screens also pick a colour.
    pub fn pick_style(&mut self, t: &Theme, mark: crate::annotations::Mark, color: bool) {
        self.style_picker = Some(StylePicker::new(mark, color));
        self.place(t);
    }
    #[cfg(test)]
    pub(crate) fn style_picker(&self) -> Option<&StylePicker> {
        self.style_picker.as_ref()
    }
    fn landscape(&self) -> bool {
        self.screen.w > self.screen.h
    }
    /// A picker takes the card's place.
    fn picking(&self) -> bool {
        self.picker.is_some()
    }
}

#[cfg(test)]
mod test_support;
#[cfg(test)]
pub(super) use test_support::{fit_samples, forms_pack};

#[cfg(test)]
mod tests;
