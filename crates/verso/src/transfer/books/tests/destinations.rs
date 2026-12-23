//! Upload destinations: library folders only, new folders, and the default
//! folder.

use super::*;

#[test]
fn enforces_destinations_inside_library_folders_and_supports_new_folder() {
    let env = Env::new();
    let bytes = epub_bytes("Valid", "Author", &[]);
    // Outside library root.
    assert_eq!(env.upload(&env.outside_dir, "a.epub", &bytes).0, 403);
    // Traversal via `..`.
    let traversal = env.library_dir.join("../outside");
    assert_eq!(env.upload(&traversal, "a.epub", &bytes).0, 403);
    // Hidden folder and .sdr folder inside library root.
    let hidden = env.library_dir.join(".hidden");
    let sidecar = env.library_dir.join("Book.sdr");
    std::fs::create_dir(&hidden).unwrap();
    std::fs::create_dir(&sidecar).unwrap();
    assert_eq!(env.upload(&hidden, "a.epub", &bytes).0, 403);
    assert_eq!(env.upload(&sidecar, "a.epub", &bytes).0, 403);
    // The same folder on FAT, which drops the trailing dot.
    let alias = env.library_dir.join("Book.sdr.");
    std::fs::create_dir(&alias).unwrap();
    assert_eq!(env.upload(&alias, "a.epub", &bytes).0, 403);
    // Symlink inside library pointing outside.
    #[cfg(unix)]
    {
        let escape = env.library_dir.join("escape");
        std::os::unix::fs::symlink(&env.outside_dir, &escape).unwrap();
        assert_eq!(env.upload(&escape, "a.epub", &bytes).0, 403);
    }
    // Missing folder.
    assert_eq!(env.upload(&env.library_dir.join("Missing"), "a.epub", &bytes).0, 404);

    // New folder validates parent and name rules.
    let (status, _) = env.json(
        "POST",
        "/api/books/mkdir",
        serde_json::to_vec(&json!({ "parent": env.outside_dir, "name": "Nope" })).unwrap().as_slice(),
    );
    assert_eq!(status, 403);
    let (status, _) = env.json(
        "POST",
        "/api/books/mkdir",
        serde_json::to_vec(&json!({ "parent": env.library_dir, "name": ".secret" })).unwrap().as_slice(),
    );
    assert_eq!(status, 400);
    let (status, created) = env.json(
        "POST",
        "/api/books/mkdir",
        serde_json::to_vec(&json!({ "parent": env.library_dir, "name": "Literature" })).unwrap().as_slice(),
    );
    assert_eq!(status, 201);
    let lit = env.library_dir.join("Literature");
    assert_eq!(created["path"], lit.to_str().unwrap());
    assert_eq!(created["label"], "Literature");
    // Duplicate folder returns 409.
    let (status, _) = env.json(
        "POST",
        "/api/books/mkdir",
        serde_json::to_vec(&json!({ "parent": env.library_dir, "name": "Literature" })).unwrap().as_slice(),
    );
    assert_eq!(status, 409);

    // Uploading into the new folder works and enters it in the index.
    let (status, book) = env.upload(&lit, "Middlemarch.epub", &bytes);
    assert_eq!(status, 201);
    assert_eq!(book["folder"], lit.to_str().unwrap());
    assert_eq!(book["group"], "Literature");
}

/// On FAT storage `HIDDEN~1` is another spelling of `.hidden`, and
/// `canonicalize` keeps it. The test storage can't make them one folder, so
/// the listing leaves out names holding `~`, as FAT's listing would.
#[test]
fn destinations_must_be_spelled_as_their_folder_lists_them() {
    fn fat_listing(dir: &Path) -> io::Result<Vec<String>> {
        Ok(crate::transfer::files::list_names(dir)?.into_iter().filter(|n| !n.contains('~')).collect())
    }
    let env = Env::new();
    let roots = [env.library_dir.clone()];
    std::fs::create_dir_all(env.library_dir.join("HIDDEN~1/data")).unwrap();
    std::fs::create_dir_all(env.library_dir.join("Novels/Old~1")).unwrap();
    for folder in ["HIDDEN~1", "HIDDEN~1/data", "Novels/Old~1"] {
        let path = env.library_dir.join(folder);
        let refused = validate_destination(path.to_str().unwrap(), &roots, fat_listing);
        assert_eq!(refused.map_err(|e| e.0), Err(400), "{folder}");
    }
    // A link spelled as listed still leads to the unlisted spelling.
    std::os::unix::fs::symlink(env.library_dir.join("HIDDEN~1"), env.library_dir.join("Shelf")).unwrap();
    let shelf = env.library_dir.join("Shelf");
    assert_eq!(validate_destination(shelf.to_str().unwrap(), &roots, fat_listing).map_err(|e| e.0), Err(403));
    let novels = env.library_dir.join("Novels");
    assert_eq!(validate_destination(novels.to_str().unwrap(), &roots, fat_listing), Ok(novels.clone()));
}

#[test]
fn uploads_go_to_the_library_folder_with_the_most_books_by_default() {
    let env = Env::new();
    let roots = [env.outside_dir.join("missing"), env.outside_dir.clone(), env.library_dir.clone()];
    let default = || destination_folders(&env.worker.current(), &roots[1..]).0;
    assert_eq!(default(), Some(env.outside_dir.clone()), "the first one in an empty library");
    assert_eq!(
        destination_folders(&env.worker.current(), &[roots[0].clone(), roots[2].clone()]).0,
        Some(env.library_dir.clone())
    );
    // Books in subfolders count.
    let sub = env.library_dir.join("Novels");
    std::fs::create_dir(&sub).unwrap();
    assert_eq!(env.upload(&sub, "Anna.epub", &epub_bytes("Anna Karenina", "Leo Tolstoy", &[])).0, 201);
    assert_eq!(default(), Some(env.library_dir.clone()));
}

#[test]
fn adjacent_book_records_cannot_be_created_as_folders() {
    let env = Env::new();
    let root = env.store.root().join("books");
    std::fs::create_dir_all(&root).unwrap();
    env.store.save_library_folders(vec![root.clone()]).unwrap();
    for name in ["id.json", "id.JSON", " id.json.tmp "] {
        let (status, _) =
            env.json("POST", "/api/books/mkdir", &serde_json::to_vec(&json!({"parent":root,"name":name})).unwrap());
        assert_eq!(status, 409);
        assert!(!root.join(name.trim()).exists());
    }
    let (status, _) =
        env.json("POST", "/api/books/mkdir", &serde_json::to_vec(&json!({"parent":root,"name":"Essays"})).unwrap());
    assert_eq!(status, 201);
}

#[test]
fn real_directory_permissions_control_upload_check_and_selected_deletion() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new();
    let (status, book) = env.upload(&env.library_dir, "Selected.epub", &epub_bytes("Selected", "Author", &[]));
    assert_eq!(status, 201);
    let neighbor = env.library_dir.join("untouched.txt");
    std::fs::write(&neighbor, b"neighbor must survive").unwrap();
    std::fs::set_permissions(&env.library_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    let upload = env.upload(&env.library_dir, "New.epub", &epub_bytes("New", "Author", &[])).0;
    let deleted = env.json("DELETE", &format!("/api/books/{}", book["id"].as_str().unwrap()), b"").0;
    std::fs::set_permissions(&env.library_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(upload, 403);
    assert_eq!(deleted, 403);
    assert!(env.library_dir.join("Selected.epub").is_file());
    assert!(!env.library_dir.join("New.epub").exists());
    assert_eq!(std::fs::read(&neighbor).unwrap(), b"neighbor must survive");
    assert_eq!(env.json("DELETE", &format!("/api/books/{}", book["id"].as_str().unwrap()), b"").0, 200);
    assert_eq!(std::fs::read(neighbor).unwrap(), b"neighbor must survive");
}

#[test]
fn deletion_rechecks_configured_roots_and_refuses_an_in_library_symlink() {
    let env = Env::new();
    let (_, book) = env.upload(&env.library_dir, "Selected.epub", &epub_bytes("Selected", "Author", &[]));
    let id = book["id"].as_str().unwrap();
    env.store.save_library_folders(vec![env.outside_dir.clone()]).unwrap();
    assert_eq!(env.req("GET", &format!("/api/books/{id}"), b"").0, 403);
    assert_eq!(env.json("GET", "/api/books", b"").1["books"], json!([]));
    assert_eq!(env.json("DELETE", &format!("/api/books/{id}"), b"").0, 403);
    assert!(env.library_dir.join("Selected.epub").exists());
    env.store.save_library_folders(vec![env.library_dir.clone()]).unwrap();
    let real = env.library_dir.join("Real");
    std::fs::create_dir(&real).unwrap();
    let link = env.library_dir.join("Alias");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert_eq!(env.upload(&link, "Nope.epub", &epub_bytes("Nope", "Author", &[])).0, 403);
    assert!(!real.join("Nope.epub").exists());
}

#[test]
fn final_host_configured_documents_and_added_folder_roundtrip_preserves_neighbors() {
    let env = Env::new();
    let documents = env.library_dir.join("fixture-kindle/mnt/us/documents");
    let added = env.outside_dir.join("fixture-kindle/mnt/us/Added");
    for folder in [&documents, &added] {
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(folder.join("neighbor.bin"), b"unrelated owner file").unwrap();
    }
    env.store.save_library_folders(vec![documents.clone(), added.clone()]).unwrap();
    for (i, folder) in [&documents, &added].into_iter().enumerate() {
        let bytes = epub_bytes(&format!("Disposable {i}"), "Integration", &[]);
        let (status, book) = env.upload(folder, "Disposable.epub", &bytes);
        assert_eq!(status, 201);
        assert_eq!(std::fs::read(folder.join("Disposable.epub")).unwrap(), bytes);
        let id = book["id"].as_str().unwrap();
        assert!(env.worker.current().books.iter().any(|b| b.id == id && b.path == folder.join("Disposable.epub")));
        env.store.save_book(id, &BookState { progress: 2345, ..Default::default() }).unwrap();
        assert_eq!(env.json("DELETE", &format!("/api/books/{id}"), b"").0, 200);
        assert!(!folder.join("Disposable.epub").exists());
        assert!(!env.worker.current().books.iter().any(|b| b.id == id));
        assert_eq!(env.store.book(id).progress, 0);
        assert_eq!(std::fs::read(folder.join("neighbor.bin")).unwrap(), b"unrelated owner file");
    }
    assert_eq!(env.upload(&env.outside_dir, "Unconfigured.epub", &epub_bytes("No", "A", &[])).0, 403);
    assert!(!env.outside_dir.join("Unconfigured.epub").exists());
    assert_eq!(Store::at(env.store.root()).library_folders(), vec![documents, added]);
}
