//! The dictionary picker: switching sets and late first results.

use super::*;
use crate::screens::dictionary::content::content;

/// The middle of the picker's visible row `i`.
fn picker_row(lookup: &Lookup, i: i32, t: &Theme) -> crate::geom::Point {
    let set = lookup.picker.as_ref().unwrap().set.rect();
    crate::geom::Point::new(set.center().x, set.bottom() + t.mm(2.0) + t.row2 * i + t.row2 / 2)
}

#[test]
fn picker_switches_sets_and_preserves_pages_on_final_replies() {
    for (w, h, dpi) in
        [(1272, 1696, 300), (1696, 1272, 300), (1072, 1448, 300), (1448, 1072, 300), (600, 800, 167), (800, 600, 167)]
    {
        let (root, store) = fixture();
        let t = Theme::for_dpi(dpi);
        let screen = Rect::new(0, 0, w, h);
        let worker = Rc::new(Worker::new(store.clone(), Waker::new(|| {})));
        let mut lookup =
            Lookup::new("boxes", worker.clone(), &t, screen, None, Default::default(), Tabs::offline(Tab::Dictionary));
        wait(&mut lookup, &t, screen);
        assert_eq!(lookup.matches.len(), 1, "the first exact hit stops the search");
        capture(&mut lookup, &t, screen, "lookup");
        assert_eq!(lookup.selected.as_deref(), Some("01.ifo"));
        assert!(lookup.matches[0].hits.forms.is_none());
        let mut text = TextRenderer::new();
        let mut canvas = Canvas::new(w as u32, h as u32);
        let mut icons = IconRenderer::default();
        lookup.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]));
        while lookup.paginating() {
            lookup.on_idle(&mut text);
        }
        assert!(lookup.pager.pages > 1);
        lookup.pager.page = 1;
        let final_reply = reply(&lookup);
        lookup.complete = false;
        capture(&mut lookup, &t, screen, "searching");
        lookup.preparing = Some("02.ifo".into());
        capture(&mut lookup, &t, screen, "preparing");
        worker.result_for_test(final_reply);
        cx(&t, screen, |cx| lookup.receive(cx));
        assert_eq!(lookup.pager.page, 1, "final count retains the definition page");
        assert!(lookup.pages.is_some());
        assert_eq!(lookup.selected.as_deref(), Some("01.ifo"));
        assert_eq!(lookup.status(), "1 / 1");
        lookup.open_picker(&t);
        capture(&mut lookup, &t, screen, "picker");
        let p = lookup.picker.as_ref().unwrap();
        assert!(p.back.rect().bottom() <= screen.bottom());
        assert!(lookup.body.h > t.target);
        assert_eq!(p.list.rows.len(), 1);
        assert!(p.list.rows[0].sub.as_ref().unwrap().contains("1 entry"));
        let set_button = lookup.picker.as_ref().unwrap().set.rect().center();
        tap(&mut lookup, set_button, &t, screen);
        assert!(lookup.picker.as_ref().unwrap().sets);
        capture(&mut lookup, &t, screen, "sets");
        let row = picker_row(&lookup, 1, &t);
        let event = tap(&mut lookup, row, &t, screen);
        assert!(matches!(event, Some(LookupEvent::Set(id)) if id == "english"));
        wait(&mut lookup, &t, screen);
        assert_eq!(lookup.active_set, "english");
        capture(&mut lookup, &t, screen, "switched-set");
        assert_eq!(lookup.matches.len(), 1);
        assert_eq!(lookup.selected.as_deref(), Some("01.ifo"));
        assert_eq!(lookup.selection.book_set.as_deref(), Some("english"));
        // Settings edits invalidate a retained lookup without rebuilding the reader.
        let settings = Worker::new(store.clone(), Waker::new(|| {}));
        settings.edit(crate::dictionary::sets::Edit::Disabled {
            set: "english".into(),
            dictionary: "01.ifo".into(),
            disabled: true,
        });
        cx(&t, screen, |cx| lookup.receive(cx));
        wait(&mut lookup, &t, screen);
        assert_eq!(lookup.state, State::Disabled);
        assert!(lookup.matches.is_empty());
        settings.edit(crate::dictionary::sets::Edit::Disabled {
            set: "english".into(),
            dictionary: "01.ifo".into(),
            disabled: false,
        });
        cx(&t, screen, |cx| lookup.receive(cx));
        wait(&mut lookup, &t, screen);
        // New submission starts at preference order and ignores an old selection.
        lookup.field.edit(&TextInput::Clear);
        lookup.field.edit(&TextInput::Insert("absent".into()));
        lookup.submit(false);
        lookup.field.edit(&TextInput::Clear);
        lookup.field.edit(&TextInput::Insert("boxes".into()));
        lookup.submit(false);
        wait(&mut lookup, &t, screen);
        assert_eq!(lookup.selected.as_deref(), Some("01.ifo"));
        worker.flush().unwrap();
        drop(lookup);
        drop(worker);
        let _ = fs::remove_dir_all(root);
    }
}

#[test]
fn a_late_first_result_cannot_replace_a_new_picker_choice_or_show_diagnostics_beside_text() {
    let (root, store) = fixture();
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let worker = Rc::new(Worker::new(store, Waker::new(|| {})));
    let mut lookup =
        Lookup::new("boxes", worker.clone(), &t, screen, None, Default::default(), Tabs::offline(Tab::Dictionary));
    wait(&mut lookup, &t, screen);
    let mut old = reply(&lookup);
    // Model a reply with two matches and a newer picker choice, even though
    // a stopped search now produces one match.
    let mut second = old.matches[0].clone();
    second.dictionary = "02.ifo".into();
    old.matches.push(second);
    old.selected = Some("01.ifo".into());
    lookup.matches = old.matches.clone();
    lookup.selected = Some("02.ifo".into());
    lookup.pending = true;
    worker.result_for_test(old);
    cx(&t, screen, |cx| lookup.receive(cx));
    assert_eq!(lookup.selected.as_deref(), Some("02.ifo"));
    assert!(lookup.pending);
    let blocks = content(&lookup.state, false, false, &["Broken dictionary".into()], false, &t);
    assert!(blocks.iter().all(
        |b| !matches!(b, StyledBlock::Paragraph(p) if p.text.contains("Broken") || p.text.contains("incomplete"))
    ));
    let blocks = content(&State::NoResult, false, false, &["Broken dictionary".into()], false, &t);
    assert!(blocks.iter().any(|b| matches!(b, StyledBlock::Paragraph(p) if p.text.contains("Search incomplete"))));
    worker.flush().unwrap();
    drop(lookup);
    drop(worker);
    let _ = fs::remove_dir_all(root);
}
