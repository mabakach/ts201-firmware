//! The time zones the device offers, each as the POSIX rule that says when the
//! clocks change. The image carries no time zone database: /etc/localtime is a
//! file of this one rule.

/// Names of the time zone database and their rules, from tzdata.
pub const ZONES: [(&str, &str); 49] = [
    ("UTC", "UTC0"),
    ("Europe/London", "GMT0BST,M3.5.0/1,M10.5.0"),
    ("Europe/Dublin", "IST-1GMT0,M10.5.0,M3.5.0/1"),
    ("Europe/Lisbon", "WET0WEST,M3.5.0/1,M10.5.0"),
    ("Europe/Zurich", "CET-1CEST,M3.5.0,M10.5.0/3"),
    ("Europe/Berlin", "CET-1CEST,M3.5.0,M10.5.0/3"),
    ("Europe/Vienna", "CET-1CEST,M3.5.0,M10.5.0/3"),
    ("Europe/Paris", "CET-1CEST,M3.5.0,M10.5.0/3"),
    ("Europe/Amsterdam", "CET-1CEST,M3.5.0,M10.5.0/3"),
    ("Europe/Brussels", "CET-1CEST,M3.5.0,M10.5.0/3"),
    ("Europe/Madrid", "CET-1CEST,M3.5.0,M10.5.0/3"),
    ("Europe/Rome", "CET-1CEST,M3.5.0,M10.5.0/3"),
    ("Europe/Stockholm", "CET-1CEST,M3.5.0,M10.5.0/3"),
    ("Europe/Oslo", "CET-1CEST,M3.5.0,M10.5.0/3"),
    ("Europe/Copenhagen", "CET-1CEST,M3.5.0,M10.5.0/3"),
    ("Europe/Warsaw", "CET-1CEST,M3.5.0,M10.5.0/3"),
    ("Europe/Prague", "CET-1CEST,M3.5.0,M10.5.0/3"),
    ("Europe/Athens", "EET-2EEST,M3.5.0/3,M10.5.0/4"),
    ("Europe/Helsinki", "EET-2EEST,M3.5.0/3,M10.5.0/4"),
    ("Europe/Bucharest", "EET-2EEST,M3.5.0/3,M10.5.0/4"),
    ("Europe/Istanbul", "<+03>-3"),
    ("Europe/Moscow", "MSK-3"),
    ("America/Halifax", "AST4ADT,M3.2.0,M11.1.0"),
    ("America/New_York", "EST5EDT,M3.2.0,M11.1.0"),
    ("America/Chicago", "CST6CDT,M3.2.0,M11.1.0"),
    ("America/Denver", "MST7MDT,M3.2.0,M11.1.0"),
    ("America/Phoenix", "MST7"),
    ("America/Los_Angeles", "PST8PDT,M3.2.0,M11.1.0"),
    ("America/Anchorage", "AKST9AKDT,M3.2.0,M11.1.0"),
    ("America/Mexico_City", "CST6"),
    ("America/Bogota", "<-05>5"),
    ("America/Sao_Paulo", "<-03>3"),
    ("America/Argentina/Buenos_Aires", "<-03>3"),
    ("Africa/Lagos", "WAT-1"),
    ("Africa/Cairo", "EET-2EEST,M4.5.5/0,M10.5.4/24"),
    ("Africa/Johannesburg", "SAST-2"),
    ("Africa/Nairobi", "EAT-3"),
    ("Asia/Jerusalem", "IST-2IDT,M3.4.4/26,M10.5.0"),
    ("Asia/Dubai", "<+04>-4"),
    ("Asia/Karachi", "PKT-5"),
    ("Asia/Kolkata", "IST-5:30"),
    ("Asia/Bangkok", "<+07>-7"),
    ("Asia/Shanghai", "CST-8"),
    ("Asia/Singapore", "<+08>-8"),
    ("Asia/Tokyo", "JST-9"),
    ("Australia/Perth", "AWST-8"),
    ("Australia/Adelaide", "ACST-9:30ACDT,M10.1.0,M4.1.0/3"),
    ("Australia/Sydney", "AEST-10AEDT,M10.1.0,M4.1.0/3"),
    ("Pacific/Auckland", "NZST-12NZDT,M9.5.0,M4.1.0/3"),
];

/// The rule of a zone.
pub fn rule(name: &str) -> Option<&'static str> {
    ZONES.iter().find(|z| z.0 == name).map(|z| z.1)
}

/// A TZif file (RFC 8536) of version 2 that says nothing but the rule. It has
/// one change of time long ago, because the C library reads the rule only for
/// times after the last one.
pub fn tzif(rule: &str) -> Vec<u8> {
    let mut data = Vec::new();
    let mut header = |data: &mut Vec<u8>, changes: u32| {
        data.extend_from_slice(b"TZif2");
        data.extend_from_slice(&[0; 15]);
        // UT and standard indicators, leap seconds, changes, types, letters.
        for count in [0, 0, 0, changes, 1, 4] {
            data.extend_from_slice(&u32::to_be_bytes(count));
        }
    };
    // Offset 0, no summer time, and its name at letter 0.
    let utc = [0, 0, 0, 0, 0, 0];
    // The part for old readers, then the one with 64 bit times.
    header(&mut data, 0);
    data.extend_from_slice(&utc);
    data.extend_from_slice(b"UTC\0");
    header(&mut data, 1);
    data.extend_from_slice(&i64::from(i32::MIN).to_be_bytes());
    data.push(0);
    data.extend_from_slice(&utc);
    data.extend_from_slice(b"UTC\0");
    data.push(b'\n');
    data.extend_from_slice(rule.as_bytes());
    data.push(b'\n');
    data
}
