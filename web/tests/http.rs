use std::io::Cursor;

use ts201_web::http::{read, write, Response};

fn request(text: &str) -> Result<ts201_web::http::Request, u16> {
    read(&mut Cursor::new(text.as_bytes()))
}

#[test]
fn a_form_is_decoded() {
    let body = "a=%C3%BC+x&b=&c=1%262";
    let text = format!(
        "POST /users?x=1 HTTP/1.1\r\nHost: nas\r\ncookie: session=abc\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let request = request(&text).unwrap();
    assert_eq!((request.method.as_str(), request.path.as_str()), ("POST", "/users"));
    assert_eq!(request.cookie.as_deref(), Some("session=abc"));
    assert_eq!(request.field("a"), "ü x");
    assert_eq!(request.field("b"), "");
    assert_eq!(request.field("c"), "1&2");
    assert_eq!(request.field("missing"), "");
}

#[test]
fn too_much_is_refused() {
    let body = "POST / HTTP/1.1\r\nContent-Length: 65537\r\n\r\n";
    assert_eq!(request(body).unwrap_err(), 413);
    let header = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "x".repeat(20000));
    assert_eq!(request(&header).unwrap_err(), 413);
}

#[test]
fn nonsense_is_refused() {
    for text in ["", "GET\r\n\r\n", "POST / HTTP/1.1\r\nContent-Length: x\r\n\r\n",
                 "POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\na"] {
        assert_eq!(request(text).unwrap_err(), 400, "{text:?}");
    }
}

#[test]
fn a_response_has_its_length_and_the_headers_of_every_page() {
    let response = Response { status: 404, headers: vec![("Location", "/x".into())], body: "ü".into() };
    let mut out = Vec::new();
    write(&mut out, &response).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("HTTP/1.1 404 "), "{text}");
    for line in ["Content-Length: 2\r\n", "Location: /x\r\n", "Cache-Control: no-store\r\n",
                 "X-Frame-Options: DENY\r\n", "form-action 'self'"] {
        assert!(text.contains(line), "{line} in {text}");
    }
    assert!(text.ends_with("\r\n\r\nü"), "{text}");
}

use std::path::{Path, PathBuf};
use ts201_web::http::{read_with, Request, UPLOAD_LIMIT};

const BOUNDARY: &str = "----x7MA4YWxk";

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("ts201-http-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn field(name: &str, value: &str) -> Vec<u8> {
    format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").into_bytes()
}

fn file(content: &[u8]) -> Vec<u8> {
    let head = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"package\"; filename=\"a.update\"\r\n\
         Content-Type: application/octet-stream\r\n\r\n"
    );
    [head.as_bytes(), content, b"\r\n"].concat()
}

fn upload(path: &str, parts: &[Vec<u8>]) -> Vec<u8> {
    let body = [parts.concat(), format!("--{BOUNDARY}--\r\n").into_bytes()].concat();
    let head = format!(
        "POST {path} HTTP/1.1\r\nContent-Type: multipart/form-data; boundary={BOUNDARY}\r\n\
         Content-Length: {}\r\n\r\n",
        body.len()
    );
    [head.into_bytes(), body].concat()
}

/// Take the upload if the token before the file is right.
fn take(data: &[u8], target: &Path) -> Result<Request, u16> {
    read_with(&mut Cursor::new(data), |request| match request.field("csrf") {
        "right" => Ok(target.to_path_buf()),
        _ => Err(403),
    })
}

fn files(directory: &Path) -> usize {
    std::fs::read_dir(directory).unwrap().count()
}

/// Binary data with line ends, long runs without any and things that look
/// almost like the end of the part.
fn content() -> Vec<u8> {
    let mut data: Vec<u8> = (0..300_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    data.extend_from_slice(b"\r\n--\r\n\r\n----x7MA4YWx\r\n\n\r");
    data.extend(std::iter::repeat(b'a').take(200_000));
    data.extend_from_slice(format!("--{BOUNDARY}").as_bytes());
    data.extend_from_slice(b"\r\n");
    data
}

#[test]
fn upload_schreibt_die_datei() {
    let directory = directory("good");
    let target = directory.join("pkg");
    let request = take(&upload("/update", &[field("csrf", "right"), file(&content())]), &target).unwrap();
    assert_eq!(request.upload.as_deref(), Some(target.as_path()));
    assert_eq!(request.field("csrf"), "right");
    assert_eq!(std::fs::read(&target).unwrap(), content());
    assert_eq!(files(&directory), 1);
}

#[test]
fn abgebrochener_upload_hinterlaesst_nichts() {
    let directory = directory("cut");
    let whole = upload("/update", &[field("csrf", "right"), file(&content())]);
    for keep in [whole.len() - 1, whole.len() - 40, whole.len() / 2] {
        assert_eq!(take(&whole[..keep], &directory.join("pkg")).unwrap_err(), 400, "{keep}");
        assert_eq!(files(&directory), 0, "{keep}");
    }
}

#[test]
fn zu_grosser_upload() {
    let directory = directory("big");
    let head = format!(
        "POST /update HTTP/1.1\r\nContent-Type: multipart/form-data; boundary={BOUNDARY}\r\n\
         Content-Length: {}\r\n\r\n",
        UPLOAD_LIMIT + 1
    );
    assert_eq!(take(head.as_bytes(), &directory.join("pkg")).unwrap_err(), 413);
    assert_eq!(files(&directory), 0);
}

#[test]
fn abgelehnt_vor_dem_schreiben() {
    let directory = directory("refused");
    let data = upload("/update", &[field("csrf", "wrong"), file(&content())]);
    let mut stream = Cursor::new(&data[..]);
    let result = read_with(&mut stream, |_| Err(409));
    assert_eq!(result.unwrap_err(), 409);
    // Read to the end, or lighttpd could not take the answer.
    assert_eq!(stream.position(), data.len() as u64);
    assert_eq!(files(&directory), 0);
}

#[test]
fn token_fehlt_oder_nach_der_datei() {
    let directory = directory("token");
    for parts in [vec![file(b"x")], vec![file(b"x"), field("csrf", "right")]] {
        let error = take(&upload("/update", &parts), &directory.join("pkg")).unwrap_err();
        assert!(error == 403 || error == 400, "{error}");
        assert_eq!(files(&directory), 0);
    }
}

#[test]
fn andere_adresse_bleibt_bei_64_kib() {
    let directory = directory("other");
    let data = upload("/users/add", &[field("csrf", "right"), file(&content())]);
    assert_eq!(take(&data, &directory.join("pkg")).unwrap_err(), 413);
    assert_eq!(files(&directory), 0);
}
