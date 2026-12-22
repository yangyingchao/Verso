//! Tests for the Dictionaries screen: editing sets, paging, views that
//! disappear, and the word-forms and Hunspell rows.

use super::*;
use crate::geom::Point;
use crate::ui::gesture::Direction;
use std::{
    fs,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
fn with_cx<R>(t: &Theme, screen: Rect, f: impl FnOnce(&mut EventCx) -> R) -> R {
    f(&mut EventCx {
        theme: t,
        screen,
        now: Instant::now(),
        toast: &mut None,
        forced: &mut vec![],
        needs_redraw: &mut false,
        swipe: &mut None,
        battery: None,
        dark: false,
    })
}
fn wait(s: &mut Dictionaries, t: &Theme) {
    let until = Instant::now() + Duration::from_secs(5);
    while s.pending {
        with_cx(t, s.screen, |cx| s.on_background(cx));
        assert!(Instant::now() < until, "management reply timed out");
        std::thread::yield_now();
    }
    lay(s, t);
}
fn lay(s: &mut Dictionaries, t: &Theme) {
    s.measure(&shell::theme(t, s.screen), &mut TextRenderer::new());
}
fn tap(s: &mut Dictionaries, p: Point, t: &Theme) -> Action {
    with_cx(t, s.screen, |cx| {
        s.on_gesture(Gesture::Down(p), cx);
        s.on_gesture(Gesture::Tap(p), cx)
    })
}
/// Taps the actual independently measured production row target.
fn row(s: &mut Dictionaries, index: usize, t: &Theme) {
    wait(s, t);
    if index >= s.list.rows.len() {
        return;
    }
    s.list.page = s.list.page_of_index(index);
    s.pager.page = s.list.page;
    lay(s, t);
    let p = if matches!(s.view, View::Set(_)) {
        s.entries.iter().find(|e| e.index == index).unwrap().details.rect().center()
    } else {
        s.list.visible().find(|(i, _)| *i == index).unwrap().1.center()
    };
    tap(s, p, t);
    wait(s, t);
}
#[derive(Clone, Copy)]
enum Part {
    Lead,
    Up,
    Down,
}
fn part(s: &mut Dictionaries, slot: usize, part: Part, t: &Theme) {
    lay(s, t);
    let e = &s.entries[slot];
    let p = match part {
        Part::Lead => e.toggle.hit_rect(),
        Part::Up => e.up.rect(),
        Part::Down => e.down.rect(),
    }
    .center();
    tap(s, p, t);
    wait(s, t);
}
fn order(s: &Dictionaries) -> Vec<(&str, Option<usize>)> {
    s.dictionaries
        .iter()
        .zip(&s.list.rows)
        .map(|(d, r)| {
            let rank = match r.lead {
                crate::ui::widgets::list::Lead::Rank(rank) => rank,
                _ => panic!("set rows have a rank"),
            };
            (d.id(), rank)
        })
        .collect()
}
fn submit(s: &mut Dictionaries, value: &str, t: &Theme) {
    with_cx(t, s.screen, |cx| {
        s.on_text_input(&TextInput::Clear, cx);
        s.on_text_input(&TextInput::Insert(value.into()), cx);
        s.on_text_input(&TextInput::Submit, cx);
    });
    wait(s, t);
}
fn install(store: &Store, names: &[&str]) {
    fs::create_dir_all(store.dictionary_dir()).unwrap();
    for name in names {
        fs::write(store.dictionary_dir().join(format!("{name}.ifo")), format!("StarDict's dict ifo file\nversion=2.4.2\nbookname={name}\nwordcount=1\nidxfilesize=14\nsametypesequence=m\n")).unwrap();
        fs::write(store.dictionary_dir().join(format!("{name}.idx")), b"Hello\0\0\0\0\0\0\0\0\x07").unwrap();
        fs::write(store.dictionary_dir().join(format!("{name}.dict")), b"meaning").unwrap();
    }
}
fn temp_store(name: &str) -> (std::path::PathBuf, Store) {
    let root = std::env::temp_dir().join(format!(
        "verso-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let store = Store::at(root.clone());
    store.save_dictionary_folders(&[]).unwrap();
    (root, store)
}
#[test]
fn management_edits_sets_languages_order_flags_and_resources_through_acknowledged_owner() {
    let (root, store) = temp_store("management");
    install(&store, &["a", "b", "c"]);
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut s = Dictionaries::new(&t, screen, store.clone(), Waker::new(|| {}), None);
    wait(&mut s, &t);
    let labels: Vec<_> = s.list.rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Dictionary sets",
            "Default",
            "New set",
            "Resources",
            "Installed dictionaries",
            "Folders",
            "Get dictionaries",
            "Rescan dictionaries"
        ]
    );
    assert_eq!(s.list.rows[1].sub.as_deref(), Some("3 enabled · Fallback set"));
    assert_eq!(
        s.list.visible().find(|(i, _)| *i == 1).unwrap().1.h,
        shell::theme(&t, screen).px(48.),
        "ordinary two-line summaries use the preferred row height"
    );
    // Sets are primary; Word forms and placement are direct category destinations.
    row(&mut s, 2, &t);
    submit(&mut s, "English and Russian", &t);
    assert_eq!(s.sets.len(), 2);
    let id = s.sets[1].id.clone();
    assert!(s.sets[1].dictionaries.iter().all(|d| d.disabled));
    assert_eq!(
        s.sets[1].dictionaries.iter().map(|d| &d.id).collect::<Vec<_>>(),
        s.sets[0].dictionaries.iter().map(|d| &d.id).collect::<Vec<_>>()
    );
    row(&mut s, 2, &t);
    let rename = s.toolbar[0].rect().center();
    tap(&mut s, rename, &t);
    submit(&mut s, "Reading", &t);
    assert_eq!(s.current_set().unwrap().name, "Reading");
    let languages = s.toolbar[1].rect().center();
    tap(&mut s, languages, &t);
    row(&mut s, 0, &t);
    row(&mut s, 1, &t);
    assert_eq!(s.current_set().unwrap().languages, ["en", "ru"]);
    s.back(&t);
    wait(&mut s, &t);
    assert!(s.list.rows.iter().all(|row| !row.dim), "set enablement does not mute active dictionary Details");
    let actions = [&s.toolbar[0], &s.toolbar[2]];
    assert!(actions[0].hit_rect().right() + shell::theme(&t, screen).px(8.) <= actions[1].hit_rect().x);
    assert!(actions.iter().all(|b| b.hit_rect().h == shell::theme(&t, screen).px(44.)));
    assert_eq!(actions[0].hit_rect().x, s.list_rect.x);
    assert!(actions[1].hit_rect().right() < s.list_rect.right());
    wait(&mut s, &t);
    assert_eq!(order(&s), [("a.ifo", None), ("b.ifo", None), ("c.ifo", None)]);
    // Each switch is independent from Details and from the two arrows.
    let before = s.sets.clone();
    let toggle = s.entries[0].toggle.hit_rect().center();
    with_cx(&t, screen, |cx| s.on_gesture(Gesture::Down(toggle), cx));
    lay(&mut s, &t); // Presentation between Down and Tap must retain the control's press owner.
    with_cx(&t, screen, |cx| s.on_gesture(Gesture::Tap(toggle), cx));
    assert_eq!(s.sets, before, "unacknowledged edits never become committed UI state");
    assert!(s.pending);
    wait(&mut s, &t);
    part(&mut s, 2, Part::Lead, &t);
    part(&mut s, 2, Part::Lead, &t);
    assert_eq!(order(&s), [("a.ifo", Some(1)), ("c.ifo", Some(2)), ("b.ifo", Some(3))]);
    part(&mut s, 0, Part::Up, &t);
    part(&mut s, 2, Part::Down, &t);
    assert_eq!(order(&s), [("a.ifo", Some(1)), ("c.ifo", Some(2)), ("b.ifo", Some(3))]);
    part(&mut s, 0, Part::Down, &t);
    part(&mut s, 2, Part::Up, &t);
    part(&mut s, 0, Part::Lead, &t);
    assert_eq!(order(&s), [("b.ifo", Some(1)), ("a.ifo", Some(2)), ("c.ifo", None)]);
    assert!(s.sets[0].dictionaries.iter().all(|d| !d.disabled), "Default flags independent of custom set");
    row(&mut s, 0, &t);
    assert!(matches!(&s.view,View::Dictionary(_,d)if d=="b.ifo"));
    row(&mut s, 0, &t);
    assert!(s.details.is_some());
    s.details = None;
    assert_eq!(s.list.rows.len(), 2, "details/retry never become another enablement editor");
    assert!(!s.list.rows[1].enabled);
    s.back(&t);
    wait(&mut s, &t);
    let delete = s.toolbar[2].rect().center();
    tap(&mut s, delete, &t);
    let cancel = s.confirm.as_ref().unwrap().cancel.rect().center();
    tap(&mut s, cancel, &t);
    assert_eq!(s.sets.len(), 2);
    tap(&mut s, delete, &t);
    let accept = s.confirm.as_ref().unwrap().delete.rect().center();
    tap(&mut s, accept, &t);
    wait(&mut s, &t);
    assert_eq!(s.sets.len(), 1);
    for name in ["a", "b", "c"] {
        assert!(store.dictionary_dir().join(format!("{name}.ifo")).exists());
    }
    row(&mut s, 1, &t);
    assert_eq!(s.toolbar.len(), 1, "Default supports Rename only");
    s.back(&t);
    wait(&mut s, &t);
    row(&mut s, 4, &t);
    assert!(matches!(s.view, View::Installed));
    assert!(s.list.rows.iter().all(|r| !matches!(r.accessory, crate::ui::widgets::list::Accessory::Toggle(_))));
    let folders = s.folders.rect().center();
    assert!(matches!(tap(&mut s, folders, &t), Action::Push(_)));
    store.save_dictionary_folders(&[root.join("missing")]).unwrap();
    with_cx(&t, screen, |cx| s.on_background(cx));
    wait(&mut s, &t);
    assert!(!s.warnings.is_empty());
    s.worker.flush().unwrap();
    let saved: Preferences = serde_json::from_slice(&fs::read(store.dictionary_preferences()).unwrap()).unwrap();
    assert_eq!(saved.sets.len(), 1);
    assert!(!saved.sets.iter().any(|s| s.id == id));
    drop(s);
    let _ = fs::remove_dir_all(root);
}
#[test]
fn moving_across_a_page_edge_follows_the_dictionary() {
    let (root, store) = temp_store("management-pages");
    install(&store, &["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]);
    let t = Theme::for_dpi(300);
    let mut s = Dictionaries::new(&t, Rect::new(0, 0, 1072, 1448), store, Waker::new(|| {}), Some(DEFAULT));
    wait(&mut s, &t);
    let per_page = s.list.visible().count();
    assert!(s.list.page_count() > 1, "the test needs a second page");
    let last = s.dictionaries[per_page - 1].id().to_owned();
    part(&mut s, per_page - 1, Part::Down, &t);
    assert_eq!(s.dictionaries[per_page].id(), last);
    assert_eq!((s.list.page, s.pager.page), (1, 1));
    part(&mut s, 0, Part::Up, &t);
    assert_eq!(s.dictionaries[per_page - 1].id(), last);
    assert_eq!((s.list.page, s.pager.page), (0, 0));
    // Turning one on or off stays on the page.
    part(&mut s, 0, Part::Lead, &t);
    assert_eq!(s.list.page, 0);
    drop(s);
    let _ = fs::remove_dir_all(root);
}
#[test]
fn compact_orientations_page_many_sets_and_keep_editor_controls_above_keyboard() {
    let t = Theme::for_dpi(300);
    for screen in [Rect::new(0, 0, 1072, 1448), Rect::new(0, 0, 1448, 1072)] {
        let root = std::env::temp_dir().join(format!(
            "verso-management-layout-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let store = Store::at(root.clone());
        store.save_dictionary_folders(&[]).unwrap();
        let mut s = Dictionaries::new(&t, screen, store, Waker::new(|| {}), None);
        wait(&mut s, &t);
        let adapted = shell::theme(&t, screen);
        let width = s.list_rect.w - adapted.px(24.);
        let mut measuring = TextRenderer::new();
        // A real bundled-font boundary: Regular fits one fewer line than Medium.
        let threshold = (1..180)
            .map(|n| "i".repeat(n))
            .find(|name| {
                measuring.measure(name, adapted.body, Some(width as f32)).1
                    < measuring.measure(name, adapted.body.weight(crate::gfx::Weight::Medium), Some(width as f32)).1
            })
            .expect("Inter has a measurable Regular/Medium wrapping boundary");
        for i in 0..20 {
            s.sets.push(Set {
                id: i.to_string(),
                name: if i == 0 { threshold.clone() } else { "A very long multilingual dictionary set name".repeat(3) },
                languages: vec!["en".into(), "ru".into()],
                dictionaries: vec![],
            });
        }
        s.layout(&t);
        lay(&mut s, &t);
        assert!(s.pager.pages > 1);
        for serif in [false, true] {
            let mut text = TextRenderer::new();
            if serif {
                assert!(text.set_ui_font(Some((
                    "Literata",
                    &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Literata-Regular.ttf")
                ))));
            }
            s.measure(&adapted, &mut text);
            for page in 0..s.pager.pages {
                s.list.page = page;
                s.measure(&adapted, &mut text);
                assert!(!s.fit_error);
                for (i, rect) in s.list.visible() {
                    if matches!(s.sets_rows().get(i), Some(SetsRow::Heading(_))) {
                        continue;
                    }
                    let row = &s.list.rows[i];
                    let style = match s.sets_rows().get(i) {
                        Some(SetsRow::New) => adapted.body.weight(crate::gfx::Weight::SemiBold),
                        Some(SetsRow::Rescan) => adapted.body,
                        _ => adapted.body.weight(crate::gfx::Weight::Medium),
                    };
                    let needed = text.measure(&row.label, style, Some(width as f32)).1.ceil() as i32
                        + row
                            .sub
                            .as_ref()
                            .map_or(0, |sub| text.measure(sub, adapted.small, Some(width as f32)).1.ceil() as i32)
                        + adapted.px(8.);
                    assert!(needed <= rect.h, "complete root label/summary fits its actual canonical weight");
                }
            }
        }
        s.list.page = 0;
        lay(&mut s, &t);
        with_cx(&t, screen, |cx| {
            s.on_gesture(Gesture::Down(s.list_rect.center()), cx);
            s.on_gesture(
                Gesture::Swipe { dir: Direction::Left, from: s.list_rect.center(), to: s.list_rect.center() },
                cx,
            )
        });
        assert_eq!(s.list.page, 1);
        s.start_editor(Field::New, "Unsubmitted".into(), &t);
        let e = s.editor.as_ref().unwrap();
        assert!(e.save.rect().bottom() < e.keyboard.rect().y);
        assert!(e.hint.bottom() < e.keyboard.rect().y);
        s.back(&t);
        assert_eq!(s.sets.len(), 21, "cancel never edits preferences");
        drop(s);
        let _ = fs::remove_dir_all(root);
    }
}

#[test]
fn opens_at_a_set_and_leaves_views_that_disappear() {
    let (root, store) = temp_store("management-views");
    install(&store, &["a", "b"]);
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    // A lookup opens its own set; Back then lists every set.
    let mut s = Dictionaries::new(&t, screen, store.clone(), Waker::new(|| {}), Some(DEFAULT));
    wait(&mut s, &t);
    assert!(matches!(&s.view, View::Set(id) if id == DEFAULT));
    assert_eq!(s.list.rows.len(), 2);
    assert!(matches!(s.back(&t), Action::None));
    assert!(matches!(s.view, View::Sets));
    // A set deleted meanwhile falls back to the set list.
    let mut s = Dictionaries::new(&t, screen, store.clone(), Waker::new(|| {}), Some("gone"));
    wait(&mut s, &t);
    assert!(matches!(s.view, View::Sets));
    // An inconsistent order refuses to move instead of panicking.
    s.open(View::Set(DEFAULT.into()), &t);
    wait(&mut s, &t);
    row(&mut s, 0, &t);
    assert!(s.dictionary().is_some());
    s.sets[0].dictionaries.clear();
    with_cx(&t, screen, |cx| s.shift(0, true, cx));
    assert!(!s.pending, "no edit is sent");
    // A dictionary removed by a rescan returns to its set.
    fs::remove_file(store.dictionary_dir().join("a.ifo")).unwrap();
    s.catalog(true);
    wait(&mut s, &t);
    assert!(matches!(&s.view, View::Dictionary(id, _) if id == DEFAULT));
    assert!(matches!(s.dictionary(), Some(Item::Missing { id, .. }) if id == "a.ifo"));
    assert_eq!(s.list.rows[1].label, "Forget dictionary");
    row(&mut s, 1, &t);
    assert!(s.confirm.is_some());
    let accept = s.confirm.as_ref().unwrap().delete.rect().center();
    tap(&mut s, accept, &t);
    wait(&mut s, &t);
    assert!(matches!(&s.view, View::Set(id) if id == DEFAULT));
    assert_eq!(s.list.rows.len(), 1);
    drop(s);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn offered_russian_forms_replace_the_missing_pack_row_and_open_the_install_sheet() {
    let (root, store) = temp_store("management-ru-offer");
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut s = Dictionaries::word_forms(&t, screen, store, Waker::new(|| {}));
    wait(&mut s, &t);
    assert!(matches!(s.view, View::WordForms));
    let russian = |s: &Dictionaries| s.list.rows[1].sub.clone().unwrap();
    assert_eq!(russian(&s), "Not installed", "not offered here: no launcher");
    row(&mut s, 1, &t);
    assert!(s.details.is_some() && s.install.is_none(), "details say where to find it");
    s.details = None;
    let set = |languages: &[&str]| Set {
        id: "x".into(),
        name: "X".into(),
        languages: languages.iter().map(|l| l.to_string()).collect(),
        dictionaries: vec![],
    };
    // A set covers Russian, and its pack isn't installed.
    assert!(wants_russian_forms(&[set(&["en", "ru"])], &s.word_forms));
    assert!(!wants_russian_forms(&[set(&["en"]), s.sets[0].clone()], &s.word_forms), "no set covers Russian");
    let pack = |source| [WordFormsStatus { language: "ru".into(), source, files: vec![], unused: vec![] }];
    let installed = pack(WordFormsSource::Pack(String::new()));
    assert!(!wants_russian_forms(&[set(&["ru"])], &installed), "the pack is installed");
    let broken = pack(WordFormsSource::Error(String::new()));
    assert!(!wants_russian_forms(&[set(&["ru"])], &broken), "a corrupt pack needs no download");
    let module = Module {
        id: RUSSIAN_FORMS.into(),
        name: "Russian word forms".into(),
        description: String::new(),
        download: 2_800_000,
        unpacked: 9_000_000,
        min_app: None,
        hash: String::new(),
        install: "verso/wordforms".into(),
    };
    s.offer = Some(module);
    s.layout(&t);
    lay(&mut s, &t);
    assert_eq!(russian(&s), "Not installed · A 2.8 MB download");
    assert_eq!(s.list.rows[1].label, "Russian word forms");
    row(&mut s, 1, &t);
    assert!(s.install.is_some() && s.details.is_none(), "the row opens the install sheet, not details");
    assert!(matches!(tap(&mut s, Point::new(2, 2), &t), Action::None));
    assert!(s.install.is_none(), "a tap outside closes the sheet and stays here");
    drop(s);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn hunspell_languages_get_rows_with_their_files_and_errors() {
    let (root, store) = temp_store("management-hunspell");
    let dir = store.hunspell_dir();
    crate::dictionary::install_hunspell_fixture(&dir.join("de"), "de_DE");
    crate::dictionary::install_hunspell_fixture(&dir, "de_DE");
    fs::rename(dir.join("de_DE.aff"), dir.join("de_DE_frami.aff")).unwrap();
    fs::rename(dir.join("de_DE.dic"), dir.join("de_DE_frami.dic")).unwrap();
    crate::dictionary::write_hunspell(&dir, "fr_FR", "SET KOI8-R\n", "1\nmot\n");
    crate::dictionary::write_hunspell(&dir, "it_IT", "SET UTF-8\n", "no count\n");
    crate::dictionary::write_hunspell(&dir, "en_US", "SET UTF-8\n", "1\nword\n");
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut s = Dictionaries::word_forms(&t, screen, store.clone(), Waker::new(|| {}));
    wait(&mut s, &t);
    assert!(matches!(s.view, View::WordForms));
    let rows: Vec<_> = s.list.rows.iter().map(|r| (r.label.as_str(), r.sub.as_deref().unwrap_or(""))).collect();
    assert_eq!(
        rows,
        [
            ("English word forms", "Built-in"),
            ("French word forms", "Unsupported encoding KOI8-R · use a UTF-8 copy"),
            ("German word forms", "Hunspell de_DE"),
            ("Italian word forms", "Couldn’t be read · Tap for details"),
            ("Russian word forms", "Not installed"),
        ]
    );
    let details: Vec<_> = s.word_forms.iter().map(word_forms_details).collect();
    assert!(details[0].contains("Not used (English uses its own word forms): en_US.aff"), "{}", details[0]);
    assert!(details[1].contains("KOI8-R encoding") && details[1].contains("fr_FR.aff, fr_FR.dic"), "{}", details[1]);
    assert!(details[2].contains("Hunspell dictionary de_DE (UTF-8)"), "{}", details[2]);
    assert!(details[2].contains("Files in the hunspell folder: de/de_DE.aff, de/de_DE.dic"), "{}", details[2]);
    assert!(details[2].contains("only the first by name is used): de_DE_frami.aff"), "{}", details[2]);
    assert!(details[3].contains("doesn't start with a word count"), "{}", details[3]);
    row(&mut s, 2, &t);
    assert!(s.details.is_some(), "a Hunspell row opens its details");
    drop(s);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn language_transfers_review_together_cancel_atomically_and_revalidate_at_the_worker() {
    let (root, store) = temp_store("language-transfer");
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut s = Dictionaries::new(&t, screen, store.clone(), Waker::new(|| {}), None);
    wait(&mut s, &t);
    for id in ["one", "two", "three"] {
        s.edit(Edit::Create { id: id.into(), name: id.into() });
        wait(&mut s, &t);
    }
    s.edit(Edit::Languages { set: "one".into(), languages: vec!["en".into(), "ru".into()] });
    wait(&mut s, &t);
    s.open(View::Set("two".into()), &t);
    wait(&mut s, &t);
    let before = fs::read(store.dictionary_preferences()).unwrap();
    with_cx(&t, screen, |cx| s.assign_languages("two".into(), vec!["en".into(), "ru".into()], cx));
    assert!(s.confirm.is_some() && !s.pending);
    with_cx(&t, screen, |cx| s.on_text_input(&TextInput::Dismiss, cx));
    assert!(s.confirm.is_none());
    assert_eq!(fs::read(store.dictionary_preferences()).unwrap(), before, "Escape retains all owners");
    s.start_editor(Field::Languages("two".into()), String::new(), &t);
    submit(&mut s, "en, ru", &t);
    assert!(s.confirm.is_some() && s.editor.is_some());
    // Another client changes ownership after the review. The serialized owner must reject it.
    let other = Worker::new(store.clone(), Waker::new(|| {}));
    other.edit(Edit::Languages { set: "three".into(), languages: vec!["en".into()] });
    other.flush().unwrap();
    let accept = s.confirm.as_ref().unwrap().delete.rect().center();
    tap(&mut s, accept, &t);
    wait(&mut s, &t);
    assert!(s.editor.is_some(), "stale review retains manual draft");
    assert!(s.sets.iter().find(|s| s.id == "two").unwrap().languages.is_empty());
    assert_eq!(s.sets.iter().find(|s| s.id == "three").unwrap().languages, ["en"]);
    assert!(s.details.is_some(), "combined failure remains reviewable above the draft");
    with_cx(&t, screen, |cx| s.on_text_input(&TextInput::Dismiss, cx));
    with_cx(&t, screen, |cx| s.save_editor(cx));
    assert!(s.confirm.is_some());
    let accept = s.confirm.as_ref().unwrap().delete.rect().center();
    tap(&mut s, accept, &t);
    wait(&mut s, &t);
    assert!(s.editor.is_none());
    assert_eq!(s.sets.iter().find(|s| s.id == "two").unwrap().languages, ["en", "ru"]);
    assert!(s.sets.iter().filter(|s| s.id != "two").all(|s| s.languages.is_empty()));
    drop(other);
    drop(s);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn failed_name_save_retains_committed_sets_and_draft_until_acknowledged_retry() {
    let (root, store) = temp_store("dictionary-edit-failure");
    install(&store, &["a"]);
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut s = Dictionaries::new(&t, screen, store.clone(), Waker::new(|| {}), None);
    wait(&mut s, &t);
    let committed = s.sets.clone();
    let before = fs::read(store.dictionary_preferences()).unwrap();
    let blocked = store.dictionary_preferences().with_extension("json.tmp");
    fs::create_dir(&blocked).unwrap();
    s.start_editor(Field::New, String::new(), &t);
    submit(&mut s, "Draft set", &t);
    assert_eq!(s.sets, committed);
    assert_eq!(fs::read(store.dictionary_preferences()).unwrap(), before);
    assert_eq!(s.editor.as_ref().unwrap().input.value(), "Draft set");
    assert!(s.on_quit().is_err());
    fs::remove_dir(blocked).unwrap();
    with_cx(&t, screen, |cx| s.save_editor(cx));
    wait(&mut s, &t);
    assert!(s.editor.is_none());
    assert_eq!(s.sets.len(), 2);
    assert_eq!(s.sets[1].name, "Draft set");
    drop(s);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn word_forms_rescan_reopens_actual_sources_and_contextual_entry_returns_to_caller() {
    let (root, store) = temp_store("wordforms-rescan");
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut s = Dictionaries::word_forms(&t, screen, store.clone(), Waker::new(|| {}));
    wait(&mut s, &t);
    assert_eq!(s.list.rows[0].sub.as_deref(), Some("Built-in"));
    assert_eq!(s.list.rows[1].sub.as_deref(), Some("Not installed"));
    crate::dictionary::write_pack(&store.wordforms_dir().join("ru.vwf"), "ru", &[("кошки", &["кошка"])]);
    let rescan = s.rescan.rect().center();
    tap(&mut s, rescan, &t);
    wait(&mut s, &t);
    assert_eq!(s.list.rows[1].sub.as_deref(), Some("Test pack, 2026-11-17"));
    assert!(matches!(s.back(&t), Action::Pop));
    drop(s);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn dictionary_long_names_paginate_whole_rows_in_both_orientations_and_resume_context() {
    let (root, store) = temp_store("dictionary-long-names");
    install(&store, &["a", "b", "c", "d", "e"]);
    let t = Theme::for_dpi(167);
    for screen in [Rect::new(0, 0, 360, 480), Rect::new(0, 0, 480, 360)] {
        let mut s = Dictionaries::new(&t, screen, store.clone(), Waker::new(|| {}), Some(DEFAULT));
        wait(&mut s, &t);
        let names = [
            "The Comprehensive Dictionary of Contemporary English",
            "Historical English Thesaurus and Dictionary of Synonyms",
            "English–Vietnamese Dictionary of Literature and Cultural Studies",
        ];
        for (index, item) in s.dictionaries.iter_mut().enumerate() {
            if let Item::Found(d) = item {
                d.name = names[index % 3].into();
            }
        }
        s.layout(&t);
        lay(&mut s, &t);
        assert!(!s.fit_error);
        assert!(s.list.page_count() > 1);
        let adapted = shell::theme(&t, screen);
        let min = adapted.px(if screen.w > screen.h { 56. } else { 88. });
        for page in 0..s.list.page_count() {
            s.list.page = page;
            s.pager.page = page;
            lay(&mut s, &t);
            for e in &s.entries {
                assert!(e.rect.h >= min);
                assert!(e.rect.y >= s.list_rect.y && e.rect.bottom() <= s.list_rect.bottom());
                assert!(e.details.rect().right() <= e.toggle.hit_rect().x);
                assert!(e.toggle.hit_rect().right() <= e.up.rect().x);
                assert!(e.up.rect().right() <= e.down.rect().x);
                assert_eq!((e.toggle.hit_rect().w, e.toggle.hit_rect().h), (adapted.px(44.), adapted.px(44.)));
                assert_eq!(
                    s.list.rows[e.index].label,
                    match &s.dictionaries[e.index] {
                        Item::Found(d) => d.name.as_str(),
                        _ => unreachable!(),
                    }
                );
            }
        }
        let first = s.list.first_index();
        let resume = s.resume();
        assert!(s.can_relayout());
        let mut restored = Dictionaries::restore(&t, screen, store.clone(), Waker::new(|| {}), resume);
        lay(&mut restored, &t); // An initial pending presentation must not consume the logical anchor.
        wait(&mut restored, &t);
        assert!(matches!(&restored.view,View::Set(id)if id==DEFAULT));
        assert!(
            restored.list.visible().any(|(i, _)| i == first),
            "resumption keeps logical resource despite measurement changes"
        );
        drop(restored);
        drop(s);
    }
    let _ = fs::remove_dir_all(root);
}

#[test]
fn complete_multi_transfer_review_uses_shaped_pages_and_cancel_has_no_write() {
    let t = Theme::for_dpi(167);
    let message=(0..40).map(|i|format!("Language {i}: A very long multilingual previous dictionary set → A very long destination dictionary set\n")).collect::<String>();
    for screen in [Rect::new(0, 0, 360, 480), Rect::new(0, 0, 480, 360)] {
        let mut review = ConfirmDelete::new(&t, screen, (), "Reassign languages", message.clone());
        review.prepare(&shell::theme(&t, screen), &mut TextRenderer::new());
        assert_eq!(review.delete.label, "Reassign");
        review.expand_pages();
        assert!(
            !with_cx(&t, screen, |cx| review.input(&TextInput::Dismiss, cx)),
            "expanded pager consumes Escape before its parent"
        );
        assert!(with_cx(&t, screen, |cx| review.input(&TextInput::Dismiss, cx)), "next Escape cancels confirmation");
        assert!(review.content_pages().len() > 1);
        assert_eq!(review.content_pages().concat(), message, "every transfer byte remains reviewable");
        // The native text paginator preserves every byte across complete shaped pages.
        let last = review.content_pages().len();
        for _ in 1..last {
            with_cx(&t, screen, |cx| review.key(crate::platform::KeyAction::PageNext, cx));
        }
        assert_eq!(review.current_page(), last);
        let cancel = review.cancel.rect().center();
        assert!(review.on_gesture(&Gesture::Down(cancel)).is_none());
        assert_eq!(review.on_gesture(&Gesture::Tap(cancel)), Some(false));
    }
}

#[test]
fn word_forms_actions_are_separate_full_targets() {
    for (w, h) in [(1236, 1648), (1648, 1236)] {
        let (root, store) = temp_store("wordforms-buttons");
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, w, h);
        let mut s = Dictionaries::word_forms(&t, screen, store, Waker::new(|| {}));
        wait(&mut s, &t);
        let mut c = crate::gfx::Canvas::new(w as u32, h as u32);
        c.fill(crate::ui::theme::PAPER);
        s.draw(&mut DrawCx::new(
            &mut c,
            &mut TextRenderer::new(),
            &mut crate::gfx::IconRenderer::default(),
            &t,
            &mut vec![],
        ));
        if let Ok(dir) = std::env::var("PPW5_LIST_QA") {
            crate::gfx::save_gray_png(
                &std::path::Path::new(&dir).join(format!("forms-{w}.png")),
                w as u32,
                h as u32,
                c.gray_data(),
            )
            .unwrap();
        }
        assert!(s.rescan.hit_rect().right() < s.folders.hit_rect().x);
        for button in [&s.rescan, &s.folders] {
            assert_eq!(button.hit_rect().h, shell::theme(&t, screen).px(44.));
            assert!(screen.contains_rect(&button.hit_rect()));
        }
        let at = s.folders.hit_rect().center();
        assert!(matches!(tap(&mut s, at, &t), Action::Push(_)));
        drop(s);
        fs::remove_dir_all(root).unwrap();
    }
}
