//! Shared fixtures for the Lookup card tests: a store of small dictionaries,
//! taps, waits and captures. The tests are in `tests/`.

use super::*;
use crate::{
    dictionary::{Preference, sets::Preferences},
    gfx::Icon,
    gfx::{Canvas, IconRenderer},
    platform::Waker,
    store::Store,
    ui::gesture::Direction,
};
use std::{
    fs,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

mod basics;
mod card;
mod passage;
mod picking;
mod words;

static NEXT: AtomicU64 = AtomicU64::new(0);

fn fixture() -> (std::path::PathBuf, Store) {
    let root = std::env::temp_dir().join(format!(
        "verso-picker-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let store = Store::at(root.clone());
    store.save_dictionary_folders(&[]).unwrap();
    fs::create_dir_all(store.dictionary_dir()).unwrap();
    for i in 0..14 {
        let name = format!("{i:02}");
        let word = if i == 13 {
            "absent"
        } else if i == 0 {
            "box"
        } else {
            "boxes"
        };
        let definition = format!("Definition {i}. A long definition remains readable across many pages. ").repeat(150);
        let mut idx = word.as_bytes().to_vec();
        idx.push(0);
        idx.extend_from_slice(&0u32.to_be_bytes());
        idx.extend_from_slice(&(definition.len() as u32).to_be_bytes());
        let path = store.dictionary_dir().join(name);
        fs::write(path.with_extension("idx"), &idx).unwrap();
        fs::write(path.with_extension("dict"), definition).unwrap();
        fs::write(path.with_extension("ifo"), format!("StarDict's dict ifo file\nversion=2.4.2\nbookname=Dictionary {i}\nwordcount=1\nidxfilesize={}\nsametypesequence=m\n", idx.len())).unwrap();
    }
    fs::write(store.dictionary_dir().join("broken.ifo"), "broken").unwrap();
    let mut prefs = Preferences::default();
    prefs.sets[0].dictionaries = (0..14).map(|i| Preference { id: format!("{i:02}.ifo"), disabled: false }).collect();
    prefs.sets.push(Set {
        id: "english".into(),
        name: "English".into(),
        languages: vec!["en".into()],
        dictionaries: prefs.sets[0]
            .dictionaries
            .iter()
            .map(|d| Preference { id: d.id.clone(), disabled: d.id != "01.ifo" })
            .collect(),
    });
    fs::write(store.dictionary_preferences(), serde_json::to_vec(&prefs).unwrap()).unwrap();
    (root, store)
}
fn cx<R>(t: &Theme, screen: Rect, f: impl FnOnce(&mut EventCx) -> R) -> R {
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
fn wait(lookup: &mut Lookup, t: &Theme, screen: Rect) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while lookup.pending || !lookup.complete {
        cx(t, screen, |cx| lookup.receive(cx));
        assert!(Instant::now() < deadline, "lookup timed out");
        std::thread::yield_now();
    }
}
fn tap(lookup: &mut Lookup, point: crate::geom::Point, t: &Theme, screen: Rect) -> Option<LookupEvent> {
    cx(t, screen, |cx| {
        lookup.on_gesture(&Gesture::Down(point), cx);
        lookup.on_gesture(&Gesture::Tap(point), cx)
    })
}

fn reply(lookup: &Lookup) -> crate::dictionary::worker::Reply {
    crate::dictionary::worker::Reply {
        id: lookup.request,
        matches: lookup.matches.clone(),
        complete: true,
        preparing: None,
        unprepared: vec![],
        missing: vec![],
        dictionaries: lookup.catalog.clone(),
        sources: lookup.sources.clone(),
        warnings: vec![],
        selected: lookup.selected.clone(),
        sets: lookup.sets.clone(),
        active_set: lookup.active_set.clone(),
        change_error: None,
        word_forms: vec![],
        state: Some(lookup.state.clone()),
        save_error: None,
    }
}

fn capture(lookup: &mut Lookup, t: &Theme, screen: Rect, name: &str) {
    let Some(folder) = std::env::var_os("VERSO_DICTIONARY_CAPTURES") else { return };
    let folder = std::path::PathBuf::from(folder);
    fs::create_dir_all(&folder).unwrap();
    let mut canvas = Canvas::new(screen.w as u32, screen.h as u32);
    canvas.fill(crate::ui::theme::PAPER);
    lookup.draw(&mut DrawCx::new(&mut canvas, &mut TextRenderer::new(), &mut IconRenderer::default(), t, &mut vec![]));
    image::save_buffer(
        folder.join(format!("{}x{}-{name}.png", screen.w, screen.h)),
        canvas.gray_data(),
        screen.w as u32,
        screen.h as u32,
        image::ColorType::L8,
    )
    .unwrap();
}

/// Draws the lookup; returns the refresh hints it asked for.
fn draw_hints(lookup: &mut Lookup, t: &Theme, screen: Rect, text: &mut TextRenderer) -> Vec<crate::platform::Update> {
    let mut canvas = Canvas::new(screen.w as u32, screen.h as u32);
    canvas.fill(crate::ui::theme::PAPER);
    let mut hints = vec![];
    lookup.draw(&mut DrawCx::new(&mut canvas, text, &mut IconRenderer::default(), t, &mut hints));
    hints
}
