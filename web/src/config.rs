//! The configuration file /config/ts201.conf. Only what passes these checks
//! ever reaches the configuration of a service. Format: docs/konfiguration.md.

use std::net::Ipv4Addr;

use crate::i18n::Msg;
use crate::timezone;

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub hostname: String,
    pub network: Network,
    pub ssh: Ssh,
    /// Time servers.
    pub ntp: Vec<String>,
    /// A zone of timezone::ZONES.
    pub zone: String,
    pub users: Vec<User>,
    pub groups: Vec<Group>,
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

/// Users named together; in the rights of a share it is written "@name".
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    pub members: Vec<String>,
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
    pub message: Msg,
}

/// Accounts of the system itself. "nas" is the account all file access uses.
const RESERVED_USERS: [&str; 11] = [
    "root", "nas", "daemon", "bin", "sys", "sync", "mail", "www-data", "operator", "nobody",
    "sshd",
];
/// Groups of the system image: a second one of the name would stand in
/// /etc/group.
const RESERVED_GROUPS: [&str; 26] = [
    "adm", "audio", "avahi", "avahi-autoipd", "cdrom", "dialout", "disk", "floppy", "kmem", "lock",
    "lp", "netdev", "plugdev", "staff", "tape", "tty", "users", "utmp", "video", "wheel", "input",
    "kvm", "render", "sgx", "shadow", "messagebus",
];
/// Section names with a meaning of their own in the SMB server.
const RESERVED_SHARES: [&str; 4] = ["root", "nas", "global", "homes"];
const NTP_DEFAULT: &str = "pool.ntp.org";
const UTC: &str = "UTC";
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
    Group,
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

impl Config {
    /// The users a list of rights means: groups replaced by their members, each
    /// user once.
    pub fn members(&self, list: &[String]) -> Vec<String> {
        let mut users: Vec<String> = Vec::new();
        for name in list {
            let named = match name.strip_prefix('@') {
                Some(group) => {
                    self.groups.iter().find(|g| g.name == group).map_or(&[][..], |g| &g.members)
                }
                None => std::slice::from_ref(name),
            };
            for user in named {
                if !users.contains(user) {
                    users.push(user.clone());
                }
            }
        }
        users
    }
}

pub fn parse(text: &str) -> Result<Config, Vec<Error>> {
    let mut config = Config {
        hostname: "ts201".into(),
        network: Network::Dhcp { fallback: default_address() },
        ssh: Ssh { enabled: true, keys: Vec::new() },
        ntp: Vec::new(),
        zone: UTC.into(),
        users: Vec::new(),
        groups: Vec::new(),
        shares: Vec::new(),
    };
    let mut errors = Vec::new();
    let mut network = NetworkKeys::default();
    // Per user: line of the section, whether a uid line was seen.
    let mut user_lines: Vec<(usize, bool)> = Vec::new();
    // Names used in rw and ro, checked once all users are known.
    let mut mentions: Vec<(usize, String)> = Vec::new();
    // Members of groups, checked the same way, and the lines of the groups.
    let mut members: Vec<(usize, String)> = Vec::new();
    let mut group_lines: Vec<usize> = Vec::new();
    let mut section = Section::Top;

    for (number, raw) in text.lines().enumerate() {
        let number = number + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut wrong = |key: &str, values: &[&str]| {
            errors.push(Error { line: number, message: Msg::new(key, values) })
        };

        if let Some(header) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = match header.split_once(' ') {
                None if header == "network" => Section::Network,
                None if header == "ssh" => Section::Ssh,
                None if header == "time" => Section::Time,
                Some(("user", name)) => {
                    if !valid_name(name) || RESERVED_USERS.contains(&name) {
                        wrong("k.config.user_name", &[name]);
                    } else if config.users.iter().any(|u| u.name == name) {
                        wrong("k.config.user_twice", &[name]);
                    }
                    config.users.push(User { name: name.into(), uid: 0 });
                    user_lines.push((number, false));
                    Section::User
                }
                Some(("group", name)) => {
                    let reserved = RESERVED_USERS.contains(&name) || RESERVED_GROUPS.contains(&name);
                    if !valid_name(name) || reserved {
                        wrong("k.config.group_name", &[name]);
                    } else if config.groups.iter().any(|g| g.name == name) {
                        wrong("k.config.group_twice", &[name]);
                    }
                    config.groups.push(Group { name: name.into(), members: vec![] });
                    group_lines.push(number);
                    Section::Group
                }
                Some(("share", name)) => {
                    if !valid_name(name) || RESERVED_SHARES.contains(&name) {
                        wrong("k.config.share_name", &[name]);
                    } else if config.shares.iter().any(|s| s.name == name) {
                        wrong("k.config.share_twice", &[name]);
                    }
                    let share = Share { name: name.into(), volume: 1, rw: vec![], ro: vec![] };
                    config.shares.push(share);
                    Section::Share
                }
                _ => {
                    wrong("k.config.section", &[header]);
                    Section::Unknown
                }
            };
            continue;
        }
        if matches!(section, Section::Unknown) {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            wrong("k.config.expected", &[]);
            continue;
        };
        let (key, value) = (key.trim(), value.trim());

        match (section, key) {
            (Section::Top, "hostname") => {
                if !valid_hostname(value) {
                    wrong("k.config.hostname", &[]);
                }
                config.hostname = value.into();
            }
            (Section::Network, "mode") => match value {
                "dhcp" => network.mode = Some((false, number)),
                "static" => network.mode = Some((true, number)),
                _ => wrong("k.config.mode", &[]),
            },
            (Section::Network, "address") => {
                let parsed = address_with_prefix(value);
                if parsed.is_none() {
                    wrong("k.config.address", &[]);
                }
                network.address = Some(parsed);
            }
            (Section::Network, "gateway") => {
                let parsed = value.parse().ok();
                if parsed.is_none() {
                    wrong("k.config.gateway", &[]);
                }
                network.gateway = Some(parsed);
            }
            (Section::Network, "dns") => {
                for word in names(value) {
                    match word.parse() {
                        Ok(address) => network.dns.push(address),
                        Err(_) => wrong("k.config.dns", &[&word]),
                    }
                }
            }
            (Section::Ssh, "enabled") => match value {
                "yes" => config.ssh.enabled = true,
                "no" => config.ssh.enabled = false,
                _ => wrong("k.config.enabled", &[]),
            },
            (Section::Ssh, "key") => {
                if !valid_key(value) {
                    wrong("k.config.key", &[]);
                }
                config.ssh.keys.push(value.into());
            }
            (Section::Time, "server") => {
                if !valid_server(value) {
                    wrong("k.config.server", &[]);
                }
                config.ntp.push(value.into());
            }
            (Section::Time, "zone") => {
                if timezone::rule(value).is_none() {
                    wrong("k.config.zone", &[value]);
                }
                config.zone = value.into();
            }
            (Section::User, "uid") => {
                let index = config.users.len() - 1;
                user_lines[index].1 = true;
                match value.parse().ok().filter(|uid| UIDS.contains(uid)) {
                    Some(uid) => {
                        if config.users.iter().any(|u| u.uid == uid) {
                            wrong("k.config.uid_twice", &[value]);
                        }
                        config.users[index].uid = uid;
                    }
                    None => wrong("k.config.uid", &[]),
                }
            }
            (Section::Group, "members") => {
                let list = names(value);
                members.extend(list.iter().map(|name| (number, name.clone())));
                config.groups.last_mut().expect("in a group section").members = list;
            }
            (Section::Share, "volume") => {
                let share = config.shares.last_mut().expect("in a share section");
                match value {
                    "1" => share.volume = 1,
                    "2" => share.volume = 2,
                    _ => wrong("k.config.volume", &[]),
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
            _ => wrong("k.config.unknown_key", &[key]),
        }
    }

    for (user, (line, has_uid)) in config.users.iter().zip(user_lines) {
        if !has_uid {
            errors.push(Error { line, message: Msg::new("k.config.no_uid", &[&user.name]) });
        }
    }
    let user = |name: &str| config.users.iter().any(|u| u.name == name);
    // Every user has a group of the same name in the system.
    for (group, line) in config.groups.iter().zip(group_lines) {
        if user(&group.name) {
            errors.push(Error { line, message: Msg::new("k.config.group_user", &[&group.name]) });
        }
    }
    for (line, name) in members {
        if !user(&name) {
            errors.push(Error { line, message: Msg::new("k.config.unknown_user", &[&name]) });
        }
    }
    for (line, name) in mentions {
        match name.strip_prefix('@') {
            Some(group) if !config.groups.iter().any(|g| g.name == group) => {
                errors.push(Error { line, message: Msg::new("k.config.unknown_group", &[group]) });
            }
            None if !user(&name) => {
                errors.push(Error { line, message: Msg::new("k.config.unknown_user", &[&name]) });
            }
            _ => {}
        }
    }
    let is_static = matches!(network.mode, Some((true, _)));
    if let Some((true, line)) = network.mode {
        if network.address.is_none() || network.gateway.is_none() {
            let message = Msg::new("k.config.static", &[]);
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
    if config.ntp != [NTP_DEFAULT] || config.zone != UTC {
        lines.push("[time]".into());
        if config.zone != UTC {
            lines.push(format!("zone = {}", config.zone));
        }
        if config.ntp != [NTP_DEFAULT] {
            lines.extend(config.ntp.iter().map(|server| format!("server = {server}")));
        }
    }
    for user in &config.users {
        lines.push(format!("[user {}]", user.name));
        lines.push(format!("uid = {}", user.uid));
    }
    for group in &config.groups {
        lines.push(format!("[group {}]", group.name));
        if !group.members.is_empty() {
            lines.push(format!("members = {}", group.members.join(" ")));
        }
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
