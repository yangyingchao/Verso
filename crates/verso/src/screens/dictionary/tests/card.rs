//! The card: Russian word-form offers, where the compact card stands, how
//! it expands, and when the pager shows.

use super::*;
use crate::screens::dictionary::content::{FORMS_HINT, content};

#[test]
fn a_russian_miss_offers_word_forms_while_the_pack_is_offered() {
    let (root, store) = fixture();
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let worker = Rc::new(Worker::new(store, Waker::new(|| {})));
    let card = |query: &str, offer: Option<Module>| {
        let tabs = Tabs::offline(Tab::Dictionary);
        let mut lookup =
            Lookup::new(query, worker.clone(), &t, screen, None, Default::default(), tabs).with_forms_offer(offer, &t);
        assert!(!lookup.download_shown(), "{query}: not while pending");
        wait(&mut lookup, &t, screen);
        lookup.place(&t);
        lookup
    };
    for (query, offer, hinted) in
        [("читала", true, true), ("читала", false, false), ("zzz", true, false), ("boxes", true, false)]
    {
        let lookup = card(query, offer.then(forms_pack));
        assert_eq!(lookup.forms_hint() && lookup.download_shown(), hinted, "{query}, offered {offer}");
    }
    let mut lookup = card("читала", Some(forms_pack()));
    assert_eq!(lookup.download.label, "Download (2.8 MB)");
    let blocks = content(&lookup.state, false, false, &[], lookup.forms_hint(), &t);
    assert!(blocks.iter().any(|b| matches!(b, StyledBlock::Paragraph(p) if p.text == FORMS_HINT)));
    let download = lookup.download.rect().center();
    let event = tap(&mut lookup, download, &t, screen);
    assert!(matches!(event, Some(LookupEvent::Install(m)) if m.id == "wordforms-ru"));
    worker.flush().unwrap();
    drop(lookup);
    drop(worker);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn frozen_cards_use_collision_avoidance_and_fixed_a07_without_moving_the_selection() {
    let (root, store) = fixture();
    let worker = Rc::new(Worker::new(store, Waker::new(|| {})));
    for (w, h, dpi) in [(1236, 1648, 300), (1648, 1236, 300), (600, 800, 167), (800, 600, 167), (1860, 2480, 300)] {
        let base = Theme::for_dpi(dpi);
        let screen = Rect::new(0, 0, w, h);
        let t = base.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        for expanded in [false, true] {
            for fixed in [false, true] {
                let mut lookup = Lookup::new(
                    "word",
                    worker.clone(),
                    &base,
                    screen,
                    None,
                    Default::default(),
                    Tabs::offline(Tab::Dictionary),
                );
                lookup.expanded = expanded;
                let default = if w > h {
                    screen.split_right(t.px(336.)).0
                } else {
                    screen.split_bottom(t.px(if expanded { 384. } else { 266. })).0
                };
                let other = if w > h { screen.split_left(t.px(336.)).0 } else { screen.split_top(default.h).0 };
                let selection = if w > h {
                    Rect::new(screen.right() - t.px(40.), t.px(60.), t.px(20.), t.px(20.))
                } else {
                    Rect::new(t.px(30.), screen.bottom() - t.px(40.), t.px(20.), t.px(20.))
                };
                lookup = lookup.with_placement(fixed, vec![selection], &base);
                assert_eq!(
                    lookup.rect(&base),
                    if !fixed && other.intersect(&selection).is_none() { other } else { default }
                );
                assert_eq!(lookup.obstacles, vec![selection]);
                assert!(lookup.actions.iter().all(|b| screen.contains_rect(&b.rect())));
                assert_eq!(lookup.expand.rect().is_empty(), w > h);
                // If both placements collide, the default is stable.
                lookup.placement_changed(fixed, vec![screen], &base);
                assert_eq!(lookup.rect(&base), default);
                assert_eq!(lookup.toolbar.w, if w > h { t.px(56.) } else { w });
            }
        }
    }
    drop(worker);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn picker_and_editor_dismiss_one_level_and_restore_parent_without_submitting_drafts() {
    let (root, store) = fixture();
    let worker = Rc::new(Worker::new(store, Waker::new(|| {})));
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1236, 1648);
    let mut l =
        Lookup::new("boxes", worker.clone(), &t, screen, None, Default::default(), Tabs::offline(Tab::Dictionary));
    wait(&mut l, &t, screen);
    let frame = l.rect(&t);
    let original_request = l.request;
    l.open_picker(&t);
    let back = l.back.rect().center();
    let close = l.close.rect().center();
    assert!(back.x < close.x);
    assert!(tap(&mut l, back, &t, screen).is_none());
    assert!(l.picker.is_none());
    l.open_picker(&t);
    assert!(matches!(tap(&mut l, close, &t, screen), Some(LookupEvent::Close)));
    let outside = crate::geom::Point::new(10, 10);
    assert_eq!(l.rect(&t), frame);
    assert!(!l.allows_handles());
    let set = l.picker.as_ref().unwrap().set.rect().center();
    tap(&mut l, set, &t, screen);
    assert!(l.picker.as_ref().unwrap().sets);
    tap(&mut l, outside, &t, screen);
    assert!(!l.picker.as_ref().unwrap().sets);
    tap(&mut l, outside, &t, screen);
    assert!(l.picker.is_none());
    assert_eq!(l.request, original_request);
    let heading = l.heading.center();
    tap(&mut l, heading, &t, screen);
    assert!(l.keyboard.visible && l.field.focused);
    let reference = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
    let key = Point::new(reference.px(22.), l.keyboard.rect().y + reference.px(26.));
    tap(&mut l, key, &t, screen);
    assert_eq!(l.field.value(), "boxesq", "the shared on-screen keyboard retains Down through Tap");
    cx(&t, screen, |cx| {
        l.on_text_input(&TextInput::Clear, cx);
        l.on_text_input(&TextInput::Submit, cx);
    });
    assert_eq!(l.query, "boxes");
    assert!(l.keyboard.visible);
    assert_eq!(l.depth(), 0);
    cx(&t, screen, |cx| {
        l.on_text_input(&TextInput::Clear, cx);
        l.on_text_input(&TextInput::Insert("a draft\nkept whole".into()), cx);
    });
    assert_eq!(l.query, "boxes");
    assert_eq!(l.request, original_request);
    cx(&t, screen, |cx| {
        l.on_text_input(&TextInput::Dismiss, cx);
    });
    assert_eq!(l.field.value(), "boxes");
    assert_eq!(l.rect(&t), frame);
    // A committed edit creates history and disables every original-range action in stable slots.
    submit(&mut l, "nothing", &t, screen);
    wait(&mut l, &t, screen);
    l.place(&t);
    assert_eq!(l.depth(), 1);
    assert!(l.actions.iter().all(|b| !b.rect().is_empty() && !b.enabled));
    for i in 0..4 {
        let at = l.actions[i].rect().center();
        assert!(tap(&mut l, at, &t, screen).is_none());
        assert_eq!(l.query, "nothing");
    }
    tap(&mut l, outside, &t, screen);
    assert_eq!(l.query, "boxes");
    assert!(l.original);
    let events: Vec<_> = (0..4)
        .map(|i| {
            let p = l.actions[i].rect().center();
            tap(&mut l, p, &t, screen)
        })
        .collect();
    assert!(
        matches!(events.as_slice(),[Some(LookupEvent::Highlight),Some(LookupEvent::Note),Some(LookupEvent::Search(q)),Some(LookupEvent::Extend)] if q=="boxes")
    );
    let mark = crate::annotations::Mark::default();
    l.pick_style(&t, mark, true);
    assert!(screen.contains_rect(&l.style_picker().unwrap().rect()));
    let away = l.heading.center();
    tap(&mut l, away, &t, screen);
    assert!(l.style_picker().is_none());
    assert!(matches!(tap(&mut l, outside, &t, screen), Some(LookupEvent::Close)));
    drop(l);
    drop(worker);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_pager_shows_only_for_definitions_longer_than_a_page() {
    let (root, store) = fixture();
    let screen = Rect::new(0, 0, 1272, 1696);
    let t = Theme::for_dpi(300);
    let worker = Rc::new(Worker::new(store, Waker::new(|| {})));
    let mut lookup =
        Lookup::new("boxes", worker.clone(), &t, screen, None, Default::default(), Tabs::offline(Tab::Dictionary));
    wait(&mut lookup, &t, screen);
    let (mut text, mut icons) = (TextRenderer::new(), IconRenderer::default());
    let mut canvas = Canvas::new(screen.w as u32, screen.h as u32);
    let mut draw = |lookup: &mut Lookup| {
        canvas.fill(crate::ui::theme::PAPER);
        lookup.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]));
    };
    draw(&mut lookup);
    assert!(lookup.paged && lookup.pager.visible());
    assert_eq!(lookup.body, lookup.body_paged);
    assert_eq!(lookup.pages.as_ref().unwrap().size(), (lookup.body.w, lookup.body.h));
    // A short entry takes the pager's row for text.
    lookup.state = State::Definition {
        entries: vec![crate::dictionary::Entry { headword: "box".into(), blocks: vec![Block::plain("A container.")] }],
        base_forms: None,
    };
    lookup.pages = None;
    draw(&mut lookup);
    assert!(!lookup.paged && !lookup.pager.visible());
    assert_eq!(lookup.body, lookup.body_full);
    assert!(lookup.body_full.h > lookup.body_paged.h + t.mm(6.0));
    capture(&mut lookup, &t, screen, "one-page");
    // Expanding lays the entry out again at the new size.
    let compact = lookup.body.h;
    lookup.expanded = true;
    draw(&mut lookup);
    assert_eq!(lookup.pages.as_ref().unwrap().size(), (lookup.body.w, lookup.body.h));
    assert!(lookup.body.h > compact + t.mm(30.0));
    capture(&mut lookup, &t, screen, "expanded");
    worker.flush().unwrap();
    drop(lookup);
    drop(worker);
    let _ = fs::remove_dir_all(root);
}
