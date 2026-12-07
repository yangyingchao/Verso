//! Settings → Dictionaries: links to the Dictionaries screen (sets, order
//! and folders) and Get dictionaries.
use crate::screens::dictionaries::Dictionaries;
use crate::screens::get_dictionaries::GetDictionaries;
use crate::screens::{Action, EventCx};
use crate::store::Settings;

use super::model::{Page, Row, RowEvent, RowId, Section};
use super::{Env, PageId};

pub(super) struct LookupPage {
    env: Env,
}

impl LookupPage {
    pub(super) fn new(env: Env) -> Self {
        Self { env }
    }
}

impl Page for LookupPage {
    fn id(&self) -> PageId {
        PageId::Lookup
    }

    fn sections(&self) -> Vec<Section> {
        vec![
            Section::labelled(
                "Dictionaries",
                vec![
                    Row::link("dictionaries", "Dictionaries").sub("StarDict sets, order and folders").keywords(&[
                        "stardict",
                        "lookup",
                        "definitions",
                        "words",
                        "languages",
                    ]),
                    Row::link("get_dictionaries", "Get dictionaries").sub("Free dictionaries to download").keywords(&[
                        "download",
                        "install",
                        "wiktionary",
                        "thesaurus",
                    ]),
                    Row::link("word_forms", "Word forms").keywords(&["hunspell", "stemming", "modules", "languages"]),
                    Row::picker("lookup_position", "Lookup position", vec!["Adaptive", "Fixed"],
                        Some(usize::from(self.env.store.settings().dictionary_at_bottom)))
                        .current_value(position_summary(&self.env.store.settings()))
                        .keywords(&["adaptive", "fixed", "card", "bottom"])
                        .note("Adaptive avoids the selected text. Fixed keeps the card at the bottom in portrait and the right in landscape."),
                ],
            ),
        ]
    }

    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        let env = &self.env;
        match (id, event) {
            ("dictionaries", RowEvent::Tap) => Action::Push(Box::new(Dictionaries::new(
                cx.theme,
                cx.screen,
                env.store.clone(),
                env.waker.clone(),
                None,
            ))),
            ("get_dictionaries", RowEvent::Tap) => {
                Action::Push(Box::new(GetDictionaries::new(cx.theme, cx.screen, env.store.clone(), env.waker.clone())))
            }
            ("word_forms", RowEvent::Tap) => Action::Push(Box::new(Dictionaries::word_forms(
                cx.theme,
                cx.screen,
                env.store.clone(),
                env.waker.clone(),
            ))),
            ("lookup_position", RowEvent::Choose(i @ 0..=1)) => {
                super::save(&env.store, cx, "lookup position", |s| s.dictionary_at_bottom = i == 1);
                Action::None
            }
            _ => Action::None,
        }
    }
}

/// Preserve the existing Boolean and native absent-field default (Fixed).
pub(super) fn position_summary(settings: &Settings) -> &'static str {
    if settings.dictionary_at_bottom { "Fixed" } else { "Adaptive" }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn placement_uses_existing_default_and_preserves_unknown_legacy_values() {
        assert_eq!(position_summary(&Settings::default()), "Fixed");
        for (value, expected) in [(false, "Adaptive"), (true, "Fixed")] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("settings.json");
            std::fs::write(&path, serde_json::json!({"dictionary_at_bottom":value,"future":{"keep":37}}).to_string())
                .unwrap();
            let store = crate::store::Store::at(dir.path().to_owned());
            assert_eq!(position_summary(&store.settings()), expected);
            assert_eq!(
                LookupPage::new(super::super::screen::tests::env(&store))
                    .sections()
                    .iter()
                    .flat_map(|s| &s.rows)
                    .find(|r| r.id == "lookup_position")
                    .unwrap()
                    .current()
                    .as_deref(),
                Some(expected)
            );
            store.update_settings(|s| s.dictionary_at_bottom = !value).unwrap();
            let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            assert_eq!(raw["dictionary_at_bottom"], !value);
            assert_eq!(raw["future"]["keep"], 37);
        }
    }
}
