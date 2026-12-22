//! The page's rules as pure functions: search, order, row state and the
//! large-download warning.
use std::sync::Arc;

use verso_update::{CATALOG_FORMAT, Catalog, Languages, Pack};

use super::*;
use crate::dictionary::downloads::{Installed, Job, Status, Step};

pub(crate) fn pack(id: &str, from: &str, to: &str, download: u64) -> Pack {
    Pack {
        id: id.into(),
        version: "v1".into(),
        name: format!("{id} pack"),
        description: "Words with senses and examples.".into(),
        kind: if id.contains("thesaurus") { "thesaurus" } else { "dictionary" }.into(),
        languages: Languages { from: from.into(), to: to.into() },
        variant: "full".into(),
        download,
        unpacked: download * 3,
        sha256: "0".repeat(64),
        archive: format!("{id}-0000000000000000.tar.gz"),
        index_format: 2,
        licence: "CC BY-SA 4.0".into(),
        attribution: "From the English Wiktionary, by its contributors, extracted with Wiktextract (kaikki.org)."
            .into(),
        source_url: "https://en.wiktionary.org/".into(),
        min_app: "0.1.0".parse().unwrap(),
    }
}

fn ids(packs: &[Pack], items: &[Item]) -> Vec<String> {
    items
        .iter()
        .map(|item| match item {
            Item::Heading(h) => format!("# {h}"),
            Item::Pack(i) => packs[*i].id.clone(),
        })
        .collect()
}

fn catalog() -> Vec<Pack> {
    vec![
        pack("en-thesaurus", "en", "en", 10_000_000),
        pack("en-wiktionary", "en", "en", 150_000_000),
        pack("de-en", "de", "en", 20_000_000),
        pack("de", "de", "de", 30_000_000),
        pack("fr-en", "fr", "en", 15_000_000),
        pack("ru-en", "ru", "en", 12_000_000),
    ]
}

/// English and native language names find a language's packs, with or
/// without accents and in any case; a pair code only that pair; every
/// word typed must match.
#[test]
fn search_matches_english_and_native_names_and_pair_codes() {
    let packs = catalog();
    let found = |query| ids(&packs, &arrange(&packs, &[], query));
    assert_eq!(found("German"), ["de", "de-en"]);
    assert_eq!(found("deutsch"), ["de", "de-en"]);
    assert_eq!(found("FRANCAIS"), ["fr-en"]);
    assert_eq!(found("français"), ["fr-en"]);
    assert_eq!(found("русский"), ["ru-en"]);
    assert_eq!(found("de-en"), ["de-en"]);
    assert_eq!(found("german english"), ["de-en"]);
    assert_eq!(found("thesaurus"), ["en-thesaurus"]);
    assert!(found("klingon").is_empty());
    assert_eq!(found("  ").len(), packs.len());
}

/// Packs for the books' languages come first, most books first, under a
/// heading; the others follow A–Z by language, a language's own
/// dictionaries before its translations. No books, no headings.
#[test]
fn book_languages_come_first() {
    let packs = catalog();
    let order = |books: &[&str], query| {
        let books: Vec<String> = books.iter().map(|s| s.to_string()).collect();
        ids(&packs, &arrange(&packs, &books, query))
    };
    assert_eq!(order(&[], ""), ["en-thesaurus", "en-wiktionary", "fr-en", "de", "de-en", "ru-en"]);
    assert_eq!(
        order(&["ru", "de", "ja"], ""),
        [
            "# In your books’ languages",
            "ru-en",
            "de",
            "de-en",
            "# Other languages",
            "en-thesaurus",
            "en-wiktionary",
            "fr-en"
        ]
    );
    assert_eq!(
        order(&["ru", "de"], "english"),
        ["# In your books’ languages", "ru-en", "de-en", "# Other languages", "en-thesaurus", "en-wiktionary", "fr-en"]
    );
    assert_eq!(order(&["ja"], "german"), ["de", "de-en"]);
}

/// The sheet warns from 100 MB on, with both sizes.
#[test]
fn the_large_warning_starts_at_100_mb() {
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let message = |download| {
        PackSheet::new(&t, screen, pack("en", "en", "en", download), RowState::Available, None, false).message
    };
    assert!(!is_large(&pack("en", "en", "en", LARGE - 1)) && is_large(&pack("en", "en", "en", LARGE)));
    assert!(!message(LARGE - 1).contains("large download"));
    assert!(message(LARGE).contains("A large download: 100.0 MB, and 300.0 MB once installed"));
}

/// A row's state comes from the catalog, `installed.json` and the
/// queue: a different catalog version is an update, an installed pack the
/// catalog dropped stays listed (to remove it), and a running job shows
/// its step.
#[test]
fn row_state_follows_the_catalog_and_installed_packs() {
    let mut catalog = catalog();
    catalog[2].version = "v2".into();
    let installed = vec![pack("de-en", "de", "en", 1), pack("fr-en", "fr", "en", 1), pack("la-en", "la", "en", 1)];
    let status = Status {
        catalog: Some(Arc::new(Catalog { format: CATALOG_FORMAT, generated: "2026-12-02".into(), packs: catalog })),
        installed: Installed { packs: installed, ..Installed::default() },
        working: Some(("ru-en".into(), Step::Downloading { done: 40, total: 100 })),
        queued: vec![Job::Install("de".into())],
        ..Status::default()
    };
    let packs = packs(&status);
    let state = |id: &str| {
        let offered = status.catalog.as_ref().unwrap().pack(id);
        let state = row_state(id, offered, &status);
        (state.clone(), state_label(&state))
    };
    assert_eq!(state("en-wiktionary"), (RowState::Available, None));
    assert_eq!(state("de-en"), (RowState::Update, Some("Update".into())));
    assert_eq!(state("fr-en"), (RowState::Installed, Some("Installed".into())));
    assert_eq!(state("de"), (RowState::Waiting, Some("Waiting".into())));
    let downloading = RowState::Working(Step::Downloading { done: 40, total: 100 });
    assert_eq!(state("ru-en"), (downloading, Some("Downloading 40%".into())));
    assert!(packs.iter().any(|p| p.id == "la-en"), "installed, no longer offered");
    assert_eq!(state("la-en").0, RowState::Installed);
}

#[test]
fn details_revalidate_the_actual_language_owner_before_install_and_disclose_changes() {
    use crate::dictionary::sets::{Edit, Preferences};
    let mut preferences = Preferences::default();
    preferences.edit(Edit::Rename { set: DEFAULT.into(), name: "Fallback".into() }).unwrap();
    preferences.edit(Edit::Create { id: "english".into(), name: "English".into() }).unwrap();
    let t = Theme::for_dpi(167);
    let screen = Rect::new(0, 0, 360, 480);
    let mut details = PackSheet::new(&t, screen, pack("en", "en", "en", 1), RowState::Available, None, false);
    (details.destination_id, details.destination_name) = destination(&preferences.sets, "en");
    assert_eq!(details.destination_name, "Fallback");
    preferences.edit(Edit::Languages { set: "english".into(), languages: vec!["en".into()] }).unwrap();
    assert!(details.review_destination(&preferences.sets));
    assert_eq!(details.destination_name, "English");
    assert!(details.notice.as_ref().unwrap().contains("Destination changed"));
    assert!(
        !details.review_destination(&preferences.sets),
        "a repeated action can proceed only after the new disclosure"
    );
    let adapted = shell::theme(&t, screen);
    details.measure(&adapted, &mut crate::gfx::TextRenderer::new());
    assert!(
        details.destination_rect.bottom() <= details.buttons[0].0.rect().y,
        "destination stays visible beside the action, on every metadata page"
    );
}

#[test]
fn pack_details_preserve_compatibility_refusals_and_phase_dependent_stop() {
    let t = Theme::for_dpi(167);
    let screen = Rect::new(0, 0, 360, 480);
    for state in [RowState::Available, RowState::Update] {
        let details = PackSheet::new(&t, screen, pack("future", "en", "en", 1), state, None, true);
        assert!(details.buttons.iter().all(|(_, choice)| *choice != Choice::Install));
        assert!(details.message.contains("needs Verso"));
    }
    for (state, stoppable) in [
        (RowState::Waiting, true),
        (RowState::Working(Step::Preparing), true),
        (RowState::Working(Step::Downloading { done: 0, total: 1 }), true),
        (RowState::Working(Step::Unpacking), true),
        (RowState::Working(Step::Installing), false),
        (RowState::Working(Step::Removing), false),
    ] {
        let mut details = PackSheet::new(&t, screen, pack("en", "en", "en", 1), state, None, false);
        assert_eq!(details.buttons.iter().any(|(_, choice)| *choice == Choice::Stop), stoppable);
        // Back returns to the pack list. Close leaves Settings. Stop remains phase-dependent.
        let mut cx = EventCx {
            theme: &t,
            screen,
            now: Instant::now(),
            toast: &mut None,
            forced: &mut vec![],
            needs_redraw: &mut false,
            swipe: &mut None,
            battery: None,
            dark: false,
        };
        for (x, expected) in [(32, Choice::Close), (screen.right() - 28, Choice::CloseSettings)] {
            let point = crate::geom::Point::new(x, 22);
            assert_eq!(details.on_gesture(&Gesture::Down(point), &mut cx, Default::default()), None);
            assert_eq!(details.on_gesture(&Gesture::Tap(point), &mut cx, Default::default()), Some(expected));
        }
    }
}

/// Verified fixture rendering exercises the production screen without enabling its service gate.
/// These are catalog metadata renders, not online fetch/install or physical-device acceptance.
#[cfg(feature = "desktop")]
#[test]
fn signed_catalog_fixture_renders_native_catalog_and_pack_with_truthful_service_gate() {
    use crate::dictionary::sets::Edit;
    use crate::gfx::{Canvas, IconRenderer, TextRenderer, save_gray_png};
    use std::time::{Duration, Instant};
    let bytes = include_bytes!("../../../../verso-update/testdata/catalog.json");
    let signature = include_str!("../../../../verso-update/testdata/catalog.json.minisig");
    let key = include_str!("../../../../verso-update/testdata/catalog.pub");
    let verified =
        verso_update::verify_catalog(bytes, signature, &[key]).expect("fixture signature and catalog validation");
    assert_eq!(verified.packs.len(), 3);
    let mut tampered = bytes.to_vec();
    tampered[0] = b'[';
    assert!(verso_update::verify_catalog(&tampered, signature, &[key]).is_err());
    // The exact native build gate remains disabled, including URL/key overrides.
    const { assert!(!verso_update::identity::NETWORK_UPDATES, "this fixture must not start production network jobs") };
    let root = tempfile::tempdir().unwrap();
    let store = Store::at(root.path().to_path_buf());
    store.save_dictionary_folders(&[]).unwrap();
    let t = Theme::for_dpi(167);
    let screen = Rect::new(0, 0, 720, 960);
    let mut page = GetDictionaries::new(&t, screen, store, Waker::new(|| {}));
    assert!(!page.downloads.available());
    assert!(page.note_text().contains("unavailable in this development build"));
    assert!(!page.note_text().contains("ready at once"));
    assert!(page.downloads.status().catalog.is_none() && page.downloads.status().queued.is_empty());
    page.worker.edit(Edit::Create { id: "english".into(), name: "English".into() });
    page.worker.edit(Edit::Languages { set: "english".into(), languages: vec!["en".into()] });
    page.worker.flush().unwrap();
    page.request = page.worker.catalog(false);
    fn with_event<R>(t: &Theme, screen: Rect, f: impl FnOnce(&mut EventCx) -> R) -> R {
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
    let due = Instant::now() + Duration::from_secs(5);
    while page.sets.iter().all(|s| s.id != "english") || page.counting.is_some() {
        with_event(&t, screen, |cx| page.on_background(cx));
        assert!(Instant::now() < due, "native preference/catalog context timed out");
        std::thread::yield_now();
    }
    // Test-only state injection after signature verification; no production bypass or service mutation.
    page.status.catalog = Some(Arc::new(verified.clone()));
    page.packs = packs(&page.status);
    page.items = arrange(&page.packs, &page.book_languages, &page.query);
    page.place(&t);
    let mut text = TextRenderer::new();
    let mut icons = IconRenderer::default();
    let mut catalog_canvas = Canvas::new(screen.w as u32, screen.h as u32);
    page.draw(&mut DrawCx::new(&mut catalog_canvas, &mut text, &mut icons, &t, &mut vec![]));
    assert!(!page.fit_error);
    assert_eq!(page.list.rows.len(), 3);
    assert!(verified.packs.iter().all(|p| page.list.rows.iter().any(|r| r.label == p.name)));
    let catalog_state = page.capture_state();
    let catalog_pixels = catalog_canvas.gray_data().to_vec();
    assert_eq!(catalog_state["service_available"], false);
    let chosen = verified.pack("en-wordnet").unwrap();
    let index = page.items.iter().position(|item| matches!(item,Item::Pack(i)if page.packs[*i].id==chosen.id)).unwrap();
    let target = page.list.visible().find(|(i, _)| *i == index).unwrap().1.center();
    with_event(&t, screen, |cx| page.on_gesture(Gesture::Down(target), cx));
    // A production presentation between Down/Tap preserves the actual catalog row owner.
    catalog_canvas = Canvas::new(screen.w as u32, screen.h as u32);
    page.draw(&mut DrawCx::new(&mut catalog_canvas, &mut text, &mut icons, &t, &mut vec![]));
    with_event(&t, screen, |cx| page.on_gesture(Gesture::Tap(target), cx));
    let mut pack_canvas = Canvas::new(screen.w as u32, screen.h as u32);
    page.draw(&mut DrawCx::new(&mut pack_canvas, &mut text, &mut icons, &t, &mut vec![]));
    let details = page.sheet.as_ref().unwrap();
    assert!(!details.fit_error);
    assert_eq!(details.pack, *chosen);
    assert_eq!(details.destination_name, "English");
    assert!(details.message.contains(&chosen.description));
    assert!(details.credits.contains(&chosen.source_url));
    assert!(details.rows.rows.iter().any(|row| row.label == "Version" && row.sub.as_deref() == Some(&chosen.version)));
    assert!(details.rows.rows.iter().any(|row| row.label == "Compatibility"
        && row.sub.as_ref().is_some_and(|text| text.contains(&chosen.min_app.to_string()))));
    assert!(
        details
            .buttons
            .iter()
            .filter(|(_, choice)| matches!(choice, Choice::Install | Choice::Remove | Choice::Stop))
            .all(|(b, _)| !b.enabled)
    );
    assert!(page.downloads.status().queued.is_empty() && page.downloads.status().installed.packs.is_empty());
    if let Some(output) = std::env::var_os("VERSO_I48D_EVIDENCE") {
        let output = std::path::PathBuf::from(output);
        std::fs::create_dir_all(&output).unwrap();
        save_gray_png(&output.join("catalog.png"), screen.w as u32, screen.h as u32, &catalog_pixels).unwrap();
        save_gray_png(&output.join("pack.png"), screen.w as u32, screen.h as u32, pack_canvas.gray_data()).unwrap();
        let pack_state = page.capture_state();
        let wide_screen = Rect::new(0, 0, 960, 720);
        page.screen = wide_screen;
        page.sheet = Some(page.pack_sheet(chosen.clone(), &t));
        let mut wide_canvas = Canvas::new(wide_screen.w as u32, wide_screen.h as u32);
        page.draw(&mut DrawCx::new(&mut wide_canvas, &mut text, &mut icons, &t, &mut vec![]));
        let details = page.sheet.as_mut().unwrap();
        assert!(!details.fit_error);
        let license = details.rows.rows.iter().position(|r| r.label == "License & source").unwrap();
        details.rows.page = details.rows.page_of_index(license);
        wide_canvas = Canvas::new(wide_screen.w as u32, wide_screen.h as u32);
        page.draw(&mut DrawCx::new(&mut wide_canvas, &mut text, &mut icons, &t, &mut vec![]));
        save_gray_png(
            &output.join("pack-wide.png"),
            wide_screen.w as u32,
            wide_screen.h as u32,
            wide_canvas.gray_data(),
        )
        .unwrap();
        let wide_state = page.capture_state();
        let receipt = serde_json::json!({"evidence_kind":"signature-verified native fixture render","catalog_source":"crates/verso-update/testdata/catalog.json","catalog_sha256":verso_update::sha256_hex(bytes),"signature_verified":true,"native_service_available":page.downloads.available(),"fixture_pack_count":verified.packs.len(),"queued_jobs":0,"installs_performed":0,"online_acceptance":false,"physical_acceptance":false,"catalog":catalog_state,"pack":pack_state,"pack_wide":wide_state});
        std::fs::write(output.join("verified-catalog-receipt.json"), serde_json::to_vec_pretty(&receipt).unwrap())
            .unwrap();
    }
}

/// Presentation reuse must not replace dictionary search or steal its Clear target.
#[test]
fn catalog_search_keeps_dictionary_semantics_and_independent_clear_with_keyboard() {
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    for screen in [Rect::new(0, 0, 360, 480), Rect::new(0, 0, 480, 360)] {
        let root = tempfile::tempdir().unwrap();
        let store = Store::at(root.path().join("data"));
        let base = Theme::for_dpi(167);
        let t = shell::theme(&base, screen);
        let mut page = GetDictionaries::new(&base, screen, store, Waker::new(|| {}));
        page.counting = None;
        page.packs = catalog();
        page.items = arrange(&page.packs, &[], "");
        page.place(&base);
        let mut text = TextRenderer::new();
        let draw = |p: &mut GetDictionaries, text: &mut TextRenderer| {
            p.draw(&mut DrawCx::new(
                &mut Canvas::new(screen.w as u32, screen.h as u32),
                text,
                &mut IconRenderer::default(),
                &base,
                &mut vec![],
            ))
        };
        draw(&mut page, &mut text);
        assert!(!page.fit_error && !page.keyboard.visible);
        let event = |p: &mut GetDictionaries, g| {
            let mut cx = EventCx {
                theme: &base,
                screen,
                now: Instant::now(),
                toast: &mut None,
                forced: &mut vec![],
                needs_redraw: &mut false,
                swipe: &mut None,
                battery: None,
                dark: false,
            };
            p.on_gesture(g, &mut cx)
        };
        let field = page.field.rect().center();
        event(&mut page, Gesture::Down(field));
        event(&mut page, Gesture::Tap(field));
        assert!(page.field.focused && page.keyboard.visible);
        for query in ["de-en", "zzzz-no-result"] {
            page.field.set_value(query);
            page.apply(&base);
            draw(&mut page, &mut text);
            assert!(!page.fit_error);
            assert_eq!(
                page.items.iter().filter(|i| matches!(i, Item::Pack(_))).count(),
                if query == "de-en" { 1 } else { 0 }
            );
            assert!(page.field.rect().right() <= page.clear.rect().x);
            assert_eq!(page.clear.rect().w, t.px(44.));
            let clear = page.clear.rect().center();
            event(&mut page, Gesture::Down(clear));
            draw(&mut page, &mut text);
            event(&mut page, Gesture::Tap(clear));
            assert!(page.query.is_empty() && page.field.value().is_empty());
            assert!(page.field.focused && page.keyboard.visible);
            assert_eq!(page.items.iter().filter(|i| matches!(i, Item::Pack(_))).count(), 6);
        }
    }
}

/// Long narrative/metadata uses measured pages, preserving every byte and target.
#[test]
fn editorial_pack_records_fit_short_long_and_unknown_metadata_with_alternative_font() {
    use crate::gfx::TextRenderer;
    for serif in [false, true] {
        for screen in [Rect::new(0, 0, 360, 480), Rect::new(0, 0, 480, 360)] {
            let base = Theme::for_dpi(167);
            let t = shell::theme(&base, screen);
            let mut text = TextRenderer::new();
            if serif {
                assert!(text.set_ui_font(Some((
                    "Literata",
                    &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Literata-Regular.ttf")
                ))));
            }
            for long in [false, true] {
                let mut pack = pack("en", "en", "en", 1);
                if long {
                    pack.name="The complete historical dictionary of English usage and pronunciation with regional and literary supplements".into();
                    pack.description =
                        "Complete definitions with carefully attributed examples, pronunciation and usage notes. "
                            .repeat(35);
                    pack.licence.clear();
                    pack.source_url.clear();
                    pack.version.clear();
                    pack.download = 0;
                    pack.unpacked = 0;
                    pack.attribution =
                        "Attribution for the original dictionary contributors and subsequent editors. ".repeat(12);
                }
                let mut details = PackSheet::new(&base, screen, pack, RowState::Update, None, false);
                details.measure(&t, &mut text);
                assert!(!details.fit_error, "long={long}, serif={serif}, screen={screen:?}");
                let description = details
                    .rows
                    .rows
                    .iter()
                    .zip(&details.record_kinds)
                    .filter(|(_, k)| matches!(k, RecordKind::Description))
                    .filter_map(|(r, _)| r.sub.as_deref())
                    .collect::<String>();
                assert_eq!(description, details.message.trim());
                if long {
                    assert!(details.rows.page_count() > 2);
                    assert!(details.rows.rows.iter().any(|r| r.sub.as_deref() == Some("Not provided")));
                }
                for page in 0..details.rows.page_count() {
                    details.rows.page = page;
                    for (i, rect) in details.rows.visible() {
                        assert!(details.rows.body_rect().contains_rect(&rect));
                        for (value, style, r, _) in details.record_parts(i, rect, &t, &mut text) {
                            assert!(rect.contains_rect(&r));
                            assert!(text.measure(value, style, Some(r.w as f32)).1.ceil() as i32 <= r.h);
                        }
                    }
                }
                for (button, _) in &details.buttons {
                    assert_eq!(button.hit_rect().h, t.px(44.));
                    assert_eq!(button.rect().h, t.px(38.));
                }
                assert!(details.buttons[0].0.hit_rect().right() < details.buttons[1].0.hit_rect().x);
            }
        }
    }
}
