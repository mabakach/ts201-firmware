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
