//! Local folder operations. Symlinks are counted as other files and never
//! traversed (the library scan skips them, as `discovery` does).
use super::LibraryIndex;
use super::format::{BookFormat, TextFiles};
use crate::platform::storage::{self, external_library_path, protect_library_namespace};
use crate::store::Store;
use anyhow::{Context, Result, bail, ensure};
use std::path::{Path, PathBuf};

/// Execution receipt for an existing physical entry. No symlink or changed
/// inode may acquire the authority of a previously selected entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    path: PathBuf,
    canonical: PathBuf,
    directory: bool,
    #[cfg(unix)]
    key: (u64, u64),
    size: u64,
    modified: Option<std::time::SystemTime>,
}
impl Identity {
    pub fn read(path: &Path) -> Result<Self> {
        let meta = std::fs::symlink_metadata(path).context("The source no longer exists")?;
        Self::from_metadata(path, &meta)
    }
    fn from_metadata(path: &Path, meta: &std::fs::Metadata) -> Result<Self> {
        ensure!(!meta.file_type().is_symlink(), "Symbolic links are not eligible");
        let canonical = std::fs::canonicalize(path)?;
        ensure!(canonical == path, "The physical path has changed");
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Self {
            path: path.to_owned(),
            canonical,
            directory: meta.is_dir(),
            #[cfg(unix)]
            key: (meta.dev(), meta.ino()),
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified: if meta.is_dir() { None } else { meta.modified().ok() },
        })
    }
    pub(crate) fn matches(&self, path: &Path) -> bool {
        self.path == path && self.validate().is_ok()
    }
    pub fn validate(&self) -> Result<()> {
        let current = Self::read(&self.path)?;
        if current != *self {
            #[cfg(unix)]
            log::warn!(
                "Entry changed: device={} inode={} type={} size={} modified={}",
                current.key.0 != self.key.0,
                current.key.1 != self.key.1,
                current.directory != self.directory,
                current.size != self.size,
                current.modified != self.modified,
            );
            bail!("The selected entry has changed");
        }
        Ok(())
    }
}

/// Keep the file alive from Open through the writer's last check. On FAT
/// the inode number can be assigned in memory and lost on eviction. Never
/// refresh the receipt on Retry: even a byte-identical replacement is stale.
pub(crate) struct ReaderSource {
    identity: Identity,
    _file: std::fs::File,
}

impl ReaderSource {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        use std::os::unix::fs::OpenOptionsExt;
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .context("Cannot open the selected book")?;
        let meta = file.metadata()?;
        ensure!(meta.is_file(), "Expected a regular book file");
        let identity = Identity::from_metadata(path, &meta)?;
        identity.validate()?;
        Ok(Self { identity, _file: file })
    }

    pub(crate) fn validate(&self) -> Result<()> {
        self.identity.validate()
    }
}

/// Reused by native management callers immediately before touching disk.
/// Selection protects roots and ancestors; destinations may be a watched root.
pub fn watched_path(path: &Path, roots: &[PathBuf], source: bool) -> Result<()> {
    if external_library_path(path) {
        ensure!(storage::kindle_content_at(path, storage::kindle_storage_for(path)), "This path is protected");
        let directory = if source { path.parent().context("Missing parent folder")? } else { path };
        crate::transfer::check_library_destination(directory, roots)?;
    } else {
        ensure!(verso_update::identity::writable(path), "This Library folder is read-only");
    }
    let identity = Identity::read(path)?;
    ensure!(roots.iter().any(|root| path.starts_with(root)), "Choose a folder inside Library roots");
    if source {
        ensure!(!roots.iter().any(|root| root.starts_with(path)), "Library roots and ancestors are protected");
    }
    for root in roots.iter().filter(|root| path.starts_with(root)) {
        ensure!(Identity::read(root)?.directory, "A Library root is unavailable");
    }
    ensure!(source || identity.directory, "Choose a destination folder");
    Ok(())
}

/// A folder operation also affects entries which discovery did not index.
/// Check before moving or recursively deleting anything in shared storage.
pub(crate) fn check_library_tree(path: &Path) -> Result<()> {
    let mut pending = vec![path.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            ensure!(
                (kind.is_dir() || kind.is_file())
                    && verso_update::identity::library_relative(Path::new(&entry.file_name())),
                "Folder contains a protected entry: {}",
                entry.file_name().to_string_lossy()
            );
            if kind.is_dir() {
                pending.push(entry.path());
            }
        }
    }
    Ok(())
}

pub(super) fn protect_folder_source(path: &Path, store: &Store) -> Result<()> {
    crate::transfer::protect_upload_source(path)?;
    protect_library_namespace(path, &store.root(), false)?;
    if external_library_path(path) {
        watched_path(path, &store.checked_library_folders()?, true)?;
        check_library_tree(path)?;
    }
    Ok(())
}

/// Collapse overlapping selections without changing caller order.
pub fn unique_items<T>(items: Vec<T>, path: impl Fn(&T) -> PathBuf, folder: impl Fn(&T) -> bool) -> Vec<T> {
    let covered: Vec<_> = items.iter().filter(|item| folder(item)).map(|item| path(item).to_owned()).collect();
    let mut seen = std::collections::HashSet::new();
    items
        .into_iter()
        .filter(|item| {
            let p = path(item);
            !covered.iter().any(|parent| &p != parent && p.starts_with(parent)) && seen.insert(p.to_owned())
        })
        .collect()
}

/// The existing folder naming operation, shared with the Library worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameOperation {
    Create(PathBuf),
    Rename(PathBuf),
}

const WINDOWS_RESERVED: [char; 8] = ['\\', ':', '*', '?', '"', '<', '>', '|'];

/// The longest name the Kindle's storage takes, in bytes.
pub const MAX_NAME_BYTES: usize = 255;

/// The character rules every name Verso creates follows, shared by the
/// library's folder actions and Wi-Fi transfer's Files tab (which, unlike
/// `validate_name`, must allow dotfiles and `.sdr` folders).
pub fn check_name(name: &str) -> Result<()> {
    ensure!(!name.contains('/'), "Names cannot contain /");
    ensure!(!name.chars().any(char::is_control), "Names cannot contain control characters");
    // Linux allows these, but a Windows computer reading the Kindle over USB
    // can't show or copy a file whose name has them.
    ensure!(!name.contains(WINDOWS_RESERVED), "Names cannot contain \\ : * ? \" < > |");
    ensure!(name.len() <= MAX_NAME_BYTES, "Names can be at most {MAX_NAME_BYTES} bytes long");
    Ok(())
}

/// A folder name the library's folder actions accept, trimmed.
pub(crate) fn folder_name(name: &str) -> Result<&str> {
    let name = name.trim();
    ensure!(!name.is_empty(), "Enter a folder name");
    ensure!(!name.starts_with('.'), "Names cannot begin with a dot");
    check_name(name)?;
    ensure!(!name.to_ascii_lowercase().ends_with(".sdr"), "Names ending in .sdr are reserved for reading data");
    Ok(name)
}

pub fn validate_name(parent: &Path, name: &str) -> Result<PathBuf> {
    let target = parent.join(folder_name(name)?);
    match std::fs::symlink_metadata(&target) {
        Ok(_) => bail!("That name is already taken"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    Ok(target)
}

/// Shown instead of a raw "No such file or directory" when another device or
/// app removed the folder meanwhile.
const GONE: &str = "This folder no longer exists";

/// Called under BookWrite, with the same root checks as Rename and Move.
pub(super) fn create_library_folder(parent: &Path, name: &str, identity: &Identity, store: &Store) -> Result<PathBuf> {
    let roots = store.checked_library_folders()?;
    let target = parent.join(folder_name(name)?);
    watched_path(parent, &roots, false)?;
    protect_library_namespace(parent, &store.root(), true)?;
    protect_library_namespace(&target, &store.root(), false)?;
    ensure!(identity.matches(parent), "The selected folder has changed");
    ensure!(store.checked_library_folders()? == roots, "Library roots changed");
    create_folder(parent, name)
}

pub fn create_folder(parent: &Path, name: &str) -> Result<PathBuf> {
    let path = validate_name(parent, name)?;
    match std::fs::create_dir(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => bail!(GONE),
        result => result.context("Couldn't create folder")?,
    }
    Ok(path)
}

pub fn rename_folder(path: &Path, name: &str) -> Result<PathBuf> {
    let parent = path.parent().context("Cannot rename a library root")?;
    let name = folder_name(name)?;
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => bail!(GONE),
        Err(e) => return Err(e).context("Couldn't rename folder"),
    };
    ensure!(meta.is_dir(), "This is no longer a folder");
    if path.file_name().is_some_and(|old| old == name) {
        crate::store::acknowledge_removal(path)?;
        return Ok(path.to_owned());
    }
    let target = parent.join(name);
    if same_entry(&meta, &target) {
        // Only the case changes, on case-insensitive storage (the Kindle's
        // FAT): the new name finds this folder, and renaming straight to it
        // leaves the name as it was. Go through a free name in between.
        let between = next_free_name(parent, std::ffi::OsStr::new("Verso renaming"), false)?;
        rename_free(path, &between).context("Couldn't rename folder")?;
        if let Err(e) = rename_free(&between, &target) {
            if let Err(rollback) = rename_free(&between, path) {
                return Err(IncompleteMove {
                    target: between,
                    message: format!(
                        "Couldn't finish the case-only rename: {e}; couldn't restore the original name: {rollback}"
                    ),
                }
                .into());
            }
            return Err(e).context("Couldn't rename folder");
        }
        acknowledge_move(path, &target)?;
        return Ok(target);
    }
    let target = validate_name(parent, name)?;
    rename_free(path, &target).context("Couldn't rename folder")?;
    acknowledge_move(path, &target)?;
    Ok(target)
}

/// `target` names the entry `meta` describes: a case-only change of its
/// name on case-insensitive storage.
#[cfg(unix)]
fn same_entry(meta: &std::fs::Metadata, target: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(target).is_ok_and(|t| (t.dev(), t.ino()) == (meta.dev(), meta.ino()))
}
#[cfg(not(unix))]
fn same_entry(_meta: &std::fs::Metadata, _target: &Path) -> bool {
    false
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Contents {
    pub books: usize,
    pub folders: usize,
    pub other_files: usize,
}
/// What a delete confirmation names. Hidden entries and KOReader sidecars are
/// deleted with the folder but not counted: sidecars are the books' reading
/// progress, and "other files" should point at PDFs and Kindle books. A text
/// file the library doesn't list (`text_files`) is an other file.
pub fn count_contents(path: &Path, text_files: &TextFiles) -> Result<Contents> {
    let mut result = Contents::default();
    fn walk(path: &Path, text_files: &TextFiles, result: &mut Contents) -> Result<()> {
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            if entry.file_type()?.is_dir() {
                if name.ends_with(".sdr") {
                    continue;
                }
                result.folders += 1;
                walk(&entry.path(), text_files, result)?;
            } else if entry.file_type()?.is_file()
                && BookFormat::listed(&entry.path(), text_files, || entry.metadata().ok().map(|m| m.len()))
            {
                result.books += 1;
            } else {
                result.other_files += 1;
            }
        }
        Ok(())
    }
    walk(path, text_files, &mut result).context("Couldn't count folder contents")?;
    Ok(result)
}

/// Confirmation captures every physical entry, including hidden entries and
/// sidecars. Execution refuses changed contents and asks for a fresh preview.
type PhysicalEntry = (PathBuf, bool, u64, Option<std::time::SystemTime>, u64, u64);
#[derive(Clone, Debug)]
pub struct DeleteReceipt {
    roots: Vec<PathBuf>,
    items: Vec<DeleteItem>,
    entries: Vec<PhysicalEntry>,
}
impl DeleteReceipt {
    pub fn capture(items: Vec<DeleteItem>, roots: Vec<PathBuf>) -> Result<Self> {
        let mut receipt = Self { roots, items, entries: Vec::new() };
        fn walk(path: &Path, entries: &mut Vec<PhysicalEntry>) -> Result<()> {
            let meta = std::fs::symlink_metadata(path)?;
            #[cfg(unix)]
            let (device, inode) = {
                use std::os::unix::fs::MetadataExt;
                (meta.dev(), meta.ino())
            };
            #[cfg(not(unix))]
            let (device, inode) = (0, 0);
            entries.push((path.to_owned(), meta.is_dir(), meta.len(), meta.modified().ok(), device, inode));
            if meta.is_dir() {
                for entry in std::fs::read_dir(path)? {
                    walk(&entry?.path(), entries)?;
                }
            }
            Ok(())
        }
        for item in &receipt.items {
            watched_path(item.path(), &receipt.roots, true)?;
            match item {
                DeleteItem::Book { .. } => ensure!(item.path().is_file(), "The book has changed"),
                DeleteItem::Folder(_) => ensure!(item.path().is_dir(), "The folder has changed"),
            }
            walk(item.path(), &mut receipt.entries)?;
            if let DeleteItem::Book { path, .. } = item
                && !external_library_path(path)
                && let Some(data) = book_data(path)?
            {
                walk(&data.dir, &mut receipt.entries)?;
                for entry in std::fs::read_dir(path.parent().context("Missing source parent")?)? {
                    let sibling = entry?.path();
                    if sibling != *path && sidecar(&sibling) == data.dir {
                        walk(&sibling, &mut receipt.entries)?;
                    }
                }
            }
        }
        receipt.entries.sort_by(|a, b| a.0.cmp(&b.0));
        receipt.entries.dedup();
        Ok(receipt)
    }
    pub fn validate(&self, roots: Vec<PathBuf>) -> Result<()> {
        ensure!(roots == self.roots, "Library roots changed; confirm deletion again");
        let fresh = Self::capture(self.items.clone(), roots)?;
        ensure!(fresh.entries == self.entries, "Folder contents changed; confirm deletion again");
        Ok(())
    }
}

/// What a folder delete removed. `remove_dir_all` can stop partway, so a
/// failed delete still lists the indexed books whose files are already gone.
#[derive(Debug)]
pub struct Deletion {
    /// Ids and paths of the removed books; their reading state is gone too.
    pub books: Vec<(String, PathBuf)>,
    pub error: Option<anyhow::Error>,
    pub state_errors: Vec<String>,
}

/// Result of deleting one book file, its KOReader sidecar and its reading state.
/// Shared by the book menu and Wi-Fi transfer's Books tab so both behave alike.
pub struct BookDeletion {
    /// Index edits for the library worker: removing the book (which also drops
    /// its cached covers) and marking its parent empty if it was the last item.
    pub changes: Vec<super::PathChange>,
    /// The book is gone, but removing its KOReader `.sdr` sidecar failed.
    pub sidecar_error: Option<anyhow::Error>,
    pub state_error: Option<anyhow::Error>,
}

fn remove_file_acknowledged(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    crate::store::acknowledge_removal(path)
}

fn acknowledge_move(from: &Path, to: &Path) -> Result<()> {
    crate::store::acknowledge_removal(from).and_then(|()| crate::store::acknowledge_removal(to)).map_err(|error| {
        IncompleteMove {
            target: to.to_owned(),
            message: format!("Physical move completed; directory acknowledgement failed: {error:#}"),
        }
        .into()
    })
}

/// Deletes a book file, its KOReader sidecar and its reading state; annotations
/// stay in place. A missing book file still cleans up its sidecar, reading state
/// and index entry.
pub(crate) fn protect_book_source(path: &Path, store: &Store) -> Result<()> {
    anyhow::ensure!(!crate::store::frozen(&store.root()), "Application data is frozen");
    crate::transfer::protect_upload_source(path)?;
    anyhow::ensure!(!store.live_data_edited(), "Application data requires Restart");
    protect_library_namespace(path, &store.root(), false)?;
    if external_library_path(path) {
        return watched_path(path, &store.checked_library_folders()?, true);
    }
    storage::protect_namespace_source(&sidecar(path), &store.root())
}

// Even an available, published row can outlive its physical file while a
// successful Delete is waiting in the Library publication queue.
pub(crate) fn check_status_source(row: &super::Book) -> Result<()> {
    let metadata = std::fs::symlink_metadata(&row.path).context("Book is unavailable. Rescan Library.")?;
    ensure!(metadata.is_file() && super::worker::stamp(&metadata)? == row.stamp, "Book changed. Rescan Library.");
    Ok(())
}

/// Worker-only content check. A cached stamp cannot distinguish two
/// different files of equal size restored with the same modification time.
pub(crate) fn verify_status_source(row: &super::Book) -> Result<()> {
    let receipt = Identity::read(&row.path)?;
    check_status_source(row)?;
    ensure!(
        !row.fingerprint.is_empty() && super::worker::fingerprint(&row.path, &|| false)? == row.fingerprint,
        "Book content changed. Rescan Library."
    );
    receipt.validate()
}

/// Never let a failed/partial scan silently omit affected durable rows.
pub(crate) fn check_tree(
    store: &Store,
    _lock: &crate::store::BookWrite,
    index: &LibraryIndex,
    path: &Path,
) -> Result<()> {
    let durable = store.library_to_edit()?;
    for row in durable.books.iter().filter(|row| row.path.starts_with(path)) {
        let current = checked_source(index, &row.id, &row.path)?;
        ensure!(current.fingerprint == row.fingerprint, "Library enrollment changed. Rescan before changing files.");
    }
    Ok(())
}

pub(crate) fn checked_source<'a>(index: &'a LibraryIndex, id: &str, path: &Path) -> Result<&'a super::Book> {
    let mut matches = index.books.iter().filter(|book| book.id == id || book.path == path);
    let book = matches.next().context("Library source is missing; select the book again")?;
    ensure!(
        crate::store::valid_record_id(id) && book.id == id && book.path == path && matches.next().is_none(),
        "Library source identity changed; select the book again"
    );
    Ok(book)
}

pub fn delete_book(id: &str, path: &Path, store: &Store) -> Result<BookDeletion> {
    delete_book_checked(id, path, store, || Ok(()))
}
pub(crate) fn delete_book_checked(
    id: &str,
    path: &Path,
    store: &Store,
    check: impl Fn() -> Result<()>,
) -> Result<BookDeletion> {
    let selected = match std::fs::symlink_metadata(path) {
        Ok(_) => Some(Identity::read(path)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let mut lock = store.lock_sources();
    check()?;
    match selected {
        Some(selected) => selected.validate()?,
        None => ensure!(
            std::fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
            "Source was replaced; select it again"
        ),
    }
    if let Some(worker) = &lock.worker {
        worker.check_mutations_saved()?;
    }
    let index = store.library_to_edit()?;
    let book = checked_source(&index, id, path)?;
    store.admit_book_mutation(&mut lock, book)?;
    protect_book_source(path, store)?;
    check()?;
    store.unlink_admitted(&lock, id, path)?;
    log::info!("deleted {}", path.display());
    // The confirmation promises the reading progress goes too, and a
    // leftover sidecar would hide a folder this delete just emptied.
    // Shared sources may have another reader's data beside them. Delete only
    // the explicitly selected book and this fork's own reading state.
    let sidecar_error = delete_sidecar(path).err();
    if let Some(e) = &sidecar_error {
        log::warn!("deleting sidecar of {}: {e:#}", path.display());
    }
    let state_error = store.remove_book_locked(&mut lock, id).err();
    if let Some(e) = &state_error {
        log::warn!("removing reading state of {}: {e}", path.display());
    }
    let mut changes = vec![super::PathChange::Remove(path.to_owned())];
    if let Some(parent) = path.parent().filter(|p| is_empty(p)) {
        changes.push(super::PathChange::AddEmpty(parent.to_owned()));
    }
    Ok(BookDeletion { changes, sidecar_error, state_error })
}

pub(crate) fn remove_deleted_state(store: &Store, id: &str, source: &Path) -> Result<()> {
    let mut lock = store.lock_books();
    remove_deleted_state_locked(store, &mut lock, id, source)
}
pub(crate) fn remove_deleted_state_locked(
    store: &Store,
    lock: &mut crate::store::BookWrite,
    id: &str,
    source: &Path,
) -> Result<()> {
    match std::fs::symlink_metadata(source) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
        Ok(_) => bail!("Source is present or replaced; retaining reading state"),
    }
    // Absence after partial recursion is not yet durable. A missing immediate
    // parent requires acknowledging its removal in the nearest surviving ancestor.
    crate::store::acknowledge_removal(source)?;
    store.remove_book_locked(lock, id)
}

/// The caller removes the returned books from its view; covers belong to the
/// worker. Only books whose files are gone lose their reading state, so a book
/// that a failed delete left in place keeps its progress.
#[cfg(test)]
pub fn delete_folder(path: &Path, index: &LibraryIndex, store: &Store) -> Deletion {
    let mut lock = store.lock_books();
    delete_folder_locked(path, index, store, &mut lock)
}
pub(crate) fn delete_folder_locked(
    path: &Path,
    index: &LibraryIndex,
    store: &Store,
    lock: &mut crate::store::BookWrite,
) -> Deletion {
    if crate::store::frozen(&store.root()) {
        return Deletion {
            books: Vec::new(),
            error: Some(anyhow::anyhow!("Application data is frozen")),
            state_errors: Vec::new(),
        };
    }
    if let Err(error) = check_tree(store, lock, index, path) {
        return Deletion { books: Vec::new(), error: Some(error), state_errors: Vec::new() };
    }
    for book in index.books.iter().filter(|b| b.path.starts_with(path)) {
        if let Err(error) =
            checked_source(index, &book.id, &book.path).and_then(|row| store.admit_book_mutation(lock, row))
        {
            return Deletion { books: Vec::new(), error: Some(error), state_errors: Vec::new() };
        }
    }
    if let Err(error) = protect_folder_source(path, store) {
        return Deletion { books: Vec::new(), error: Some(error), state_errors: Vec::new() };
    }
    let error = std::fs::remove_dir_all(path)
        .context("Couldn't delete folder")
        .and_then(|()| crate::store::acknowledge_removal(path))
        .err();
    let books: Vec<_> = index
        .books
        .iter()
        .filter(|b| b.path.starts_with(path))
        .filter(|b| {
            error.is_none()
                || std::fs::symlink_metadata(&b.path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        })
        .map(|b| (b.id.clone(), b.path.clone()))
        .collect();
    let state_errors = books
        .iter()
        .filter_map(|(id, path)| {
            remove_deleted_state_locked(store, lock, id, path).err().map(|e| format!("Reading state {id}: {e:#}"))
        })
        .collect();
    Deletion { books, error, state_errors }
}

/// A batch uses filesystem paths captured by the confirmation; it never deletes
/// newly discovered items merely because a list changed in the meantime.
#[derive(Clone, Debug)]
pub enum DeleteItem {
    Book { id: String, path: PathBuf },
    Folder(PathBuf),
}
impl DeleteItem {
    pub fn book(book: &super::Book) -> Self {
        Self::Book { id: book.id.clone(), path: book.path.clone() }
    }
    fn path(&self) -> &Path {
        match self {
            Self::Book { path, .. } => path,
            Self::Folder(path) => path,
        }
    }
}

pub fn selection_contents(items: &[DeleteItem], text_files: &TextFiles) -> Result<Contents> {
    let items = unique_items(items.to_vec(), |i| i.path().to_owned(), |i| matches!(i, DeleteItem::Folder(_)));
    let mut total = Contents::default();
    for item in &items {
        match item {
            DeleteItem::Book { .. } => total.books += 1,
            DeleteItem::Folder(path) => {
                let contents = count_contents(path, text_files)?;
                total.books += contents.books;
                total.folders += contents.folders + 1;
                total.other_files += contents.other_files;
            }
        }
    }
    Ok(total)
}

#[derive(Default)]
pub struct BatchDeletion {
    pub deleted: usize,
    pub remaining: Vec<DeleteItem>,
    pub removed_books: Vec<String>,
    pub changes: Vec<super::PathChange>,
    pub errors: Vec<String>,
    /// Deleted books whose KOReader sidecar stayed behind. Like a single book
    /// delete, these count as deleted: the book itself is gone.
    pub sidecar_errors: Vec<String>,
    pub state_errors: Vec<String>,
}
/// Continue after failures and return one index batch, including books already
/// removed by a partially failed folder deletion. Parents are checked only after
/// all items, so deleting their last children keeps them visible immediately.
#[cfg(test)]
pub fn delete_selection(items: &[DeleteItem], index: &LibraryIndex, store: &Store) -> BatchDeletion {
    let mut lock = store.lock_books();
    delete_selection_locked(items, index, store, &mut lock)
}
pub(crate) fn delete_selection_locked(
    items: &[DeleteItem],
    index: &LibraryIndex,
    store: &Store,
    lock: &mut crate::store::BookWrite,
) -> BatchDeletion {
    let items = unique_items(items.to_vec(), |i| i.path().to_owned(), |i| matches!(i, DeleteItem::Folder(_)));
    let mut result = BatchDeletion::default();
    let mut parents = std::collections::BTreeSet::new();
    for item in &items {
        let path = item.path();
        if let Some(parent) = path.parent() {
            parents.insert(parent.to_owned());
        }
        let error = match item {
            DeleteItem::Book { id, .. } => {
                match check_tree(store, lock, index, path)
                    .and_then(|()| checked_source(index, id, path))
                    .and_then(|row| store.admit_book_mutation(lock, row))
                    .and_then(|_| protect_book_source(path, store))
                    .and_then(|()| store.unlink_admitted(lock, id, path))
                {
                    Err(error) => Some(error),
                    Ok(()) => {
                        result.changes.push(super::PathChange::Remove(path.to_owned()));
                        result.removed_books.push(id.clone());
                        if let Err(e) = delete_sidecar(path) {
                            log::warn!("deleting sidecar of {}: {e:#}", path.display());
                            result.sidecar_errors.push(format!("{}: {e:#}", path.display()));
                        }
                        // The worker retries this for every removed book.
                        if let Err(e) = store.remove_book_locked(lock, id) {
                            result.state_errors.push(format!("Reading state {id}: {e:#}"));
                        }
                        None
                    }
                }
            }
            DeleteItem::Folder(path) => {
                let deletion = delete_folder_locked(path, index, store, lock);
                result.state_errors.extend(deletion.state_errors);
                result.removed_books.extend(deletion.books.iter().map(|(id, _)| id.clone()));
                if deletion.error.is_none() {
                    result.changes.push(super::PathChange::Remove(path.clone()));
                } else {
                    result.changes.extend(deletion.books.into_iter().map(|(_, p)| super::PathChange::Remove(p)));
                    result.changes.extend(
                        index
                            .empty_folders
                            .iter()
                            .filter(|p| p.starts_with(path))
                            .filter(|p| {
                                std::fs::symlink_metadata(p).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                            })
                            .cloned()
                            .map(super::PathChange::Remove),
                    );
                }
                deletion.error
            }
        };
        if let Some(error) = error {
            if std::fs::symlink_metadata(path).is_ok() {
                result.remaining.push(item.clone());
            }
            result.errors.push(format!("{}: {error:#}", path.display()));
        } else {
            result.deleted += 1;
        }
    }
    result.changes.extend(parents.into_iter().filter(|p| is_empty(p)).map(super::PathChange::AddEmpty));
    result
}

/// Clash policy applies to both the book name and its reserved sidecar name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClashChoice {
    Skip,
    KeepBoth,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoveItem {
    Book(PathBuf),
    Folder(PathBuf),
}
impl MoveItem {
    pub fn path(&self) -> &Path {
        match self {
            Self::Book(p) | Self::Folder(p) => p,
        }
    }
    pub fn move_to(&self, destination: &Path, choice: Option<ClashChoice>, store: &Store) -> Result<MoveOutcome> {
        let protect = |target: &Path| protect_library_namespace(target, &store.root(), false);
        match self {
            Self::Book(path) if external_library_path(path) || external_library_path(destination) => {
                // Shared .sdr belongs to another reader. Reserve its name at
                // the destination and never move or merge it with this book.
                let outcome = move_target(path, destination, true, choice, |target| target_free(target, true))?;
                if let MoveOutcome::Moved(target) = &outcome {
                    protect(target)?;
                    rename_free(path, target).context("Couldn't move book")?;
                    acknowledge_move(path, target)?;
                }
                Ok(outcome)
            }
            Self::Book(path) => move_book_with(path, destination, choice, |from, to| {
                if from == path {
                    protect(to).and_then(|()| protect(&sidecar(to))).map_err(std::io::Error::other)?;
                }
                rename_free(from, to)
            }),
            Self::Folder(path) => move_folder_checked(path, destination, choice, protect),
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum MoveOutcome {
    Clash,
    Skipped,
    Moved(PathBuf),
}
fn occupied(path: &Path) -> Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
pub(crate) fn target_free(path: &Path, book: bool) -> Result<bool> {
    // Reserve a sidecar name even for a book without one: an orphan sidecar
    // must never become associated with the incoming book.
    Ok(!occupied(path)? && (!book || !occupied(&sidecar(path))?))
}
/// `stem` cut at a character boundary to at most `max` bytes.
fn fit_stem(stem: &std::ffi::OsStr, max: usize) -> std::ffi::OsString {
    if stem.len() <= max {
        return stem.to_os_string();
    }
    let text = stem.to_string_lossy();
    let mut end = max.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].into()
}
pub fn next_free_name(parent: &Path, name: &std::ffi::OsStr, book: bool) -> Result<PathBuf> {
    // A book keeps its whole extension: `Book (2).fb2.zip`.
    let (stem, extension) = match name.to_str().map(super::format::split_name) {
        _ if !book => (name, None),
        Some((stem, ext)) => (std::ffi::OsStr::new(stem), ext.map(std::ffi::OsStr::new)),
        None => (Path::new(name).file_stem().unwrap_or(name), Path::new(name).extension()),
    };
    for n in 2u64.. {
        let number = format!(" ({n})");
        // A book's `.sdr` sidecar name must fit too, even beside a shorter
        // extension (`.md`) or none.
        let suffix = extension.map_or(0, |e| e.len() + 1);
        let tail = number.len() + if book { suffix.max(".sdr".len()) } else { suffix };
        let mut numbered = fit_stem(stem, MAX_NAME_BYTES.saturating_sub(tail));
        numbered.push(&number);
        if let Some(extension) = extension {
            numbered.push(".");
            numbered.push(extension);
        }
        let candidate = parent.join(numbered);
        if target_free(&candidate, book)? {
            return Ok(candidate);
        }
    }
    bail!("No free name available")
}
/// `free` checks the plain target name; numbered names must be entirely free.
fn move_target(
    path: &Path,
    destination: &Path,
    book: bool,
    choice: Option<ClashChoice>,
    free: impl Fn(&Path) -> Result<bool>,
) -> Result<MoveOutcome> {
    let source = std::fs::canonicalize(path).context("The source no longer exists")?;
    let dest = std::fs::canonicalize(destination).context("The destination no longer exists")?;
    ensure!(dest.is_dir(), "Choose a destination folder");
    ensure!(source.parent() != Some(dest.as_path()), "Choose a different folder");
    if !book {
        ensure!(!dest.starts_with(&source), "Cannot move a folder inside itself");
    }
    let meta = std::fs::symlink_metadata(path)?;
    ensure!(if book { meta.is_file() } else { meta.is_dir() }, "The source has changed");
    let name = path.file_name().context("Cannot move a library root")?;
    let target = destination.join(name);
    if free(&target)? {
        return Ok(MoveOutcome::Moved(target));
    }
    match choice {
        None => Ok(MoveOutcome::Clash),
        Some(ClashChoice::Skip) => Ok(MoveOutcome::Skipped),
        Some(ClashChoice::KeepBoth) => Ok(MoveOutcome::Moved(next_free_name(destination, name, book)?)),
    }
}
/// Refuse replacement atomically where available. Kindle's FUSE mount rejects
/// RENAME_NOREPLACE, so recheck immediately before ordinary rename there, as for
/// folder renaming. That fallback cannot exclude a concurrent external writer.
pub(crate) fn rename_free(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let from_c = std::ffi::CString::new(from.as_os_str().as_bytes())?;
    let to_c = std::ffi::CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both C strings live through the syscall; it retains no pointers.
    #[cfg(target_os = "linux")]
    let result = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            from_c.as_ptr(),
            libc::AT_FDCWD,
            to_c.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    // Darwin's exclusive rename preserves the same no-replacement guarantee.
    // SAFETY: both C strings outlive the call, which retains no pointers.
    #[cfg(target_vendor = "apple")]
    let result = unsafe { libc::renamex_np(from_c.as_ptr(), to_c.as_ptr(), libc::RENAME_EXCL) };
    if result == 0 {
        return Ok(());
    }
    let error = std::io::Error::last_os_error();
    if matches!(error.raw_os_error(), Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP)) {
        return rename_checked(from, to);
    }
    Err(error)
}
fn rename_checked(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(to) {
        Ok(_) => return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    std::fs::rename(from, to)
}
/// Move the book and KOReader data together. Never copy across filesystems.
#[derive(Debug)]
pub struct IncompleteMove {
    pub target: PathBuf,
    pub message: String,
}
impl std::fmt::Display for IncompleteMove {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}. Current path: {}", self.message, self.target.display())
    }
}
impl std::error::Error for IncompleteMove {}

#[cfg(test)]
pub fn move_book(path: &Path, destination: &Path, choice: Option<ClashChoice>) -> Result<MoveOutcome> {
    move_book_with(path, destination, choice, rename_free)
}
fn move_book_with(
    path: &Path,
    destination: &Path,
    choice: Option<ClashChoice>,
    mut rename: impl FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<MoveOutcome> {
    // Read the sidecar before touching anything, so a failed read changes nothing.
    let data = book_data(path)?;
    let free = |target: &Path| -> Result<bool> {
        Ok(!occupied(target)? && (!occupied(&sidecar(target))? || joins_sidecar(target, data.as_ref())?))
    };
    let outcome = move_target(path, destination, true, choice, free)?;
    let MoveOutcome::Moved(target) = &outcome else { return Ok(outcome) };
    let to = sidecar(target);
    // Only a sidecar `joins_sidecar` accepted can be in the way here.
    let join = occupied(&to)?;
    rename(path, target).context("Couldn't move book")?;
    let Some(data) = data else {
        acknowledge_move(path, target)?;
        return Ok(outcome);
    };
    let moved = if data.whole && !join {
        rename(&data.dir, &to).map_err(|e| DataError::Restored(e.into()))
    } else {
        move_files(&data.files, &to, !join, &mut rename)
    };
    match moved {
        Ok(()) => {
            if data.whole && join {
                // Emptied by the move. A leftover hidden `.sdr` is harmless.
                let _ = std::fs::remove_dir(&data.dir);
            }
            acknowledge_move(&data.dir, &to)
                .map_err(|error| IncompleteMove { target: target.clone(), message: format!("{error:#}") })?;
            acknowledge_move(path, target)?;
            Ok(outcome)
        }
        // Keep the book with the files that did move rather than split them twice.
        Err(DataError::Stranded(error)) => {
            Err(IncompleteMove { target: target.clone(), message: format!("{error:#}") }.into())
        }
        Err(DataError::Restored(error)) => {
            if let Err(rollback) = rename(target, path) {
                return Err(IncompleteMove {
                    target: target.clone(),
                    message: format!("Couldn't move KOReader data: {error:#}; couldn't restore book: {rollback}"),
                }
                .into());
            }
            bail!("Couldn't move KOReader data; book restored: {error:#}");
        }
    }
}
enum DataError {
    /// Nothing of the KOReader data moved.
    Restored(anyhow::Error),
    /// Some files moved and couldn't be put back.
    Stranded(anyhow::Error),
}
/// Moves sidecar entries into `dir`, creating it first when asked. On failure,
/// files already moved go back and a created folder is removed.
fn move_files(
    files: &[PathBuf],
    dir: &Path,
    create: bool,
    rename: &mut impl FnMut(&Path, &Path) -> std::io::Result<()>,
) -> std::result::Result<(), DataError> {
    if files.is_empty() {
        return Ok(());
    }
    if create {
        std::fs::create_dir(dir).map_err(|e| DataError::Restored(e.into()))?;
    }
    let mut moved: Vec<(&Path, PathBuf)> = Vec::new();
    for from in files {
        let to = dir.join(from.file_name().unwrap_or_default());
        if let Err(error) = rename(from, &to) {
            let restored = moved.iter().rev().all(|(from, to)| rename(to, from).is_ok());
            if restored {
                if create {
                    let _ = std::fs::remove_dir(dir);
                }
                return Err(DataError::Restored(error.into()));
            }
            return Err(DataError::Stranded(anyhow::anyhow!(
                "Couldn't move all KOReader data: {error}; some files are in {}",
                dir.display()
            )));
        }
        moved.push((from, to));
    }
    for (from, to) in moved {
        acknowledge_move(from, &to).map_err(DataError::Stranded)?;
    }
    Ok(())
}
#[cfg(test)]
pub fn move_folder(path: &Path, destination: &Path, choice: Option<ClashChoice>) -> Result<MoveOutcome> {
    move_folder_checked(path, destination, choice, |_| Ok(()))
}
fn move_folder_checked(
    path: &Path,
    destination: &Path,
    choice: Option<ClashChoice>,
    check: impl Fn(&Path) -> Result<()>,
) -> Result<MoveOutcome> {
    let outcome = move_target(path, destination, false, choice, |target| Ok(!occupied(target)?))?;
    if let MoveOutcome::Moved(target) = &outcome {
        check(target)?;
        rename_free(path, target).context("Couldn't move folder")?;
        acknowledge_move(path, target)?;
    }
    Ok(outcome)
}

/// KOReader keeps a book's progress and highlights in `Name.sdr` beside it.
pub fn sidecar(book: &Path) -> PathBuf {
    book.with_extension("sdr")
}

/// The format in a KOReader file name: `epub` for `metadata.epub.lua` and its
/// `.lua.old` backup.
fn metadata_format(name: &std::ffi::OsStr) -> Option<&str> {
    let rest = name.to_str()?.strip_prefix("metadata.")?;
    let format = rest.strip_suffix(".lua.old").or_else(|| rest.strip_suffix(".lua"))?;
    (!format.is_empty() && format != "sdr").then_some(format)
}

/// A book's KOReader data.
struct BookData {
    /// The sidecar folder.
    dir: PathBuf,
    /// What goes with the book: every entry when the book owns the sidecar, or
    /// only its `metadata.<ext>.lua` files when another format shares it.
    files: Vec<PathBuf>,
    whole: bool,
}

/// KOReader names a sidecar after the file name without its extension, so
/// `Book.epub` and `Book.pdf` in one folder share `Book.sdr`, each keeping its
/// own `metadata.<ext>.lua` there. The sidecar is shared when it holds another
/// format's metadata and that format's file is beside the book. Only the
/// sidecar is read, never the whole folder. Works whether or not the book
/// still exists. `None` when there is no sidecar folder; a plain file with
/// that name is not KOReader data. Any other read error stops the caller.
fn book_data(book: &Path) -> Result<Option<BookData>> {
    let dir = sidecar(book);
    match std::fs::symlink_metadata(&dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).context("Couldn't read KOReader data"),
    }
    let ext = book.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let (mut all, mut own, mut shared) = (Vec::new(), Vec::new(), false);
    for entry in std::fs::read_dir(&dir).context("Couldn't read KOReader data")? {
        let name = entry?.file_name();
        let path = dir.join(&name);
        match metadata_format(&name) {
            Some(format) if format == ext => own.push(path.clone()),
            Some(format) if occupied(&book.with_extension(format))? => shared = true,
            // A stale spelling of this book's extension, e.g. after `.EPUB` → `.epub`.
            Some(format) if format.eq_ignore_ascii_case(ext) => own.push(path.clone()),
            _ => {}
        }
        all.push(path);
    }
    let mut files = if shared { own } else { all };
    files.sort();
    Ok(Some(BookData { dir, files, whole: !shared }))
}

/// Whether a book moving to `target` can share the sidecar already there: one
/// that belongs to another format of the same book beside `target`, holds
/// nothing for this book's format and has none of the incoming file names.
/// Moving `Book.epub` and then `Book.pdf` keeps their sidecar together.
fn joins_sidecar(target: &Path, data: Option<&BookData>) -> Result<bool> {
    let dir = sidecar(target);
    if !std::fs::symlink_metadata(&dir)?.is_dir() {
        return Ok(false);
    }
    let ext = target.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let incoming = data.map_or(&[][..], |d| &d.files[..]);
    let mut other = false;
    for entry in std::fs::read_dir(&dir)? {
        let name = entry?.file_name();
        if incoming.iter().any(|f| f.file_name() == Some(&name)) {
            return Ok(false);
        }
        if let Some(format) = metadata_format(&name) {
            if format.eq_ignore_ascii_case(ext) {
                return Ok(false);
            }
            other |= occupied(&target.with_extension(format))?;
        }
    }
    Ok(other)
}

/// Removes a deleted book's KOReader sidecar, if it has one. A sidecar shared
/// with another format of the same book loses only this book's files.
pub fn delete_sidecar(book: &Path) -> Result<()> {
    if external_library_path(book) {
        return Ok(());
    }
    let Some(data) = book_data(book)? else { return crate::store::acknowledge_removal(&sidecar(book)) };
    if data.whole {
        std::fs::remove_dir_all(&data.dir).context("Couldn't remove KOReader data")?;
        return crate::store::acknowledge_removal(&data.dir);
    }
    for file in data.files {
        remove_file_acknowledged(&file).context("Couldn't remove KOReader data")?;
    }
    crate::store::acknowledge_directory(&data.dir)
}

/// Dotfiles do not make a folder nonempty. Any visible entry, including a
/// sidecar or unsupported book, does. Inaccessible folders are never called empty.
pub fn is_empty(path: &Path) -> bool {
    std::fs::read_dir(path).is_ok_and(|mut entries| {
        entries.all(|entry| entry.is_ok_and(|e| e.file_name().to_string_lossy().starts_with('.')))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Position;
    use crate::library::worker::scan;
    use crate::store::BookState;

    fn temp_root(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ))
    }
    #[test]
    fn new_folder_rechecks_enrollment_permissions_and_the_selected_parent() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().canonicalize()?;
        let store = Store::at(dir.join("data"));
        let parent = dir.join("fixture-kindle/mnt/us/documents/epub-redesign");
        std::fs::create_dir_all(&parent)?;
        store.save_library_folders(vec![parent.clone()])?;
        let roots = store.library_folders();
        let identity = Identity::read(&parent)?;
        let _owner = store.lock_books();
        crate::transfer::check_library_destination(&parent, &roots)?;
        let child = create_library_folder(&parent, "  Tiểu thuyết  ", &identity, &store)?;
        assert!(child.is_dir() && child == parent.join("Tiểu thuyết"));
        assert!(create_library_folder(&parent, "Tiểu thuyết", &identity, &store).is_err());
        crate::transfer::check_library_destination(&child, &roots)?;
        assert!(crate::transfer::check_library_destination(&dir, &roots).is_err());
        assert!(crate::transfer::check_library_destination(&child, &[]).is_err());
        let mut perms = child.metadata()?.permissions();
        let original = perms.clone();
        perms.set_readonly(true);
        std::fs::set_permissions(&child, perms)?;
        assert!(crate::transfer::check_library_destination(&child, &roots).is_err());
        std::fs::set_permissions(&child, original)?;
        std::fs::rename(&parent, dir.join("original"))?;
        std::fs::create_dir(&parent)?;
        assert!(create_library_folder(&parent, "Stale", &identity, &store).is_err());
        assert!(!parent.join("Stale").exists());
        Ok(())
    }

    #[test]
    fn external_library_management_follows_enrollment_and_preserves_other_readers() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let us = tmp.path().canonicalize()?.join("fixture-kindle/mnt/us");
        let docs = us.join("documents");
        let store = Store::at(us.join("verso-redesign/data"));
        let original = docs.join("epub");
        let copy = docs.join("epub-redesign");
        for path in [&original, &copy] {
            std::fs::create_dir_all(path)?;
        }
        store.save_library_folders(vec![copy.clone()])?;
        assert!(watched_path(&original, &store.library_folders(), false).is_err());
        assert!(watched_path(&copy, &store.library_folders(), true).is_err());
        store.save_library_folders(vec![docs.clone()])?;
        let roots = store.library_folders();
        let mut book = super::super::selection_tests::book(7);
        book.path = original.join("Book.epub");
        std::fs::write(&book.path, b"book")?;
        let data = sidecar(&book.path);
        std::fs::create_dir(&data)?;
        std::fs::write(data.join("metadata.epub.lua"), b"keep")?;
        let dest = {
            let _owner = store.lock_books();
            let child = create_library_folder(&docs, "Shelf", &Identity::read(&docs)?, &store)?;
            protect_folder_source(&child, &store)?;
            let renamed = rename_folder(&child, "Renamed")?;
            watched_path(&copy, &roots, false)?;
            let MoveOutcome::Moved(dest) = MoveItem::Folder(renamed).move_to(&copy, None, &store)? else {
                unreachable!()
            };
            assert!(protect_folder_source(&original, &store).is_err());
            protect_book_source(&book.path, &store)?;
            watched_path(&dest, &roots, false)?;
            let MoveOutcome::Moved(target) = MoveItem::Book(book.path.clone()).move_to(&dest, None, &store)? else {
                unreachable!()
            };
            book.path = target;
            dest
        };
        let index = LibraryIndex { books: vec![book.clone()], ..Default::default() };
        store.save_library(&index)?;
        store.save_library_folders(vec![original.clone()])?;
        assert!(delete_book(&book.id, &book.path, &store).is_err());
        assert_eq!(std::fs::read(&book.path)?, b"book");
        store.save_library_folders(roots)?;
        let deletion = delete_book(&book.id, &book.path, &store)?;
        assert!(!book.path.exists());
        let mut updated = index;
        for change in deletion.changes {
            change.apply(&mut updated);
        }
        store.save_library(&updated)?;
        assert!(delete_folder(&dest, &updated, &store).error.is_none());
        assert!(!dest.exists());
        assert_eq!(std::fs::read(data.join("metadata.epub.lua"))?, b"keep");
        Ok(())
    }

    #[test]
    fn folder_cleanup_retains_progress_until_source_removal_is_acknowledged() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folder = dir.path().join("shelf");
        std::fs::create_dir(&folder)?;
        let source = folder.join("Book.epub");
        std::fs::write(&source, b"copied-book")?;
        let store = Store::at(dir.path().join("state"));
        let state = crate::store::BookState {
            position: crate::document::Position("retained-anchor".into()),
            ..Default::default()
        };
        store.save_book("book", &state)?;
        let mut book = super::super::selection_tests::book(0);
        book.id = "book".into();
        book.path = source.clone();
        let index = LibraryIndex { books: vec![book], ..Default::default() };
        crate::store::inject_atomic_fault(source.clone(), crate::store::AtomicFault::DirectorySync);
        let result = delete_folder(&folder, &index, &store);
        assert!(!source.exists() && !folder.exists());
        assert_eq!(result.state_errors.len(), 1);
        assert_eq!(store.book_checked("book")?.position, state.position);
        let record = store.root().join("books/book.json");
        let retained = std::fs::read(&record)?;
        std::fs::create_dir(&folder)?;
        std::fs::write(&source, b"replacement")?;
        assert!(remove_deleted_state(&store, "book", &source).is_err());
        crate::store::preservation_evidence("folder-cleanup-replacement", &retained, &std::fs::read(&record)?);
        std::fs::remove_file(&source)?;
        std::fs::remove_dir(&folder)?;
        crate::store::inject_atomic_fault(source.clone(), crate::store::AtomicFault::DirectorySync);
        assert!(remove_deleted_state(&store, "book", &source).is_err());
        assert!(store.book_state_to_edit("book")?.is_some());
        remove_deleted_state(&store, "book", &source)?;
        assert!(store.book_state_to_edit("book")?.is_none());
        Ok(())
    }

    #[test]
    fn sidecar_and_same_name_retries_cannot_skip_directory_acknowledgement() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let source = dir.path().join("Book.epub");
        let destination = dir.path().join("destination");
        std::fs::create_dir(&destination)?;
        std::fs::write(&source, b"copied-book")?;
        std::fs::create_dir(sidecar(&source))?;
        std::fs::write(sidecar(&source).join("metadata.epub.lua"), b"return {}")?;
        let target = destination.join("Book.epub");
        crate::store::inject_atomic_fault(sidecar(&target), crate::store::AtomicFault::DirectorySync);
        let error = move_book(&source, &destination, None).unwrap_err();
        assert_eq!(
            error.downcast_ref::<IncompleteMove>().unwrap().target,
            target,
            "sidecar failure must name the book"
        );
        let folder = dir.path().join("folder");
        std::fs::create_dir(&folder)?;
        crate::store::inject_atomic_fault(folder.clone(), crate::store::AtomicFault::DirectorySync);
        assert!(rename_folder(&folder, "folder").is_err());
        rename_folder(&folder, "folder")?;
        std::fs::write(target.with_extension("pdf"), b"other format")?;
        std::fs::write(sidecar(&target).join("metadata.pdf.lua"), b"other data")?;
        let own = sidecar(&target).join("metadata.epub.lua");
        crate::store::inject_atomic_fault(own, crate::store::AtomicFault::DirectorySync);
        assert!(delete_sidecar(&target).is_err());
        crate::store::inject_atomic_fault(sidecar(&target), crate::store::AtomicFault::DirectorySync);
        assert!(delete_sidecar(&target).is_err(), "empty own-file list must still sync");
        delete_sidecar(&target)?;
        assert_eq!(std::fs::read(sidecar(&target).join("metadata.pdf.lua"))?, b"other data");
        Ok(())
    }

    #[test]
    fn physical_mutation_sync_failure_is_not_a_successful_move_or_delete() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let source = dir.path().join("Book.epub");
        let destination = dir.path().join("destination");
        std::fs::create_dir(&destination)?;
        std::fs::write(&source, b"copied-book")?;
        let target = destination.join("Book.epub");
        crate::store::inject_atomic_fault(target.clone(), crate::store::AtomicFault::DirectorySync);
        let error = move_book(&source, &destination, None).unwrap_err();
        assert_eq!(error.downcast_ref::<IncompleteMove>().unwrap().target, target);
        assert!(!source.exists() && target.exists());
        let store = Store::at(dir.path().join("state"));
        store.save_book("book", &crate::store::BookState::default())?;
        let mut book = crate::library::selection_tests::book(0);
        book.id = "book".into();
        book.path = target.clone();
        store.save_library(&LibraryIndex { books: vec![book], ..Default::default() })?;
        crate::store::inject_atomic_fault(target.clone(), crate::store::AtomicFault::DirectorySync);
        assert!(delete_book("book", &target, &store).is_err());
        assert!(!target.exists());
        assert!(store.book_state_to_edit("book")?.is_some(), "unacknowledged source removal retains cleanup authority");
        crate::store::inject_atomic_fault(target.clone(), crate::store::AtomicFault::DirectorySync);
        assert!(delete_book("book", &target, &store).is_err());
        delete_book("book", &target, &store)?;
        assert!(store.book_state_to_edit("book")?.is_none());
        Ok(())
    }

    #[test]
    fn numbered_names_stay_within_the_name_limit() -> Result<()> {
        let root = temp_root("verso-long-name");
        std::fs::create_dir_all(&root)?;
        let name = format!("{}.epub", "é".repeat(125));
        let next = next_free_name(&root, std::ffi::OsStr::new(&name), true)?;
        let next = next.file_name().unwrap().to_str().unwrap().to_owned();
        assert!(next.len() <= MAX_NAME_BYTES && next.ends_with(" (2).epub"));
        // The sidecar's `.sdr` is longer than `.md`: it must fit as well.
        let name = format!("{}.md", "a".repeat(MAX_NAME_BYTES - 3));
        let next = next_free_name(&root, std::ffi::OsStr::new(&name), true)?;
        assert!(sidecar(&next).file_name().unwrap().len() <= MAX_NAME_BYTES);
        assert!(next.to_str().unwrap().ends_with(" (2).md"));
        // A two-part extension stays whole.
        let next = next_free_name(&root, std::ffi::OsStr::new("Tale.FB2.zip"), true)?;
        assert_eq!(next.file_name().unwrap(), "Tale (2).FB2.zip");
        Ok(())
    }
    #[test]
    fn moves_sidecars_folders_and_refuses_cycles_and_clashes() -> Result<()> {
        let root = temp_root("verso-file-moves");
        let source = root.join("Source");
        let dest = root.join("Destination");
        std::fs::create_dir_all(source.join("Tree/Child"))?;
        std::fs::create_dir_all(&dest)?;
        std::fs::write(source.join("Book.epub"), b"book")?;
        std::fs::create_dir(source.join("Book.sdr"))?;
        std::fs::write(source.join("Book.sdr/metadata.epub.lua"), b"reading data")?;
        std::fs::write(dest.join("Book.sdr"), b"orphan")?;
        assert_eq!(move_book(&source.join("Book.epub"), &dest, None)?, MoveOutcome::Clash);
        assert_eq!(move_book(&source.join("Book.epub"), &dest, Some(ClashChoice::Skip))?, MoveOutcome::Skipped);
        assert_eq!(
            move_book(&source.join("Book.epub"), &dest, Some(ClashChoice::KeepBoth))?,
            MoveOutcome::Moved(dest.join("Book (2).epub"))
        );
        assert_eq!(std::fs::read(dest.join("Book (2).sdr/metadata.epub.lua"))?, b"reading data");
        assert_eq!(std::fs::read(dest.join("Book.sdr"))?, b"orphan");
        std::fs::write(source.join("Plain.EPUB"), b"plain")?;
        assert_eq!(move_book(&source.join("Plain.EPUB"), &dest, None)?, MoveOutcome::Moved(dest.join("Plain.EPUB")));
        assert!(!dest.join("Plain.sdr").exists());
        let tree = source.join("Tree");
        assert!(move_folder(&tree, &tree.join("Child"), None).is_err());
        assert!(move_folder(&tree, &tree, None).is_err());
        assert!(move_folder(&tree, &source, None).is_err());
        std::fs::create_dir(dest.join("Tree"))?;
        std::fs::create_dir(dest.join("Tree (2)"))?;
        assert_eq!(move_folder(&tree, &dest, None)?, MoveOutcome::Clash);
        assert_eq!(move_folder(&tree, &dest, Some(ClashChoice::Skip))?, MoveOutcome::Skipped);
        assert_eq!(move_folder(&tree, &dest, Some(ClashChoice::KeepBoth))?, MoveOutcome::Moved(dest.join("Tree (3)")));
        assert!(dest.join("Tree (3)/Child").is_dir());
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn sidecar_failure_rolls_back_and_rename_never_overwrites() -> Result<()> {
        let root = temp_root("verso-move-rollback");
        std::fs::create_dir_all(root.join("Source/Book.sdr"))?;
        std::fs::create_dir_all(root.join("Dest"))?;
        let book = root.join("Source/Book.epub");
        std::fs::write(&book, b"book")?;
        let dest = root.join("Dest");
        let error = move_book_with(&book, &dest, None, |from, to| {
            if from == sidecar(&book) {
                Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
            } else {
                rename_free(from, to)
            }
        })
        .unwrap_err();
        assert!(error.to_string().contains("book restored"));
        assert!(book.exists() && sidecar(&book).exists() && !dest.join("Book.epub").exists());
        std::fs::write(dest.join("Book.epub"), b"existing")?;
        assert!(rename_free(&book, &dest.join("Book.epub")).is_err());
        assert!(rename_checked(&book, &dest.join("Book.epub")).is_err());
        assert_eq!(std::fs::read(dest.join("Book.epub"))?, b"existing");
        assert_eq!(std::fs::read(book)?, b"book");
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn batch_delete_continues_after_failure_and_keeps_survivor_progress() -> Result<()> {
        let root = temp_root("verso-batch-delete");
        std::fs::create_dir_all(root.join("blocked.epub"))?;
        std::fs::write(root.join("good.epub"), b"book")?;
        std::fs::create_dir_all(root.join("Folder"))?;
        std::fs::write(root.join("Folder/nested.epub"), b"book")?;
        // A sidecar that can't be removed: its locked folder holds a file.
        std::fs::write(root.join("kept.epub"), b"book")?;
        let locked = root.join("kept.sdr/locked");
        std::fs::create_dir_all(&locked)?;
        std::fs::write(locked.join("metadata.lua"), b"data")?;
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555))?;
        let mut books: Vec<_> = ["blocked.epub", "good.epub", "Folder/nested.epub", "kept.epub"]
            .iter()
            .enumerate()
            .map(|(i, path)| {
                let mut book = crate::library::selection_tests::book(i);
                book.path = root.join(path);
                book
            })
            .collect();
        let store = Store::at(root.join("state"));
        for book in &books {
            store.save_book(&book.id, &BookState { progress: 5200, ..Default::default() })?;
        }
        let mut index = LibraryIndex { books: books.clone(), ..Default::default() };
        let kept = books.pop().unwrap();
        let items = vec![
            DeleteItem::book(&books.remove(0)),
            DeleteItem::Folder(root.join("Folder")),
            DeleteItem::book(&books.remove(0)),
            DeleteItem::book(&kept),
        ];
        assert_eq!(
            selection_contents(&items, &TextFiles::default())?,
            Contents { books: 4, folders: 1, other_files: 0 }
        );
        let result = delete_selection(&items, &index, &store);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755))?;
        assert_eq!(result.deleted, 3, "a book whose sidecar stayed behind is still deleted");
        assert_eq!(result.errors.len(), 1);
        assert!(result.errors[0].contains("blocked.epub"));
        assert_eq!(result.sidecar_errors.len(), 1);
        assert!(result.sidecar_errors[0].contains("kept.epub"));
        assert!(!root.join("kept.epub").exists());
        assert_eq!(result.removed_books.len(), 3);
        for change in result.changes {
            change.apply(&mut index);
        }
        assert_eq!(index.books.len(), 1);
        assert_eq!(index.books[0].id, "0");
        assert_eq!(store.book("0").progress, 5200);
        assert_eq!(store.book("1").progress, 0);
        assert_eq!(store.book("2").progress, 0);
        assert_eq!(store.book("3").progress, 0);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn names_operations_counts_and_reading_identity() -> Result<()> {
        let root = temp_root("verso-folder-files");
        std::fs::create_dir_all(&root)?;
        for name in ["", "  ", ".", "..", ".hidden", "a/b", "null\0", "a\tb", "book.sdr", "a:b", "why?", "a\\b", "x|y"]
        {
            assert!(validate_name(&root, name).is_err(), "{name:?}");
        }
        let folder = create_folder(&root, "  Толкин  ")?;
        assert_eq!(folder.file_name().unwrap(), "Толкин");
        assert!(create_folder(&root, "Толкин").is_err());
        let occupied = create_folder(&root, "Occupied")?;
        assert!(rename_folder(&folder, "Occupied").is_err());
        assert!(occupied.exists(), "an empty destination must never be replaced");
        std::fs::create_dir(folder.join("nested"))?;
        std::fs::write(folder.join("nested/Book.EPUB"), b"book")?;
        std::fs::write(folder.join("nested/notes.md"), b"# Notes")?;
        std::fs::write(folder.join("essay.markdown"), b"# Essay")?;
        std::fs::write(folder.join("photo.jpg"), b"jpeg")?;
        std::fs::write(folder.join("readme.txt"), b"not a book")?;
        std::fs::create_dir(folder.join("Book.sdr"))?;
        std::fs::write(folder.join("Book.sdr/metadata.epub.lua"), b"progress")?;
        std::fs::write(folder.join(".DS_Store"), b"hidden")?;
        std::fs::create_dir(folder.join(".git"))?;
        std::fs::write(folder.join(".git/config"), b"hidden")?;
        let contents = count_contents(&folder, &TextFiles::default())?;
        // Sidecars and hidden entries are deleted but not named in the message,
        // and a text file the library doesn't list is an other file.
        assert_eq!(contents, Contents { books: 3, folders: 1, other_files: 2 });
        let store = Store::at(root.join("state"));
        let state = BookState { position: Position("exact-anchor".into()), progress: 4200, ..Default::default() };
        store.save_book("7", &state)?;
        let mut b = scan(&folder, &Default::default(), false, &|| false, |_| {}).unwrap().index.books.remove(0);
        b.id = "7".into();
        let mut index = LibraryIndex { books: vec![b], ..Default::default() };
        let renamed = rename_folder(&folder, "Tolkien")?;
        index.move_path(&folder, &renamed);
        assert_eq!(index.books[0].id, "7");
        assert_eq!(store.book("7").position, state.position);
        assert_eq!(store.book("7").progress, 4200);
        let rescanned = scan(&root, &index, false, &|| false, |_| {}).unwrap().index;
        assert_eq!(rescanned.books.iter().find(|b| b.available).unwrap().id, "7");
        assert_eq!(format!("{:#}", rename_folder(&root.join("missing"), "New").unwrap_err()), GONE);
        assert_eq!(format!("{:#}", create_folder(&root.join("missing"), "New").unwrap_err()), GONE);
        let missing = delete_folder(&root.join("missing"), &index, &store);
        assert!(missing.error.is_some() && missing.books.is_empty());
        assert_eq!(store.book("7").progress, 4200, "a failed removal retains progress");
        let deletion = delete_folder(&renamed, &index, &store);
        assert!(deletion.error.is_none());
        assert_eq!(deletion.books.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["7"]);
        index.remove_path(&renamed);
        assert!(index.books.is_empty() && !renamed.exists());
        assert_eq!(store.book("7").progress, 0);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn a_partial_delete_forgets_only_the_books_already_gone() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let root = temp_root("verso-partial-delete");
        let folder = root.join("Folder");
        let locked = folder.join("locked");
        std::fs::create_dir_all(&locked)?;
        // "gone.epub" models a book removed before the delete stopped.
        std::fs::write(locked.join("stays.epub"), b"book")?;
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555))?;
        let book = |id: &str, path: PathBuf| super::super::Book {
            id: id.into(),
            path,
            ..crate::library::selection_tests::book(0)
        };
        let index = LibraryIndex {
            books: vec![book("gone", folder.join("gone.epub")), book("stays", locked.join("stays.epub"))],
            ..Default::default()
        };
        let store = Store::at(root.join("state"));
        let state = BookState { progress: 1200, ..Default::default() };
        store.save_book("gone", &state)?;
        store.save_book("stays", &state)?;
        let deletion = delete_folder(&folder, &index, &store);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755))?;
        // Permissions don't stop root, so there is no partial delete to check.
        if deletion.error.is_some() {
            assert_eq!(deletion.books, [("gone".to_owned(), folder.join("gone.epub"))]);
            assert_eq!(store.book("gone").progress, 0);
            assert_eq!(store.book("stays").progress, 1200, "a book left in place keeps its progress");
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn sidecars_are_removed_with_their_book_only() -> Result<()> {
        let root = temp_root("verso-sidecar");
        std::fs::create_dir_all(root.join("Book.sdr"))?;
        std::fs::write(root.join("Book.sdr/metadata.epub.lua"), b"progress")?;
        std::fs::create_dir_all(root.join("Other.sdr"))?;
        assert_eq!(sidecar(&root.join("Book.epub")), root.join("Book.sdr"));
        delete_sidecar(&root.join("Book.epub"))?;
        assert!(!root.join("Book.sdr").exists() && root.join("Other.sdr").exists());
        delete_sidecar(&root.join("Missing.epub"))?;
        // A plain file with the sidecar's name is not KOReader data.
        std::fs::write(root.join("Note.sdr"), b"file")?;
        delete_sidecar(&root.join("Note.epub"))?;
        assert!(root.join("Note.sdr").exists());
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    /// `Book.epub` and `Book.pdf` beside each other share `Book.sdr`.
    fn shared_sidecar(dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir.join("Book.sdr"))?;
        std::fs::write(dir.join("Book.epub"), b"epub")?;
        std::fs::write(dir.join("Book.pdf"), b"pdf")?;
        for name in ["metadata.epub.lua", "metadata.epub.lua.old", "metadata.pdf.lua", "cover.jpg"] {
            std::fs::write(dir.join("Book.sdr").join(name), name)?;
        }
        Ok(())
    }
    #[test]
    fn a_shared_sidecar_keeps_the_other_formats_data() -> Result<()> {
        let root = temp_root("verso-shared-sidecar");
        let (source, dest) = (root.join("Source"), root.join("Dest"));
        shared_sidecar(&source)?;
        std::fs::create_dir_all(&dest)?;
        std::fs::write(dest.join("Book.epub"), b"existing")?;
        assert_eq!(
            move_book(&source.join("Book.epub"), &dest, Some(ClashChoice::KeepBoth))?,
            MoveOutcome::Moved(dest.join("Book (2).epub"))
        );
        assert_eq!(names(&dest.join("Book (2).sdr"))?, ["metadata.epub.lua", "metadata.epub.lua.old"]);
        assert_eq!(names(&source.join("Book.sdr"))?, ["cover.jpg", "metadata.pdf.lua"]);

        // A failure partway puts the moved files and the book back.
        let other = root.join("Other");
        shared_sidecar(&other)?;
        let book = other.join("Book.epub");
        let error = move_book_with(&book, &dest, Some(ClashChoice::KeepBoth), |from, to| {
            if from.ends_with("metadata.epub.lua.old") {
                Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
            } else {
                rename_free(from, to)
            }
        })
        .unwrap_err();
        assert!(error.to_string().contains("book restored"), "{error:#}");
        assert!(book.is_file() && other.join("Book.sdr/metadata.epub.lua").is_file());
        assert!(!dest.join("Book (3).epub").exists() && !dest.join("Book (3).sdr").exists());

        // Deleting one format removes only its own files.
        std::fs::remove_file(&book)?;
        delete_sidecar(&book)?;
        assert_eq!(names(&other.join("Book.sdr"))?, ["cover.jpg", "metadata.pdf.lua"]);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn both_formats_moved_together_keep_one_sidecar() -> Result<()> {
        let root = temp_root("verso-both-formats");
        let (source, dest) = (root.join("Source"), root.join("Dest"));
        shared_sidecar(&source)?;
        std::fs::create_dir_all(&dest)?;
        for name in ["Book.epub", "Book.pdf"] {
            assert_eq!(move_book(&source.join(name), &dest, None)?, MoveOutcome::Moved(dest.join(name)));
        }
        let all = ["cover.jpg", "metadata.epub.lua", "metadata.epub.lua.old", "metadata.pdf.lua"];
        assert_eq!(names(&dest.join("Book.sdr"))?, all);
        assert!(!source.join("Book.sdr").exists(), "the emptied source sidecar is removed");

        // A sidecar that already holds this format's data, or belongs to no
        // book beside it, is a clash rather than a merge.
        std::fs::write(source.join("Book.epub"), b"another")?;
        assert_eq!(move_book(&source.join("Book.epub"), &dest, None)?, MoveOutcome::Clash);
        std::fs::remove_file(dest.join("Book.epub"))?;
        std::fs::remove_file(dest.join("Book.pdf"))?;
        std::fs::remove_file(dest.join("Book.sdr/metadata.epub.lua"))?;
        std::fs::remove_file(dest.join("Book.sdr/metadata.epub.lua.old"))?;
        assert_eq!(move_book(&source.join("Book.epub"), &dest, None)?, MoveOutcome::Clash);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn unrelated_files_with_the_same_name_dont_share_a_sidecar() -> Result<()> {
        let root = temp_root("verso-sidecar-lookalike");
        let (source, dest) = (root.join("Source"), root.join("Dest"));
        std::fs::create_dir_all(source.join("Book.sdr"))?;
        std::fs::create_dir_all(&dest)?;
        // A cover, notes and a pdf whose KOReader data is gone are not formats
        // sharing the sidecar.
        for name in ["Book.epub", "Book.jpg", "Book.txt", "Book.pdf"] {
            std::fs::write(source.join(name), name)?;
        }
        for name in ["metadata.epub.lua", "custom_metadata.lua", "cover.png"] {
            std::fs::write(source.join("Book.sdr").join(name), name)?;
        }
        assert_eq!(move_book(&source.join("Book.epub"), &dest, None)?, MoveOutcome::Moved(dest.join("Book.epub")));
        assert_eq!(names(&dest.join("Book.sdr"))?, ["cover.png", "custom_metadata.lua", "metadata.epub.lua"]);
        assert!(!source.join("Book.sdr").exists());
        let book = dest.join("Book.epub");
        std::fs::write(dest.join("Book.jpg"), b"cover")?;
        std::fs::remove_file(&book)?;
        delete_sidecar(&book)?;
        assert!(!dest.join("Book.sdr").exists(), "a deleted book takes its whole sidecar");
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn koreader_data_that_cant_be_read_or_restored_stays_with_its_book() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let root = temp_root("verso-sidecar-errors");
        let (source, dest) = (root.join("Source"), root.join("Dest"));
        shared_sidecar(&source)?;
        std::fs::create_dir_all(&dest)?;
        // Moving the epub's .old backup fails, and so does putting its
        // metadata back: the book stays with the file that moved.
        let book = source.join("Book.epub");
        let error = move_book_with(&book, &dest, None, |from, to| {
            if from.ends_with("metadata.epub.lua.old") || to.ends_with("Source/Book.sdr/metadata.epub.lua") {
                Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
            } else {
                rename_free(from, to)
            }
        })
        .unwrap_err();
        assert!(error.to_string().contains("Current path:"), "{error:#}");
        assert!(dest.join("Book.epub").is_file() && dest.join("Book.sdr/metadata.epub.lua").is_file());

        // An unreadable sidecar stops the move before anything changes.
        let pdf = source.join("Book.pdf");
        std::fs::set_permissions(source.join("Book.sdr"), std::fs::Permissions::from_mode(0o000))?;
        let unreadable = std::fs::read_dir(source.join("Book.sdr")).is_err();
        let result = move_book(&pdf, &dest, None);
        std::fs::set_permissions(source.join("Book.sdr"), std::fs::Permissions::from_mode(0o755))?;
        // Permissions don't stop root, so there is no read error to check.
        if unreadable {
            assert!(result.is_err());
            assert!(pdf.is_file() && !dest.join("Book.pdf").exists());
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    fn names(dir: &Path) -> Result<Vec<std::ffi::OsString>> {
        let mut names = std::fs::read_dir(dir)?.map(|e| Ok(e?.file_name())).collect::<Result<Vec<_>>>()?;
        names.sort();
        Ok(names)
    }
}

#[cfg(test)]
mod management_tests {
    use super::*;

    #[test]
    fn execution_receipts_reject_replacements_roots_aliases_and_changed_hidden_contents() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("Library");
        let source = root.join("Source");
        std::fs::create_dir_all(&source)?;
        std::fs::write(source.join("notes.bin"), b"not a supported book")?;
        std::fs::create_dir(source.join("Only.sdr"))?;
        std::fs::write(source.join(".hidden"), b"hidden")?;
        let roots = vec![root.clone()];
        assert!(watched_path(&root, &roots, true).is_err());
        assert!(watched_path(temp.path(), &roots, true).is_err());
        assert!(watched_path(&source, &roots, true).is_ok());
        let items = vec![DeleteItem::Folder(source.clone())];
        let receipt = DeleteReceipt::capture(items.clone(), roots.clone())?;
        receipt.validate(roots.clone())?;
        assert!(receipt.validate(vec![source.clone()]).is_err());
        std::fs::write(source.join(".hidden"), b"changed hidden contents")?;
        assert!(receipt.validate(roots.clone()).is_err());
        assert!(source.join("notes.bin").exists(), "invalidating confirmation performs no deletion");
        let source_id = Identity::read(&source)?;
        std::fs::rename(&source, root.join("Original"))?;
        std::fs::create_dir(&source)?;
        assert!(source_id.validate().is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("Original"), root.join("Alias"))?;
            assert!(watched_path(&root.join("Alias"), &roots, true).is_err());
        }
        let contents = count_contents(&root.join("Original"), &TextFiles::default())?;
        assert_eq!(contents.books, 0);
        assert_eq!(contents.other_files, 1);
        Ok(())
    }

    #[test]
    fn overlapping_delete_counts_and_utf8_names_use_physical_entries() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let folder = root.join("Folder");
        std::fs::create_dir(&folder)?;
        let file = folder.join("Book.epub");
        std::fs::write(&file, b"book")?;
        let items = vec![
            DeleteItem::Book { id: "id".into(), path: file },
            DeleteItem::Folder(folder.clone()),
            DeleteItem::Folder(folder),
        ];
        let contents = selection_contents(&items, &TextFiles::default())?;
        assert_eq!((contents.books, contents.folders), (1, 1));
        assert!(validate_name(root, &"é".repeat(128)).is_err());
        assert!(validate_name(root, &("é".repeat(127) + "x")).is_ok());
        for name in ["", "   ", ".dot", "reserved.SDR", "bad/name", "bad\\name", "bad\nname"] {
            assert!(validate_name(root, name).is_err(), "{name:?}");
        }
        assert!(
            rename_folder(&root.join("Vanished"), "Vanished").is_err(),
            "unchanged names still require a real source"
        );
        Ok(())
    }
}

#[test]
fn nested_authority_is_not_a_library_folder_but_desktop_books_are_still_sources() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path().join("watched/data"));
    let root = store.root();
    for (folder, name) in [("stats", "books.json"), ("books", "id.json"), ("annotations", "book-id.json")] {
        let path = root.join(folder);
        std::fs::create_dir_all(&path)?;
        let state = path.join(name);
        std::fs::write(&state, b"retained")?;
        assert!(delete_folder(&path, &LibraryIndex::default(), &store).error.is_some());
        assert!(crate::platform::storage::protect_namespace_source(&state, &root).is_err());
        crate::store::preservation_evidence(&format!("r04-nested-{folder}"), b"retained", &std::fs::read(&state)?);
    }
    let mut book = crate::library::selection_tests::book(1);
    book.path = root.join("books/ordinary.epub");
    std::fs::write(&book.path, b"source")?;
    store.save_library(&LibraryIndex { books: vec![book.clone()], ..Default::default() })?;
    protect_library_namespace(&root.join("books"), &root, true)?;
    delete_book(&book.id, &book.path, &store)?;
    assert!(!book.path.exists());
    Ok(())
}

#[cfg(test)]
#[test]
fn active_namespace_and_lock_inode_survive_library_folder_delete() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let folder = dir.path().join("library/holder");
    let data = folder.join("data");
    std::fs::create_dir_all(data.join("books"))?;
    let file = data.join("books/original.json");
    let before = b"{\"position\":\"authoritative\"}";
    std::fs::write(&file, before)?;
    let store = Store::at(data.clone());
    let owner = crate::platform::storage::WriterAdmission::acquire(&data)?;
    let result = delete_folder(&folder, &LibraryIndex::default(), &store);
    assert!(result.error.is_some());
    assert!(result.books.is_empty());
    assert!(crate::platform::storage::protect_namespace_source(&folder, &data).is_err());
    assert!(crate::platform::storage::WriterAdmission::acquire(&data).is_err());
    crate::store::preservation_evidence("r02-native-folder-retains-namespace", before, &std::fs::read(file)?);
    drop(owner);
    Ok(())
}

#[test]
fn sidecar_namespace_blocks_single_and_batch_delete_before_source_removal() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let book = dir.path().join("Book.epub");
    std::fs::write(&book, b"original source")?;
    let data = sidecar(&book).join("data");
    std::fs::create_dir_all(&data)?;
    let store = Store::at(data.clone());
    let owner = crate::platform::storage::WriterAdmission::acquire(&data)?;
    assert!(delete_book("id", &book, &store).is_err());
    let result =
        delete_selection(&[DeleteItem::Book { id: "id".into(), path: book.clone() }], &LibraryIndex::default(), &store);
    assert!(result.removed_books.is_empty());
    assert!(protect_book_source(&book, &store).is_err()); // same admission used by Move
    assert!(crate::platform::storage::WriterAdmission::acquire(&data).is_err());
    crate::store::preservation_evidence(
        "r02-sidecar-retains-source-before-delete",
        b"original source",
        &std::fs::read(&book)?,
    );
    drop(owner);
    Ok(())
}

#[cfg(test)]
#[test]
fn protocol_authority_blocks_native_delete_before_unlink() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("book.epub");
    std::fs::write(&source, b"source")?;
    let store = Store::at(dir.path().join("state"));
    let state = store.book_path("book");
    std::fs::create_dir_all(state.parent().unwrap())?;
    // Unsupported newer envelope, not an activated protocol record.
    let bytes = br#"{"version":99,"pending":"preserve"}"#;
    std::fs::write(&state, bytes)?;
    let mut book = crate::library::selection_tests::book(0);
    book.id = "book".into();
    book.path = source.clone();
    store.save_library(&LibraryIndex { books: vec![book], ..Default::default() })?;
    assert!(delete_book("book", &source, &store).is_err());
    let result = delete_selection(
        &[DeleteItem::Book { id: "book".into(), path: source.clone() }],
        &store.library_to_edit()?,
        &store,
    );
    assert!(!result.errors.is_empty());
    assert!(store.remove_book("book").is_err());
    crate::store::preservation_evidence("r03-native-source", b"source", &std::fs::read(source)?);
    crate::store::preservation_evidence("r03-native-state", bytes, &std::fs::read(state)?);
    Ok(())
}

#[cfg(test)]
#[test]
fn stale_single_delete_cannot_follow_moved_library_identity() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path().join("state"));
    let old = dir.path().join("old.epub");
    let moved = dir.path().join("moved.epub");
    std::fs::write(&moved, b"original source")?;
    std::fs::write(&old, b"replacement source")?;
    let mut book = crate::library::selection_tests::book(0);
    book.id = "stable".into();
    book.path = moved;
    store.save_library(&LibraryIndex { books: vec![book], ..Default::default() })?;
    store.save_book("stable", &Default::default())?;
    assert!(delete_book("stable", &old, &store).is_err());
    let mut index = store.library_to_edit()?;
    let item = DeleteItem::Book { id: "stable".into(), path: old.clone() };
    let mut enrolled = crate::library::selection_tests::book(1);
    enrolled.path = old.clone();
    index.books.push(enrolled);
    let outcome = delete_selection(&[item], &index, &store);
    assert_eq!((outcome.deleted, outcome.errors.len()), (0, 1));
    assert!(outcome.changes.is_empty());
    crate::store::preservation_evidence("r03-stale-delete-replacement", b"replacement source", &std::fs::read(old)?);
    assert!(store.book_state_to_edit("stable")?.is_some());
    Ok(())
}

/// Checked admission for incumbent raw/resource owners. Caller holds BookWrite
/// from this decision through physical mutation; this is NOT a successful drain.
pub(crate) fn admit_unmanaged_mutation(store: &Store, lock: &crate::store::BookWrite, paths: &[&Path]) -> Result<()> {
    use crate::platform::storage::relative_namespace as within;
    use std::fs;
    let fail = || anyhow::anyhow!("Library source ownership is required. Use Library management for this operation.");
    if let Some(worker) = &lock.worker {
        worker.check_mutations_saved().map_err(|_| fail())?;
    }
    let index = store.library_to_edit().map_err(|_| fail())?;
    let resolved = |p: &Path| -> Result<PathBuf, anyhow::Error> {
        crate::platform::storage::resolved_destination(p).map_err(|_| fail())
    };
    let related = |a: &Path, b: &Path| within(a, b).is_some() || within(b, a).is_some();
    for path in paths {
        crate::transfer::protect_upload_source(path).map_err(|_| fail())?;
        let path = resolved(path)?;
        for book in &index.books {
            let source = resolved(&book.path)?;
            let sidecar = resolved(&sidecar(&book.path))?;
            if related(&path, &source) || related(&path, &sidecar) {
                return Err(fail());
            }
            // Hard-link aliases do not have the same canonical spelling.
            use std::os::unix::fs::MetadataExt;
            if let (Ok(a), Ok(b)) = (fs::metadata(&path), fs::metadata(&source))
                && a.dev() == b.dev()
                && a.ino() == b.ino()
            {
                return Err(fail());
            }
        }
        for root in store.library_folders() {
            let root = resolved(&root)?;
            if related(&path, &root) {
                let listed = crate::library::format::BookFormat::listed(&path, &store.settings().text_files(), || {
                    fs::metadata(&path).ok().map(|m| m.len())
                });
                // Unindexed/replaced eligible sources have no checked raw
                // mutation authority either. New ordinary uploads still work.
                if path.exists() && listed {
                    return Err(fail());
                }
                // Sidecar ownership comes from a real eligible sibling,
                // never from the .sdr basename alone.
                for dir in path.ancestors().filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sdr"))) {
                    if let Some(parent) = dir.parent() {
                        for entry in fs::read_dir(parent).map_err(|_| fail())? {
                            let source = entry.map_err(|_| fail())?.path();
                            if source.is_file()
                                && crate::library::format::BookFormat::is_book(&source)
                                && sidecar(&source) == dir
                            {
                                return Err(fail());
                            }
                        }
                    }
                }
                if path.is_dir() {
                    let mut dirs = vec![if within(&root, &path).is_some() { root.clone() } else { path.clone() }];
                    while let Some(dir) = dirs.pop() {
                        for entry in fs::read_dir(dir).map_err(|_| fail())? {
                            let entry = entry.map_err(|_| fail())?;
                            let kind = entry.file_type().map_err(|_| fail())?;
                            if kind.is_dir() {
                                dirs.push(entry.path());
                            } else if kind.is_file()
                                && crate::library::format::BookFormat::listed(
                                    &entry.path(),
                                    &store.settings().text_files(),
                                    || entry.metadata().ok().map(|m| m.len()),
                                )
                            {
                                return Err(fail());
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn folder_move_checks_exact_record_destination_before_rename() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path().join("data"));
    let dest = store.root().join("books");
    std::fs::create_dir_all(&dest)?;
    let source = dir.path().join("id.json");
    std::fs::create_dir(&source)?;
    let item = MoveItem::Folder(source.clone());
    assert!(item.move_to(&dest, None, &store).is_err());
    assert!(source.exists() && !dest.join("id.json").exists());
    Ok(())
}
