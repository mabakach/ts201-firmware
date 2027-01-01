//! As much HTTP as is needed behind lighttpd: one request per connection, forms
//! in application/x-www-form-urlencoded, and one upload as multipart/form-data.

use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

const HEAD_LIMIT: u64 = 16 * 1024;
const BODY_LIMIT: usize = 64 * 1024;
/// The one address a file may be sent to, and how large it may be.
const UPLOAD_PATH: &str = "/update";
pub const UPLOAD_LIMIT: u64 = 16 * 1024 * 1024;
/// How much of a file is held in memory at once.
const PIECE: u64 = 64 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub cookie: Option<String>,
    /// The Accept-Language header.
    pub language: Option<String>,
    pub form: Vec<(String, String)>,
    /// Where the file sent with the form was written to.
    pub upload: Option<PathBuf>,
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

/// A request with a form, or the status to answer with.
pub fn read(stream: &mut impl BufRead) -> Result<Request, u16> {
    read_with(stream, |_| Err(403))
}

/// read, which also takes the file of an upload. accept sees the request with
/// the fields sent before the file and names where to write it, or refuses.
pub fn read_with(
    stream: &mut impl BufRead,
    accept: impl FnOnce(&Request) -> Result<PathBuf, u16>,
) -> Result<Request, u16> {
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
        language: None,
        form: Vec::new(),
        upload: None,
    };
    let mut length = 0;
    let mut boundary = None;
    loop {
        let header = line()?;
        if header.is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            return Err(400);
        };
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse::<u64>().map_err(|_| 400u16)?,
            "content-type" if value.trim().starts_with("multipart/form-data") => {
                boundary = value
                    .split_once("boundary=")
                    .map(|(_, b)| b.trim().trim_matches('"').to_string())
                    .filter(|b| !b.is_empty() && b.len() <= 200);
            }
            "cookie" => request.cookie = Some(value.trim().into()),
            "accept-language" => request.language = Some(value.trim().into()),
            _ => {}
        }
    }
    if let Some(boundary) = boundary.filter(|_| request.method == "POST" && request.path == UPLOAD_PATH) {
        if length > UPLOAD_LIMIT {
            return Err(413);
        }
        let mut body = stream.take(length);
        let result = multipart(&mut body, &format!("--{boundary}"), &mut request, accept);
        // Whatever the result: lighttpd has to get rid of the body first.
        let _ = std::io::copy(&mut body, &mut std::io::sink());
        return result.map(|()| request);
    }
    if length > BODY_LIMIT as u64 {
        return Err(413);
    }
    let mut body = vec![0; length as usize];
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

fn line(body: &mut impl BufRead) -> Result<String, u16> {
    let mut text = String::new();
    body.by_ref().take(HEAD_LIMIT).read_line(&mut text).map_err(|_| 400u16)?;
    text.strip_suffix("\r\n").map(String::from).ok_or(400)
}

/// The fields of the form and then the file, which has to be the last part.
fn multipart(
    body: &mut impl BufRead,
    delimiter: &str,
    request: &mut Request,
    accept: impl FnOnce(&Request) -> Result<PathBuf, u16>,
) -> Result<(), u16> {
    if line(body)? != delimiter {
        return Err(400);
    }
    let mut room = BODY_LIMIT;
    loop {
        let (mut name, mut is_file) = (None, false);
        loop {
            let header = line(body)?;
            if header.is_empty() {
                break;
            }
            if header.to_ascii_lowercase().starts_with("content-disposition:") {
                is_file = header.contains("; filename=");
                name = header.split("; name=\"").nth(1).and_then(|r| r.split('"').next()).map(String::from);
            }
        }
        let name = name.ok_or(400u16)?;
        if is_file {
            let target = accept(request)?;
            receive(body, delimiter, &target)?;
            request.upload = Some(target);
            return Ok(());
        }
        let mut value = Vec::new();
        let last = part(body, delimiter, &mut value, room)?;
        room -= value.len();
        request.form.push((name, String::from_utf8_lossy(&value).into_owned()));
        if last {
            return Ok(());
        }
    }
}

/// Write the file beside the target and give it its name only when complete.
fn receive(body: &mut impl BufRead, delimiter: &str, target: &Path) -> Result<(), u16> {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let mut name = target.as_os_str().to_os_string();
    name.push(format!(".{}.part", NUMBER.fetch_add(1, Ordering::Relaxed)));
    let partial = PathBuf::from(name);
    let mut write = || -> Result<(), u16> {
        // A full /tmp counts as too large.
        let mut file = std::io::BufWriter::new(std::fs::File::create(&partial).map_err(|_| 413u16)?);
        if !part(body, delimiter, &mut file, UPLOAD_LIMIT as usize)? {
            return Err(400);
        }
        file.flush().map_err(|_| 413u16)?;
        std::fs::rename(&partial, target).map_err(|_| 413u16)
    };
    let result = write();
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

/// Copy the content of one part. It ends before a line with the delimiter; the
/// line end before that line belongs to the delimiter. True for the last part.
fn part(
    body: &mut impl BufRead,
    delimiter: &str,
    out: &mut impl Write,
    limit: usize,
) -> Result<bool, u16> {
    let mut piece = Vec::new();
    // A line end that may turn out to belong to the delimiter.
    let mut held: &[u8] = b"";
    let mut written = 0;
    let mut line_start = true;
    loop {
        piece.clear();
        body.by_ref().take(PIECE).read_until(b'\n', &mut piece).map_err(|_| 400u16)?;
        if piece.is_empty() {
            return Err(400);
        }
        if line_start && held == b"\r\n" {
            match piece.strip_prefix(delimiter.as_bytes()) {
                Some(b"\r\n") => return Ok(false),
                Some(b"--\r\n" | b"--") => return Ok(true),
                _ => {}
            }
        }
        // A piece cut between the two bytes of a line end.
        let mut before = held;
        if before == b"\r" && piece == b"\n" {
            (before, held) = (b"", b"\r\n");
            piece.clear();
        } else {
            held = b"";
        }
        written += before.len() + piece.len();
        if written > limit {
            return Err(413);
        }
        out.write_all(before).map_err(|_| 413u16)?;
        line_start = piece.ends_with(b"\n") || held == b"\r\n";
        if piece.ends_with(b"\r\n") {
            held = b"\r\n";
            piece.truncate(piece.len() - 2);
        } else if piece.ends_with(b"\r") {
            held = b"\r";
            piece.truncate(piece.len() - 1);
        }
        out.write_all(&piece).map_err(|_| 413u16)?;
    }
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
