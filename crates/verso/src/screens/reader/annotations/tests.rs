//! Tests for the reader's annotation state, the Notes view and its note
//! editor.

use super::*;
#[test]
fn obsolete_resolutions_and_cancelled_imports_never_change_saved_entries() {
    let mut state = State { revision: 7, resolving: true, import_id: 9, importing: true, ..Default::default() };
    let reply = |revision, preview| Reply::Resolved {
        generation: 1,
        revision,
        entries: vec![Resolved { index: 0, page: Some(3), last: 3 }],
        openings: vec![],
        preview,
        painted: 0,
    };
    assert!(!state.receive(reply(6, false)));
    assert!(state.resolved.is_empty());
    assert!(!state.receive(reply(8, true)));
    assert!(state.preview_resolved.is_empty());
    state.cancel_import();
    assert!(!state.receive(reply(9, true)));
    assert!(state.collection.records.is_empty());
    assert!(state.receive(reply(7, false)));
    assert!(!state.resolving);
    assert_eq!(state.resolved[0].page, Some(3));
}
#[test]
fn committed_resolution_invalidates_queued_running_and_completed_import_previews() {
    for stage in 0..3 {
        let mut state = ready(&["saved"]);
        let mut sent = Vec::new();
        state.start_import("/metadata.epub.lua".into());
        let old = state.import_id;
        let preview = Preview { records: vec![entry("imported", None)], ..Default::default() };
        let resolved = |revision, preview| Reply::Resolved {
            generation: 1,
            revision,
            entries: vec![Resolved { index: 0, page: Some(3), last: 3 }],
            openings: vec![],
            preview,
            painted: 0,
        };
        if stage >= 1 {
            state.apply(worker::Reply::Preview(old, Ok(preview.clone())), 1, &mut |c| sent.push(c));
            assert!(matches!(sent.pop(), Some(Command::Resolve { preview: true, .. })));
        }
        if stage == 2 {
            assert!(state.receive(resolved(old, true)));
            assert!(!state.importing && state.preview.is_some());
        }

        state.resolve_with(1, &mut |c| sent.push(c));
        assert!(matches!(sent.pop(), Some(Command::Resolve { preview: false, .. })));
        assert!(!state.importing && state.preview.is_none());
        assert!(state.preview_resolved.is_empty());
        assert!(state.import_error.as_deref().unwrap().contains("Preview the import again"));
        assert_ne!(state.import_id, old);
        // Either worker may finish obsolete work after cancellation.
        state.apply(worker::Reply::Preview(old, Ok(preview.clone())), 1, &mut |c| sent.push(c));
        assert!(sent.is_empty(), "stale I/O cannot restart preview resolution");
        assert!(!state.receive(resolved(old, true)));
        assert!(state.preview.is_none(), "an invalidated preview cannot be confirmed");
        assert_eq!(state.collection.records.len(), 1, "saved highlights stay untouched");

        assert!(state.receive(resolved(state.revision, false)));
        state.start_import("/metadata.epub.lua".into());
        let retried = state.import_id;
        assert!(state.importing && state.import_error.is_none());
        state.apply(worker::Reply::Preview(retried, Ok(preview)), 1, &mut |c| sent.push(c));
        assert!(matches!(sent.pop(), Some(Command::Resolve { preview: true, .. })));
        assert!(state.receive(resolved(retried, true)));
        assert!(!state.importing && state.preview.is_some(), "retry reaches a confirmable preview");
    }
}

#[test]
fn import_errors_stay_separate_and_a_flushed_retry_clears_only_the_save_error() {
    let mut state = State { ready: true, ..Default::default() };
    let mut sent = vec![];
    let mut send = |c: Command| sent.push(c);
    state.pending = true;
    assert!(state.apply(worker::Reply::Saved(Err("disk full".into())), 1, &mut send).is_some());
    assert_eq!(state.save_error.as_deref(), Some("disk full"));
    assert!(!state.pending);
    state.start_import("/missing/metadata.epub.lua".into());
    let id = state.import_id;
    assert!(state.apply(worker::Reply::Preview(id, Err("not found".into())), 1, &mut send).is_none());
    assert_eq!(state.import_error.as_deref(), Some("not found"));
    assert_eq!(state.save_error.as_deref(), Some("disk full"), "import errors never replace save errors");
    // A stale preview reply after a newer request changes nothing.
    state.start_import("/other.lua".into());
    assert!(state.import_error.is_none());
    state.apply(worker::Reply::Preview(id, Err("old".into())), 1, &mut send);
    assert!(state.import_error.is_none() && state.importing);
    // The ordered worker reports a retry that a flush completed.
    let message = state.apply(worker::Reply::Saved(Ok(())), 1, &mut send);
    assert_eq!(message.as_deref(), Some("Saved after retry"));
    assert!(state.save_error.is_none());
    assert!(state.importing, "queued import state survives the save acknowledgement");
    assert!(sent.is_empty());
}
/// A loaded, resolved state: highlights "h0", "h1" on pages 2 and 6, and
/// bookmarks "b0" (p. 4) and "b1", "b2" (both p. 6 after a size change).
fn with_bookmarks() -> State {
    let mut state = ready(&["h0", "b0", "h1", "b1", "b2"]);
    for i in [1, 3, 4] {
        state.collection.records[i].kind = Kind::Bookmark;
    }
    state.resolved = [(0, 2), (1, 4), (3, 6), (4, 6), (2, 6)]
        .into_iter()
        .map(|(index, page)| Resolved { index, page: Some(page), last: page })
        .collect();
    state
}
fn opening(start: &str) -> Opening {
    Opening {
        range: crate::document::TextRange {
            start: crate::document::Position(start.into()),
            end: crate::document::Position(format!("{start}/text().20")),
        },
        text: "It was a bright cold".into(),
    }
}
#[test]
fn toggling_adds_one_bookmark_and_removes_every_bookmark_on_the_page() {
    let mut state = with_bookmarks();
    let mut sent = vec![];
    assert_eq!(state.bookmarks_on(6), vec![3, 4]);
    assert!(state.bookmarked(4) && !state.bookmarked(2), "a highlight is not a bookmark");
    assert_eq!((state.highlight(0), state.highlight(1), state.highlight(2)), (Some(0), Some(2), None));

    // One bookmark: removed at once; the highlight numbers cached pages
    // hold still name the same highlights.
    assert_eq!(state.toggle_with(1, 4, false, &mut |c| sent.push(c)), Ok(Toggle::Removed));
    assert!(sent.is_empty() && state.pending, "removing needs no engine call, just a save");
    assert_eq!(state.collection.manifest.records, ["h0", "h1", "b1", "b2"]);
    assert!(state.bookmarked(4), "removal waits for durable acknowledgement");
    state.apply(worker::Reply::Saved(Ok(())), 1, &mut |_| {});
    assert!(!state.bookmarked(4));
    assert_eq!(state.ordered(), vec![0, 2, 3, 1], "reading order kept, indices shifted");
    assert_eq!((state.highlight(0), state.highlight(1)), (Some(0), Some(1)));
    state.pending = true;
    assert_eq!(state.toggle_with(1, 6, false, &mut |c| sent.push(c)), Err(NOT_READY), "while saving");
    state.apply(worker::Reply::Saved(Ok(())), 1, &mut |_| {});

    // Several bookmarks on one page: all go, after asking when one has a note.
    state.collection.records[3].note = Some("typed".into());
    assert_eq!(state.toggle_with(1, 6, false, &mut |c| sent.push(c)), Ok(Toggle::Confirm));
    assert_eq!(state.collection.records.len(), 4, "nothing removed before confirming");
    assert_eq!(state.toggle_with(1, 6, true, &mut |c| sent.push(c)), Ok(Toggle::Removed));
    assert_eq!(state.collection.manifest.records, ["h0", "h1"]);
    assert_eq!(state.ordered(), vec![0, 2, 3, 1], "committed order while saving");
    state.apply(worker::Reply::Saved(Ok(())), 1, &mut |_| {});
    assert_eq!(state.ordered(), vec![0, 1]);

    // No bookmark: the page's opening words are asked for, then added.
    assert_eq!(state.toggle_with(1, 6, false, &mut |c| sent.push(c)), Ok(Toggle::Requested));
    let Some(Command::Opening(request)) = sent.pop() else { panic!("asks for the opening words") };
    assert_eq!((request.generation, request.page), (1, 6));
    assert!(!state.can_toggle(), "one request at a time");
    assert!(state.receive_opening(request, Ok(opening("/p[9]")), 1, "Chapter 2".into()).is_none());
    let added = state.collection.records.last().unwrap();
    assert_eq!(added.kind, Kind::Bookmark);
    assert_eq!((added.quotation.as_str(), added.chapter.as_str()), ("It was a bright cold", "Chapter 2"));
    assert_eq!(added.range.start.0, "/p[9]");
    assert!(state.pending && !state.bookmarked(6));
    assert_eq!(state.ordered(), vec![0, 1], "committed order while saving");
    // Bookmark saves are quiet: the mark is the confirmation. A failure
    // still says so, and a highlight's save still says "Saved".
    assert_eq!(state.apply(worker::Reply::Saved(Ok(())), 1, &mut |c| sent.push(c)), None);
    assert_eq!(state.ordered(), vec![0, 2, 1], "the page start comes before a highlight on that page");
    assert_eq!(state.toggle_with(1, 6, false, &mut |c| sent.push(c)), Ok(Toggle::Removed));
    let failed = state.apply(worker::Reply::Saved(Err("disk full".into())), 1, &mut |c| sent.push(c));
    assert!(failed.unwrap().contains("disk full"));
    state.save();
    assert_eq!(
        state.apply(worker::Reply::Saved(Ok(())), 1, &mut |c| sent.push(c)).as_deref(),
        Some("Saved after retry")
    );
    state.save();
    assert_eq!(state.apply(worker::Reply::Saved(Ok(())), 1, &mut |c| sent.push(c)).as_deref(), Some("Saved"));
    assert_eq!(state.highlight(1), Some(1));
}
#[test]
fn stale_or_failed_opening_replies_add_nothing() {
    let mut state = with_bookmarks();
    let mut sent = vec![];
    let ask = |state: &mut State, page| {
        let mut sent = vec![];
        assert_eq!(state.toggle_with(1, page, false, &mut |c| sent.push(c)), Ok(Toggle::Requested));
        match sent.pop() {
            Some(Command::Opening(r)) => r,
            _ => panic!("asks for the opening words"),
        }
    };
    let count = state.collection.records.len();
    // A newer layout.
    let request = ask(&mut state, 3);
    assert!(state.receive_opening(request, Ok(opening("/p")), 2, String::new()).is_none());
    // A different request.
    let request = ask(&mut state, 3);
    let other = OpeningRequest { id: request.id + 1, ..request };
    assert!(state.receive_opening(other, Ok(opening("/p")), 1, String::new()).is_none());
    assert!(state.bookmark_request.is_some(), "still waiting for its own reply");
    // A resolution started meanwhile (a relayout or another change).
    state.resolve_with(1, &mut |c| sent.push(c));
    assert!(matches!(sent.pop(), Some(Command::Resolve { fingerprint, .. }) if fingerprint.is_empty()));
    assert!(state.bookmark_request.is_none() && state.bookmarks_on(6).is_empty());
    assert!(state.receive_opening(request, Ok(opening("/p")), 1, String::new()).is_none());
    state.receive(Reply::Resolved {
        generation: 1,
        revision: state.revision,
        entries: (0..count).map(|index| Resolved { index, page: Some(1), last: 1 }).collect(),
        openings: vec![],
        preview: false,
        painted: 0,
    });
    // The engine couldn't read the page.
    let request = ask(&mut state, 3);
    let message = state.receive_opening(request, Err("no page".into()), 1, String::new());
    assert!(message.unwrap().contains("no page"));
    assert_eq!(state.collection.records.len(), count);
    assert!(!state.pending && state.can_toggle());
    // Not ready: before loading, and while resolving.
    assert_eq!(State::default().toggle_with(1, 3, false, &mut |c| sent.push(c)), Err(NOT_READY));
    state.resolving = true;
    assert_eq!(state.toggle_with(1, 3, false, &mut |c| sent.push(c)), Err(NOT_READY));
    assert!(sent.is_empty());
}
fn entry(id: &str, note: Option<&str>) -> Annotation {
    Annotation {
        version: 1,
        kind: crate::annotations::Kind::Highlight,
        style: Default::default(),
        color: Default::default(),
        id: id.into(),
        book: "book".into(),
        fingerprint: "content".into(),
        range: crate::document::TextRange {
            start: crate::document::Position("/a".into()),
            end: crate::document::Position("/b".into()),
        },
        quotation: format!("Quote {id}"),
        created: "2026-11-15".into(),
        chapter: "Chapter".into(),
        note: note.map(Into::into),
        provenance: Some(crate::annotations::Provenance { source: "s".into(), entry: id.into() }),
    }
}
fn ready(ids: &[&str]) -> State {
    let mut state = State { ready: true, ..Default::default() };
    for id in ids {
        state.collection.add(entry(id, None));
    }
    state
}
#[test]
fn imported_bookmarks_take_their_opening_words_and_unresolved_ones_are_left_out() {
    let mut state = ready(&["saved"]);
    let mut sent = vec![];
    state.start_import("/metadata.epub.lua".into());
    let id = state.import_id;
    let mut records = vec![entry("highlight", None), entry("bookmark", None), entry("lost", None)];
    for a in &mut records[1..] {
        a.kind = Kind::Bookmark;
        a.range.end = crate::document::Position(String::new());
        a.quotation.clear();
    }
    let preview = Preview { records, duplicates: 4, unsupported: 1, ..Default::default() };
    state.apply(worker::Reply::Preview(id, Ok(preview)), 1, &mut |c| sent.push(c));
    assert!(matches!(sent.pop(), Some(Command::Resolve { preview: true, .. })));
    let found = [(0, None), (1, Some(7)), (2, None)];
    assert!(state.receive(Reply::Resolved {
        generation: 1,
        revision: id,
        entries: found.into_iter().map(|(index, page)| Resolved { index, page, last: page.unwrap_or(0) }).collect(),
        openings: vec![(1, opening("/body/p[3]"))],
        preview: true,
        painted: 0,
    }));
    let counts = state.preview_counts();
    let expected = ImportCounts {
        highlights: 1,
        unresolved_highlights: 1,
        bookmarks: 1,
        unresolved_bookmarks: 1,
        duplicates: 4,
        updates: 0,
        unsupported: 1,
    };
    assert_eq!(counts, expected);
    let summary = import_summary(&counts);
    assert!(summary.starts_with("New: 1 highlight, 1 bookmark · 4 already imported · 2 unresolved · 1 unsupported"));
    assert!(summary.contains("imported without a page") && summary.contains("are left out"));
    assert!(!import_summary(&ImportCounts { bookmarks: 1, ..Default::default() }).contains("left out"));
    state.confirm_with(1, &mut |c| sent.push(c));
    let ids: Vec<_> = state.collection.records.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["saved", "highlight", "bookmark"], "the unresolved highlight stays; the bookmark doesn't");
    let b = &state.collection.records[2];
    assert_eq!(b.quotation, "It was a bright cold");
    assert_eq!(b.range, opening("/body/p[3]").range);
    assert!(!state.collection.manifest.sources.contains("lost"), "a later import can try it again");
    assert!(state.pending);
    assert!(sent.is_empty(), "the import must be durable before painting");
}
#[test]
fn bulk_imported_bookmarks_are_placed_on_open_and_lost_ones_removed() {
    let mut state = ready(&["h", "placed", "lost", "own"]);
    for (i, a) in state.collection.records.iter_mut().enumerate().skip(1) {
        a.kind = Kind::Bookmark;
        a.range.end = crate::document::Position(String::new());
        a.quotation.clear();
        if i < 3 {
            a.fingerprint.clear();
        }
    }
    let mut sent = vec![];
    state.resolve_with(1, &mut |c| sent.push(c));
    let found = [(0, Some(2)), (1, Some(5)), (2, None), (3, None)];
    assert!(state.receive(Reply::Resolved {
        generation: 1,
        revision: state.revision,
        entries: found.into_iter().map(|(index, page)| Resolved { index, page, last: page.unwrap_or(0) }).collect(),
        openings: vec![(1, opening("/body/p[3]"))],
        preview: false,
        painted: 0,
    }));
    let records = &state.collection.records;
    assert_eq!(records.len(), 3, "the lost import is removed; Verso's own unresolved bookmark stays");
    let placed = &records[1];
    assert_ne!(placed.id, "placed", "a new record");
    assert_eq!(
        (placed.range.clone(), placed.quotation.as_str()),
        (opening("/body/p[3]").range, "It was a bright cold")
    );
    assert_eq!(records[2].id, "own");
    assert!(state.collection.manifest.sources.contains("lost"), "not imported again");
    assert_eq!(state.pages(), [Some(2), Some(5), None]);
    assert!(state.pending && state.quiet, "saved without a message");
    assert_eq!(state.removed, [2], "for the open Notes view to remap");
}
#[test]
fn notes_targets_follow_their_records_past_a_removal_and_a_removed_one_closes() {
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1072, 1448);
    let empty_map = PageMap::default();
    let empty =
        PageNumbering { map: &empty_map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
    let state = ready(&["a", "lost", "b", "c"]);
    let removed = [1];
    let mut detail = View::new(&t, screen, &state, empty, None, None, &[], false);
    detail.detail(3);
    detail.records_removed(&removed, &t);
    assert!(matches!(detail.mode, Mode::Detail(2)), "still \"c\"");
    let mut note = View::new(&t, screen, &state, empty, None, None, &[], false);
    note.edit_note(NoteTarget::Existing(2), &state, &t);
    note.records_removed(&removed, &t);
    assert!(matches!(note.mode, Mode::Note(NoteTarget::Existing(1))), "Save writes to \"b\"");
    note.edit_note(NoteTarget::Existing(1), &state, &t);
    note.records_removed(&[1], &t);
    assert!(matches!(note.mode, Mode::List) && !note.keyboard.visible, "its record is gone");
    let mut subset = View::new(&t, screen, &state, empty, Some(vec![0, 1, 3]), None, &[], false);
    subset.records_removed(&removed, &t);
    assert_eq!(subset.ids, vec![0, 2]);
}
#[test]
fn a_held_tap_on_a_notes_row_is_dropped_when_the_rows_reorder_under_it() {
    let t = Theme::for_dpi(300);
    let empty_map = PageMap::default();
    let empty =
        PageNumbering { map: &empty_map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
    // Still locating: saved order. Resolved: "b" comes first.
    let mut state = State { resolving: true, ..ready(&["a", "b"]) };
    let mut view = View::new(&t, Rect::new(0, 0, 1072, 1448), &state, empty, None, None, &[], false);
    draw_view(&mut view, &state);
    let p = view.rows[0].1.center();
    let held = |view: &mut View, state: &State| {
        view.gesture(&Gesture::Down(p), state, empty, &t);
        view.refresh_keep(state, empty);
        view.gesture(&Gesture::Tap(p), state, empty, &t);
        let opened = matches!(view.mode, Mode::Detail(_));
        view.mode = Mode::List;
        opened
    };
    assert!(held(&mut view, &state), "an unchanged refresh keeps the tap");
    state.resolving = false;
    state.resolved =
        [(1, 2), (0, 5)].into_iter().map(|(index, page)| Resolved { index, page: Some(page), last: page }).collect();
    view.gesture(&Gesture::Down(p), &state, empty, &t);
    view.refresh_keep(&state, empty);
    assert_eq!(view.ids, vec![1, 0]);
    view.gesture(&Gesture::Tap(p), &state, empty, &t);
    assert!(matches!(view.mode, Mode::List), "no entry opens");
}
#[test]
fn a_new_note_saves_with_its_highlight_and_waits_while_a_save_runs() {
    let mut state = ready(&[]);
    let mut a = entry("new", None);
    a.note = crate::annotations::clean_note("  a thought ");
    assert!(state.add(a.clone()).is_ok());
    assert!(state.pending, "one save carries the highlight and its note");
    assert_eq!(state.collection.records[0].note.as_deref(), Some("a thought"));
    assert_eq!(state.add(entry("other", None)), Err(NOT_READY), "nothing is added while saving");
    assert_eq!(state.set_note(0, Some("x".into())), Err(NOT_READY));
    assert_eq!(state.collection.records.len(), 1);
    let mut send = |_: Command| {};
    assert_eq!(state.apply(worker::Reply::Saved(Ok(())), 1, &mut send).as_deref(), Some("Saved"));
    let mut loading = State::default();
    assert_eq!(loading.add(entry("early", None)), Err(NOT_READY));
    assert!(loading.collection.records.is_empty());
}
#[test]
fn editing_a_note_replaces_the_record_in_place_and_deleting_keeps_the_highlight() {
    let mut state = ready(&["first", "second", "third"]);
    assert_eq!(state.set_note(1, Some("Fresh".into())), Ok(true));
    assert!(state.pending);
    let edited = state.collection.records[1].clone();
    assert_ne!(edited.id, "second", "record files are immutable: an edit is a new record");
    assert_eq!(edited.note.as_deref(), Some("Fresh"));
    assert_eq!((edited.quotation.as_str(), edited.created.as_str()), ("Quote second", "2026-11-15"));
    assert_eq!(state.collection.manifest.records, ["first", edited.id.as_str(), "third"]);
    assert!(state.collection.manifest.sources.contains("second"), "imports stay suppressed");
    state.apply(worker::Reply::Saved(Ok(())), 1, &mut |_| {});
    assert_eq!(state.set_note(1, Some("Fresh".into())), Ok(false), "unchanged text saves nothing");
    assert!(!state.pending);
    assert_eq!(state.set_note(1, None), Ok(true));
    assert!(state.collection.records[1].note.is_none());
    assert_eq!(state.collection.records.len(), 3, "deleting a note keeps the highlight");
    state.apply(worker::Reply::Saved(Ok(())), 1, &mut |_| {});
    assert!(state.set_note(9, None).is_err());
}
#[test]
fn a_failed_save_keeps_the_note_in_memory_and_exports_never_touch_save_errors() {
    let mut state = ready(&["first"]);
    let mut send = |_: Command| {};
    state.set_note(0, Some("Kept".into())).unwrap();
    let message = state.apply(worker::Reply::Saved(Err("disk full".into())), 1, &mut send);
    assert!(message.unwrap().starts_with("Couldn't save"));
    assert_eq!(state.collection.records[0].note.as_deref(), Some("Kept"), "visible until a retry");
    assert!(
        state.export("Title".into(), "Author".into(), 412, &PageMap::default()),
        "the in-memory collection exports"
    );
    assert!(state.exporting && !state.can_export());
    assert!(!state.export("Title".into(), "Author".into(), 412, &PageMap::default()), "one export at a time");
    let message = state.apply(worker::Reply::Exported(Err("read-only".into())), 1, &mut send);
    assert!(message.is_none(), "the status line reports exports");
    assert!(matches!(&state.export_result, Some(Err(e)) if e == "read-only"));
    assert!(!state.exporting);
    assert_eq!(state.save_error.as_deref(), Some("disk full"), "an export never clears a save error");
    state.export("Title".into(), "Author".into(), 412, &PageMap::default());
    let path = PathBuf::from("/mnt/us/verso/data/exports/Title (book).md");
    let message = state.apply(worker::Reply::Exported(Ok(path.clone())), 1, &mut send);
    assert!(message.is_none());
    assert!(matches!(&state.export_result, Some(Ok(p)) if *p == path));
    assert_eq!(state.save_error.as_deref(), Some("disk full"));
    assert!(!ready(&[]).can_export(), "nothing to export");
    assert!(!State::default().can_export(), "not loaded yet");
}
#[test]
fn restyling_a_highlight_swaps_its_record_quietly_and_resolves_again() {
    let mut state = ready(&["first", "second"]);
    let mut sent = vec![];
    assert_eq!(state.set_style_with(1, Style::Underline, Color::Blue, 1, &mut |c| sent.push(c)), Ok(true));
    let restyled = state.collection.records[1].clone();
    assert_ne!(restyled.id, "second", "record files are immutable");
    assert_eq!(
        (restyled.style, restyled.color, restyled.quotation.as_str()),
        (Style::Underline, Color::Blue, "Quote second")
    );
    assert_eq!(state.collection.manifest.records, ["first", restyled.id.as_str()]);
    assert!(state.pending && state.quiet, "saved without a message");
    assert!(matches!(sent.pop(), Some(Command::Resolve { preview: false, .. })), "pages paint it again");
    assert_eq!(state.set_style_with(0, Style::Strikethrough, Color::Yellow, 1, &mut |c| sent.push(c)), Err(NOT_READY));
    state.apply(worker::Reply::Saved(Ok(())), 1, &mut |_| {});
    assert_eq!(state.set_style_with(1, Style::Underline, Color::Blue, 1, &mut |c| sent.push(c)), Ok(false));
    state.collection.records[0].kind = Kind::Bookmark;
    assert!(state.set_style_with(0, Style::Underline, Color::Blue, 1, &mut |c| sent.push(c)).is_err());
    assert!(sent.is_empty() && !state.pending);
}
#[test]
fn removal_keeps_committed_rows_until_ack_and_keeps_tombstones() {
    let mut s = with_bookmarks();
    let before = s.pages();
    let mut sent = vec![];
    assert!(s.remove_with(1, 1, &mut |c| sent.push(c)));
    assert!(sent.is_empty());
    assert_eq!(s.pages(), before);
    assert_eq!(s.visible_records().len(), 5);
    assert_eq!(s.collection.records.len(), 4);
    s.apply(worker::Reply::Saved(Err("disk".into())), 1, &mut |_| {});
    assert_eq!(s.visible_records().len(), 5);
    s.save();
    s.apply(worker::Reply::Saved(Ok(())), 1, &mut |_| {});
    assert_eq!(s.visible_records().len(), 4);
    assert_eq!(s.collection.manifest.records, ["h0", "h1", "b1", "b2"]);
}
#[test]
fn full_list_opened_while_loading_populates_when_loaded_while_subset_stays_narrow() {
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1072, 1448);
    let mut state = State::default();
    let empty_map = PageMap::default();
    let empty =
        PageNumbering { map: &empty_map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
    let mut full = View::new(&t, screen, &state, empty, None, None, &[], false);
    assert!(full.ids.is_empty(), "empty while loading");

    let mut loaded = Collection::default();
    loaded.add(entry("first", None));
    loaded.add(entry("second", None));
    let mut send = |_: Command| {};
    state.apply(worker::Reply::Loaded(Ok((loaded, "fp".into()))), 1, &mut send);
    full.refresh_keep(&state, empty);
    assert_eq!(full.ids, vec![0, 1], "full list populates once the collection loads");
    assert_eq!(full.list.rows.len(), 2);

    let mut subset = View::new(&t, screen, &state, empty, Some(vec![1]), None, &[], false);
    subset.refresh_keep(&state, empty);
    assert_eq!(subset.ids, vec![1], "overlap subset stays narrowed across refreshes");
}

fn draw_view(view: &mut View, state: &State) {
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    let mut canvas = Canvas::new(view.screen.w as u32, view.screen.h as u32);
    let mut text = TextRenderer::new();
    let mut icons = IconRenderer::default();
    let map = PageMap::default();
    let numbering =
        PageNumbering { map: &map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
    let t = view.theme.clone();
    view.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]), state, numbering);
}
#[test]
fn frozen_editor_returns_newlines_keeps_drafts_and_uses_explicit_save() {
    let t = Theme::for_dpi(300);
    let state = ready(&["a"]);
    let map = PageMap::default();
    let numbering =
        PageNumbering { map: &map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
    for (w, h) in [(360, 480), (480, 360), (1236, 1648), (1648, 1236)] {
        let mut v = View::new(&t, Rect::new(0, 0, w, h), &state, numbering, None, None, &[], false);
        v.edit_note(NoteTarget::Existing(0), &state, &t);
        v.input(&TextInput::Insert("first".into()));
        assert!(matches!(v.input(&TextInput::Submit), (true, None)));
        assert_eq!(v.note.value(), "first\n");
        draw_view(&mut v, &state);
        assert!(v.note.rect().bottom() <= v.save_note.rect().y);
        assert!(v.save_note.rect().bottom() <= v.keyboard.rect().y);
        let draft = v.note.state();
        v.input(&TextInput::Dismiss);
        draw_view(&mut v, &state);
        assert_eq!(v.note.state().value, draft.value);
        assert!(!v.keyboard.visible);
        let p = v.close.rect().center();
        v.gesture(&Gesture::Down(p), &state, numbering, &t);
        v.gesture(&Gesture::Tap(p), &state, numbering, &t);
        assert!(matches!(v.prompt, Some(Prompt::Discard(HeaderNav::Close))));
        assert!(v.editing_note());
    }
}
#[test]
fn notes_back_and_close_keep_separate_destinations() {
    let state = ready(&["a"]);
    let map = PageMap::default();
    let n = PageNumbering { map: &map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
    for (w, h) in [(600, 800), (800, 600), (1236, 1648), (1648, 1236)] {
        let t = Theme::for_dpi(300);
        let mut v = View::new(&t, Rect::new(0, 0, w, h), &state, n, None, None, &[], false);
        let tap = |v: &mut View, r: Rect| {
            v.gesture(&Gesture::Down(r.center()), &state, n, &t);
            v.gesture(&Gesture::Tap(r.center()), &state, n, &t)
        };
        let (back, close) = (v.back.rect(), v.close.rect());
        assert!(back.intersect(&close).is_none());
        v.detail(0);
        draw_view(&mut v, &state);
        assert!(tap(&mut v, back).is_none() && matches!(v.mode, Mode::List));
        for mode in [Mode::Detail(0), Mode::Export, Mode::Import] {
            v.mode = mode;
            draw_view(&mut v, &state);
            assert!(matches!(tap(&mut v, close), Some(Event::Close)));
        }
        v.edit_note(NoteTarget::Existing(0), &state, &t);
        v.input(&TextInput::Insert("Draft".into()));
        draw_view(&mut v, &state);
        assert!(tap(&mut v, back).is_none());
        assert!(matches!(v.prompt, Some(Prompt::Discard(HeaderNav::Back))));
    }
}
#[test]
fn notes_swipe_modes_boundaries_and_detail_editing_are_isolated() {
    use crate::{geom::Point, store::PaginationSwipe, ui::gesture::Direction};
    let t = Theme::for_dpi(167);
    let state = ready(&["a", "b", "c", "d", "e", "f", "g", "h"]);
    let map = PageMap::default();
    let numbering =
        PageNumbering { map: &map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
    let mut v = View::new(&t, Rect::new(0, 0, 360, 480), &state, numbering, None, None, &[], false);
    draw_view(&mut v, &state);
    assert!(v.row_pages.len() > 1);
    let from = Point::new(180, 250);
    let to = Point::new(180, 130);
    let swipe = Gesture::Swipe { dir: Direction::Up, from, to };
    v.pagination_swipe = PaginationSwipe::Horizontal;
    v.gesture(&Gesture::Down(from), &state, numbering, &t);
    v.gesture(&swipe, &state, numbering, &t);
    assert_eq!(v.navigation.displayed, 1);
    v.pagination_swipe = PaginationSwipe::Both;
    v.gesture(&Gesture::Down(from), &state, numbering, &t);
    v.gesture(&swipe, &state, numbering, &t);
    assert_eq!(v.navigation.displayed, 2);
    v.gesture(&swipe, &state, numbering, &t);
    assert_eq!(v.navigation.displayed, 2, "one terminal intent");
    v.detail(0);
    let page = v.pager.page;
    v.gesture(&Gesture::Down(from), &state, numbering, &t);
    v.gesture(&swipe, &state, numbering, &t);
    assert_eq!(v.pager.page, page);
    v.edit_note(NoteTarget::Existing(0), &state, &t);
    v.input(&TextInput::Insert("draft".into()));
    v.gesture(&Gesture::Down(from), &state, numbering, &t);
    v.gesture(&swipe, &state, numbering, &t);
    assert_eq!(v.note.value(), "draft");
}
#[test]
fn failed_edit_keeps_committed_presentation_until_matching_durable_ack() {
    let mut s = ready(&["a"]);
    let id = s.collection.records[0].id.clone();
    s.set_note(0, Some("draft".into())).unwrap();
    assert_eq!(s.visible_records()[0].note, None);
    s.apply(worker::Reply::Saved(Err("read-only".into())), 1, &mut |_| {});
    assert!(!s.can_save());
    assert_eq!(s.visible_records()[0].id, id);
    assert_eq!(s.visible_records()[0].note, None);
    let changed = s.collection.records[0].id.clone();
    s.save();
    s.apply(worker::Reply::Saved(Ok(())), 1, &mut |_| {});
    assert_eq!(s.visible_records()[0].id, changed);
    assert_eq!(s.visible_records()[0].note.as_deref(), Some("draft"));
    assert_eq!(s.collection.records.len(), 1);
}

#[test]
fn list_and_detail_rebuild_by_annotation_identity_after_orientation() {
    let t = Theme::for_dpi(167);
    let state = with_bookmarks();
    let map = PageMap::default();
    let numbering =
        PageNumbering { map: &map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
    let mut v = View::new(&t, Rect::new(0, 0, 360, 480), &state, numbering, None, None, &[], false);
    v.filter.selected = 2;
    v.refresh(&state, numbering, None);
    v.detail(1);
    let resume = v.resume_state(&state).unwrap();
    let mut wide = View::new(&t, Rect::new(0, 0, 480, 360), &state, numbering, None, None, &[], false);
    wide.restore(&resume, &state, numbering);
    draw_view(&mut wide, &state);
    assert_eq!(wide.filter.selected, 2);
    assert!(matches!(wide.mode, Mode::Detail(1)));
    assert_eq!(wide.ids, vec![1, 3, 4]);
}

#[test]
fn finalized_notes_geometry_and_import_action_keep_independent_owners() {
    use crate::ui::widgets::pager::collection::Bounds;
    let t = Theme::for_dpi(300);
    let state = ready(&["a"]);
    let map = PageMap::default();
    let numbering =
        PageNumbering { map: &map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
    for (w, h) in [(360, 480), (480, 360), (1236, 1648), (1648, 1236)] {
        let mut v = View::new(&t, Rect::new(0, 0, w, h), &state, numbering, None, None, &[], false);
        draw_view(&mut v, &state);
        let tabs = v.tabs;
        assert!(v.overflow.rect().intersect(&v.close.rect()).is_none());
        assert_eq!(v.list_rect.y, v.theme.px(44.));
        if w > h {
            assert_eq!(v.list_rect.w, w - v.theme.px(88.));
        }
        for count in [0, 1, 2, 3, 24, 99, 999, 1200, 10000, 1000000] {
            v.navigation =
                crate::ui::widgets::pager::collection::Collection::new(44, 1, Bounds::Known(count), count.max(1));
            let mut text = crate::gfx::TextRenderer::new();
            let mut canvas = crate::gfx::Canvas::new(w as u32, h as u32);
            let mut icons = crate::gfx::IconRenderer::default();
            let theme = v.theme.clone();
            v.place_universal(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, &mut vec![]));
            assert_eq!(v.tabs, tabs);
            assert!(v.universal.fit_error.is_none(), "{}: {:?}", count, v.universal.fit_error);
            assert_eq!(v.universal.geometry.previous.is_empty(), count < 2);
            assert_eq!(v.universal.geometry.next.is_empty(), count < 2);
            println!(
                "NOTES_FIT {}",
                serde_json::json!({"viewport":[w,h],"count":count,"tabs":tabs.map(|r|[r.x,r.y,r.w,r.h]),"counter":format!("{:?}",v.universal.geometry.counter),"fit_error":v.universal.fit_error})
            );
            if count >= 4 {
                let body = v.list_rect;
                v.navigation.open();
                v.place_universal(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, &mut vec![]));
                if v.universal.fit_error.is_some() {
                    assert_eq!(count, 1_000_000, "unexpected fit conflict");
                    assert!(w < h, "the landscape safe parent fits this count");
                    assert!(!v.universal.geometry.collapsed.is_empty(), "retain exact collapsed navigation");
                    println!(
                        "NOTES_EXPANDED_FIT {}",
                        serde_json::json!({"viewport":[w,h],"count":count,"fit_error":v.universal.fit_error})
                    );
                } else {
                    assert!(!v.universal.geometry.bar.is_empty());
                }
                assert_eq!(v.list_rect, body);
                assert_eq!(v.tabs, tabs);
            }
        }
        v.mode = Mode::Import;
        v.keyboard = Keyboard::reference(&[], None);
        v.keyboard.place(v.screen, &v.theme);
        v.field.focused = true;
        v.keyboard.visible = true;
        v.field.edit(&TextInput::Insert("/literal (draft)/metadata.epub.lua".into()));
        let path = v.field.value().to_string();
        assert!(matches!(v.input(&TextInput::Submit), (true, None)));
        assert!(!v.preview_stage);
        for keyboard in [true, false] {
            v.keyboard.visible = keyboard;
            draw_view(&mut v, &state);
            assert_eq!(v.field.value(), path);
            assert!(v.primary.rect().bottom() <= if keyboard { v.keyboard.rect().y } else { h });
            let p = v.primary.rect().center();
            v.gesture(&Gesture::Down(p), &state, numbering, &t);
            assert!(matches!(v.gesture(&Gesture::Tap(p), &state, numbering, &t), Some(Event::Preview(_))));
            v.preview_stage = false;
        }
    }
}

#[test]
fn restored_picker_retains_standard_pagination_instead_of_notes_compact() {
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    use crate::ui::widgets::pager::collection::Bounds;
    let t = Theme::for_dpi(300);
    let state = ready(&["a", "b"]);
    let map = PageMap::default();
    let numbering =
        PageNumbering { map: &map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
    for (w, h) in [(360, 480), (480, 360)] {
        let screen = Rect::new(0, 0, w, h);
        let picker = View::new(&t, screen, &state, numbering, Some(vec![0, 1]), None, &[], false);
        let resume = picker.resume_state(&state).unwrap();
        // Reader reconstruction starts with an ordinary full Notes constructor.
        let mut restored = View::new(&t, screen, &state, numbering, None, None, &[], false);
        restored.restore(&resume, &state, numbering);
        restored.navigation = crate::ui::widgets::pager::collection::Collection::new(44, 1, Bounds::Known(2), 1);
        let mut canvas = Canvas::new(w as u32, h as u32);
        let mut text = TextRenderer::new();
        let mut icons = IconRenderer::default();
        let theme = restored.theme.clone();
        restored.place_universal(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, &mut vec![]));
        assert!(restored.subset);
        assert!(!restored.universal.geometry.previous.is_empty());
        assert!(!restored.universal.geometry.next.is_empty());
    }
}

#[test]
fn notes_reconstruction_keeps_the_visible_record_when_row_capacity_changes() {
    let t = Theme::for_dpi(300);
    let labels = (0..50).map(|i| format!("entry {i}")).collect::<Vec<_>>();
    let state = ready(&labels.iter().map(String::as_str).collect::<Vec<_>>());
    let map = PageMap::default();
    let numbering =
        PageNumbering { map: &map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
    let mut portrait = View::new(&t, Rect::new(0, 0, 360, 480), &state, numbering, None, None, &[], false);
    draw_view(&mut portrait, &state);
    portrait.intent(crate::ui::widgets::pager::universal::Intent::Navigate(
        crate::ui::widgets::pager::collection::Navigation::Page(4),
    ));
    draw_view(&mut portrait, &state);
    let anchor = portrait.rows[0].0;
    let resume = portrait.resume_state(&state).unwrap();
    let mut landscape = View::new(&t, Rect::new(0, 0, 480, 360), &state, numbering, None, None, &[], false);
    landscape.restore(&resume, &state, numbering);
    draw_view(&mut landscape, &state);
    assert!(
        landscape.rows.iter().any(|(i, _)| *i == anchor),
        "the former first record must remain visible after capacity changes"
    );
    let resume = landscape.resume_state(&state).unwrap();
    let mut returned = View::new(&t, Rect::new(0, 0, 360, 480), &state, numbering, None, None, &[], false);
    returned.restore(&resume, &state, numbering);
    draw_view(&mut returned, &state);
    assert!(returned.rows.iter().any(|(i, _)| *i == anchor), "round-trip rotation retains the same record anchor");
    returned.intent(crate::ui::widgets::pager::universal::Intent::Navigate(
        crate::ui::widgets::pager::collection::Navigation::Next,
    ));
    assert!(returned.list_anchor.is_none(), "explicit navigation replaces the retained layout anchor");
}

#[test]
fn kept_note_has_persistent_recovery_and_saving_the_edited_draft_remains_reachable() {
    let t = Theme::for_dpi(300);
    let mut state = ready(&["a"]);
    let map = PageMap::default();
    let numbering =
        PageNumbering { map: &map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
    let mut v = View::new(&t, Rect::new(0, 0, 1236, 1648), &state, numbering, None, None, &[], false);
    v.edit_note(NoteTarget::Existing(0), &state, &t);
    v.input(&TextInput::Insert("retained note".into()));
    state.apply(worker::Reply::Saved(Err("disk full".into())), 1, &mut |_| {});
    draw_view(&mut v, &state);
    let keep = v.recovery.as_ref().unwrap().buttons[0].rect().center();
    v.gesture(&Gesture::Down(keep), &state, numbering, &t);
    v.gesture(&Gesture::Tap(keep), &state, numbering, &t);
    draw_view(&mut v, &state);
    assert!(v.recovery.is_none() && v.unsaved_hit.is_some());
    assert_eq!(v.note.value(), "retained note");
    v.input(&TextInput::Insert(" revised".into()));
    assert!(v.save_note.enabled);
    let save = v.save_note.rect().center();
    v.gesture(&Gesture::Down(save), &state, numbering, &t);
    assert!(
        matches!(v.gesture(&Gesture::Tap(save),&state,numbering,&t),Some(Event::SaveNote(NoteTarget::Existing(0),ref draft)) if draft == "retained note revised")
    );
    assert_eq!(state.save_error.as_deref(), Some("disk full"));
}

#[test]
fn repeated_annotation_retry_admission_queues_one_actual_worker_save() {
    let dir = tempfile::tempdir().unwrap();
    let store = crate::store::Store::at(dir.path().join("data"));
    std::fs::create_dir_all(store.root()).unwrap();
    let mut book = crate::library::selection_tests::book(1);
    book.annotation_id = "guarded".into();
    book.path = dir.path().join("book.epub");
    std::fs::write(&book.path, b"fixture fingerprint bytes").unwrap();
    let service = worker::Worker::new(store, book, crate::platform::Waker::new(|| {}), None);
    let mut state = State {
        ready: true,
        service: Some(service),
        save_error: Some("previous failure".into()),
        ..Default::default()
    };
    state.save();
    state.save();
    assert!(state.pending && state.save_error.is_some());
    state.service.as_ref().unwrap().flush().unwrap();
    let replies: Vec<_> = state.service.as_ref().unwrap().drain().collect();
    assert_eq!(
        replies.iter().filter(|reply| matches!(reply, worker::Reply::Saved(_))).count(),
        1,
        "one FIFO save, not two independently acknowledged commands"
    );
    assert!(state.pending);
    for reply in replies {
        state.apply(reply, 1, &mut |_| {});
    }
    assert!(!state.pending && state.save_error.is_none());
}
