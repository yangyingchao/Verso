//! One book's highlights, page bookmarks and notes as JSON, written to the
//! device's documents folder. Exporting reads a snapshot and never changes
//! annotations.
use super::{Annotation, Kind};
use crate::store::{Store, atomic_bytes};
use anyhow::{Context, Result, ensure};
use std::path::PathBuf;

/// What the I/O thread needs to write one book's export. `records` are in
/// reading order (unresolved entries last, in saved order); `pages` holds
/// each one's page in the current layout, None when unresolved, and `total`
/// that layout's page count. A page only means something for the layout at
/// export time, so it is always written with the total.
#[derive(Clone, Debug)]
pub struct Export {
    pub title: String,
    pub author: String,
    pub records: Vec<Annotation>,
    pub pages: Vec<Option<usize>>,
    pub total: usize,
}

pub fn json(export: &Export, exported: &str) -> String {
    use serde_json::{Map, Value};
        let entries: Vec<Value> = export
            .records
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let mut entry = Map::new();
                if a.kind == Kind::Bookmark {
                    entry.insert("kind".into(), "bookmark".into());
                } else {
                    let drawer = match a.style {
                        super::Style::Highlight => "lighten",
                        super::Style::Underline => "underscore",
                        super::Style::Strikethrough => "strikeout",
                    };
                    entry.insert("drawer".into(), drawer.into());
                    entry.insert("color".into(), a.color.name().to_ascii_lowercase().into());
                }
                if let Some(page) = export.pages.get(i).copied().flatten() {
                    entry.insert("page".into(), ((page + 1) as u64).into());
                }
                if !a.chapter.is_empty() {
                    entry.insert("chapter".into(), a.chapter.clone().into());
                }
                let time = super::created_local(&a.created);
                if !time.is_empty() {
                    entry.insert("time".into(), time.into());
                }
                entry.insert("text".into(), a.quotation.clone().into());
                if let Some(note) = a.note.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                    entry.insert("note".into(), note.into());
                }
                Value::Object(entry)
            })
            .collect();
        let mut doc = Map::new();
        doc.insert("title".into(), one_line(&export.title).into());
        doc.insert("author".into(), one_line(&export.author).into());
        doc.insert("exported".into(), exported.into());
        if export.total > 0 {
            doc.insert("number_of_pages".into(), (export.total as u64).into());
        }
        doc.insert("entries".into(), Value::Array(entries));
        let mut out = serde_json::to_string_pretty(&Value::Object(doc)).unwrap_or_default();
        out.push('\n');
    out
}

/// A stable, FAT-safe file name: the title plus the full book identity, so the
/// same book overwrites its previous export and two same-titled books don't.
pub fn file_name(title: &str, book: &str) -> String {
    let mut name: String =
        one_line(title).chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    name = name.trim_matches(|c: char| c == '.' || c.is_whitespace()).to_owned();
    if let Some((i, _)) = name.char_indices().nth(80) {
        name.truncate(i);
        name = name.trim_end().to_owned();
    }
    // Duplicate copies share the first 16 hex digits; their path-derived
    // disambiguator follows a dash. Keep it and any annotation-id suffix.
    let id: String = book.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    let suffix = format!(" ({id}).json");
    // FAT filenames are limited to 255 bytes, including the identity suffix.
    while name.len() > 255usize.saturating_sub(suffix.len()) {
        name.pop();
    }
    name = name.trim_end().to_owned();
    if name.is_empty() {
        name = "Untitled".into();
    }
    format!("{name}{suffix}")
}

/// Writes atomically (temp file, fsync, rename) and returns the destination.
pub fn write(store: &Store, book: &str, export: &Export) -> Result<PathBuf> {
    ensure!(!export.records.is_empty(), "this book has no highlights or bookmarks to export");
    let path = store.export_dir().join(file_name(&export.title, book));
    atomic_bytes(&path, json(export, &super::exported_now()).as_bytes())
        .with_context(|| format!("couldn't write {}", path.display()))?;
    Ok(path)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
#[cfg(test)]
mod tests {
    use super::*;
    fn export() -> Export {
        let mut first = super::super::tests::record("first");
        first.quotation = "Первая строка\n\nsecond paragraph".into();
        first.chapter = "Глава 1".into();
        first.note = Some("  My *note*  ".into());
        let mut second = super::super::tests::record("second");
        second.note = None;
        second.chapter = "Глава 1".into();
        let mut third = super::super::tests::record("third");
        third.chapter = String::new();
        third.note = Some(" ".into());
        Export {
            title: "Война и мир".into(),
            author: "Лев Толстой".into(),
            records: vec![first, second, third],
            pages: vec![Some(2), Some(4), None],
            total: 412,
        }
    }
    #[test]
    fn json_has_title_author_entries_pages_notes_and_styles() {
        let mut e = export();
        e.records[0].created = "2026-11-14 23:08:00 UTC".into();
        e.records[1].created.clear();
        e.records[1].style = crate::annotations::Style::Underline;
        e.records[1].color = crate::annotations::Color::Blue;
        let doc: serde_json::Value = serde_json::from_str(&json(&e, "2026-11-15 12:00:00")).unwrap();
        assert_eq!(doc["title"], "Война и мир");
        assert_eq!(doc["author"], "Лев Толстой");
        assert_eq!(doc["exported"], "2026-11-15 12:00:00");
        assert_eq!(doc["number_of_pages"], 412);
        let entries = doc["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0]["drawer"], "lighten");
        assert_eq!(entries[0]["color"], "yellow");
        assert_eq!(entries[0]["page"], 3);
        assert_eq!(entries[0]["chapter"], "Глава 1");
        assert_eq!(entries[0]["note"], "My *note*");
        assert_eq!(entries[0]["text"], "Первая строка\n\nsecond paragraph");
        let time = entries[0]["time"].as_str().unwrap();
        assert!(!time.contains("23:08:00 UTC"), "UTC timestamps convert to local time: {time}");
        assert_eq!(entries[1]["drawer"], "underscore");
        assert_eq!(entries[1]["color"], "blue");
        assert_eq!(entries[1]["page"], 5);
        assert!(entries[1].get("note").is_none());
        assert!(entries[1].get("time").is_none());
        assert!(entries[2].get("page").is_none(), "an unresolved highlight has no page");
        assert!(entries[2].get("chapter").is_none(), "an empty chapter is left out");
        assert!(entries[2].get("note").is_none(), "blank notes are left out");
    }
    #[test]
    fn json_marks_bookmarks_and_omits_their_drawer() {
        let mut e = export();
        e.records[1].kind = Kind::Bookmark;
        e.records[1].quotation = "It was a bright cold day".into();
        let doc: serde_json::Value = serde_json::from_str(&json(&e, "2026-11-15 12:00:00")).unwrap();
        let entries = doc["entries"].as_array().unwrap();
        assert_eq!(entries[1]["kind"], "bookmark");
        assert!(entries[1].get("drawer").is_none() && entries[1].get("color").is_none());
        assert_eq!(entries[1]["text"], "It was a bright cold day");
        assert!(entries[0].get("kind").is_none());
    }
    #[test]
    fn file_names_are_fat_safe_stable_and_distinct() {
        assert_eq!(file_name("A: B/C?", "0123456789abcdef"), "A_ B_C_ (0123456789abcdef).json");
        assert_eq!(file_name(" .. ", "x"), "Untitled (x).json");
        assert_ne!(file_name("Same", "aaaaaaaa"), file_name("Same", "bbbbbbbb"));
        let copy_a = "0123456789abcdef-1111111111111111";
        let copy_b = "0123456789abcdef-2222222222222222";
        assert_ne!(file_name("Same", copy_a), file_name("Same", copy_b));
        assert_ne!(file_name("Same", copy_a), file_name("Same", &format!("{copy_a}-n1")));
        let long = file_name(&"Ж".repeat(200), "id");
        assert_eq!(long.chars().count(), 80 + " (id).json".len());
        let long_cjk = file_name(&"漢".repeat(80), copy_a);
        assert!(long_cjk.len() <= 255);
    }
    #[test]
    fn duplicate_book_exports_keep_both_files() -> Result<()> {
        let root = std::env::temp_dir().join(format!("verso-export-copies-{}", std::process::id()));
        let store = Store::at(root.clone());
        let first = export();
        let mut second = export();
        second.records[0].note = Some("from the second copy".into());
        let path_a = write(&store, "0123456789abcdef-1111111111111111", &first)?;
        let path_b = write(&store, "0123456789abcdef-2222222222222222", &second)?;
        assert_ne!(path_a, path_b);
        assert!(!std::fs::read_to_string(&path_a)?.contains("from the second copy"));
        assert!(std::fs::read_to_string(&path_b)?.contains("from the second copy"));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn failed_export_reports_an_error_and_leaves_annotations_alone() -> Result<()> {
        let root = std::env::temp_dir().join(format!("verso-export-{}", std::process::id()));
        let store = Store::at(root.clone());
        let mut c = super::super::Collection::load(&store, "book")?;
        c.add(super::super::tests::record("first"));
        c.commit(&store, "book")?;
        let before = std::fs::read(store.annotation_dir().join("book-book.json"))?;
        // A file where the export folder should be makes the write fail.
        std::fs::write(store.export_dir(), b"not a folder")?;
        assert!(write(&store, "book", &export()).is_err());
        assert_eq!(std::fs::read(store.annotation_dir().join("book-book.json"))?, before);
        std::fs::remove_file(store.export_dir())?;
        let path = write(&store, "book", &export())?;
        assert!(path.starts_with(store.export_dir()));
        assert!(std::fs::read_to_string(&path)?.contains("Лев Толстой"));
        assert!(write(&store, "book", &Export { records: vec![], ..export() }).is_err());
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
