//! Authoritative JSON used for both admission and edits. Reject ambiguity
//! before Serde's defaults or a last-key-wins map can hide a protocol marker.
use super::BookState;
use anyhow::{Result, ensure};
use serde::{Deserialize, Deserializer, de};
use serde_json::Value;
use std::{io::Read, os::unix::fs::OpenOptionsExt, path::Path};

struct Unique(Value);
impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Json;
        impl<'de> de::Visitor<'de> for Json {
            type Value = Unique;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("JSON with unique object keys")
            }
            fn visit_map<M: de::MapAccess<'de>>(self, mut map: M) -> Result<Unique, M::Error> {
                let mut object = serde_json::Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if object.contains_key(&key) {
                        return Err(de::Error::custom("duplicate stored field"));
                    }
                    object.insert(key, map.next_value::<Unique>()?.0);
                }
                Ok(Unique(Value::Object(object)))
            }
            fn visit_seq<S: de::SeqAccess<'de>>(self, mut seq: S) -> Result<Unique, S::Error> {
                let mut array = Vec::new();
                while let Some(item) = seq.next_element::<Unique>()? {
                    array.push(item.0);
                }
                Ok(Unique(Value::Array(array)))
            }
            fn visit_str<E>(self, s: &str) -> Result<Unique, E> {
                Ok(Unique(s.into()))
            }
            fn visit_bool<E>(self, b: bool) -> Result<Unique, E> {
                Ok(Unique(b.into()))
            }
            fn visit_u64<E>(self, n: u64) -> Result<Unique, E> {
                Ok(Unique(n.into()))
            }
            fn visit_i64<E>(self, n: i64) -> Result<Unique, E> {
                Ok(Unique(n.into()))
            }
            fn visit_f64<E>(self, n: f64) -> Result<Unique, E> {
                Ok(Unique(n.into()))
            }
            fn visit_unit<E>(self) -> Result<Unique, E> {
                Ok(Unique(Value::Null))
            }
        }
        d.deserialize_any(Json)
    }
}

pub(crate) fn read_authority(path: &Path) -> Result<Option<Value>> {
    ensure!(verso_update::identity::writable(path), "Redirected application record");
    let mut file =
        match std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW).open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
    if !file.metadata()?.is_file() {
        return Err(std::io::Error::other("Expected a regular application record").into());
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let raw =
        serde_json::from_slice::<Unique>(&bytes).map_err(|_| anyhow::anyhow!("Invalid or ambiguous stored record"))?.0;
    ensure!(raw.is_object(), "Expected an application record");
    Ok(Some(raw))
}

pub(crate) fn legacy_book(raw: Value) -> Result<BookState> {
    ensure!(raw.get("version").is_none() && raw.get("finish_protocol").is_none(), "unsupported book state schema");
    Ok(serde_json::from_value(raw)?)
}

impl super::Store {
    /// Checked legacy authority and source identity before a physical mutation.
    pub(crate) fn admit_book_mutation(&self, _lock: &mut super::BookWrite, book: &crate::library::Book) -> Result<()> {
        self.book_checked(&book.id)?;
        if book.fingerprint.len() == 64
            && !std::fs::symlink_metadata(&book.path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            crate::library::files::verify_status_source(book)?;
        }
        Ok(())
    }

    pub(crate) fn unlink_admitted(&self, _lock: &super::BookWrite, _id: &str, path: &Path) -> Result<()> {
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        super::acknowledge_removal(path)
    }
}

#[cfg(test)]
mod physical_tests {
    use super::*;
    use crate::{
        library::{Book, LibraryIndex, files},
        store::{Store, position::Status},
    };
    use anyhow::Result;
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use std::{fs, fs::File, path::PathBuf};
    const AT: u64 = 1_797_465_600;
    const ID: &str = "7";
    struct Fixture {
        _dir: tempfile::TempDir,
        store: Store,
        book: Book,
        state: PathBuf,
        stats: PathBuf,
    }
    impl Fixture {
        fn new() -> Result<Self> {
            let dir = tempfile::tempdir()?;
            let store = Store::at(dir.path().join("data"));
            let mut book = crate::library::selection_tests::book(7);
            book.path = dir.path().join("a.epub");
            fs::write(&book.path, b"book")?;
            book.fingerprint = format!("{:x}", Sha256::digest(b"book"));
            book.stamp = crate::library::worker::stamp(&fs::metadata(&book.path)?)?;
            store.save_library(&LibraryIndex { books: vec![book.clone()], ..LibraryIndex::default() })?;
            store.select_home_book(&book);
            let state = store.book_path(ID);
            let stats = store.root().join("stats/books.json");
            crate::store::atomic(&state, &json!({"position":"/p","format":{"nested":[1,true]}}))?;
            Ok(Self { _dir: dir, store, book, state, stats })
        }
        fn state(&self) -> Value {
            read_authority(&self.state).unwrap().unwrap()
        }
    }
    #[test]
    fn legacy_reader_honors_acknowledged_removal_before_checking_missing_source() -> Result<()> {
        use crate::store::position::{Presented, Writer};
        let f = Fixture::new()?;
        let (state, revision) = f.store.open_book_state(ID)?;
        let source = files::ReaderSource::open(&f.book.path)?;
        let writer = Writer::with_source(
            f.store.clone(),
            ID.into(),
            crate::platform::Waker::new(|| {}),
            state.position,
            revision,
            Some((f.book.clone(), source)),
        );
        fs::remove_file(&f.book.path)?;
        f.store.remove_book(ID)?;
        writer.save(Presented {
            position: crate::document::Position("/stale".into()),
            page: 1,
            progress: 1,
            raw_progress: None,
            hidden_sections: None,
            speed: None,
            at: AT,
        })?;
        writer.status(Status::Finished(AT));
        writer.flush()?;
        drop(writer);
        assert!(!f.state.exists() && !f.stats.exists());
        Ok(())
    }

    #[test]
    fn reader_rejects_identical_replacement_before_and_after_first_save() -> Result<()> {
        use crate::store::position::{Presented, Writer};
        for already_saved in [false, true] {
            let f = Fixture::new()?;
            let (saved, revision) = f.store.open_book_state(ID)?;
            let writer = Writer::at_open(
                f.store.clone(),
                ID.into(),
                crate::platform::Waker::new(|| {}),
                saved.position,
                revision,
            );
            let page = |n| Presented {
                position: crate::document::Position(format!("/page-{n}")),
                page: n,
                progress: 5000,
                raw_progress: None,
                hidden_sections: None,
                speed: None,
                at: AT,
            };
            if already_saved {
                writer.save(page(1))?;
                writer.flush()?;
                assert_eq!(f.store.book_checked(ID)?.position, page(1).position);
            }
            let before = fs::read(&f.state)?;
            let stamp = fs::metadata(&f.book.path)?.modified()?;
            let replacement = f.book.path.with_extension("new");
            fs::copy(&f.book.path, &replacement)?;
            File::options().write(true).open(&replacement)?.set_modified(stamp)?;
            fs::rename(replacement, &f.book.path)?;
            writer.save(page(2))?;
            for _ in 0..2 {
                assert!(writer.flush().is_err());
            }
            drop(writer);
            assert_eq!(fs::read(&f.state)?, before);
            fs::remove_file(&f.book.path)?;
            std::os::unix::fs::symlink(&f.state, &f.book.path)?;
            assert!(files::ReaderSource::open(&f.book.path).is_err());
        }
        Ok(())
    }

    #[test]
    fn reader_refuses_same_stamp_replacement_before_first_presented_write() -> Result<()> {
        use crate::store::position::{Presented, Writer};
        let f = Fixture::new()?;
        let stamp = fs::metadata(&f.book.path)?.modified()?;
        fs::write(&f.book.path, b"fake")?;
        File::options().write(true).open(&f.book.path)?.set_modified(stamp)?;
        let initial = f.state();
        let (saved, revision) = f.store.open_book_state(ID)?;
        let writer =
            Writer::at_open(f.store.clone(), ID.into(), crate::platform::Waker::new(|| {}), saved.position, revision);
        writer.save(Presented {
            position: crate::document::Position("/wrong".into()),
            page: 4,
            progress: 5000,
            raw_progress: None,
            hidden_sections: None,
            speed: None,
            at: AT,
        })?;
        assert!(writer.flush().is_err());
        drop(writer);
        assert_eq!(initial, f.state());
        Ok(())
    }
}
