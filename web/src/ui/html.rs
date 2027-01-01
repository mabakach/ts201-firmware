//! The frame of the pages. Everything that comes from outside goes through
//! escape.

use crate::i18n::{self, t, ta, Msg};

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

const STYLE: &str = include_str!("style.css");

/// The sections, as linked in the header.
const SECTIONS: [(&str, &str); 7] = [
    ("/", "k.nav.overview"),
    ("/network", "k.nav.network"),
    ("/users", "k.nav.users"),
    ("/shares", "k.nav.shares"),
    ("/storage", "k.nav.storage"),
    ("/system", "k.nav.system"),
    ("/info", "k.nav.info"),
];

/// Where frame() puts what depends on the request. Text from outside is
/// escaped and cannot contain these.
const LANG: &str = "<!--lang-->";
const FOOTER: &str = "<!--footer-->";
const THEME: &str = "<!--theme-->";
const HEADER: &str = "<!--header-->";

/// A whole page. Title and body are HTML.
pub fn page(title: &str, body: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"{LANG}\"{THEME}>\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}</title>\n<style>\n{STYLE}</style>\n</head>\n<body>\n{HEADER}<main>\n\
         <h1>{title}</h1>\n{body}\n</main>\n{FOOTER}</body>\n</html>\n"
    )
}

/// The section a path belongs to; "/" for everything else.
pub fn section(path: &str) -> &'static str {
    let first = path.split('/').nth(1).unwrap_or_default();
    // The groups are on the page of the users.
    let first = if first == "groups" { "users" } else { first };
    SECTIONS.iter().map(|s| s.0).find(|s| &s[1..] == first).unwrap_or("/")
}

/// What the header of a page shows.
pub struct Header<'a> {
    pub device: &'a str,
    pub path: &'a str,
    /// The colour mode chosen in this browser; none follows the system.
    pub theme: Option<&'a str>,
    /// The language of the page, a code of i18n::LANGUAGES.
    pub language: &'a str,
    /// The token of the forms shown without a session.
    pub csrf: &'a str,
    /// Navigation and logout only with a session.
    pub logged_in: bool,
    /// Version and build time of the image, for the footer.
    pub image: Option<(String, String)>,
}

/// Where the switch of the colour mode leads back to.
pub fn back(path: &str) -> &'static str {
    match path {
        "/setup" => "/setup",
        "/login" => "/login",
        _ => section(path),
    }
}

pub fn frame(document: &str, header: &Header) -> String {
    let chosen = header.theme.unwrap_or("auto");
    let buttons: String = [("auto", "k.theme.auto"), ("light", "k.theme.light"), ("dark", "k.theme.dark")]
        .iter()
        .map(|(mode, label)| {
            format!("<button name=\"mode\" value=\"{mode}\" aria-pressed=\"{}\">{}</button>", *mode == chosen, t(label))
        })
        .collect();
    let codes: String = i18n::LANGUAGES
        .iter()
        .map(|(code, _)| {
            format!(
                "<button name=\"language\" value=\"{code}\" lang=\"{code}\" title=\"{}\" aria-pressed=\"{}\">{}</button>",
                escape(i18n::text(code, "language.name")),
                *code == header.language,
                code.to_uppercase()
            )
        })
        .collect();
    let languages = form("/language", header.csrf, &format!(
        "<input type=\"hidden\" name=\"back\" value=\"{}\"><div class=\"choice\" role=\"group\" \
         aria-label=\"{}\">{codes}</div>", back(header.path), t("k.header.language")));
    let switch = form("/theme", header.csrf, &format!(
        "<input type=\"hidden\" name=\"back\" value=\"{}\"><div class=\"choice\" role=\"group\" \
         aria-label=\"{}\">{buttons}</div>", back(header.path), t("k.header.appearance")));
    let (mut bar, mut logout, mut nav) = ("bar alone", String::new(), String::new());
    if header.logged_in {
        bar = "bar";
        logout = form("/logout", header.csrf, &format!("<button>{}</button>", t("k.header.logout")));
        let current = section(header.path);
        let links: String = SECTIONS
            .iter()
            .map(|(path, label)| {
                let mark = if *path == current { " aria-current=\"page\"" } else { "" };
                format!("<a href=\"{path}\"{mark}>{}</a>", t(label))
            })
            .collect();
        nav = format!("<nav>{links}</nav>");
    }
    let head = format!(
        "<header><div class=\"{bar}\"><span class=\"device\">{}</span>\n\
         <div class=\"tools\">{languages}{switch}</div>{logout}{nav}</div></header>\n",
        escape(header.device)
    );
    let foot = header.image.as_ref().map_or_else(String::new, |(version, built)| {
        format!("<footer><span>{}</span> <span>{}</span></footer>\n",
            ta("k.footer.version", &[version]), ta("k.footer.built", &[built]))
    });
    let theme = header.theme.map_or(String::new(), |t| format!(" data-theme=\"{}\"", escape(t)));
    document
        .replacen(LANG, header.language, 1)
        .replacen(THEME, &theme, 1)
        .replacen(HEADER, &head, 1)
        .replacen(FOOTER, &foot, 1)
}

/// A form that posts to this interface. The fields are HTML.
pub fn form(action: &str, csrf: &str, fields: &str) -> String {
    format!(
        "<form method=\"post\" action=\"{}\">\n<input type=\"hidden\" name=\"csrf\" value=\"{}\">\n\
         {fields}\n</form>\n",
        escape(action),
        escape(csrf)
    )
}

/// A notice above a form.
pub fn message(text: &Msg) -> String {
    format!("<p role=\"alert\"><strong>{}</strong></p>\n", text.html())
}

/// form with a file: the fields arrive in their order, the file last.
pub fn upload_form(action: &str, csrf: &str, fields: &str) -> String {
    form(action, csrf, fields)
        .replacen("method=\"post\"", "method=\"post\" enctype=\"multipart/form-data\"", 1)
}
