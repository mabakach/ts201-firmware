//! Users of the file shares and the shares.

use crate::apply;
use crate::config::{valid_name, Config, Share, User};
use crate::http::{Request, Response};

use super::{auth, html, network, page, State};

/// Change the file and make the system follow. Returns the warnings of apply.
pub fn change(
    state: &mut State,
    edit: impl FnOnce(&mut Config) -> Result<(), String>,
) -> Result<Vec<String>, String> {
    // Taking the network change back would take this one with it.
    if network::pending(state) {
        return Err("Zuerst die neuen Netzeinstellungen bestätigen oder abwarten.".into());
    }
    // A volume is just coming or going; its end applies the configuration.
    if state.jobs.busy() {
        return Err("Zuerst den laufenden Vorgang auf den Platten abwarten.".into());
    }
    let mut config = apply::load(&state.config).map_err(|errors| errors.join("; "))?;
    edit(&mut config)?;
    state.save(&config)?;
    state.remember()?;
    state.system.apply().map_err(|errors| errors.join("; "))
}

/// The names go into section headers: nothing else may pass.
fn checked(name: &str) -> Result<String, String> {
    if valid_name(name) {
        return Ok(name.into());
    }
    Err("Name: Kleinbuchstabe, dann Kleinbuchstaben, Ziffern, _ oder -, höchstens 32.".into())
}

fn notices(result: Result<Vec<String>, String>) -> String {
    match result {
        Ok(warnings) => {
            let list: String = warnings.iter().map(|w| format!("<li>{}</li>", html::escape(w))).collect();
            format!("<p>Gespeichert.</p>\n<ul>{list}</ul>\n")
        }
        Err(message) => html::message(&message),
    }
}

fn password_fields() -> &'static str {
    "<label>Passwort <input type=\"password\" name=\"password\" autocomplete=\"new-password\" required></label>\n\
     <label>Wiederholen <input type=\"password\" name=\"repeat\" autocomplete=\"new-password\" required></label>\n"
}

fn hidden(name: &str) -> String {
    format!("<input type=\"hidden\" name=\"name\" value=\"{}\">\n", html::escape(name))
}

pub fn users(state: &State, csrf: &str, notice: &str) -> Response {
    let mut body = notice.to_string();
    let config = apply::load(&state.config);
    for user in config.iter().flat_map(|c| &c.users) {
        let name = html::escape(&user.name);
        body.push_str(&format!(
            "<h2>{name}</h2>\n{}{}",
            html::form("/users/password", csrf, &format!(
                "{}{}<button>Passwort setzen</button>", hidden(&user.name), password_fields())),
            html::form("/users/delete", csrf, &format!(
                "{}<button>Benutzer löschen</button>", hidden(&user.name))),
        ));
    }
    body.push_str("<h2>Neuer Benutzer</h2>\n");
    body.push_str(&html::form("/users/add", csrf, &format!(
        "<label>Name <input name=\"name\" required></label>\n{}<button>Anlegen</button>",
        password_fields())));
    body.push_str("<p><a href=\"/\">Zur Startseite</a></p>");
    page(200, "Benutzer", &body)
}

fn new_password(request: &Request) -> Result<&str, String> {
    let password = request.field("password");
    match auth::unfit(password, request.field("repeat")) {
        Some(reason) => Err(reason.into()),
        None => Ok(password),
    }
}

fn add(state: &mut State, request: &Request) -> Result<Vec<String>, String> {
    let name = checked(request.field("name"))?;
    let password = new_password(request)?;
    let warnings = change(state, |config| {
        let uid = (1000..).find(|uid| config.users.iter().all(|u| u.uid != *uid)).expect("a free uid");
        config.users.push(User { name: name.clone(), uid });
        Ok(())
    })?;
    // After apply: the account has to exist.
    state.system.set_password(&name, password)?;
    Ok(warnings)
}

fn password(state: &mut State, request: &Request) -> Result<Vec<String>, String> {
    let name = request.field("name");
    let config = apply::load(&state.config).map_err(|errors| errors.join("; "))?;
    if !config.users.iter().any(|u| u.name == name) {
        return Err("Diesen Benutzer gibt es nicht.".into());
    }
    state.system.set_password(name, new_password(request)?)?;
    Ok(Vec::new())
}

fn delete_user(state: &mut State, request: &Request) -> Result<Vec<String>, String> {
    let name = request.field("name");
    change(state, |config| {
        config.users.retain(|u| u.name != name);
        for share in &mut config.shares {
            share.rw.retain(|u| u != name);
            share.ro.retain(|u| u != name);
        }
        Ok(())
    })
}

pub fn submit_user(state: &mut State, request: &Request, csrf: &str) -> Response {
    let result = match request.path.as_str() {
        "/users/add" => add(state, request),
        "/users/password" => password(state, request),
        _ => delete_user(state, request),
    };
    users(state, csrf, &notices(result))
}

fn share_form(config: &Config, share: Option<&Share>, csrf: &str) -> String {
    let name = match share {
        Some(share) => hidden(&share.name),
        None => "<label>Name <input name=\"name\" required></label>\n".into(),
    };
    let select = |field: &str, label: &str, choices: &[(&str, &str)], chosen: &str| {
        let options: String = choices
            .iter()
            .map(|(value, text)| {
                let selected = if *value == chosen { " selected" } else { "" };
                format!("<option value=\"{value}\"{selected}>{text}</option>")
            })
            .collect();
        format!("<p><label>{label} <select name=\"{field}\">{options}</select></label></p>\n")
    };
    let volume = share.map_or(1, |s| s.volume).to_string();
    let mut fields = name + &select("volume", "Volume", &[("1", "vol1"), ("2", "vol2")], &volume);
    for user in &config.users {
        let access = match share {
            Some(s) if s.rw.contains(&user.name) => "rw",
            Some(s) if s.ro.contains(&user.name) => "ro",
            _ => "-",
        };
        let choices = [("-", "kein Zugriff"), ("ro", "lesen"), ("rw", "lesen und schreiben")];
        fields.push_str(&select(
            &format!("user_{}", html::escape(&user.name)), &html::escape(&user.name), &choices, access));
    }
    fields.push_str("<button>Speichern</button>");
    html::form("/shares/save", csrf, &fields)
}

pub fn shares(state: &State, csrf: &str, notice: &str) -> Response {
    let mut body = notice.to_string();
    if let Ok(config) = apply::load(&state.config) {
        for share in &config.shares {
            body.push_str(&format!(
                "<h2>{}</h2>\n{}{}",
                html::escape(&share.name),
                share_form(&config, Some(share), csrf),
                html::form("/shares/delete", csrf, &format!(
                    "{}<button>Freigabe löschen</button> (die Dateien bleiben)", hidden(&share.name))),
            ));
        }
        body.push_str("<h2>Neue Freigabe</h2>\n");
        body.push_str(&share_form(&config, None, csrf));
    }
    body.push_str("<p><a href=\"/\">Zur Startseite</a></p>");
    page(200, "Freigaben", &body)
}

fn save_share(state: &mut State, request: &Request) -> Result<Vec<String>, String> {
    let name = checked(request.field("name"))?;
    let volume = match request.field("volume") {
        "1" => 1,
        "2" => 2,
        _ => return Err("Volume: 1 oder 2.".into()),
    };
    change(state, |config| {
        let users = |access: &str| {
            config
                .users
                .iter()
                .filter(|u| request.field(&format!("user_{}", u.name)) == access)
                .map(|u| u.name.clone())
                .collect()
        };
        let share = Share { name: name.clone(), volume, rw: users("rw"), ro: users("ro") };
        match config.shares.iter_mut().find(|s| s.name == name) {
            Some(existing) => *existing = share,
            None => config.shares.push(share),
        }
        Ok(())
    })
}

pub fn submit_share(state: &mut State, request: &Request, csrf: &str) -> Response {
    let result = if request.path == "/shares/save" {
        save_share(state, request)
    } else {
        let name = request.field("name");
        change(state, |config| {
            config.shares.retain(|s| s.name != name);
            Ok(())
        })
    };
    shares(state, csrf, &notices(result))
}
