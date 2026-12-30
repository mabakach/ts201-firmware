//! Disks and volumes. Whatever erases is shown once more, has to be confirmed
//! with a word and runs in the background.

use std::sync::mpsc::{channel, Receiver};
use std::thread::JoinHandle;

use crate::http::{Request, Response};
use crate::storage::{check_count, Disk, Health, Inventory, Mode, Smart, Volume};

use super::{auth, html, page, redirect, State};

const WORD: &str = "LÖSCHEN";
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
            let result = job.join().unwrap_or_else(|_| Err("abgebrochen".into()));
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
        Mode::Single => "einzeln",
    }
}

fn health_text(health: Health) -> String {
    match health {
        Health::Clean => "in Ordnung".into(),
        Health::Degraded => "eingeschränkt".into(),
        Health::Resync(percent) => format!("Abgleich {percent} %"),
        Health::Incomplete => "unvollständig".into(),
    }
}

/// What the disks said.
struct Snapshot {
    found: Inventory,
    /// Per disk, in the order of found.disks.
    health: Vec<Smart>,
    /// Per volume, in the order of found.volumes.
    usage: Vec<Option<String>>,
}

const SILENT: &str = "Die Platten antworten nicht. Später neu laden.";

/// Ask the disks, but not for ever: a dying one blocks its commands for
/// minutes, and every page waits for this one. The question goes on in its own
/// thread; no second one starts while it is unanswered.
fn probe(state: &mut State, details: bool) -> Result<Snapshot, String> {
    if state.jobs.probe.as_ref().is_some_and(|answer| answer.try_recv().is_err()) {
        return Err(SILENT.into());
    }
    let system = state.system.clone();
    let (send, answer) = channel();
    std::thread::spawn(move || {
        let snapshot = system.inventory().map(|found| {
            let mut health = Vec::new();
            let mut usage = Vec::new();
            if details {
                health = found.disks.iter().map(|d| system.health(&d.name)).collect();
                usage = found.volumes.iter().map(|v| system.usage(v.index)).collect();
            }
            Snapshot { found, health, usage }
        });
        let _ = send.send(snapshot);
    });
    match answer.recv_timeout(state.probe_limit) {
        Ok(snapshot) => {
            state.jobs.probe = None;
            snapshot
        }
        Err(_) => {
            state.jobs.probe = Some(answer);
            Err(SILENT.into())
        }
    }
}

fn free(found: &Inventory) -> impl Iterator<Item = &Disk> {
    found.disks.iter().filter(|d| d.volume.is_none())
}

fn volume_part(found: &Inventory, volume: &Volume, usage: Option<&str>, csrf: &str) -> String {
    let index = volume.index;
    let hidden = format!("<input type=\"hidden\" name=\"volume\" value=\"{index}\">");
    let level = match volume.health {
        // The level of an array that never became a volume says nothing.
        Health::Incomplete => String::new(),
        _ => format!("{}, ", mode_text(volume.mode)),
    };
    let used = usage.map_or(String::new(), |u| format!(", belegt {}", html::escape(u)));
    let mut text = format!(
        "<h3>vol{index}</h3>\n<p>{level}{}{used}. Platten: {}</p>\n",
        health_text(volume.health),
        volume.disks.join(", ")
    );
    if volume.mode == Mode::Raid1 && volume.health == Health::Degraded {
        let options: String = free(found)
            .map(|d| format!("<option value=\"{}\">{}</option>", d.name, disk_text(d)))
            .collect();
        if !options.is_empty() {
            text.push_str(&html::form("/storage/replace", csrf, &format!(
                "{hidden}<label>Neue Platte <select name=\"disk\">{options}</select></label> \
                 <button>Ersetzen</button>")));
        }
    }
    text.push_str(&html::form("/storage/destroy", csrf, &format!("{hidden}<button>Volume löschen</button>")));
    text
}

fn overview(state: &mut State, csrf: &str, message: &str) -> Response {
    let mut body = html::message(message);
    if state.jobs.busy() {
        body.push_str("<p>Ein Vorgang läuft. <a href=\"/storage\">Neu laden</a></p>\n");
        return page(200, "Platten", &body);
    }
    if let Some(failure) = &state.jobs.failure {
        body.push_str(&html::message(&format!("Der letzte Vorgang schlug fehl: {failure}")));
    }
    let Snapshot { found, health, usage } = match probe(state, true) {
        Ok(snapshot) => snapshot,
        Err(error) => return page(200, "Platten", &(body + &html::message(&error))),
    };
    body.push_str("<h2>Platten</h2>\n<ul>\n");
    for (disk, health) in found.disks.iter().zip(health) {
        let used = match disk.volume {
            Some(index) => format!("vol{index}"),
            None if disk.foreign => "fremde Daten".into(),
            None => "leer".into(),
        };
        let health = match health {
            Smart::Passed => "SMART in Ordnung",
            Smart::Failed => "SMART: Fehler gemeldet",
            Smart::Unknown => "SMART unbekannt",
        };
        body.push_str(&format!("<li>{}; {used}; {health}</li>\n", disk_text(disk)));
    }
    body.push_str("</ul>\n<h2>Volumes</h2>\n");
    if found.volumes.is_empty() {
        body.push_str("<p>Keine Volumes.</p>\n");
    }
    for (volume, used) in found.volumes.iter().zip(&usage) {
        body.push_str(&volume_part(&found, volume, used.as_deref(), csrf));
    }
    let boxes: String = free(&found)
        .map(|d| format!("<p><label><input type=\"checkbox\" name=\"disk_{}\"> {}</label></p>\n", d.name, disk_text(d)))
        .collect();
    if !boxes.is_empty() {
        body.push_str("<h2>Neues Volume</h2>\n");
        body.push_str(&html::form("/storage/create", csrf, &format!(
            "<p><label>Art <select name=\"mode\">\
             <option value=\"raid1\">RAID 1, gespiegelt (2 Platten)</option>\
             <option value=\"raid0\">RAID 0, zusammengefügt (2 Platten)</option>\
             <option value=\"single\">jede Platte einzeln</option></select></label></p>\n{boxes}\
             <button>Anlegen</button>")));
    }
    body.push_str("<p><a href=\"/\">Zur Startseite</a></p>");
    page(200, "Platten", &body)
}

pub fn show(state: &mut State, csrf: &str) -> Response {
    overview(state, csrf, "")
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
fn requested(request: &Request, found: &Inventory) -> Result<Action, String> {
    let volume = || {
        let text = request.field("volume");
        let volume = found.volumes.iter().find(|v| v.index.to_string() == text);
        volume.map(|v| v.index).ok_or_else(|| "Dieses Volume gibt es nicht.".to_string())
    };
    match request.path.as_str() {
        "/storage/create" => {
            let mode = match request.field("mode") {
                "raid1" => Mode::Raid1,
                "raid0" => Mode::Raid0,
                "single" => Mode::Single,
                _ => return Err("Unbekannte Art.".into()),
            };
            let disks: Vec<String> = free(found)
                .filter(|d| !request.field(&format!("disk_{}", d.name)).is_empty())
                .map(|d| d.name.clone())
                .collect();
            check_count(mode, disks.len()).map_err(|error| error.message)?;
            Ok(Action::Create { mode, disks })
        }
        "/storage/replace" => {
            let volume = volume()?;
            let disk = free(found).find(|d| d.name == request.field("disk"));
            let disk = disk.ok_or("Diese Platte ist nicht frei.")?.name.clone();
            Ok(Action::Replace { volume, disk })
        }
        _ => Ok(Action::Destroy { volume: volume()? }),
    }
}

fn confirmation(action: &str, list: &str, token: &str, csrf: &str) -> Response {
    let fields = format!(
        "<input type=\"hidden\" name=\"once\" value=\"{token}\">\n\
         <p><label>Zum Bestätigen {WORD} schreiben <input name=\"confirm\" autocomplete=\"off\"></label></p>\n\
         <button>Ausführen</button>"
    );
    let body = format!(
        "<p>Alle Daten auf diesen Platten gehen verloren:</p>\n<ul>\n{list}</ul>\n{}\
         <p><a href=\"/storage\">Abbrechen</a></p>",
        html::form(action, csrf, &fields)
    );
    page(200, "Wirklich löschen?", &body)
}

fn conflict(message: &str) -> Response {
    let body = format!("{}<p><a href=\"/storage\">Zu den Platten</a></p>", html::message(message));
    page(409, "Platten", &body)
}

fn start(state: &mut State, action: Action) -> Response {
    let system = state.system.clone();
    state.jobs.failure = None;
    // Every page shown before this speaks of the disks as they were.
    state.jobs.offered.clear();
    state.jobs.running = Some(std::thread::spawn(move || {
        let result = system.storage(&action);
        // Also after a failure: a volume may be gone or new, and the shares follow.
        let applied = system.apply().map_err(|errors| errors.join("; "));
        result.and(applied.map(|_| ()))
    }));
    redirect("/storage")
}

/// POST /storage/create, /storage/replace, /storage/destroy.
pub fn submit(state: &mut State, request: &Request, csrf: &str) -> Response {
    if state.jobs.busy() {
        return conflict("Es läuft schon ein Vorgang.");
    }
    let token = request.field("once");
    let found = match probe(state, false) {
        Ok(snapshot) => snapshot.found,
        Err(error) => return overview(state, csrf, &error),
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
            Err(message) => overview(state, csrf, &message),
        };
    }
    let Some(position) = state.jobs.offered.iter().position(|offer| offer.0 == token) else {
        return conflict("Diese Bestätigung gilt nicht mehr.");
    };
    if request.field("confirm") != WORD {
        return overview(state, csrf, "Nicht bestätigt, nichts wurde gelöscht.");
    }
    let (_, action, shown) = state.jobs.offered.remove(position);
    if listing(&found, &erased(&action, &found)) != shown {
        return conflict("Die Platten haben sich geändert. Bitte nochmals prüfen.");
    }
    start(state, action)
}
