//! Users of the file shares and the shares.

use crate::apply;
use crate::config::{valid_name, Config, Share, User};
use crate::http::{Request, Response};
use crate::i18n::{t, Msg};

use super::{auth, html, network, page, State};

/// Change the file and make the system follow. Returns the warnings of apply.
pub fn change(
    state: &mut State,
    edit: impl FnOnce(&mut Config) -> Result<(), Msg>,
) -> Result<Vec<Msg>, Msg> {
    // Taking the network change back would take this one with it.
    if network::pending(state) {
        return Err(Msg::new("k.network.confirm_first", &[]));
    }
    state.idle()?;
    let mut config = apply::load(&state.config).map_err(Msg::join)?;
    edit(&mut config)?;
    state.save(&config)?;
    state.remember()?;
    state.system.apply().map_err(Msg::join)
}

/// The names go into section headers: nothing else may pass.
fn checked(name: &str) -> Result<String, Msg> {
    if valid_name(name) {
        return Ok(name.into());
    }
    Err(Msg::new("k.user.name_rule", &[]))
}

fn notices(result: Result<Vec<Msg>, Msg>) -> String {
    match result {
        Ok(warnings) => {
            let list: String = warnings.iter().map(|w| format!("<li>{}</li>", w.html())).collect();
            format!("<p>{}</p>\n<ul>{list}</ul>\n", t("k.common.saved"))
        }
        Err(message) => html::message(&message),
    }
}

fn password_fields() -> String {
    format!(
        "<label>{} <input type=\"password\" name=\"password\" autocomplete=\"new-password\" required></label>\n\
         <label>{} <input type=\"password\" name=\"repeat\" autocomplete=\"new-password\" required></label>\n",
        t("k.common.password"), t("k.common.repeat"))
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
            "<h2>{name}</h2>\n<div class=\"panel\">{}{}</div>",
            html::form("/users/password", csrf, &format!(
                "{}{}<button>{}</button>", hidden(&user.name), password_fields(), t("k.user.set_password"))),
            html::form("/users/delete", csrf, &format!(
                "{}<button class=\"danger\">{}</button>", hidden(&user.name), t("k.user.delete"))),
        ));
    }
    body.push_str(&format!("<h2>{}</h2>\n<div class=\"panel\">", t("k.user.new")));
    body.push_str(&html::form("/users/add", csrf, &format!(
        "<label>{} <input name=\"name\" required></label>\n{}<button>{}</button>",
        t("k.common.name"), password_fields(), t("k.user.create"))));
    body.push_str("</div>");
    page(200, &t("k.nav.users"), &body)
}

fn new_password(request: &Request) -> Result<&str, Msg> {
    let password = request.field("password");
    match auth::unfit(password, request.field("repeat")) {
        Some(reason) => Err(reason),
        None => Ok(password),
    }
}

fn add(state: &mut State, request: &Request) -> Result<Vec<Msg>, Msg> {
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

fn password(state: &mut State, request: &Request) -> Result<Vec<Msg>, Msg> {
    state.idle()?;
    let name = request.field("name");
    let config = apply::load(&state.config).map_err(Msg::join)?;
    if !config.users.iter().any(|u| u.name == name) {
        return Err(Msg::new("k.user.unknown", &[]));
    }
    state.system.set_password(name, new_password(request)?)?;
    Ok(Vec::new())
}

fn delete_user(state: &mut State, request: &Request) -> Result<Vec<Msg>, Msg> {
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
        None => format!("<label>{} <input name=\"name\" required></label>\n", t("k.common.name")),
    };
    let select = |field: &str, label: &str, choices: &[(&str, String)], chosen: &str| {
        let options: String = choices
            .iter()
            .map(|(value, text)| {
                let selected = if *value == chosen { " selected" } else { "" };
                format!("<option value=\"{value}\"{selected}>{text}</option>")
            })
            .collect();
        format!("<label>{label} <select name=\"{field}\">{options}</select></label>\n")
    };
    let volume = share.map_or(1, |s| s.volume).to_string();
    let volumes = [("1", "vol1".into()), ("2", "vol2".into())];
    let mut fields = name + &select("volume", &t("k.share.volume"), &volumes, &volume);
    for user in &config.users {
        let access = match share {
            Some(s) if s.rw.contains(&user.name) => "rw",
            Some(s) if s.ro.contains(&user.name) => "ro",
            _ => "-",
        };
        let choices = [("-", t("k.share.none")), ("ro", t("k.share.read")), ("rw", t("k.share.write"))];
        fields.push_str(&select(
            &format!("user_{}", html::escape(&user.name)), &html::escape(&user.name), &choices, access));
    }
    fields.push_str(&format!("<button>{}</button>", t("k.common.save")));
    html::form("/shares/save", csrf, &fields)
}

pub fn shares(state: &State, csrf: &str, notice: &str) -> Response {
    let mut body = notice.to_string();
    if let Ok(config) = apply::load(&state.config) {
        for share in &config.shares {
            body.push_str(&format!(
                "<h2>{}</h2>\n<div class=\"panel\">{}{}</div>",
                html::escape(&share.name),
                share_form(&config, Some(share), csrf),
                html::form("/shares/delete", csrf, &format!(
                    "{}<button class=\"danger\">{}</button> {}",
                    hidden(&share.name), t("k.share.delete"), t("k.share.files_stay"))),
            ));
        }
        body.push_str(&format!("<h2>{}</h2>\n<div class=\"panel\">", t("k.share.new")));
        body.push_str(&share_form(&config, None, csrf));
        body.push_str("</div>");
    }
    page(200, &t("k.nav.shares"), &body)
}

fn save_share(state: &mut State, request: &Request) -> Result<Vec<Msg>, Msg> {
    let name = checked(request.field("name"))?;
    let volume = match request.field("volume") {
        "1" => 1,
        "2" => 2,
        _ => return Err(Msg::new("k.share.volume_rule", &[])),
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
