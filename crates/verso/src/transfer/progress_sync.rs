//! The Sync tab API: read and update progress sync's server address,
//! username and password over Wi-Fi, so readers can paste them from a phone
//! or computer instead of typing them on e-ink. As on the Kindle, only the
//! password's MD5 is saved (kosync's key), and responses never carry it:
//! only whether one is saved. Turning sync on and the server stay on the Kindle.

use std::sync::Arc;

use serde_json::{Value, json};

use super::Activity;
use super::http::{Body, Response};
use super::upload::{ActivitySink, err, read_json};
use crate::store::{Settings, Store};
use crate::sync::{parse_address, password_key};

const MAX_BODY: usize = 2048;
/// The longest address, username and password, as the Kindle's fields take.
const MAX_ADDRESS: usize = 512;
const MAX_LOGIN: usize = 256;

pub struct ProgressSync {
    store: Store,
    activity: Arc<dyn ActivitySink>,
}

impl ProgressSync {
    pub fn new(store: Store, activity: Arc<dyn ActivitySink>) -> Self {
        Self { store, activity }
    }

    /// `GET /api/sync`
    pub fn get(&self) -> Response {
        Response::json(200, &self.state(&self.store.settings()))
    }

    /// `PUT /api/sync`: each field given replaces the saved one; an empty
    /// address or username clears it.
    pub fn update(&self, body: &mut Body<'_>) -> Response {
        if self.store.live_data_edited() {
            return Response::json(
                409,
                &json!({ "error": "Restart Verso to apply your edits first: tap Done on the Kindle.", "restart": true }),
            );
        }
        #[derive(serde::Deserialize)]
        struct Update {
            address: Option<String>,
            username: Option<String>,
            password: Option<String>,
        }
        let update: Update = match read_json(body, MAX_BODY, "Invalid JSON body.") {
            Ok(update) => update,
            Err(response) => return response,
        };
        let address = match update.address.as_deref().map(parse_address) {
            Some(Ok(address)) if address.len() > MAX_ADDRESS => return err(400, "The address is too long."),
            Some(Ok(address)) => Some(address),
            Some(Err(why)) => return err(400, &format!("{why}.")),
            None => None,
        };
        let username = update.username.map(|u| u.trim().to_owned());
        if let Some(username) = &username
            && (username.len() > MAX_LOGIN || username.chars().any(char::is_control))
        {
            return err(400, "Invalid username.");
        }
        let key = match update.password.as_deref() {
            Some("") => return err(400, "Enter a password."),
            Some(p) if p.len() > MAX_LOGIN => return err(400, "The password is too long."),
            Some(p) => Some(password_key(p)),
            None => None,
        };
        let changed = address.is_some() || username.is_some() || key.is_some();
        let mut updated = None;
        if let Err(e) = self.store.update_settings(|settings| {
            let sync = &mut settings.progress_sync;
            if let Some(address) = address {
                sync.address = address;
            }
            if let Some(username) = username {
                sync.username = username;
            }
            if let Some(key) = key {
                sync.key = key;
            }
            updated = Some(settings.clone());
        }) {
            log::error!("web app: saving progress sync settings: {e:#}");
            return err(500, "Couldn't save the sync settings.");
        }
        let settings = updated.unwrap();
        // Never the address or the login: reports would have to redact them.
        log::info!("web app: updated the progress sync login");
        if changed {
            self.activity.push(Activity::Setting { label: "Sync login saved".to_owned() });
        }
        Response::json(200, &self.state(&settings))
    }

    fn state(&self, settings: &Settings) -> Value {
        let sync = &settings.progress_sync;
        json!({
            "on": sync.on,
            "preset": sync.preset,
            "address": sync.address,
            "username": sync.username,
            "has_password": !sync.key.is_empty(),
            "restart": self.store.live_data_edited(),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::transfer::api::{Api, Context};
    use crate::transfer::auth::Auth;
    use crate::transfer::server::{Server, Timeouts};
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::Mutex;
    use std::time::Duration;

    #[derive(Default)]
    pub(crate) struct Recorded(pub Mutex<Vec<Activity>>);

    impl ActivitySink for Recorded {
        fn begin_receiving(&self, _name: String) -> u64 {
            0
        }
        fn finish_receiving(&self, _id: u64, _received: Option<Activity>) {}
        fn push(&self, activity: Activity) {
            self.0.lock().unwrap().push(activity);
        }
    }

    /// A web app with the Sync tab, signed in.
    pub(crate) struct Env {
        dir: tempfile::TempDir,
        pub store: Store,
        server: Server,
        cookie: String,
        pub activity: Arc<Recorded>,
    }

    impl Env {
        pub fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::at(dir.path().join("data"));
            let activity = Arc::new(Recorded::default());
            let progress_sync = ProgressSync::new(store.clone(), activity.clone());
            let api = Arc::new(Api::new(
                Auth::with_code("4827".into()),
                Context {
                    port: 80,
                    names: Box::new(|| vec!["verso.local".into()]),
                    status: Box::new(|| json!({})),
                    changed: Box::new(|| {}),
                    books: None,
                    dictionaries: None,
                    files: None,
                    progress_sync: Some(progress_sync),
                },
            ));
            let server = Server::start("127.0.0.1:0".parse().unwrap(), api, Timeouts::default()).unwrap();
            let mut env = Self { dir, store, server, cookie: String::new(), activity };
            let (status, head, _) = env
                .raw("POST /api/login HTTP/1.1\r\nHost: verso.local\r\nX-Verso-Request: 1\r\n", r#"{"code":"4827"}"#);
            assert_eq!(status, 200);
            env.cookie =
                head.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).unwrap().split(';').next().unwrap().into();
            env
        }

        fn raw(&self, head: &str, body: &str) -> (u16, String, String) {
            let mut stream = TcpStream::connect(self.server.addr()).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let req = format!("{head}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            stream.write_all(req.as_bytes()).unwrap();
            let mut resp = String::new();
            stream.read_to_string(&mut resp).unwrap();
            let (h, b) = resp.split_once("\r\n\r\n").unwrap();
            (h[9..12].parse().unwrap(), h.to_owned(), b.to_owned())
        }

        pub fn dir(&self) -> &std::path::Path {
            self.dir.path()
        }

        pub fn get(&self, path: &str) -> (u16, Value) {
            let head = format!("GET {path} HTTP/1.1\r\nHost: verso.local\r\nCookie: {}\r\n", self.cookie);
            let (code, _, body) = self.raw(&head, "");
            (code, serde_json::from_str(&body).unwrap())
        }

        pub fn put(&self, path: &str, payload: Value) -> (u16, Value) {
            let head = format!(
                "PUT {path} HTTP/1.1\r\nHost: verso.local\r\nCookie: {}\r\nX-Verso-Request: 1\r\n",
                self.cookie
            );
            let (code, _, body) = self.raw(&head, &payload.to_string());
            (code, serde_json::from_str(&body).unwrap())
        }
    }

    #[test]
    fn saves_the_login_rejects_bad_addresses_and_never_echoes_the_key() {
        let env = Env::new();
        let (code, body) = env.get("/api/sync");
        assert_eq!(code, 200);
        assert_eq!(
            body,
            json!({"on": false, "preset": "book_orbit", "address": "", "username": "", "has_password": false, "restart": false})
        );

        // An address needs its scheme and holds no spaces; nothing is saved.
        for bad in ["sync.example.lan", "http://", "https://a b", "http://x\r\nX: 1"] {
            let (code, body) = env.put("/api/sync", json!({"address": bad, "username": "reader"}));
            assert_eq!(code, 400, "{bad}: {body}");
        }
        assert_eq!(env.store.settings().progress_sync, Default::default());
        assert_eq!(env.put("/api/sync", json!({"password": ""})).0, 400);
        assert_eq!(env.put("/api/sync", json!({"username": "a\nb"})).0, 400);

        let (code, body) = env.put(
            "/api/sync",
            json!({"address": " http://sync.example.lan:3000\n", "username": " reader ", "password": "hunter2"}),
        );
        assert_eq!(code, 200);
        assert_eq!(
            body,
            json!({"on": false, "preset": "book_orbit", "address": "http://sync.example.lan:3000", "username": "reader", "has_password": true, "restart": false})
        );
        let sync = env.store.settings().progress_sync;
        assert_eq!(sync.key, "2ab96390c7dbe3439de74d0c9b0b1767", "only the password's MD5 is saved");
        assert!(!sync.on, "turning sync on stays on the Kindle");
        let saved = std::fs::read_to_string(env.dir().join("data/settings.json")).unwrap();
        assert!(!saved.contains("hunter2"), "{saved}");
        for (_, body) in [env.get("/api/sync"), env.put("/api/sync", json!({"username": "reader"}))] {
            let text = body.to_string();
            assert!(!text.contains("hunter2") && !text.contains(&sync.key), "{text}");
        }
        assert!(!env.activity.0.lock().unwrap().is_empty());

        // Live-data edits lock writes with 409.
        env.store.note_live_data_edit();
        assert_eq!(env.put("/api/sync", json!({"username": "other"})).0, 409);
    }
}
