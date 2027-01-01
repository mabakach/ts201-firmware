//! Disks and volumes. Whatever erases is shown once more, has to be confirmed
//! with a word and runs in the background.

use std::sync::mpsc::{channel, Receiver};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::http::{Request, Response};
use crate::i18n::{self, t, ta, Msg};
use crate::storage::{check_count, Disk, Health, Inventory, Mode, Smart, Volume};

use super::{auth, html, page, redirect, State};

/// How many confirmation pages may be open.
const OFFERS: usize = 16;

/// Something that erases disks.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Create { mode: Mode, disks: Vec<String> },
    Replace { volume: u8, disk: String },
    Destroy { volume: u8 },
}

#[derive(Default)]
pub struct Jobs {
    /// Actions shown for confirmation: token, action, the disks as listed.
    offered: Vec<(String, Action, String)>,
    /// A question to the disks that is still unanswered.
    probe: Option<Receiver<Result<Snapshot, String>>>,
    /// The same for the pages of single disks, by name: a silent disk does not
    /// hide the others.
    detail: Vec<(String, Receiver<String>)>,
    /// What the disks last said about their health, and when.
    health: Vec<(String, Instant, Smart)>,
    running: Option<JoinHandle<Result<(), String>>>,
    /// What went wrong the last time.
    failure: Option<String>,
}

impl Jobs {
    /// Whether an action is running; keeps the result of a finished one.
    pub fn busy(&mut self) -> bool {
        if self.running.as_ref().is_some_and(JoinHandle::is_finished) {
            self.wait();
        }
        self.running.is_some()
    }

    pub fn wait(&mut self) {
        if let Some(job) = self.running.take() {
            let result = job.join().unwrap_or_else(|_| Err("aborted".into()));
            self.failure = result.err();
        }
    }
}

fn size(bytes: u64) -> String {
    let gigabytes = bytes as f64 / 1e9;
    if gigabytes >= 1000.0 {
        format!("{:.1} TB", gigabytes / 1000.0)
    } else {
        format!("{gigabytes:.0} GB")
    }
}

fn disk_text(disk: &Disk) -> String {
    format!("{}: {}, {}", disk.name, html::escape(&disk.model), size(disk.bytes))
}

fn mode_text(mode: Mode) -> &'static str {
    match mode {
        Mode::Raid1 => "raid1",
        Mode::Raid0 => "raid0",
        Mode::Single => "k.storage.single",
    }
}

fn health_text(health: Health) -> String {
    match health {
        Health::Clean => t("k.storage.clean"),
        Health::Degraded => t("k.storage.degraded"),
        Health::Resync(percent) => ta("k.storage.resync", &[&percent.to_string()]),
        Health::Incomplete => t("k.storage.incomplete"),
    }
}

/// What the disks said.
pub(super) struct Snapshot {
    pub found: Inventory,
    /// Per disk, in the order of found.disks.
    pub health: Vec<Smart>,
    /// Per volume, in the order of found.volumes.
    pub usage: Vec<Option<(String, String, u8)>>,
}

/// How long the start page relies on what a disk said about its health.
const HEALTH_AGE: Duration = Duration::from_secs(15 * 60);
const SILENT: &str = "k.storage.silent";

/// Ask the disks, but not for ever: a dying one blocks its commands for
/// minutes, and every page waits for this one. The question goes on in its own
/// thread; no second one starts while it is unanswered.
pub(super) fn probe(state: &mut State, details: bool) -> Result<Snapshot, Msg> {
    query(state, details, Vec::new())
}

/// For the start page: like the details, but a disk is asked for its health
/// only when the last answer is old, so that a look at it does not wake them.
pub(super) fn glance(state: &mut State, now: Instant) -> Result<Snapshot, Msg> {
    state.jobs.health.retain(|(_, asked, _)| now.saturating_duration_since(*asked) < HEALTH_AGE);
    let known: Vec<(String, Smart)> =
        state.jobs.health.iter().map(|(name, _, health)| (name.clone(), *health)).collect();
    let snapshot = query(state, true, known)?;
    for (disk, health) in snapshot.found.disks.iter().zip(&snapshot.health) {
        if !state.jobs.health.iter().any(|(name, ..)| *name == disk.name) {
            state.jobs.health.push((disk.name.clone(), now, *health));
        }
    }
    Ok(snapshot)
}

/// `known` is not asked again.
fn query(state: &mut State, details: bool, known: Vec<(String, Smart)>) -> Result<Snapshot, Msg> {
    if state.jobs.probe.as_ref().is_some_and(|answer| answer.try_recv().is_err()) {
        return Err(Msg::new(SILENT, &[]));
    }
    let system = state.system.clone();
    let (send, answer) = channel();
    std::thread::spawn(move || {
        let snapshot = system.inventory().map(|found| {
            let mut health = Vec::new();
            let mut usage = Vec::new();
            if details {
                health = found
                    .disks
                    .iter()
                    .map(|disk| match known.iter().find(|(name, _)| *name == disk.name) {
                        Some((_, health)) => *health,
                        None => system.health(&disk.name),
                    })
                    .collect();
                usage = found.volumes.iter().map(|v| system.usage(v.index)).collect();
            }
            Snapshot { found, health, usage }
        });
        let _ = send.send(snapshot);
    });
    match answer.recv_timeout(state.probe_limit) {
        Ok(snapshot) => {
            state.jobs.probe = None;
            snapshot.map_err(Msg::raw)
        }
        Err(_) => {
            state.jobs.probe = Some(answer);
            Err(Msg::new(SILENT, &[]))
        }
    }
}

/// The disk of this name, if there is one.
pub(super) fn find_disk(state: &mut State, name: &str) -> Result<Option<String>, Msg> {
    let found = probe(state, false)?.found;
    Ok(found.disks.iter().find(|d| d.name == name).map(disk_text))
}

/// Ask one disk for all it knows, with the same limit as probe.
pub(super) fn details(state: &mut State, name: &str) -> Result<String, Msg> {
    let silent = || Msg::new(SILENT, &[]);
    if let Some(at) = state.jobs.detail.iter().position(|pending| pending.0 == name) {
        if state.jobs.detail[at].1.try_recv().is_err() {
            return Err(silent());
        }
        state.jobs.detail.remove(at);
    }
    let system = state.system.clone();
    let asked = name.to_string();
    let (send, answer) = channel();
    std::thread::spawn(move || {
        let _ = send.send(system.smart(&asked));
    });
    match answer.recv_timeout(state.probe_limit) {
        Ok(text) => Ok(text),
        Err(_) => {
            state.jobs.detail.push((name.to_string(), answer));
            Err(silent())
        }
    }
}

fn free(found: &Inventory) -> impl Iterator<Item = &Disk> {
    found.disks.iter().filter(|d| d.volume.is_none())
}

fn health_class(health: Health) -> &'static str {
    match health {
        Health::Clean => "ok",
        Health::Degraded | Health::Resync(_) => "warn",
        Health::Incomplete => "bad",
    }
}

/// What the start page says about volumes that are not in order.
pub(super) fn warnings(found: &Inventory) -> String {
    found
        .volumes
        .iter()
        .filter(|v| v.health != Health::Clean)
        .map(|v| {
            let index = v.index.to_string();
            let sentence = match v.health {
                Health::Degraded => ta("k.storage.is_degraded", &[&index]),
                Health::Resync(percent) => ta("k.storage.is_resync", &[&index, &percent.to_string()]),
                _ => ta("k.storage.is_incomplete", &[&index]),
            };
            format!(
                "<div role=\"alert\">{sentence} <a href=\"/storage\">{}</a></div>\n",
                t("k.storage.to_disks")
            )
        })
        .collect()
}

fn volume_part(found: &Inventory, volume: &Volume, usage: Option<&(String, String, u8)>, csrf: &str) -> String {
    let index = volume.index;
    let hidden = format!("<input type=\"hidden\" name=\"volume\" value=\"{index}\">");
    let level = match volume.health {
        // The level of an array that never became a volume says nothing.
        Health::Incomplete => String::new(),
        _ if volume.mode == Mode::Single => format!("{}, ", t(mode_text(volume.mode))),
        _ => format!("{}, ", mode_text(volume.mode)),
    };
    let mut text = format!(
        "<div class=\"panel\">\n<h3>vol{index}</h3>\n<p class=\"state {}\">{level}{}. {}: {}</p>\n",
        health_class(volume.health),
        health_text(volume.health),
        t("k.nav.storage"),
        volume.disks.join(", ")
    );
    if let Some((used, total, percent)) = usage {
        text.push_str(&format!(
            "<meter value=\"{percent}\" min=\"0\" max=\"100\">{percent} %</meter>\n<p class=\"dim\">{}</p>\n",
            ta("k.storage.used", &[used, total])
        ));
    }
    if volume.mode == Mode::Raid1 && volume.health == Health::Degraded {
        let options: String = free(found)
            .map(|d| format!("<option value=\"{}\">{}</option>", d.name, disk_text(d)))
            .collect();
        if !options.is_empty() {
            text.push_str(&html::form("/storage/replace", csrf, &format!(
                "{hidden}<label>{} <select name=\"disk\">{options}</select></label>\
                 <button>{}</button>", t("k.storage.new_disk"), t("k.storage.replace"))));
        }
    }
    text.push_str(&html::form("/storage/destroy", csrf, &format!(
        "{hidden}<button class=\"danger\">{}</button>", t("k.storage.destroy"))));
    text.push_str("</div>\n");
    text
}

fn overview(state: &mut State, csrf: &str, message: Option<Msg>) -> Response {
    let mut body = message.map_or_else(String::new, |m| html::message(&m));
    let title = t("k.nav.storage");
    if state.jobs.busy() {
        body.push_str(&format!("<p>{} <a href=\"/storage\">{}</a></p>\n",
            t("k.storage.running"), t("k.form.reload")));
        return page(200, &title, &body);
    }
    if let Some(failure) = &state.jobs.failure {
        body.push_str(&html::message(&Msg::new("k.storage.failed_last", &[failure])));
    }
    let Snapshot { found, health, usage } = match probe(state, true) {
        Ok(snapshot) => snapshot,
        Err(error) => return page(200, &title, &(body + &html::message(&error))),
    };
    body.push_str(&format!("<h2>{}</h2>\n<div class=\"bays\">\n", t("k.storage.installed")));
    for (disk, health) in found.disks.iter().zip(health) {
        let used = match disk.volume {
            Some(index) => ta("k.storage.member", &[&index.to_string()]),
            None if disk.foreign => t("k.storage.foreign"),
            None => t("k.storage.empty"),
        };
        let (class, health) = match health {
            Smart::Passed => ("ok", "k.storage.smart_ok"),
            Smart::Failed => ("bad", "k.storage.smart_failed"),
            Smart::Unknown => ("dim", "k.storage.smart_unknown"),
        };
        let bay = match () {
            _ if class == "bad" => "bay broken",
            _ if disk.volume.is_none() => "bay free",
            _ => "bay",
        };
        body.push_str(&format!(
            "<div class=\"{bay}\"><p><strong>{}</strong></p><p class=\"dim\">{used}</p>\
             <p class=\"state {class}\">{}</p><p><a href=\"/storage/disk/{}\">{}</a></p></div>\n",
            disk_text(disk),
            t(health),
            disk.name,
            t("k.smart.details")
        ));
    }
    body.push_str(&format!("</div>\n<h2>{}</h2>\n", t("k.storage.volumes")));
    if found.volumes.is_empty() {
        body.push_str(&format!("<p>{}</p>\n", t("k.storage.none")));
    }
    for (volume, used) in found.volumes.iter().zip(&usage) {
        body.push_str(&volume_part(&found, volume, used.as_ref(), csrf));
    }
    let boxes: String = free(&found)
        .map(|d| format!("<label class=\"check\"><input type=\"checkbox\" name=\"disk_{}\"> {}</label>\n", d.name, disk_text(d)))
        .collect();
    if !boxes.is_empty() {
        body.push_str(&format!("<h2>{}</h2>\n<div class=\"panel\">", t("k.storage.new")));
        body.push_str(&html::form("/storage/create", csrf, &format!(
            "<label>{} <select name=\"mode\">\
             <option value=\"raid1\">{}</option>\
             <option value=\"raid0\">{}</option>\
             <option value=\"single\">{}</option></select></label>\n{boxes}\
             <button>{}</button>",
            t("k.storage.kind"), t("k.storage.raid1"), t("k.storage.raid0"), t("k.storage.each"),
            t("k.storage.create"))));
        body.push_str("</div>");
    }
    page(200, &title, &body)
}

pub fn show(state: &mut State, csrf: &str) -> Response {
    overview(state, csrf, None)
}

/// The disks an action erases.
fn erased(action: &Action, found: &Inventory) -> Vec<String> {
    match action {
        Action::Create { disks, .. } => disks.clone(),
        Action::Replace { disk, .. } => vec![disk.clone()],
        Action::Destroy { volume } => found
            .volumes
            .iter()
            .filter(|v| v.index == *volume)
            .flat_map(|v| [&v.disks, &v.failed, &v.stale])
            .flatten()
            .cloned()
            .collect(),
    }
}

fn listing(found: &Inventory, disks: &[String]) -> String {
    found
        .disks
        .iter()
        .filter(|d| disks.contains(&d.name))
        .map(|d| format!("<li>{}</li>\n", disk_text(d)))
        .collect()
}

/// The action of the form.
fn requested(request: &Request, found: &Inventory) -> Result<Action, Msg> {
    let volume = || {
        let text = request.field("volume");
        let volume = found.volumes.iter().find(|v| v.index.to_string() == text);
        volume.map(|v| v.index).ok_or_else(|| Msg::new("k.storage.no_volume", &[]))
    };
    match request.path.as_str() {
        "/storage/create" => {
            let mode = match request.field("mode") {
                "raid1" => Mode::Raid1,
                "raid0" => Mode::Raid0,
                "single" => Mode::Single,
                _ => return Err(Msg::new("k.storage.mode_unknown", &[])),
            };
            let disks: Vec<String> = free(found)
                .filter(|d| !request.field(&format!("disk_{}", d.name)).is_empty())
                .map(|d| d.name.clone())
                .collect();
            check_count(mode, disks.len()).map_err(|_| Msg::new("k.storage.count", &[]))?;
            Ok(Action::Create { mode, disks })
        }
        "/storage/replace" => {
            let volume = volume()?;
            let disk = free(found).find(|d| d.name == request.field("disk"));
            let disk = disk.ok_or_else(|| Msg::new("k.storage.not_free", &[]))?.name.clone();
            Ok(Action::Replace { volume, disk })
        }
        _ => Ok(Action::Destroy { volume: volume()? }),
    }
}

fn confirmation(action: &str, list: &str, token: &str, csrf: &str) -> Response {
    let word = t("k.storage.word");
    let ask = t("k.storage.type_word");
    let fields = format!(
        "<input type=\"hidden\" name=\"once\" value=\"{token}\">\n\
         <label>{} <strong>{word}</strong> <input name=\"confirm\" autocomplete=\"off\" autocapitalize=\"characters\"></label>\n\
         <button class=\"danger full\">{}</button>",
        ask,
        t("k.storage.execute")
    );
    let body = format!(
        "<div class=\"panel\"><p>{}</p>\n<ul>\n{list}</ul>\n{}\
         <p><a href=\"/storage\">{}</a></p></div>",
        t("k.storage.all_lost"),
        html::form(action, csrf, &fields),
        t("k.common.cancel")
    );
    page(200, &t("k.storage.really"), &body)
}

fn conflict(key: &str) -> Response {
    let body = format!("{}<p><a href=\"/storage\">{}</a></p>",
        html::message(&Msg::new(key, &[])), t("k.storage.to_disks"));
    page(409, &t("k.nav.storage"), &body)
}

fn start(state: &mut State, action: Action) -> Response {
    let system = state.system.clone();
    state.jobs.failure = None;
    // Every page shown before this speaks of the disks as they were.
    state.jobs.offered.clear();
    state.jobs.running = Some(std::thread::spawn(move || {
        let result = system.storage(&action);
        // Also after a failure: a volume may be gone or new, and the shares follow.
        let applied = system.apply().map_err(|errors| Msg::join(errors).to_string());
        result.and(applied.map(|_| ()))
    }));
    redirect("/storage")
}

/// POST /storage/create, /storage/replace, /storage/destroy.
pub fn submit(state: &mut State, request: &Request, csrf: &str) -> Response {
    if state.jobs.busy() {
        return conflict("k.storage.already");
    }
    let token = request.field("once");
    let found = match probe(state, false) {
        Ok(snapshot) => snapshot.found,
        Err(error) => return overview(state, csrf, Some(error)),
    };
    if token.is_empty() {
        return match requested(request, &found) {
            Ok(action) => {
                let token = auth::random();
                if state.jobs.offered.len() >= OFFERS {
                    state.jobs.offered.remove(0);
                }
                let list = listing(&found, &erased(&action, &found));
                let response = confirmation(&request.path, &list, &token, csrf);
                state.jobs.offered.push((token, action, list));
                response
            }
            Err(message) => overview(state, csrf, Some(message)),
        };
    }
    let Some(position) = state.jobs.offered.iter().position(|offer| offer.0 == token) else {
        return conflict("k.storage.expired");
    };
    // The page may have been shown in another language than this request asks for.
    let typed = request.field("confirm");
    if !i18n::LANGUAGES.iter().any(|(code, _)| typed == i18n::text(code, "k.storage.word")) {
        return overview(state, csrf, Some(Msg::new("k.storage.unconfirmed", &[])));
    }
    let (_, action, shown) = state.jobs.offered.remove(position);
    if listing(&found, &erased(&action, &found)) != shown {
        return conflict("k.storage.changed");
    }
    start(state, action)
}
