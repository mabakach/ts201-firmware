//! What this image is made of. The build writes the list, see
//! board/ts201/release.py.

use std::fs;

use crate::http::Response;
use crate::i18n::t;

use super::{html, page, State};

const PROJECT: &str = "https://github.com/mabakach/ts201-firmware";

/// The packages with a name and a purpose of their own, in the order shown. A
/// name that starts with "k." is a key of the language files.
const KNOWN: [(&str, &str, &str); 15] = [
    ("linux", "k.info.linux_name", "k.info.linux"),
    ("buildroot", "Buildroot", "k.info.buildroot"),
    ("glibc", "glibc", "k.info.glibc"),
    ("busybox", "BusyBox", "k.info.busybox"),
    ("dropbear", "Dropbear", "k.info.dropbear"),
    ("ksmbd-tools", "ksmbd-tools", "k.info.ksmbd"),
    ("avahi", "avahi", "k.info.avahi"),
    ("lighttpd", "lighttpd", "k.info.lighttpd"),
    ("libopenssl", "OpenSSL", "k.info.openssl"),
    ("mdadm", "mdadm", "k.info.mdadm"),
    ("e2fsprogs", "e2fsprogs", "k.info.e2fsprogs"),
    ("gptfdisk", "GPT fdisk", "k.info.gptfdisk"),
    ("smartmontools", "smartmontools", "k.info.smartmontools"),
    ("gcc-final", "GCC", "k.info.gcc"),
    ("ts201-web", "ts201-web", "k.info.web"),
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
            let (label, purpose) = KNOWN.get(rank(name)).map_or((*name, "k.info.library"), |k| (k.1, k.2));
            let label = if label.starts_with("k.") { t(label) } else { html::escape(label) };
            format!(
                "<tr><td>{label}</td><td data-label=\"{}\">{}</td><td class=\"dim\">{}</td></tr>\n",
                t("k.info.col_version"),
                html::escape(version),
                t(purpose)
            )
        })
        .collect()
}

pub fn show(state: &State) -> Response {
    let release = fs::read_to_string(state.root.join("usr/share/ts201/release")).unwrap_or_default();
    let value = |key: &str| {
        let found = release.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('\t'));
        found.map_or_else(|| t("k.common.unknown"), html::escape)
    };
    let body = format!(
        "<div class=\"panel\"><dl><dt>{}</dt><dd>{}</dd><dt>{}</dt><dd>{}</dd>\
         <dt>{}</dt><dd><a href=\"{PROJECT}\" rel=\"noreferrer\">{}</a></dd></dl></div>\n\
         <h2>{}</h2>\n<table>\n<thead><tr><th>{}</th><th>{}</th>\
         <th>{}</th></tr></thead>\n<tbody>\n{}</tbody>\n</table>",
        t("k.info.version"),
        value("version"),
        t("k.info.built"),
        value("built"),
        t("k.info.project"),
        PROJECT.trim_start_matches("https://"),
        t("k.info.software"),
        t("k.info.col_software"),
        t("k.info.col_version"),
        t("k.info.col_purpose"),
        rows(&release)
    );
    page(200, &t("k.nav.info"), &body)
}
