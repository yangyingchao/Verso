//! Settings → Display & interface → Dark mode: the switch, refresh presets and the
//! rows they set.
use crate::screens::{Action, EventCx};
use crate::store::{DarkPictures, Settings, Store};

use super::PageId;
use super::model::{Page, Row, RowEvent, RowId, Section};

/// Dark mode's full-refresh intervals (`None` = as in light mode, 0 = never).
const DARK_FLASH_CHOICES: [Option<u32>; 5] = [None, Some(6), Some(12), Some(24), Some(0)];

/// Exact matching keeps unsupported saved cadences visible until explicitly replaced.
fn dark_flash_choice(every: Option<u32>) -> Option<usize> {
    DARK_FLASH_CHOICES.iter().position(|&choice| choice == every)
}

pub(super) fn cadence_summary(every: Option<u32>) -> String {
    match every {
        None => "As light".into(),
        Some(0) => "Never".into(),
        Some(n) => format!("Every {n}"),
    }
}

const DARK_PICTURES: [DarkPictures; 3] = [DarkPictures::NoFlash, DarkPictures::Changed, DarkPictures::Full];

/// The dark mode page's settings, as it shows and changes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DarkSettings {
    page_flash: Option<u32>,
    chapter_flash: bool,
    pictures: DarkPictures,
    /// Set by the presets only: no row of its own.
    full_updates: bool,
}

impl DarkSettings {
    fn of(s: &Settings) -> Self {
        Self {
            page_flash: s.dark_page_flash,
            chapter_flash: s.dark_chapter_flash,
            pictures: s.dark_pictures,
            full_updates: s.dark_full_updates,
        }
    }

    fn apply(self, s: &mut Settings) {
        s.dark_page_flash = self.page_flash;
        s.dark_chapter_flash = self.chapter_flash;
        s.dark_pictures = self.pictures;
        s.dark_full_updates = self.full_updates;
    }

    /// The preset these settings match, if any. Full updates count only
    /// where they change something, with eclipse waveforms.
    fn preset(self, eclipse: bool) -> Option<usize> {
        let key = |s: Self| Self { full_updates: eclipse && s.full_updates, ..s };
        DARK_PRESETS.iter().position(|p| key(p.settings()) == key(self))
    }
}

/// A preset sets every field, full updates included.
struct DarkPreset {
    name: &'static str,
    note: &'static str,
    page_flash: Option<u32>,
    chapter_flash: bool,
    pictures: DarkPictures,
    full_updates: bool,
}

impl DarkPreset {
    fn settings(&self) -> DarkSettings {
        DarkSettings {
            page_flash: self.page_flash,
            chapter_flash: self.chapter_flash,
            pictures: self.pictures,
            full_updates: self.full_updates,
        }
    }
}

const DARK_PRESETS: [DarkPreset; 3] = [
    DarkPreset {
        name: "Fewer flashes",
        note: "No flashes. Ghosting can build up on pages and pictures.",
        page_flash: Some(0),
        chapter_flash: false,
        pictures: DarkPictures::NoFlash,
        full_updates: false,
    },
    DarkPreset {
        name: "Balanced",
        note: "Light-mode cadence; changed picture areas. No chapter flash.",
        page_flash: None,
        chapter_flash: false,
        pictures: DarkPictures::Changed,
        full_updates: false,
    },
    DarkPreset {
        name: "Less ghosting",
        note: "Flashes every 12 pages, at chapter starts and on pictures.",
        page_flash: Some(12),
        chapter_flash: true,
        pictures: DarkPictures::Full,
        full_updates: true,
    },
];
const DARK_CUSTOM_NOTE: &str = "Your own mix. Choose a preset to replace it.";

/// The preset the settings match, or Custom (Interface's row says Off while dark mode is off).
pub(super) fn dark_summary(s: &Settings, eclipse: bool) -> &'static str {
    DarkSettings::of(s).preset(eclipse).map_or("Custom", |i| DARK_PRESETS[i].name)
}

/// Dark mode and how it refreshes the e-ink display: the switch, the preset
/// the rows match (with a note on what it costs), and a row per setting.
pub(super) struct DarkModePage {
    store: Store,
}

impl DarkModePage {
    pub(super) fn new(store: Store) -> Self {
        Self { store }
    }
}

impl Page for DarkModePage {
    fn id(&self) -> PageId {
        PageId::DarkMode
    }

    fn sections(&self) -> Vec<Section> {
        let settings = self.store.settings();
        let dark = DarkSettings::of(&settings);
        let preset = dark.preset(self.store.has_eclipse_waveforms());
        let note = preset.map_or(DARK_CUSTOM_NOTE, |i| DARK_PRESETS[i].note);
        let pictures = DARK_PICTURES.iter().position(|&p| p == dark.pictures).unwrap_or(1);
        vec![Section::new(vec![
            Row::switch("dark_mode", "Use dark mode", settings.dark_mode).keywords(&["night"]),
            Row::picker("preset", "Preset", DARK_PRESETS.map(|p| p.name).to_vec(), preset)
                .current_value(preset.map_or("Custom", |i| DARK_PRESETS[i].name))
                .search("Dark mode preset")
                .note(note)
                .variants(DARK_PRESETS.map(|p| p.note).into_iter().chain([DARK_CUSTOM_NOTE])),
            Row::picker(
                "page_flash",
                "Full refresh",
                vec!["As light", "Every 6", "Every 12", "Every 24", "Never"],
                dark_flash_choice(dark.page_flash),
            )
            .current_value(cadence_summary(dark.page_flash))
            .note(format!("As light follows Screen refresh ({}).", super::display::flash_summary(settings.page_flash)))
            .search("Full refresh in dark mode")
            .keywords(&["ghosting", "flash"]),
            Row::switch("chapter_flash", "Flash chapter starts", dark.chapter_flash)
                .search("Flash chapter starts in dark mode"),
            Row::picker(
                "pictures",
                "Pictures and covers",
                vec!["No flash", "Changed area", "Full flash"],
                Some(pictures),
            )
            .search("Pictures and covers in dark mode")
            .keywords(&["flash", "images"]),
        ])]
    }

    /// The switch sends the app to the other polarity. Of the refresh
    /// settings only a waveform change goes to the platform: the reader
    /// reads the cadence from the settings.
    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        if let ("dark_mode", RowEvent::Switch(on)) = (id, event) {
            let saved = super::save(&self.store, cx, "dark mode", |s| s.dark_mode = on);
            return if saved { Action::DarkMode(on) } else { Action::None };
        }
        let before = self.store.settings();
        let mut dark = DarkSettings::of(&before);
        match (id, event) {
            ("preset", RowEvent::Choose(i)) if i < DARK_PRESETS.len() => dark = DARK_PRESETS[i].settings(),
            ("page_flash", RowEvent::Choose(i)) if i < DARK_FLASH_CHOICES.len() => {
                dark.page_flash = DARK_FLASH_CHOICES[i]
            }
            ("chapter_flash", RowEvent::Switch(on)) => dark.chapter_flash = on,
            ("pictures", RowEvent::Choose(i)) if i < DARK_PICTURES.len() => dark.pictures = DARK_PICTURES[i],
            _ => return Action::None,
        }
        let saved = super::save(&self.store, cx, "dark mode", |s| dark.apply(s));
        let after = self.store.settings().dark_refresh();
        if saved && after != before.dark_refresh() { Action::DarkRefresh(after) } else { Action::None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_own_four_fields_and_matching_observes_eclipse_only() {
        let mut settings = Settings { dark_mode: false, page_flash: 7, ..Settings::default() };
        for (i, preset) in DARK_PRESETS.iter().enumerate() {
            preset.settings().apply(&mut settings);
            assert_eq!(DarkSettings::of(&settings), preset.settings());
            assert_eq!(DarkSettings::of(&settings).preset(true), Some(i));
            assert!(!settings.dark_mode);
            assert_eq!(settings.page_flash, 7, "dark presets never own the light cadence");
        }
        settings.dark_page_flash = Some(19);
        assert_eq!(DarkSettings::of(&settings).preset(true), None);
        assert_eq!(dark_flash_choice(Some(19)), None);
        assert_eq!(cadence_summary(Some(19)), "Every 19");
        let balanced_hidden = Settings { dark_full_updates: true, ..Settings::default() };
        assert_eq!(
            (dark_summary(&balanced_hidden, false), dark_summary(&balanced_hidden, true)),
            ("Balanced", "Custom")
        );
    }

    #[test]
    fn page_events_apply_presets_preserve_manual_values_and_retain_failed_intent() {
        use super::super::screen::tests::with_cx;
        use crate::geom::Rect;
        use crate::ui::theme::Theme;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data")).with_eclipse_waveforms(true);
        store
            .update_settings(|s| {
                s.dark_page_flash = Some(19);
                s.dark_full_updates = true;
                s.page_flash = 7;
            })
            .unwrap();
        let mut page = DarkModePage::new(store.clone());
        let t = Theme::for_dpi(167);
        let screen = Rect::new(0, 0, 600, 800);
        with_cx(&t, screen, &mut false, |cx| {
            assert!(matches!(page.on_row("dark_mode", RowEvent::Switch(true), cx), Action::DarkMode(true)));
            page.on_row("chapter_flash", RowEvent::Switch(true), cx);
            assert_eq!((store.settings().dark_page_flash, store.settings().dark_full_updates), (Some(19), true));
            assert_eq!(
                page.sections()
                    .iter()
                    .flat_map(|s| &s.rows)
                    .find(|r| r.id == "page_flash")
                    .unwrap()
                    .current()
                    .as_deref(),
                Some("Every 19")
            );
            for (i, preset) in DARK_PRESETS.iter().enumerate() {
                page.on_row("preset", RowEvent::Choose(i), cx);
                assert_eq!(DarkSettings::of(&store.settings()), preset.settings());
                assert_eq!(store.settings().page_flash, 7);
            }
            page.on_row("page_flash", RowEvent::Choose(1), cx);
            page.on_row("pictures", RowEvent::Choose(0), cx);
            assert!(store.settings().dark_full_updates, "manual edits do not own the hidden field");
            assert_eq!(page.sections()[0].rows[1].current().as_deref(), Some("Custom"));
            assert!(matches!(page.on_row("dark_mode", RowEvent::Switch(false), cx), Action::DarkMode(false)));
        });
        let before = store.settings();
        let path = dir.path().join("data/settings.json");
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir_all(path.join("blocked")).unwrap();
        let toast = with_cx(&t, screen, &mut false, |cx| {
            assert!(matches!(page.on_row("preset", RowEvent::Choose(0), cx), Action::None));
        });
        assert_eq!(toast.as_deref(), Some("Couldn't save dark mode"));
        assert_eq!(DarkSettings::of(&store.settings()), DarkSettings::of(&before));
        assert!(!store.settings().dark_mode);
        assert_eq!(page.sections()[0].rows[1].current().as_deref(), Some("Custom"));
    }
}
