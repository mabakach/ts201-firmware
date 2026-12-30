//! The pages of the web interface.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::apply;
use crate::config;
use crate::storage::{Inventory, Smart};
use crate::http::{Request, Response};

mod auth;
pub mod html;
mod network;
mod shares;
mod storage;
mod system;

pub use storage::Action;

const PROBE_LIMIT: Duration = Duration::from_secs(20);

/// Everything the pages do to the device; tests use a fake.
pub trait System: Send + Sync {
    /// The SHA-512 crypt of the password with this salt.
    fn hash(&self, password: &str, salt: &str) -> Result<String, String>;
    /// Make the running system follow the configuration file.
    fn apply(&self) -> Result<Vec<String>, Vec<String>>;
    /// The password of a user of the file shares.
    fn set_password(&self, user: &str, password: &str) -> Result<(), String>;
    fn inventory(&self) -> Result<Inventory, String>;
    /// Run an action on the disks; takes its time.
    fn storage(&self, action: &Action) -> Result<(), String>;
    fn health(&self, disk: &str) -> Smart;
    /// Used and total space of a mounted volume, as text.
    fn usage(&self, volume: u8) -> Option<String>;
    /// The time in UTC, as "2026-01-02 03:04".
    fn now(&self) -> String;
    /// Set the clock; the time has the form of now().
    fn set_time(&self, time: &str) -> Result<(), String>;
    /// Restart or power off, a moment after the answer has left.
    fn power(&self, reboot: bool) -> Result<(), String>;
}

pub struct State {
    config: PathBuf,
    root: PathBuf,
    system: Arc<dyn System>,
    jobs: storage::Jobs,
    sessions: auth::Sessions,
    probe_limit: Duration,
    /// When an unconfirmed network change is taken back.
    revert_at: Option<Instant>,
}

impl State {
    pub fn new(config: PathBuf, root: PathBuf, system: Box<dyn System>) -> State {
        let mut state =
            State { config, root, system: system.into(), jobs: Default::default(),
                    sessions: auth::Sessions::new(), probe_limit: PROBE_LIMIT,
                    revert_at: None };
        if network::pending(&state) {
            state.revert_at = Some(Instant::now() + network::CONFIRM);
        }
        state
    }

    /// How long a page waits for the disks to answer.
    pub fn set_probe_limit(&mut self, limit: Duration) {
        self.probe_limit = limit;
    }

    /// Wait for the running action on the disks, if any.
    pub fn wait(&mut self) {
        self.jobs.wait();
    }

    /// What has to happen when its time comes; called every second.
    pub fn tick(&mut self, now: Instant) {
        network::tick(self, now);
    }

    /// A volume may be coming or going; its end applies the configuration.
    fn idle(&mut self) -> Result<(), String> {
        if self.jobs.busy() {
            return Err("Zuerst den laufenden Vorgang auf den Platten abwarten.".into());
        }
        Ok(())
    }

    /// Write a configuration that passes the checks of the file.
    fn save(&self, config: &config::Config) -> Result<(), String> {
        let text = config::serialize(config);
        config::parse(&text).map_err(|errors| {
            errors.iter().map(|e| e.message.clone()).collect::<Vec<_>>().join("; ")
        })?;
        self.write(&text)
    }

    fn write(&self, text: &str) -> Result<(), String> {
        apply::replace_file(&self.config, 0o644, text)
    }

    /// Keep the file as the one to boot with if a later one is faulty.
    fn remember(&self) -> Result<(), String> {
        let text = std::fs::read_to_string(&self.config).map_err(|e| e.to_string())?;
        let mut name = self.config.clone().into_os_string();
        name.push(".good");
        apply::replace_file(std::path::Path::new(&name), 0o644, &text)
    }
}

fn page(status: u16, title: &str, body: &str) -> Response {
    Response { status, headers: Vec::new(), body: html::page(title, body) }
}

fn redirect(target: &str) -> Response {
    Response { status: 303, headers: vec![("Location", target.into())], body: String::new() }
}

fn start(state: &State, csrf: &str) -> Response {
    let logout = format!(
        "{}<ul><li><a href=\"/network\">Netzwerk</a></li><li><a href=\"/users\">Benutzer</a></li>\
         <li><a href=\"/shares\">Freigaben</a></li>\
         <li><a href=\"/storage\">Platten</a></li>\
         <li><a href=\"/system\">System</a></li></ul>\n{}",
        network::notice(state, csrf),
        html::form("/logout", csrf, "<p><button>Abmelden</button></p>")
    );
    match apply::load(&state.config) {
        Ok(config) => page(200, &config.hostname, &format!("<p>QNAP TS-201</p>\n{logout}")),
        Err(errors) => {
            let list: String = errors.iter().map(|e| format!("<li>{}</li>", html::escape(e))).collect();
            page(200, "Konfiguration fehlerhaft", &format!("<ul>{list}</ul>\n{logout}"))
        }
    }
}

pub fn handle(state: &mut State, request: &Request) -> Response {
    handle_at(state, request, Instant::now())
}

/// handle with the time as an argument, for the tests.
pub fn handle_at(state: &mut State, request: &Request, now: Instant) -> Response {
    let session = state.sessions.find(request, now);
    // Before anything else: no form is obeyed without its token.
    if request.method == "POST" {
        let expected = session.as_deref().unwrap_or(&state.sessions.anonymous);
        if request.field("csrf") != expected {
            return page(403, "Verboten", "<p>Das Formular ist abgelaufen. <a href=\"/\">Neu laden</a></p>");
        }
    }
    let get_or_post = matches!(request.method.as_str(), "GET" | "POST");
    if request.path == "/setup" && get_or_post {
        return auth::setup(state, request, now);
    }
    if auth::unset(state) {
        return redirect("/setup");
    }
    if request.path == "/login" && get_or_post {
        return auth::login(state, request, now);
    }
    let Some(csrf) = session else {
        return redirect("/login");
    };
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => start(state, &csrf),
        ("POST", "/logout") => auth::logout(state, request),
        ("GET", "/network") => network::show(state, &csrf),
        ("POST", "/network") => network::submit(state, request, &csrf, now),
        ("POST", "/network/confirm") => network::confirm(state),
        ("GET", "/users") => shares::users(state, &csrf, ""),
        ("POST", "/users/add" | "/users/password" | "/users/delete") => {
            shares::submit_user(state, request, &csrf)
        }
        ("GET", "/system") => system::show(state, &csrf, ""),
        ("POST", "/system/ssh" | "/system/time" | "/system/clock" | "/system/password" | "/system/power") => {
            system::submit(state, request, &csrf, now)
        }
        ("GET", "/storage") => storage::show(state, &csrf),
        ("POST", "/storage/create" | "/storage/replace" | "/storage/destroy") => {
            storage::submit(state, request, &csrf)
        }
        ("GET", "/shares") => shares::shares(state, &csrf, ""),
        ("POST", "/shares/save" | "/shares/delete") => shares::submit_share(state, request, &csrf),
        _ => page(404, "Nicht gefunden", "<p><a href=\"/\">Zur Startseite</a></p>"),
    }
}
