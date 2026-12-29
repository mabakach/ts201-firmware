//! The pages of the web interface.

use std::path::PathBuf;
use std::time::Instant;

use crate::apply;
use crate::http::{Request, Response};

mod auth;
pub mod html;

/// Everything the pages do to the device; tests use a fake.
pub trait System: Send {
    /// The SHA-512 crypt of the password with this salt.
    fn hash(&self, password: &str, salt: &str) -> Result<String, String>;
}

pub struct State {
    config: PathBuf,
    root: PathBuf,
    system: Box<dyn System>,
    sessions: auth::Sessions,
}

impl State {
    pub fn new(config: PathBuf, root: PathBuf, system: Box<dyn System>) -> State {
        State { config, root, system, sessions: auth::Sessions::new() }
    }
}

fn page(status: u16, title: &str, body: &str) -> Response {
    Response { status, headers: Vec::new(), body: html::page(title, body) }
}

fn redirect(target: &str) -> Response {
    Response { status: 303, headers: vec![("Location", target.into())], body: String::new() }
}

fn start(state: &State, csrf: &str) -> Response {
    let logout = html::form("/logout", csrf, "<p><button>Abmelden</button></p>");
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
    if auth::stored(state).is_none() {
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
        _ => page(404, "Nicht gefunden", "<p><a href=\"/\">Zur Startseite</a></p>"),
    }
}
