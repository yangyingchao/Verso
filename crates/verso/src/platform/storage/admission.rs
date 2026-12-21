//! Kernel-owned namespace exclusion. Never unlink the lock inode: a stale file
//! is harmless, while unlink/recreate could admit two owners of different inodes.
use anyhow::{Context, Result, ensure};
use std::fs::{File, OpenOptions};
use std::path::Path;

pub struct WriterAdmission {
    file: File,
    direct: bool,
}

impl Drop for WriterAdmission {
    fn drop(&mut self) {
        // A transient fork may retain a duplicate until exec. End a direct
        // owner's lease explicitly after shutdown or refused admission.
        // Unlocking an inherited description would also unlock the launcher.
        if self.direct {
            let _ = self.file.unlock();
        }
    }
}
impl WriterAdmission {
    pub fn acquire(root: &Path) -> Result<Self> {
        Self::open(root, None)
    }

    /// The trusted launcher keeps fd 9 open across preflight, slot changes,
    /// restarts and child exit. Lock the *same open file description* in both
    /// processes. A reopened path, PID or environment string is insufficient.
    pub fn from_launcher(root: &Path) -> Result<Self> {
        use std::os::fd::FromRawFd;
        // SAFETY: fcntl checks the supplied descriptor. A successful duplicate
        // is fresh and exclusively owned by this File. Never pass either fd
        // to engines, prelayout children or background services.
        let fd = unsafe { libc::fcntl(9, libc::F_DUPFD_CLOEXEC, 10) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error()).context("Missing launcher writer descriptor");
        }
        let inherited = unsafe { File::from_raw_fd(fd) };
        if unsafe { libc::fcntl(9, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
            return Err(std::io::Error::last_os_error()).context("Could not isolate launcher descriptor");
        }
        Self::open(root, Some(inherited))
    }

    fn open(root: &Path, inherited: Option<File>) -> Result<Self> {
        ensure!(verso_update::identity::writable(root), "Unsafe writer namespace");
        if inherited.is_none() {
            std::fs::create_dir_all(root).context("Could not open the application data namespace")?;
        }
        let root = std::fs::canonicalize(root)?;
        let path = root.join(".writer.lock");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(inherited.is_none())
            .truncate(false)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&path)
            .context("Could not open the application writer lock")?;
        ensure!(file.metadata()?.is_file(), "Invalid application writer lock");
        let check = file;
        let direct = inherited.is_none();
        let file = match inherited {
            Some(shared) => {
                use std::os::unix::fs::MetadataExt;
                let (actual, expected) = (shared.metadata()?, check.metadata()?);
                ensure!(
                    actual.is_file() && (actual.dev(), actual.ino()) == (expected.dev(), expected.ino()),
                    "Launcher owns a different data namespace"
                );
                shared
            }
            None => check.try_clone()?,
        };
        file.try_lock().context("Application data is already in use, or writer ownership is unavailable. Close the other Redesign instance before retrying")?;
        let owner = Self { file, direct };
        // Verify that this filesystem actually excludes an independent open.
        let competing = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NOFOLLOW).open(&path)?;
        ensure!(
            matches!(competing.try_lock(), Err(std::fs::TryLockError::WouldBlock)),
            "Writer exclusion unavailable in this namespace"
        );
        reject_unsupported_records(&root)?;
        Ok(owner)
    }
}
use std::os::unix::fs::OpenOptionsExt;

/// Compare listed namespaces conservatively across FAT ASCII case variants.
/// Non-ASCII/short-name aliases are rejected by the Transfer spelling owner.
pub(crate) fn relative_namespace(path: &Path, root: &Path) -> Option<std::path::PathBuf> {
    let path: Vec<_> = path.components().collect();
    let root: Vec<_> = root.components().collect();
    if path.len() < root.len()
        || !path
            .iter()
            .zip(&root)
            .all(|(a, b)| a.as_os_str().to_string_lossy().eq_ignore_ascii_case(&b.as_os_str().to_string_lossy()))
    {
        return None;
    }
    Some(path[root.len()..].iter().collect())
}
pub(crate) fn resolved_destination(path: &Path) -> Result<std::path::PathBuf> {
    match std::fs::canonicalize(path) {
        Ok(path) => Ok(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let parent = path.parent().context("Unresolved application namespace")?;
            Ok(resolved_destination(parent)?.join(path.file_name().context("Invalid application namespace")?))
        }
        Err(e) => Err(e.into()),
    }
}
/// Library management can overlap a custom data directory. The default
/// desktop layout also puts the user's documents beside flat BookState files.
/// Protect the directory entry itself while allowing ordinary documents in it.
pub(crate) fn protect_namespace_source(path: &Path, root: &Path) -> Result<()> {
    protect_namespace(path, root, false)
}

pub(crate) fn protect_namespace_destination(path: &Path, root: &Path) -> Result<()> {
    protect_namespace(path, root, true)
}

fn protect_components(path: &Path, app: &Path) -> Result<()> {
    let inside = relative_namespace(path, app);
    ensure!(
        relative_namespace(app, path).is_none()
            && !inside.as_ref().is_some_and(|tail| {
                let first = tail.components().next().unwrap().as_os_str().to_string_lossy().to_ascii_lowercase();
                matches!(
                    first.as_str(),
                    "verso-redesign" | "verso-redesign.sh" | "update" | "installed.json" | "bin" | "tools"
                )
            }),
        "Library management cannot change installed application components"
    );
    Ok(())
}

fn protect_namespace(path: &Path, root: &Path, destination: bool) -> Result<()> {
    protect_namespace_with_library(path, root, destination, false)
}

/// Books API callers must also validate current Library enrollment, physical
/// identity and directory permissions. This exception never admits state writes.
pub(crate) fn protect_library_namespace(path: &Path, root: &Path, destination: bool) -> Result<()> {
    protect_namespace_with_library(path, root, destination, true)
}

fn library_path_allowed(path: &Path, library: bool) -> bool {
    verso_update::identity::writable(path) || (library && verso_update::identity::web_book_source(path))
}

fn protect_namespace_with_library(path: &Path, root: &Path, destination: bool, library: bool) -> Result<()> {
    ensure!(library_path_allowed(path, library), "This path is protected from modification");
    let path = resolved_destination(path)?;
    if super::paths().install_root.is_some() {
        protect_components(&path, &resolved_destination(super::paths().app())?)?;
    }
    let root = resolved_destination(root)?;
    let overlaps = relative_namespace(&root, &path).is_some()
        || relative_namespace(&path, &root).is_some_and(|tail| {
            let mut pieces = tail.components();
            let Some(first) = pieces.next() else { return true };
            let key = first.as_os_str().to_string_lossy().to_ascii_lowercase();
            match key.as_str() {
                "books" => match pieces.next() {
                    None => !destination,
                    Some(entry) => entry.as_os_str().to_string_lossy().to_ascii_lowercase().contains(".json"),
                },
                "stats" | "annotations" | ".writer.lock" => true,
                _ => key.contains(".json"),
            }
        });
    ensure!(
        !overlaps,
        "This path contains active application records. Fully exit Redesign before changing it offline."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_library_exception_does_not_authorize_state_or_system_paths() {
        let book = Path::new("/mnt/us/documents/epub/Book.epub");
        assert!(library_path_allowed(book, true));
        assert!(!library_path_allowed(book, false));
        for path in
            ["/mnt/us/documents", "/mnt/us/documents/epub-redesign/Book.epub", "/mnt/us/documents/other/book.epub"]
        {
            assert!(library_path_allowed(Path::new(path), true));
            assert!(!library_path_allowed(Path::new(path), false));
        }
        for path in [
            "/mnt/us/verso/data/settings.json",
            "/mnt/us/documents/epub/../book.epub",
            "/mnt/us/documents/epub/Book.sdr/state.lua",
        ] {
            assert!(!library_path_allowed(Path::new(path), true));
        }
    }
    #[test]
    fn exclusive_ownership_survives_stale_files_and_releases_on_failed_startup() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("data");
        std::fs::create_dir_all(&root)?;
        std::fs::write(root.join(".writer.lock"), b"stale pid 123")?;
        let first = WriterAdmission::acquire(&root)?;
        assert!(WriterAdmission::acquire(&root).is_err());
        // A second spelling of the same namespace cannot acquire another lock.
        let alias = dir.path().join("alias");
        std::os::unix::fs::symlink(&root, &alias)?;
        assert!(WriterAdmission::acquire(&alias).is_err());
        drop(first); // also the failed-startup/normal-return path
        let second = WriterAdmission::acquire(&root)?;
        assert!(root.join(".writer.lock").exists());
        drop(second);
        let _third = WriterAdmission::acquire(&root)?;
        crate::store::preservation_evidence(
            "r02-stale-lock-file-not-truncated",
            b"stale pid 123",
            &std::fs::read(root.join(".writer.lock"))?,
        );
        Ok(())
    }
    #[test]
    fn watched_sources_cannot_move_an_installed_component_or_its_parent() -> Result<()> {
        let app = Path::new("/fork/app");
        for path in [
            "/fork",
            "/fork/app",
            "/fork/app/UPDATE/previous",
            "/fork/app/tools",
            "/fork/app/Bin",
            "/fork/app/verso-redesign.sh",
        ] {
            assert!(protect_components(Path::new(path), app).is_err());
        }
        protect_components(Path::new("/fork/app/books/fiction"), app)
    }
    #[test]
    fn lock_symlink_is_refused_without_touching_target() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let target = dir.path().join("original");
        std::fs::write(&target, b"unchanged")?;
        std::os::unix::fs::symlink(&target, dir.path().join(".writer.lock"))?;
        assert!(WriterAdmission::acquire(dir.path()).is_err());
        assert_eq!(std::fs::read(target)?, b"unchanged");
        Ok(())
    }
    #[test]
    fn admission_child_probe() -> Result<()> {
        let Some(root) = std::env::var_os("VERSO_TEST_ADMISSION_ROOT") else { return Ok(()) };
        let result = WriterAdmission::acquire(Path::new(&root));
        if std::env::var_os("VERSO_TEST_ADMISSION_BLOCKED").is_some() {
            ensure!(result.is_err(), "unsafe second process admitted");
        } else {
            let _owner = result?;
            use std::io::{Read, Write};
            println!("ADMITTED");
            std::io::stdout().flush()?;
            let mut stop = [0];
            let _ = std::io::stdin().read(&mut stop)?;
        }
        Ok(())
    }
    #[test]
    fn separate_process_is_excluded_and_killed_owner_releases_lock() -> Result<()> {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};
        let dir = tempfile::tempdir()?;
        let mut child = Command::new(std::env::current_exe()?)
            .args(["--exact", "platform::storage::admission::tests::admission_child_probe", "--nocapture"])
            .env("VERSO_TEST_ADMISSION_ROOT", dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        loop {
            ensure!(output.read_line(&mut line)? != 0, "child failed before acquiring ownership");
            if line.contains("ADMITTED") {
                break;
            }
            line.clear();
        }
        assert!(WriterAdmission::acquire(dir.path()).is_err());
        let status = Command::new(std::env::current_exe()?)
            .args(["--exact", "platform::storage::admission::tests::admission_child_probe", "--nocapture"])
            .env("VERSO_TEST_ADMISSION_ROOT", dir.path())
            .env("VERSO_TEST_ADMISSION_BLOCKED", "1")
            .stdout(Stdio::null())
            .status()?;
        assert!(status.success());
        child.kill()?;
        child.wait()?;
        let _owner = WriterAdmission::acquire(dir.path())?;
        Ok(())
    }
}

/// Read-only legacy format admission. Preserve and refuse versioned or malformed
/// authorities; this pass never migrates, replays or repairs records.
fn reject_unsupported_records(root: &Path) -> Result<()> {
    let directory = |path: &Path| -> Result<bool> {
        match std::fs::symlink_metadata(path) {
            Ok(m) => {
                ensure!(m.is_dir(), "Invalid or redirected record directory: {}", path.display());
                Ok(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    };
    let books = root.join("books");
    if directory(&books)? {
        for entry in std::fs::read_dir(books)? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
                ensure!(path.extension().is_some_and(|e| e == "json"), "Ambiguous book record spelling");
                let raw = crate::store::read_authority(&path)?.context("Book record disappeared")?;
                let id = path.file_stem().and_then(|s| s.to_str()).context("Invalid Library record spelling")?;
                ensure!(crate::store::valid_record_id(id), "Invalid Library identity");
                crate::store::legacy_book(raw)
                    .with_context(|| format!("Unsupported persistent protocol: {}", path.display()))?;
            }
        }
    }
    let stats = root.join("stats");
    if directory(&stats)? {
        for entry in std::fs::read_dir(&stats)? {
            let name = entry?.file_name();
            ensure!(
                !name.eq_ignore_ascii_case("books.json") || name == "books.json",
                "Ambiguous Books record spelling"
            );
        }
        crate::stats::store::legacy_books(&stats.join("books.json"))
            .context("Unsupported persistent protocol: Statistics Books")?;
    }
    Ok(())
}

#[cfg(test)]
mod format_tests {
    use super::*;
    #[test]
    fn opaque_authority_blocks_legacy_admission_and_preserves_retry() -> Result<()> {
        use std::fs;
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        for (i, (name, bytes)) in [
            ("books/b.JSON", r#"{"version":1}"#),
            ("books/b.json", r#"{"finish_protocol":{"pending":[]}}"#),
            ("books/b.json", r#"{"position":42}"#),
            ("books/b.json", r#"{"position":"lost","position":"new"}"#),
            ("stats/Books.json", r#"{"version":2,"books":{}}"#),
            ("stats/books.json", r#"{"version":2,"version":1,"books":{}}"#),
            ("stats/books.json", r#"{"version":1,"books":{"b":{"finish_stream":{}}}}"#),
            ("stats/books.json", r#"{"version":1,"books":{"b":{"finished_dates":["2026-13-01"]}}}"#),
        ]
        .into_iter()
        .enumerate()
        {
            let p = root.join(name);
            fs::create_dir_all(p.parent().unwrap())?;
            fs::write(&p, bytes)?;
            assert!(WriterAdmission::acquire(root).is_err(), "{name}");
            crate::store::preservation_evidence(&format!("r04-opaque-{i}"), bytes.as_bytes(), &fs::read(&p)?);
            fs::remove_file(p)?;
            drop(WriterAdmission::acquire(root)?);
        }
        for p in [root.join("books/link.json"), root.join("stats/books.json")] {
            symlink(root.join("missing"), &p)?;
            assert!(WriterAdmission::acquire(root).is_err());
            fs::remove_file(p)?;
        }
        fs::remove_dir(root.join("books"))?;
        symlink(root.join("missing"), root.join("books"))?;
        assert!(WriterAdmission::acquire(root).is_err());
        fs::remove_file(root.join("books"))?;
        let _owner = WriterAdmission::acquire(root)?;
        Ok(())
    }

    #[test]
    fn synthetic_approved_protocol_records_refuse_writer_and_retain_bytes() -> Result<()> {
        {
            let dir = tempfile::tempdir()?;
            let path = dir.path().join("books/stable-library-id.json");
            std::fs::create_dir_all(path.parent().unwrap())?;
            // Synthetic exact approved R01 example; never a production write.
            let bytes = br###"{
  "version": 1,
  "position": "/body/p[2]",
  "finished": true,
  "status_at": 1797465600,
  "finish_protocol": {
    "version": 1,
    "stream_id": "9d7348db704e47acb8686d899d125e62",
    "next_sequence": 2,
    "current_finish": "9d7348db704e47acb8686d899d125e62:1",
    "pending": [
      {
        "id": "9d7348db704e47acb8686d899d125e62:1",
        "book_id": "stable-library-id",
        "sequence": 1,
        "kind": "finish",
        "occurred_at": 1797465600,
        "utc_offset_minutes": 420,
        "local_day": "2026-12-17",
        "undoes": null
      }
    ]
  }
}"###;
            std::fs::write(&path, bytes)?;
            assert!(WriterAdmission::acquire(dir.path()).is_err());
            assert!(reject_unsupported_records(dir.path()).is_err());
            crate::store::preservation_evidence("r03-synthetic-protocol-0", bytes, &std::fs::read(&path)?);
        }
        {
            let dir = tempfile::tempdir()?;
            let path = dir.path().join("stats/books.json");
            std::fs::create_dir_all(path.parent().unwrap())?;
            // Synthetic exact approved R01 example; never a production write.
            let bytes = br###"{
  "version": 2,
  "seeded": true,
  "books": {
    "stable-library-id": {
      "title": "Original title",
      "authors": "Author",
      "finished": true,
      "finished_dates": ["2026-12-17"],
      "legacy_finished_dates": [],
      "finish_stream": {
        "stream_id": "9d7348db704e47acb8686d899d125e62",
        "last_sequence": 1,
        "events": [
          {
            "id": "9d7348db704e47acb8686d899d125e62:1",
            "book_id": "stable-library-id",
            "sequence": 1,
            "kind": "finish",
            "occurred_at": 1797465600,
            "utc_offset_minutes": 420,
            "local_day": "2026-12-17",
            "undoes": null
          }
        ]
      }
    }
  }
}"###;
            std::fs::write(&path, bytes)?;
            assert!(WriterAdmission::acquire(dir.path()).is_err());
            assert!(reject_unsupported_records(dir.path()).is_err());
            crate::store::preservation_evidence("r03-synthetic-protocol-1", bytes, &std::fs::read(&path)?);
        }
        let legacy = tempfile::tempdir()?;
        std::fs::create_dir_all(legacy.path().join("books"))?;
        std::fs::write(legacy.path().join("books/old.json"), br#"{"position":"retained"}"#)?;
        let owner = WriterAdmission::acquire(legacy.path())?;
        assert!(WriterAdmission::acquire(legacy.path()).is_err());
        drop(owner);
        std::fs::write(legacy.path().join("books/new.json"), br#"{"version":99}"#)?;
        assert!(WriterAdmission::acquire(legacy.path()).is_err());
        std::fs::remove_file(legacy.path().join("books/new.json"))?;
        let _recovered = WriterAdmission::acquire(legacy.path())?;
        Ok(())
    }
}
