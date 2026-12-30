use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ts201_web::config::{default_address, parse, Config};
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

    fn apply(&self) -> Result<Vec<String>, Vec<String>> {
        self.0.lock().unwrap().push("apply".into());
        Ok(vec![])
    }

    fn set_password(&self, user: &str, password: &str) -> Result<(), String> {
        self.0.lock().unwrap().push(format!("password {user} {password}"));
        Ok(())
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

impl Browser {
    /// Logged in, with nothing recorded yet.
    fn logged_in(name: &str, config: &str) -> Browser {
        let mut browser = Browser::new(name, config);
        browser.set_up();
        browser.calls.0.lock().unwrap().clear();
        browser.get("/network");
        browser
    }

    fn file(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.root.join("config").join(name)).ok()
    }

    fn applied(&self) -> usize {
        self.calls.0.lock().unwrap().iter().filter(|c| *c == "apply").count()
    }

    fn network(&mut self, mode: &str, address: &str, hostname: &str) -> Response {
        self.post("/network", &[("hostname", hostname), ("mode", mode), ("address", address),
                                ("gateway", "10.0.0.1"), ("dns", "")])
    }
}

const OLD: &str = "# by hand\nhostname = box\n[ssh]\nenabled = no\n";

#[test]
fn the_network_page_shows_the_current_values() {
    let mut browser = Browser::logged_in("shows", "");
    let body = browser.get("/network").body;
    let fallback = default_address();
    for part in ["value=\"ts201\"".to_string(), "value=\"dhcp\" selected".into(),
                 format!("value=\"{}/{}\"", fallback.address, fallback.prefix),
                 "Rückfall".into()] {
        assert!(body.contains(&part), "{part} in {body}");
    }
}

#[test]
fn a_wrong_value_changes_nothing() {
    let mut browser = Browser::logged_in("wrong", OLD);
    for (address, hostname) in [("10.0.0.300/8", "box"), ("10.0.0.2/8", "a b"),
                                ("10.0.0.2/8", "box\n[user x]")] {
        let response = browser.network("static", address, hostname);
        assert!(response.body.contains("role=\"alert\""), "{}", response.body);
    }
    assert_eq!(browser.file("ts201.conf").as_deref(), Some(OLD));
    assert_eq!(browser.file("ts201.conf.previous"), None);
    assert_eq!(browser.applied(), 0);
}

#[test]
fn an_unconfirmed_change_is_taken_back() {
    let mut browser = Browser::logged_in("revert", OLD);
    assert_eq!(browser.network("static", "10.0.0.2/8", "box").status, 200);
    assert!(browser.file("ts201.conf").unwrap().contains("address = 10.0.0.2/8"));
    assert!(browser.file("ts201.conf").unwrap().contains("enabled = no"), "the rest stays");
    assert_eq!(browser.file("ts201.conf.previous").as_deref(), Some(OLD));
    assert_eq!(browser.applied(), 1);
    assert!(browser.get("/").body.contains("/network/confirm"));

    browser.state.tick(browser.now + Duration::from_secs(89));
    assert_eq!(browser.applied(), 1);
    browser.state.tick(browser.now + Duration::from_secs(90));
    assert_eq!(browser.file("ts201.conf").as_deref(), Some(OLD));
    assert_eq!(browser.file("ts201.conf.previous"), None);
    assert_eq!(browser.applied(), 2);
}

#[test]
fn a_confirmed_change_stays() {
    let mut browser = Browser::logged_in("confirm", OLD);
    browser.network("static", "10.0.0.2/8", "box");
    browser.get("/network");
    assert_eq!(location(&browser.post("/network/confirm", &[])), (303, "/network"));
    assert_eq!(browser.file("ts201.conf.previous"), None);
    assert_eq!(browser.file("ts201.conf.good"), browser.file("ts201.conf"));
    browser.state.tick(browser.now + Duration::from_secs(200));
    assert!(browser.file("ts201.conf").unwrap().contains("10.0.0.2"));
}

#[test]
fn a_second_change_keeps_the_oldest_file() {
    let mut browser = Browser::logged_in("second", OLD);
    browser.network("static", "10.0.0.2/8", "box");
    browser.get("/network");
    browser.now += Duration::from_secs(60);
    browser.network("static", "10.0.0.3/8", "box");
    assert_eq!(browser.file("ts201.conf.previous").as_deref(), Some(OLD));
    // The time runs from the last change.
    browser.state.tick(browser.now + Duration::from_secs(89));
    assert!(browser.file("ts201.conf").unwrap().contains("10.0.0.3"));
}

#[test]
fn a_new_name_needs_no_confirmation() {
    let mut browser = Browser::logged_in("name", OLD);
    browser.post("/network", &[("hostname", "neu"), ("mode", "dhcp"), ("address", ""),
                               ("gateway", ""), ("dns", "")]);
    assert!(browser.file("ts201.conf").unwrap().contains("hostname = neu"));
    assert_eq!(browser.file("ts201.conf.previous"), None);
    assert_eq!(browser.file("ts201.conf.good"), browser.file("ts201.conf"));
    assert_eq!(browser.applied(), 1);
}

#[test]
fn a_change_still_open_when_the_service_starts_is_taken_back() {
    let mut browser = Browser::logged_in("restart", OLD);
    browser.network("static", "10.0.0.2/8", "box");
    let file = browser.root.join("config/ts201.conf");
    let mut state = State::new(file, browser.root.clone(), Box::new(browser.calls.clone()));
    state.tick(Instant::now() + Duration::from_secs(91));
    assert_eq!(browser.file("ts201.conf").as_deref(), Some(OLD));
}

impl Browser {
    fn config(&self) -> Config {
        parse(&self.file("ts201.conf").unwrap()).unwrap()
    }

    fn called(&self, call: &str) -> bool {
        self.calls.0.lock().unwrap().iter().any(|c| c == call)
    }

    fn add_user(&mut self, name: &str) -> Response {
        self.post("/users/add", &[("name", name), ("password", "geheim-pw"), ("repeat", "geheim-pw")])
    }
}

const PEOPLE: &str = "[user carl]\nuid = 1001\n[user anna]\nuid = 1005\n\
                      [share photos]\nrw = carl anna\n[share docs]\nvolume = 2\nro = carl\n";

#[test]
fn a_new_user_gets_the_smallest_free_uid_and_the_password_stays_out() {
    let mut browser = Browser::logged_in("adduser", PEOPLE);
    let response = browser.add_user("bert");
    assert_eq!(response.status, 200);
    assert!(browser.add_user("dora").body.contains("dora"));
    let uid = |name: &str| browser.config().users.iter().find(|u| u.name == name).unwrap().uid;
    assert_eq!((uid("bert"), uid("dora")), (1000, 1002));
    assert!(browser.called("password bert geheim-pw"));
    assert!(!browser.file("ts201.conf").unwrap().contains("geheim-pw"));
    assert!(!browser.get("/users").body.contains("geheim-pw"));
    assert_eq!(browser.file("ts201.conf.good"), browser.file("ts201.conf"));
}

#[test]
fn a_user_that_may_not_exist_is_refused() {
    let mut browser = Browser::logged_in("badname", PEOPLE);
    for name in ["root", "Anna", "anna", "x]\n[share y", ""] {
        let body = browser.add_user(name).body;
        assert!(body.contains("role=\"alert\""), "{name:?}: {body}");
    }
    let short = browser.post("/users/add", &[("name", "bert"), ("password", "kurz"), ("repeat", "kurz")]);
    assert!(short.body.contains("role=\"alert\""));
    assert_eq!(browser.file("ts201.conf").as_deref(), Some(PEOPLE));
    assert_eq!(browser.applied(), 0);
}

#[test]
fn a_password_is_set_for_known_users_only() {
    let mut browser = Browser::logged_in("password", PEOPLE);
    browser.post("/users/password", &[("name", "carl"), ("password", "neues-pw"), ("repeat", "neues-pw")]);
    assert!(browser.called("password carl neues-pw"));
    let response = browser.post("/users/password",
                                &[("name", "root"), ("password", "neues-pw"), ("repeat", "neues-pw")]);
    assert!(response.body.contains("role=\"alert\""));
    assert!(!browser.called("password root neues-pw"));
}

#[test]
fn a_deleted_user_leaves_the_shares() {
    let mut browser = Browser::logged_in("deluser", PEOPLE);
    browser.post("/users/delete", &[("name", "carl")]);
    let config = browser.config();
    assert_eq!(config.users.len(), 1);
    assert_eq!(config.shares[0].rw, ["anna"]);
    assert!(config.shares[1].ro.is_empty());
}

#[test]
fn shares_are_created_changed_and_deleted() {
    let mut browser = Browser::logged_in("shares", PEOPLE);
    let fields = [("name", "music"), ("volume", "2"), ("user_carl", "ro"), ("user_anna", "rw")];
    browser.post("/shares/save", &fields);
    let share = browser.config().shares[2].clone();
    assert_eq!((share.name.as_str(), share.volume), ("music", 2));
    assert_eq!((share.rw, share.ro), (vec!["anna".to_string()], vec!["carl".to_string()]));

    browser.post("/shares/save", &[("name", "music"), ("volume", "1"), ("user_carl", "-"), ("user_anna", "ro")]);
    let config = browser.config();
    assert_eq!(config.shares.len(), 3);
    assert_eq!((config.shares[2].volume, config.shares[2].rw.len()), (1, 0));
    assert_eq!(config.shares[2].ro, ["anna"]);

    browser.post("/shares/delete", &[("name", "music")]);
    assert_eq!(browser.config().shares.len(), 2);
    for (name, volume) in [("../x", "1"), ("global", "1"), ("ok", "7")] {
        let body = browser.post("/shares/save", &[("name", name), ("volume", volume)]).body;
        assert!(body.contains("role=\"alert\""), "{name}: {body}");
    }
    assert_eq!(browser.config().shares.len(), 2);
}

/// Taking the network change back would take this change with it.
#[test]
fn nothing_else_changes_while_a_network_change_is_open() {
    let mut browser = Browser::logged_in("open", PEOPLE);
    browser.network("static", "10.0.0.2/8", "box");
    let before = browser.file("ts201.conf");
    let body = browser.add_user("bert").body;
    assert!(body.contains("role=\"alert\""), "{body}");
    assert_eq!(browser.file("ts201.conf"), before);
}
