//! A wrong fallback value of local/network.conf stops the build, instead of
//! leaving a device that cannot be reached.

use std::net::Ipv4Addr;

fn address(text: &str) -> bool {
    text.parse::<Ipv4Addr>().is_ok()
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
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
