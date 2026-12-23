//! Where things live on the device, and how its storage behaves. Every
//! device path outside `platform/` comes from [`paths`]; the `VERSO_*`
//! development overrides stay with the code that reads each path.

mod admission;
mod launch_image;
pub use admission::WriterAdmission;
pub(crate) use admission::{
    protect_library_namespace, protect_namespace_destination, protect_namespace_source, relative_namespace,
    resolved_destination,
};
pub(crate) use launch_image::check_launch_image;

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::Result;

/// The device's folders. Built once per process.
#[derive(Clone, Debug)]
pub struct DevicePaths {
    /// The user's storage (`/mnt/us`): setup walks it for books, folders are
    /// shown relative to it. On the desktop `$VERSO_STORAGE` plays it when
    /// set; None otherwise.
    pub storage: Option<PathBuf>,
    /// The root that release components install relative to; None in the
    /// simulator and in unit tests (also those built for the Kindle, which
    /// must not touch its real state).
    pub install_root: Option<PathBuf>,
    /// The library folders before the user changes them.
    pub library_folders: Vec<PathBuf>,
    /// The folder picker never goes above `browse_root` and starts at
    /// `browse_start`.
    pub browse_root: PathBuf,
    pub browse_start: PathBuf,
    /// Verso's data folder.
    pub data: PathBuf,
    /// Word-form packs.
    pub wordforms: PathBuf,
    /// Downloaded dictionary packs, one folder each, outside `data` so
    /// backups stay small (they can be downloaded again).
    pub dictionary_downloads: PathBuf,
    /// crengine's CSS files and `hyph/` patterns.
    pub engine_data: PathBuf,
    /// crengine's document cache.
    pub cache: PathBuf,
    /// Folders scanned for fonts.
    pub font_dirs: Vec<PathBuf>,
    /// The folder in `font_dirs` whose subfolders are font packs, installed
    /// from Settings → Updates & downloads → Downloads as
    /// `verso-redesign/fonts/<pack>/`: each is scanned too. Only Verso's own folder:
    /// subfolders of the user's `/mnt/us/fonts` would register fonts nobody
    /// set up and lay every book out again.
    pub font_packs: Option<PathBuf>,
    /// The device's own font folder in `font_dirs`: the font menus list
    /// only the fonts from it they know (`screens::text_sheet`).
    pub system_fonts: Option<PathBuf>,
    /// The Scripts download's folder (`fonts-scripts`): the interface falls
    /// back to it for scripts the Kindle lacks, and the font menus list its
    /// fonts only over a book in their script.
    pub script_fonts: Option<PathBuf>,
    /// KOReader's folder, where it would be installed; None where there is
    /// no KOReader to import from (the simulator).
    pub koreader: Option<PathBuf>,
    /// Scratch files that must not outlive a reboot (crash markers).
    pub temp: PathBuf,
    /// The user's sleep pictures, and the copies prepared for the screen.
    pub sleep: PathBuf,
    pub sleep_cache: PathBuf,
}

impl DevicePaths {
    /// Verso's own folder on a device (`/mnt/us/verso-redesign`, `.adds/verso`):
    /// the one above `data`, holding the binary, `bin/`, `tools/` and
    /// `ssh/`.
    #[cfg_attr(not(any(feature = "kindle", feature = "kobo")), allow(dead_code))]
    pub fn app(&self) -> &Path {
        self.data.parent().unwrap_or(&self.data)
    }
}

/// This device's folders.
pub fn paths() -> &'static DevicePaths {
    static PATHS: LazyLock<DevicePaths> = LazyLock::new(device);
    &PATHS
}

/// A discovery root alone does not grant write access to all Kindle documents.
/// Only New folder may add an empty child under a separately enrolled folder.
/// The original shared EPUB tree stays read-only, even when enrolled directly.
pub(crate) fn document_folder_parent(parent: &Path, roots: &[PathBuf]) -> bool {
    let documents = Path::new("/mnt/us/documents");
    verso_update::identity::web_book_source(parent)
        && relative_namespace(parent, &documents.join("epub")).is_none()
        && roots.iter().any(|root| root != documents && root.starts_with(documents) && parent.starts_with(root))
}

/// Validate effective writable destinations before engines, services or UI start.
/// The explicitly configured shared Kindle book folder is read-only; every
/// application record and writable destination remains in the fork namespace.
pub fn validate_session() -> Result<()> {
    let p = paths();
    for path in [&p.data, &p.cache, &p.temp, &p.sleep, &p.sleep_cache, &p.dictionary_downloads] {
        anyhow::ensure!(verso_update::identity::writable(path), "unsafe writable path: {}", path.display());
    }
    for name in ["VERSO_DATA", "VERSO_CACHE", "VERSO_STORAGE", "VERSO_STORAGE_ROOT", "VERSO_SIM_FILES", "VERSO_TMP"] {
        if let Some(path) = std::env::var_os(name) {
            anyhow::ensure!(verso_update::identity::writable(Path::new(&path)), "unsafe {name}");
        }
    }
    let store = crate::store::Store::new();
    anyhow::ensure!(verso_update::identity::writable(&store.root()), "unsafe effective data root");
    for path in store.admission_folders() {
        #[cfg(feature = "kindle")]
        if verso_update::identity::shared_library_source(&path) {
            continue;
        }
        anyhow::ensure!(verso_update::identity::writable(&path), "unsafe library folder: {}", path.display());
        #[cfg(any(feature = "kindle", feature = "kobo"))]
        anyhow::ensure!(path.starts_with(p.app()), "library must contain copied books inside the fork install");
    }
    #[cfg(any(feature = "kindle", feature = "kobo"))]
    {
        let active = std::process::Command::new("pidof").args(["verso", "reader.lua"]).output()?;
        anyhow::ensure!(active.stdout.is_empty(), "close the stock reader before starting the fork");
    }
    Ok(())
}

#[cfg(feature = "kobo")]
fn device() -> DevicePaths {
    let mut paths = kobo(Path::new("/mnt/onboard"));
    // Unit tests built for the Kobo must not touch its real state.
    if cfg!(test) {
        paths.install_root = None;
    }
    paths
}

/// The Kobo's folders on its storage at `onboard`. Verso keeps everything in
/// `.adds/verso-redesign`, with copied books below its own folder. Components
/// install relative to `.adds`; firmware and KOReader remain external inputs.
#[cfg(any(feature = "kobo", test))]
fn kobo(onboard: &Path) -> DevicePaths {
    let adds = onboard.join(".adds");
    let verso = adds.join(verso_update::identity::PREFIX);
    DevicePaths {
        storage: Some(onboard.into()),
        install_root: Some(adds.clone()),
        library_folders: vec![verso.join("books")],
        browse_root: verso.clone(),
        browse_start: verso.clone(),
        data: verso.join("data"),
        wordforms: verso.join("wordforms"),
        dictionary_downloads: verso.join("dictionaries"),
        engine_data: verso.join("data/cre"),
        cache: verso.join("cache"),
        // Kobo's own folder for sideloaded fonts.
        font_dirs: vec![verso.join("fonts"), onboard.join("fonts")],
        font_packs: Some(verso.join("fonts")),
        // No system font folder in `font_dirs` on the Kobo.
        system_fonts: None,
        script_fonts: Some(verso.join("fonts/scripts")),
        koreader: Some(adds.join("koreader")),
        temp: verso_update::identity::RUNTIME.into(),
        sleep: verso.join("sleep"),
        sleep_cache: verso.join("cache/sleep"),
    }
}

#[cfg(feature = "kindle")]
fn device() -> DevicePaths {
    kindle(Path::new("/mnt/us"))
}

#[cfg(any(feature = "kindle", test))]
fn kindle(us: &Path) -> DevicePaths {
    DevicePaths {
        storage: Some(us.into()),
        install_root: (!cfg!(test)).then(|| us.into()),
        library_folders: vec![us.join("documents")],
        browse_root: us.join("verso-redesign"),
        browse_start: us.join("verso-redesign"),
        data: us.join("verso-redesign/data"),
        wordforms: us.join("verso-redesign/wordforms"),
        dictionary_downloads: us.join("verso-redesign/dictionaries"),
        engine_data: us.join("verso-redesign/data/cre"),
        cache: us.join("verso-redesign/cache"),
        font_dirs: vec![us.join("verso-redesign/fonts"), "/usr/java/lib/fonts".into(), us.join("fonts")],
        font_packs: Some(us.join("verso-redesign/fonts")),
        system_fonts: Some("/usr/java/lib/fonts".into()),
        script_fonts: Some(us.join("verso-redesign/fonts/scripts")),
        koreader: Some(us.join("koreader")),
        temp: verso_update::identity::RUNTIME.into(),
        sleep: us.join("verso-redesign/sleep"),
        sleep_cache: us.join("verso-redesign/cache/sleep"),
    }
}

#[cfg(feature = "desktop")]
fn device() -> DevicePaths {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let storage = std::env::var_os("VERSO_STORAGE").map(|s| {
        let p = PathBuf::from(s);
        let abs = if p.is_relative() { std::env::current_dir().map_or(p.clone(), |cwd| cwd.join(&p)) } else { p };
        crate::library::collections::normalize(&abs)
    });
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.clone().unwrap_or_default().join(".local/share"));
    DevicePaths {
        library_folders: vec![
            storage.as_ref().map_or_else(|| data_home.join("verso-redesign/books"), |s| s.join("verso-redesign/books")),
        ],
        storage,
        install_root: None,
        browse_root: "/".into(),
        browse_start: home.unwrap_or_else(|| "/".into()),
        data: data_home.join(verso_update::identity::PREFIX),
        // The packs `scripts/build-wordforms.sh` writes.
        wordforms: data_home.join("verso-redesign/wordforms"),
        dictionary_downloads: data_home.join("verso-redesign/dictionaries"),
        engine_data: repo.join("third_party/crengine/cr3gui/data"),
        cache: std::env::temp_dir().join("verso-redesign/cache"),
        font_dirs: vec![
            repo.join("assets/fonts"),
            repo.join("assets/fonts/sim-scripts"),
            repo.join("assets/font-packs/scripts"),
            "/usr/share/fonts/liberation-serif-fonts".into(),
            "/usr/share/fonts/liberation-mono-fonts".into(),
        ],
        font_packs: None,
        // Stand-ins for the Kindle's script fonts, under the same names.
        system_fonts: Some(repo.join("assets/fonts/sim-scripts")),
        script_fonts: Some(repo.join("assets/font-packs/scripts")),
        koreader: None,
        temp: std::env::temp_dir().join("verso-redesign/simulator"),
        // Inside Verso's own folders, not loose in the XDG data folder.
        sleep: data_home.join("verso-redesign/sleep"),
        sleep_cache: std::env::temp_dir().join("verso-redesign/cache/sleep"),
    }
}

/// Flushes data written under `dir` to its storage. On the Kindle,
/// `syncfs(fd)` on FUSE is a no-op on Linux < 5.13 (PW4 4.1, Oasis 3 /
/// PW5 4.9) and whenever Amazon's FUSE daemon omits `FUSE_SYNCFS`, so
/// `sync(2)` flushes the backing filesystem. On Linux desktop, `syncfs(dir)`
/// avoids syncing unrelated host disks.
pub fn sync_storage(dir: &Path) -> Result<()> {
    #[cfg(all(feature = "desktop", target_os = "linux"))]
    {
        use std::os::fd::AsRawFd;
        let folder = std::fs::File::open(dir)?;
        // SAFETY: folder is a valid open file descriptor for the duration of the call.
        if unsafe { libc::syncfs(folder.as_raw_fd()) } != 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(())
    }
    #[cfg(not(all(feature = "desktop", target_os = "linux")))]
    {
        let _ = dir;
        // SAFETY: sync(2) takes no arguments and cannot fail.
        unsafe { libc::sync() };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kobo_keeps_the_fork_and_its_copied_library_in_its_own_app_folder() {
        let onboard = Path::new("/mnt/onboard");
        let p = kobo(onboard);
        assert_eq!(p.storage.as_deref(), Some(onboard));
        assert_eq!(p.library_folders, [onboard.join(".adds/verso-redesign/books")]);
        assert_eq!((p.browse_root.as_path(), p.browse_start.as_path()), (p.app(), p.app()));
        let verso = Path::new("/mnt/onboard/.adds/verso-redesign");
        for dir in [&p.data, &p.wordforms, &p.dictionary_downloads, &p.engine_data, &p.cache, &p.sleep, &p.sleep_cache]
        {
            assert!(dir.starts_with(verso), "{}", dir.display());
        }
        assert_eq!(p.font_packs.as_deref(), Some(verso.join("fonts").as_path()));
        assert_eq!(p.koreader.as_deref(), Some(Path::new("/mnt/onboard/.adds/koreader")));
        assert_eq!(p.install_root.as_deref(), Some(Path::new("/mnt/onboard/.adds")));
        assert_eq!(p.app(), verso, "components installed to verso/ are Verso's folder");
    }
}

#[cfg(test)]
mod startup_default_tests {
    use super::*;
    #[test]
    fn kindle_new_folder_requires_an_enrolled_document_subtree() {
        let docs = Path::new("/mnt/us/documents");
        let root = docs.join("epub-redesign");
        let roots = std::slice::from_ref(&root);
        for parent in [root.clone(), root.join("Novels")] {
            assert!(document_folder_parent(&parent, roots));
            assert!(!verso_update::identity::writable(&parent));
            assert!(!document_folder_parent(&parent, &[docs.to_owned()]));
            assert!(!document_folder_parent(&parent, &[]));
        }
        assert!(!document_folder_parent(&docs.join("epub-redesign-other"), roots));
        for name in ["epub", "EPUB/Novels", "epub-redesign/Book.sdr", ".hidden", "KOREADER", "FOLDER~1", "system"] {
            let path = docs.join(name);
            assert!(!document_folder_parent(&path, std::slice::from_ref(&path)), "{name}");
        }
        let data = Path::new("/mnt/us/verso-redesign/data");
        protect_library_namespace(&root.join("Novels"), data, false).unwrap();
        for name in ["Verso", "Verso Redesign.sh", "KUAL.azw2", "Books.sdr", "Alias~1", "Shelf."] {
            assert!(protect_library_namespace(&root.join(name), data, false).is_err(), "{name}");
        }
    }

    #[test]
    fn kindle_documents_is_only_the_discovery_default() {
        let p = kindle(Path::new("/mnt/us"));
        assert_eq!(p.library_folders, vec![PathBuf::from("/mnt/us/documents")]);
        assert!(p.data.starts_with("/mnt/us/verso-redesign"));
        assert!(p.cache.starts_with("/mnt/us/verso-redesign"));
        assert_eq!(p.temp, PathBuf::from(verso_update::identity::RUNTIME));
    }
}
