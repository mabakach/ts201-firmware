//! A wrong fallback value of local/network.conf stops the build, instead of
//! leaving a device that cannot be reached.

use std::net::Ipv4Addr;

fn address(text: &str) -> bool {
    text.parse::<Ipv4Addr>().is_ok()
}

/// The list of the language files, so that a new file is a new language.
fn languages() {
    let directory = std::path::Path::new("lang").canonicalize().expect("web/lang");
    println!("cargo:rerun-if-changed=lang");
    let mut files: Vec<_> = std::fs::read_dir(directory)
        .expect("web/lang")
        .map(|entry| entry.expect("web/lang").path())
        .filter(|path| path.extension().is_some_and(|e| e == "properties"))
        .collect();
    files.sort();
    let list: String = files
        .iter()
        .map(|path| {
            let code = path.file_stem().expect("a name").to_string_lossy();
            format!("({code:?}, include_str!({path:?})),\n")
        })
        .collect();
    let out = std::env::var("OUT_DIR").expect("set by cargo");
    let text = format!("pub const LANGUAGES: &[(&str, &str)] = &[\n{list}];\n");
    std::fs::write(std::path::Path::new(&out).join("languages.rs"), text).expect("OUT_DIR");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    languages();
    let checks: [(&str, fn(&str) -> bool); 3] = [
        ("TS201_FALLBACK_ADDRESS", |v| {
            v.split_once('/').is_some_and(|(a, p)| {
                address(a) && p.parse().is_ok_and(|p: u8| (1..=32).contains(&p))
            })
        }),
        ("TS201_FALLBACK_GATEWAY", address),
        ("TS201_FALLBACK_DNS", |v| v.split_whitespace().all(address)),
    ];
    for (name, valid) in checks {
        println!("cargo:rerun-if-env-changed={name}");
        let value = std::env::var(name).unwrap_or_default();
        if !value.is_empty() && !valid(&value) {
            eprintln!("{name}: not an address: {value}");
            std::process::exit(1);
        }
    }
}
