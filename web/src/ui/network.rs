//! Host name and address. A new address that nobody confirms from the browser is
//! taken back, so that a typing error does not lock the owner out.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::apply;
use crate::config::{self, Config, Network};
use crate::http::{Request, Response};
use crate::i18n::{t, ta, Msg};

use super::{html, page, redirect, State};

pub const CONFIRM: Duration = Duration::from_secs(90);

/// The configuration before an unconfirmed change; S35apply restores it, too.
fn previous(state: &State) -> PathBuf {
    let mut name = state.config.clone().into_os_string();
    name.push(".previous");
    name.into()
}

/// Whether a change waits for its confirmation.
pub fn pending(state: &State) -> bool {
    previous(state).exists()
}

/// How long the switch of the network takes after apply ended.
const SWITCH: Duration = Duration::from_secs(15);

/// The banner with the button that keeps a change.
pub fn notice(state: &State, csrf: &str) -> String {
    if !pending(state) {
        return String::new();
    }
    let button = html::form("/network/confirm", csrf,
        &format!("<p><button>{}</button></p>", t("k.network.keep")));
    format!("{}{button}", html::message(&Msg::new("k.network.unconfirmed", &[])))
}

fn input(label: &str, name: &str, value: &str) -> String {
    format!(
        "<label>{label} <input name=\"{name}\" value=\"{}\"></label>\n",
        html::escape(value)
    )
}

fn form(state: &State, csrf: &str, message: &str) -> Response {
    let config = match apply::load(&state.config) {
        Ok(config) => config,
        Err(errors) => {
            let body = html::message(&Msg::join(errors));
            return page(200, &t("k.nav.network"), &body);
        }
    };
    let (dhcp, set) = match &config.network {
        Network::Dhcp { fallback } => (true, fallback),
        Network::Static(address) => (false, address),
    };
    let dns: Vec<String> = set.dns.iter().map(ToString::to_string).collect();
    let option = |value: &str, label: &str, chosen: bool| {
        let selected = if chosen { " selected" } else { "" };
        format!("<option value=\"{value}\"{selected}>{label}</option>")
    };
    let fields = format!(
        "{}<label>{} <select name=\"mode\">{}{}</select></label>\n\
         <p>{}</p>\n\
         {}{}{}<p><button>{}</button></p>",
        input(&t("k.network.hostname"), "hostname", &config.hostname),
        t("k.network.mode"),
        option("dhcp", &t("k.network.dhcp"), dhcp),
        option("static", &t("k.network.static"), !dhcp),
        t("k.network.fallback"),
        input(&t("k.network.address"), "address", &format!("{}/{}", set.address, set.prefix)),
        input(&t("k.network.gateway"), "gateway", &set.gateway.to_string()),
        input(&t("k.network.dns"), "dns", &dns.join(" ")),
        t("k.common.save"),
    );
    let body = format!(
        "{}{}<div class=\"panel\">{}</div>",
        notice(state, csrf),
        message,
        html::form("/network", csrf, &fields)
    );
    page(200, &t("k.nav.network"), &body)
}

/// The configuration with the values of the form, checked like the file.
fn changed(old: &Config, request: &Request) -> Result<Config, Msg> {
    let mut text = String::new();
    let mut add = |key: &str, field: &str| {
        let value = request.field(field).trim();
        if value.chars().any(char::is_control) {
            return Err(Msg::new("k.network.characters", &[key]));
        }
        if !value.is_empty() {
            text.push_str(&format!("{key} = {value}\n"));
        }
        if key == "hostname" {
            text.push_str("[network]\n");
        }
        Ok(())
    };
    for key in ["hostname", "mode", "address", "gateway", "dns"] {
        add(key, key)?;
    }
    let parsed = config::parse(&text)
        .map_err(|errors| Msg::join(errors.into_iter().map(|e| e.message).collect()))?;
    let mut new = old.clone();
    new.hostname = parsed.hostname;
    new.network = parsed.network;
    Ok(new)
}

fn save(state: &mut State, request: &Request, now: Instant) -> Result<bool, Msg> {
    state.idle()?;
    let old = apply::load(&state.config).map_err(Msg::join)?;
    let new = changed(&old, request)?;
    if new == old {
        return Ok(false);
    }
    let address_changes = new.network != old.network;
    if address_changes && !pending(state) {
        let text = fs::read_to_string(&state.config).unwrap_or_default();
        apply::replace_file(&previous(state), 0o644, &text)?;
    }
    state.write(&config::serialize(&new))?;
    if pending(state) {
        state.revert_at = Some(now + CONFIRM);
    } else {
        state.remember()?;
    }
    let system = state.system.clone();
    let work = move || system.apply().map_err(Msg::join);
    match state.applying.start(state.probe_limit, work) {
        Some(outcome) => {
            outcome?;
        }
        None => state.switching = pending(state),
    }
    Ok(address_changes)
}

pub fn submit(state: &mut State, request: &Request, csrf: &str, now: Instant) -> Response {
    match save(state, request, now) {
        Ok(false) => form(state, csrf, &html::message(&Msg::new("k.common.saved", &[]))),
        Ok(true) => {
            let name = apply::load(&state.config).map_or_else(|_| "ts201".into(), |c| c.hostname);
            let link = html::escape(&format!("https://{name}.local/network"));
            let body = format!(
                "<p>{}</p>\n<p><a href=\"{link}\">{link}</a></p>\n{}",
                ta("k.network.applying", &[&CONFIRM.as_secs().to_string()]),
                notice(state, csrf)
            );
            page(200, &t("k.nav.network"), &body)
        }
        Err(message) => form(state, csrf, &html::message(&message)),
    }
}

pub fn show(state: &State, csrf: &str) -> Response {
    form(state, csrf, "")
}

/// POST /network/confirm.
pub fn confirm(state: &mut State) -> Response {
    if pending(state) {
        let _ = fs::remove_file(previous(state));
        state.revert_at = None;
        let _ = state.remember();
    }
    redirect("/network")
}

/// Take an unconfirmed change back once its time is over.
pub fn tick(state: &mut State, now: Instant) {
    // A change still being applied is waited for: the next tick comes soon.
    if state.applying.busy() {
        return;
    }
    if std::mem::take(&mut state.switching) && state.revert_at.is_some() {
        // Apply switches the network in the background, a moment after its end.
        state.revert_at = Some(now + CONFIRM + SWITCH);
    }
    if state.revert_at.is_none_or(|at| now < at) {
        return;
    }
    state.revert_at = None;
    let Ok(text) = fs::read_to_string(previous(state)) else { return };
    if let Err(error) = state.write(&text) {
        eprintln!("cannot take the network settings back: {error}");
        state.revert_at = Some(now + CONFIRM);
        return;
    }
    let _ = fs::remove_file(previous(state));
    let system = state.system.clone();
    let work = move || {
        system.apply().map_err(|errors| {
            let error = Msg::join(errors);
            eprintln!("apply: {error}");
            error
        })
    };
    state.applying.start(state.probe_limit, work);
}
