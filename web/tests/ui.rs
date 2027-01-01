use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ts201_web::config::{default_address, parse, Config};
use ts201_web::http::{Request, Response};
use ts201_web::i18n::Msg;
use ts201_web::storage::{Disk, Health, Inventory, Mode, Smart, Volume};
use ts201_web::ui::{handle_at, html, Action, State, System};

/// Records what the pages ask of the device.
#[derive(Clone, Default)]
struct Fake(
    Arc<Mutex<Vec<String>>>,
    /// Held by a test to keep a storage action running.
    Arc<Mutex<()>>,
    /// Held by a test to let the disks fall silent.
    Arc<Mutex<()>>,
    /// Set by a test: vol1 now lives on other disks.
    Arc<AtomicBool>,
    /// Set by a test: an update cannot be started.
    Arc<AtomicBool>,
    /// Set by a test: the started update gave up with this.
    Arc<Mutex<Option<String>>>,
    /// Held by a test to let sda alone fall silent on its page.
    Arc<Mutex<()>>,
    /// Held by a test to let applying the configuration take long.
    Arc<Mutex<()>>,
);

impl System for Fake {
    fn hash(&self, password: &str, salt: &str) -> Result<String, String> {
        self.0.lock().unwrap().push("hash".into());
        Ok(format!("$6${salt}$of:{password}"))
    }

    fn apply(&self) -> Result<Vec<Msg>, Vec<Msg>> {
        self.0.lock().unwrap().push("apply".into());
        drop(self.7.lock().unwrap());
        Ok(vec![])
    }

    fn inventory(&self) -> Result<Inventory, String> {
        // Read before waiting: a late answer tells what was there when asked.
        let first = if self.3.load(Ordering::Relaxed) { "sdd" } else { "sda" };
        let _answering = self.2.lock().unwrap();
        let disk = |name: &str, model: &str, volume| Disk {
            name: name.into(), bytes: 2_000_398_934_016, model: model.into(), volume, foreign: false,
        };
        let volume = |index, mode, health, disks: &[&str]| Volume {
            index, mode, health, disks: disks.iter().map(|d| d.to_string()).collect(), failed: vec![], stale: vec![],
        };
        Ok(Inventory {
            disks: vec![disk("sda", "WD <Red>", Some(1)), disk("sdb", "Seagate", Some(2)),
                        disk("sdc", "Empty One", None), disk("sdd", "Empty Two", None),
                        disk("sde", "Dropped Out", None)],
            volumes: vec![Volume { stale: vec!["sde".into()],
                                   ..volume(1, Mode::Raid1, Health::Degraded, &[first]) },
                          volume(2, Mode::Raid0, Health::Incomplete, &["sdb"])],
        })
    }

    fn storage(&self, action: &Action) -> Result<(), String> {
        let _running = self.1.lock().unwrap();
        self.0.lock().unwrap().push(format!("{action:?}"));
        match action {
            Action::Destroy { volume: 2 } => Err("vol2: busy".into()),
            _ => Ok(()),
        }
    }

    fn address(&self) -> Option<String> {
        Some("192.168.1.7".into())
    }

    fn smart(&self, disk: &str) -> String {
        drop(self.2.lock().unwrap());
        self.0.lock().unwrap().push(format!("smart {disk}"));
        let gate = self.6.clone();
        let _answering = (disk == "sda").then(|| gate.lock().unwrap());
        if disk == "sdb" {
            return "smartctl 7.4\n".into();
        }
        SMART.into()
    }

    fn health(&self, disk: &str) -> Smart {
        self.0.lock().unwrap().push(format!("health {disk}"));
        Smart::Failed
    }

    fn usage(&self, _volume: u8) -> Option<(String, String, u8)> {
        Some(("12G".into(), "1.8T".into(), 42))
    }

    fn now(&self) -> String {
        "2026-01-02 03:04".into()
    }

    fn set_time(&self, time: &str) -> Result<(), Msg> {
        self.0.lock().unwrap().push(format!("time {time}"));
        Ok(())
    }

    fn power(&self, reboot: bool) -> Result<(), Msg> {
        self.0.lock().unwrap().push(format!("power reboot={reboot}"));
        Ok(())
    }

    fn install(&self, package: &Path) -> Result<(), Msg> {
        self.0.lock().unwrap().push(format!("install {}", package.file_name().unwrap().to_string_lossy()));
        match self.4.load(Ordering::Relaxed) {
            true => Err(Msg::new("k.update.not_flash", &[])),
            false => Ok(()),
        }
    }

    fn install_failure(&self) -> Option<Msg> {
        self.5.lock().unwrap().take().map(Msg::raw)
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
    /// The file the next request brings.
    upload: Option<PathBuf>,
    /// What Accept-Language says.
    language: &'static str,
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
        Browser { state, calls, root, cookie: None, csrf: String::new(), now: Instant::now(), upload: None, language: "de" }
    }

    fn send(&mut self, method: &str, path: &str, form: Vec<(String, String)>) -> Response {
        let request = Request { method: method.into(), path: path.into(), cookie: self.cookie.clone(),
                                language: Some(self.language.into()), form, upload: self.upload.take() };
        let response = handle_at(&mut self.state, &request, self.now);
        for (name, value) in &response.headers {
            if *name == "Set-Cookie" {
                // A browser keeps one value per name.
                let new = value.split(';').next().unwrap();
                let name = new.split('=').next().unwrap();
                let mut jar: Vec<String> = self.cookie.iter().flat_map(|c| c.split("; "))
                    .filter(|c| c.split('=').next() != Some(name)).map(String::from).collect();
                if !value.contains("Max-Age=0") {
                    jar.push(new.into());
                }
                self.cookie = Some(jar.join("; "));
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
    assert!(html::message(&ts201_web::i18n::Msg::raw("<t>")).contains("&lt;t&gt;"));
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
    browser.post("/users/delete", &[("name", "carl"), ("sure", "yes")]);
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

    browser.post("/shares/delete", &[("name", "music"), ("sure", "yes")]);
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

/// The token of the confirmation page just shown.
fn once(response: &Response) -> String {
    let rest = response.body.split("name=\"once\" value=\"").nth(1).expect("a confirmation page");
    rest.split('"').next().unwrap().to_string()
}

impl Browser {
    fn confirm(&mut self, path: &str, once: &str, word: &str) -> Response {
        self.post(path, &[("once", once), ("confirm", word)])
    }

    fn actions(&self) -> Vec<String> {
        let calls = self.calls.0.lock().unwrap();
        calls.iter().filter(|c| c.contains('{')).cloned().collect()
    }
}

#[test]
fn the_storage_page_shows_disks_and_volumes() {
    let mut browser = Browser::logged_in("storage", "");
    let body = browser.get("/storage").body;
    for part in ["WD &lt;Red&gt;", "Seagate", "eingeschränkt", "unvollständig", "12G von 1.8T",
                 "Fehler gemeldet", "2.0 TB"] {
        assert!(body.contains(part), "{part} in {body}");
    }
    assert!(!body.contains("<Red>"));
    // A degraded mirror takes a new disk, an incomplete volume can only go.
    assert!(body.contains("name=\"volume\" value=\"1\""));
    assert_eq!(body.matches("action=\"/storage/replace\"").count(), 1);
    assert_eq!(body.matches("action=\"/storage/destroy\"").count(), 2);
    // Only free disks are offered.
    assert!(body.contains("disk_sdc") && !body.contains("disk_sda"));
}

#[test]
fn nothing_is_erased_without_the_word() {
    let mut browser = Browser::logged_in("unconfirmed", "");
    let page = browser.post("/storage/create", &[("mode", "raid1"), ("disk_sdc", "on"), ("disk_sdd", "on")]);
    for part in ["LÖSCHEN", "Empty One", "Empty Two", "2.0 TB"] {
        assert!(page.body.contains(part), "{part} in {}", page.body);
    }
    assert!(!page.body.contains("Seagate"));
    let token = once(&page);
    for word in ["", "löschen", "ja"] {
        browser.confirm("/storage/create", &token, word);
    }
    browser.state.wait();
    assert!(browser.actions().is_empty());
}

#[test]
fn a_confirmation_counts_once() {
    let mut browser = Browser::logged_in("once", "");
    let page = browser.post("/storage/create", &[("mode", "raid1"), ("disk_sdc", "on"), ("disk_sdd", "on")]);
    let token = once(&page);
    assert_eq!(location(&browser.confirm("/storage/create", &token, "LÖSCHEN")), (303, "/storage"));
    browser.state.wait();
    assert_eq!(browser.actions(), ["Create { mode: Raid1, disks: [\"sdc\", \"sdd\"] }"]);
    // The shares follow the volumes.
    assert_eq!(browser.applied(), 1);
    assert_eq!(browser.confirm("/storage/create", &token, "LÖSCHEN").status, 409);
    assert_eq!(browser.confirm("/storage/create", "guessed", "LÖSCHEN").status, 409);
    browser.state.wait();
    assert_eq!(browser.actions().len(), 1);
}

#[test]
fn a_failure_is_shown() {
    let mut browser = Browser::logged_in("failure", "");
    let page = browser.post("/storage/destroy", &[("volume", "2")]);
    assert!(page.body.contains("Seagate"), "{}", page.body);
    browser.confirm("/storage/destroy", &once(&page), "LÖSCHEN");
    browser.state.wait();
    let body = browser.get("/storage").body;
    assert!(body.contains("vol2: busy"), "{body}");
}

#[test]
fn a_new_disk_for_a_mirror_is_confirmed_too() {
    let mut browser = Browser::logged_in("replace", "");
    let page = browser.post("/storage/replace", &[("volume", "1"), ("disk", "sdc")]);
    assert!(page.body.contains("Empty One"), "{}", page.body);
    browser.confirm("/storage/replace", &once(&page), "LÖSCHEN");
    browser.state.wait();
    assert_eq!(browser.actions(), ["Replace { volume: 1, disk: \"sdc\" }"]);
}

#[test]
fn only_one_action_runs_at_a_time() {
    let mut browser = Browser::logged_in("busy", "");
    let first = once(&browser.post("/storage/destroy", &[("volume", "1")]));
    let second = once(&browser.post("/storage/destroy", &[("volume", "2")]));
    let gate = browser.calls.1.clone();
    let running = gate.lock().unwrap();
    browser.confirm("/storage/destroy", &first, "LÖSCHEN");
    assert_eq!(browser.confirm("/storage/destroy", &second, "LÖSCHEN").status, 409);
    let body = browser.get("/storage").body;
    assert!(body.contains("läuft"), "{body}");
    assert!(browser.add_user("bert").body.contains("role=\"alert\""));
    drop(running);
    browser.state.wait();
    assert_eq!(browser.actions(), ["Destroy { volume: 1 }"]);
}

#[test]
fn a_wrong_choice_is_refused() {
    let mut browser = Browser::logged_in("choice", "");
    for (path, fields) in [
        ("/storage/create", vec![("mode", "raid5"), ("disk_sdc", "on")]),
        ("/storage/create", vec![("mode", "raid1"), ("disk_sdc", "on")]),
        ("/storage/create", vec![("mode", "single")]),
        ("/storage/replace", vec![("volume", "1"), ("disk", "nonsense")]),
        ("/storage/destroy", vec![("volume", "9")]),
    ] {
        let body = browser.post(path, &fields).body;
        assert!(body.contains("role=\"alert\""), "{path} {fields:?}: {body}");
        assert!(!body.contains("name=\"once\""));
    }
}

const KEY: &str = "ssh-ed25519 AAAAC3Nz me@host";

#[test]
fn ssh_is_switched_and_takes_keys() {
    let mut browser = Browser::logged_in("ssh", PEOPLE);
    let body = browser.get("/system").body;
    assert!(body.contains("name=\"enabled\" checked"), "{body}");
    browser.post("/system/ssh", &[("keys", &format!("{KEY}\r\n\r\nssh-rsa BBBB x\r\n"))]);
    let config = browser.config();
    assert!(!config.ssh.enabled);
    assert_eq!(config.ssh.keys, [KEY, "ssh-rsa BBBB x"]);
    assert!(browser.get("/system").body.contains(KEY));
}

#[test]
fn a_text_that_is_no_key_is_refused() {
    let mut browser = Browser::logged_in("badkey", PEOPLE);
    for keys in ["ssh-dss AAAA", "[user x]", "ssh-ed25519 AAAA\r\nuid = 1"] {
        let body = browser.post("/system/ssh", &[("enabled", "on"), ("keys", keys)]).body;
        assert!(body.contains("role=\"alert\""), "{keys:?}: {body}");
    }
    assert_eq!(browser.file("ts201.conf").as_deref(), Some(PEOPLE));
}

#[test]
fn time_servers_and_clock() {
    let mut browser = Browser::logged_in("time", PEOPLE);
    assert!(browser.get("/system").body.contains("2026-01-02 03:04"));
    browser.post("/system/time", &[("servers", "192.168.1.1  ch.pool.ntp.org")]);
    assert_eq!(browser.config().ntp, ["192.168.1.1", "ch.pool.ntp.org"]);
    let body = browser.post("/system/time", &[("servers", "a;b")]).body;
    assert!(body.contains("role=\"alert\""), "{body}");
    browser.post("/system/clock", &[("time", "2030-05-06 07:08")]);
    assert!(browser.called("time 2030-05-06 07:08"));
    for wrong in ["", "tomorrow", "2030-05-06 07:08; reboot", "-d"] {
        let body = browser.post("/system/clock", &[("time", wrong)]).body;
        assert!(body.contains("role=\"alert\""), "{wrong}: {body}");
    }
    assert_eq!(browser.calls.0.lock().unwrap().iter().filter(|c| c.starts_with("time ")).count(), 1);
}

#[test]
fn restart_and_power_off_ask_first() {
    let mut browser = Browser::logged_in("power", PEOPLE);
    let body = browser.post("/system/power", &[("action", "reboot")]).body;
    assert!(body.contains("name=\"sure\""), "{body}");
    assert!(!browser.called("power reboot=true"));
    browser.post("/system/power", &[("action", "reboot"), ("sure", "yes")]);
    assert!(browser.called("power reboot=true"));
    browser.post("/system/power", &[("action", "poweroff"), ("sure", "yes")]);
    assert!(browser.called("power reboot=false"));
}

#[test]
fn a_new_password_needs_the_old_one_and_ends_other_sessions() {
    let mut browser = Browser::logged_in("newpassword", PEOPLE);
    let first = browser.cookie.clone();
    browser.cookie = None;
    browser.get("/login");
    browser.post("/login", &[("password", "geheim123")]);
    let second = browser.cookie.clone();
    browser.get("/system");

    let fields = |old| [("old", old), ("password", "ganz-neu-1"), ("repeat", "ganz-neu-1")];
    let body = browser.post("/system/password", &fields("falsch-123")).body;
    assert!(body.contains("role=\"alert\""), "{body}");
    browser.now += Duration::from_secs(3);
    browser.post("/system/password", &fields("geheim123"));
    assert!(fs::read_to_string(browser.root.join("config/web/password")).unwrap().contains("of:ganz-neu-1"));
    assert_eq!(browser.get("/").status, 200, "the own session stays");
    assert_ne!(first, second);
    browser.cookie = first;
    assert_eq!(location(&browser.get("/")), (303, "/login"));
}

#[test]
fn a_silent_disk_does_not_stop_the_interface() {
    let mut browser = Browser::logged_in("silent", "");
    browser.state.set_probe_limit(Duration::from_millis(50));
    browser.state.set_silent_after(Duration::ZERO);
    let gate = browser.calls.2.clone();
    let silent = gate.lock().unwrap();
    for _ in 0..2 {
        let body = browser.get("/storage").body;
        assert!(body.contains("antworten nicht"), "{body}");
    }
    assert_eq!(browser.get("/").status, 200);
    let body = browser.post("/storage/destroy", &[("volume", "1")]).body;
    assert!(body.contains("antworten nicht") && !body.contains("name=\"once\""), "{body}");
    drop(silent);
    std::thread::sleep(Duration::from_millis(100));
    browser.state.set_probe_limit(Duration::from_secs(5));
    assert!(browser.get("/storage").body.contains("Seagate"));
}

#[test]
fn network_and_passwords_wait_for_the_disks() {
    let mut browser = Browser::logged_in("waiting", PEOPLE);
    let token = once(&browser.post("/storage/destroy", &[("volume", "1")]));
    let gate = browser.calls.1.clone();
    let running = gate.lock().unwrap();
    browser.confirm("/storage/destroy", &token, "LÖSCHEN");
    let network = browser.post("/network", &[("hostname", "other"), ("mode", "dhcp")]).body;
    assert!(network.contains("laufenden Vorgang"), "{network}");
    let password = browser.post("/users/password",
        &[("name", "anna"), ("password", "geheim-neu"), ("repeat", "geheim-neu")]).body;
    assert!(password.contains("laufenden Vorgang"), "{password}");
    assert_eq!(browser.file("ts201.conf").as_deref(), Some(PEOPLE));
    assert!(!browser.called("password anna geheim-neu"));
    drop(running);
    browser.state.wait();
}

#[test]
fn a_confirmation_ends_with_the_next_action() {
    let mut browser = Browser::logged_in("oldpage", "");
    let old = once(&browser.post("/storage/destroy", &[("volume", "2")]));
    let token = once(&browser.post("/storage/destroy", &[("volume", "1")]));
    browser.confirm("/storage/destroy", &token, "LÖSCHEN");
    browser.state.wait();
    assert_eq!(browser.confirm("/storage/destroy", &old, "LÖSCHEN").status, 409);
    browser.state.wait();
    assert_eq!(browser.actions(), ["Destroy { volume: 1 }"]);
}

#[test]
fn a_confirmation_ends_when_the_disks_changed() {
    let mut browser = Browser::logged_in("moved", "");
    let token = once(&browser.post("/storage/destroy", &[("volume", "1")]));
    browser.calls.3.store(true, Ordering::Relaxed);
    assert_eq!(browser.confirm("/storage/destroy", &token, "LÖSCHEN").status, 409);
    browser.state.wait();
    assert!(browser.actions().is_empty());
}

#[test]
fn every_disk_that_will_be_erased_is_named() {
    let mut browser = Browser::logged_in("stale", "");
    let body = browser.post("/storage/destroy", &[("volume", "1")]).body;
    assert!(body.contains("Dropped Out"), "{body}");
}

#[test]
fn a_password_file_that_cannot_be_read_opens_nothing() {
    let mut browser = Browser::new("unreadable", "");
    fs::create_dir_all(browser.root.join("config/web/password")).unwrap();
    assert_eq!(location(&browser.get("/")), (303, "/login"));
    assert_eq!(browser.get("/setup").status, 403);
}

#[test]
fn every_page_of_a_session_has_the_navigation() {
    let mut browser = Browser::logged_in("nav", "hostname = box\n");
    let body = browser.get("/storage").body;
    for part in ["<a href=\"/storage\" aria-current=\"page\">", "<a href=\"/info\">", "action=\"/logout\"",
                 "<span class=\"device\">box</span>", "action=\"/theme\""] {
        assert!(body.contains(part), "{part} in {body}");
    }
    browser.post("/logout", &[]);
    let body = browser.get("/login").body;
    assert!(body.contains("action=\"/theme\""), "{body}");
    assert!(!body.contains("<nav>") && !body.contains("action=\"/logout\""), "{body}");
}

#[test]
fn the_colour_mode_follows_the_system_until_chosen() {
    let mut browser = Browser::logged_in("theme", "");
    assert!(browser.get("/").body.contains("<html lang=\"de\">"));
    let response = browser.post("/theme", &[("mode", "dark"), ("back", "/storage")]);
    assert_eq!(location(&response), (303, "/storage"));
    assert!(browser.get("/").body.contains("<html lang=\"de\" data-theme=\"dark\">"));
    // The choice does not cost the session.
    assert_eq!(browser.get("/users").status, 200);
    let response = browser.post("/theme", &[("mode", "auto"), ("back", "https://example.org/")]);
    assert_eq!(location(&response), (303, "/"));
    assert!(browser.get("/").body.contains("<html lang=\"de\">"));
}

#[test]
fn the_colour_mode_is_chosen_before_the_login_but_not_without_token() {
    let mut browser = Browser::new("theme-setup", "");
    browser.get("/setup");
    let response = browser.post("/theme", &[("mode", "light"), ("back", "/setup")]);
    assert_eq!(location(&response), (303, "/setup"));
    assert!(browser.get("/setup").body.contains("data-theme=\"light\""));
    browser.csrf = "wrong".into();
    assert_eq!(browser.post("/theme", &[("mode", "dark")]).status, 403);
}

#[test]
fn the_start_page_names_volumes_that_need_attention() {
    let mut browser = Browser::logged_in("warn", "");
    let body = browser.get("/").body;
    assert!(body.contains("role=\"alert\""), "{body}");
    for part in ["vol1 ist eingeschränkt", "vol2 ist unvollständig", "href=\"/storage\""] {
        assert!(body.contains(part), "{part} in {body}");
    }
}

#[test]
fn a_volume_shows_how_full_it_is() {
    let mut browser = Browser::logged_in("meter", "");
    let body = browser.get("/storage").body;
    assert!(body.contains("<meter value=\"42\" min=\"0\" max=\"100\">"), "{body}");
}

#[test]
fn the_info_page_shows_the_image() {
    let mut browser = Browser::logged_in("info", "");
    assert!(browser.get("/info").body.contains("unbekannt"));
    let directory = browser.root.join("usr/share/ts201");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("release"),
              "version\t0.1.0 (abc1234)\nbuilt\t2026-12-30 14:05 UTC\n\
               package\tzz<lib>\t9\npackage\tlinux\t6.18.71\npackage\tlinux-headers\t6.18.71\n\
               package\tinitscripts\t\n").unwrap();
    let body = browser.get("/info").body;
    for part in ["0.1.0 (abc1234)", "2026-12-30 14:05 UTC", "<td>Linux-Kernel</td>", "6.18.71</td>",
                 "zz&lt;lib&gt;", "href=\"https://github.com/mabakach/ts201-firmware\""] {
        assert!(body.contains(part), "{part} in {body}");
    }
    assert!(!body.contains("linux-headers") && !body.contains("initscripts"), "{body}");
    assert!(body.find("Linux-Kernel") < body.find("zz&lt;lib&gt;"));
}

/// A package as the build makes it, where an upload would put it.
fn package(browser: &Browser, version: &str) -> PathBuf {
    let directory = browser.root.join("tmp");
    fs::create_dir_all(&directory).unwrap();
    let part = |name: &str, data: &[u8]| {
        let path = directory.join(name);
        fs::write(&path, data).unwrap();
        path
    };
    let kernel = part("kernel", b"\x27\x05\x19\x56kernel");
    let system = part("system", b"hsqssystem");
    let release = part("release", format!("version\t{version}\nbuilt\t2026-12-31 12:00 UTC\n").as_bytes());
    let output = directory.join("ts201-update.pkg");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../board/ts201/mkupdate.py");
    let done = Command::new("python3").arg(script)
        .args([&kernel, &system, &release, &output]).status().unwrap();
    assert!(done.success());
    output
}

/// Logged in, with a release file and a checked package on the page.
fn updating(name: &str) -> (Browser, PathBuf) {
    let mut browser = Browser::logged_in(name, "hostname = box\n");
    fs::create_dir_all(browser.root.join("usr/share/ts201")).unwrap();
    fs::write(browser.root.join("usr/share/ts201/release"),
              "version\t0.1.0\nbuilt\t2026-01-01 00:00 UTC\n").unwrap();
    let path = package(&browser, "0.2.0 <neu>");
    browser.upload = Some(path.clone());
    browser.get("/system");
    (browser, path)
}

fn check_page(browser: &mut Browser, path: &Path) -> Response {
    browser.upload = Some(path.to_path_buf());
    browser.post("/update", &[])
}

const SHOWN: [(&str, &str); 2] = [("version", "0.2.0 <neu>"), ("built", "2026-12-31 12:00 UTC")];

fn installs(browser: &Browser) -> usize {
    browser.calls.0.lock().unwrap().iter().filter(|c| c.starts_with("install")).count()
}

#[test]
fn system_bietet_update_an() {
    let (mut browser, _) = updating("offer");
    browser.upload = None;
    let body = browser.get("/system").body;
    for part in ["action=\"/update\"", "enctype=\"multipart/form-data\"", "type=\"file\"", "0.1.0"] {
        assert!(body.contains(part), "{part} in {body}");
    }
    // The file comes after the token.
    let form = body.split("action=\"/update\"").nth(1).unwrap();
    assert!(form.find("name=\"csrf\"").unwrap() < form.find("type=\"file\"").unwrap());
}

#[test]
fn gutes_paket_zeigt_versionen() {
    let (mut browser, path) = updating("versions");
    let body = check_page(&mut browser, &path).body;
    for part in ["0.1.0", "2026-01-01 00:00 UTC", "0.2.0 &lt;neu&gt;", "2026-12-31 12:00 UTC",
                 "Nicht ausschalten.", "serielle Kabel", "/update/install", "/update/discard"] {
        assert!(body.contains(part), "{part} in {body}");
    }
    assert!(path.exists());
    assert_eq!(installs(&browser), 0);
}

#[test]
fn schlechtes_paket_meldet_und_wird_geloescht() {
    let (mut browser, path) = updating("bad");
    fs::write(&path, "nichts").unwrap();
    let body = check_page(&mut browser, &path).body;
    assert!(body.contains("kein Update-Paket"), "{body}");
    assert!(!path.exists());
    browser.upload = None;
    assert!(browser.post("/update", &[]).body.contains("Keine Datei"));
}

#[test]
fn installieren_startet_einmal() {
    let (mut browser, path) = updating("once");
    check_page(&mut browser, &path);
    let body = browser.post("/update/install", &SHOWN).body;
    assert!(body.contains("wird aktualisiert"), "{body}");
    let again = browser.post("/update/install", &SHOWN);
    assert_eq!(again.status, 409);
    assert_eq!(installs(&browser), 1);
}

#[test]
fn installiert_nur_was_gezeigt_wurde() {
    let (mut browser, path) = updating("swapped");
    check_page(&mut browser, &path);
    package(&browser, "0.3.0");
    let body = browser.post("/update/install", &SHOWN).body;
    assert!(body.contains("0.3.0"), "{body}");
    assert_eq!(installs(&browser), 0);
}

#[test]
fn installieren_bei_laufender_plattenaktion_abgelehnt() {
    let (mut browser, path) = updating("busy-disks");
    let disks = browser.calls.1.clone();
    let token = once(&browser.post("/storage/destroy", &[("volume", "1")]));
    let running = disks.lock().unwrap();
    browser.confirm("/storage/destroy", &token, "LÖSCHEN");
    let body = browser.post("/update/install", &SHOWN).body;
    assert!(body.contains("auf den Platten"), "{body}");
    assert_eq!(installs(&browser), 0);
    let request = upload_request(&browser);
    assert_eq!(ts201_web::ui::accept_upload(&mut browser.state, &request), Err(409));
    drop(running);
    browser.state.wait();
    assert!(path.exists());
}

fn upload_request(browser: &Browser) -> Request {
    Request {
        method: "POST".into(), path: "/update".into(), cookie: browser.cookie.clone(),
        language: None, form: vec![("csrf".into(), browser.csrf.clone())], upload: None,
    }
}

#[test]
fn installieren_bei_offener_netzaenderung_abgelehnt() {
    let (mut browser, _) = updating("pending");
    fs::write(browser.root.join("config/ts201.conf.previous"), "hostname = box\n").unwrap();
    let body = browser.post("/update/install", &SHOWN).body;
    assert!(body.contains("Netzwerk"), "{body}");
    assert_eq!(installs(&browser), 0);
}

#[test]
fn fehler_beim_start_laesst_alles_bedienbar() {
    let (mut browser, _) = updating("no-start");
    browser.calls.4.store(true, Ordering::Relaxed);
    let body = browser.post("/update/install", &SHOWN).body;
    assert!(body.contains("nicht aus dem Flash"), "{body}");
    assert_eq!(location(&browser.post("/logout", &[])), (303, "/login"));
}

#[test]
fn abgebrochene_installation_wird_gemeldet() {
    let (mut browser, _) = updating("gave-up");
    browser.post("/update/install", &SHOWN);
    browser.state.tick(browser.now);
    assert_eq!(browser.post("/system/power", &[("action", "reboot")]).status, 409);
    *browser.calls.5.lock().unwrap() = Some("Das System ist beschädigt".into());
    browser.state.tick(browser.now);
    let body = browser.get("/system").body;
    assert!(body.contains("Das System ist beschädigt"), "{body}");
    assert_eq!(browser.post("/system/power", &[("action", "reboot")]).status, 200);
}

#[test]
fn waehrend_installation_keine_aenderung() {
    let (mut browser, path) = updating("frozen");
    browser.post("/update/install", &SHOWN);
    for target in ["/system/power", "/storage/create", "/network", "/update", "/update/discard",
                   "/system/password"] {
        let response = browser.post(target, &[("action", "reboot"), ("sure", "yes")]);
        assert_eq!(response.status, 409, "{target}");
    }
    let request = upload_request(&browser);
    assert_eq!(ts201_web::ui::accept_upload(&mut browser.state, &request), Err(409));
    assert!(path.with_file_name("ts201-install.pkg").exists());
    assert!(!browser.calls.0.lock().unwrap().iter().any(|c| c.starts_with("power")));
}

#[test]
fn verwerfen_loescht() {
    let (mut browser, path) = updating("discard");
    check_page(&mut browser, &path);
    assert_eq!(location(&browser.post("/update/discard", &[])), (303, "/system"));
    assert!(!path.exists());
}

#[test]
fn ohne_sitzung_weiterleitung() {
    let (mut browser, path) = updating("anonymous");
    browser.post("/logout", &[]);
    browser.get("/login");
    assert_eq!(location(&check_page(&mut browser, &path)), (303, "/login"));
    assert_eq!(location(&browser.post("/update/install", &SHOWN)), (303, "/login"));
    assert_eq!(installs(&browser), 0);
    let request = upload_request(&browser);
    assert_eq!(ts201_web::ui::accept_upload(&mut browser.state, &request), Err(403));
}

#[test]
fn nach_neustart_keine_installation() {
    let (mut browser, _) = updating("reboot-pending");
    browser.post("/system/power", &[("action", "reboot"), ("sure", "yes")]);
    let body = browser.post("/update/install", &SHOWN).body;
    assert!(body.contains("startet neu"), "{body}");
    assert_eq!(installs(&browser), 0);
    let request = upload_request(&browser);
    assert_eq!(ts201_web::ui::accept_upload(&mut browser.state, &request), Err(409));
}

#[test]
fn installiert_wird_eine_eigene_kopie() {
    let (mut browser, path) = updating("private");
    check_page(&mut browser, &path);
    browser.post("/update/install", &SHOWN);
    // An upload that was still under way cannot replace what gets written.
    assert!(browser.calls.0.lock().unwrap().contains(&"install ts201-install.pkg".to_string()));
    assert!(!path.exists());
}

#[test]
fn unbestaetigtes_paket_wird_geloescht() {
    let (mut browser, path) = updating("expired");
    check_page(&mut browser, &path);
    browser.state.tick(browser.now + Duration::from_secs(9 * 60));
    assert!(path.exists());
    browser.state.tick(browser.now + Duration::from_secs(11 * 60));
    assert!(!path.exists());
}

#[test]
fn gescheiterte_installation_gibt_den_speicher_frei() {
    let (mut browser, path) = updating("free");
    browser.post("/update/install", &SHOWN);
    *browser.calls.5.lock().unwrap() = Some("kaputt".into());
    browser.state.tick(browser.now);
    assert!(!path.exists() && !path.with_file_name("ts201-install.pkg").exists());
}

#[test]
fn the_language_follows_the_browser_until_chosen() {
    let mut browser = Browser::new("language", "");
    browser.language = "fr";
    let body = browser.get("/setup").body;
    assert!(body.contains("<html lang=\"en\">") && body.contains("Setup"), "{body}");
    assert!(body.contains("action=\"/language\""), "{body}");
    assert_eq!(location(&browser.post("/language", &[("language", "de"), ("back", "/setup")])), (303, "/setup"));
    let body = browser.get("/setup").body;
    assert!(body.contains("<html lang=\"de\">") && body.contains("Einrichtung"), "{body}");
    // Only a language there is goes into the cookie.
    let response = browser.post("/language", &[("language", "x\r\nSet-Cookie: a=b"), ("back", "/setup")]);
    assert!(response.headers.iter().all(|h| h.0 != "Set-Cookie"));
}

/// No placeholder and no key is left on any page, in any language.
#[test]
fn every_page_is_translated() {
    for language in ["de", "en"] {
        let mut browser = Browser::new(&format!("all-{language}"), PEOPLE);
        browser.language = language;
        let mut bodies = vec![browser.get("/setup").body];
        browser.set_up();
        for path in ["/", "/network", "/users", "/shares", "/storage", "/system", "/info", "/nichts"] {
            bodies.push(browser.get(path).body);
        }
        bodies.push(browser.post("/storage/destroy", &[("volume", "1")]).body);
        bodies.push(browser.post("/system/power", &[("action", "reboot")]).body);
        bodies.push(browser.post("/system/clock", &[("time", "x")]).body);
        bodies.push(browser.post("/network", &[("hostname", "a b"), ("mode", "dhcp")]).body);
        for body in bodies {
            assert!(!body.contains("<!--") && !body.contains(">k."), "{language}: {body}");
        }
    }
}

#[test]
fn the_word_of_the_language_the_page_was_in_confirms() {
    let mut browser = Browser::logged_in("word", "");
    browser.language = "en";
    let page = browser.post("/storage/destroy", &[("volume", "1")]);
    assert!(page.body.contains("DELETE"), "{}", page.body);
    let token = once(&page);
    browser.confirm("/storage/destroy", &token, "delete");
    browser.state.wait();
    assert!(browser.actions().is_empty());
    browser.confirm("/storage/destroy", &token, "LÖSCHEN");
    browser.state.wait();
    assert_eq!(browser.actions().len(), 1);
}

#[test]
fn every_page_after_the_login_names_the_version() {
    let mut browser = Browser::new("footer", "");
    fs::create_dir_all(browser.root.join("usr/share/ts201")).unwrap();
    fs::write(browser.root.join("usr/share/ts201/release"),
              "version\t9.8.7 (abc<1>)\nbuilt\t2027-01-01 10:00 UTC\n").unwrap();
    let anonymous = browser.get("/setup").body;
    assert!(!anonymous.contains("9.8.7") && !anonymous.contains("<footer>"), "{anonymous}");
    browser.set_up();
    for path in ["/", "/network", "/users", "/storage", "/system", "/info", "/nichts"] {
        let body = browser.get(path).body;
        let footer = body.split("<footer>").nth(1).unwrap_or_else(|| panic!("{path}: {body}"));
        assert!(footer.contains("Version 9.8.7 (abc&lt;1&gt;)"), "{footer}");
        assert!(footer.contains("gebaut am 2027-01-01 10:00 UTC"), "{footer}");
    }
}

#[test]
fn users_and_shares_are_tables_with_a_page_per_action() {
    let mut browser = Browser::logged_in("tables", PEOPLE);
    let users = browser.get("/users").body;
    for part in ["<table", "href=\"/users/new\"", "href=\"/users/edit/anna\"", "action=\"/users/delete\""] {
        assert!(users.contains(part), "{part} in {users}");
    }
    assert!(!users.contains("type=\"password\""), "{users}");
    let shares = browser.get("/shares").body;
    for part in ["<table", "href=\"/shares/new\"", "href=\"/shares/edit/photos\"", "vol2", "carl"] {
        assert!(shares.contains(part), "{part} in {shares}");
    }
    assert!(!shares.contains("<select"), "{shares}");
    assert!(browser.get("/users/new").body.contains("action=\"/users/add\""));
    assert!(browser.get("/users/edit/anna").body.contains("action=\"/users/password\""));
    let form = browser.get("/shares/edit/photos").body;
    assert!(form.contains("value=\"rw\" selected") && form.contains("value=\"photos\""), "{form}");
    assert!(browser.get("/shares/new").body.contains("action=\"/shares/save\""));
    for path in ["/users/edit/nobody", "/shares/edit/none", "/users/edit/"] {
        assert_eq!(browser.get(path).status, 404, "{path}");
    }
    assert!(browser.get("/shares/new").body.contains("<a href=\"/shares\" aria-current=\"page\">"));
}

#[test]
fn a_row_is_not_deleted_by_one_click() {
    let mut browser = Browser::logged_in("ask", PEOPLE);
    browser.get("/users");
    for (path, name) in [("/users/delete", "carl"), ("/shares/delete", "docs")] {
        let body = browser.post(path, &[("name", name)]).body;
        assert!(body.contains("name=\"sure\""), "{body}");
    }
    assert_eq!(browser.file("ts201.conf").as_deref(), Some(PEOPLE));
    browser.post("/shares/delete", &[("name", "docs"), ("sure", "yes")]);
    assert_eq!(browser.config().shares.len(), 1);
}

#[test]
fn groups_are_made_given_rights_and_removed() {
    let mut browser = Browser::logged_in("groups", PEOPLE);
    assert!(browser.get("/users").body.contains("href=\"/groups/new\""));
    let form = browser.get("/groups/new").body;
    assert!(form.contains("name=\"member_anna\"") && form.contains("action=\"/groups/save\""), "{form}");
    assert!(form.contains("<a href=\"/users\" aria-current=\"page\">"), "{form}");
    browser.post("/groups/save", &[("name", "family"), ("new", "yes"), ("member_anna", "on"), ("member_carl", "on")]);
    assert_eq!(browser.config().groups[0].members, ["carl", "anna"]);
    let users = browser.get("/users").body;
    assert!(users.contains("href=\"/groups/edit/family\"") && users.contains("carl, anna"), "{users}");

    assert!(browser.get("/shares/edit/docs").body.contains("name=\"group_family\""));
    browser.post("/shares/save", &[("name", "docs"), ("volume", "2"), ("group_family", "rw")]);
    assert_eq!(browser.config().shares[1].rw, ["@family"]);
    assert!(browser.get("/shares").body.contains("@family"));

    // A second "new" of the same name must not replace the members.
    let body = browser.post("/groups/save", &[("name", "family"), ("new", "yes")]).body;
    assert!(body.contains("role=\"alert\""), "{body}");
    assert_eq!(browser.config().groups[0].members.len(), 2);
    let body = browser.post("/groups/save", &[("name", "anna"), ("new", "yes")]).body;
    assert!(body.contains("role=\"alert\""), "{body}");

    browser.post("/users/delete", &[("name", "carl"), ("sure", "yes")]);
    assert_eq!(browser.config().groups[0].members, ["anna"]);
    assert!(browser.post("/groups/delete", &[("name", "family")]).body.contains("name=\"sure\""));
    browser.post("/groups/delete", &[("name", "family"), ("sure", "yes")]);
    let config = browser.config();
    assert!(config.groups.is_empty() && config.shares[1].rw.is_empty());
    assert_eq!(browser.get("/groups/edit/family").status, 404);
}

const SMART: &str = "smartctl 7.4 2023-08-01 r5530\n\
=== START OF INFORMATION SECTION ===\n\
Device Model:     WDC <Red> 2TB\n\
Serial Number:    WD-123456\n\
Firmware Version: 82.00A82\n\
User Capacity:    2,000,398,934,016 bytes [2.00 TB]\n\
\n\
=== START OF READ SMART DATA SECTION ===\n\
SMART overall-health self-assessment test result: PASSED\n\
\n\
SMART Attributes Data Structure revision number: 16\n\
Vendor Specific SMART Attributes with Thresholds:\n\
ID# ATTRIBUTE_NAME          FLAG     VALUE WORST THRESH TYPE      UPDATED  WHEN_FAILED RAW_VALUE\n\
  5 Reallocated_Sector_Ct   0x0033   200   200   140    Pre-fail  Always       -       8\n\
  9 Power_On_Hours          0x0032   071   071   000    Old_age   Always       -       21345\n\
 12 Power_Cycle_Count       0x0032   100   100   000    Old_age   Always       -       77\n\
194 Temperature_Celsius     0x0022   117   105   000    Old_age   Always       -       33 (Min/Max 20/45)\n\
197 Current_Pending_Sector  0x0032   200   200   000    Old_age   Always       -       0\n\
\n\
SMART Self-test log structure revision number 1\n\
Num  Test_Description    Status                  Remaining  LifeTime(hours)  LBA_of_first_error\n\
# 1  Short offline       Completed without error       00%     21000         -\n";

#[test]
fn a_disk_has_a_page_with_its_smart_values() {
    let mut browser = Browser::logged_in("smart", "");
    assert!(browser.get("/storage").body.contains("href=\"/storage/disk/sda\""));
    let body = browser.get("/storage/disk/sda").body;
    for part in ["WDC &lt;Red&gt; 2TB", "WD-123456", "82.00A82", "2.00 TB", "SMART in Ordnung", "33 °C",
                 "21345", "77", "Reallocated_Sector_Ct", "33 (Min/Max 20/45)", "Short offline",
                 "Completed without error", "21000"] {
        assert!(body.contains(part), "{part} in {body}");
    }
    // 8 sectors moved is a warning, none waiting is fine, none uncorrectable known.
    let verdict = |name: &str| body.split(name).nth(1).unwrap().split("</dd>").next().unwrap().to_string();
    assert!(verdict("Umgelagerte Sektoren</dt>").contains("bedenklich"), "{body}");
    assert!(verdict("Ausstehende Sektoren</dt>").contains("unauffällig"), "{body}");
    assert!(verdict("Nicht korrigierbare Sektoren</dt>").contains("unbekannt"), "{body}");
    assert!(body.contains("<a href=\"/storage\" aria-current=\"page\">"), "{body}");
}

#[test]
fn a_disk_without_values_or_answer_does_no_harm() {
    let mut browser = Browser::logged_in("nosmart", "");
    assert!(browser.get("/storage/disk/sdb").body.contains("keine SMART-Werte"));
    for path in ["/storage/disk/sdz", "/storage/disk/..", "/storage/disk/"] {
        assert_eq!(browser.get(path).status, 404, "{path}");
    }
    assert!(!browser.called("smart sdz"));
    browser.state.set_probe_limit(Duration::from_millis(50));
    browser.state.set_silent_after(Duration::ZERO);
    let gate = browser.calls.2.clone();
    let silent = gate.lock().unwrap();
    assert!(browser.get("/storage/disk/sda").body.contains("antworten nicht"));
    drop(silent);
}

#[test]
fn the_time_zone_is_chosen_on_the_system_page() {
    let mut browser = Browser::logged_in("zone", PEOPLE);
    assert!(browser.get("/system").body.contains("<option selected>UTC</option>"));
    browser.post("/system/time", &[("zone", "Europe/Zurich"), ("servers", "pool.ntp.org")]);
    assert_eq!(browser.config().zone, "Europe/Zurich");
    assert!(browser.get("/system").body.contains("<option selected>Europe/Zurich</option>"));
    let body = browser.post("/system/time", &[("zone", "Mars/Base"), ("servers", "pool.ntp.org")]).body;
    assert!(body.contains("role=\"alert\""), "{body}");
    assert_eq!(browser.config().zone, "Europe/Zurich");
}

#[test]
fn the_overview_draws_every_section_with_its_values() {
    let mut browser = Browser::logged_in("overview", PEOPLE);
    let put = |path: &str, text: &str| {
        let file = browser.root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    };
    put("sys/class/net/eth0/operstate", "up\n");
    put("sys/class/net/eth0/speed", "1000\n");
    put("proc/meminfo", "MemTotal:  100000 kB\nMemFree: 1000 kB\nMemAvailable:  25000 kB\n");
    put("proc/uptime", "93784.12 100.00\n");
    put("usr/share/ts201/release", "version\t9.8.7\nbuilt\t2027-01-01 10:00 UTC\n");
    let body = browser.get("/").body;
    let card = |path: &str| {
        let rest = body.split(&format!("<a class=\"card\" href=\"{path}\">")).nth(1)
            .unwrap_or_else(|| panic!("{path}: {body}"));
        let card = rest.split("</a>").next().unwrap().to_string();
        assert!(card.contains("<svg"), "{path}: {card}");
        card
    };
    for (path, parts) in [
        ("/network", &["192.168.1.7", "1000 Mbit/s"][..]),
        ("/users", &["Benutzer: 2", "Gruppen: 0"]),
        ("/shares", &["Freigaben: 2", "photos", "docs"]),
        ("/storage", &["vol1", "42 %", "vol2", "sda"]),
        ("/system", &["75 %", "1 d 2 h", "SSH an"]),
        ("/info", &["9.8.7"]),
    ] {
        let card = card(path);
        for part in parts {
            assert!(card.contains(part), "{part} in {card}");
        }
    }
}

#[test]
fn the_overview_stands_without_any_value() {
    let mut browser = Browser::logged_in("bare", "");
    browser.state.set_probe_limit(Duration::from_millis(50));
    browser.state.set_silent_after(Duration::ZERO);
    let gate = browser.calls.2.clone();
    let silent = gate.lock().unwrap();
    let page = browser.get("/");
    assert_eq!(page.status, 200);
    assert_eq!(page.body.matches("<a class=\"card\"").count(), 6, "{}", page.body);
    assert!(page.body.contains("antworten nicht"), "{}", page.body);
    drop(silent);
}

/// Not a test: writes the pages to a directory, to look at them in a browser.
/// TS201_PAGES=<dir> cargo test --test ui -- --ignored pages_for_a_look
#[test]
#[ignore]
fn pages_for_a_look() {
    let Ok(directory) = std::env::var("TS201_PAGES") else { return };
    let directory = PathBuf::from(directory);
    fs::create_dir_all(&directory).unwrap();
    let key = format!("key = ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI{} someone@a-rather-long-host-name\n", "x".repeat(40));
    let config = format!("hostname = ts201-in-the-basement\n[ssh]\n{key}[user anna]\nuid = 1000\n\
        [user bartholomew-the-second]\nuid = 1001\n[group family]\nmembers = anna bartholomew-the-second\n\
        [share photos]\nrw = @family\nro = anna\n[share documents-and-letters]\nvolume = 2\nro = anna\n");
    for language in ["de", "en"] {
        let mut browser = Browser::new(&format!("look-{language}"), &config);
        browser.language = language;
        let put = |path: &str, text: &str| {
            let file = browser.root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        };
        put("sys/class/net/eth0/operstate", "up\n");
        put("sys/class/net/eth0/speed", "1000\n");
        put("proc/meminfo", "MemTotal: 125000 kB\nMemAvailable: 80000 kB\n");
        put("proc/uptime", "93784.12 100.00\n");
        put("usr/share/ts201/release",
            "version\t0.3.0 (abcdef1-geändert)\nbuilt\t2027-01-01 10:00 UTC\npackage\tlinux\t6.18.71\n\
             package\tsmartmontools\t7.5\npackage\tlibcap-with-a-long-name\t2.76-rc1+git20260101\n");
        let mut pages = vec![("setup", browser.get("/setup").body)];
        browser.set_up();
        for (name, path) in [("overview", "/"), ("network", "/network"), ("users", "/users"),
                             ("user-new", "/users/new"), ("group", "/groups/edit/family"),
                             ("shares", "/shares"), ("share", "/shares/edit/photos"), ("storage", "/storage"),
                             ("disk", "/storage/disk/sda"), ("system", "/system"), ("info", "/info")] {
            pages.push((name, browser.get(path).body));
        }
        pages.push(("erase", browser.post("/storage/destroy", &[("volume", "1")]).body));
        pages.push(("delete", browser.post("/users/delete", &[("name", "anna")]).body));
        browser.post("/logout", &[]);
        pages.push(("login", browser.get("/login").body));
        for (name, body) in pages {
            fs::write(directory.join(format!("{language}-{name}.html")), body).unwrap();
        }
    }
}

#[test]
fn rights_from_a_group_are_shown_where_rights_are_chosen() {
    let config = "[user anna]\nuid = 1000\n[user bert]\nuid = 1001\n\
                  [group family]\nmembers = anna\n[share photos]\nrw = @family\nro = anna\n";
    let mut browser = Browser::logged_in("via", config);
    let form = browser.get("/shares/edit/photos").body;
    let label = |field: &str| {
        let before = form.split(&format!("<select name=\"{field}\">")).next().unwrap();
        before.rsplit("<label>").next().unwrap().to_string()
    };
    assert!(label("user_anna").contains("über @family: lesen und schreiben"), "{form}");
    assert!(!label("user_bert").contains("über"), "{form}");
    let table = browser.get("/shares").body;
    assert!(table.contains("@family (anna)"), "{table}");
}

#[test]
fn a_silent_disk_does_not_hide_the_others() {
    let mut browser = Browser::logged_in("one-silent", "");
    browser.state.set_probe_limit(Duration::from_millis(50));
    browser.state.set_silent_after(Duration::ZERO);
    let gate = browser.calls.6.clone();
    let silent = gate.lock().unwrap();
    assert!(browser.get("/storage/disk/sda").body.contains("antworten nicht"));
    assert!(browser.get("/storage/disk/sdc").body.contains("Reallocated_Sector_Ct"));
    drop(silent);
}

/// A look at the start page must not wake sleeping disks again and again.
#[test]
fn the_start_page_asks_the_disks_for_their_health_only_now_and_then() {
    let mut browser = Browser::logged_in("health", "");
    let asked = |b: &Browser| b.calls.0.lock().unwrap().iter().filter(|c| *c == "health sda").count();
    browser.now += Duration::from_secs(20 * 60);
    browser.calls.0.lock().unwrap().clear();
    browser.get("/");
    browser.now += Duration::from_secs(60);
    browser.get("/");
    assert_eq!(asked(&browser), 1);
    browser.now += Duration::from_secs(20 * 60);
    browser.get("/");
    assert_eq!(asked(&browser), 2);
}

fn refresh(response: &Response) -> bool {
    response.headers.iter().any(|(name, _)| *name == "Refresh")
}

#[test]
fn a_slow_answer_is_shown_when_the_page_loads_again() {
    let mut browser = Browser::logged_in("slow", "");
    browser.state.set_probe_limit(Duration::from_millis(20));
    let gate = browser.calls.2.clone();
    let slow = gate.lock().unwrap();
    for path in ["/storage", "/"] {
        let page = browser.get(path);
        assert!(page.body.contains("werden abgefragt") && refresh(&page), "{path}: {}", page.body);
    }
    drop(slow);
    std::thread::sleep(Duration::from_millis(200));
    // Without waiting at all: the answer to the question asked before is used.
    browser.state.set_probe_limit(Duration::ZERO);
    let page = browser.get("/storage");
    assert!(page.body.contains("Seagate") && !refresh(&page), "{}", page.body);
}

#[test]
fn a_slow_disk_page_gets_there_by_loading_again() {
    let mut browser = Browser::logged_in("slow-disk", "");
    browser.state.set_probe_limit(Duration::from_millis(20));
    let gate = browser.calls.6.clone();
    let slow = gate.lock().unwrap();
    let page = browser.get("/storage/disk/sda");
    assert!(page.body.contains("werden abgefragt") && refresh(&page), "{}", page.body);
    drop(slow);
    std::thread::sleep(Duration::from_millis(200));
    browser.state.set_probe_limit(Duration::ZERO);
    assert!(browser.get("/storage/disk/sda").body.contains("Reallocated_Sector_Ct"));
}

#[test]
fn a_silent_disk_is_not_asked_for_by_reloading_for_ever() {
    let mut browser = Browser::logged_in("silent-reload", "");
    browser.state.set_probe_limit(Duration::from_millis(20));
    browser.state.set_silent_after(Duration::ZERO);
    let gate = browser.calls.2.clone();
    let silent = gate.lock().unwrap();
    assert!(!refresh(&browser.get("/storage")));
    drop(silent);
}

#[test]
fn a_change_that_takes_long_goes_on_in_the_background() {
    let mut browser = Browser::logged_in("applying", "");
    browser.state.set_probe_limit(Duration::from_millis(20));
    let gate = browser.calls.7.clone();
    let slow = gate.lock().unwrap();
    let page = browser.post("/users/add", &[("name", "anna"), ("password", "geheim123"), ("repeat", "geheim123")]);
    assert!(page.body.contains("werden übernommen"), "{}", page.body);
    assert_eq!(page.headers.iter().find(|h| h.0 == "Refresh").map(|h| h.1.as_str()), Some("2; url=/applying"));
    assert!(refresh(&browser.get("/applying")));
    // Everything can be read, nothing else changed or switched off.
    assert!(browser.get("/users").body.contains("anna"));
    let refused = browser.post("/shares/save", &[("name", "photos"), ("volume", "1")]);
    assert!(refused.body.contains("noch übernommen") && !refresh(&refused), "{}", refused.body);
    let refused = browser.post("/system/power", &[("action", "reboot"), ("sure", "yes")]);
    assert!(refused.body.contains("noch übernommen"), "{}", refused.body);
    let password = |b: &Browser| b.calls.0.lock().unwrap().iter().any(|c| c.contains("anna"));
    assert!(!password(&browser));
    drop(slow);
    std::thread::sleep(Duration::from_millis(200));
    let page = browser.get("/applying");
    assert!(page.body.contains("Gespeichert") && !refresh(&page), "{}", page.body);
    assert!(page.body.contains("href=\"/users\""), "{}", page.body);
    assert!(password(&browser));
}

/// The count for taking the change back starts when the network was switched,
/// which apply does last.
#[test]
fn a_slow_apply_does_not_eat_the_time_to_confirm_the_network() {
    let mut browser = Browser::logged_in("late-switch", "");
    browser.state.set_probe_limit(Duration::from_millis(20));
    let gate = browser.calls.7.clone();
    let slow = gate.lock().unwrap();
    assert_eq!(browser.network("static", "10.0.0.2/8", "box").status, 200);
    browser.state.tick(browser.now + Duration::from_secs(200));
    drop(slow);
    std::thread::sleep(Duration::from_millis(200));
    let done = browser.now + Duration::from_secs(200);
    browser.state.tick(done);
    browser.state.tick(done + Duration::from_secs(80));
    assert_eq!(browser.applied(), 1);
    browser.state.tick(done + Duration::from_secs(120));
    assert_eq!(browser.applied(), 2);
}

#[test]
fn a_hung_apply_does_not_lock_the_interface_for_ever() {
    let mut browser = Browser::logged_in("hung", "");
    browser.state.set_probe_limit(Duration::from_millis(20));
    let gate = browser.calls.7.clone();
    let hung = gate.lock().unwrap();
    browser.post("/system/ssh", &[("keys", "")]);
    browser.state.set_apply_limit(Duration::ZERO);
    let page = browser.get("/applying");
    assert!(page.body.contains("nicht abgeschlossen") && !refresh(&page), "{}", page.body);
    assert!(browser.get("/").body.contains("nicht abgeschlossen"));
    browser.post("/system/power", &[("action", "reboot"), ("sure", "yes")]);
    assert!(browser.called("power reboot=true"));
    drop(hung);
}

#[test]
fn an_answer_asked_before_does_not_decide_what_is_erased() {
    let mut browser = Browser::logged_in("late-answer", "");
    let token = once(&browser.post("/storage/destroy", &[("volume", "1")]));
    browser.state.set_probe_limit(Duration::from_millis(20));
    let gate = browser.calls.2.clone();
    let silent = gate.lock().unwrap();
    browser.get("/storage/disk/sda");
    // The disks change while that question waits for its answer.
    browser.calls.3.store(true, Ordering::Relaxed);
    drop(silent);
    std::thread::sleep(Duration::from_millis(100));
    browser.state.set_probe_limit(Duration::from_secs(1));
    assert_eq!(browser.confirm("/storage/destroy", &token, "LÖSCHEN").status, 409);
    browser.state.wait();
    assert!(browser.actions().is_empty(), "{:?}", browser.actions());
}
