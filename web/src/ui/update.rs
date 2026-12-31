//! A new firmware: upload, look at the versions, install.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::http::{Request, Response};
use crate::update::package::{check, Package};

use super::{html, network, page, redirect, system, State};

/// Where an uploaded package is until it is installed or discarded.
pub fn package_path(state: &State) -> PathBuf {
    state.root.join("tmp/ts201-update.pkg")
}

/// How long an uploaded package waits for "Installieren".
const KEPT: Duration = Duration::from_secs(10 * 60);

/// The name a package gets when it is installed: no upload writes there.
fn install_path(state: &State) -> PathBuf {
    package_path(state).with_file_name("ts201-install.pkg")
}

/// Free the memory the packages take.
pub fn remove_packages(state: &State) {
    let _ = fs::remove_file(package_path(state));
    let _ = fs::remove_file(install_path(state));
}

fn installed(state: &State, key: &str) -> String {
    let release = fs::read_to_string(state.root.join("usr/share/ts201/release")).unwrap_or_default();
    let found = release.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('\t'));
    found.unwrap_or("unbekannt").to_string()
}

/// The section of the system page.
pub fn section(state: &State, csrf: &str) -> String {
    let mut body = "<h2>Aktualisieren</h2>\n<div class=\"panel\">".to_string();
    if let Some(error) = &state.update_error {
        body.push_str(&html::message(&format!("Die Aktualisierung ist gescheitert: {error}")));
    }
    body.push_str(&format!("<p>Installiert: {}</p>\n", html::escape(&installed(state, "version"))));
    // The file is the last field: the token has to arrive before it.
    body.push_str(&html::upload_form("/update", csrf,
        "<label>Update-Paket (ts201-….update) <input type=\"file\" name=\"package\" accept=\".update\" \
         required></label>\n<button>Hochladen und prüfen</button>"));
    body.push_str("</div>");
    body
}

pub fn running() -> Response {
    page(200, "Aktualisieren",
         "<p>Das Gerät wird aktualisiert. Nicht ausschalten; nach einigen Minuten neu laden.</p>")
}

fn versions(state: &State, found: &Package, csrf: &str, notice: &str) -> Response {
    let row = |label: &str, version: &str, built: &str| {
        format!("<dt>{label}</dt><dd>{} vom {}</dd>", html::escape(version), html::escape(built))
    };
    // What is shown here is what may be installed.
    let shown = format!(
        "<input type=\"hidden\" name=\"version\" value=\"{}\">\
         <input type=\"hidden\" name=\"built\" value=\"{}\"><button class=\"danger\">Installieren</button>",
        html::escape(&found.version),
        html::escape(&found.built)
    );
    let body = format!(
        "{}<div class=\"panel\"><dl>{}{}</dl>\n\
         <p><strong>Nicht ausschalten. Fällt während des Schreibens der Strom aus, braucht das Gerät \
         das serielle Kabel.</strong></p>\n{}{}</div>",
        html::message(notice),
        row("Installiert", &installed(state, "version"), &installed(state, "built")),
        row("Neu", &found.version, &found.built),
        html::form("/update/install", csrf, &shown),
        html::form("/update/discard", csrf, "<button class=\"quiet\">Verwerfen</button>"),
    );
    page(200, "Aktualisieren", &body)
}

fn refused(state: &State, csrf: &str, message: &str) -> Response {
    system::show(state, csrf, &html::message(message))
}

/// POST /update, with the file already written.
pub fn upload(state: &mut State, request: &Request, csrf: &str, now: Instant) -> Response {
    let Some(path) = request.upload.as_deref() else {
        return refused(state, csrf, "Keine Datei ausgewählt.");
    };
    match check(path) {
        Ok(found) => {
            state.discard_at = Some(now + KEPT);
            versions(state, &found, csrf, "")
        }
        Err(message) => {
            let _ = fs::remove_file(path);
            refused(state, csrf, &message)
        }
    }
}

fn start(state: &mut State, request: &Request, csrf: &str, path: &Path) -> Result<Response, String> {
    state.idle()?;
    if network::pending(state) {
        return Err("Zuerst die Änderung am Netzwerk bestätigen oder abwarten.".into());
    }
    let found = check(path)?;
    if (found.version.as_str(), found.built.as_str()) != (request.field("version"), request.field("built")) {
        let notice = "Inzwischen wurde ein anderes Paket hochgeladen. Bitte nochmals prüfen.";
        return Ok(versions(state, &found, csrf, notice));
    }
    let private = install_path(state);
    fs::rename(path, &private).map_err(|e| format!("Das Paket lässt sich nicht bereitstellen: {e}"))?;
    if let Err(message) = state.system.install(&private) {
        let _ = fs::rename(&private, path);
        return Err(message);
    }
    state.installing = true;
    state.update_error = None;
    Ok(running())
}

/// POST /update/install
pub fn install(state: &mut State, request: &Request, csrf: &str) -> Response {
    let path = package_path(state);
    start(state, request, csrf, &path).unwrap_or_else(|message| refused(state, csrf, &message))
}

/// POST /update/discard
pub fn discard(state: &State) -> Response {
    let _ = fs::remove_file(package_path(state));
    redirect("/system")
}
