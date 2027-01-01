//! The texts of the web interface, one file per language under web/lang.
//!
//! Pages carry placeholders (`t`, `ta`, `Msg::html`) that are filled once, at
//! the end, with the language of the request. Text from outside is escaped and
//! can therefore never be a placeholder.

use std::fmt;

use crate::ui::html::escape;

include!(concat!(env!("OUT_DIR"), "/languages.rs"));

/// Used when the browser asks for none of the languages.
const FALLBACK: &str = "en";
const OPEN: &str = "<!--t:";
const CLOSE: &str = "-->";
const SEPARATOR: char = '\u{1f}';

fn found(lang: &str, key: &str) -> Option<&'static str> {
    let content = LANGUAGES.iter().find(|l| l.0 == lang)?.1;
    content.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == key).then(|| value.trim())
    })
}

/// The text of a key; English where the language lacks it.
pub fn text<'a>(lang: &str, key: &'a str) -> &'a str {
    found(lang, key).or_else(|| found(FALLBACK, key)).unwrap_or(key)
}

/// `{0}`, `{1}`, ... replaced by the values.
fn filled(template: &str, values: &[String]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let value = rest
            .find('}')
            .and_then(|end| Some((end, values.get(rest[1..end].parse::<usize>().ok()?)?)));
        match value {
            Some((end, value)) => {
                out.push_str(value);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// The language of a request: the chosen one, else the first of the browser's
/// list that there is a file for.
pub fn choose(cookie: Option<&str>, accept: Option<&str>) -> &'static str {
    let known = |code: &str| LANGUAGES.iter().map(|l| l.0).find(|l| l.eq_ignore_ascii_case(code));
    if let Some(chosen) = cookie.and_then(known) {
        return chosen;
    }
    // "de-CH,de;q=0.9,en;q=0.8": the highest weight wins, then the order.
    let mut best: Option<(f32, &'static str)> = None;
    for item in accept.unwrap_or_default().split(',') {
        let mut parts = item.split(';');
        let code = parts.next().unwrap_or_default().trim();
        let weight = parts.find_map(|p| p.trim().strip_prefix("q=")?.parse().ok()).unwrap_or(1.0);
        if let Some(language) = known(code.split('-').next().unwrap_or_default()) {
            if weight > 0.0 && best.is_none_or(|(w, _)| weight > w) {
                best = Some((weight, language));
            }
        }
    }
    best.map_or(FALLBACK, |b| b.1)
}

/// A placeholder for the text of a key.
pub fn t(key: &str) -> String {
    format!("{OPEN}{key}{CLOSE}")
}

/// A placeholder with values; they are plain text.
pub fn ta(key: &str, values: &[&str]) -> String {
    let values: String = values.iter().map(|v| format!("{SEPARATOR}{}", escape(v))).collect();
    format!("{OPEN}{key}{values}{CLOSE}")
}

/// Fill the placeholders of a page.
pub fn translate(page: &str, lang: &str) -> String {
    let mut out = String::with_capacity(page.len());
    let mut rest = page;
    while let Some(at) = rest.find(OPEN) {
        out.push_str(&rest[..at]);
        rest = &rest[at + OPEN.len()..];
        let end = rest.find(CLOSE).unwrap_or(rest.len());
        let mut parts = rest[..end].split(SEPARATOR);
        let key = parts.next().unwrap_or_default();
        let values: Vec<String> = parts.map(String::from).collect();
        out.push_str(&filled(&escape(text(lang, key)), &values));
        rest = rest.get(end + CLOSE.len()..).unwrap_or_default();
    }
    out + rest
}

#[derive(Debug, Clone, PartialEq)]
struct Part {
    /// Empty for a text that is not translated: the output of a program.
    key: String,
    values: Vec<String>,
    /// The line of the configuration file it is about.
    line: Option<usize>,
}

/// Something to tell the user, in whatever language the reader has.
#[derive(Debug, Clone, PartialEq)]
pub struct Msg(Vec<Part>);

impl Msg {
    pub fn new(key: &str, values: &[&str]) -> Msg {
        let values = values.iter().map(|v| v.to_string()).collect();
        Msg(vec![Part { key: key.into(), values, line: None }])
    }

    /// A text as it comes, in no language of ours.
    pub fn raw(text: impl Into<String>) -> Msg {
        Msg(vec![Part { key: String::new(), values: vec![text.into()], line: None }])
    }

    pub fn join(messages: Vec<Msg>) -> Msg {
        Msg(messages.into_iter().flat_map(|m| m.0).collect())
    }

    pub fn at_line(mut self, line: usize) -> Msg {
        for part in &mut self.0 {
            part.line = Some(line);
        }
        self
    }

    /// As HTML, with placeholders.
    pub fn html(&self) -> String {
        let parts: Vec<String> = self
            .0
            .iter()
            .map(|part| {
                let values: Vec<&str> = part.values.iter().map(String::as_str).collect();
                let text = match part.key.as_str() {
                    "" => escape(&values.concat()),
                    key => ta(key, &values),
                };
                match part.line {
                    Some(line) => format!("{} {text}", ta("k.config.line", &[&line.to_string()])),
                    None => text,
                }
            })
            .collect();
        parts.join("; ")
    }

    /// For a pipe to another process of ours.
    pub fn encode(&self) -> String {
        let Some(first) = self.0.first() else { return String::new() };
        match first.key.as_str() {
            "" => self.to_string(),
            key => {
                let values: String = first.values.iter().map(|v| format!("{SEPARATOR}{v}")).collect();
                format!("{SEPARATOR}{key}{values}")
            }
        }
    }

    pub fn decode(text: &str) -> Msg {
        let text = text.trim();
        match text.strip_prefix(SEPARATOR) {
            Some(coded) => {
                let mut parts = coded.split(SEPARATOR);
                let key = parts.next().unwrap_or_default();
                Msg::new(key, &parts.collect::<Vec<_>>())
            }
            None => Msg::raw(text),
        }
    }
}

/// In English, for the command line and the logs.
impl fmt::Display for Msg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (number, part) in self.0.iter().enumerate() {
            if number > 0 {
                f.write_str("; ")?;
            }
            if let Some(line) = part.line {
                write!(f, "line {line}: ")?;
            }
            match part.key.as_str() {
                "" => f.write_str(&part.values.concat())?,
                key => f.write_str(&filled(text(FALLBACK, key), &part.values))?,
            }
        }
        Ok(())
    }
}

impl From<String> for Msg {
    fn from(text: String) -> Msg {
        Msg::raw(text)
    }
}
