//! Text discovery uses a local draft. Only Save & rescan changes the two
//! Settings leaves atomically, then asks the existing coalescing Library worker
//! to apply that scope. A failed save retains both the draft and saved rule.
use crate::geom::Rect;
use crate::library::format::TextFiles;
use crate::platform::TextInput;
use crate::screens::{Action, EventCx};
use crate::store::Settings;
use crate::ui::gesture::Gesture;
use crate::ui::theme::Theme;
use crate::ui::widget::DrawCx;
use crate::ui::widgets::ButtonKind;

use super::input_panel::{InputPanel, PanelEvent};
use super::model::{Page, Row, RowEvent, RowId, Section};
use super::{Env, PageId};

const NOTE: &str = "Files named README, LICENSE and similar, and My Clippings, stay hidden.";
const RANGE: &str = "0–100,000 KB. 1 KB = 1,024 bytes. 0 removes the size cutoff.";
const ERROR: &str = "Enter a whole number from 0 to 100,000 KB.";

pub(super) fn summary(s: &Settings) -> String {
    match (s.text_files, s.text_files_min_kb) {
        (false, _) => "Off".into(),
        (true, 0) => "Any size".into(),
        (true, kb) => format!("At least {kb} KB"),
    }
}

fn parse_min_kb(typed: &str) -> Option<u32> {
    (!typed.is_empty() && typed.bytes().all(|c| c.is_ascii_digit()))
        .then(|| typed.parse::<u32>().ok())
        .flatten()
        .filter(|&kb| kb <= TextFiles::MAX_MIN_KB)
}

pub(super) struct TextFilesPage {
    env: Env,
    panel: InputPanel,
    draft: TextFiles,
    saved: TextFiles,
    worker: Option<crate::library::worker::Worker>,
    scanning: bool,
    scan_error: Option<String>,
    input_error: bool,
    scan_ticket: u64,
}

impl TextFilesPage {
    pub(super) fn new(t: &Theme, screen: Rect, env: Env) -> Self {
        let s = env.store.settings();
        let mut panel = InputPanel::new(t, screen, &s.keyboard_layouts, "Minimum file size", "Size in KB").numbers();
        panel.save.label = "Done".into();
        Self {
            env,
            panel,
            draft: s.text_files(),
            saved: s.text_files(),
            worker: None,
            scanning: false,
            scan_error: None,
            input_error: false,
            scan_ticket: 0,
        }
    }

    fn open_panel(&mut self, t: &Theme) {
        self.panel.open(t, &self.draft.min_kb.to_string(), 32);
        self.input_error = false;
    }

    fn save_min(&mut self, cx: &mut EventCx) {
        let Some(kb) = parse_min_kb(self.panel.field.value()) else {
            self.input_error = true;
            self.panel.save.enabled = false;
            cx.redraw();
            return;
        };
        self.draft.min_kb = kb;
        self.input_error = false;
        self.panel.close();
    }

    fn apply_input(&mut self, input: &TextInput, cx: &mut EventCx) {
        if matches!(input, TextInput::Submit) {
            self.save_min(cx);
            return;
        }
        self.panel.field.edit(input);
        self.input_error = parse_min_kb(self.panel.field.value()).is_none();
        self.panel.save.enabled = !self.input_error;
    }

    fn start_scan(&mut self) {
        let worker = self.env.store.library_worker(self.env.waker.clone());
        // set_text_files requests exactly one scoped pass; retry requests one
        // only when the same scope has already been applied.
        if !worker.set_text_files(self.saved) {
            self.scan_ticket = worker.rescan();
        } else {
            self.scan_ticket = worker.progress_import_revision().1;
        }
        self.worker = Some(worker);
        self.scanning = true;
        self.scan_error = None;
    }

    fn save_and_scan(&mut self, cx: &mut EventCx) {
        if self.draft == self.saved {
            return;
        }
        let draft = self.draft;
        if super::save(&self.env.store, cx, "text files", |s| {
            s.text_files = draft.show;
            s.text_files_min_kb = draft.min_kb;
        }) {
            self.saved = draft;
            self.start_scan();
        }
    }
}

impl Page for TextFilesPage {
    fn notice_area(&self, screen: Rect) -> Rect {
        self.panel.notice_area(screen)
    }
    fn id(&self) -> PageId {
        PageId::TextFiles
    }

    fn sections(&self) -> Vec<Section> {
        let mut rows =
            vec![Row::switch("show", "Include text files", self.draft.show).keywords(&["txt", "plain text"])];
        if self.draft.show {
            rows.push(
                Row::link("min_size", "Minimum file size")
                    .value(format!("{} KB", self.draft.min_kb))
                    .keywords(&["txt", "kb", "small", "readme"])
                    .note(if self.input_error { ERROR } else { RANGE }),
            );
        }
        let discovery = Section::labelled("Discovery", rows);
        let excluded = Section::labelled("Always excluded", vec![Row::text("exclusions", NOTE)]);
        let mut rows = vec![];
        if self.scanning {
            rows.push(Row::text("scan_status", "Rescanning Library… Derived counts are being updated."));
        }
        if let Some(error) = &self.scan_error {
            rows.push(
                Row::button("retry", "Retry Library rescan", ButtonKind::Secondary)
                    .note(format!("Preferences are saved. Library results are stale or unavailable. {error}")),
            );
        }
        rows.push(
            Row::button("save_rescan", "Save & rescan", ButtonKind::Primary)
                .compact()
                .enabled(self.draft != self.saved && !self.scanning && !self.input_error)
                .note("Rescans Library. Files stay on disk."),
        );
        vec![discovery, excluded, Section::new(rows).at_bottom()]
    }

    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        match (id, event) {
            ("show", RowEvent::Switch(on)) => {
                self.draft.show = on;
                if !on {
                    self.panel.close();
                    self.input_error = false;
                }
            }
            ("min_size", RowEvent::Tap) if self.draft.show => self.open_panel(cx.theme),
            ("save_rescan", RowEvent::Tap) => self.save_and_scan(cx),
            ("retry", RowEvent::Tap) => self.start_scan(),
            _ => {}
        }
        Action::None
    }

    fn on_background(&mut self, cx: &mut EventCx) {
        let Some(worker) = &self.worker else { return };
        let status = worker.status_snapshot();
        if !status.scanning && status.rescan >= self.scan_ticket && !worker.progress_import_revision().2 {
            self.scanning = false;
            self.scan_error = (!status.errors.is_empty() || !status.missing.is_empty()).then(|| {
                if !status.missing.is_empty() {
                    "A watched folder is unavailable.".into()
                } else {
                    status.errors.join("; ")
                }
            });
        }
        cx.redraw();
    }

    fn can_auto_turn(&self) -> bool {
        self.draft == self.saved && !self.scanning
    }

    fn has_overlay(&self) -> bool {
        self.panel.open
    }

    fn draw_overlay(&mut self, cx: &mut DrawCx) {
        self.panel.draw(cx);
        if self.input_error {
            let t = cx.theme;
            let heading = self.panel.heading_rect().inset_xy(0, t.border);
            cx.fill(heading, crate::ui::theme::PAPER);
            cx.line(ERROR, t.caption, heading, crate::gfx::HAlign::Left);
        }
    }

    fn overlay_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Action {
        match self.panel.on_gesture(g, cx.theme) {
            Some(PanelEvent::Input(input)) => self.apply_input(&input, cx),
            Some(PanelEvent::Cancel) => self.panel.close(),
            Some(PanelEvent::Save) => self.save_min(cx),
            None => {}
        }
        Action::None
    }

    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if !self.panel.open {
            return false;
        }
        cx.redraw();
        self.apply_input(input, cx);
        true
    }

    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"draft":{"show":self.draft.show,"min_kb":self.draft.min_kb},"saved":{"show":self.saved.show,"min_kb":self.saved.min_kb},"editor":self.panel.open,"input_error":self.input_error,"scanning":self.scanning,"scan_error":self.scan_error})
    }
}

#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect) -> Vec<crate::ui::fit::Parts> {
    let dir = tempfile::tempdir().unwrap();
    let store = crate::store::Store::at(dir.path().join("data"));
    let mut page = TextFilesPage::new(t, screen, super::screen::tests::env(&store));
    page.open_panel(t);
    vec![page.panel.fit_parts("Text files size panel")]
}

#[cfg(test)]
mod tests {
    use super::super::screen::tests::{env, with_cx};
    use super::*;

    #[test]
    fn numeric_input_rejects_instead_of_changing_invalid_intent() {
        for input in ["", "+1", "-1", "1.5", " 1", "1 ", "10x", "100001", "99999999999999"] {
            assert_eq!(parse_min_kb(input), None, "{input}");
        }
        for (input, expected) in [("0", 0), ("50", 50), ("100000", 100000)] {
            assert_eq!(parse_min_kb(input), Some(expected));
        }
    }

    #[test]
    fn invalid_hardware_submit_keeps_inline_error_disabled_save_and_exact_draft() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::store::Store::at(dir.path().join("data"));
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1272, 1696);
        let mut page = TextFilesPage::new(&t, screen, env(&store));
        let saved = store.settings_saves();
        let draft = page.draft;
        page.open_panel(&t);
        page.panel.field.set_value("100001");
        with_cx(&t, screen, &mut false, |cx| {
            assert!(page.on_text_input(&TextInput::Submit, cx));
            assert!(cx.toast.is_none());
        });
        assert!(page.input_error && page.panel.open && !page.panel.save.enabled);
        assert_eq!(page.panel.field.value(), "100001");
        assert_eq!(page.draft, draft);
        assert_eq!(store.settings_saves(), saved);
        assert_eq!(page.sections()[0].rows.iter().find(|r| r.id == "min_size").unwrap().note.as_deref(), Some(ERROR));
    }

    #[test]
    fn drafts_hide_cancel_and_failed_save_preserve_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::store::Store::at(dir.path().join("data"));
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1272, 1696);
        let mut page = TextFilesPage::new(&t, screen, env(&store));
        let mut redraw = false;
        with_cx(&t, screen, &mut redraw, |cx| {
            page.open_panel(&t);
            page.panel.field.edit(&TextInput::Clear);
            page.panel.field.edit(&TextInput::Insert("0".into()));
            page.save_min(cx);
            assert_eq!(page.draft.min_kb, 0);
            assert_eq!(store.settings().text_files_min_kb, 50);
            page.open_panel(&t);
            page.on_row("show", RowEvent::Switch(false), cx);
            assert!(!page.panel.open);
            assert!(!page.sections()[0].rows.iter().any(|r| r.id == "min_size"));
            assert_eq!(page.draft.min_kb, 0);
            // A real filesystem failure before rename must retain saved intent.
            std::fs::create_dir_all(store.root()).unwrap();
            std::fs::create_dir(store.root().join("settings.json.tmp")).unwrap();
            page.save_and_scan(cx);
            assert_eq!(store.settings().text_files(), TextFiles::default());
            assert_eq!(page.draft, TextFiles { show: false, min_kb: 0 });
            assert!(!page.scanning);
        });
    }

    #[test]
    fn save_writes_both_draft_fields_once_and_restart_retains_them() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::store::Store::at(dir.path().join("data"));
        let root = dir.path().join("books");
        std::fs::create_dir(&root).unwrap();
        store.save_library_folders(vec![root]).unwrap();
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1272, 1696);
        let mut page = TextFilesPage::new(&t, screen, env(&store));
        let before = store.settings_saves();
        let mut redraw = false;
        with_cx(&t, screen, &mut redraw, |cx| {
            page.save_and_scan(cx);
            assert_eq!(store.settings_saves(), before, "unchanged drafts cause no write or rescan");
            assert!(!page.scanning);
            page.draft = TextFiles { show: false, min_kb: 100_000 };
            page.save_and_scan(cx);
            assert_eq!(store.settings_saves(), before + 1, "one atomic changed-fields save");
            assert_eq!(store.settings().text_files(), page.draft);
            assert!(page.scanning);
            assert_eq!(crate::store::Store::at(store.root()).settings().text_files(), page.draft);
        });
    }
}
