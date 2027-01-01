use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use ts201_web::i18n::{choose, t, ta, text, translate, Msg, LANGUAGES};

fn keys(content: &str) -> BTreeSet<&str> {
    content
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| l.split_once('=').unwrap_or_else(|| panic!("no '=': {l}")).0.trim())
        .collect()
}

#[test]
fn every_language_file_is_there_with_every_key() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("lang");
    let files = fs::read_dir(directory).unwrap().count();
    assert_eq!(LANGUAGES.len(), files);
    let english = LANGUAGES.iter().find(|l| l.0 == "en").unwrap().1;
    for (code, content) in LANGUAGES {
        assert_eq!(keys(content), keys(english), "{code}");
        assert_ne!(text(code, "language.name"), "language.name", "{code}");
        let lines = content.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).count();
        assert_eq!(lines, keys(content).len(), "{code}: a key twice");
    }
}

/// A key that no file knows would show up as itself on a page.
#[test]
fn every_key_in_the_code_exists() {
    fn sources(directory: &Path, out: &mut String) {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push_str(&fs::read_to_string(path).unwrap());
            }
        }
    }
    let mut code = String::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut code);
    let english = keys(LANGUAGES.iter().find(|l| l.0 == "en").unwrap().1);
    // Every text literal "k.some_key" in the code names a text.
    let mut found = 0;
    for piece in code.split("\"k.").skip(1) {
        let key = piece.split('"').next().unwrap();
        if key.is_empty() {
            continue;
        }
        assert!(english.contains(format!("k.{key}").as_str()), "k.{key} is in no language file");
        found += 1;
    }
    assert!(found > 50, "{found}");
}

#[test]
fn the_language_follows_the_choice_then_the_browser() {
    assert_eq!(choose(Some("de"), Some("en")), "de");
    assert_eq!(choose(Some("xx"), Some("de-CH,de;q=0.9,en;q=0.8")), "de");
    assert_eq!(choose(None, Some("fr-FR, en;q=0.4, de;q=0.9")), "de");
    assert_eq!(choose(None, Some("fr")), "en");
    assert_eq!(choose(None, None), "en");
}

#[test]
fn placeholders_are_filled_and_escaped() {
    let page = format!("<p>{}</p> {}", t("k.nav.users"), ta("k.share.skipped_users", &["<a{0}>"]));
    let german = translate(&page, "de");
    assert!(german.contains("<p>Benutzer</p>"), "{german}");
    assert!(german.contains("&lt;a{0}&gt;") && !german.contains("<a{0}>"), "{german}");
    assert!(translate(&page, "en").contains("<p>Users</p>"));
}

#[test]
fn a_message_reads_as_english_and_travels_between_processes() {
    let message = Msg::new("k.share.skipped_users", &["photos"]);
    assert_eq!(message.to_string(), "share photos: no users, not offered");
    let back = Msg::decode(&message.encode());
    assert_eq!(back.to_string(), message.to_string());
    assert_eq!(Msg::decode("mdadm: broken\n").to_string(), "mdadm: broken");
    let line = Msg::new("k.config.expected", &[]).at_line(3);
    assert_eq!(line.to_string(), "line 3: expected: key = value");
    assert_eq!(Msg::join(vec![Msg::raw("a"), Msg::raw("b")]).to_string(), "a; b");
}

#[test]
fn an_empty_message_travels_too() {
    assert_eq!(Msg::decode(&Msg::join(vec![]).encode()).to_string(), "");
}
