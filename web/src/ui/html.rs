//! The frame of the pages. Everything that comes from outside goes through
//! escape.

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// A whole page. The title is escaped, the body is HTML.
pub fn page(title: &str, body: &str) -> String {
    let title = escape(title);
    format!(
        "<!doctype html>\n<html lang=\"de\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}</title>\n<style>\n\
         body{{font-family:system-ui,sans-serif;max-width:40rem;margin:2rem auto;padding:0 1rem}}\n\
         </style>\n</head>\n<body>\n<h1>{title}</h1>\n{body}\n</body>\n</html>\n"
    )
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
