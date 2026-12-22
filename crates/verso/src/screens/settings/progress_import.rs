//! Canonical 71B uses the shared editorial Settings rows and pagination.
//! A revisioned, progress-only worker prepares consent and reports acknowledged
//! per-book writes. Navigation and normal Exit retain the job until its terminal
//! result is observed. The legacy setup/annotation import is deliberately separate.
use super::model::{Page, Row, RowEvent, RowId, Section};
use super::{Env, PageId};
use crate::geom::Rect;
use crate::gfx::{HAlign, TextRenderer, Weight};
use crate::koreader::progress_import::{Event, Imported, Job, Preview};
use crate::screens::{Action, EventCx};
use crate::ui::theme::{DIVIDER, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::ButtonKind;

/// Search indexes the destination from Library's real navigation row. A scan
/// must only start after entering it; preview actions are consent state, not
/// independently indexed preferences.
pub(super) fn search_sections() -> Vec<Section> {
    Vec::new()
}

fn counted(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

enum Stage {
    Preparing,
    Preview(Preview),
    Importing,
    Done(Imported),
    Failed(String),
}

pub(super) struct ProgressImportPage {
    env: Env,
    worker: crate::library::worker::Worker,
    stage: Stage,
    job: Option<Job>,
    cancelling: bool,
}

impl ProgressImportPage {
    pub(super) fn new(env: Env) -> Self {
        let worker = env.store.library_worker(env.waker.clone());
        let job = Some(Job::prepare(env.store.clone(), worker.clone(), env.open_book.clone(), env.waker.clone()));
        Self { env, worker, stage: Stage::Preparing, job, cancelling: false }
    }

    fn prepare(&mut self) {
        self.stage = Stage::Preparing;
        self.cancelling = false;
        self.job = Some(Job::prepare(
            self.env.store.clone(),
            self.worker.clone(),
            self.env.open_book.clone(),
            self.env.waker.clone(),
        ));
    }

    fn import(&mut self) {
        if !matches!(&self.stage, Stage::Preview(preview) if preview.importable()) {
            return;
        }
        let Stage::Preview(preview) = std::mem::replace(&mut self.stage, Stage::Importing) else { return };
        self.job = Some(Job::import(
            self.env.store.clone(),
            self.worker.clone(),
            preview,
            self.env.open_book.clone(),
            self.env.waker.clone(),
        ));
    }
}

impl Page for ProgressImportPage {
    fn id(&self) -> PageId {
        PageId::ProgressImport
    }

    fn sections(&self) -> Vec<Section> {
        let policy = Row::text(
            "policy",
            "One-way local import. Only newer comparable reading positions are imported. KOReader files stay unchanged.",
        );
        let rows = match &self.stage {
            Stage::Preparing => vec![policy, Row::text("preparing", "Preparing progress preview…")],
            Stage::Preview(preview)
                if preview.incomplete.is_empty() && preview.ready() == 0 && preview.need_attention() == 0 =>
            {
                return vec![Section::new(vec![Row::text(
                    "empty",
                    if preview.checked == 0 {
                        "No books to check in the selected folders."
                    } else {
                        "No newer positions to import."
                    },
                )])];
            }
            Stage::Preview(preview) => {
                let roots = preview.roots.iter().map(|root| root.display().to_string()).collect::<Vec<_>>().join("\n");
                let mut rows = vec![
                    Row::text(
                        "scope",
                        format!(
                            "Newer positions from local KOReader files.\n{} checked in {}\n{roots}",
                            counted(preview.checked, "book"),
                            counted(preview.roots.len(), "watched folder")
                        ),
                    ),
                    Row::custom("ready", "Ready to import"),
                    Row::custom("unchanged", "Unchanged"),
                ];
                for reason in preview.attention.keys() {
                    rows.push(Row::custom(reason.id(), reason.label()));
                }
                if !preview.incomplete.is_empty() {
                    rows.push(Row::text(
                        "incomplete",
                        format!("Incomplete Library scope. {}", preview.incomplete.join(" ")),
                    ));
                    rows.push(Row::button("choose_folders", "Choose Library folders", ButtonKind::Secondary));
                }
                if preview.ready() > 0 {
                    rows.push(
                        Row::button(
                            "import",
                            &format!("Import {}", counted(preview.ready(), "book")),
                            ButtonKind::Primary,
                        )
                        .compact()
                        .enabled(preview.importable())
                        .note("Skipped progress is kept. No highlights or reading time are imported."),
                    );
                }
                if !preview.incomplete.is_empty() || preview.ready() == 0 {
                    rows.push(Row::button("retry", "Retry preview", ButtonKind::Secondary));
                }
                rows
            }
            Stage::Importing => vec![
                policy,
                Row::text(
                    "importing",
                    if self.cancelling {
                        "Cancelling after the current book…"
                    } else {
                        "Importing reading progress…"
                    },
                ),
                Row::button("cancel", "Cancel remaining books", ButtonKind::Secondary)
                    .enabled(!self.cancelling)
                    .note("Completed writes are kept. Cancellation stops between books."),
            ],
            Stage::Done(result) => {
                let mut rows = vec![Row::text(
                    "result",
                    format!(
                        "{} imported · {} unchanged · {} skipped · {} failed",
                        counted(result.imported, "book"),
                        counted(result.unchanged, "book"),
                        counted(result.skipped, "book"),
                        counted(result.failed, "book"),
                    ),
                )];
                for reason in result.attention.keys() {
                    rows.push(Row::custom(reason.id(), reason.label()));
                }
                if result.cancelled {
                    rows.push(Row::text("cancelled", "Cancelled. Completed imports were kept."));
                }
                if result.scope_changed {
                    rows.push(Row::text("scope_changed", "Library scope changed. A new preview is required."));
                }
                for (id, error) in ["failure1", "failure2", "failure3"].into_iter().zip(&result.errors) {
                    rows.push(Row::text(id, error));
                }
                rows.push(
                    Row::button("retry", "Check remaining books again", ButtonKind::Secondary)
                        .note("Retry prepares current source and saved-state revisions before any new consent."),
                );
                rows
            }
            Stage::Failed(error) => vec![
                Row::text("failed", format!("Could not prepare progress. {error}")),
                Row::button("retry", "Retry preview", ButtonKind::Secondary),
            ],
        };
        vec![Section::labelled("Review import", rows)]
    }

    fn custom_height(&self, id: RowId, w: i32, t: &Theme, text: &mut TextRenderer) -> i32 {
        let sections = self.sections();
        let label = sections.iter().flat_map(|s| &s.rows).find(|r| r.id == id).map_or("", |r| r.label.as_str());
        (text.measure(label, t.body, Some((w - t.px(40.)) as f32)).1.ceil() as i32 + t.px(16.)).max(t.px(44.))
    }

    fn draw_custom(&mut self, id: RowId, rect: Rect, cx: &mut DrawCx) {
        let (label, count) = if let Stage::Done(result) = &self.stage {
            let Some((reason, count)) = result.attention.iter().find(|(reason, _)| reason.id() == id) else { return };
            (reason.label(), *count)
        } else {
            let Stage::Preview(preview) = &self.stage else { return };
            match id {
                "ready" => ("Ready to import", preview.ready()),
                "unchanged" => ("Unchanged", preview.unchanged),
                _ => {
                    let Some((reason, count)) = preview.attention.iter().find(|(reason, _)| reason.id() == id) else {
                        return;
                    };
                    (reason.label(), *count)
                }
            }
        };
        let t = cx.theme;
        cx.paragraph(
            label,
            t.body,
            Rect { y: rect.y + t.px(8.), w: rect.w - t.px(40.), h: rect.h - t.px(16.), ..rect },
            HAlign::Left,
        );
        cx.line(&count.to_string(), t.body.weight(Weight::SemiBold), rect, HAlign::Right);
        cx.hline(rect.bottom(), rect.x, rect.right(), t.hairline, DIVIDER);
    }

    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        // A stale visible row must not replace an active job or its result owner.
        if event != RowEvent::Tap || (self.job.is_some() && id != "cancel") {
            return Action::None;
        }
        match id {
            "import" => self.import(),
            "retry" => self.prepare(),
            "choose_folders" => return Action::Push(PageId::Library.open(cx.theme, cx.screen, &self.env)),
            "cancel" => {
                if let Some(job) = &self.job {
                    job.cancel();
                    self.cancelling = true;
                }
            }
            _ => {}
        }
        Action::None
    }

    fn on_background(&mut self, cx: &mut EventCx) {
        if self.job.is_none()
            && matches!(&self.stage, Stage::Preview(p) if p.scope_was_pending())
            && !self.worker.progress_import_revision().2
        {
            self.prepare();
            cx.redraw();
        }
        let Some(job) = &self.job else { return };
        // If the thread is finished, its terminal event is already queued.
        // Check this before draining so completion cannot race the empty drain.
        let finished = job.finished();
        let events: Vec<_> = job.events().collect();
        let received = !events.is_empty();
        for event in events {
            self.stage = match event {
                Event::Preview(Ok(preview)) => Stage::Preview(preview),
                Event::Preview(Err(error)) => Stage::Failed(error),
                Event::Imported(result) => Stage::Done(result),
            };
            cx.redraw();
        }
        // A terminal event is the acknowledgement. The wake can reach the UI
        // just before JoinHandle reports finished; no second wake is required.
        if finished || received {
            self.job = None;
            if matches!(self.stage, Stage::Preparing | Stage::Importing) {
                self.stage = Stage::Failed("The progress worker stopped before returning a result.".into());
            }
            cx.redraw();
        }
    }

    fn busy(&self) -> bool {
        self.job.is_some() || matches!(&self.stage, Stage::Preview(p) if p.scope_was_pending())
    }

    fn can_auto_turn(&self) -> bool {
        self.job.is_none()
    }

    fn can_leave(&self) -> bool {
        self.job.is_none()
    }

    fn check_quit(&self) -> anyhow::Result<()> {
        anyhow::ensure!(self.job.is_none(), "Wait for the progress preview or import to finish.");
        Ok(())
    }

    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        match &self.stage {
            Stage::Preparing => serde_json::json!({"stage":"preparing"}),
            Stage::Preview(p) => {
                serde_json::json!({"stage":"preview","checked":p.checked,"ready":p.ready(),"unchanged":p.unchanged,"attention":p.need_attention(),"reasons":p.attention.iter().map(|(reason,count)|serde_json::json!({"reason":reason.label(),"count":count})).collect::<Vec<_>>(),"incomplete":p.incomplete,"roots":p.roots})
            }
            Stage::Importing => serde_json::json!({"stage":"importing","cancelling":self.cancelling}),
            Stage::Done(r) => {
                serde_json::json!({"stage":"done","imported":r.imported,"unchanged":r.unchanged,"skipped":r.skipped,"failed":r.failed,"cancelled":r.cancelled,"scope_changed":r.scope_changed,"errors":r.errors})
            }
            Stage::Failed(error) => serde_json::json!({"stage":"failed","error":error}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Rect;
    use crate::screens::settings::{
        screen::SettingsPage,
        screen::tests::{env, settle, tap, with_cx},
    };
    use crate::ui::theme::Theme;
    #[test]
    fn book_and_scope_counts_use_actual_singular_and_plural_forms() {
        for (count, books, roots) in [
            (0, "0 books", "0 watched folders"),
            (1, "1 book", "1 watched folder"),
            (2, "2 books", "2 watched folders"),
        ] {
            assert_eq!(counted(count, "book"), books);
            assert_eq!(counted(count, "watched folder"), roots);
        }
    }

    #[test]
    fn startup_scan_is_reprepared_before_consent_without_losing_its_completion_wake() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Library");
        std::fs::create_dir(&root).unwrap();
        let store = crate::store::Store::at(dir.path().join("data"));
        store.update_settings(|s| s.library_folders = Some(vec![root])).unwrap();
        let t = Theme::for_dpi(167);
        let rect = Rect::new(0, 0, 600, 800);
        let mut page = SettingsPage::new(&t, rect, store.clone(), ProgressImportPage::new(env(&store)));
        settle(&mut page, &t, rect);
        let Stage::Preview(preview) = &page.page.stage else { panic!("preview must complete") };
        assert!(preview.incomplete.is_empty(), "{:?}", preview.incomplete);
        assert_eq!(preview.checked, 0);
        assert!(!preview.importable());
        assert_eq!(page.row_ids(), ["empty"]);
    }

    use crate::platform::Waker;
    use crate::screens::Screen;
    use std::sync::mpsc;
    use std::time::Duration;

    fn back(page: &mut dyn Screen, theme: &Theme, rect: Rect) -> Action {
        let t = super::super::shell::theme(theme, rect);
        tap(page, theme, rect, Rect::new(rect.x + t.px(6.), rect.y, t.px(44.), t.px(44.))).0
    }

    #[test]
    fn d7_exit_must_not_succeed_with_unfinished_progress_import() -> anyhow::Result<()> {
        use std::{cell::Cell, rc::Rc};
        struct Caller(Rc<Cell<usize>>);
        impl Screen for Caller {
            fn draw(&mut self, _: &mut DrawCx) {}
            fn on_gesture(&mut self, _: crate::ui::gesture::Gesture, _: &mut EventCx) -> Action {
                Action::None
            }
            fn on_quit(&mut self) -> anyhow::Result<()> {
                self.0.set(self.0.get() + 1);
                Ok(())
            }
        }
        let (wake, terminal) = mpsc::channel();
        let probe = Job::d7_probe(Waker::new(move || {
            let _ = wake.send(());
        }))?;
        probe.entered.recv_timeout(Duration::from_secs(10))?;
        let theme = Theme::for_dpi(167);
        let rect = Rect::new(0, 0, 600, 800);
        let page = ProgressImportPage {
            env: env(&probe.store),
            worker: probe.worker,
            stage: Stage::Importing,
            job: Some(probe.job),
            cancelling: false,
        };
        assert!(page.busy() && !page.can_leave());
        let mut screen = SettingsPage::new(&theme, rect, probe.store.clone(), page);
        assert!(screen.on_quit().is_err());
        assert!(matches!(back(&mut screen, &theme, rect), Action::None));
        let info = crate::platform::DeviceInfo {
            name: "D7 fixture".into(),
            width: 600,
            height: 800,
            dpi: 167,
            color: crate::gfx::ColorMode::Gray8,
        };
        let saves = Rc::new(Cell::new(0));
        let mut app = crate::app::App::new(&info, theme, Box::new(Caller(saves.clone())));
        app.push_screen(Box::new(screen));
        app.request_exit();
        assert!(app.wants_exit());
        assert!(!app.on_quit(), "D7: normal Exit must wait for the consented import");
        assert!(!app.wants_exit(), "refusal returns control to the event loop");
        assert_eq!(saves.get(), 0, "preflight must precede every caller's shutdown");
        assert!(probe.store.book_checked(&probe.id)?.position.0.is_empty());
        assert!(probe.done.try_recv().is_err());
        probe.resume.send(())?;
        let result = probe.done.recv_timeout(Duration::from_secs(10))?;
        terminal.recv_timeout(Duration::from_secs(10))?;
        assert_eq!((result.imported, result.failed), (2, 0));
        assert_eq!(probe.store.book_checked(&probe.id)?.position.0, "pdf:1");
        assert!(!app.on_quit(), "completion must be observed, not just queued");
        assert_eq!(saves.get(), 0);
        app.on_background();
        assert_eq!(app.capture_state()["overlay"]["stage"], "done");
        app.request_exit();
        assert!(app.on_quit());
        assert_eq!(saves.get(), 1);
        drop(app);
        drop(probe.dir);
        Ok(())
    }

    #[test]
    fn cancel_and_back_keep_the_job_until_its_terminal_counts_are_observed() -> anyhow::Result<()> {
        let (wake, terminal) = mpsc::channel();
        let probe = Job::d7_probe(Waker::new(move || {
            let _ = wake.send(());
        }))?;
        probe.entered.recv_timeout(Duration::from_secs(10))?;
        let theme = Theme::for_dpi(167);
        let rect = Rect::new(0, 0, 600, 800);
        let page = ProgressImportPage {
            env: env(&probe.store),
            worker: probe.worker,
            stage: Stage::Importing,
            job: Some(probe.job),
            cancelling: false,
        };
        let mut screen = SettingsPage::new(&theme, rect, probe.store.clone(), page);
        with_cx(&theme, rect, &mut false, |cx| {
            screen.page.on_row("cancel", RowEvent::Tap, cx);
            // A retained row from an older frame cannot replace the job.
            screen.page.on_row("retry", RowEvent::Tap, cx);
            assert!(matches!(screen.page.on_row("choose_folders", RowEvent::Tap, cx), Action::None));
        });
        assert!(screen.page.cancelling && matches!(screen.page.stage, Stage::Importing));
        assert!(matches!(back(&mut screen, &theme, rect), Action::None));
        assert!(screen.check_quit().is_err());
        probe.resume.send(())?;
        let result = probe.done.recv_timeout(Duration::from_secs(10))?;
        terminal.recv_timeout(Duration::from_secs(10))?;
        assert_eq!((result.imported, result.skipped, result.failed, result.cancelled), (1, 1, 0, true));
        assert!(screen.check_quit().is_err(), "terminal acknowledgement still belongs to this page");
        with_cx(&theme, rect, &mut false, |cx| screen.on_background(cx));
        let Stage::Done(saved) = &screen.page.stage else { panic!("terminal import result missing") };
        assert_eq!((saved.imported, saved.skipped, saved.failed, saved.cancelled), (1, 1, 0, true));
        assert!(screen.page.job.is_none());
        assert!(matches!(back(&mut screen, &theme, rect), Action::Pop));
        assert!(screen.on_quit().is_ok());
        with_cx(&theme, rect, &mut false, |cx| {
            screen.page.on_row("retry", RowEvent::Tap, cx);
        });
        assert!(matches!(screen.page.stage, Stage::Preparing) && screen.page.job.is_some());
        settle(&mut screen, &theme, rect);
        assert!(screen.page.job.is_none());
        drop(screen);
        drop(probe.dir);
        Ok(())
    }

    #[test]
    fn preparing_blocks_exit_and_consumes_terminal_result_before_thread_finish() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = crate::store::Store::at(dir.path().join("data"));
        let theme = Theme::for_dpi(167);
        let rect = Rect::new(0, 0, 600, 800);
        let (sent, terminal) = mpsc::channel();
        let (finish, finishing) = mpsc::channel();
        let finishing = std::sync::Mutex::new(finishing);
        // Job sends its terminal result before waking; keep that final wake
        // in flight to prove acknowledgement does not join the UI thread.
        let (job, resume) = Job::paused_preview(Waker::new(move || {
            sent.send(()).unwrap();
            finishing.lock().unwrap().recv_timeout(Duration::from_secs(10)).unwrap();
        }));
        let worker = store.library_worker(Waker::new(|| {}));
        let page =
            ProgressImportPage { env: env(&store), worker, stage: Stage::Preparing, job: Some(job), cancelling: false };
        let mut screen = SettingsPage::new(&theme, rect, store.clone(), page);
        assert!(screen.on_quit().is_err());
        assert!(matches!(back(&mut screen, &theme, rect), Action::None));
        let info = crate::platform::DeviceInfo {
            name: "D7 preview".into(),
            width: 600,
            height: 800,
            dpi: 167,
            color: crate::gfx::ColorMode::Gray8,
        };
        let mut app = crate::app::App::new(&info, theme.clone(), Box::new(screen));
        app.request_exit();
        assert!(!app.on_quit() && !app.wants_exit());
        resume.send(())?;
        terminal.recv_timeout(Duration::from_secs(10))?;
        assert!(!app.on_quit(), "unobserved terminal preview still belongs to the page");
        // The terminal wake is still blocked, so its thread cannot be finished.
        app.on_background();
        assert_eq!(app.capture_state()["overlay"]["stage"], "failed");
        assert_eq!(app.capture_state()["overlay"]["error"], "isolated preview read failure");
        assert!(app.on_quit());
        finish.send(())?;
        drop(app);
        // Thread failure/start failure without a terminal event remains an
        // explicit error, rather than leaving the navigation barrier stuck.
        let page = ProgressImportPage {
            env: env(&store),
            worker: store.library_worker(Waker::new(|| {})),
            stage: Stage::Preparing,
            job: Some(Job::stopped_without_result()),
            cancelling: false,
        };
        let mut screen = SettingsPage::new(&theme, rect, store, page);
        with_cx(&theme, rect, &mut false, |cx| screen.on_background(cx));
        assert!(matches!(&screen.page.stage, Stage::Failed(e) if e.contains("before returning a result")));
        assert!(screen.on_quit().is_ok());
        Ok(())
    }
}
