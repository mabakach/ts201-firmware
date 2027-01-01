//! Users and groups of the file shares, and the shares.

use crate::apply;
use crate::config::{valid_name, Config, Group, Share, User};
use crate::http::{Request, Response};
use crate::i18n::{t, ta, Msg};

use super::{auth, html, network, page, State};

/// Change the file and make the system follow. Returns the warnings of apply,
/// none if that takes longer than a page waits.
pub fn change(
    state: &mut State,
    edit: impl FnOnce(&mut Config) -> Result<(), Msg>,
) -> Result<Vec<Msg>, Msg> {
    change_then(state, edit, |_| Ok(()))
}

/// `then` needs what apply made, an account for example.
fn change_then(
    state: &mut State,
    edit: impl FnOnce(&mut Config) -> Result<(), Msg>,
    then: impl FnOnce(&dyn super::System) -> Result<(), Msg> + Send + 'static,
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
    let system = state.system.clone();
    let work = move || {
        let warnings = system.apply().map_err(Msg::join)?;
        then(system.as_ref())?;
        Ok(warnings)
    };
    state.applying.start(state.probe_limit, work).unwrap_or_else(|| Ok(Vec::new()))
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

fn missing() -> Response {
    page(404, &t("k.common.not_found"), &format!("<p><a href=\"/\">{}</a></p>", t("k.common.home")))
}

/// The buttons of one row: change it on its own page, or delete it after a
/// question.
fn actions(edit: &str, edit_label: &str, delete: &str, name: &str, csrf: &str) -> String {
    format!(
        "<td class=\"actions\"><a class=\"button quiet\" href=\"{edit}/{}\">{edit_label}</a>{}</td>",
        html::escape(name),
        html::form(delete, csrf,
            &format!("{}<button class=\"danger\">{}</button>", hidden(name), t("k.common.delete")))
    )
}

fn table(columns: &[&str], rows: &str) -> String {
    let head: String = columns.iter().map(|key| format!("<th>{}</th>", t(key))).collect();
    format!("<table>\n<thead><tr>{head}<th></th></tr></thead>\n<tbody>\n{rows}</tbody>\n</table>\n")
}

fn cell(column: &str, content: &str) -> String {
    format!("<td data-label=\"{}\">{content}</td>", t(column))
}

fn new_button(path: &str, label: &str) -> String {
    format!("<p><a class=\"button\" href=\"{path}\">{}</a></p>\n", t(label))
}

/// A page with one form, and the way back to the list.
fn form_page(title: &str, notice: &str, form: &str, list: &str) -> Response {
    let body = format!(
        "{notice}<div class=\"panel\">{form}</div>\n<p><a href=\"{list}\">{}</a></p>",
        t("k.common.back")
    );
    page(200, title, &body)
}

pub fn users(state: &State, csrf: &str, notice: &str) -> Response {
    let mut body = notice.to_string();
    if let Ok(config) = apply::load(&state.config) {
        let rows: String = config
            .users
            .iter()
            .map(|user| {
                format!(
                    "<tr>{}{}</tr>\n",
                    cell("k.common.name", &html::escape(&user.name)),
                    actions("/users/edit", &t("k.user.set_password"), "/users/delete", &user.name, csrf)
                )
            })
            .collect();
        body.push_str(&table(&["k.common.name"], &rows));
        body.push_str(&new_button("/users/new", "k.user.new"));
        body.push_str(&format!("<h2>{}</h2>\n", t("k.group.title")));
        let rows: String = config
            .groups
            .iter()
            .map(|group| {
                format!(
                    "<tr>{}{}{}</tr>\n",
                    cell("k.common.name", &html::escape(&group.name)),
                    cell("k.group.members", &html::escape(&group.members.join(", "))),
                    actions("/groups/edit", &t("k.common.edit"), "/groups/delete", &group.name, csrf)
                )
            })
            .collect();
        body.push_str(&table(&["k.common.name", "k.group.members"], &rows));
        body.push_str(&new_button("/groups/new", "k.group.new"));
    }
    page(200, &t("k.nav.users"), &body)
}

pub fn new_user(csrf: &str, notice: &str) -> Response {
    let form = html::form("/users/add", csrf, &format!(
        "<label>{} <input name=\"name\" autocapitalize=\"none\" required></label>\n{}<button>{}</button>",
        t("k.common.name"), password_fields(), t("k.user.create")));
    form_page(&t("k.user.new"), notice, &form, "/users")
}

pub fn edit_user(state: &State, name: &str, csrf: &str, notice: &str) -> Response {
    let known = apply::load(&state.config).is_ok_and(|c| c.users.iter().any(|u| u.name == name));
    if !known {
        return missing();
    }
    let form = html::form("/users/password", csrf, &format!(
        "{}{}<button>{}</button>", hidden(name), password_fields(), t("k.user.set_password")));
    form_page(&ta("k.user.titled", &[name]), notice, &form, "/users")
}

/// The question before something is deleted; `path` takes the answer.
fn ask(path: &str, question: String, name: &str, csrf: &str, list: &str) -> Response {
    let form = html::form(path, csrf, &format!(
        "{}<input type=\"hidden\" name=\"sure\" value=\"yes\"><button class=\"danger full\">{}</button>",
        hidden(name), t("k.common.delete")));
    let body = format!("<p>{question}</p>\n{form}<p><a href=\"{list}\">{}</a></p>", t("k.common.cancel"));
    page(200, &t("k.common.confirm"), &body)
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
    let password = new_password(request)?.to_string();
    let user = name.clone();
    change_then(state, |config| {
        let uid = (1000..).find(|uid| config.users.iter().all(|u| u.uid != *uid)).expect("a free uid");
        config.users.push(User { name: name.clone(), uid });
        Ok(())
    },
    // After apply: the account has to exist.
    move |system| system.set_password(&user, &password).map_err(Msg::raw))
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
        for group in &mut config.groups {
            group.members.retain(|u| u != name);
        }
        for share in &mut config.shares {
            share.rw.retain(|u| u != name);
            share.ro.retain(|u| u != name);
        }
        Ok(())
    })
}

pub fn submit_user(state: &mut State, request: &Request, csrf: &str) -> Response {
    let name = request.field("name");
    match request.path.as_str() {
        "/users/add" => match add(state, request) {
            Err(error) => new_user(csrf, &html::message(&error)),
            done => users(state, csrf, &notices(done)),
        },
        "/users/password" => match password(state, request) {
            // An unknown name has no page of its own to show the reason on.
            Err(error) => {
                let notice = html::message(&error);
                let response = edit_user(state, name, csrf, &notice);
                if response.status == 404 { users(state, csrf, &notice) } else { response }
            }
            done => users(state, csrf, &notices(done)),
        },
        _ if request.field("sure") != "yes" => {
            ask("/users/delete", ta("k.user.ask_delete", &[name]), name, csrf, "/users")
        }
        _ => {
            let done = delete_user(state, request);
            users(state, csrf, &notices(done))
        }
    }
}

fn group_form(config: &Config, group: Option<&Group>, csrf: &str) -> String {
    let mut fields = match group {
        Some(group) => hidden(&group.name),
        // "new" keeps the form of a new group from replacing an old one.
        None => format!(
            "<input type=\"hidden\" name=\"new\" value=\"yes\">\n\
             <label>{} <input name=\"name\" autocapitalize=\"none\" required></label>\n",
            t("k.common.name")
        ),
    };
    for user in &config.users {
        let name = html::escape(&user.name);
        let checked = if group.is_some_and(|g| g.members.contains(&user.name)) { " checked" } else { "" };
        fields.push_str(&format!(
            "<label class=\"check\"><input type=\"checkbox\" name=\"member_{name}\"{checked}> {name}</label>\n"));
    }
    fields.push_str(&format!("<button>{}</button>", t("k.common.save")));
    html::form("/groups/save", csrf, &fields)
}

/// The form of a new group, or of the one of this name.
pub fn edit_group(state: &State, name: Option<&str>, csrf: &str, notice: &str) -> Response {
    let config = match apply::load(&state.config) {
        Ok(config) => config,
        Err(errors) => return users(state, csrf, &html::message(&Msg::join(errors))),
    };
    match name {
        None => form_page(&t("k.group.new"), notice, &group_form(&config, None, csrf), "/users"),
        Some(name) => match config.groups.iter().find(|g| g.name == name) {
            Some(group) => form_page(&ta("k.group.titled", &[name]), notice,
                                     &group_form(&config, Some(group), csrf), "/users"),
            None => missing(),
        },
    }
}

fn save_group(state: &mut State, request: &Request) -> Result<Vec<Msg>, Msg> {
    let name = checked(request.field("name"))?;
    let new = request.field("new") == "yes";
    change(state, |config| {
        let members = config
            .users
            .iter()
            .filter(|u| !request.field(&format!("member_{}", u.name)).is_empty())
            .map(|u| u.name.clone())
            .collect();
        let group = Group { name: name.clone(), members };
        match config.groups.iter_mut().find(|g| g.name == name) {
            Some(_) if new => return Err(Msg::new("k.config.group_twice", &[&name])),
            Some(existing) => *existing = group,
            None => config.groups.push(group),
        }
        Ok(())
    })
}

pub fn submit_group(state: &mut State, request: &Request, csrf: &str) -> Response {
    let name = request.field("name");
    if request.path == "/groups/save" {
        return match save_group(state, request) {
            Err(error) => {
                let edited = (request.field("new") != "yes").then_some(name);
                edit_group(state, edited, csrf, &html::message(&error))
            }
            done => users(state, csrf, &notices(done)),
        };
    }
    if request.field("sure") != "yes" {
        return ask("/groups/delete", ta("k.group.ask_delete", &[name]), name, csrf, "/users");
    }
    let member = format!("@{name}");
    let done = change(state, |config| {
        config.groups.retain(|g| g.name != name);
        for share in &mut config.shares {
            share.rw.retain(|u| *u != member);
            share.ro.retain(|u| *u != member);
        }
        Ok(())
    });
    users(state, csrf, &notices(done))
}

fn share_form(config: &Config, share: Option<&Share>, csrf: &str) -> String {
    let name = match share {
        Some(share) => hidden(&share.name),
        None => format!("<label>{} <input name=\"name\" autocapitalize=\"none\" required></label>\n", t("k.common.name")),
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
    let users = config.users.iter().map(|u| (format!("user_{}", u.name), u.name.clone()));
    let groups = config.groups.iter().map(|g| (format!("group_{}", g.name), format!("@{}", g.name)));
    for (field, name) in users.chain(groups) {
        let access = match share {
            Some(s) if s.rw.contains(&name) => "rw",
            Some(s) if s.ro.contains(&name) => "ro",
            _ => "-",
        };
        let choices = [("-", t("k.share.none")), ("ro", t("k.share.read")), ("rw", t("k.share.write"))];
        // What a group adds to this, which the choice here cannot take away.
        let mut label = html::escape(&name);
        for group in config.groups.iter().filter(|g| g.members.contains(&name)) {
            let through = format!("@{}", group.name);
            let right = match share {
                Some(s) if s.rw.contains(&through) => "k.share.write",
                Some(s) if s.ro.contains(&through) => "k.share.read",
                _ => continue,
            };
            let via = ta("k.share.via", &[&group.name]);
            label.push_str(&format!(" <small>({via}: {})</small>", t(right)));
        }
        fields.push_str(&select(&html::escape(&field), &label, &choices, access));
    }
    fields.push_str(&format!("<button>{}</button>", t("k.common.save")));
    html::form("/shares/save", csrf, &fields)
}

/// Who may do what, in words.
fn rights(config: &Config, share: &Share) -> String {
    // A group is shown with the users it stands for.
    let shown = |name: &String| match name.strip_prefix('@') {
        Some(_) => format!("{name} ({})", config.members(std::slice::from_ref(name)).join(", ")),
        None => name.clone(),
    };
    let parts: Vec<String> = [("k.share.write", &share.rw), ("k.share.read", &share.ro)]
        .iter()
        .filter(|(_, names)| !names.is_empty())
        .map(|(key, names)| format!("{}: {}", t(key), html::escape(&names.iter().map(shown).collect::<Vec<_>>().join(", "))))
        .collect();
    if parts.is_empty() {
        return t("k.share.nobody");
    }
    parts.join("<br>")
}

pub fn shares(state: &State, csrf: &str, notice: &str) -> Response {
    let mut body = notice.to_string();
    if let Ok(config) = apply::load(&state.config) {
        let rows: String = config
            .shares
            .iter()
            .map(|share| {
                format!(
                    "<tr>{}{}{}{}</tr>\n",
                    cell("k.common.name", &html::escape(&share.name)),
                    cell("k.share.volume", &format!("vol{}", share.volume)),
                    cell("k.share.rights", &rights(&config, share)),
                    actions("/shares/edit", &t("k.common.edit"), "/shares/delete", &share.name, csrf)
                )
            })
            .collect();
        body.push_str(&table(&["k.common.name", "k.share.volume", "k.share.rights"], &rows));
        body.push_str(&new_button("/shares/new", "k.share.new"));
    }
    page(200, &t("k.nav.shares"), &body)
}

/// The form of a new share, or of the one of this name.
pub fn edit_share(state: &State, name: Option<&str>, csrf: &str, notice: &str) -> Response {
    let config = match apply::load(&state.config) {
        Ok(config) => config,
        Err(errors) => return shares(state, csrf, &html::message(&Msg::join(errors))),
    };
    match name {
        None => form_page(&t("k.share.new"), notice, &share_form(&config, None, csrf), "/shares"),
        Some(name) => match config.shares.iter().find(|s| s.name == name) {
            Some(share) => form_page(&ta("k.share.titled", &[name]), notice,
                                     &share_form(&config, Some(share), csrf), "/shares"),
            None => missing(),
        },
    }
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
            let users = config.users.iter().map(|u| (format!("user_{}", u.name), u.name.clone()));
            let groups =
                config.groups.iter().map(|g| (format!("group_{}", g.name), format!("@{}", g.name)));
            users
                .chain(groups)
                .filter(|(field, _)| request.field(field) == access)
                .map(|(_, name)| name)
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
    let name = request.field("name");
    if request.path == "/shares/save" {
        return match save_share(state, request) {
            Err(error) => {
                let existing = apply::load(&state.config)
                    .is_ok_and(|c| c.shares.iter().any(|s| s.name == name));
                edit_share(state, existing.then_some(name), csrf, &html::message(&error))
            }
            done => shares(state, csrf, &notices(done)),
        };
    }
    if request.field("sure") != "yes" {
        return ask("/shares/delete", ta("k.share.ask_delete", &[name]), name, csrf, "/shares");
    }
    let done = change(state, |config| {
        config.shares.retain(|s| s.name != name);
        Ok(())
    });
    shares(state, csrf, &notices(done))
}
