//! A new firmware: upload, look at the versions, install.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::http::{Request, Response};
use crate::i18n::{t, ta, Msg};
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
    found.unwrap_or("?").to_string()
}

/// The section of the system page.
pub fn section(state: &State, csrf: &str) -> String {
    let mut body = format!("<h2>{}</h2>\n<div class=\"panel\">", t("k.update.title"));
    if let Some(error) = &state.update_error {
        // The reason is a message of its own, in the same language.
        body.push_str(&format!("<p role=\"alert\"><strong>{}</strong></p>\n",
            t("k.update.failed") + " " + &error.html()));
    }
    body.push_str(&format!("<p>{} {}</p>\n",
        t("k.update.installed"), html::escape(&installed(state, "version"))));
    // The file is the last field: the token has to arrive before it.
    body.push_str(&html::upload_form("/update", csrf, &format!(
        "<label>{} <input type=\"file\" name=\"package\" accept=\".update\" \
         required></label>\n<button>{}</button>", t("k.update.file"), t("k.update.upload"))));
    body.push_str("</div>");
    body
}

pub fn running() -> Response {
    page(200, &t("k.update.title"), &format!("<p>{}</p>", t("k.update.running")))
}

fn versions(state: &State, found: &Package, csrf: &str, notice: &str) -> Response {
    let row = |label: &str, text: String| format!("<dt>{label}</dt><dd>{text}</dd>");
    // What is shown here is what may be installed.
    let shown = format!(
        "<input type=\"hidden\" name=\"version\" value=\"{}\">\
         <input type=\"hidden\" name=\"built\" value=\"{}\"><button class=\"danger\">{}</button>",
        html::escape(&found.version),
        html::escape(&found.built),
        t("k.update.install")
    );
    let body = format!(
        "{}<div class=\"panel\"><dl>{}{}</dl>\n\
         <p><strong>{}</strong></p>\n{}{}</div>",
        notice,
        row(&t("k.update.row_installed"), ta("k.update.version_built",
            &[&installed(state, "version"), &installed(state, "built")])),
        row(&t("k.update.row_new"), ta("k.update.version_built", &[&found.version, &found.built])),
        t("k.update.warning"),
        html::form("/update/install", csrf, &shown),
        html::form("/update/discard", csrf,
                   &format!("<button class=\"quiet\">{}</button>", t("k.update.discard"))),
    );
    page(200, &t("k.update.title"), &body)
}

fn refused(state: &State, csrf: &str, message: &Msg) -> Response {
    system::show(state, csrf, &html::message(message))
}

/// POST /update, with the file already written.
pub fn upload(state: &mut State, request: &Request, csrf: &str, now: Instant) -> Response {
    let Some(path) = request.upload.as_deref() else {
        return refused(state, csrf, &Msg::new("k.update.no_file", &[]));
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

fn start(state: &mut State, request: &Request, csrf: &str, path: &Path) -> Result<Response, Msg> {
    state.idle()?;
    if network::pending(state) {
        return Err(Msg::new("k.network.confirm_first", &[]));
    }
    let found = check(path)?;
    if (found.version.as_str(), found.built.as_str()) != (request.field("version"), request.field("built")) {
        let notice = html::message(&Msg::new("k.update.other_package", &[]));
        return Ok(versions(state, &found, csrf, &notice));
    }
    let private = install_path(state);
    fs::rename(path, &private)
        .map_err(|e| Msg::new("k.update.prepare_failed", &[&e.to_string()]))?;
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
