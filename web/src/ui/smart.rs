//! One disk in detail, from the text of smartctl.

use crate::http::Response;
use crate::i18n::{t, ta, Msg};
use crate::storage::{smart_state, Smart};

use super::{html, page, storage, State};

/// The lines of the identity part that are shown.
const IDENTITY: [(&str, &str); 5] = [
    ("Device Model", "k.smart.model"),
    ("Serial Number", "k.smart.serial"),
    ("Firmware Version", "k.smart.firmware"),
    ("User Capacity", "k.smart.capacity"),
    ("Rotation Rate", "k.smart.rotation"),
];

/// Attributes that count broken places: anything but zero is a warning.
const DEFECTS: [(u16, &str); 3] =
    [(5, "k.smart.reallocated"), (197, "k.smart.pending"), (198, "k.smart.uncorrectable")];

struct Attribute<'a> {
    id: u16,
    name: &'a str,
    value: &'a str,
    worst: &'a str,
    threshold: &'a str,
    failed: &'a str,
    raw: String,
}

impl Attribute<'_> {
    /// The number the raw value begins with; "33 (Min/Max 20/45)" is 33.
    fn number(&self) -> Option<u64> {
        let digits: String = self.raw.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok()
    }
}

/// ID# NAME FLAG VALUE WORST THRESH TYPE UPDATED WHEN_FAILED RAW_VALUE
fn attribute(line: &str) -> Option<Attribute<'_>> {
    let words: Vec<&str> = line.split_whitespace().collect();
    match words.as_slice() {
        [id, name, flag, value, worst, threshold, _, _, failed, raw @ ..] if flag.starts_with("0x") => {
            Some(Attribute {
                id: id.parse().ok()?,
                name,
                value,
                worst,
                threshold,
                failed,
                raw: raw.join(" "),
            })
        }
        _ => None,
    }
}

/// "# 1  Short offline  Completed without error  00%  1234  -": the columns are
/// at least two spaces apart.
fn selftest(line: &str) -> Option<Vec<&str>> {
    let rest = line.strip_prefix('#')?.trim_start();
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    let columns: Vec<&str> = rest.split("  ").map(str::trim).filter(|c| !c.is_empty()).collect();
    (columns.len() >= 4).then_some(columns)
}

fn cell(column: &str, content: &str) -> String {
    format!("<td data-label=\"{}\">{}</td>", t(column), html::escape(content))
}

fn table(columns: &[&str], rows: &str) -> String {
    let head: String = columns.iter().map(|key| format!("<th>{}</th>", t(key))).collect();
    format!("<table>\n<thead><tr>{head}</tr></thead>\n<tbody>\n{rows}</tbody>\n</table>\n")
}

fn entry(label: &str, content: &str) -> String {
    format!("<dt>{}</dt><dd>{content}</dd>", t(label))
}

fn values(text: &str) -> String {
    let attributes: Vec<Attribute> = text.lines().filter_map(attribute).collect();
    let tests: Vec<Vec<&str>> = text.lines().filter_map(selftest).collect();
    let identity: String = IDENTITY
        .iter()
        .filter_map(|(key, label)| {
            let value = text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))?;
            Some(entry(label, &html::escape(value.trim())))
        })
        .collect();
    let health = smart_state(text);
    if identity.is_empty() && attributes.is_empty() && health == Smart::Unknown {
        return format!("<p>{}</p>\n", t("k.smart.none"));
    }
    let (class, verdict) = match health {
        Smart::Passed => ("ok", "k.storage.smart_ok"),
        Smart::Failed => ("bad", "k.storage.smart_failed"),
        Smart::Unknown => ("dim", "k.storage.smart_unknown"),
    };
    let find = |id: u16| attributes.iter().find(|a| a.id == id).and_then(Attribute::number);
    let plain = |number: Option<u64>| {
        number.map_or_else(|| t("k.common.unknown"), |n| n.to_string())
    };
    let temperature = find(194).or_else(|| find(190));
    let mut summary = entry("k.smart.temperature",
        &temperature.map_or_else(|| t("k.common.unknown"), |n| format!("{n} °C")));
    summary.push_str(&entry("k.smart.hours", &plain(find(9))));
    summary.push_str(&entry("k.smart.cycles", &plain(find(12))));
    for (id, label) in DEFECTS {
        let judged = match find(id) {
            None => t("k.common.unknown"),
            Some(0) => format!("0 <span class=\"state ok\">{}</span>", t("k.smart.fine")),
            Some(n) => format!("{n} <span class=\"state warn\">{}</span>", t("k.smart.worry")),
        };
        summary.push_str(&entry(label, &judged));
    }
    let mut body = format!(
        "<div class=\"panel\"><p class=\"state {class}\">{}</p>\n<dl>{identity}</dl></div>\n\
         <div class=\"panel\"><dl>{summary}</dl></div>\n",
        t(verdict)
    );
    body.push_str(&format!("<h2>{}</h2>\n", t("k.smart.selftests")));
    if tests.is_empty() {
        body.push_str(&format!("<p>{}</p>\n", t("k.smart.no_selftests")));
    } else {
        let rows: String = tests
            .iter()
            .map(|c| {
                format!("<tr>{}{}{}</tr>\n", cell("k.smart.test", c[0]), cell("k.smart.result", c[1]),
                        cell("k.smart.hours", c[c.len() - 2]))
            })
            .collect();
        body.push_str(&table(&["k.smart.test", "k.smart.result", "k.smart.hours"], &rows));
    }
    if !attributes.is_empty() {
        let columns = ["k.smart.id", "k.common.name", "k.smart.value", "k.smart.worst",
                       "k.smart.threshold", "k.smart.raw"];
        let rows: String = attributes
            .iter()
            .map(|a| {
                let mark = if a.failed == "-" { "" } else { " class=\"bad\"" };
                let cells = [a.id.to_string(), a.name.into(), a.value.into(), a.worst.into(),
                             a.threshold.into(), a.raw.clone()];
                let cells: String =
                    columns.iter().zip(&cells).map(|(column, c)| cell(column, c)).collect();
                format!("<tr{mark}>{cells}</tr>\n")
            })
            .collect();
        body.push_str(&format!("<h2>{}</h2>\n{}", t("k.smart.attributes"), table(&columns, &rows)));
    }
    body
}

/// GET /storage/disk/<name>.
pub fn show(state: &mut State, name: &str) -> Response {
    let back = format!("<p><a href=\"/storage\">{}</a></p>", t("k.storage.to_disks"));
    let answer = |state: &mut State| -> Result<Option<(String, String)>, Msg> {
        let Some(disk) = storage::find_disk(state, name)? else { return Ok(None) };
        Ok(Some((disk, storage::details(state, name)?)))
    };
    // A running action holds the disks.
    if state.jobs.busy() {
        let body = format!("<p>{}</p>\n{back}", t("k.storage.running"));
        return page(200, &t("k.nav.storage"), &body);
    }
    match answer(state) {
        Ok(Some((disk, text))) => {
            let body = format!("<p class=\"dim\">{disk}</p>\n{}{back}", values(&text));
            page(200, &ta("k.smart.title", &[name]), &body)
        }
        Ok(None) => page(404, &t("k.common.not_found"), &back),
        Err(error) => {
            let body = html::message(&error) + &back;
            storage::reload(page(200, &t("k.nav.storage"), &body), &error)
        }
    }
}
