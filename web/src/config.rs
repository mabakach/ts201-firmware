//! The configuration file /config/ts201.conf. Only what passes these checks
//! ever reaches the configuration of a service. Format: docs/konfiguration.md.

use std::net::Ipv4Addr;

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub hostname: String,
    pub network: Network,
    pub ssh: Ssh,
    /// Time servers.
    pub ntp: Vec<String>,
    pub users: Vec<User>,
    pub shares: Vec<Share>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Network {
    /// The fallback is used while no DHCP server answers.
    Dhcp { fallback: Address },
    Static(Address),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Address {
    pub address: Ipv4Addr,
    pub prefix: u8,
    pub gateway: Ipv4Addr,
    pub dns: Vec<Ipv4Addr>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ssh {
    pub enabled: bool,
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct User {
    pub name: String,
    pub uid: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Share {
    pub name: String,
    pub volume: u8,
    pub rw: Vec<String>,
    pub ro: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub line: usize,
    pub message: String,
}

/// Accounts of the system itself. "nas" is the account all file access uses.
const RESERVED_USERS: [&str; 11] = [
    "root", "nas", "daemon", "bin", "sys", "sync", "mail", "www-data", "operator", "nobody",
    "sshd",
];
/// Section names with a meaning of their own in the SMB server.
const RESERVED_SHARES: [&str; 4] = ["root", "nas", "global", "homes"];
const NTP_DEFAULT: &str = "pool.ntp.org";
const UIDS: std::ops::RangeInclusive<u32> = 1000..=60000;
/// Set when the image is built (local/network.conf), checked by build.rs.
const FALLBACK_ADDRESS: Option<&str> = option_env!("TS201_FALLBACK_ADDRESS");
const FALLBACK_GATEWAY: Option<&str> = option_env!("TS201_FALLBACK_GATEWAY");
const FALLBACK_DNS: Option<&str> = option_env!("TS201_FALLBACK_DNS");

#[derive(Clone, Copy)]
enum Section {
    Top,
    Network,
    Ssh,
    Time,
    User,
    Share,
    Unknown,
}

#[derive(Default)]
struct NetworkKeys {
    mode: Option<(bool, usize)>,
    address: Option<Option<(Ipv4Addr, u8)>>,
    gateway: Option<Option<Ipv4Addr>>,
    dns: Vec<Ipv4Addr>,
}

/// Whether the text may be the name of a user or share at all.
pub fn valid_name(name: &str) -> bool {
    name.len() <= 32
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-".contains(c))
}

fn valid_hostname(name: &str) -> bool {
    (1..=63).contains(&name.len())
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// A host name or an address: it becomes an argument of ntpd.
fn valid_server(name: &str) -> bool {
    (1..=253).contains(&name.len())
        && !name.starts_with('-')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c))
}

/// Whether the text is a public key dropbear may take.
pub fn valid_key(key: &str) -> bool {
    ["ssh-ed25519 ", "ssh-rsa "].iter().any(|kind| {
        key.strip_prefix(kind).is_some_and(|rest| !rest.trim().is_empty())
    }) && !key.chars().any(char::is_control)
}

fn address_with_prefix(text: &str) -> Option<(Ipv4Addr, u8)> {
    let (address, prefix) = text.split_once('/')?;
    let prefix = prefix.parse().ok().filter(|p| (1..=32).contains(p))?;
    Some((address.parse().ok()?, prefix))
}

/// The fallback address of this image.
pub fn default_address() -> Address {
    let built = |value: Option<&'static str>, default| value.filter(|v| !v.is_empty()).unwrap_or(default);
    let (address, prefix) = address_with_prefix(built(FALLBACK_ADDRESS, "192.168.1.50/24"))
        .expect("checked by build.rs");
    let parse = |text: &str| text.parse().expect("checked by build.rs");
    Address {
        address,
        prefix,
        gateway: parse(built(FALLBACK_GATEWAY, "192.168.1.1")),
        dns: built(FALLBACK_DNS, "192.168.1.1 9.9.9.9").split_whitespace().map(parse).collect(),
    }
}

fn names(list: &str) -> Vec<String> {
    list.split([' ', ',', '\t']).filter(|w| !w.is_empty()).map(String::from).collect()
}

pub fn parse(text: &str) -> Result<Config, Vec<Error>> {
    let mut config = Config {
        hostname: "ts201".into(),
        network: Network::Dhcp { fallback: default_address() },
        ssh: Ssh { enabled: true, keys: Vec::new() },
        ntp: Vec::new(),
        users: Vec::new(),
        shares: Vec::new(),
    };
    let mut errors = Vec::new();
    let mut network = NetworkKeys::default();
    // Per user: line of the section, whether a uid line was seen.
    let mut user_lines: Vec<(usize, bool)> = Vec::new();
    // Names used in rw and ro, checked once all users are known.
    let mut mentions: Vec<(usize, String)> = Vec::new();
    let mut section = Section::Top;

    for (number, raw) in text.lines().enumerate() {
        let number = number + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut wrong = |message: String| errors.push(Error { line: number, message });

        if let Some(header) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = match header.split_once(' ') {
                None if header == "network" => Section::Network,
                None if header == "ssh" => Section::Ssh,
                None if header == "time" => Section::Time,
                Some(("user", name)) => {
                    if !valid_name(name) || RESERVED_USERS.contains(&name) {
                        wrong(format!("user name not allowed: {name}"));
                    } else if config.users.iter().any(|u| u.name == name) {
                        wrong(format!("user {name} exists twice"));
                    }
                    config.users.push(User { name: name.into(), uid: 0 });
                    user_lines.push((number, false));
                    Section::User
                }
                Some(("share", name)) => {
                    if !valid_name(name) || RESERVED_SHARES.contains(&name) {
                        wrong(format!("share name not allowed: {name}"));
                    } else if config.shares.iter().any(|s| s.name == name) {
                        wrong(format!("share {name} exists twice"));
                    }
                    let share = Share { name: name.into(), volume: 1, rw: vec![], ro: vec![] };
                    config.shares.push(share);
                    Section::Share
                }
                _ => {
                    wrong(format!("unknown section: [{header}]"));
                    Section::Unknown
                }
            };
            continue;
        }
        if matches!(section, Section::Unknown) {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            wrong("expected: key = value".into());
            continue;
        };
        let (key, value) = (key.trim(), value.trim());

        match (section, key) {
            (Section::Top, "hostname") => {
                if !valid_hostname(value) {
                    wrong("hostname: letters, digits and '-' only".into());
                }
                config.hostname = value.into();
            }
            (Section::Network, "mode") => match value {
                "dhcp" => network.mode = Some((false, number)),
                "static" => network.mode = Some((true, number)),
                _ => wrong("mode: dhcp or static".into()),
            },
            (Section::Network, "address") => {
                let parsed = address_with_prefix(value);
                if parsed.is_none() {
                    wrong("address: like 192.168.1.20/24".into());
                }
                network.address = Some(parsed);
            }
            (Section::Network, "gateway") => {
                let parsed = value.parse().ok();
                if parsed.is_none() {
                    wrong("gateway: an IPv4 address".into());
                }
                network.gateway = Some(parsed);
            }
            (Section::Network, "dns") => {
                for word in names(value) {
                    match word.parse() {
                        Ok(address) => network.dns.push(address),
                        Err(_) => wrong(format!("dns: not an IPv4 address: {word}")),
                    }
                }
            }
            (Section::Ssh, "enabled") => match value {
                "yes" => config.ssh.enabled = true,
                "no" => config.ssh.enabled = false,
                _ => wrong("enabled: yes or no".into()),
            },
            (Section::Ssh, "key") => {
                if !valid_key(value) {
                    wrong("key: an ssh-ed25519 or ssh-rsa public key".into());
                }
                config.ssh.keys.push(value.into());
            }
            (Section::Time, "server") => {
                if !valid_server(value) {
                    wrong("server: a host name or an address".into());
                }
                config.ntp.push(value.into());
            }
            (Section::User, "uid") => {
                let index = config.users.len() - 1;
                user_lines[index].1 = true;
                match value.parse().ok().filter(|uid| UIDS.contains(uid)) {
                    Some(uid) => {
                        if config.users.iter().any(|u| u.uid == uid) {
                            wrong(format!("uid {uid} is used twice"));
                        }
                        config.users[index].uid = uid;
                    }
                    None => wrong("uid: a number from 1000 to 60000".into()),
                }
            }
            (Section::Share, "volume") => {
                let share = config.shares.last_mut().expect("in a share section");
                match value {
                    "1" => share.volume = 1,
                    "2" => share.volume = 2,
                    _ => wrong("volume: 1 or 2".into()),
                }
            }
            (Section::Share, "rw" | "ro") => {
                let share = config.shares.last_mut().expect("in a share section");
                let list = names(value);
                mentions.extend(list.iter().map(|name| (number, name.clone())));
                if key == "rw" {
                    share.rw = list;
                } else {
                    share.ro = list;
                }
            }
            _ => wrong(format!("unknown key: {key}")),
        }
    }

    for (user, (line, has_uid)) in config.users.iter().zip(user_lines) {
        if !has_uid {
            errors.push(Error { line, message: format!("user {}: no uid", user.name) });
        }
    }
    for (line, name) in mentions {
        if !config.users.iter().any(|u| u.name == name) {
            errors.push(Error { line, message: format!("unknown user: {name}") });
        }
    }
    let is_static = matches!(network.mode, Some((true, _)));
    if let Some((true, line)) = network.mode {
        if network.address.is_none() || network.gateway.is_none() {
            let message = "static needs address and gateway".into();
            errors.push(Error { line, message });
        }
    }
    // What the file does not say comes from the default; a fixed address has no
    // default name servers.
    let mut chosen = default_address();
    if let Some(Some((address, prefix))) = network.address {
        (chosen.address, chosen.prefix) = (address, prefix);
    }
    if let Some(Some(gateway)) = network.gateway {
        chosen.gateway = gateway;
    }
    if is_static || !network.dns.is_empty() {
        chosen.dns = network.dns;
    }
    config.network = if is_static {
        Network::Static(chosen)
    } else {
        Network::Dhcp { fallback: chosen }
    };

    if config.ntp.is_empty() {
        config.ntp.push(NTP_DEFAULT.into());
    }
    if errors.is_empty() {
        Ok(config)
    } else {
        errors.sort_by_key(|e| e.line);
        Err(errors)
    }
}

/// The inverse of parse.
pub fn serialize(config: &Config) -> String {
    let mut lines = vec![format!("hostname = {}", config.hostname), "[network]".into()];
    // Only what differs from the default is written for a fallback: the file
    // must not freeze the values of one image.
    let (mode, set, default) = match &config.network {
        Network::Dhcp { fallback } => ("dhcp", fallback, Some(default_address())),
        Network::Static(address) => ("static", address, None),
    };
    let default = default.as_ref();
    lines.push(format!("mode = {mode}"));
    if default.is_none_or(|d| (d.address, d.prefix) != (set.address, set.prefix)) {
        lines.push(format!("address = {}/{}", set.address, set.prefix));
    }
    if default.is_none_or(|d| d.gateway != set.gateway) {
        lines.push(format!("gateway = {}", set.gateway));
    }
    if default.is_none_or(|d| d.dns != set.dns) && !set.dns.is_empty() {
        let list: Vec<String> = set.dns.iter().map(Ipv4Addr::to_string).collect();
        lines.push(format!("dns = {}", list.join(" ")));
    }
    lines.push("[ssh]".into());
    lines.push(format!("enabled = {}", if config.ssh.enabled { "yes" } else { "no" }));
    lines.extend(config.ssh.keys.iter().map(|key| format!("key = {key}")));
    if config.ntp != [NTP_DEFAULT] {
        lines.push("[time]".into());
        lines.extend(config.ntp.iter().map(|server| format!("server = {server}")));
    }
    for user in &config.users {
        lines.push(format!("[user {}]", user.name));
        lines.push(format!("uid = {}", user.uid));
    }
    for share in &config.shares {
        lines.push(format!("[share {}]", share.name));
        lines.push(format!("volume = {}", share.volume));
        for (key, list) in [("rw", &share.rw), ("ro", &share.ro)] {
            if !list.is_empty() {
                lines.push(format!("{key} = {}", list.join(" ")));
            }
        }
    }
    lines.join("\n") + "\n"
}
