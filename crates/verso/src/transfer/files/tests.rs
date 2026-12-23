//! Files tab: every permission class, path rules, names, uploads with and
//! without overwrite, rename, move, delete and downloads, through the real
//! server.

use super::*;
use crate::transfer::api::{Api, Context};
use crate::transfer::auth::Auth;
use crate::transfer::server::{Server, Timeouts};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Mutex;
use std::time::Duration;

#[derive(Default)]
struct Recorded {
    events: Mutex<Vec<Activity>>,
}

impl ActivitySink for Recorded {
    fn begin_receiving(&self, _name: String) -> u64 {
        1
    }
    fn finish_receiving(&self, _id: u64, received: Option<Activity>) {
        if let Some(a) = received {
            self.events.lock().unwrap().push(a);
        }
    }
    fn push(&self, activity: Activity) {
        self.events.lock().unwrap().push(activity);
    }
}

/// A Kindle-like storage root: `documents` is the library, Verso's data is
/// in `verso-redesign/data`, and there are KOReader, KUAL, jailbreak and system
/// folders.
struct Env {
    dir: tempfile::TempDir,
    root: PathBuf,
    store: Store,
    server: Server,
    cookie: String,
    library_changed: Arc<AtomicBool>,
    dictionaries_changed: Arc<AtomicBool>,
    activity: Arc<Recorded>,
}

fn s(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| (*p).to_owned()).collect()
}

impl Env {
    fn new() -> Self {
        Self::with_developer(false)
    }

    fn with_developer(developer: bool) -> Self {
        Self::build(developer, list_names)
    }

    fn with_listing(list: fn(&Path) -> io::Result<Vec<String>>) -> Self {
        Self::build(false, list)
    }

    fn build(developer: bool, list: fn(&Path) -> io::Result<Vec<String>>) -> Self {
        Self::scoped(developer, list, false)
    }

    fn scoped(developer: bool, list: fn(&Path) -> io::Result<Vec<String>>, isolated: bool) -> Self {
        Self::at_data_root(developer, list, isolated, "verso-redesign/data")
    }
    fn at_data_root(developer: bool, list: fn(&Path) -> io::Result<Vec<String>>, isolated: bool, data: &str) -> Self {
        // Keep the fixture root consistent with canonical paths even when TMPDIR uses macOS /var.
        let dir = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let root = dir.path().join("us");
        for d in [
            "documents/Russian",
            "fonts",
            "koreader/data/dict",
            "extensions/koreader",
            "extensions/verso-redesign",
            "verso-redesign/bin",
            "verso-redesign/cache",
            "verso-redesign/data/books",
            "verso-redesign/data/annotations",
            "verso-redesign/data/covers",
            "verso-redesign/data/dictionaries/Ozhegov",
            "verso-redesign/data/exports",
            "verso-redesign/sleep",
            "libkh",
            "system",
            "lost+found",
        ] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        for (f, body) in [
            ("documents/notes.txt", "notes"),
            ("documents/.hidden-note", "dot"),
            ("documents/Verso Redesign.sh", "#!/bin/sh"),
            ("verso-redesign/data/settings.json", "{}"),
            ("verso-redesign/verso-redesign.sh", "#!/bin/sh"),
            ("verso-redesign/data/exports/Book.md", "# Book"),
            ("verso-redesign/data/dictionaries/Ozhegov/ozhegov.ifo", "StarDict's dict ifo file"),
            ("extensions/verso-redesign/menu.json", "{}"),
            ("libkh/hotfix", "x"),
        ] {
            fs::write(root.join(f), body).unwrap();
        }
        let store = Store::at(root.join(data));
        store.save_library_folders(vec![root.join("documents")]).unwrap();
        store.save_dictionary_folders(&[]).unwrap();
        let library_changed = Arc::new(AtomicBool::new(false));
        let dictionaries_changed = Arc::new(AtomicBool::new(false));
        let activity = Arc::new(Recorded::default());
        let files = Files::new(
            root.clone(),
            store.clone(),
            Space::new(Arc::new(|_| Ok(10 * 1024 * 1024 * 1024))),
            activity.clone(),
            developer,
            library_changed.clone(),
            dictionaries_changed.clone(),
        )
        .listing_with(list);
        let files = if isolated { files.within(root.join("verso-redesign")) } else { files };
        let api = Arc::new(Api::new(
            Auth::with_code("4827".into()),
            Context {
                port: 80,
                names: Box::new(|| vec!["verso.local".into()]),
                status: Box::new(|| json!({})),
                changed: Box::new(|| {}),
                books: None,
                dictionaries: None,
                files: Some(files),
                translate: None,
                progress_sync: None,
            },
        ));
        let server = Server::start("127.0.0.1:0".parse().unwrap(), api, Timeouts::default()).unwrap();
        let mut env =
            Self { dir, root, store, server, cookie: String::new(), library_changed, dictionaries_changed, activity };
        let (status, head, _) =
            env.raw("POST /api/login HTTP/1.1\r\nHost: verso.local\r\nX-Verso-Request: 1\r\n", br#"{"code":"4827"}"#);
        assert_eq!(status, 200);
        env.cookie =
            head.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).unwrap().split(';').next().unwrap().to_owned();
        env
    }

    fn raw(&self, head: &str, body: &[u8]) -> (u16, String, Vec<u8>) {
        let mut stream = TcpStream::connect(self.server.addr()).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let req = format!("{head}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        stream.write_all(req.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).unwrap();
        let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8(raw[..split].to_vec()).unwrap();
        (head[9..12].parse().unwrap(), head, raw[split + 4..].to_vec())
    }

    fn req(&self, method: &str, target: &str, body: &[u8]) -> (u16, String, Vec<u8>) {
        let head = format!(
            "{method} {target} HTTP/1.1\r\nHost: verso.local\r\nCookie: {}\r\nX-Verso-Request: 1\r\n",
            self.cookie
        );
        self.raw(&head, body)
    }

    fn json(&self, method: &str, target: &str, body: &[u8]) -> (u16, Value) {
        let (status, _, body) = self.req(method, target, body);
        let value = serde_json::from_slice(&body)
            .unwrap_or_else(|e| panic!("status {status}, body {:?}: {e}", String::from_utf8_lossy(&body)));
        (status, value)
    }

    fn list(&self, path: &str) -> (u16, Value) {
        self.json("GET", &format!("/api/files?path={}", encode(path)), b"")
    }

    fn names(&self, path: &str, hidden: bool) -> Vec<String> {
        let (status, list) = self.json(
            "GET",
            &format!("/api/files?path={}{}", encode(path), if hidden { "&hidden=1" } else { "" }),
            b"",
        );
        assert_eq!(status, 200, "{list}");
        list["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap().to_owned()).collect()
    }

    fn entry(&self, folder: &str, name: &str) -> Value {
        let (_, list) = self.list(folder);
        list["entries"].as_array().unwrap().iter().find(|e| e["name"] == name).cloned().unwrap()
    }

    fn put(&self, path: &str, overwrite: bool, body: &[u8]) -> (u16, Value) {
        let flag = if overwrite { "&overwrite=1" } else { "" };
        self.json("PUT", &format!("/api/files?path={}{flag}", encode(path)), body)
    }

    fn post(&self, what: &str, body: Value) -> (u16, Value) {
        self.json("POST", &format!("/api/files/{what}"), body.to_string().as_bytes())
    }

    fn delete(&self, path: &str, confirm: bool) -> (u16, Value) {
        let flag = if confirm { "&confirm=2" } else { "" };
        self.json("DELETE", &format!("/api/files?path={}{flag}", encode(path)), b"")
    }

    fn no_part_files(&self) {
        let mut stack = vec![self.root.clone()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(&dir).unwrap().flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                assert!(!name.ends_with(".part"), "part file left: {}", entry.path().display());
                if entry.file_type().unwrap().is_dir() {
                    stack.push(entry.path());
                }
            }
        }
    }
}

fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[test]
fn classifies_every_class_ignoring_case() {
    let cases: &[(&[&str], Class)] = &[
        (&[], Class::User),
        (&["documents", "Book.epub"], Class::User),
        (&["My Library"], Class::User),
        (&["fonts", "Literata.ttf"], Class::User),
        (&["koreader", "settings.reader.lua"], Class::User),
        (&["extensions", "koreader", "menu.json"], Class::User),
        (&["extensions"], Class::User),
        (&["verso-redesign", "data", "dictionaries"], Class::User),
        (&["verso-redesign", "data", "dictionaries", "Ozhegov", "o.ifo"], Class::User),
        (&["verso-redesign", "data", "exports", "Book.md"], Class::User),
        (&["verso-redesign", "sleep", "beach.jpg"], Class::User),
        (&["verso-redesign", "data", "settings.json"], Class::Confidential),
        (&["verso-redesign", "data", "library.json"], Class::LiveData),
        (&["verso-redesign", "data", "books", "abc.json"], Class::LiveData),
        (&["verso-redesign", "data", "annotations"], Class::LiveData),
        (&["verso-redesign", "data", "stats", "2026.json"], Class::LiveData),
        (&["verso-redesign"], Class::App),
        (&["verso-redesign", "verso-redesign"], Class::App),
        (&["verso-redesign", "verso-redesign.sh"], Class::App),
        (&["verso-redesign", "verso-redesign.log"], Class::Confidential),
        (&["verso-redesign", "installed.json"], Class::App),
        (&["verso-redesign", "data"], Class::App),
        (&["verso-redesign", "data", "sub", "x.json"], Class::App),
        (&["extensions", "verso-redesign", "menu.json"], Class::App),
        (&["documents", "Verso Redesign.sh"], Class::App),
        (&["extensions", "kual", "menu.json"], Class::App),
        (&["extensions", "MRInstaller"], Class::App),
        (&["usbnet", "bin", "dropbear"], Class::App),
        (&["linkss"], Class::App),
        (&["linkfonts", "fonts"], Class::App),
        (&["python3"], Class::App),
        (&["documents", "KUAL-KDK-2.0.azw2"], Class::App),
        (&["documents", "kual.azw2.epub"], Class::User),
        (&["documents", "KUAL", "x.azw2"], Class::User),
        (&["verso-redesign", "cache", "x"], Class::Cache),
        (&["verso-redesign", "data", "covers"], Class::Cache),
        (&["verso-redesign", "data", "cre", "a.cache"], Class::Cache),
        (&["verso-redesign", "data", "dictionary-cache"], Class::Cache),
        (&["libkh"], Class::System),
        (&["mrpackages", "x.bin"], Class::System),
        (&["system", "fonts"], Class::System),
        (&[".active_content_sandbox"], Class::System),
        (&[".KFPM"], Class::System),
        (&["lost+found"], Class::System),
        // New paths under verso stay read-only without changing the table.
        (&["verso-redesign", "update"], Class::App),
        (&["verso-redesign", "data", "new-folder"], Class::App),
        (&["verso-redesign", "data", "staging", "a.json"], Class::App),
        // Case doesn't matter: on FAT storage these reach the same files.
        (&["VERSO-REDESIGN", "data", "settings.json"], Class::Confidential),
        (&["Verso-Redesign", "Data", "Books", "x"], Class::LiveData),
        (&["VERSO-REDESIGN", "DATA", "Dictionaries", "x"], Class::User),
        (&["Verso-Redesign", "Data", "COVERS"], Class::Cache),
        (&["EXTENSIONS", "Verso-Redesign"], Class::App),
        (&["DOCUMENTS", "verso redesign.sh"], Class::App),
        (&["System"], Class::System),
        (&["LIBKH"], Class::System),
    ];
    // The Kobo keeps Verso in `.adds/verso`, under the Kindle `verso`'s rules;
    // the rest of `.adds` is run as root, and `.kobo` holds the Wi-Fi passwords.
    let kobo: &[(&[&str], Class)] = &[
        (&["Book.epub"], Class::User),
        (&["fonts", "Literata.ttf"], Class::User),
        (&["verso-redesign", "data", "settings.json"], Class::Confidential),
        (&[".adds", "verso-redesign", "data", "dictionaries", "o.ifo"], Class::User),
        (&[".adds", "verso-redesign", "data", "exports", "Book.md"], Class::User),
        (&[".adds", "verso-redesign", "sleep", "beach.jpg"], Class::User),
        (&[".adds", "verso-redesign", "data", "settings.json"], Class::Confidential),
        (&[".ADDS", "Verso-Redesign", "Data", "Books", "x"], Class::LiveData),
        (&[".adds", "verso-redesign", "data", "covers"], Class::Cache),
        (&[".adds", "verso-redesign", "cache", "sleep"], Class::Cache),
        (&[".adds", "verso-redesign"], Class::App),
        (&[".adds", "verso-redesign", "tools", "wifi-on.sh"], Class::App),
        (&[".adds"], Class::App),
        (&[".adds", "nm", "verso-redesign"], Class::App),
        (&[".adds", "nm", "config"], Class::App),
        (&[".adds", "kfmon", "config", "verso.ini"], Class::App),
        (&[".adds", "koreader", "koreader.sh"], Class::App),
        (&[".kobo", "wpa_supplicant.conf"], Class::System),
        (&[".Kobo", "KoboReader.sqlite"], Class::System),
        (&[".kobo-images", "x"], Class::System),
        (&["lost+found"], Class::System),
        (&["libkh"], Class::User),
    ];
    // The Files shortcuts (Dictionaries, Exports, Sleep pictures) follow it.
    assert_eq!(Layout::Kobo.verso_path("verso-redesign/sleep"), ".adds/verso-redesign/sleep");
    assert_eq!(Layout::Kindle.verso_path("verso-redesign/sleep"), "verso-redesign/sleep");
    for (layout, cases) in [(Layout::Kindle, cases), (Layout::Kobo, kobo)] {
        for (rel, class) in cases {
            assert_eq!(classify(layout, &s(rel)), *class, "{layout:?} {rel:?}");
        }
    }
    for rel in [
        &[][..],
        &["verso-redesign"],
        &["extensions"],
        &["extensions", "verso-redesign"],
        &["documents"],
        &["Verso-Redesign", "data", "Exports"],
        &["system"],
    ] {
        assert!(holds_protected(Layout::Kindle, &s(rel)), "{rel:?}");
    }
    for rel in [
        &["documents", "Russian"][..],
        &["documents", "Verso Redesign.sh"],
        &["extensions", "koreader"],
        &["verso-redesign", "data", "exports", "Book.md"],
        &["koreader"],
    ] {
        assert!(!holds_protected(Layout::Kindle, &s(rel)), "{rel:?}");
    }
    for rel in [
        &[".adds"][..],
        &[".adds", "verso-redesign"],
        &[".ADDS", "verso-redesign", "sleep"],
        &[".adds", "nm", "verso-redesign"],
        &[".kobo"],
    ] {
        assert!(holds_protected(Layout::Kobo, &s(rel)), "{rel:?}");
    }
    for rel in [&[".adds", "nm", "config"][..], &[".adds", "koreader"], &["verso-redesign"], &["documents"]] {
        assert!(!holds_protected(Layout::Kobo, &s(rel)), "{rel:?}");
    }
}

#[test]
fn lists_with_permissions_shortcuts_and_hidden_files() {
    let env = Env::new();
    let (status, root) = env.list("");
    assert_eq!(status, 200);
    assert_eq!(root["writable"], true);
    let names: Vec<_> = root["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
    // Folders, sorted; jailbreak and system folders hidden for everyone.
    assert_eq!(names, ["documents", "extensions", "fonts", "koreader", "verso-redesign"]);
    let entry = |name: &str| root["entries"].as_array().unwrap().iter().find(|e| e["name"] == name).unwrap().clone();
    assert_eq!(entry("documents")["writable"], false, "it holds documents/Verso Redesign.sh");
    assert_eq!(entry("documents")["readonly"], false, "but books go in");
    assert_eq!(entry("documents")["twice"], true, "the library folder asks twice");
    assert_eq!(entry("koreader")["twice"], true);
    assert_eq!(entry("verso-redesign")["writable"], false);
    assert_eq!(entry("extensions")["writable"], false, "it holds extensions/verso");
    let labels: Vec<_> = root["shortcuts"].as_array().unwrap().iter().map(|s| s["label"].as_str().unwrap()).collect();
    assert_eq!(labels, ["Books", "Fonts", "Dictionaries", "Exports", "Sleep pictures", "Reports", "Everything"]);
    assert_eq!(root["shortcuts"][0]["path"], "documents");

    // Caches never show; app files and live data show read-only.
    assert_eq!(env.names("verso-redesign", false), ["bin", "data", "sleep", "verso-redesign.sh"]);
    assert_eq!(
        env.names("verso-redesign/data", false),
        ["annotations", "books", "dictionaries", "exports", "dictionary-folders.json"]
    );
    let (_, data) = env.list("verso-redesign/data");
    assert_eq!(data["writable"], false);
    assert!(!env.names("verso-redesign/data", true).contains(&"settings.json".into()));
    assert!(!env.names("verso-redesign/data", true).contains(&"settings.drawer-v1.original.json".into()));
    assert_eq!(env.entry("verso-redesign/data", "dictionaries")["writable"], false, "pinned");
    assert_eq!(env.entry("verso-redesign/data", "dictionaries")["readonly"], false, "but files go in");
    assert_eq!(env.req("GET", "/api/files/download?path=verso-redesign/data/settings.json", b"").0, 404);
    let (_, dicts) = env.list("verso-redesign/data/dictionaries");
    assert_eq!(dicts["writable"], true);
    assert_eq!(env.entry("verso-redesign/data/dictionaries", "Ozhegov")["writable"], true);
    assert_eq!(env.list("verso-redesign/cache").0, 404);
    assert_eq!(env.list("verso-redesign/data/covers").0, 404);
    assert_eq!(env.list("libkh").0, 404);
    assert_eq!(env.json("GET", "/api/files/download?path=libkh/hotfix", b"").0, 404);

    // Dotfiles only with the switch; documents/Verso Redesign.sh shows read-only.
    let (_, docs) = env.list("documents");
    assert_eq!(docs["writable"], true);
    assert_eq!(env.names("documents", false), ["Russian", "notes.txt", "Verso Redesign.sh"]);
    assert_eq!(env.names("documents", true), ["Russian", ".hidden-note", "notes.txt", "Verso Redesign.sh"]);
    assert_eq!(env.entry("documents", "Verso Redesign.sh")["writable"], false);
    assert_eq!(env.entry("documents", "Verso Redesign.sh")["readonly"], true);
    let (status, _, body) = env.req("GET", "/api/files/download?path=documents/Verso%20Redesign.sh", b"");
    assert_eq!((status, body.as_slice()), (200, &b"#!/bin/sh"[..]));
    assert_eq!(env.list("documents/notes.txt").0, 400, "a file isn't a folder");
    assert_eq!(env.list("documents/missing").0, 404);

    let (_, crumbs) = env.list("documents/Russian");
    assert_eq!(
        crumbs["crumbs"],
        json!([
            { "name": "Kindle", "path": "" },
            { "name": "documents", "path": "documents" },
            { "name": "Russian", "path": "documents/Russian" },
        ])
    );
}

#[test]
fn reports_have_a_shortcut_and_download_but_stay_read_only() {
    let env = Env::new();
    let shortcut = || {
        let (_, root) = env.list("");
        root["shortcuts"].as_array().unwrap().iter().find(|s| s["label"] == "Reports").cloned()
    };
    assert_eq!(shortcut().unwrap()["path"], "verso-redesign/reports");
    assert_eq!(env.list("verso-redesign/reports").1["entries"], json!([]));
    let report = "verso-redesign/reports/crash-20261122-123000.txt";
    fs::create_dir_all(env.root.join("verso-redesign/reports")).unwrap();
    fs::write(env.root.join(report), "Verso crash report - format 3\nsafe diagnostic").unwrap();
    assert_eq!(shortcut().unwrap()["path"], "verso-redesign/reports");

    assert_eq!(env.list("verso-redesign/reports").1["writable"], false);
    assert_eq!(env.entry("verso-redesign/reports", "crash-20261122-123000.txt")["writable"], false);
    let (status, _, body) = env.req("GET", &format!("/api/files/download?path={report}"), b"");
    assert_eq!(status, 200);
    assert!(!String::from_utf8_lossy(&body).contains("safe diagnostic"));
    assert_eq!(env.put(report, true, b"x").0, 403);
    assert_eq!(env.put("verso-redesign/reports/new.txt", false, b"x").0, 403);
    assert_eq!(env.delete(report, false).0, 403);
    assert_eq!(fs::read(env.root.join(report)).unwrap(), b"Verso crash report - format 3\nsafe diagnostic");
    fs::write(env.root.join(report), "Verso crash report - format 2\nold-canary").unwrap();
    let (status, _, body) = env.req("GET", &format!("/api/files/download?path={report}"), b"");
    assert_eq!(status, 200);
    assert!(!String::from_utf8_lossy(&body).contains("old-canary"));
    assert!(fs::read_to_string(env.root.join(report)).unwrap().contains("old-canary"));
}

#[test]
fn developers_see_jailbreak_and_system_folders_read_only() {
    let env = Env::with_developer(true);
    assert_eq!(
        env.names("", false),
        ["documents", "extensions", "fonts", "koreader", "libkh", "lost+found", "system", "verso-redesign"]
    );
    assert_eq!(env.entry("", "libkh")["writable"], false);
    let (status, _, body) = env.req("GET", "/api/files/download?path=libkh/hotfix", b"");
    assert_eq!((status, body.as_slice()), (200, &b"x"[..]));
    assert_eq!(env.put("libkh/new", false, b"x").0, 403);
    assert_eq!(env.delete("libkh/hotfix", false).0, 403);
    assert_eq!(env.post("rename", json!({ "path": "system", "name": "old" })).0, 403);
    // Caches stay hidden even for developers.
    assert_eq!(env.list("verso-redesign/cache").0, 404);
}

#[test]
fn developers_keep_safe_app_writes_but_live_data_is_read_only() {
    let env = Env::with_developer(true);
    // App files: written like user content, nothing to restart for.
    assert_eq!(env.entry("verso-redesign", "verso-redesign.sh")["writable"], true);
    assert_eq!(env.entry("verso-redesign", "verso-redesign.sh")["readonly"], false);
    assert_eq!(env.put("verso-redesign/verso-redesign.sh", true, b"#!/bin/sh\necho new").0, 201);
    assert_eq!(env.put("extensions/verso-redesign/menu.json", true, b"{\"new\":1}").0, 201);
    assert_eq!(env.entry("documents", "Verso Redesign.sh")["writable"], true);
    assert_eq!(env.entry("documents", "Verso Redesign.sh")["readonly"], false);
    assert_eq!(env.put("documents/Verso Redesign.sh", true, b"#!/bin/sh\necho dev").0, 201);
    assert_eq!(env.post("rename", json!({ "path": "documents/Verso Redesign.sh", "name": "Verso.bak" })).0, 200);
    assert_eq!(env.post("rename", json!({ "path": "documents/Verso.bak", "name": "Verso Redesign.sh" })).0, 200);
    assert_eq!(env.post("mkdir", json!({ "path": "verso-redesign/bin", "name": "tools" })).0, 201);
    assert_eq!(env.post("rename", json!({ "path": "verso-redesign/bin/tools", "name": "more" })).0, 200);
    assert_eq!(env.delete("verso-redesign/bin/more", false).0, 200);
    let (_, data) = env.list("verso-redesign/data");
    assert_eq!((data["writable"].clone(), data["live"].clone()), (json!(false), json!(true)));
    assert!(!env.store.live_data_edited(), "app files need no restart");

    // Verso's own folders stay where they are, caches stay hidden, and the
    // jailbreak stays read-only.
    for path in [
        "verso-redesign",
        "verso-redesign/data",
        "extensions/verso-redesign",
        "documents",
        "verso-redesign/data/dictionaries",
        "verso-redesign/data/exports",
    ] {
        assert_eq!(env.post("rename", json!({ "path": path, "name": "renamed" })).0, 403, "rename {path}");
        assert_eq!(env.post("move", json!({ "path": path, "to": "documents" })).0, 403, "move {path}");
        assert_eq!(env.delete(path, true).0, 403, "delete {path}");
    }
    assert_eq!(env.put("verso-redesign/data/covers/x.png", false, b"x").0, 404);
    assert_eq!(env.post("mkdir", json!({ "path": "verso-redesign/data", "name": "covers" })).0, 403);
    assert_eq!(env.post("mkdir", json!({ "path": "verso-redesign", "name": "cache" })).0, 403);
    assert_eq!(env.put("libkh/new", false, b"x").0, 403);
    assert!(!env.store.live_data_edited());

    // Raw LiveData never bypasses its active owners, even in Developer mode.
    let (_, books) = env.list("verso-redesign/data/books");
    assert_eq!((books["writable"].clone(), books["live"].clone()), (json!(false), json!(true)));
    assert_eq!(env.put("verso-redesign/data/settings.json", true, b"{}").0, 403);
    let (status, response) = env.put("verso-redesign/data/books/edit.json", false, b"{}");
    assert_eq!(status, 403);
    assert!(response["error"].as_str().unwrap().contains("Fully exit"));
    assert!(!env.root.join("verso-redesign/data/books/edit.json").exists());
    assert!(!env.store.live_data_edited());
}

#[test]
fn every_raw_live_data_mutation_is_refused_before_writing() {
    type Op = fn(&Env) -> u16;
    let ops: [(&str, Op); 7] = [
        ("upload", |env| env.put("verso-redesign/data/books/new.json", false, b"{}").0),
        ("new folder", |env| env.post("mkdir", json!({ "path": "verso-redesign/data/annotations", "name": "x" })).0),
        ("rename", |env| env.post("rename", json!({ "path": "verso-redesign/data/books/a.json", "name": "b.json" })).0),
        ("move out", |env| {
            env.post("move", json!({ "path": "verso-redesign/data/books/a.json", "to": "documents" })).0
        }),
        ("move in", |env| {
            env.post("move", json!({ "path": "documents/notes.txt", "to": "verso-redesign/data/books" })).0
        }),
        ("delete", |env| env.delete("verso-redesign/data/books/a.json", false).0),
        ("delete a folder", |env| env.delete("verso-redesign/data/annotations", false).0),
    ];
    for (name, op) in ops {
        let env = Env::with_developer(true);
        fs::write(env.root.join("verso-redesign/data/books/a.json"), "{}").unwrap();
        // A link from user content counts as live data too.
        std::os::unix::fs::symlink(env.root.join("verso-redesign/data/books"), env.root.join("documents/states"))
            .unwrap();
        assert!(!env.store.live_data_edited());
        let status = op(&env);
        assert_eq!(status, 403, "{name}");
        assert!(!env.store.live_data_edited(), "{name}");
        assert_eq!(fs::read(env.root.join("verso-redesign/data/books/a.json")).unwrap(), b"{}");
    }
    let env = Env::with_developer(true);
    std::os::unix::fs::symlink(env.root.join("verso-redesign/data/books"), env.root.join("documents/states")).unwrap();
    assert_eq!(env.put("documents/states/linked.json", false, b"{}").0, 403);
    assert!(!env.store.live_data_edited(), "through a link");
    // Without developer mode, nothing gets that far.
    let env = Env::new();
    assert_eq!(env.put("verso-redesign/data/settings.json", true, b"{}").0, 403);
    assert!(!env.store.live_data_edited());
}

#[test]
fn developers_cant_reach_live_data_or_caches_by_other_fat_spellings() {
    let env = Env::build(true, fat_listing);
    for d in ["verso-redesign/data.", "verso-redesign/data/covers.", "verso-redesign/DATA~1"] {
        fs::create_dir_all(env.root.join(d)).unwrap();
    }
    fs::write(env.root.join("verso-redesign/data./settings.json"), "{}").unwrap();
    assert_eq!(env.put("verso-redesign/data./settings.json", true, b"x").0, 400);
    assert_eq!(env.put("verso-redesign/data/covers./x.png", false, b"x").0, 400);
    assert_eq!(env.put("verso-redesign/DATA~1/settings.json", false, b"x").0, 400);
    assert_eq!(env.post("mkdir", json!({ "path": "verso-redesign/data", "name": "covers." })).0, 403);
    assert_eq!(fs::read_to_string(env.root.join("verso-redesign/data./settings.json")).unwrap(), "{}");
    // Deeper names are only names.
    assert_eq!(env.put("verso-redesign/data/books/a~1.json", false, b"{}").0, 403);
}

#[test]
fn uploads_refuse_overwrites_without_the_flag() {
    let env = Env::new();
    let (status, saved) = env.put("documents/Russian/Пушкин.txt", false, "стихи".as_bytes());
    assert_eq!(status, 201, "{saved}");
    assert_eq!(saved["path"], "documents/Russian/Пушкин.txt");
    assert_eq!(fs::read_to_string(env.root.join("documents/Russian/Пушкин.txt")).unwrap(), "стихи");
    assert!(env.library_changed.load(Ordering::SeqCst), "a library folder changed");
    assert!(!env.dictionaries_changed.load(Ordering::SeqCst));

    let (status, body) = env.put("documents/notes.txt", false, b"new");
    assert_eq!((status, body["exists"].clone()), (409, json!(true)));
    assert_eq!(fs::read_to_string(env.root.join("documents/notes.txt")).unwrap(), "notes");
    assert_eq!(env.put("documents/notes.txt", true, b"new").0, 201);
    assert_eq!(fs::read_to_string(env.root.join("documents/notes.txt")).unwrap(), "new");
    // A folder is never replaced by a file.
    assert_eq!(env.put("documents/Russian", true, b"x").0, 409);
    assert!(env.root.join("documents/Russian").is_dir());

    // User content inside verso: dictionaries and exports.
    assert_eq!(env.put("verso-redesign/data/dictionaries/Ozhegov/ozhegov.idx", false, b"idx").0, 201);
    assert!(env.dictionaries_changed.load(Ordering::SeqCst));
    assert_eq!(env.put("verso-redesign/data/exports/Other.md", false, b"# Other").0, 201);
    assert_eq!(env.put("fonts/Literata.ttf", false, b"font").0, 201);
    assert_eq!(env.put("missing/a.txt", false, b"x").0, 404);
    assert_eq!(env.put("documents/notes.txt/a", false, b"x").0, 400, "the parent is a file");
    env.no_part_files();
    let events = env.activity.events.lock().unwrap();
    assert!(events.contains(&Activity::Received { name: "Пушкин.txt".into(), folder: "Russian".into() }));
}

#[test]
fn new_paths_under_verso_stay_read_only() {
    let env = Env::new();
    let settings = fs::read(env.root.join("verso-redesign/data/settings.json")).unwrap();
    for path in [
        "verso-redesign/new.txt",
        "verso-redesign/update/package.bin",
        "verso-redesign/data/settings.json",
        "verso-redesign/data/new.json",
        "verso-redesign/data/books/abc.json",
        "verso-redesign/bin/verso",
        "extensions/verso-redesign/menu.json",
        "documents/Verso Redesign.sh",
        "documents/verso redesign.sh",
        "verso.txt/../verso-redesign/x",
    ] {
        let (status, body) = env.put(path, true, b"x");
        assert!(matches!(status, 400 | 403 | 404), "{path}: {status} {body}");
    }
    assert_eq!(fs::read(env.root.join("verso-redesign/data/settings.json")).unwrap(), settings);
    assert_eq!(fs::read_to_string(env.root.join("documents/Verso Redesign.sh")).unwrap(), "#!/bin/sh");
    assert!(!env.root.join("verso-redesign/new.txt").exists());
    // A new folder under verso, or one named like Verso's in the root.
    assert_eq!(env.post("mkdir", json!({ "path": "verso-redesign", "name": "update" })).0, 403);
    assert_eq!(env.post("mkdir", json!({ "path": "verso-redesign/data", "name": "mine" })).0, 403);
    assert_eq!(env.post("mkdir", json!({ "path": "", "name": "VERSO-REDESIGN" })).0, 403);
    assert_eq!(env.post("mkdir", json!({ "path": "extensions", "name": "Verso-Redesign" })).0, 403);
    assert_eq!(env.post("mkdir", json!({ "path": "documents", "name": "Verso Redesign.sh" })).0, 403);
    assert_eq!(env.post("mkdir", json!({ "path": "", "name": "system" })).0, 403);
    assert_eq!(env.post("mkdir", json!({ "path": "verso-redesign/data/exports", "name": "2026" })).0, 201);
    assert_eq!(env.post("mkdir", json!({ "path": "documents", "name": "Russian" })).0, 409);
    assert!(!env.root.join("verso-redesign/update").exists());
    env.no_part_files();
}

#[test]
fn jailbreak_tools_are_read_only_outside_developer_mode() {
    for developer in [false, true] {
        let env = Env::with_developer(developer);
        fs::create_dir_all(env.root.join("extensions/kual")).unwrap();
        fs::create_dir_all(env.root.join("usbnet/bin")).unwrap();
        fs::write(env.root.join("extensions/kual/menu.json"), "{}").unwrap();
        fs::write(env.root.join("documents/KUAL-KDK-2.0.azw2"), "kual").unwrap();
        let expected = if developer { 201 } else { 403 };
        assert_eq!(env.entry("extensions", "kual")["readonly"], !developer);
        assert_eq!(env.put("extensions/kual/menu.json", true, b"x").0, expected);
        assert_eq!(env.put("usbnet/bin/new", false, b"x").0, expected);
        assert_eq!(env.put("documents/kual-kdk-2.0.azw2", true, b"x").0, expected);
        assert_eq!(env.post("mkdir", json!({ "path": "", "name": "LinkSS" })).0, expected);
        if !developer {
            assert_eq!(env.delete("extensions/kual", false).0, 403);
            assert_eq!(env.delete("documents/KUAL-KDK-2.0.azw2", false).0, 403);
            assert_eq!(env.post("rename", json!({ "path": "usbnet", "name": "old" })).0, 403);
            assert_eq!(fs::read_to_string(env.root.join("extensions/kual/menu.json")).unwrap(), "{}");
        }
    }
}

#[test]
fn mixed_case_paths_reach_the_same_class() {
    let env = Env::new();
    // Keep this spelling in directory listings on case-insensitive hosts too.
    fs::rename(env.root.join("verso-redesign"), env.root.join("VERSO-REDESIGN")).unwrap();
    // As on FAT storage, where VERSO/data/settings.json is Verso's settings.
    fs::create_dir_all(env.root.join("VERSO-REDESIGN/data")).unwrap();
    fs::write(env.root.join("VERSO-REDESIGN/data/settings.json"), "{}").unwrap();
    fs::create_dir_all(env.root.join("Verso-Redesign/Data/Covers")).unwrap();
    assert_eq!(env.put("VERSO-REDESIGN/data/settings.json", true, b"{\"x\":1}").0, 403);
    assert_eq!(env.put("VERSO-REDESIGN/data/new.txt", false, b"x").0, 403);
    assert_eq!(fs::read_to_string(env.root.join("VERSO-REDESIGN/data/settings.json")).unwrap(), "{}");
    assert_eq!(env.delete("VERSO-REDESIGN/data/settings.json", false).0, 404);
    assert_eq!(env.delete("VERSO-REDESIGN", false).0, 403);
    assert_eq!(env.post("rename", json!({ "path": "VERSO-REDESIGN", "name": "mine" })).0, 403);
    assert_eq!(env.list("Verso-Redesign/Data/Covers").0, 404, "a cache, hidden");
    assert_eq!(env.entry("", "VERSO-REDESIGN")["writable"], false);
    assert!(env.root.join("VERSO-REDESIGN/data/settings.json").exists());
}

/// Lists a folder the way FAT storage would if the names ending in `.` or
/// holding `~` were other spellings of listed entries (`verso.` of `verso`,
/// `EXTENS~1` of `extensions`). The test storage can't make them the same
/// folder, but they resolve without being listed, which is what the checks see.
fn fat_listing(dir: &Path) -> io::Result<Vec<String>> {
    Ok(list_names(dir)?.into_iter().filter(|n| !n.ends_with('.') && !n.contains('~')).collect())
}

#[test]
fn other_fat_spellings_of_protected_folders_are_refused() {
    let env = Env::with_listing(fat_listing);
    for d in [
        "verso-redesign./data",
        "EXTENS~1/verso-redesign",
        "extensions/verso-redesign.",
        "DOCUME~1",
        "LOST_F~1",
        "fonts/Old~1",
    ] {
        fs::create_dir_all(env.root.join(d)).unwrap();
    }
    for f in [
        "verso-redesign./data/settings.json",
        "EXTENS~1/verso-redesign/menu.json",
        "documents/Verso Redesign.sh.",
        "documents/VERSO~1.SH",
        "DOCUME~1/Verso Redesign.sh",
        "voice.",
    ] {
        fs::write(env.root.join(f), "{}").unwrap();
    }
    // Existing paths through those spellings.
    assert_eq!(env.put("verso-redesign./data/settings.json", true, b"x").0, 400);
    assert_eq!(env.put("EXTENS~1/verso-redesign/menu.json", true, b"x").0, 400);
    assert_eq!(env.put("extensions/verso-redesign./verso.sh", false, b"x").0, 400);
    assert_eq!(env.put("DOCUME~1/Verso Redesign.sh", true, b"x").0, 400);
    assert_eq!(env.put("documents/Verso Redesign.sh.", true, b"x").0, 409);
    assert_eq!(env.put("documents/VERSO~1.SH", true, b"x").0, 409);
    assert_eq!(env.list("verso-redesign./data").0, 400);
    assert_eq!(env.delete("EXTENS~1", true).0, 400);
    assert_eq!(env.delete("DOCUME~1", true).0, 400);
    assert_eq!(env.delete("documents/Verso Redesign.sh.", false).0, 400);
    assert_eq!(env.delete("documents/VERSO~1.SH", false).0, 400);
    assert_eq!(env.post("rename", json!({ "path": "verso-redesign.", "name": "mine" })).0, 400);
    assert_eq!(env.post("rename", json!({ "path": "documents/Verso Redesign.sh.", "name": "x.sh" })).0, 400);
    assert_eq!(env.post("rename", json!({ "path": "documents/VERSO~1.SH", "name": "x.sh" })).0, 400);
    assert_eq!(env.post("move", json!({ "path": "documents/VERSO~1.SH", "to": "fonts" })).0, 400);
    assert_eq!(env.post("mkdir", json!({ "path": "LOST_F~1", "name": "x" })).0, 400);
    assert_eq!(env.post("move", json!({ "path": "documents/notes.txt", "to": "EXTENS~1/verso-redesign" })).0, 400);
    // And where a link leads.
    std::os::unix::fs::symlink(env.root.join("verso-redesign./data"), env.root.join("documents/data")).unwrap();
    assert_eq!(env.list("documents/data").0, 400);
    assert_eq!(env.put("documents/data/settings.json", true, b"x").0, 400);
    // New names that would reach something already there.
    assert_eq!(env.put("voice.", true, b"x").0, 409);
    assert_eq!(env.post("mkdir", json!({ "path": "", "name": "verso-redesign." })).0, 409);
    assert_eq!(env.post("mkdir", json!({ "path": "documents", "name": "Verso Redesign.sh." })).0, 409);
    assert_eq!(env.post("rename", json!({ "path": "fonts", "name": "EXTENS~1" })).0, 409);
    assert_eq!(env.post("rename", json!({ "path": "documents/notes.txt", "name": "Verso Redesign.sh." })).0, 409);
    assert_eq!(env.post("rename", json!({ "path": "documents/notes.txt", "name": "VERSO~1.SH" })).0, 409);
    assert_eq!(
        env.post("move", json!({ "path": "fonts/Old~1", "to": "" })).0,
        400,
        "unlisted source aliases are refused at every depth"
    );
    for f in [
        "verso-redesign./data/settings.json",
        "EXTENS~1/verso-redesign/menu.json",
        "documents/Verso Redesign.sh.",
        "documents/VERSO~1.SH",
        "DOCUME~1/Verso Redesign.sh",
        "voice.",
    ] {
        assert_eq!(fs::read_to_string(env.root.join(f)).unwrap(), "{}", "{f}");
    }
    assert!(env.root.join("fonts").is_dir() && env.root.join("EXTENS~1").is_dir());
    // Only the names classes depend on are checked.
    assert_eq!(env.put("documents/notes~1.txt", false, b"x").0, 201);
    assert_eq!(env.put("documents/Russian/notes~1.txt", false, b"x").0, 201);
    assert_eq!(env.put("verso-redesign/data/exports/Book.", false, b"x").0, 201);
}

#[test]
fn names_that_are_only_names_elsewhere_stay_user_content() {
    // On storage that lists `verso.`, it is a folder of its own.
    let env = Env::new();
    fs::create_dir_all(env.root.join("verso-redesign.")).unwrap();
    assert_eq!(env.put("verso-redesign./notes.txt", false, b"x").0, 201);
    assert_eq!(env.post("rename", json!({ "path": "verso-redesign.", "name": "mine" })).0, 200);
    assert!(env.root.join("mine/notes.txt").exists());
}

#[test]
fn verso_extensions_and_pinned_folders_cant_be_renamed_moved_or_deleted() {
    let env = Env::new();
    for path in [
        "verso-redesign",
        "extensions",
        "extensions/verso-redesign",
        "documents",
        "documents/Verso Redesign.sh",
        "verso-redesign/data",
        "verso-redesign/data/dictionaries",
        "verso-redesign/data/exports",
        "verso-redesign/sleep",
    ] {
        assert_eq!(env.post("rename", json!({ "path": path, "name": "renamed" })).0, 403, "rename {path}");
        assert_eq!(env.post("move", json!({ "path": path, "to": "fonts" })).0, 403, "move {path}");
        assert_eq!(env.delete(path, true).0, 403, "delete {path}");
    }
    assert_eq!(env.delete("", true).0, 403, "the root");
    assert!(env.root.join("verso-redesign/data/dictionaries/Ozhegov").is_dir());
    assert!(env.root.join("extensions/verso-redesign/menu.json").exists());
    assert!(env.root.join("documents/Verso Redesign.sh").exists());
    // What's inside documents, the pinned folders and other extensions is the user's.
    assert_eq!(env.post("rename", json!({ "path": "verso-redesign/data/exports/Book.md", "name": "Old.md" })).0, 200);
    assert!(env.root.join("verso-redesign/data/exports/Old.md").exists());
    assert_eq!(env.put("verso-redesign/sleep/beach.jpg", false, b"x").0, 201);
    assert_eq!(env.delete("verso-redesign/sleep/beach.jpg", false).0, 200);
    assert_eq!(env.delete("extensions/koreader", true).0, 200);
    assert!(!env.root.join("extensions/koreader").exists());
    assert_eq!(env.post("rename", json!({ "path": "documents/Russian", "name": "Classics" })).0, 200);
    assert!(env.root.join("documents/Classics").is_dir());
    assert_eq!(env.post("rename", json!({ "path": "documents/notes.txt", "name": "Verso Redesign.sh" })).0, 403);
    assert_eq!(env.post("rename", json!({ "path": "documents/notes.txt", "name": "verso redesign.sh" })).0, 403);
    assert_eq!(env.post("rename", json!({ "path": "documents/notes.txt", "name": "Classics" })).0, 409);
    assert_eq!(env.delete("documents/notes.txt", false).0, 200);
    assert!(!env.root.join("documents/notes.txt").exists());
    // A user folder can't be renamed to a protected name.
    assert_eq!(env.post("rename", json!({ "path": "fonts", "name": "verso-redesign" })).0, 403);
    assert_eq!(env.post("rename", json!({ "path": "fonts", "name": "LIBKH" })).0, 403);
    assert_eq!(env.post("rename", json!({ "path": "fonts", "name": "Fonts" })).0, 200);
    assert!(env.root.join("Fonts").is_dir());
}

#[test]
fn moves_check_the_source_and_destination() {
    let env = Env::new();
    for to in [
        "verso-redesign",
        "verso-redesign/data",
        "verso-redesign/data/books",
        "extensions/verso-redesign",
        "libkh",
        "verso-redesign/cache",
    ] {
        let (status, body) = env.post("move", json!({ "path": "documents/notes.txt", "to": to }));
        assert!(matches!(status, 403 | 404), "{to}: {status} {body}");
    }
    assert!(env.root.join("documents/notes.txt").exists());
    assert_eq!(env.post("move", json!({ "path": "koreader", "to": "koreader/data" })).0, 400, "into itself");
    assert_eq!(env.post("move", json!({ "path": "documents/notes.txt", "to": "documents" })).0, 400);
    let (status, moved) =
        env.post("move", json!({ "path": "documents/notes.txt", "to": "verso-redesign/data/exports" }));
    assert_eq!(status, 200, "{moved}");
    assert_eq!(moved["path"], "verso-redesign/data/exports/notes.txt");
    assert!(env.library_changed.load(Ordering::SeqCst));
    fs::write(env.root.join("documents/notes.txt"), "again").unwrap();
    assert_eq!(env.post("move", json!({ "path": "documents/notes.txt", "to": "verso-redesign/data/exports" })).0, 409);
    assert_eq!(fs::read_to_string(env.root.join("verso-redesign/data/exports/notes.txt")).unwrap(), "notes");
    // Out of a pinned folder is fine: it's user content.
    assert_eq!(
        env.post("move", json!({ "path": "verso-redesign/data/dictionaries/Ozhegov", "to": "koreader/data/dict" })).0,
        200
    );
    assert!(env.dictionaries_changed.load(Ordering::SeqCst));
    // Verso's files can't be moved out or replaced by moving into place.
    assert_eq!(env.post("move", json!({ "path": "verso-redesign/verso-redesign.sh", "to": "documents" })).0, 403);
    assert_eq!(env.post("move", json!({ "path": "verso-redesign/data/settings.json", "to": "documents" })).0, 404);
    assert_eq!(env.post("move", json!({ "path": "documents/Verso Redesign.sh", "to": "fonts" })).0, 403);
    fs::write(env.root.join("fonts/Verso Redesign.sh"), "other").unwrap();
    assert_eq!(env.post("move", json!({ "path": "fonts/Verso Redesign.sh", "to": "documents" })).0, 403);
}

#[test]
fn symlinks_are_checked_where_they_lead() {
    let env = Env::new();
    let outside = env.dir.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret"), "secret").unwrap();
    std::os::unix::fs::symlink(&outside, env.root.join("documents/escape")).unwrap();
    std::os::unix::fs::symlink(outside.join("secret"), env.root.join("documents/secret")).unwrap();
    std::os::unix::fs::symlink(env.root.join("verso-redesign/data"), env.root.join("documents/data")).unwrap();
    std::os::unix::fs::symlink(env.root.join("verso-redesign/cache"), env.root.join("documents/cache")).unwrap();
    std::os::unix::fs::symlink(env.root.join("fonts"), env.root.join("documents/fonts")).unwrap();
    std::os::unix::fs::symlink(env.root.join("missing"), env.root.join("documents/broken")).unwrap();

    // Links out of the storage, broken links and links into caches aren't listed.
    assert_eq!(env.names("documents", false), ["data", "fonts", "Russian", "notes.txt", "Verso Redesign.sh"]);
    assert_eq!(env.list("documents/escape").0, 403);
    assert_eq!(env.json("GET", "/api/files/download?path=documents/secret", b"").0, 403);
    assert_eq!(env.put("documents/escape/new", false, b"x").0, 403);
    assert!(!outside.join("new").exists());
    assert_eq!(env.delete("documents/escape/secret", false).0, 403);
    assert_eq!(env.post("move", json!({ "path": "documents/notes.txt", "to": "documents/escape" })).0, 403);
    assert_eq!(env.list("documents/cache").0, 404);

    // A link into Verso's live data reads as live data: read-only.
    let settings = fs::read(env.root.join("verso-redesign/data/settings.json")).unwrap();
    let (status, _, body) = env.req("GET", "/api/files/download?path=documents/data/settings.json", b"");
    assert_eq!(status, 404);
    assert_ne!(body, settings);
    assert_eq!(env.put("documents/data/settings.json", true, b"{\"x\":1}").0, 403);
    assert_eq!(env.put("documents/data/new.txt", false, b"x").0, 403);
    assert_eq!(env.entry("documents", "data")["writable"], false);
    assert_eq!(env.delete("documents/data", true).0, 403);
    assert_eq!(fs::read(env.root.join("verso-redesign/data/settings.json")).unwrap(), settings);

    // A link to a user folder works like the folder; deleting it removes only the link.
    assert_eq!(env.put("documents/fonts/a.ttf", false, b"x").0, 201);
    assert!(env.root.join("fonts/a.ttf").exists());
    assert_eq!(env.delete("documents/fonts", false).0, 200);
    assert!(!env.root.join("documents/fonts").exists());
    assert!(env.root.join("fonts/a.ttf").exists(), "the target stays");
}

#[test]
fn refuses_dot_dot_and_bad_names() {
    let env = Env::new();
    for path in ["../outside", "documents/../verso-redesign/data/settings.json", "documents/./notes.txt", "a\0b"] {
        assert_eq!(env.list(path).0, 400, "{path:?}");
        assert_eq!(env.put(&format!("{path}/x"), false, b"x").0, 400, "{path:?}");
    }
    assert_eq!(env.post("rename", json!({ "path": "documents/notes.txt", "name": "../notes.txt" })).0, 400);
    for name in
        ["a:b.txt", "a*b", "a?b", "a\"b", "a<b", "a>b", "a|b", "a\\b", "a\u{7}b", "..", ".", "  ", &"x".repeat(256)]
    {
        assert_eq!(env.post("mkdir", json!({ "path": "documents", "name": name })).0, 400, "{name:?}");
        assert_eq!(env.post("rename", json!({ "path": "documents/notes.txt", "name": name })).0, 400, "{name:?}");
    }
    // Dotfiles, .sdr folders and 255-byte names are fine here, unlike in the library.
    assert_eq!(env.post("mkdir", json!({ "path": "documents", "name": "Book.sdr" })).0, 201);
    assert_eq!(env.post("rename", json!({ "path": "documents/notes.txt", "name": ".notes" })).0, 200);
    let long = "я".repeat(127) + "x";
    assert_eq!(long.len(), 255);
    assert_eq!(env.put(&format!("documents/{long}"), false, b"x").0, 201);
    env.no_part_files();
}

#[test]
fn koreader_and_library_folders_ask_twice() {
    let env = Env::new();
    fs::create_dir_all(env.root.join("books/sub")).unwrap();
    fs::write(env.root.join("books/a.txt"), "a").unwrap();
    fs::write(env.root.join("books/b.txt"), "b").unwrap();
    env.store.save_library_folders(vec![env.root.join("documents"), env.root.join("books")]).unwrap();
    for path in ["koreader", "books", "extensions/koreader"] {
        let (status, head, body) = env.req("DELETE", &format!("/api/files?path={path}"), b"");
        assert!(head.starts_with("HTTP/1.1 428 Precondition Required"), "{head}");
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!((status, body["twice"].clone()), (428, json!(true)), "{path}");
        assert!(env.root.join(path).exists());
    }
    // `documents` holds Verso.sh, so it can't be deleted even with confirm=2.
    assert_eq!(env.delete("documents", true).0, 403);
    let (status, info) = env.json("GET", "/api/files/info?path=books", b"");
    assert_eq!(status, 200);
    assert_eq!(
        (info["files"].clone(), info["folders"].clone(), info["twice"].clone()),
        (json!(2), json!(1), json!(true))
    );
    assert_eq!(env.delete("koreader", true).0, 200);
    assert!(!env.root.join("koreader").exists());
    assert_eq!(env.delete("books", true).0, 200);
    assert!(env.library_changed.load(Ordering::SeqCst));
    // Other folders and files ask once.
    fs::create_dir_all(env.root.join("screenshots/2026")).unwrap();
    assert_eq!(env.delete("screenshots", false).0, 200);
    assert_eq!(env.delete("verso-redesign/data/exports/Book.md", false).0, 200);
    let events = env.activity.events.lock().unwrap();
    assert!(events.contains(&Activity::Deleted { name: "koreader".into() }));
}

#[test]
fn downloads_are_always_attachments() {
    let env = Env::new();
    fs::write(env.root.join("documents/page.html"), "<script>alert(1)</script>").unwrap();
    fs::write(env.root.join("documents/image.svg"), "<svg onload=\"alert(1)\"/>").unwrap();
    for (name, body) in [("page.html", "<script>alert(1)</script>"), ("image.svg", "<svg onload=\"alert(1)\"/>")] {
        let (status, head, got) = env.req("GET", &format!("/api/files/download?path=documents/{name}"), b"");
        assert_eq!(status, 200);
        assert_eq!(got, body.as_bytes());
        assert!(head.contains("Content-Type: application/octet-stream"), "{head}");
        assert!(head.contains(&format!("Content-Disposition: attachment; filename=\"{name}\"")), "{head}");
        assert!(head.contains("Content-Security-Policy: sandbox"), "{head}");
        assert!(head.contains("X-Content-Type-Options: nosniff"), "{head}");
    }
    assert_eq!(env.json("GET", "/api/files/download?path=documents", b"").0, 400);
}

#[test]
fn writes_need_the_session_and_header() {
    let env = Env::new();
    let bare = "PUT /api/files?path=documents/x HTTP/1.1\r\nHost: verso.local\r\nX-Verso-Request: 1\r\n";
    assert_eq!(env.raw(bare, b"x").0, 401);
    let no_header = format!(
        "DELETE /api/files?path=documents/notes.txt HTTP/1.1\r\nHost: verso.local\r\nCookie: {}\r\n",
        env.cookie
    );
    assert_eq!(env.raw(&no_header, b"").0, 403);
    assert!(env.root.join("documents/notes.txt").exists());
}

#[test]
fn entries_say_who_needs_a_folder() {
    let env = Env::new();
    std::os::unix::fs::symlink(env.root.join("koreader"), env.root.join("documents/KOReader link")).unwrap();
    let needs = |folder: &str, name: &str| env.entry(folder, name)["needs"].clone();
    assert_eq!(needs("", "documents"), json!(["library", "documents"]));
    assert_eq!(needs("", "koreader"), json!(["koreader"]));
    assert_eq!(needs("extensions", "koreader"), json!(["koreader"]));
    assert_eq!(needs("", "fonts"), json!([]));
    assert_eq!(needs("documents", "Russian"), json!([]));
    assert_eq!(needs("documents", "notes.txt"), json!([]));
    // A link: renaming, moving or deleting it leaves KOReader alone.
    let link = env.entry("documents", "KOReader link");
    assert_eq!((link["needs"].clone(), link["twice"].clone()), (json!([]), json!(false)));
    assert_eq!(env.delete("documents/KOReader link", false).0, 200);
    assert!(env.root.join("koreader").is_dir());
    // A folder holding the library folder.
    env.store.save_library_folders(vec![env.root.join("documents/Russian")]).unwrap();
    assert_eq!(needs("", "documents"), json!(["library", "documents"]));
    assert_eq!(needs("documents", "Russian"), json!(["library"]));
}

#[test]
fn upload_checks_answer_before_any_body_is_sent() {
    let env = Env::new();
    let check = |path: &str, size: u64, overwrite: bool| {
        let flag = if overwrite { "&overwrite=1" } else { "" };
        env.json("GET", &format!("/api/files/check?path={}&size={size}{flag}", encode(path)), b"")
    };
    assert_eq!(check("documents/New.epub", 1000, false).0, 200);
    let (status, body) = check("documents/notes.txt", 1000, false);
    assert_eq!((status, body["exists"].clone()), (409, json!(true)));
    assert_eq!(check("documents/notes.txt", 1000, true).0, 200);
    let (status, body) = check("documents/Russian", 1000, true);
    assert_eq!((status, body["exists"].clone()), (409, Value::Null), "a folder can't be replaced");
    assert_eq!(check("verso-redesign/bin/tool", 1000, false).0, 403);
    assert_eq!(check("VERSO-REDESIGN", 1000, false).0, 403);
    assert_eq!(check("documents/a:b.txt", 1000, false).0, 400);
    assert_eq!(check("documents/Big.epub", 20 * 1024 * 1024 * 1024, false).0, 507);
    assert_eq!(env.json("GET", "/api/files/check?path=documents/x.txt", b"").0, 400, "the size is required");
    // A check writes nothing.
    assert!(!env.root.join("documents/New.epub").exists());
    env.no_part_files();
}

#[test]
fn sweeping_a_folder_removes_only_stale_parts() {
    let env = Env::new();
    let old = std::time::SystemTime::now() - Duration::from_secs(3600);
    let stale = env.root.join("documents/.verso-upload.part");
    File::create(&stale).unwrap().set_modified(old).unwrap();
    let fresh = env.root.join("documents/.verso-upload.2.part");
    File::create(&fresh).unwrap();
    // An upload still writing stays, even if the clock jumped past its date.
    let writing = env.root.join("documents/.verso-upload.3.part");
    let live = crate::transfer::server::PartFile::create(writing.clone()).unwrap();
    File::options().write(true).open(&writing).unwrap().set_modified(old).unwrap();
    super::sweep_stale_parts(&env.root.join("documents"));
    assert!(!stale.exists());
    assert!(fresh.exists());
    assert!(writing.exists());
    drop(live);
    assert!(!writing.exists());
}

#[test]
fn listings_remove_parts_left_by_unfinished_uploads() {
    let env = Env::new();
    let old = std::time::SystemTime::now() - Duration::from_secs(3600);
    let part = |path: &str, modified: Option<std::time::SystemTime>| {
        let file = File::create(env.root.join(path)).unwrap();
        if let Some(time) = modified {
            file.set_modified(time).unwrap();
        }
    };
    part("documents/.verso-upload.part", Some(old));
    part("documents/.verso-upload.3.part", None);
    part("verso-redesign/bin/.verso-upload.part", Some(old));
    fs::write(env.root.join("documents/.verso-upload.txt"), "mine").unwrap();
    let names = env.names("documents", true);
    assert!(names.iter().all(|n| !n.ends_with(".part")), "{names:?}");
    assert!(names.contains(&".verso-upload.txt".to_owned()));
    // Only the stale one goes: the fresh one may be an upload still running.
    assert!(!env.root.join("documents/.verso-upload.part").exists());
    assert!(env.root.join("documents/.verso-upload.3.part").exists());
    // Read-only folders are never changed.
    env.names("verso-redesign/bin", true);
    assert!(env.root.join("verso-redesign/bin/.verso-upload.part").exists());
    assert!(env.root.join("documents/.verso-upload.txt").exists());
}

#[test]
fn a_case_only_rename_goes_through_a_temporary_name_where_the_new_one_seems_taken() {
    let dir = tempfile::tempdir().unwrap();
    let (from, to) = (dir.path().join("notes.txt"), dir.path().join("Notes.txt"));
    fs::write(&from, "mine").unwrap();
    // Stands in for case-insensitive storage, where `to` finds `from` itself.
    if !to.exists() {
        std::os::unix::fs::symlink(&from, &to).unwrap();
    }
    super::recase(&from, &to).unwrap();
    assert!(fs::symlink_metadata(&to).unwrap().is_file());
    assert_eq!(fs::read_to_string(&to).unwrap(), "mine");
    let mut left = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect::<Vec<_>>();
    left.sort();
    assert_eq!(left, ["Notes.txt"]);
}

#[test]
fn upload_part_names_are_refused() {
    let env = Env::new();
    for name in [".verso-upload.part", ".verso-upload.2.part", ".VERSO-UPLOAD.PART"] {
        assert_eq!(env.put(&format!("documents/{name}"), false, b"x").0, 400, "{name}");
        assert_eq!(env.post("rename", json!({ "path": "documents/notes.txt", "name": name })).0, 400, "{name}");
        assert_eq!(env.post("mkdir", json!({ "path": "documents", "name": name })).0, 400, "{name}");
    }
    // Non-part dotfiles remain allowed.
    assert_eq!(env.put("documents/.verso-upload.txt", false, b"x").0, 201);
}

#[cfg(unix)]
#[test]
fn downloading_a_fifo_returns_400_without_blocking() {
    let env = Env::new();
    let fifo = env.root.join("documents/pipe.txt");
    let c_path = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
    let (status, _, _) = env.req("GET", "/api/files/download?path=documents/pipe.txt", b"");
    assert_eq!(status, 400);
}

#[test]
fn deep_folders_delete_on_a_small_stack() {
    // Connection threads have a small stack; a recursive walk ran out.
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().canonicalize().unwrap().join("top");
    // Resolve /var -> /private/var before budgeting PATH_MAX; the host
    // expands that prefix during create_dir_all. Keep the same small stack
    // and use the deepest representable tree, up to the original 1000 levels.
    let depth = 1000.min((libc::PATH_MAX as usize).saturating_sub(top.as_os_str().len() + 3) / 2);
    assert!(depth >= 256, "the temporary root is too long for the deep-tree check");
    let bottom = (0..depth).fold(top.clone(), |path, _| path.join("a"));
    fs::create_dir_all(&bottom).unwrap();
    fs::write(bottom.join("f"), "x").unwrap();
    let walk = top.clone();
    let removed = std::thread::Builder::new()
        .stack_size(64 * 1024)
        .spawn(move || remove_tree(&walk, &Stop::default()))
        .unwrap()
        .join()
        .unwrap();
    removed.unwrap();
    assert!(!top.exists());
}

#[test]
fn fork_scope_protects_stock_even_in_developer_mode_and_through_links() {
    let env = Env::scoped(true, list_names, true);
    env.store.save_library_folders(vec![env.root.join("documents/Russian")]).unwrap();
    let stock = env.root.join("documents/notes.txt");
    std::os::unix::fs::symlink(&stock, env.root.join("verso-redesign/stock-link")).unwrap();
    assert_eq!(env.put("documents/notes.txt", true, b"overwritten").0, 403);
    assert_eq!(env.req("GET", "/api/files/download?path=documents/notes.txt", b"").0, 404);
    assert!(matches!(env.put("verso-redesign/stock-link", true, b"overwritten").0, 403 | 404 | 409));
    assert_eq!(env.delete("documents", true).0, 403);
    assert_ne!(env.delete("", true).0, 200);
    assert_eq!(fs::read(&stock).unwrap(), b"notes");
    assert_eq!(env.put("verso-redesign/data/exports/copy.txt", false, b"copy").0, 201);
}

#[test]
fn scoped_files_follow_library_changes_without_exposing_siblings_or_mutating_books() {
    let env = Env::scoped(false, list_names, true);
    let docs = env.root.join("documents");
    for name in ["epub", "epub-redesign", "epub-redesign/Book.sdr"] {
        fs::create_dir(docs.join(name)).unwrap();
    }
    fs::write(docs.join("epub-redesign/Book.epub"), "book").unwrap();
    fs::write(docs.join("KOReader.sh"), "launcher").unwrap();
    env.store.save_library_folders(vec![docs.join("epub-redesign")]).unwrap();
    assert_eq!(env.names("documents", true), ["epub-redesign"]);
    assert_eq!(env.list("documents").1["writable"], false);
    assert_eq!(env.list("documents/epub").0, 404);
    assert_eq!(env.entry("documents", "epub-redesign")["writable"], false);
    assert_eq!(env.delete("documents/epub-redesign", true).0, 403);
    assert_eq!(env.list("documents/epub-redesign").1["writable"], true);
    assert_eq!(env.names("documents/epub-redesign", true), ["Book.epub"]);
    let book = env.entry("documents/epub-redesign", "Book.epub");
    assert_eq!(book["book"], true);
    assert_eq!(book["writable"], false);
    assert_eq!(env.delete("documents/epub-redesign/Book.epub", false).0, 409);
    assert_eq!(env.req("GET", "/api/files/download?path=documents/epub-redesign/Book.epub", b"").2, b"book");
    assert_eq!(env.put("documents/epub-redesign/info.bin", false, b"data").0, 201);
    assert_eq!(env.post("mkdir", json!({"path":"documents/epub-redesign","name":"New"})).0, 201);
    assert_eq!(env.post("rename", json!({"path":"documents/epub-redesign/New","name":"Shelf"})).0, 200);
    assert_eq!(
        env.post("move", json!({"path":"documents/epub-redesign/info.bin","to":"documents/epub-redesign/Shelf"})).0,
        200
    );
    assert_eq!(env.delete("documents/epub-redesign/Shelf", false).0, 200);
    env.store.save_library_folders(vec![docs.clone()]).unwrap();
    assert_eq!(env.list("documents").1["writable"], true);
    assert_eq!(env.put("documents/epub/allowed.bin", false, b"allowed").0, 201);
    assert_eq!(env.delete("documents/epub/allowed.bin", false).0, 200);
    assert_eq!(env.put("documents/KOReader.sh", true, b"replacement").0, 403);
    assert_eq!(fs::read(docs.join("KOReader.sh")).unwrap(), b"launcher");
    assert_eq!(env.delete("documents/epub-redesign", true).0, 403);
    assert_eq!(fs::read(docs.join("epub-redesign/Book.epub")).unwrap(), b"book");
    env.no_part_files();
}

#[test]
fn installed_fork_disallows_developer_replacement_of_activation_owners() {
    let env = Env::scoped(true, list_names, true);
    for leaf in [
        "verso-redesign",
        "verso-redesign.sh",
        "installed.json",
        "update/previous/plan.txt",
        "update/staged/app/verso-redesign",
        "tools/report.sh",
        "bin/vrd-titlebar",
    ] {
        let rel = format!("verso-redesign/{leaf}");
        let path = env.root.join(&rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"owner").unwrap();
        assert_eq!(env.put(&rel, true, b"replacement").0, 403, "{rel}");
        assert_eq!(env.delete(&rel, true).0, 403, "{rel}");
        assert_eq!(env.post("rename", json!({"path":rel,"name":"other"})).0, 403);
        crate::store::preservation_evidence(&format!("r04-files-{leaf}"), b"owner", &fs::read(&path).unwrap());
    }
    for entry in ["documents/Verso Redesign.sh", "extensions/verso-redesign/menu.json"] {
        let before = fs::read(env.root.join(entry)).unwrap();
        assert!(matches!(env.put(entry, true, b"replacement").0, 403 | 404));
        assert!(matches!(env.delete(entry, true).0, 403 | 404));
        assert!(matches!(env.post("rename", json!({"path":entry,"name":"other"})).0, 403 | 404));
        crate::store::preservation_evidence(entry, &before, &fs::read(env.root.join(entry)).unwrap());
    }
    assert_eq!(env.delete("verso-redesign/update", true).0, 403);
    assert_eq!(env.put("verso-redesign/data/exports/ok.txt", false, b"ordinary").0, 201);
    assert_eq!(env.put("verso-redesign/note.bin", false, b"ordinary").0, 201);
}

#[test]
fn raw_recovery_archive_is_confidential_in_every_transfer_mode() {
    let bytes = br#"{"deepl_api_key":"synthetic-not-a-key","progress_sync":{"key":"synthetic-old-token"},"future_secret":"synthetic"}"#;
    for name in ["settings.drawer-v1.original.json", "settings.json"] {
        for developer in [false, true] {
            let env = Env::with_developer(developer);
            let path = env.root.join("verso-redesign/data").join(name);
            fs::write(&path, bytes).unwrap();
            for suffix in ["", ".tmp", ".bad", ".backup"] {
                let leaf = format!("{name}{suffix}");
                fs::write(path.with_file_name(&leaf), bytes).unwrap();
                assert!(!env.names("verso-redesign/data", true).contains(&leaf));
                let url = format!("/api/files/download?path=verso-redesign/data/{leaf}");
                let (status, _, body) = env.req("GET", &url, b"");
                assert_eq!(status, 404);
                assert!(!body.windows(19).any(|w| w == b"synthetic-old-token"));
                assert_ne!(env.delete(&format!("verso-redesign/data/{leaf}"), false).0, 200);
                assert_eq!(fs::read(path.with_file_name(leaf)).unwrap(), bytes);
            }
        }
        let env = Env::with_developer(true);
        let path = env.root.join("verso-redesign/data").join(name);
        fs::write(&path, bytes).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&path, env.root.join("documents/innocent.json")).unwrap();
            assert_eq!(env.req("GET", "/api/files/download?path=documents/innocent.json", b"").0, 404);
            assert!(!env.names("documents", true).contains(&"innocent.json".into()));
        }
        for layout in [Layout::Kindle, Layout::Kobo] {
            for name in [name, "SETTINGS.DRAWER-V1.ORIGINAL.JSON.tmp"] {
                assert!(!classify(layout, &["custom-data".into(), name.into()]).visible(true));
            }
        }
    }
}

#[test]
fn deep_custom_archive_short_name_alias_is_refused_before_reading() {
    let env = Env::with_listing(fat_listing);
    let path = env.root.join("documents/custom/deep/SETTIN~1.JSO");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let original = b"synthetic-archive-content";
    fs::write(&path, original).unwrap();
    assert_eq!(env.req("GET", "/api/files/download?path=documents/custom/deep/SETTIN~1.JSO", b"").0, 400);
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn ssh_trust_material_and_raw_logs_are_confidential_in_all_modes() {
    for developer in [false, true] {
        let env = Env::with_developer(developer);
        let folder = env.root.join("verso-redesign/ssh");
        fs::create_dir_all(&folder).unwrap();
        for name in ["dropbear_ed25519_host_key", "authorized_keys", "authorized_keys.tmp", "host-key.backup"] {
            let path = folder.join(name);
            fs::write(&path, b"synthetic-private-key").unwrap();
            let relative = format!("verso-redesign/ssh/{name}");
            assert_eq!(env.req("GET", &format!("/api/files/download?path={relative}"), b"").0, 404);
            assert_ne!(env.put(&relative, true, b"overwrite").0, 200);
            assert_ne!(env.delete(&relative, false).0, 200);
            let payload = serde_json::json!({"path":relative,"name":"exposed.txt"}).to_string();
            assert_ne!(env.json("POST", "/api/files/rename", payload.as_bytes()).0, 200);
            assert_eq!(fs::read(&path).unwrap(), b"synthetic-private-key");
        }
        assert!(!env.names("verso-redesign", true).contains(&"ssh".into()));
        assert_eq!(env.list("verso-redesign/ssh").0, 404);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(folder.join("dropbear_ed25519_host_key"), env.root.join("documents/alias.txt"))
                .unwrap();
            assert_eq!(env.req("GET", "/api/files/download?path=documents/alias.txt", b"").0, 404);
        }
        let log = env.root.join("verso-redesign/verso-redesign.log.old");
        fs::write(&log, "old-secret").unwrap();
        assert_eq!(env.req("GET", "/api/files/download?path=verso-redesign/verso-redesign.log.old", b"").0, 404);
    }
}

#[test]
fn canonical_and_lexical_class_composition_never_broadens_visibility_or_writes() {
    let classes = [
        Class::User,
        Class::Browse,
        Class::App,
        Class::LiveData,
        Class::Report,
        Class::System,
        Class::Cache,
        Class::Confidential,
    ];
    for developer in [false, true] {
        for left in classes {
            for right in classes {
                let merged = left.stricter(right);
                assert!(!merged.visible(developer) || (left.visible(developer) && right.visible(developer)));
                assert!(!merged.writable(developer) || (left.writable(developer) && right.writable(developer)));
            }
        }
    }
}

#[test]
fn published_file_sync_failure_marks_resources_and_blocks_even_explicit_replace_retry() {
    for overwrite in [false, true] {
        let env = Env::new();
        let path = "documents/uncertain.bin";
        let target = env.root.join(path);
        if overwrite {
            fs::write(&target, b"old").unwrap();
        }
        super::server::fail_post_publish_sync(target.clone());
        let (status, response) = env.put(path, overwrite, b"published");
        assert_eq!(status, 500, "{response}");
        assert_eq!(response["outcome"], "published-uncertain");
        assert_eq!(response["path"], path);
        let feedback = response["error"].as_str().unwrap();
        assert!(feedback.contains("uncertain.bin in Files / documents"));
        assert!(!feedback.contains(env.root.to_str().unwrap()));
        assert!(feedback.contains("does not prove physical durability"));
        assert_eq!(fs::read(&target).unwrap(), b"published");
        assert!(env.library_changed.load(Ordering::SeqCst));
        assert!(env.activity.events.lock().unwrap().is_empty(), "no confirmed success event");
        fs::write(&target, b"unrelated").unwrap();
        for replace in [false, true] {
            assert_eq!(env.put(path, replace, b"retry").0, 409);
            let url = format!("/api/files/check?path={path}&size=5&overwrite={}", u8::from(replace));
            assert_eq!(env.json("GET", &url, b"").0, 409);
            assert_eq!(fs::read(&target).unwrap(), b"unrelated");
        }
        env.no_part_files();
    }
    // The active-data refusal happens before any publication or sync stage.
    let env = Env::with_developer(true);
    let target = env.root.join("verso-redesign/data/books/uncertain.json");
    assert_eq!(env.put("verso-redesign/data/books/uncertain.json", false, b"{}").0, 403);
    assert!(!target.exists());
    assert!(!env.store.live_data_edited());
}

#[path = "tests/reports.rs"]
mod reports;

#[test]
fn custom_data_root_aliases_and_ancestors_cannot_bypass_active_owners() {
    let env = Env::at_data_root(true, list_names, false, "documents/private-state");
    let root = env.root.join("documents/private-state");
    fs::create_dir_all(root.join("books")).unwrap();
    fs::write(root.join("books/a.json"), b"{\"position\":\"original\"}").unwrap();
    std::os::unix::fs::symlink(&root, env.root.join("documents/alias-state")).unwrap();
    for path in ["documents/private-state/books/a.json", "documents/alias-state/books/a.json"] {
        assert_eq!(env.put(path, true, b"{}").0, 403);
        assert_eq!(env.delete(path, false).0, 403);
    }
    assert_eq!(env.delete("documents", true).0, 403);
    assert_eq!(env.post("rename", json!({"path":"documents/private-state","name":"moved"})).0, 403);
    crate::store::preservation_evidence(
        "r02-custom-root-http-refusal",
        b"{\"position\":\"original\"}",
        &fs::read(root.join("books/a.json")).unwrap(),
    );
    let files = Files::new(
        env.root.clone(),
        env.store.clone(),
        Space::new(Arc::new(|_| Ok(1024 * 1024))),
        env.activity.clone(),
        true,
        env.library_changed.clone(),
        env.dictionaries_changed.clone(),
    );
    assert_eq!(files.class_for(&s(&["documents", "PRIVATE-STATE", "books", "a.json"])), Class::LiveData);
}

#[test]
fn managed_sources_sidecars_aliases_and_ancestors_are_refused_before_publication() {
    let env = Env::with_developer(true);
    let path = env.root.join("documents/Russian/Book.epub");
    fs::write(&path, b"source authority").unwrap();
    let mut book = crate::library::selection_tests::book(0);
    book.id = "managed".into();
    book.path = path.clone();
    env.store.save_library(&crate::library::LibraryIndex { books: vec![book], ..Default::default() }).unwrap();
    fs::create_dir_all(path.with_extension("sdr")).unwrap();
    let sidecar = path.with_extension("sdr").join("metadata.epub.lua");
    fs::write(&sidecar, b"sidecar authority").unwrap();
    std::os::unix::fs::symlink(env.root.join("documents/Russian"), env.root.join("alias")).unwrap();
    fs::hard_link(&path, env.root.join("hardlink.bin")).unwrap();
    for raw in [
        "documents/Russian/Book.epub",
        "alias/Book.epub",
        "hardlink.bin",
        "documents/Russian/Book.sdr/metadata.epub.lua",
    ] {
        assert_eq!(env.put(raw, true, b"replacement").0, 409, "{raw}");
        assert_eq!(env.delete(raw, true).0, 409, "{raw}");
        assert_eq!(env.post("rename", json!({"path":raw,"name":"other.bin"})).0, 409, "{raw}");
        assert_eq!(env.post("move", json!({"path":raw,"to":"fonts"})).0, 409, "{raw}");
    }
    assert_eq!(env.delete("documents/Russian", true).0, 409);
    assert_eq!(env.put("documents/ordinary.bin", false, b"ordinary").0, 201);
    assert_eq!(env.post("mkdir", json!({"path":"documents","name":"unrelated.sdr"})).0, 201);
    crate::store::preservation_evidence("r03-managed-source", b"source authority", &fs::read(path).unwrap());
    crate::store::preservation_evidence("r03-associated-sidecar", b"sidecar authority", &fs::read(sidecar).unwrap());
    env.no_part_files();
}

#[test]
fn streamed_overwrite_cannot_inherit_replaced_target_or_lose_active_parent() {
    let env = Env::new();
    fs::create_dir(env.root.join("ordinary")).unwrap();
    let target = env.root.join("ordinary/file.bin");
    fs::write(&target, b"first").unwrap();
    let mut stream = TcpStream::connect(env.server.addr()).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    write!(stream, "PUT /api/files?path=ordinary/file.bin&overwrite=1 HTTP/1.1\r\nHost: verso.local\r\nCookie: {}\r\nX-Verso-Request: 1\r\nContent-Length: 6\r\nConnection: close\r\n\r\na", env.cookie).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !fs::read_dir(env.root.join("ordinary"))
        .unwrap()
        .any(|e| e.unwrap().file_name().to_string_lossy().contains(".verso-upload"))
    {
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert_eq!(env.post("rename", json!({"path":"ordinary","name":"moved"})).0, 409);
    // Simulate another source owner replacing the selected target while the
    // admitted HTTP body is incomplete. Its authority must not transfer.
    fs::rename(&target, env.root.join("original.bin")).unwrap();
    fs::write(&target, b"replacement authority").unwrap();
    stream.write_all(b"bcdef").unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 409"), "{response}");
    crate::store::preservation_evidence(
        "r03-replaced-upload-target",
        b"replacement authority",
        &fs::read(target).unwrap(),
    );
    env.no_part_files();
}

#[test]
fn parent_sync_failure_retains_published_files_uncertainty() {
    let env = Env::new();
    let target = env.root.join("documents/published.bin");
    super::server::fail_post_publish_parent_sync(target.clone());
    let (status, value) = env.put("documents/published.bin", false, b"published");
    assert_eq!(status, 500);
    assert_eq!(value["outcome"], "published-uncertain");
    assert_eq!(fs::read(target).unwrap(), b"published");
    assert!(env.activity.events.lock().unwrap().is_empty());
    assert_eq!(env.put("documents/published.bin", true, b"retry").0, 409);
}
