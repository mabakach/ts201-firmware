//! SSH, time, password of the interface, restart and power off.

use std::time::Instant;

use crate::apply;
use crate::config::valid_key;
use crate::http::{Request, Response};
use crate::i18n::{t, ta, Msg};
use crate::timezone;

use super::{auth, html, page, shares, update, State};

pub fn show(state: &State, csrf: &str, notice: &str) -> Response {
    let mut body = notice.to_string();
    if let Ok(config) = apply::load(&state.config) {
        let checked = if config.ssh.enabled { " checked" } else { "" };
        body.push_str("<h2>SSH</h2>\n<div class=\"panel\">");
        body.push_str(&html::form("/system/ssh", csrf, &format!(
            "<label class=\"check\"><input type=\"checkbox\" name=\"enabled\"{checked}> {}</label>\n\
             <label>{} <textarea name=\"keys\" rows=\"5\">{}</textarea></label>\n\
             <button>{}</button>",
            t("k.system.ssh_on"),
            t("k.system.keys"),
            html::escape(&config.ssh.keys.join("\n")),
            t("k.common.save")
        )));
        body.push_str(&format!("</div><h2>{}</h2>\n<div class=\"panel\">", t("k.system.time")));
        body.push_str(&format!("<p>{}</p>\n", ta("k.system.now", &[&state.system.now()])));
        let zones: String = timezone::ZONES
            .iter()
            .map(|(zone, _)| {
                let selected = if *zone == config.zone { " selected" } else { "" };
                format!("<option{selected}>{zone}</option>")
            })
            .collect();
        body.push_str(&html::form("/system/time", csrf, &format!(
            "<label>{} <select name=\"zone\">{zones}</select></label>\n\
             <label>{} <input name=\"servers\" value=\"{}\"></label> \
             <button>{}</button>",
            t("k.system.zone"),
            t("k.system.servers"),
            html::escape(&config.ntp.join(" ")),
            t("k.common.save")
        )));
        body.push_str(&html::form("/system/clock", csrf, &format!(
            "<label>{} <input name=\"time\"></label> <button>{}</button>",
            t("k.system.clock"), t("k.system.set"))));
        body.push_str("</div>");
    }
    body.push_str(&format!("<h2>{}</h2>\n<div class=\"panel\">", t("k.system.password")));
    body.push_str(&html::form("/system/password", csrf, &format!(
        "<label>{} <input type=\"password\" name=\"old\" autocomplete=\"current-password\"></label>\n\
         <label>{} <input type=\"password\" name=\"password\" autocomplete=\"new-password\"></label>\n\
         <label>{} <input type=\"password\" name=\"repeat\" autocomplete=\"new-password\"></label>\n\
         <button>{}</button>",
        t("k.system.old"), t("k.system.new"), t("k.common.repeat"), t("k.system.change"))));
    body.push_str("</div>");
    body.push_str(&update::section(state, csrf));
    body.push_str(&format!("<h2>{}</h2>\n<div class=\"panel\">", t("k.system.device")));
    for (action, label, class) in [("reboot", "k.system.reboot", "quiet"), ("poweroff", "k.system.poweroff", "danger")] {
        body.push_str(&html::form("/system/power", csrf, &format!(
            "<input type=\"hidden\" name=\"action\" value=\"{action}\"><button class=\"{class}\">{}</button>", t(label))));
    }
    body.push_str("</div>");
    page(200, &t("k.nav.system"), &body)
}

fn ssh(state: &mut State, request: &Request) -> Result<(), Msg> {
    let keys: Vec<String> = request
        .field("keys")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(String::from)
        .collect();
    // Each line becomes a line of the file: nothing else may pass.
    if !keys.iter().all(|key| valid_key(key)) {
        return Err(Msg::new("k.system.keys_rule", &[]));
    }
    let enabled = !request.field("enabled").is_empty();
    shares::change(state, |config| {
        config.ssh.enabled = enabled;
        config.ssh.keys = keys;
        Ok(())
    })
    .map(|_| ())
}

fn time(state: &mut State, request: &Request) -> Result<(), Msg> {
    let servers: Vec<String> = request.field("servers").split_whitespace().map(String::from).collect();
    let zone = request.field("zone").to_string();
    if !zone.is_empty() && timezone::rule(&zone).is_none() {
        return Err(Msg::new("k.config.zone", &[&zone]));
    }
    // save() checks each name like a line of the file.
    shares::change(state, |config| {
        if !zone.is_empty() {
            config.zone = zone;
        }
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

fn clock(state: &mut State, request: &Request) -> Result<(), Msg> {
    let time = request.field("time").trim();
    if !is_time(time) {
        return Err(Msg::new("k.system.time_format", &[]));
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
        return show(state, csrf, &html::message(&Msg::new("k.busy.disks", &[])));
    }
    if state.applying.busy() {
        return show(state, csrf, &html::message(&Msg::new("k.busy.applying", &[])));
    }
    if request.field("sure") != "yes" {
        let fields = format!(
            "<input type=\"hidden\" name=\"action\" value=\"{}\">\
             <input type=\"hidden\" name=\"sure\" value=\"yes\"><button>{}</button>",
            html::escape(request.field("action")),
            t("k.common.yes")
        );
        let body = format!(
            "<p>{}</p>\n{}<p><a href=\"/system\">{}</a></p>",
            t(if reboot { "k.system.ask_reboot" } else { "k.system.ask_poweroff" }),
            html::form("/system/power", csrf, &fields),
            t("k.common.cancel")
        );
        return page(200, &t("k.common.confirm"), &body);
    }
    match state.system.power(reboot) {
        Ok(()) => {
            state.stopping = true;
            let what = if reboot { "k.system.rebooting" } else { "k.system.powering_off" };
            page(200, &t("k.nav.system"), &format!("<p>{}</p>", t(what)))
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
        Ok(()) => format!("<p>{}</p>\n", t("k.common.saved")),
        Err(message) => html::message(&message),
    };
    show(state, csrf, &notice)
}
