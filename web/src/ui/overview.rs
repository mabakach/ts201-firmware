//! The start page: one card per section, each with a drawing of what is there
//! now. Inline SVG: no scripts, nothing fetched from elsewhere.

use std::time::Instant;
use std::fs;

use crate::apply;
use crate::config::Config;
use crate::http::Response;
use crate::i18n::{t, ta};
use crate::storage::{Health, Smart};

use super::storage::{self, Snapshot};
use super::{html, network, page, release, State};

/// How many things are drawn one by one before only the number counts.
const DRAWN: usize = 8;

fn card(path: &str, label: &str, drawing: &str, text: &str) -> String {
    format!(
        "<a class=\"card\" href=\"{path}\"><h2>{}</h2>\n{drawing}\n<span>{text}</span></a>\n",
        t(label)
    )
}

fn svg(width: u32, class: &str, shapes: &str) -> String {
    format!(
        "<svg class=\"{class}\" viewBox=\"0 0 {width} 40\" aria-hidden=\"true\" focusable=\"false\">{shapes}</svg>"
    )
}

/// A ring filled to the percentage, with the number inside.
fn ring(percent: Option<u8>) -> String {
    let (filled, label) = match percent {
        Some(p) => (u32::from(p.min(100)), format!("{p} %")),
        None => (0, "?".into()),
    };
    // A circle of this radius is 100 long.
    let shapes = format!(
        "<circle class=\"track\" cx=\"20\" cy=\"20\" r=\"15.915\"/>\
         <circle class=\"arc\" cx=\"20\" cy=\"20\" r=\"15.915\" stroke-dasharray=\"{filled} {}\" \
         stroke-dashoffset=\"25\"/><text x=\"20\" y=\"23\" text-anchor=\"middle\">{label}</text>",
        100 - filled
    );
    svg(40, "ring", &shapes)
}

fn network(state: &State) -> String {
    let read = |file: &str| {
        let path = state.root.join("sys/class/net/eth0").join(file);
        fs::read_to_string(path).unwrap_or_default().trim().to_string()
    };
    let up = read("operstate") == "up";
    let class = if up { "on" } else { "off" };
    // The device, the cable, the network.
    let shapes = format!(
        "<rect class=\"body\" x=\"2\" y=\"8\" width=\"26\" height=\"24\" rx=\"4\"/>\
         <path class=\"cable {class}\" d=\"M28 20H90\"/><circle class=\"dot {class}\" cx=\"100\" cy=\"20\" r=\"10\"/>\
         <path class=\"lines\" d=\"M8 15h14M8 20h14\"/><circle class=\"dot {class}\" cx=\"10\" cy=\"27\" r=\"1.8\"/>"
    );
    let address = state.system.address();
    let mut text = address.map_or_else(|| t("k.common.unknown"), |a| html::escape(&a));
    match read("speed").parse::<u32>() {
        Ok(speed) if up => text.push_str(&format!("<br>{speed} Mbit/s")),
        _ if !up => text.push_str(&format!("<br>{}", t("k.start.no_link"))),
        _ => {}
    }
    card("/network", "k.nav.network", &svg(112, "wide", &shapes), &text)
}

fn users(config: &Config) -> String {
    let count = config.users.len();
    let shapes: String = (0..count.clamp(1, DRAWN))
        .map(|i| {
            let class = if count == 0 { "ghost" } else { "on" };
            let x = 10 + 18 * i;
            format!(
                "<circle class=\"dot {class}\" cx=\"{x}\" cy=\"13\" r=\"6\"/>\
                 <path class=\"dot {class}\" d=\"M{} 34a8 11 0 0 1 16 0z\"/>",
                x - 8
            )
        })
        .collect();
    let text = format!("{}<br>{}", ta("k.start.user_count", &[&count.to_string()]),
        ta("k.start.group_count", &[&config.groups.len().to_string()]));
    card("/users", "k.nav.users", &svg(144, "wide", &shapes), &text)
}

fn shares(config: &Config) -> String {
    let count = config.shares.len();
    let shapes: String = (0..count.clamp(1, DRAWN))
        .map(|i| {
            let class = if count == 0 { "ghost" } else { "on" };
            format!("<path class=\"dot {class}\" d=\"M{} 10h6l3 4h8v18h-17z\"/>", 2 + 18 * i)
        })
        .collect();
    let mut text = ta("k.start.share_count", &[&count.to_string()]);
    if count > 0 {
        let names: Vec<&str> = config.shares.iter().take(DRAWN).map(|s| s.name.as_str()).collect();
        text.push_str(&format!("<br>{}", html::escape(&names.join(", "))));
    }
    card("/shares", "k.nav.shares", &svg(144, "wide", &shapes), &text)
}

fn disks(snapshot: Option<&Snapshot>) -> String {
    let Some(Snapshot { found, health, usage }) = snapshot else {
        return card("/storage", "k.nav.storage", &ring(None), &t("k.common.unknown"));
    };
    let volumes: String = found
        .volumes
        .iter()
        .zip(usage)
        .map(|(volume, used)| {
            let class = if volume.health == Health::Clean { "ok" } else { "warn" };
            format!(
                "<span class=\"volume\">{}<span class=\"state {class}\">vol{}</span></span>",
                ring(used.as_ref().map(|u| u.2)),
                volume.index
            )
        })
        .collect();
    let drawing = if volumes.is_empty() {
        ring(None) + &t("k.storage.none")
    } else {
        format!("<span class=\"volumes\">{volumes}</span>")
    };
    let bays: Vec<String> = found
        .disks
        .iter()
        .zip(health)
        .map(|(disk, health)| {
            let class = match health {
                Smart::Passed => "ok",
                Smart::Failed => "bad",
                Smart::Unknown => "dim",
            };
            format!("<span class=\"state {class}\">{}</span>", disk.name)
        })
        .collect();
    card("/storage", "k.nav.storage", &drawing, &format!("<span class=\"dots\">{}</span>", bays.concat()))
}

fn system(state: &State, config: &Config) -> String {
    let read = |path: &str| fs::read_to_string(state.root.join(path)).unwrap_or_default();
    let memory = read("proc/meminfo");
    let value = |key: &str| {
        let line = memory.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))?;
        line.split_whitespace().next()?.parse::<u64>().ok()
    };
    let used = match (value("MemTotal"), value("MemAvailable")) {
        (Some(total), Some(free)) if total > 0 => {
            u8::try_from(total.saturating_sub(free) * 100 / total).ok()
        }
        _ => None,
    };
    let uptime = read("proc/uptime");
    let seconds = uptime.split(['.', ' ']).next().and_then(|s| s.parse::<u64>().ok());
    let uptime = seconds.map_or_else(
        || t("k.common.unknown"),
        |s| format!("{} d {} h", s / 86400, s % 86400 / 3600),
    );
    let text = format!(
        "{}<br>{}<br>{}",
        t("k.start.memory"),
        ta("k.start.uptime", &[]) + " " + &uptime,
        t(if config.ssh.enabled { "k.start.ssh_on" } else { "k.start.ssh_off" })
    );
    card("/system", "k.nav.system", &ring(used), &text)
}

fn info(state: &State) -> String {
    // A chip with its pins.
    let pins: String = (0..4)
        .map(|i| format!("M{} 4v6M{0} 30v6", 44 + 8 * i))
        .collect();
    let shapes = format!(
        "<path class=\"lines\" d=\"{pins}\"/>\
         <rect class=\"body\" x=\"36\" y=\"10\" width=\"40\" height=\"20\" rx=\"3\"/>"
    );
    let text = ta("k.footer.version", &[&release(state, "version")]);
    card("/info", "k.nav.info", &svg(112, "wide", &shapes), &text)
}

pub fn show(state: &mut State, csrf: &str, now: Instant) -> Response {
    let mut body = network::notice(state, csrf);
    // A change applied in the background may have failed with nobody looking.
    state.applying.busy();
    if let Some(failure) = &state.applying.failure {
        body.push_str(&html::message(failure));
    }
    // While an action runs, the disks are its own.
    let mut snapshot = None;
    let mut missing = None;
    if !state.jobs.busy() {
        match storage::glance(state, now) {
            Ok(found) => {
                body.push_str(&storage::warnings(&found.found));
                snapshot = Some(found);
            }
            Err(error) => {
                body.push_str(&html::message(&error));
                missing = Some(error);
            }
        }
    }
    let config = apply::load(&state.config);
    if let Err(errors) = &config {
        let list: String = errors.iter().map(|e| format!("<li>{}</li>", e.html())).collect();
        body.push_str(&format!("<div role=\"alert\">{}<ul>{list}</ul></div>\n", t("k.start.config_broken")));
    }
    let config = config.or_else(|_| crate::config::parse("")).expect("an empty file is valid");
    let cards = [
        network(state),
        users(&config),
        shares(&config),
        disks(snapshot.as_ref()),
        system(state, &config),
        info(state),
    ];
    body.push_str(&format!("<div class=\"cards\">\n{}</div>", cards.concat()));
    let response = page(200, &t("k.nav.overview"), &body);
    match missing {
        Some(error) => storage::reload(response, &error),
        None => response,
    }
}
