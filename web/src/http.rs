//! As much HTTP as is needed behind lighttpd: one request per connection, forms
//! in application/x-www-form-urlencoded.

use std::io::{BufRead, Read, Write};

const HEAD_LIMIT: u64 = 16 * 1024;
const BODY_LIMIT: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub cookie: Option<String>,
    pub form: Vec<(String, String)>,
}

impl Request {
    /// The value of a form field, empty if it is not there.
    pub fn field(&self, name: &str) -> &str {
        self.form.iter().find(|(key, _)| key == name).map_or("", |(_, value)| value)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: String,
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .filter(|h| bytes[i] == b'%' && h.iter().all(u8::is_ascii_hexdigit))
            .and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                i += 2;
            }
            None if bytes[i] == b'+' => out.push(b' '),
            None => out.push(bytes[i]),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The request, or the status to answer with.
pub fn read(stream: &mut impl BufRead) -> Result<Request, u16> {
    let mut head = stream.by_ref().take(HEAD_LIMIT);
    let mut line = || -> Result<String, u16> {
        let mut text = String::new();
        head.read_line(&mut text).map_err(|_| 400u16)?;
        match text.strip_suffix('\n') {
            Some(text) => Ok(text.trim_end_matches('\r').to_string()),
            None if head.limit() == 0 => Err(413),
            None => Err(400),
        }
    };
    let first = line()?;
    let mut words = first.split(' ');
    let (Some(method), Some(target), Some(_)) = (words.next(), words.next(), words.next()) else {
        return Err(400);
    };
    let mut request = Request {
        method: method.into(),
        path: target.split('?').next().unwrap_or_default().into(),
        cookie: None,
        form: Vec::new(),
    };
    let mut length = 0;
    loop {
        let header = line()?;
        if header.is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            return Err(400);
        };
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse::<usize>().map_err(|_| 400u16)?,
            "cookie" => request.cookie = Some(value.trim().into()),
            _ => {}
        }
    }
    if length > BODY_LIMIT {
        return Err(413);
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).map_err(|_| 400u16)?;
    request.form = String::from_utf8_lossy(&body)
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode(key), decode(value))
        })
        .collect();
    Ok(request)
}

/// Headers that protect every page: no scripts, no frames, forms only to here.
const ALWAYS: [(&str, &str); 6] = [
    ("Content-Type", "text/html; charset=utf-8"),
    ("Content-Security-Policy",
     "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'"),
    ("X-Frame-Options", "DENY"),
    ("X-Content-Type-Options", "nosniff"),
    ("Cache-Control", "no-store"),
    ("Connection", "close"),
];

pub fn write(stream: &mut impl Write, response: &Response) -> std::io::Result<()> {
    let reason = match response.status {
        200 => "OK",
        303 => "See Other",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        413 => "Content Too Large",
        _ => "Error",
    };
    let mut head = format!("HTTP/1.1 {} {reason}\r\n", response.status);
    let headers = ALWAYS.into_iter().chain(response.headers.iter().map(|(k, v)| (*k, v.as_str())));
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", response.body.len()));
    stream.write_all(head.as_bytes())?;
    stream.write_all(response.body.as_bytes())?;
    stream.flush()
}
