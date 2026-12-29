use std::fs;

use ts201_web::http::Request;
use ts201_web::ui::{handle, html, State, System};

struct Fake;
impl System for Fake {}

/// The pages of a device with the given configuration.
fn state(name: &str, config: &str) -> State {
    let root = std::env::temp_dir().join(format!("ts201-ui-{}-{name}", std::process::id()));
    fs::create_dir_all(root.join("config")).unwrap();
    let file = root.join("config/ts201.conf");
    fs::write(&file, config).unwrap();
    State::new(file, root, Box::new(Fake))
}

fn get(state: &mut State, path: &str) -> ts201_web::http::Response {
    let request = Request { method: "GET".into(), path: path.into(), cookie: None, form: vec![] };
    handle(state, &request)
}

#[test]
fn text_is_escaped() {
    assert_eq!(html::escape("<a b=\"&'\">"), "&lt;a b=&quot;&amp;&#39;&quot;&gt;");
    assert!(html::page("<t>", "<p>body</p>").contains("&lt;t&gt;"));
}

#[test]
fn the_start_page_names_the_device() {
    let response = get(&mut state("start", "hostname = box\n"), "/");
    assert_eq!(response.status, 200);
    assert!(response.body.contains("box"), "{}", response.body);
}

#[test]
fn an_unknown_path_is_not_found() {
    assert_eq!(get(&mut state("missing", ""), "/nichts").status, 404);
}
