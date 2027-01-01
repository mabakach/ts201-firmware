use std::fs;
use std::process::Command;

use ts201_web::config::{parse, serialize};
use ts201_web::timezone::{tzif, ZONES};

#[test]
fn the_zone_is_read_and_written() {
    assert_eq!(parse("").unwrap().zone, "UTC");
    let config = parse("[time]\nzone = Europe/Zurich\n").unwrap();
    assert_eq!(config.zone, "Europe/Zurich");
    assert_eq!(parse(&serialize(&config)).unwrap(), config);
    for wrong in ["Europe/Nowhere", "../etc/passwd", "CET-1CEST", ""] {
        assert!(parse(&format!("[time]\nzone = {wrong}\n")).is_err(), "{wrong:?}");
    }
}

/// The rules are the ones of the time zone database of the build machine.
#[test]
fn every_rule_is_the_one_of_the_database() {
    let mut compared = 0;
    for (name, rule) in ZONES {
        let Ok(data) = fs::read(format!("/usr/share/zoneinfo/{name}")) else { continue };
        let last = data[..data.len() - 1].rsplit(|b| *b == b'\n').next().unwrap();
        assert_eq!(*rule, String::from_utf8_lossy(last), "{name}");
        compared += 1;
    }
    assert!(compared == 0 || compared == ZONES.len(), "{compared}");
}

/// What the C library makes of the file, in winter and in summer.
#[test]
fn the_file_gives_the_local_time() {
    let path = std::env::temp_dir().join(format!("ts201-zone-{}", std::process::id()));
    for (zone, winter, summer) in [
        ("UTC", "12:00 UTC", "12:00 UTC"),
        ("Europe/Zurich", "13:00 CET", "14:00 CEST"),
        ("America/New_York", "07:00 EST", "08:00 EDT"),
        ("Asia/Kolkata", "17:30 IST", "17:30 IST"),
        ("Australia/Sydney", "23:00 AEDT", "22:00 AEST"),
    ] {
        let rule = ZONES.iter().find(|z| z.0 == zone).unwrap().1;
        fs::write(&path, tzif(rule)).unwrap();
        for (day, expected) in [("2027-01-15", winter), ("2045-07-15", summer)] {
            let out = Command::new("date")
                .env("TZ", format!(":{}", path.display()))
                .args(["-d", &format!("{day}T12:00:00Z"), "+%H:%M %Z"])
                .output()
                .unwrap();
            if !out.status.success() {
                // A date that does not know -d, as on a Mac.
                return;
            }
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), expected, "{zone} {day}");
        }
    }
    let _ = fs::remove_file(path);
}
