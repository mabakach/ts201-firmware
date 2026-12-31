//! SSH, time, password of the interface, restart and power off.

use std::time::Instant;

use crate::apply;
use crate::config::valid_key;
use crate::http::{Request, Response};

use super::{auth, html, page, shares, update, State};

pub fn show(state: &State, csrf: &str, notice: &str) -> Response {
    let mut body = notice.to_string();
    if let Ok(config) = apply::load(&state.config) {
        let checked = if config.ssh.enabled { " checked" } else { "" };
        body.push_str("<h2>SSH</h2>\n<div class=\"panel\">");
        body.push_str(&html::form("/system/ssh", csrf, &format!(
            "<label class=\"check\"><input type=\"checkbox\" name=\"enabled\"{checked}> SSH einschalten</label>\n\
             <label>Öffentliche Schlüssel, einer je Zeile \
             <textarea name=\"keys\" rows=\"5\">{}</textarea></label>\n\
             <button>Speichern</button>",
            html::escape(&config.ssh.keys.join("\n"))
        )));
        body.push_str("</div><h2>Zeit</h2>\n<div class=\"panel\">");
        body.push_str(&format!("<p>Jetzt: {} UTC</p>\n", html::escape(&state.system.now())));
        body.push_str(&html::form("/system/time", csrf, &format!(
            "<label>Zeitserver, mit Leerzeichen getrennt <input name=\"servers\" value=\"{}\"></label> \
             <button>Speichern</button>",
            html::escape(&config.ntp.join(" "))
        )));
        body.push_str(&html::form("/system/clock", csrf,
            "<label>Von Hand stellen (JJJJ-MM-TT hh:mm, UTC) <input name=\"time\"></label> <button>Stellen</button>"));
        body.push_str("</div>");
    }
    body.push_str("<h2>Passwort der Oberfläche</h2>\n<div class=\"panel\">");
    body.push_str(&html::form("/system/password", csrf,
        "<label>Altes <input type=\"password\" name=\"old\" autocomplete=\"current-password\"></label>\n\
         <label>Neues <input type=\"password\" name=\"password\" autocomplete=\"new-password\"></label>\n\
         <label>Wiederholen <input type=\"password\" name=\"repeat\" autocomplete=\"new-password\"></label>\n\
         <button>Ändern</button>"));
    body.push_str("</div>");
    body.push_str(&update::section(state, csrf));
    body.push_str("<h2>Gerät</h2>\n<div class=\"panel\">");
    for (action, label, class) in [("reboot", "Neu starten", "quiet"), ("poweroff", "Herunterfahren", "danger")] {
        body.push_str(&html::form("/system/power", csrf, &format!(
            "<input type=\"hidden\" name=\"action\" value=\"{action}\"><button class=\"{class}\">{label}</button>")));
    }
    body.push_str("</div>");
    page(200, "System", &body)
}

fn ssh(state: &mut State, request: &Request) -> Result<(), String> {
    let keys: Vec<String> = request
        .field("keys")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(String::from)
        .collect();
    // Each line becomes a line of the file: nothing else may pass.
    if !keys.iter().all(|key| valid_key(key)) {
        return Err("Jede Zeile muss ein Schlüssel ssh-ed25519 oder ssh-rsa sein.".into());
    }
    let enabled = !request.field("enabled").is_empty();
    shares::change(state, |config| {
        config.ssh.enabled = enabled;
        config.ssh.keys = keys;
        Ok(())
    })
    .map(|_| ())
}

fn time(state: &mut State, request: &Request) -> Result<(), String> {
    let servers: Vec<String> = request.field("servers").split_whitespace().map(String::from).collect();
    // save() checks each name like a line of the file.
    shares::change(state, |config| {
        config.ntp = servers;
        Ok(())
    })
    .map(|_| ())
}

/// "2026-01-02 03:04" and nothing else.
fn is_time(text: &str) -> bool {
    let shape = "0000-00-00 00:00";
    text.len() == shape.len()
        && text.bytes().zip(shape.bytes()).all(|(c, s)| if s == b'0' { c.is_ascii_digit() } else { c == s })
}

fn clock(state: &mut State, request: &Request) -> Result<(), String> {
    let time = request.field("time").trim();
    if !is_time(time) {
        return Err("Zeit wie 2026-01-02 03:04.".into());
    }
    state.system.set_time(time)
}

fn power(state: &mut State, request: &Request, csrf: &str) -> Response {
    let reboot = match request.field("action") {
        "reboot" => true,
        "poweroff" => false,
        _ => return show(state, csrf, ""),
    };
    if state.jobs.busy() {
        return show(state, csrf, &html::message("Zuerst den laufenden Vorgang auf den Platten abwarten."));
    }
    let what = if reboot { "neu gestartet" } else { "heruntergefahren" };
    if request.field("sure") != "yes" {
        let fields = format!(
            "<input type=\"hidden\" name=\"action\" value=\"{}\">\
             <input type=\"hidden\" name=\"sure\" value=\"yes\"><button>Ja</button>",
            html::escape(request.field("action"))
        );
        let body = format!(
            "<p>Soll das Gerät wirklich {what} werden? Offene Dateiübertragungen brechen ab.</p>\n{}\
             <p><a href=\"/system\">Abbrechen</a></p>",
            html::form("/system/power", csrf, &fields)
        );
        return page(200, "Bestätigen", &body);
    }
    match state.system.power(reboot) {
        Ok(()) => {
            state.stopping = true;
            page(200, "System", &format!("<p>Das Gerät wird {what}.</p>"))
        }
        Err(error) => show(state, csrf, &html::message(&error)),
    }
}

/// POST /system/...
pub fn submit(state: &mut State, request: &Request, csrf: &str, now: Instant) -> Response {
    let result = match request.path.as_str() {
        "/system/ssh" => ssh(state, request),
        "/system/time" => time(state, request),
        "/system/clock" => clock(state, request),
        "/system/password" => auth::change(state, request, now),
        _ => return power(state, request, csrf),
    };
    let notice = match result {
        Ok(()) => "<p>Gespeichert.</p>\n".into(),
        Err(message) => html::message(&message),
    };
    show(state, csrf, &notice)
}
