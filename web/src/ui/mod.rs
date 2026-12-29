//! The pages of the web interface.

use std::path::PathBuf;

use crate::apply;
use crate::http::{Request, Response};

pub mod html;

/// Everything the pages do to the device; tests use a fake.
pub trait System: Send {}

pub struct State {
    config: PathBuf,
    #[allow(dead_code)]
    root: PathBuf,
    #[allow(dead_code)]
    system: Box<dyn System>,
}

impl State {
    pub fn new(config: PathBuf, root: PathBuf, system: Box<dyn System>) -> State {
        State { config, root, system }
    }
}

fn answer(status: u16, title: &str, body: &str) -> Response {
    Response { status, headers: Vec::new(), body: html::page(title, body) }
}

fn start(state: &State) -> Response {
    match apply::load(&state.config) {
        Ok(config) => answer(200, &config.hostname, "<p>QNAP TS-201</p>"),
        Err(errors) => {
            let list: String = errors.iter().map(|e| format!("<li>{}</li>", html::escape(e))).collect();
            answer(200, "Konfiguration fehlerhaft", &format!("<ul>{list}</ul>"))
        }
    }
}

pub fn handle(state: &mut State, request: &Request) -> Response {
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => start(state),
        _ => answer(404, "Nicht gefunden", "<p><a href=\"/\">Zur Startseite</a></p>"),
    }
}
