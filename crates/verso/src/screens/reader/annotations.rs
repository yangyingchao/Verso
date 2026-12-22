//! The reader's highlights, notes and bookmarks. `State` holds the book's
//! annotation collection, its saves, imports and page resolutions; `View` is
//! the Notes overlay (the list, an entry's details and the note editor);
//! `ExtendBar` is the Previous/Next/Done/Cancel bar while a selection is
//! extended across pages.

mod bookmarks;
mod composition;
mod draw;
mod edits;
mod extend_bar;
mod import_export;
mod input;
mod replies;
mod state;
mod view;

use crate::screens::navigation::Navigation as HeaderNav;
use import_export::import_summary;
use view::{bookmark_label, format_page_status};

#[cfg(test)]
use crate::annotations::{Color, Style};
use crate::{
    annotations::{Annotation, Collection, Kind, NOTE_LIMIT, export::Export, import::Preview, worker},
    document::{
        Opening, PageMap, PageNumbering,
        thread::{Command, OpeningRequest, Reply, Resolved, Worker},
    },
    geom::Rect,
    gfx::{HAlign, Icon},
    page_layout::PageNumbers,
    platform::TextInput,
    screens::EventCx,
    ui::{
        gesture::Gesture,
        theme::{PAPER, Theme},
        widget::DrawCx,
        widgets::{Button, ButtonKind, Keyboard, KeyboardLayout, List, Pager, Row, Segmented, TextArea, TextField},
    },
};
use std::path::PathBuf;
#[derive(Default)]
pub(super) struct State {
    pub service: Option<worker::Worker>,
    pub collection: Collection,
    pub revision: u64,
    /// The `Page::annotation_revision` of pages painted with the current
    /// records, from the last resolution (`Reply::Resolved::painted`).
    pub painted: u64,
    pub resolved: Vec<Resolved>,
    /// Indices the last applied resolution removed (lost bulk-imported
    /// bookmarks), numbered before the removal; the reader takes them to
    /// remap the open Notes view (`View::records_removed`).
    pub removed: Vec<usize>,
    pub ready: bool,
    pub resolving: bool,
    pub paint_pending: bool,
    pub pending: bool,
    pub transition: Option<Completion>,
    before_edit: Option<(Collection, Vec<Resolved>)>,
    /// Loading the committed collection failed; nothing can be saved.
    pub load_error: Option<String>,
    /// The latest save failed and its snapshot is waiting for a retry.
    pub save_error: Option<String>,
    /// Explicit continuation acknowledges presentation, never persistence.
    pub save_deferred: bool,
    pub save_failure_id: u64,
    /// Reading, parsing or validating the chosen KOReader file failed, or its
    /// preview became stale. Shown only in Import, separate from save retries.
    pub import_error: Option<String>,
    pub preview: Option<Preview>,
    import_saved: Option<ImportCounts>,
    pub preview_resolved: Vec<Resolved>,
    pub import_id: u64,
    pub importing: bool,
    pub exporting: bool,
    /// The latest export's destination, or why it failed. Separate from the
    /// other errors: exporting never changes annotations or their saving.
    pub export_result: Option<Result<PathBuf, String>>,
    /// A page bookmark waiting for its page's opening words, with the
    /// resolution revision it was asked under.
    pub bookmark_request: Option<(OpeningRequest, u64)>,
    /// The last opening-words request ID; IDs are never reused.
    bookmark_id: u64,
    /// The running save toggled a bookmark: its success shows no "Saved"
    /// (the mark or the ribbon is the confirmation). Failures still show.
    quiet: bool,
    /// The KOReader check's reply, for the reader to take
    /// (`Reader::koreader_checked`).
    pub koreader: Option<Result<Option<(crate::koreader::OnOpen, crate::koreader::Progress)>, String>>,
}
/// What a KOReader import preview found (`State::preview_counts`).
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct ImportCounts {
    /// New highlights, including unresolved ones (imported all the same).
    pub highlights: usize,
    pub unresolved_highlights: usize,
    /// New page bookmarks that resolved; only these are imported.
    pub bookmarks: usize,
    pub unresolved_bookmarks: usize,
    pub duplicates: usize,
    pub updates: usize,
    pub unsupported: usize,
}
/// What toggling the bookmark on a page did or needs.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Toggle {
    /// Every bookmark on the page was removed.
    Removed,
    /// A bookmark on the page has a note: ask before removing it.
    Confirm,
    /// The page's opening words were asked for; the bookmark is added when
    /// they arrive (`State::receive_opening`).
    Requested,
}
/// Why a highlight or note can't be saved right now.
pub(super) const NOT_READY: &str = "Highlights aren't ready to save yet. Try again in a moment.";
pub(super) enum Completion {
    Highlight,
    Note,
    Remove,
    Import,
}

pub(super) enum Event {
    Close,
    Jump(usize),
    Remove(usize),
    Preview(PathBuf),
    Confirm,
    CancelImport,
    Retry,
    /// Save the editor's note (raw text; blank means no note).
    SaveNote(NoteTarget, String),
    DeleteNote(usize),
    CancelNote(HeaderNav),
    Export,
}
/// What the note editor writes to.
#[derive(Clone)]
pub(super) enum NoteTarget {
    /// A selection that isn't saved yet; saving the note saves it too.
    New(Box<Annotation>),
    /// A saved entry, by index.
    Existing(usize),
}
enum Mode {
    List,
    Detail(usize),
    Import,
    Export,
    Note(NoteTarget),
}
/// The Notes list's filter segments, in order.
const FILTERS: [&str; 3] = ["All", "Highlights", "Bookmarks"];
pub(super) struct View {
    back: crate::ui::widgets::IconButton,
    close: crate::ui::widgets::IconButton,
    overflow: crate::ui::widgets::IconButton,
    menu: Option<crate::ui::widgets::PopupMenu>,
    list: List,
    pager: Pager,
    detail_pagination: crate::ui::widgets::pager::universal::UniversalPagination,
    filter: Segmented,
    ids: Vec<usize>,
    subset: bool,
    picker: Rect,
    outside: bool,
    direct: bool,
    editor_from_reader: bool,
    mode: Mode,
    import: Button,
    export: Button,
    primary: Button,
    remove: Button,
    edit_note: Button,
    delete_note: Button,
    save_note: Button,
    field: TextField,
    note: TextArea,
    original: String,
    keyboard: Keyboard,
    layouts: Vec<KeyboardLayout>,
    screen: Rect,
    body: Rect,
    list_rect: Rect,
    here: Option<usize>,
    detail_body: Rect,
    detail_pages: Vec<String>,
    detail_segments: Vec<Vec<(String, u8, i32)>>,
    preview_path: Option<PathBuf>,
    preview_stage: bool,
    theme: Theme,
    tabs: [Rect; 3],
    tab_down: Option<usize>,
    rows: Vec<(usize, Rect)>,
    row_pages: Vec<Vec<(usize, i32)>>,
    row_press: crate::ui::widget::Press,
    row_down: Option<usize>,
    list_anchor: Option<String>,
    measured: bool,
    revision: u64,
    universal: crate::ui::widgets::pager::universal::UniversalPagination,
    navigation: crate::ui::widgets::pager::collection::Collection,
    swipe: crate::ui::widgets::pager::gesture::PaginationGesture,
    pub pagination_swipe: crate::store::PaginationSwipe,
    prompt: Option<Prompt>,
    pub(super) recovery: Option<crate::ui::widgets::recovery::Recovery>,
    pub(super) error_shown: bool,
    unsaved_hit: Option<Rect>,
}
#[derive(Clone, Copy)]
enum Prompt {
    Discard(HeaderNav),
    Remove(usize),
    Blank(usize),
    DeleteNote(usize),
}
pub(super) struct ExtendBar {
    buttons: Vec<Button>,
    rect: Rect,
    /// The current touch started on the bar (and not on a selection handle).
    owns: bool,
    origin: Option<usize>,
    counter: Rect,
}

#[cfg(test)]
mod tests;

/// In-memory list/detail context. Collection coordinates never become book positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    filter: usize,
    page: usize,
    list_anchor: Option<String>,
    detail: Option<String>,
    subset: Option<Vec<String>>,
    direct: bool,
}
