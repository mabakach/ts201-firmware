//! The pages of the web interface.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::apply;
use crate::config;
use crate::storage::{Inventory, Smart};
use crate::http::{Request, Response};
use crate::i18n::{self, t, Msg};

mod applying;
mod auth;
mod info;
pub mod html;
mod network;
mod overview;
mod question;
mod shares;
mod smart;
mod storage;
mod system;
mod update;

pub use storage::Action;

const PROBE_LIMIT: Duration = Duration::from_secs(1);
/// From then on a disk counts as silent, and its pages stop reloading.
const SILENT_AFTER: Duration = Duration::from_secs(20);

/// Everything the pages do to the device; tests use a fake.
pub trait System: Send + Sync {
    /// The SHA-512 crypt of the password with this salt.
    fn hash(&self, password: &str, salt: &str) -> Result<String, String>;
    /// Make the running system follow the configuration file.
    fn apply(&self) -> Result<Vec<Msg>, Vec<Msg>>;
    /// The password of a user of the file shares.
    fn set_password(&self, user: &str, password: &str) -> Result<(), String>;
    fn inventory(&self) -> Result<Inventory, String>;
    /// Run an action on the disks; takes its time.
    fn storage(&self, action: &Action) -> Result<(), String>;
    /// The IPv4 address the device has now.
    fn address(&self) -> Option<String>;
    fn health(&self, disk: &str) -> Smart;
    /// What smartctl says about a disk: identity, verdict, values, self tests.
    fn smart(&self, disk: &str) -> String;
    /// Used and total space of a mounted volume, as text, and used in percent.
    fn usage(&self, volume: u8) -> Option<(String, String, u8)>;
    /// The local time with the name of the zone, as "2026-01-02 03:04 CET".
    fn now(&self) -> String;
    /// Set the clock to a local time, as "2026-01-02 03:04".
    fn set_time(&self, time: &str) -> Result<(), Msg>;
    /// Restart or power off, a moment after the answer has left.
    fn power(&self, reboot: bool) -> Result<(), Msg>;
    /// Start writing the package into the flash; the device restarts when it
    /// is done.
    fn install(&self, package: &std::path::Path) -> Result<(), Msg>;
    /// Why the started update gave up, once; None while it runs.
    fn install_failure(&self) -> Option<Msg>;
}

pub struct State {
    config: PathBuf,
    root: PathBuf,
    system: Arc<dyn System>,
    jobs: storage::Jobs,
    applying: applying::Applying,
    sessions: auth::Sessions,
    probe_limit: Duration,
    silent_after: Duration,
    /// When an unconfirmed network change is taken back.
    revert_at: Option<Instant>,
    /// The network is still to be switched: the count starts after that.
    switching: bool,
    /// The flash is being written; nothing may change any more.
    installing: bool,
    update_error: Option<Msg>,
    /// The language of the request being answered.
    language: &'static str,
    /// The device was told to restart or power off.
    stopping: bool,
    /// When an uploaded package that nobody installs is deleted.
    discard_at: Option<Instant>,
}

impl State {
    pub fn new(config: PathBuf, root: PathBuf, system: Box<dyn System>) -> State {
        let mut state =
            State { config, root, system: system.into(), jobs: Default::default(), applying: Default::default(),
                    sessions: auth::Sessions::new(), probe_limit: PROBE_LIMIT, silent_after: SILENT_AFTER,
                    revert_at: None, switching: false, installing: false, update_error: None,
                    stopping: false, discard_at: None, language: i18n::choose(None, None) };
        if network::pending(&state) {
            state.revert_at = Some(Instant::now() + network::CONFIRM);
        }
        state
    }

    pub fn set_apply_limit(&mut self, limit: Duration) {
        self.applying.set_limit(limit);
    }

    pub fn set_silent_after(&mut self, after: Duration) {
        self.silent_after = after;
    }

    /// How long a page waits for the disks to answer before it is shown
    /// without them.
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
    fn idle(&mut self) -> Result<(), Msg> {
        // An update begun now could be killed half way by the restart.
        if self.stopping {
            return Err(Msg::new("k.busy.stopping", &[]));
        }
        if self.installing {
            return Err(Msg::new("k.busy.updating", &[]));
        }
        if self.jobs.busy() {
            return Err(Msg::new("k.busy.disks", &[]));
        }
        if self.applying.busy() {
            return Err(Msg::new("k.busy.applying", &[]));
        }
        Ok(())
    }

    /// Write a configuration that passes the checks of the file.
    fn save(&self, config: &config::Config) -> Result<(), Msg> {
        let text = config::serialize(config);
        config::parse(&text)
            .map_err(|errors| Msg::join(errors.into_iter().map(|e| e.message).collect()))?;
        self.write(&text)
    }

    fn write(&self, text: &str) -> Result<(), Msg> {
        Ok(apply::replace_file(&self.config, 0o644, text)?)
    }

    /// Keep the file as the one to boot with if a later one is faulty.
    fn remember(&self) -> Result<(), Msg> {
        let text = std::fs::read_to_string(&self.config).map_err(|e| Msg::raw(e.to_string()))?;
        let mut name = self.config.clone().into_os_string();
        name.push(".good");
        Ok(apply::replace_file(std::path::Path::new(&name), 0o644, &text)?)
    }
}

/// A value of the list the build wrote about the image, as plain text.
fn release(state: &State, key: &str) -> String {
    let list = std::fs::read_to_string(state.root.join("usr/share/ts201/release")).unwrap_or_default();
    let found = list.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('\t'));
    found.unwrap_or("?").to_string()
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
pub fn upload_refused(state: &State, status: u16) -> Response {
    let reason = match status {
        403 => "k.upload.login",
        409 => "k.upload.busy",
        413 => "k.upload.large",
        _ => "k.upload.incomplete",
    };
    let mut response = page(status, &t("k.upload.not_accepted"),
        &format!("<p>{} <a href=\"/system\">{}</a></p>", t(reason), t("k.common.back")));
    // Without the request there is only the language of the last one.
    let html = html::frame(&response.body, &html::Header {
        device: "ts201", path: "/system", theme: None, language: state.language,
        csrf: &state.sessions.anonymous, logged_in: false, image: None,
    });
    response.body = i18n::translate(&html, state.language);
    response
}

/// POST /language: the language of this browser.
fn language(request: &Request) -> Response {
    let mut response = redirect(html::back(request.field("back")));
    let wanted = request.field("language");
    // Only a known code goes into the header.
    if let Some((code, _)) = i18n::LANGUAGES.iter().find(|l| l.0 == wanted) {
        response.headers.push((
            "Set-Cookie",
            format!("lang={code}; Max-Age=31536000; Path=/; HttpOnly; Secure; SameSite=Strict"),
        ));
    }
    response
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
    state.language =
        i18n::choose(auth::cookie_named(request, "lang"), request.language.as_deref());
    let mut response = route(state, request, now, session.clone());
    if !response.body.is_empty() {
        let config = apply::load(&state.config);
        response.body = html::frame(&response.body, &html::Header {
            device: config.as_ref().map_or("ts201", |c| &c.hostname),
            path: &request.path,
            theme: auth::cookie_named(request, "theme").filter(|t| matches!(*t, "light" | "dark")),
            language: state.language,
            csrf: session.as_deref().unwrap_or(&state.sessions.anonymous),
            logged_in: session.is_some(),
            // Not before the login: the version is nobody else's business.
            image: session.is_some().then(|| (release(state, "version"), release(state, "built"))),
        });
        response.body = i18n::translate(&response.body, state.language);
    }
    response
}

fn route(state: &mut State, request: &Request, now: Instant, session: Option<String>) -> Response {
    // Before anything else: no form is obeyed without its token.
    if request.method == "POST" {
        let expected = session.as_deref().unwrap_or(&state.sessions.anonymous);
        if request.field("csrf") != expected {
            return page(403, &t("k.common.forbidden"), &format!(
                "<p>{} <a href=\"/\">{}</a></p>", t("k.form.expired"), t("k.form.reload")));
        }
    }
    if request.path == "/theme" && request.method == "POST" {
        return theme(request);
    }
    if request.path == "/language" && request.method == "POST" {
        return language(request);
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
    let started = state.applying.started;
    let response = pages(state, request, now, &csrf);
    // A change of this request that is not done yet. A changed network keeps
    // its own page: the address of this one may be gone soon.
    if state.applying.started == started || !state.applying.late {
        return response;
    }
    state.applying.came_from(section(&request.path));
    if request.path == "/network" {
        return response;
    }
    state.applying.response()
}

/// The page of the menu that a form belongs to.
fn section(path: &str) -> &'static str {
    let first = path.split('/').nth(1).unwrap_or_default();
    match first {
        "users" | "groups" => "/users",
        "shares" => "/shares",
        "network" => "/network",
        _ => "/system",
    }
}

fn pages(state: &mut State, request: &Request, now: Instant, csrf: &str) -> Response {
    let csrf = csrf.to_string();
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => overview::show(state, &csrf, now),
        ("GET", "/applying") => state.applying.response(),
        ("GET", "/info") => info::show(state),
        ("POST", "/logout") => auth::logout(state, request),
        ("GET", "/network") => network::show(state, &csrf),
        ("POST", "/network") => network::submit(state, request, &csrf, now),
        ("POST", "/network/confirm") => network::confirm(state),
        ("GET", "/users") => shares::users(state, &csrf, ""),
        ("GET", "/users/new") => shares::new_user(&csrf, ""),
        ("GET", path) if path.starts_with("/users/edit/") => {
            shares::edit_user(state, &path["/users/edit/".len()..], &csrf, "")
        }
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
        ("GET", path) if path.starts_with("/storage/disk/") => {
            smart::show(state, &path["/storage/disk/".len()..])
        }
        ("POST", "/storage/create" | "/storage/replace" | "/storage/destroy") => {
            storage::submit(state, request, &csrf)
        }
        ("GET", "/groups/new") => shares::edit_group(state, None, &csrf, ""),
        ("GET", path) if path.starts_with("/groups/edit/") => {
            shares::edit_group(state, Some(&path["/groups/edit/".len()..]), &csrf, "")
        }
        ("POST", "/groups/save" | "/groups/delete") => shares::submit_group(state, request, &csrf),
        ("GET", "/shares") => shares::shares(state, &csrf, ""),
        ("GET", "/shares/new") => shares::edit_share(state, None, &csrf, ""),
        ("GET", path) if path.starts_with("/shares/edit/") => {
            shares::edit_share(state, Some(&path["/shares/edit/".len()..]), &csrf, "")
        }
        ("POST", "/shares/save" | "/shares/delete") => shares::submit_share(state, request, &csrf),
        _ => page(404, &t("k.common.not_found"), &format!("<p><a href=\"/\">{}</a></p>", t("k.common.home"))),
    }
}
