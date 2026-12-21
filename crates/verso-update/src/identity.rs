//! Development fork identity and destination policy. Wire formats, component
//! hashes and signature trust remain upstream-compatible; authorization does not.
use std::path::{Component, Path};

pub const PREFIX: &str = "verso-redesign";
pub const DISPLAY: &str = "Verso Redesign";
pub const RUNTIME: &str = "/tmp/verso-redesign";

/// No development binary may fetch or apply official releases or catalogs.
/// Unit fixtures exercise the existing crypto/recovery machinery separately.
pub const NETWORK_UPDATES: bool = false;

/// A file owned by the fork, relative to the platform install anchor.
pub fn owns(path: &str) -> bool {
    crate::is_safe_path(path)
        && path.split('/').all(unambiguous)
        && (path.starts_with("verso-redesign/")
            || path.starts_with("extensions/verso-redesign/")
            || matches!(path, "documents/Verso Redesign.sh" | "nm/verso-redesign" | "kfmon/config/verso-redesign.ini"))
}

// FAT trims trailing dots/spaces and accepts short-name aliases. Local update
// plans must not use an alternative spelling to leave their lexical namespace.
fn unambiguous(part: &str) -> bool {
    !part.ends_with(['.', ' ']) && !part.contains('~')
}

/// Refuse redirected paths, allowing only the verified firmware /tmp alias
/// above this fork's runtime directory. The canonical target must be link-free.
pub fn no_symlinks(path: &Path) -> bool {
    no_symlinks_with_tmp(path, Path::new("/tmp"), Path::new("/var/tmp"))
}

fn no_symlinks_with_tmp(path: &Path, alias: &Path, target: &Path) -> bool {
    let is_link = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
    path.ancestors().all(|p| {
        (cfg!(target_os = "macos") && matches!(p.to_str(), Some("/tmp" | "/var")))
            || !is_link(p)
            || (p == alias
                && path.starts_with(alias.join(PREFIX))
                && !path.components().any(|c| c == Component::ParentDir)
                && std::fs::read_link(alias).is_ok_and(|p| p.as_os_str() == target.as_os_str())
                && target.is_dir()
                && target.ancestors().all(|p| !is_link(p)))
    })
}

/// The owner's shared Kindle book folder is a read-only source. It never
/// grants access to stock application data, sidecars or writable destinations.
pub fn shared_book_source(path: &Path) -> bool {
    path.starts_with("/mnt/us/documents/epub")
        && path.components().all(|c| match c {
            Component::Normal(s) => {
                let part = s.to_string_lossy();
                unambiguous(&part) && !part.to_ascii_lowercase().ends_with(".sdr")
            }
            Component::RootDir => true,
            _ => false,
        })
        && no_symlinks(path)
}

/// Owner-selected discovery default. Read access only; never grants Web Books mutation.
pub fn shared_library_source(path: &Path) -> bool {
    path.starts_with("/mnt/us/documents")
        && path.components().all(|c| match c {
            Component::Normal(s) => {
                let part = s.to_string_lossy();
                unambiguous(&part) && !part.starts_with('.') && !part.to_ascii_lowercase().ends_with(".sdr")
            }
            Component::RootDir => true,
            _ => false,
        })
        && no_symlinks(path)
}

/// Books API exception for owner-configured writable document folders. This
/// predicate alone never grants enrollment or mutation authority: callers must
/// recheck configured roots, canonical source identity, real permissions and
/// active namespaces. Files/native management retain their existing policy.
pub fn web_book_source(path: &Path) -> bool {
    shared_library_source(path)
        && path.components().all(|c| match c {
            Component::Normal(s) => {
                let part = s.to_string_lossy().to_ascii_lowercase();
                !matches!(
                    part.as_str(),
                    "verso"
                        | "verso-redesign"
                        | "verso-cache"
                        | "verso-simulator"
                        | "koreader"
                        | "system"
                        | "extensions"
                        | "verso.sh"
                        | "verso redesign.sh"
                ) && !(part.starts_with("kual") && part.ends_with(".azw2"))
            }
            _ => true,
        })
}

/// Development writable destinations must never resolve into stock state or libraries.
pub fn writable(path: &Path) -> bool {
    let folded = path.to_string_lossy().to_ascii_lowercase();
    let folded = Path::new(&folded);
    !path.components().any(|c| {
        matches!(c, Component::ParentDir)
            || matches!(c, Component::Normal(s) if {
                let part = s.to_string_lossy();
                !unambiguous(&part) || ["verso", "verso-cache", "verso-simulator"].iter().any(|name| part.eq_ignore_ascii_case(name))
            })
    }) && !folded.starts_with("/mnt/us/documents")
        && !folded.starts_with("/mnt/us/koreader")
        && no_symlinks(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documents_discovery_does_not_expand_mutation_scope() {
        for path in ["/mnt/us/documents", "/mnt/us/documents/epub-redesign/book.epub"] {
            let path = Path::new(path);
            assert!(shared_library_source(path));
            assert!(!shared_book_source(path));
            assert!(!writable(path));
        }
        for path in [
            "/mnt/us/documents-other",
            "/mnt/us/documents/../verso",
            "/mnt/us/documents/Book.sdr/metadata.lua",
            "/mnt/us/documents/.state/x",
            "/mnt/us/documents/FOLDER~1/x",
        ] {
            assert!(!shared_library_source(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn shared_books_are_readable_without_authorizing_mutation_or_stock_state() {
        for p in ["/mnt/us/documents/epub", "/mnt/us/documents/epub/Series/Book.epub"] {
            assert!(shared_book_source(Path::new(p)), "{p}");
            assert!(!writable(Path::new(p)), "{p}");
        }
        for p in [
            "/mnt/us/documents",
            "/mnt/us/documents/epub-other/book.epub",
            "/mnt/us/documents/epub/../book.epub",
            "/mnt/us/documents/epub/Book.sdr/metadata.lua",
            "/mnt/us/documents/epub/FOLDER~1/book.epub",
            "/mnt/us/verso/data",
        ] {
            assert!(!shared_book_source(Path::new(p)), "{p}");
        }
    }

    #[test]
    fn web_books_exception_does_not_change_global_or_native_mutation_policy() {
        for path in [
            "/mnt/us/documents",
            "/mnt/us/documents/epub/Book.epub",
            "/mnt/us/documents/epub-redesign/Book.epub",
            "/mnt/us/documents/Added/Book.epub",
        ] {
            assert!(web_book_source(Path::new(path)), "{path}");
            assert!(!writable(Path::new(path)), "global policy stays read-only: {path}");
        }
        for path in [
            "/mnt/us/system/Book.epub",
            "/mnt/us/documents/verso/data/Book.epub",
            "/mnt/us/documents/koreader/Book.epub",
            "/mnt/us/documents/.private/Book.epub",
            "/mnt/us/documents/Book.sdr/Book.epub",
            "/mnt/us/documents/Added/../Book.epub",
            "/mnt/us/documents/KUAL.azw2",
            "/mnt/us/documents/Verso Redesign.sh",
        ] {
            assert!(!web_book_source(Path::new(path)), "protected: {path}");
        }
    }

    #[test]
    fn firmware_tmp_alias_stays_inside_the_fork_runtime() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let alias = root.join("tmp");
        let target = root.join("var/tmp");
        let runtime = alias.join(PREFIX);
        std::fs::create_dir_all(target.join(PREFIX)).unwrap();
        symlink(&target, &alias).unwrap();
        assert!(no_symlinks_with_tmp(&runtime.join("new/pid"), &alias, &target));
        for p in
            [alias.clone(), alias.join("verso"), alias.join("verso-redesign-other/pid"), runtime.join("../outside/pid")]
        {
            assert!(!no_symlinks_with_tmp(&p, &alias, &target), "{}", p.display());
        }

        let foreign = root.join("stock");
        std::fs::create_dir(&foreign).unwrap();
        for p in [target.join(PREFIX).join("nested"), target.join(PREFIX).join("pid")] {
            symlink(&foreign, &p).unwrap();
            assert!(!no_symlinks_with_tmp(&alias.join(PREFIX).join(p.file_name().unwrap()), &alias, &target));
            std::fs::remove_file(p).unwrap();
        }
        std::fs::remove_dir(target.join(PREFIX)).unwrap();
        symlink(&foreign, target.join(PREFIX)).unwrap();
        assert!(!no_symlinks_with_tmp(&runtime.join("pid"), &alias, &target));
        std::fs::remove_file(target.join(PREFIX)).unwrap();

        std::fs::remove_file(&alias).unwrap();
        for unexpected in [foreign.clone(), root.join("missing"), root.join("var/tmp\n")] {
            symlink(unexpected, &alias).unwrap();
            assert!(!no_symlinks_with_tmp(&runtime.join("pid"), &alias, &target));
            std::fs::remove_file(&alias).unwrap();
        }
        symlink(&target, &alias).unwrap();
        std::fs::remove_dir(&target).unwrap();
        symlink(&foreign, &target).unwrap();
        assert!(!no_symlinks_with_tmp(&runtime.join("pid"), &alias, &target));
        std::fs::remove_file(&target).unwrap();
        std::fs::remove_dir(root.join("var")).unwrap();
        std::fs::create_dir(foreign.join("tmp")).unwrap();
        symlink(&foreign, root.join("var")).unwrap();
        assert!(!no_symlinks_with_tmp(&runtime.join("pid"), &alias, &target));
    }

    #[test]
    fn foreign_and_redirected_destinations_are_refused() {
        for p in [
            "verso/data/x",
            "documents/Verso.sh",
            "extensions/verso/menu.json",
            "verso-redesign/../verso/x",
            "verso-redesign/.. /verso/x",
            "verso-redesign/fonts./x",
            "verso-redesign/FONTS~1/x",
        ] {
            assert!(!owns(p), "{p}");
        }
        for p in ["verso-redesign/data/x", "documents/Verso Redesign.sh", "extensions/verso-redesign/menu.json"] {
            assert!(owns(p), "{p}");
        }
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("alias");
        std::os::unix::fs::symlink(dir.path(), &link).unwrap();
        assert!(!writable(&link.join("data/new")));
        assert!(!writable(Path::new("/mnt/us/verso/data")));
        assert!(!writable(Path::new("/mnt/us/Verso/data")));
        assert!(!writable(Path::new("/mnt/us/verso./data")));
        assert!(!writable(Path::new("/mnt/us/documents/book.epub")));
        assert!(!writable(Path::new("/mnt/us/Documents/book.epub")));
        assert!(writable(&dir.path().join("verso-redesign/data")));
        assert!(!std::hint::black_box(NETWORK_UPDATES));
    }
}
