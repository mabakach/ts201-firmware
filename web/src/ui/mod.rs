//! The pages of the web interface.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::apply;
use crate::config;
use crate::storage::{Inventory, Smart};
use crate::http::{Request, Response};

mod auth;
mod info;
pub mod html;
mod network;
mod shares;
mod storage;
mod system;
mod update;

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
    /// Used and total space of a mounted volume, as text and in percent.
    fn usage(&self, volume: u8) -> Option<(String, u8)>;
    /// The time in UTC, as "2026-01-02 03:04".
    fn now(&self) -> String;
    /// Set the clock; the time has the form of now().
    fn set_time(&self, time: &str) -> Result<(), String>;
    /// Restart or power off, a moment after the answer has left.
    fn power(&self, reboot: bool) -> Result<(), String>;
    /// Start writing the package into the flash; the device restarts when it
    /// is done.
    fn install(&self, package: &std::path::Path) -> Result<(), String>;
    /// Why the started update gave up, once; None while it runs.
    fn install_failure(&self) -> Option<String>;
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
    /// The flash is being written; nothing may change any more.
    installing: bool,
    update_error: Option<String>,
    /// The device was told to restart or power off.
    stopping: bool,
    /// When an uploaded package that nobody installs is deleted.
    discard_at: Option<Instant>,
}

impl State {
    pub fn new(config: PathBuf, root: PathBuf, system: Box<dyn System>) -> State {
        let mut state =
            State { config, root, system: system.into(), jobs: Default::default(),
                    sessions: auth::Sessions::new(), probe_limit: PROBE_LIMIT,
                    revert_at: None, installing: false, update_error: None,
                    stopping: false, discard_at: None };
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
        if self.installing {
            if let Some(error) = self.system.install_failure() {
                self.installing = false;
                self.update_error = Some(error);
                update::remove_packages(self);
            }
            return;
        }
        if self.discard_at.is_some_and(|at| now >= at) {
            update::remove_packages(self);
            self.discard_at = None;
        }
        network::tick(self, now);
    }

    /// A volume may be coming or going; its end applies the configuration.
    fn idle(&mut self) -> Result<(), String> {
        // An update begun now could be killed half way by the restart.
        if self.stopping {
            return Err("Das Gerät startet neu oder fährt herunter.".into());
        }
        if self.installing {
            return Err("Das Gerät wird gerade aktualisiert.".into());
        }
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

/// Where an uploaded package is written, or why it is not taken. Asked before
/// a byte of the file is stored.
pub fn accept_upload(state: &mut State, request: &Request) -> Result<PathBuf, u16> {
    match state.sessions.find(request, Instant::now()) {
        Some(csrf) if request.field("csrf") == csrf => {}
        _ => return Err(403),
    }
    state.idle().map_err(|_| 409u16)?;
    Ok(update::package_path(state))
}

/// The answer to an upload that was not taken.
pub fn upload_refused(status: u16) -> Response {
    let reason = match status {
        403 => "Nicht angemeldet, oder das Formular ist abgelaufen.",
        409 => "Zuerst den laufenden Vorgang abwarten.",
        413 => "Die Datei ist zu gross.",
        _ => "Die Datei kam nicht vollständig an.",
    };
    page(status, "Nicht angenommen",
         &format!("<p>{reason} <a href=\"/system\">Zurück</a></p>"))
}

/// The sections of the start page and what is found there.
const OVERVIEW: [(&str, &str, &str); 6] = [
    ("/network", "Netzwerk", "Name, Adresse, DNS"),
    ("/users", "Benutzer", "Konten für die Dateifreigaben"),
    ("/shares", "Freigaben", "Ordner und Zugriffsrechte"),
    ("/storage", "Platten", "Volumes und Zustand"),
    ("/system", "System", "SSH, Uhr, Passwort, Neustart"),
    ("/info", "Info", "Version und enthaltene Software"),
];

fn start(state: &mut State, csrf: &str) -> Response {
    let mut body = network::notice(state, csrf);
    body.push_str(&storage::warnings(state));
    if let Err(errors) = apply::load(&state.config) {
        let list: String = errors.iter().map(|e| format!("<li>{}</li>", html::escape(e))).collect();
        body.push_str(&format!("<div role=\"alert\">Konfiguration fehlerhaft<ul>{list}</ul></div>\n"));
    }
    let rows: String = OVERVIEW
        .iter()
        .map(|(path, label, text)| format!("<li><a href=\"{path}\">{label}</a><span class=\"dim\">{text}</span></li>\n"))
        .collect();
    body.push_str(&format!("<ul class=\"rows\">\n{rows}</ul>"));
    page(200, "Übersicht", &body)
}

/// POST /theme: the colour mode of this browser.
fn theme(request: &Request) -> Response {
    // Only pages of this interface: the value goes into a header.
    let mut response = redirect(html::back(request.field("back")));
    let cookie = match request.field("mode") {
        mode @ ("light" | "dark") => format!("theme={mode}; Max-Age=31536000"),
        _ => "theme=; Max-Age=0".into(),
    };
    response.headers.push(("Set-Cookie", format!("{cookie}; Path=/; HttpOnly; Secure; SameSite=Strict")));
    response
}

pub fn handle(state: &mut State, request: &Request) -> Response {
    handle_at(state, request, Instant::now())
}

/// handle with the time as an argument, for the tests.
pub fn handle_at(state: &mut State, request: &Request, now: Instant) -> Response {
    let session = state.sessions.find(request, now);
    let mut response = route(state, request, now, session.clone());
    if !response.body.is_empty() {
        let config = apply::load(&state.config);
        response.body = html::frame(&response.body, &html::Header {
            device: config.as_ref().map_or("ts201", |c| &c.hostname),
            path: &request.path,
            theme: auth::cookie_named(request, "theme").filter(|t| matches!(*t, "light" | "dark")),
            csrf: session.as_deref().unwrap_or(&state.sessions.anonymous),
            logged_in: session.is_some(),
        });
    }
    response
}

fn route(state: &mut State, request: &Request, now: Instant, session: Option<String>) -> Response {
    // Before anything else: no form is obeyed without its token.
    if request.method == "POST" {
        let expected = session.as_deref().unwrap_or(&state.sessions.anonymous);
        if request.field("csrf") != expected {
            return page(403, "Verboten", "<p>Das Formular ist abgelaufen. <a href=\"/\">Neu laden</a></p>");
        }
    }
    if request.path == "/theme" && request.method == "POST" {
        return theme(request);
    }
    if state.installing && request.method == "POST" {
        let mut response = update::running();
        response.status = 409;
        return response;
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
        ("GET", "/info") => info::show(state),
        ("POST", "/logout") => auth::logout(state, request),
        ("GET", "/network") => network::show(state, &csrf),
        ("POST", "/network") => network::submit(state, request, &csrf, now),
        ("POST", "/network/confirm") => network::confirm(state),
        ("GET", "/users") => shares::users(state, &csrf, ""),
        ("POST", "/users/add" | "/users/password" | "/users/delete") => {
            shares::submit_user(state, request, &csrf)
        }
        ("GET", "/system") if state.installing => update::running(),
        ("GET", "/system") => system::show(state, &csrf, ""),
        ("POST", "/update") => update::upload(state, request, &csrf, now),
        ("POST", "/update/install") => update::install(state, request, &csrf),
        ("POST", "/update/discard") => update::discard(state),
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
