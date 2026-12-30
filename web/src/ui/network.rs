//! Host name and address. A new address that nobody confirms from the browser is
//! taken back, so that a typing error does not lock the owner out.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::apply;
use crate::config::{self, Config, Network};
use crate::http::{Request, Response};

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

/// The banner with the button that keeps a change.
pub fn notice(state: &State, csrf: &str) -> String {
    if !pending(state) {
        return String::new();
    }
    let button = html::form("/network/confirm", csrf, "<p><button>Behalten</button></p>");
    format!(
        "{}{button}",
        html::message("Die neuen Netzeinstellungen sind noch nicht bestätigt und werden sonst zurückgenommen.")
    )
}

fn input(label: &str, name: &str, value: &str) -> String {
    format!(
        "<p><label>{label}<br><input name=\"{name}\" value=\"{}\"></label></p>\n",
        html::escape(value)
    )
}

fn form(state: &State, csrf: &str, message: &str) -> Response {
    let config = match apply::load(&state.config) {
        Ok(config) => config,
        Err(errors) => {
            let body = html::message(&errors.join("; "));
            return page(200, "Netzwerk", &body);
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
        "{}<p><label>Adresse beziehen<br><select name=\"mode\">{}{}</select></label></p>\n\
         <p>Bei DHCP sind die folgenden Werte der Rückfall, solange kein DHCP-Server antwortet.</p>\n\
         {}{}{}<p><button>Speichern</button></p>",
        input("Name im Netz", "hostname", &config.hostname),
        option("dhcp", "automatisch (DHCP)", dhcp),
        option("static", "fest", !dhcp),
        input("Adresse mit Präfix, z. B. 192.168.1.50/24", "address", &format!("{}/{}", set.address, set.prefix)),
        input("Gateway", "gateway", &set.gateway.to_string()),
        input("DNS-Server, mit Leerzeichen getrennt", "dns", &dns.join(" ")),
    );
    let body = format!(
        "{}{}{}<p><a href=\"/\">Zur Startseite</a></p>",
        notice(state, csrf),
        html::message(message),
        html::form("/network", csrf, &fields)
    );
    page(200, "Netzwerk", &body)
}

/// The configuration with the values of the form, checked like the file.
fn changed(old: &Config, request: &Request) -> Result<Config, String> {
    let mut text = String::new();
    let mut add = |key: &str, field: &str| {
        let value = request.field(field).trim();
        if value.chars().any(char::is_control) {
            return Err(format!("{key}: unerlaubte Zeichen"));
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
    let parsed = config::parse(&text).map_err(|errors| {
        errors.iter().map(|e| e.message.clone()).collect::<Vec<_>>().join("; ")
    })?;
    let mut new = old.clone();
    new.hostname = parsed.hostname;
    new.network = parsed.network;
    Ok(new)
}

fn save(state: &mut State, request: &Request, now: Instant) -> Result<bool, String> {
    state.idle()?;
    let old = apply::load(&state.config).map_err(|errors| errors.join("; "))?;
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
    state.system.apply().map_err(|errors| errors.join("; "))?;
    Ok(address_changes)
}

pub fn submit(state: &mut State, request: &Request, csrf: &str, now: Instant) -> Response {
    match save(state, request, now) {
        Ok(false) => form(state, csrf, "Gespeichert."),
        Ok(true) => {
            let name = apply::load(&state.config).map_or_else(|_| "ts201".into(), |c| c.hostname);
            let link = html::escape(&format!("https://{name}.local/network"));
            let body = format!(
                "<p>Die Einstellungen werden angewendet. Öffne innert {} Sekunden die neue Adresse, \
                 melde dich an und bestätige. Sonst gilt wieder die vorige.</p>\n\
                 <p><a href=\"{link}\">{link}</a></p>\n{}",
                CONFIRM.as_secs(),
                notice(state, csrf)
            );
            page(200, "Netzwerk", &body)
        }
        Err(message) => form(state, csrf, &message),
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
    if let Err(errors) = state.system.apply() {
        eprintln!("apply: {}", errors.join("; "));
    }
}
