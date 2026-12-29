use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ts201_web::http::{Request, Response};
use ts201_web::ui::{handle_at, html, State, System};

/// Records what the pages ask of the device.
#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Vec<String>>>);

impl System for Fake {
    fn hash(&self, password: &str, salt: &str) -> Result<String, String> {
        self.0.lock().unwrap().push("hash".into());
        Ok(format!("$6${salt}$of:{password}"))
    }
}

/// A browser at the pages of a device with the given configuration.
struct Browser {
    state: State,
    calls: Fake,
    root: PathBuf,
    cookie: Option<String>,
    csrf: String,
    now: Instant,
}

impl Browser {
    fn new(name: &str, config: &str) -> Browser {
        let root = std::env::temp_dir().join(format!("ts201-ui-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("config")).unwrap();
        let file = root.join("config/ts201.conf");
        fs::write(&file, config).unwrap();
        let calls = Fake::default();
        let state = State::new(file, root.clone(), Box::new(calls.clone()));
        Browser { state, calls, root, cookie: None, csrf: String::new(), now: Instant::now() }
    }

    fn send(&mut self, method: &str, path: &str, form: Vec<(String, String)>) -> Response {
        let request = Request { method: method.into(), path: path.into(), cookie: self.cookie.clone(), form };
        let response = handle_at(&mut self.state, &request, self.now);
        for (name, value) in &response.headers {
            if *name == "Set-Cookie" {
                self.cookie = Some(value.split(';').next().unwrap().to_string());
            }
        }
        if let Some(rest) = response.body.split("name=\"csrf\" value=\"").nth(1) {
            self.csrf = rest.split('"').next().unwrap().to_string();
        }
        response
    }

    fn get(&mut self, path: &str) -> Response {
        self.send("GET", path, vec![])
    }

    /// With the token of the last page seen.
    fn post(&mut self, path: &str, fields: &[(&str, &str)]) -> Response {
        let mut form: Vec<(String, String)> =
            fields.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        form.push(("csrf".into(), self.csrf.clone()));
        self.send("POST", path, form)
    }

    fn set_up(&mut self) {
        self.get("/setup");
        let response = self.post("/setup", &[("password", "geheim123"), ("repeat", "geheim123")]);
        assert_eq!(response.status, 303, "{}", response.body);
        self.get("/");
    }
}

fn location(response: &Response) -> (u16, &str) {
    let target = response.headers.iter().find(|h| h.0 == "Location").map_or("", |h| &h.1);
    (response.status, target)
}

#[test]
fn text_is_escaped() {
    assert_eq!(html::escape("<a b=\"&'\">"), "&lt;a b=&quot;&amp;&#39;&quot;&gt;");
    assert!(html::page("<t>", "<p>body</p>").contains("&lt;t&gt;"));
}

#[test]
fn without_a_password_every_page_leads_to_the_setup() {
    let mut browser = Browser::new("setup", "");
    for path in ["/", "/login", "/nichts"] {
        assert_eq!(location(&browser.get(path)), (303, "/setup"), "{path}");
    }
    assert_eq!(browser.get("/setup").status, 200);
}

#[test]
fn a_short_or_mistyped_password_is_refused() {
    let mut browser = Browser::new("short", "");
    browser.get("/setup");
    for (password, repeat) in [("kurz123", "kurz123"), ("geheim123", "geheim124")] {
        let response = browser.post("/setup", &[("password", password), ("repeat", repeat)]);
        assert_eq!(response.status, 200);
        assert!(!browser.root.join("config/web/password").exists());
    }
}

#[test]
fn the_setup_gives_a_session_and_closes() {
    let mut browser = Browser::new("first", "hostname = box\n");
    browser.set_up();
    let start = browser.get("/");
    assert_eq!(start.status, 200);
    assert!(start.body.contains("box"), "{}", start.body);
    let stored = fs::read_to_string(browser.root.join("config/web/password")).unwrap();
    assert!(stored.starts_with("$6$"), "{stored}");
    assert_eq!(browser.get("/setup").status, 403);
    assert_eq!(browser.get("/nichts").status, 404);
}

#[test]
fn the_cookie_is_protected() {
    let mut browser = Browser::new("cookie", "");
    browser.get("/setup");
    let response = browser.post("/setup", &[("password", "geheim123"), ("repeat", "geheim123")]);
    let cookie = &response.headers.iter().find(|h| h.0 == "Set-Cookie").unwrap().1;
    for part in ["session=", "HttpOnly", "Secure", "SameSite=Strict"] {
        assert!(cookie.contains(part), "{cookie}");
    }
}

#[test]
fn logout_and_login() {
    let mut browser = Browser::new("login", "");
    browser.set_up();
    let session = browser.cookie.clone();
    assert_eq!(location(&browser.post("/logout", &[])), (303, "/login"));
    browser.cookie = session;
    assert_eq!(location(&browser.get("/")), (303, "/login"), "the old session is gone");

    browser.cookie = None;
    browser.get("/login");
    let wrong = browser.post("/login", &[("password", "geheim124")]);
    assert_eq!(wrong.status, 403);
    assert!(wrong.headers.iter().all(|h| h.0 != "Set-Cookie"));
    // Guessing is slowed down, also with the right password.
    assert_eq!(browser.post("/login", &[("password", "geheim123")]).status, 403);
    assert!(browser.cookie.is_none());
    browser.now += Duration::from_secs(3);
    assert_eq!(location(&browser.post("/login", &[("password", "geheim123")])), (303, "/"));
    assert_eq!(browser.get("/").status, 200);
}

#[test]
fn a_form_without_its_token_does_nothing() {
    let mut browser = Browser::new("csrf", "");
    browser.get("/setup");
    let calls = browser.calls.clone();
    for token in ["", "guessed"] {
        browser.csrf = token.into();
        let response = browser.post("/setup", &[("password", "geheim123"), ("repeat", "geheim123")]);
        assert_eq!(response.status, 403);
    }
    assert!(calls.0.lock().unwrap().is_empty());
    browser.set_up();
    let token = std::mem::replace(&mut browser.csrf, "guessed".into());
    assert_eq!(browser.post("/logout", &[]).status, 403);
    browser.csrf = token;
    assert_eq!(browser.get("/").status, 200, "still logged in");
}

#[test]
fn an_idle_session_ends() {
    let mut browser = Browser::new("idle", "");
    browser.set_up();
    browser.now += Duration::from_secs(29 * 60);
    assert_eq!(browser.get("/").status, 200);
    browser.now += Duration::from_secs(29 * 60);
    assert_eq!(browser.get("/").status, 200, "activity keeps it");
    browser.now += Duration::from_secs(31 * 60);
    assert_eq!(location(&browser.get("/")), (303, "/login"));
}
