//! The password of the web interface and the sessions.

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::io::Read;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::apply;
use crate::http::{Request, Response};

use super::{html, page, redirect, State};

const IDLE: Duration = Duration::from_secs(30 * 60);
/// No login is tried for this long after a wrong password.
const PAUSE: Duration = Duration::from_secs(2);
const SESSIONS: usize = 32;
const COOKIE: &str = "session";

pub struct Session {
    /// Every form of this session carries it.
    pub csrf: String,
    last: Instant,
}

#[derive(Default)]
pub struct Sessions {
    open: HashMap<String, Session>,
    /// The token of the forms shown without a session: setup and login.
    pub anonymous: String,
    locked: Option<Instant>,
}

/// 32 bytes from the kernel, as hex.
pub fn random() -> String {
    let mut bytes = [0; 32];
    fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .expect("/dev/urandom");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The value of the cookie of this name.
pub fn cookie_named<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    let header = request.cookie.as_deref()?;
    header.split(';').filter_map(|pair| pair.trim().split_once('=')).find(|p| p.0 == name).map(|p| p.1)
}

fn cookie(request: &Request) -> Option<&str> {
    cookie_named(request, COOKIE)
}

impl Sessions {
    pub fn new() -> Sessions {
        Sessions { anonymous: random(), ..Sessions::default() }
    }

    /// The token of the session the request belongs to; its use keeps it open.
    pub fn find(&mut self, request: &Request, now: Instant) -> Option<String> {
        self.open.retain(|_, session| now.saturating_duration_since(session.last) < IDLE);
        let session = self.open.get_mut(cookie(request)?)?;
        session.last = now;
        Some(session.csrf.clone())
    }

    fn start(&mut self, now: Instant) -> Response {
        if self.open.len() >= SESSIONS {
            let oldest = self.open.iter().min_by_key(|(_, s)| s.last).map(|(k, _)| k.clone());
            self.open.remove(&oldest.expect("not empty"));
        }
        let token = random();
        self.open.insert(token.clone(), Session { csrf: random(), last: now });
        let mut response = redirect("/");
        response.headers.push((
            "Set-Cookie",
            format!("{COOKIE}={token}; Path=/; HttpOnly; Secure; SameSite=Strict"),
        ));
        response
    }
}

fn password_file(state: &State) -> PathBuf {
    state.root.join("config/web/password")
}

/// The stored hash, if a password has been set.
pub fn stored(state: &State) -> Option<String> {
    let text = fs::read_to_string(password_file(state)).ok()?;
    Some(text.trim_end().to_string()).filter(|hash| !hash.is_empty())
}

/// Whether no password was ever set. A file that cannot be read is not that:
/// whoever comes next would otherwise choose a new one.
pub fn unset(state: &State) -> bool {
    match fs::read_to_string(password_file(state)) {
        Ok(text) => text.trim_end().is_empty(),
        Err(error) => error.kind() == ErrorKind::NotFound,
    }
}

/// Compare without telling by the time how much was right.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

pub fn verify(state: &State, password: &str) -> bool {
    let Some(stored) = stored(state) else { return false };
    let Some(salt) = stored.split('$').nth(2) else { return false };
    state.system.hash(password, salt).is_ok_and(|hash| same(&hash, &stored))
}

/// Why a new password is not accepted.
pub fn unfit(password: &str, repeat: &str) -> Option<&'static str> {
    if password != repeat {
        Some("Die beiden Eingaben sind verschieden.")
    } else if password.chars().count() < 8 {
        Some("Das Passwort braucht mindestens 8 Zeichen.")
    } else if password.len() > 128 || password.chars().any(char::is_control) {
        Some("Höchstens 128 Zeichen, keine Steuerzeichen.")
    } else {
        None
    }
}

pub fn store(state: &State, password: &str) -> Result<(), String> {
    let salt = random();
    let hash = state.system.hash(password, &salt[..16])?;
    let file = password_file(state);
    let directory = file.parent().expect("a file in config/web");
    fs::create_dir_all(directory).map_err(|e| format!("{}: {e}", directory.display()))?;
    apply::replace_file(&file, 0o600, &format!("{hash}\n"))
}

fn setup_form(state: &State, message: &str) -> Response {
    let fields = "<label>Passwort <input type=\"password\" name=\"password\" \
                  autocomplete=\"new-password\" required></label>\n\
                  <label>Wiederholen <input type=\"password\" name=\"repeat\" \
                  autocomplete=\"new-password\" required></label>\n\
                  <p><button>Speichern</button></p>";
    let body = format!(
        "<div class=\"narrow\"><p>Vergib ein Passwort für diese Oberfläche.</p>\n{}<div class=\"panel\">{}</div></div>",
        html::message(message),
        html::form("/setup", &state.sessions.anonymous, fields)
    );
    page(200, "Einrichtung", &body)
}

fn login_form(state: &State, status: u16, message: &str) -> Response {
    let fields = "<label>Passwort <input type=\"password\" name=\"password\" \
                  autocomplete=\"current-password\" required></label>\n\
                  <p><button>Anmelden</button></p>";
    let body = format!(
        "<div class=\"narrow\">{}<div class=\"panel\">{}</div></div>",
        html::message(message),
        html::form("/login", &state.sessions.anonymous, fields)
    );
    page(status, "Anmeldung", &body)
}

/// GET and POST /setup, only while there is no password.
pub fn setup(state: &mut State, request: &Request, now: Instant) -> Response {
    if !unset(state) {
        return page(403, "Verboten", "<p><a href=\"/\">Zur Startseite</a></p>");
    }
    if request.method != "POST" {
        return setup_form(state, "");
    }
    let password = request.field("password");
    if let Some(reason) = unfit(password, request.field("repeat")) {
        return setup_form(state, reason);
    }
    match store(state, password) {
        Ok(()) => state.sessions.start(now),
        Err(error) => setup_form(state, &error),
    }
}

/// GET and POST /login.
pub fn login(state: &mut State, request: &Request, now: Instant) -> Response {
    if request.method != "POST" {
        return login_form(state, 200, "");
    }
    if state.sessions.locked.is_some_and(|until| now < until) {
        return login_form(state, 403, "Bitte kurz warten und nochmals versuchen.");
    }
    if !verify(state, request.field("password")) {
        state.sessions.locked = Some(now + PAUSE);
        return login_form(state, 403, "Falsches Passwort.");
    }
    state.sessions.start(now)
}

/// Change the password; only the session of the request stays.
pub fn change(state: &mut State, request: &Request, now: Instant) -> Result<(), String> {
    if state.sessions.locked.is_some_and(|until| now < until) {
        return Err("Bitte kurz warten und nochmals versuchen.".into());
    }
    if !verify(state, request.field("old")) {
        state.sessions.locked = Some(now + PAUSE);
        return Err("Das alte Passwort ist falsch.".into());
    }
    let password = request.field("password");
    if let Some(reason) = unfit(password, request.field("repeat")) {
        return Err(reason.into());
    }
    store(state, password)?;
    let own = cookie(request).unwrap_or_default();
    state.sessions.open.retain(|token, _| token == own);
    Ok(())
}

pub fn logout(state: &mut State, request: &Request) -> Response {
    if let Some(token) = cookie(request) {
        state.sessions.open.remove(token);
    }
    let mut response = redirect("/login");
    response.headers.push((
        "Set-Cookie",
        format!("{COOKIE}=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Strict"),
    ));
    response
}
