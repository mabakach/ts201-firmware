//! The frame of the pages. Everything that comes from outside goes through
//! escape.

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
    ("/", "Übersicht"),
    ("/network", "Netzwerk"),
    ("/users", "Benutzer"),
    ("/shares", "Freigaben"),
    ("/storage", "Platten"),
    ("/system", "System"),
    ("/info", "Info"),
];

/// Where frame() puts what depends on the request. Text from outside is
/// escaped and cannot contain these.
const THEME: &str = "<!--theme-->";
const HEADER: &str = "<!--header-->";

/// A whole page. The title is escaped, the body is HTML.
pub fn page(title: &str, body: &str) -> String {
    let title = escape(title);
    format!(
        "<!doctype html>\n<html lang=\"de\"{THEME}>\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}</title>\n<style>\n{STYLE}</style>\n</head>\n<body>\n{HEADER}<main>\n\
         <h1>{title}</h1>\n{body}\n</main>\n</body>\n</html>\n"
    )
}

/// The section a path belongs to; "/" for everything else.
pub fn section(path: &str) -> &'static str {
    let first = path.split('/').nth(1).unwrap_or_default();
    SECTIONS.iter().map(|s| s.0).find(|s| &s[1..] == first).unwrap_or("/")
}

/// What the header of a page shows.
pub struct Header<'a> {
    pub device: &'a str,
    pub path: &'a str,
    /// The colour mode chosen in this browser; none follows the system.
    pub theme: Option<&'a str>,
    /// The token of the forms shown without a session.
    pub csrf: &'a str,
    /// Navigation and logout only with a session.
    pub logged_in: bool,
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
    let buttons: String = [("auto", "Auto"), ("light", "Hell"), ("dark", "Dunkel")]
        .iter()
        .map(|(mode, label)| {
            format!("<button name=\"mode\" value=\"{mode}\" aria-pressed=\"{}\">{label}</button>", *mode == chosen)
        })
        .collect();
    let switch = form("/theme", header.csrf, &format!(
        "<input type=\"hidden\" name=\"back\" value=\"{}\"><div class=\"theme\" role=\"group\" \
         aria-label=\"Darstellung\">{buttons}</div>", back(header.path)));
    let (mut bar, mut logout, mut nav) = ("bar alone", String::new(), String::new());
    if header.logged_in {
        bar = "bar";
        logout = form("/logout", header.csrf, "<button>Abmelden</button>");
        let current = section(header.path);
        let links: String = SECTIONS
            .iter()
            .map(|(path, label)| {
                let mark = if *path == current { " aria-current=\"page\"" } else { "" };
                format!("<a href=\"{path}\"{mark}>{label}</a>")
            })
            .collect();
        nav = format!("<nav>{links}</nav>");
    }
    let head = format!(
        "<header><div class=\"{bar}\"><span class=\"device\">{}</span>\n{switch}{logout}{nav}</div></header>\n",
        escape(header.device)
    );
    let theme = header.theme.map_or(String::new(), |t| format!(" data-theme=\"{}\"", escape(t)));
    document.replacen(THEME, &theme, 1).replacen(HEADER, &head, 1)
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

/// A notice above a form; nothing for an empty text.
pub fn message(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    format!("<p role=\"alert\"><strong>{}</strong></p>\n", escape(text))
}

/// form with a file: the fields arrive in their order, the file last.
pub fn upload_form(action: &str, csrf: &str, fields: &str) -> String {
    form(action, csrf, fields)
        .replacen("method=\"post\"", "method=\"post\" enctype=\"multipart/form-data\"", 1)
}
