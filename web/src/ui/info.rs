//! What this image is made of. The build writes the list, see
//! board/ts201/release.py.

use std::fs;

use crate::http::Response;

use super::{html, page, State};

const PROJECT: &str = "https://github.com/mabakach/ts201-firmware";

/// The packages with a name and a purpose of their own, in the order shown.
const KNOWN: [(&str, &str, &str); 15] = [
    ("linux", "Linux-Kernel", "Betriebssystem, SMB-Server"),
    ("buildroot", "Buildroot", "Bausystem"),
    ("glibc", "glibc", "C-Bibliothek"),
    ("busybox", "BusyBox", "Grundwerkzeuge, Zeitabgleich"),
    ("dropbear", "Dropbear", "SSH"),
    ("ksmbd-tools", "ksmbd-tools", "Dateifreigaben"),
    ("avahi", "avahi", "Name im Netz (mDNS)"),
    ("lighttpd", "lighttpd", "HTTPS"),
    ("libopenssl", "OpenSSL", "Verschlüsselung"),
    ("mdadm", "mdadm", "RAID"),
    ("e2fsprogs", "e2fsprogs", "Dateisystem ext4"),
    ("gptfdisk", "GPT fdisk", "Partitionen"),
    ("smartmontools", "smartmontools", "Plattenzustand"),
    ("gcc-final", "GCC", "Laufzeit des Compilers"),
    ("ts201-web", "ts201-web", "diese Oberfläche"),
];

fn rows(release: &str) -> String {
    let mut packages: Vec<(&str, &str)> = release
        .lines()
        .filter_map(|line| line.strip_prefix("package\t")?.split_once('\t'))
        // The headers are the kernel again; scripts without a version say nothing.
        .filter(|(name, version)| *name != "linux-headers" && !version.is_empty())
        .collect();
    let rank = |name: &str| KNOWN.iter().position(|k| k.0 == name).unwrap_or(KNOWN.len());
    packages.sort_by_key(|(name, _)| (rank(name), *name));
    packages
        .iter()
        .map(|(name, version)| {
            let (label, purpose) = KNOWN.get(rank(name)).map_or((*name, "Bibliothek"), |k| (k.1, k.2));
            format!(
                "<tr><td>{}</td><td>{}</td><td class=\"dim\">{purpose}</td></tr>\n",
                html::escape(label),
                html::escape(version)
            )
        })
        .collect()
}

pub fn show(state: &State) -> Response {
    let release = fs::read_to_string(state.root.join("usr/share/ts201/release")).unwrap_or_default();
    let value = |key: &str| {
        let found = release.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('\t'));
        html::escape(found.unwrap_or("unbekannt"))
    };
    let body = format!(
        "<div class=\"panel\"><dl><dt>Version des Images</dt><dd>{}</dd><dt>Gebaut am</dt><dd>{}</dd>\
         <dt>Projekt</dt><dd><a href=\"{PROJECT}\" rel=\"noreferrer\">{}</a></dd></dl></div>\n\
         <h2>Enthaltene Software</h2>\n<table>\n<thead><tr><th>Software</th><th>Version</th>\
         <th>Zweck</th></tr></thead>\n<tbody>\n{}</tbody>\n</table>",
        value("version"),
        value("built"),
        PROJECT.trim_start_matches("https://"),
        rows(&release)
    );
    page(200, "Info", &body)
}
