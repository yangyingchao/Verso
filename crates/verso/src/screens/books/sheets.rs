//! The Books sheets: `NameSheet` (naming a folder), `Details` (a book's
//! details, paged by `detail_pages`, synopsis from `synopsis_html`),
//! `ConfirmDelete` and `PageJump`, plus `refresh_sheet_page`.
//! Naming eligibility reuses the file owner's pure syntax check; collisions and
//! filesystem validation still execute on the existing mutation worker.
use super::text::reading_stats;
use super::*;

pub(super) use files::NameOperation;
pub(super) enum NameEvent {
    Submit,
    Cancel,
}
pub(super) struct NameSheet {
    pub(super) sheet: Sheet,
    pub(super) operation: NameOperation,
    pub(super) field: TextField,
    pub(super) keyboard: Keyboard,
    pub(super) submit: Button,
    pub(super) cancel: Button,
    pub(super) error: String,
    pub(super) error_rect: Rect,
    error_details: Option<Details>,
    title: String,
    title_rect: Rect,
    path_rect: Rect,
    pub(super) identity: Option<files::Identity>,
    pub(super) working: bool,
    pub(super) pending_save: bool,
    screen: Rect,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NameResume {
    operation: NameOperation,
    draft: crate::ui::widgets::text_field::EditState,
    keyboard: bool,
    error: String,
    identity: Option<files::Identity>,
    pending_save: bool,
}
impl NameSheet {
    pub(super) fn resume(&self) -> NameResume {
        NameResume {
            operation: self.operation.clone(),
            draft: self.field.state(),
            keyboard: self.keyboard.visible,
            error: self.error.clone(),
            identity: self.identity.clone(),
            pending_save: self.pending_save,
        }
    }
    pub(super) fn restore(resume: &NameResume, t: &Theme, screen: Rect, layouts: &[KeyboardLayout]) -> Self {
        let mut sheet = Self::new(t, screen, resume.operation.clone(), layouts);
        sheet.field.restore(&resume.draft);
        sheet.keyboard.visible = resume.keyboard;
        sheet.field.focused = resume.keyboard;
        sheet.error = resume.error.clone();
        sheet.identity = resume.identity.clone();
        sheet.pending_save = resume.pending_save;
        if sheet.pending_save {
            sheet.submit.label = "Retry saving".into();
            sheet.submit.content_padding(0);
        }
        sheet.sync_submit();
        sheet
    }
    pub(super) fn new(t: &Theme, screen: Rect, operation: NameOperation, layouts: &[KeyboardLayout]) -> Self {
        let (title, label, value) = match &operation {
            NameOperation::Create(_) => ("New folder", "Create", String::new()),
            NameOperation::Rename(path) => ("Rename folder", "Rename", collections::name(path)),
        };
        let t = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let mut keyboard = Keyboard::reference_action(layouts, None);
        keyboard.visible = true;
        keyboard.place(screen, &t);
        let top = (keyboard.rect().y - t.px(202.)).max(screen.y);
        let sheet = Sheet::contextual(Rect::new(screen.x, top, screen.w, screen.bottom() - top), screen, true).unwrap();
        let title_rect = Rect::new(screen.x + t.px(16.), top + t.px(13.), screen.w - 2 * t.px(16.), t.px(24.));
        let mut field = TextField::new("Folder name");
        field.edit(&TextInput::Insert(value));
        field.focused = true;
        field.place(Rect::new(title_rect.x, title_rect.bottom() + t.px(16.), title_rect.w, t.px(44.)));
        let path_rect = Rect::new(title_rect.x, field.rect().bottom() + t.px(7.), title_rect.w, t.px(16.));
        let error_rect = Rect { y: path_rect.bottom(), h: t.px(28.), ..path_rect };
        let y = error_rect.bottom() + t.px(4.);
        let width = t.px(84.);
        let mut submit = Button::control(label, ButtonKind::Primary);
        submit.place(Rect::new(title_rect.right() - width, y, width, t.px(44.)), &t);
        let mut cancel = Button::control("Cancel", ButtonKind::Secondary);
        cancel.place(Rect::new(submit.rect().x - t.px(8.) - width, y, width, t.px(44.)), &t);
        let path = match &operation {
            NameOperation::Create(p) | NameOperation::Rename(p) => p,
        };
        let identity = files::Identity::read(path).ok();
        let mut result = Self {
            sheet,
            operation,
            field,
            keyboard,
            submit,
            cancel,
            error: String::new(),
            error_rect,
            error_details: None,
            title: title.into(),
            title_rect,
            path_rect,
            identity,
            working: false,
            pending_save: false,
            screen,
        };
        result.sync_submit();
        result
    }
    fn sync_submit(&mut self) {
        self.submit.enabled = !self.working && (self.pending_save || files::folder_name(self.field.value()).is_ok());
    }
    fn layout_visibility(&mut self, t: &Theme) {
        let top =
            if self.keyboard.visible { self.keyboard.rect().y - t.px(202.) } else { self.screen.bottom() - t.px(202.) }
                .max(self.screen.y);
        let delta = top - self.sheet.rect().y;
        if delta == 0 {
            return;
        }
        self.sheet = Sheet::contextual(
            Rect::new(self.screen.x, top, self.screen.w, self.screen.bottom() - top),
            self.screen,
            true,
        )
        .unwrap();
        self.title_rect.y += delta;
        self.path_rect.y += delta;
        self.error_rect.y += delta;
        self.field.place(Rect { y: self.field.rect().y + delta, ..self.field.rect() });
        self.cancel.place(Rect { y: self.cancel.rect().y + delta, ..self.cancel.rect() }, t);
        self.submit.place(Rect { y: self.submit.rect().y + delta, ..self.submit.rect() }, t);
    }
    pub(super) fn draw(&mut self, cx: &mut DrawCx) {
        self.sync_submit();
        self.layout_visibility(cx.theme);
        self.sheet.draw(cx);
        cx.line(
            &self.title,
            cx.theme.text(crate::ui::theme::TypeRole::ScreenTitle).size(cx.theme.px_f32(20.)),
            self.title_rect,
            HAlign::Left,
        );
        cx.line(
            "Folder name",
            cx.theme.small.gray(crate::ui::theme::SECONDARY),
            Rect { y: self.field.rect().y - cx.theme.px(16.), h: cx.theme.px(16.), ..self.path_rect },
            HAlign::Left,
        );
        self.field.draw(cx);
        let path = match &self.operation {
            NameOperation::Create(p) => p.as_path(),
            NameOperation::Rename(p) => p.parent().unwrap_or(p),
        };
        cx.line(&path.display().to_string(), cx.theme.small.gray(INK2), self.path_rect, HAlign::Left);
        let long = cx.text.width(&self.error, cx.theme.caption) > self.error_rect.w as f32;
        cx.line(
            if long { "Couldn’t finish. Tap for details." } else { &self.error },
            cx.theme.caption,
            self.error_rect,
            HAlign::Left,
        );
        self.submit.draw(cx);
        self.cancel.draw(cx);
        self.keyboard.draw(cx);
        if let Some(d) = &mut self.error_details {
            d.draw(cx);
        }
    }
    pub(super) fn error_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) {
        if let Some(d) = &mut self.error_details {
            d.on_key(key, cx);
        }
    }
    pub(super) fn error_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> bool {
        if let Some(d) = &mut self.error_details {
            if d.on_gesture(g, cx) {
                self.error_details = None;
            }
            cx.redraw();
            return true;
        }
        let hit = Rect::new(self.path_rect.x, self.path_rect.y, self.path_rect.w, cx.theme.px(44.));
        if !self.error.is_empty() && matches!(g, Gesture::Tap(p) if hit.contains(*p)) {
            self.error_details = Some(Details::from_text(cx.theme, self.screen, "Folder change", self.error.clone()));
            cx.redraw();
            return true;
        }
        false
    }
    pub(super) fn edit(&mut self, input: &TextInput) -> Option<NameEvent> {
        if self.error_details.is_some() {
            return None;
        }
        if self.working || self.pending_save {
            return None;
        }
        match input {
            TextInput::Submit => return files::folder_name(self.field.value()).is_ok().then_some(NameEvent::Submit),
            TextInput::Dismiss => {
                self.keyboard.visible = false;
                self.field.focused = false;
            }
            _ if self.field.focused && self.field.edit(input) => self.error.clear(),
            _ => {}
        }
        self.sync_submit();
        None
    }
    pub(super) fn on_gesture(&mut self, g: &Gesture, t: &Theme) -> Option<NameEvent> {
        if self.working {
            return None;
        }
        if self.keyboard.visible
            && let Some(input) = self.keyboard.on_gesture_inside(g, t)
        {
            return input.and_then(|i| self.edit(&i));
        }
        if self.cancel.on_gesture(g) {
            return Some(NameEvent::Cancel);
        }
        if self.sheet.on_gesture(g) {
            if self.keyboard.visible {
                self.keyboard.visible = false;
                self.field.focused = false;
                return None;
            }
            return Some(NameEvent::Cancel);
        }
        self.sync_submit();
        if self.submit.on_gesture(g) {
            return Some(NameEvent::Submit);
        }
        if self.field.on_gesture(g) {
            self.field.focused = true;
            self.keyboard.visible = true;
        }
        None
    }
}

/// A synopsis as HTML for the styled text reader. Plain text (no tags) keeps
/// its paragraphs, which HTML would run together: blank lines part
/// paragraphs, single newlines break lines.
pub(super) fn synopsis_html(text: &str) -> String {
    let markup = text
        .match_indices('<')
        .any(|(i, _)| text[i + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!'));
    if markup {
        return text.to_owned();
    }
    let escaped = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace("\r\n", "\n");
    let mut html = String::with_capacity(escaped.len() + 64);
    let mut paragraph = Vec::new();
    for line in escaped.lines().map(str::trim).chain([""]) {
        if line.is_empty() {
            if !paragraph.is_empty() {
                html.push_str(&format!("<p>{}</p>", paragraph.join("<br>")));
                paragraph.clear();
            }
        } else {
            paragraph.push(line);
        }
    }
    html
}

/// A sheet of paged plain text, e.g. book details or a full folder path.
pub(crate) struct Details {
    pub(super) book: Option<super::details::BookDetails>,
    pub(super) sheet: Sheet,
    pub(super) pager: Pager,
    pub(super) pages: Vec<String>,
    pub(super) content: String,
    pub(super) text: Rect,
    acknowledgement: Option<Button>,
    failure_title: Option<Rect>,
    pub(super) recovery_owner: bool,
}
impl Details {
    pub(super) fn new(t: &Theme, screen: Rect, book: &Book, state: &BookState) -> Self {
        let content = format!(
            "{}\n\nAuthor: {}{}\n\nLanguage: {}\n\nStatus: {}{}\n\nFile: {}{}",
            book.metadata.title,
            if book.metadata.authors.is_empty() { "Unknown" } else { &book.metadata.authors },
            book.metadata.series_label().map(|s| format!("\n\nSeries: {s}")).unwrap_or_default(),
            library::language::describe(&book.metadata.language, state.language.as_ref()),
            status(state),
            if state.hidden_from_continue {
                " (removed from Home)"
            } else if state.pinned() {
                " (pinned to Home)"
            } else {
                ""
            },
            book.path.display(),
            book.error.as_ref().map(|e| format!("\n\nMetadata error: {e}")).unwrap_or_default()
        ) + &reading_stats(state).map(|stats| format!("\n\n{stats}")).unwrap_or_default();
        let mut details = Self::from_text(t, screen, "Book details", content);
        details.book = Some(super::details::BookDetails::new(book, state, screen, t));
        details
    }
    pub(crate) fn from_text(t: &Theme, screen: Rect, title: &str, content: String) -> Self {
        let sheet = Sheet::open(title, screen.h * 3 / 4, screen, t);
        let area = sheet.content(t);
        let mut pager = Pager::new(1);
        pager.place(Rect::new(area.x, area.bottom() - t.mm(11.0), area.w, t.mm(11.0)), t);
        let text = Rect { h: area.h - t.mm(13.0), ..area };
        Self {
            sheet,
            pager,
            pages: Vec::new(),
            content,
            text,
            book: None,
            acknowledgement: None,
            failure_title: None,
            recovery_owner: false,
        }
    }
    pub(super) fn recovery(mut self) -> Self {
        self.recovery_owner = true;
        self
    }
    pub(super) fn failure(t: &Theme, screen: Rect, title: &str, content: String) -> Self {
        let mut view = Self::from_text(t, screen, title, content);
        view.failure_title = view.sheet.title_rect(t);
        view.sheet = view.sheet.explicit_acknowledgement();
        let area = view.pager.rect();
        let height = t.px(44.);
        let width = t.px(120.);
        let hit = Rect::new(area.right() - width, area.y + (area.h - height) / 2, width, height);
        let mut button = Button::control("Close report", ButtonKind::Secondary);
        button.place_with_hit(hit.center_box(hit.w, t.px(40.)), hit);
        view.pager.place(Rect::new(area.x, area.y, (area.w - width - t.px(12.)).max(0), area.h), t);
        view.recovery_owner = true;
        view.acknowledgement = Some(button);
        view
    }
    pub(crate) fn draw(&mut self, cx: &mut DrawCx) {
        if self.pages.is_empty() {
            self.pages = detail_pages(cx.text, &self.content, cx.theme.body, self.text);
            self.pager.set(0, self.pages.len());
        }
        self.sheet.draw(cx);
        if let Some(title) = self.failure_title {
            cx.line(&self.sheet.title, cx.theme.title, title, HAlign::Left);
        }
        if let Some(page) = self.pages.get(self.pager.page) {
            let height = cx.text.measure(page, cx.theme.body, Some(self.text.w as f32)).1.ceil() as i32;
            cx.paragraph(page, cx.theme.body, Rect { h: height.min(self.text.h), ..self.text }, HAlign::Left);
        }
        self.pager.draw(cx);
        if let Some(button) = &self.acknowledgement {
            button.draw(cx);
        }
    }
    /// True when the sheet should close.
    pub(crate) fn on_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> bool {
        if self.book.is_some() {
            return self.book_gesture(g, cx);
        }
        if self.acknowledgement.as_mut().is_some_and(|button| button.on_gesture(g)) {
            return true;
        }
        if self.sheet.on_gesture(g) {
            return true;
        }
        let page = self.pager.page;
        self.pager.on_gesture(g);
        if let Gesture::Swipe { dir, .. } = g {
            self.pager.on_swipe(*dir);
        }
        if page != self.pager.page {
            refresh_sheet_page(self.sheet.rect(), cx);
        }
        false
    }
    pub(crate) fn on_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) {
        if let Some(book) = &mut self.book {
            let action = if key.step() > 0 {
                crate::ui::widgets::pager::collection::Navigation::Next
            } else {
                crate::ui::widgets::pager::collection::Navigation::Previous
            };
            if let Some(ticket) = book.collection.navigate(action) {
                book.collection.accept(ticket);
                cx.redraw();
            }
            return;
        }
        if self.pager.on_key(key).is_some() {
            refresh_sheet_page(self.sheet.rect(), cx);
        }
    }
}

/// Cleans a text sheet after a page change: a flash in light mode, none in
/// dark, where text on black ghosts too little to be worth a white flash.
pub(super) fn refresh_sheet_page(rect: Rect, cx: &mut EventCx) {
    cx.refresh(rect, if cx.dark { RefreshMode::Ui } else { RefreshMode::Full });
}

/// What a library confirmation sheet acts on once accepted.
#[derive(Clone)]
pub(super) enum ConfirmRequest {
    /// Waiting for the worker's count before this becomes `Item`.
    CountItem(Target),
    /// Waiting for the worker's count before this becomes `Selection`.
    CountSelection(Vec<Target>),
    Item(Target),
    Selection(Vec<Target>),
    /// Mark every book beneath a folder finished (true) or unfinished.
    /// Mark the books (ids) of a folder or group (its name) finished or not.
    Mark(String, Vec<String>, bool),
}

/// "Delete book?" with Cancel and Delete. Nothing is removed until Delete.
/// Also asks before deleting a dictionary set.
pub(crate) struct ConfirmDelete<T> {
    pub(crate) target: T,
    pub(super) sheet: Sheet,
    pub(super) message: String,
    pub(super) text: Rect,
    pub(crate) cancel: Button,
    pub(crate) delete: Button,
    /// A count or confirmed operation is running; the sheet ignores touches.
    pub(super) working: bool,
    pub(super) receipt: Option<files::DeleteReceipt>,
    management_title: Option<String>,
    pub(super) management_intro: Option<String>,
    pub(super) impact: Option<(usize, usize, usize, bool)>,
}
impl<T> ConfirmDelete<T> {
    pub(crate) fn new(t: &Theme, screen: Rect, target: T, title: &str, message: String) -> Self {
        Self::with_action(t, screen, target, title, message, "Delete", Icon::Trash)
    }
    /// Like `new`, with another name and icon on the accepting button.
    pub(crate) fn with_action(
        t: &Theme,
        screen: Rect,
        target: T,
        title: &str,
        message: String,
        action: &str,
        icon: Icon,
    ) -> Self {
        let sheet = Sheet::open(title, t.mm(62.0).min(screen.h - t.top_bar), screen, t);
        let c = sheet.content(t);
        let buttons_y = c.bottom() - t.margin - t.button_h;
        let text = Rect { h: buttons_y - c.y - t.mm(3.0), ..c };
        let w = (c.w - t.mm(3.0)) / 2;
        let mut cancel = Button::new("Cancel", ButtonKind::Secondary);
        cancel.place(Rect::new(c.x, buttons_y, w, t.button_h), t);
        let mut delete = Button::new(action, ButtonKind::Primary).with_icon(icon);
        delete.place(Rect::new(c.right() - w, buttons_y, w, t.button_h), t);
        Self {
            target,
            sheet,
            message,
            text,
            cancel,
            delete,
            working: false,
            receipt: None,
            management_title: None,
            management_intro: None,
            impact: None,
        }
    }
    /// Approved 61D prompt, scoped to Library destructive confirmations.
    pub(super) fn management(t: &Theme, screen: Rect, target: T, title: &str, message: String) -> Self {
        let t = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let landscape = screen.w > screen.h;
        let w = if landscape { t.px(288.) } else { screen.w };
        let h = if landscape { screen.h } else { t.px(300.) };
        let rect = Rect::new(screen.right() - w, screen.bottom() - h, w, h);
        let mut confirm = Self::new(&t, screen, target, title, message);
        confirm.sheet = Sheet::contextual(rect, screen, true).unwrap();
        confirm.management_title = Some(title.into());
        let x = rect.x + t.px(16.);
        confirm.text = Rect::new(x, rect.y + t.px(48.), w - t.px(32.), h - t.px(108.));
        let width = t.px(68.);
        let y = rect.bottom() - t.px(54.);
        confirm.delete = Button::control("Delete", ButtonKind::Primary);
        confirm.delete.place(Rect::new(rect.right() - t.px(16.) - width, y, width, t.px(44.)), &t);
        confirm.cancel = Button::control("Cancel", ButtonKind::Secondary);
        confirm.cancel.place(Rect::new(confirm.delete.rect().x - t.px(8.) - t.px(72.), y, t.px(72.), t.px(44.)), &t);
        confirm
    }
    pub(crate) fn draw(&self, cx: &mut DrawCx) {
        self.sheet.draw(cx);
        if let Some(title) = &self.management_title {
            let t = cx.theme;
            let r = self.sheet.rect();
            cx.line(
                title,
                t.text(crate::ui::theme::TypeRole::ScreenTitle),
                Rect::new(self.text.x, r.y + t.px(15.), self.text.w, t.px(24.)),
                HAlign::Left,
            );
            if let Some((books, folders, other, has_folders)) = self.impact.filter(|_| !self.working) {
                cx.line(
                    self.management_intro.as_deref().unwrap_or("The selected items will be permanently deleted."),
                    t.body.size(t.px_f32(12.)),
                    Rect { h: t.px(30.), ..self.text },
                    HAlign::Left,
                );
                let mut rows = vec![("Supported books", books)];
                if has_folders {
                    rows.extend([("Physical folders", folders), ("Other visible files", other)]);
                }
                let mut y = self.text.y + t.px(31.);
                let table = Rect::new(self.text.x, y, self.text.w, rows.len() as i32 * t.px(36.));
                cx.fill(table, crate::ui::theme::ROW);
                cx.canvas.stroke_rounded_rect(table, t.px_f32(2.), t.px_f32(1.), crate::ui::theme::DIVIDER);
                for (label, value) in rows {
                    let r = Rect::new(self.text.x + t.px(10.), y, self.text.w - t.px(20.), t.px(36.));
                    if y > table.y {
                        cx.hline(y, table.x, table.right(), t.hairline, crate::ui::theme::DIVIDER);
                    }
                    cx.line(label, t.body.size(t.px_f32(12.)).gray(INK2), r, HAlign::Left);
                    cx.line(&value.to_string(), t.body.size(t.px_f32(12.)), r, HAlign::Right);
                    y += t.px(36.);
                }
                let effects = if has_folders && books == 0 {
                    "This also removes hidden folder contents. Verso annotations are kept."
                } else if has_folders {
                    "Hidden folder contents are removed. Reading state and applicable KOReader sidecars are removed. Verso annotations are kept."
                } else {
                    "Reading state and applicable KOReader sidecars are removed. Verso annotations are kept."
                };
                cx.paragraph(
                    effects,
                    t.body.size(t.px_f32(12.)).leading(1.4),
                    Rect::new(self.text.x, y + t.px(8.), self.text.w, self.cancel.rect().y - y - t.px(8.)),
                    HAlign::Left,
                );
                self.cancel.draw(cx);
                self.delete.draw(cx);
                return;
            }
        }
        let height = cx.text.measure(&self.message, cx.theme.body, Some(self.text.w as f32)).1.ceil() as i32;
        cx.paragraph(&self.message, cx.theme.body, Rect { h: height.min(self.text.h), ..self.text }, HAlign::Left);
        self.cancel.draw(cx);
        self.delete.draw(cx);
    }
    /// Some(true) to delete, Some(false) to close without deleting.
    pub(crate) fn on_gesture(&mut self, g: &Gesture) -> Option<bool> {
        if self.working {
            return None;
        }
        if self.sheet.on_gesture(g) || self.cancel.on_gesture(g) {
            return Some(false);
        }
        self.delete.on_gesture(g).then_some(true)
    }
}
impl ConfirmDelete<()> {
    /// Transfer-only content fit; destructive and explicit-save hosts retain
    /// their own existing sheet layouts and gesture ownership.
    pub(super) fn transfer(base: &Theme, screen: Rect) -> Self {
        let t = base.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let mut prompt = Self::with_action(&t, screen, (), "File transfer",
            "Start a Wi-Fi file-transfer session? This may turn on Wi-Fi and make Verso available on your local network.".into(),
            "Start transfer", Icon::Transfer);
        prompt.fit_transfer(screen, &t, &mut crate::gfx::TextRenderer::new());
        prompt
    }

    /// Refit with the host's actual interface font before presenting it.
    pub(super) fn fit_transfer(&mut self, screen: Rect, base: &Theme, text: &mut crate::gfx::TextRenderer) {
        let t = base.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let width = screen.w - 2 * t.margin;
        let text_h = text.measure(&self.message, t.body, Some(width as f32)).1.ceil() as i32;
        let h = t.mm(13.) + t.px(8.) + text_h + t.px(12. + 44. + 16.);
        let h = h.min(screen.h - t.px(44.));
        if self.sheet.rect().h != h {
            self.sheet = Sheet::open("File transfer", h, screen, &t);
        }
        let c = self.sheet.content(&t);
        self.text = Rect::new(c.x, c.y + t.px(8.), c.w, text_h);
        let y = self.text.bottom() + t.px(12.);
        let w = (c.w - t.px(8.)) / 2;
        let r = Rect::new(c.x, y, w, t.px(44.));
        self.cancel.place_with_hit(r, r);
        let r = Rect::new(c.right() - w, y, w, t.px(44.));
        self.delete.place_with_hit(r, r);
    }
}

impl ConfirmDelete<ConfirmRequest> {
    pub(super) fn start_counting(&mut self) {
        self.message = match &self.target {
            ConfirmRequest::CountItem(_) => "Counting folder contents…".into(),
            ConfirmRequest::CountSelection(_) => "Counting selected items…".into(),
            _ => unreachable!("only a new folder or selection delete counts first"),
        };
        self.cancel.enabled = false;
        self.delete.enabled = false;
        self.working = true;
    }
    pub(super) fn finish_counting(&mut self, target: ConfirmRequest, message: String) {
        self.target = target;
        self.message = message;
        self.cancel.enabled = true;
        self.delete.enabled = true;
        self.working = false;
    }
    pub(super) fn start_working(&mut self) {
        self.message = match &self.target {
            ConfirmRequest::Selection(targets) => format!("Deleting {}…", counted(targets.len(), "item")),
            ConfirmRequest::Item(_) => "Deleting…".into(),
            ConfirmRequest::Mark(name, ..) => format!("Marking “{name}”…"),
            ConfirmRequest::CountItem(_) | ConfirmRequest::CountSelection(_) => {
                unreachable!("a counting sheet has no enabled accept button")
            }
        };
        self.cancel.enabled = false;
        self.delete.enabled = false;
        self.working = true;
    }
}

pub(super) fn detail_pages(
    renderer: &mut crate::gfx::TextRenderer,
    content: &str,
    style: crate::gfx::TextStyle,
    area: Rect,
) -> Vec<String> {
    let mut pages = Vec::new();
    let mut rest = content;
    while !rest.is_empty() {
        let boundaries: Vec<_> =
            rest.char_indices().map(|(i, _)| i).take(4096).chain(std::iter::once(rest.len())).collect();
        let mut low = 1;
        let mut high = boundaries.len() - 1;
        while low < high {
            let mid = (low + high).div_ceil(2);
            if renderer.measure(&rest[..boundaries[mid]], style, Some(area.w as f32)).1 <= area.h as f32 {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        let end = boundaries[low];
        pages.push(rest[..end].to_owned());
        rest = &rest[end..];
    }
    pages
}

/// The Books sheets in their fullest state, for `screens/fit_tests.rs`.
#[cfg(test)]
pub(in crate::screens) fn fit_samples(
    t: &Theme,
    screen: Rect,
    text: &mut crate::gfx::TextRenderer,
) -> Vec<crate::ui::fit::Parts> {
    use crate::ui::fit::{Parts, text_h};
    let line = |style: crate::gfx::TextStyle| style.line_height().ceil() as i32;
    let name = NameSheet::new(t, screen, NameOperation::Rename("/books/A folder with a long name".into()), &[]);
    let error = text_h(text, "A folder with this name already exists.", t.caption, name.error_rect.w);
    let mut crash =
        CrashSheet::new(t, screen, crate::report::CrashNotice { filename: "crash-20261122-123000.txt".into() });
    let details = Details::from_text(t, screen, "Book details", "A long line of details. ".repeat(200));
    let message = selection::selection_delete_message(&files::Contents { books: 12, folders: 2, other_files: 3 }, true);
    let confirm = ConfirmDelete::new(t, screen, (), "Delete 15 items?", message);
    let mut samples = vec![
        Parts::new("NameSheet", name.sheet.rect(), [name.cancel.rect(), name.submit.rect()])
            .reference(16., 16., 44.)
            .body(name.error_rect, error)
            .keyboard(name.keyboard.rect()),
        crash.view.fit_parts(&crate::screens::settings::shell::theme(t, screen), text, "CrashSheet"),
        Parts::new("Details", details.sheet.rect(), [details.pager.rect()]).body(details.text, line(t.body)),
        Parts::new("ConfirmDelete", confirm.sheet.rect(), [confirm.cancel.rect(), confirm.delete.rect()])
            .body(confirm.text, text_h(text, &confirm.message, t.body, confirm.text.w)),
    ];
    samples.extend(moving::fit_samples(t, screen, text));
    samples
}
