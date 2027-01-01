//! Turn /config/ts201.conf into the files of the services, under run/ts201.

use std::fs;
use std::io::{ErrorKind, Write};
use std::net::Ipv4Addr;
use std::os::unix::fs::{chown, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::config::{self, Address, Config, Network};
use crate::i18n::Msg;
use crate::timezone;

/// The account all file access uses.
const NAS_UID: u32 = 500;
/// The groups of the configuration get numbers above those of the users.
const GROUP_GIDS: usize = 60001;
const ROOT_LINE: &str = "root:x:0:0:root:/root:/bin/sh\n";

struct Output {
    name: &'static str,
    mode: u32,
    content: String,
}

/// Replace a file as a whole: whoever reads it sees the old or the new one.
pub fn replace_file(path: &Path, mode: u32, content: &str) -> Result<(), String> {
    replace_bytes(path, mode, content.as_bytes())
}

fn replace_bytes(path: &Path, mode: u32, content: &[u8]) -> Result<(), String> {
    let text = |e: std::io::Error| format!("{}: {e}", path.display());
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    name.push(format!(".tmp-{}-{number}", std::process::id()));
    let temporary = path.with_file_name(name);
    let _ = fs::remove_file(&temporary);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&temporary)
        .map_err(text)?;
    let written = file
        .write_all(content)
        .and_then(|()| file.set_permissions(fs::Permissions::from_mode(mode)))
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written.map_err(text)
}

/// The configuration in the file; a missing file is an empty one.
pub fn load(path: &Path) -> Result<Config, Vec<Msg>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(vec![Msg::raw(format!("{}: {e}", path.display()))]),
    };
    config::parse(&text).map_err(|errors| {
        errors.into_iter().map(|e| e.message.at_line(e.line)).collect()
    })
}

/// Lines `name:...` of a password database, without the users that are gone.
pub fn prune_passwords(db: &str, users: &[&str]) -> String {
    db.lines()
        .filter(|line| line.split(':').next().is_some_and(|name| users.contains(&name)))
        .map(|line| format!("{line}\n"))
        .collect()
}

fn mounted(mounts: &str, volume: u8) -> bool {
    let point = format!("/data/vol{volume}");
    mounts.lines().any(|line| line.split(' ').nth(1) == Some(&point))
}

fn smb_conf(config: &Config, root: &Path, warnings: &mut Vec<Msg>) -> Result<String, String> {
    // Small buffers: the device has 128 MB of RAM.
    let mut text = format!(
        "[global]\n\
         \tnetbios name = {name}\n\
         \tserver string = {name}\n\
         \tmap to guest = never\n\
         \tserver min protocol = SMB2_10\n\
         \tsmb2 max read = 1MB\n\
         \tsmb2 max write = 1MB\n\
         \tmax connections = 16\n",
        name = config.hostname
    );
    let mounts = fs::read_to_string(root.join("proc/mounts")).unwrap_or_default();
    for share in &config.shares {
        let name = &share.name;
        let writers = config.members(&share.rw);
        let mut users = writers.clone();
        users.extend(config.members(&share.ro).into_iter().filter(|u| !writers.contains(u)));
        // An empty list of valid users would let every account in.
        if users.is_empty() {
            warnings.push(Msg::new("k.share.skipped_users", &[name]));
            continue;
        }
        if !mounted(&mounts, share.volume) {
            warnings.push(Msg::new("k.share.skipped_volume", &[name, &share.volume.to_string()]));
            continue;
        }
        let path = format!("data/vol{}/{name}", share.volume);
        let directory = root.join(&path);
        // A volume that turned read-only must not stop the network settings.
        if let Err(error) = fs::create_dir_all(&directory) {
            warnings.push(Msg::new("k.share.skipped_error", &[name, &format!("{path}: {error}")]));
            continue;
        }
        // Only root may give the directory away; the system test checks it.
        let _ = chown(&directory, Some(NAS_UID), Some(NAS_UID));
        text.push_str(&format!(
            "[{name}]\n\
             \tpath = /{path}\n\
             \tvalid users = {}\n\
             \twrite list = {}\n\
             \tread only = yes\n\
             \tforce user = nas\n\
             \tforce group = nas\n",
            users.join(", "),
            writers.join(", "),
        ));
    }
    Ok(text)
}

fn netmask(prefix: u8) -> Ipv4Addr {
    Ipv4Addr::from(u32::MAX << (32 - u32::from(prefix)))
}

fn interfaces(config: &Config) -> String {
    let mut text = String::from("auto lo\niface lo inet loopback\n\nauto eth0\n");
    match &config.network {
        // udhcpc is started here and not by ifupdown, which would give up after
        // one round. The comment makes a changed fallback restart the network.
        Network::Dhcp { fallback } => text.push_str(&format!(
            "# fallback {}\n\
             iface eth0 inet manual\n  wait-delay 15\n  \
             up udhcpc -i eth0 -p /run/udhcpc.eth0.pid -t3 -T3 -A30 -b -R \
             -O search -O staticroutes -x hostname:{}\n  \
             down kill $(cat /run/udhcpc.eth0.pid) 2>/dev/null; ip addr flush dev eth0\n",
            fallback_file(fallback).replace('\n', " "),
            config.hostname,
        )),
        Network::Static(Address { address, prefix, gateway, dns }) => {
            text.push_str(&format!(
                "iface eth0 inet static\n  wait-delay 15\n  address {address}\n  \
                 netmask {}\n  gateway {gateway}\n",
                netmask(*prefix)
            ));
            if !dns.is_empty() {
                let lines: Vec<String> = dns.iter().map(|d| format!("nameserver {d}")).collect();
                text.push_str(&format!(
                    "  up printf '%s\\n' '{}' > /etc/resolv.conf\n",
                    lines.join("' '")
                ));
            }
            text.push_str(&format!("  hostname {}\n", config.hostname));
        }
    }
    text
}

/// Read by the udhcpc hook 50-fallback.
fn fallback_file(fallback: &Address) -> String {
    let dns: Vec<String> = fallback.dns.iter().map(Ipv4Addr::to_string).collect();
    format!(
        "ADDRESS={}\nPREFIX={}\nGATEWAY={}\nDNS=\"{}\"\n",
        fallback.address,
        fallback.prefix,
        fallback.gateway,
        dns.join(" ")
    )
}

/// The files of avahi-daemon. The host name passed the checks of the parser, so
/// it needs no escaping.
fn avahi(config: &Config) -> Vec<Output> {
    let daemon = format!(
        "[server]\nhost-name={}\n[publish]\npublish-workstation=no\n",
        config.hostname
    );
    let service = |name, kind: &str, port: u16| Output {
        name,
        mode: 0o644,
        content: format!(
            "<?xml version=\"1.0\" standalone='no'?>\n\
             <!DOCTYPE service-group SYSTEM \"avahi-service.dtd\">\n\
             <service-group>\n  <name replace-wildcards=\"yes\">%h</name>\n  \
             <service><type>{kind}._tcp</type><port>{port}</port></service>\n\
             </service-group>\n"
        ),
    };
    let mut files = vec![
        Output { name: "avahi-daemon.conf", mode: 0o644, content: daemon },
        service("avahi-services/smb.service", "_smb", 445),
        service("avahi-services/https.service", "_https", 443),
    ];
    if config.ssh.enabled {
        files.push(service("avahi-services/ssh.service", "_ssh", 22));
    }
    files
}

fn outputs(config: &Config, root: &Path) -> Result<(Vec<Output>, Vec<Msg>), String> {
    let system = |name: &str, fallback: &str| {
        fs::read_to_string(root.join("etc").join(name)).unwrap_or_else(|_| fallback.into())
    };
    let mut passwd = system("passwd.system", ROOT_LINE);
    let mut group = system("group.system", "root:x:0:\n");
    passwd.push_str(&format!("nas:x:{NAS_UID}:{NAS_UID}::/dev/null:/bin/false\n"));
    group.push_str(&format!("nas:x:{NAS_UID}:\n"));
    for user in &config.users {
        passwd.push_str(&format!("{0}:x:{1}:{1}::/dev/null:/bin/false\n", user.name, user.uid));
        group.push_str(&format!("{}:x:{}:\n", user.name, user.uid));
    }

    for (number, members) in config.groups.iter().enumerate() {
        let gid = GROUP_GIDS + number;
        group.push_str(&format!("{}:x:{gid}:{}\n", members.name, members.members.join(",")));
    }

    let mut keys: String = config.ssh.keys.iter().map(|key| format!("{key}\n")).collect();
    // Keys put there by hand stay valid.
    keys.push_str(
        &fs::read_to_string(root.join("config/ssh/authorized_keys")).unwrap_or_default(),
    );

    let mut warnings = Vec::new();
    let smb = smb_conf(config, root, &mut warnings)?;
    let file = |name, mode, content| Output { name, mode, content };
    let mut outputs = vec![
        file("passwd", 0o644, passwd),
        file("group", 0o644, group),
        file("ksmbd.conf", 0o644, smb),
        file("hostname", 0o644, format!("{}\n", config.hostname)),
        file("interfaces", 0o644, interfaces(config)),
        file("authorized_keys", 0o600, keys),
        file("ntp.conf", 0o644, config.ntp.iter().map(|s| format!("server {s}\n")).collect()),
    ];
    outputs.extend(avahi(config));
    if let Network::Dhcp { fallback } = &config.network {
        outputs.push(file("fallback", 0o644, fallback_file(fallback)));
    }
    Ok((outputs, warnings))
}

fn write_all(config: &Config, root: &Path, outputs: &[Output]) -> Result<(), String> {
    let directory = root.join("run/ts201");
    let services = directory.join("avahi-services");
    fs::create_dir_all(&services).map_err(|e| e.to_string())?;
    if !config.ssh.enabled {
        match fs::remove_file(services.join("ssh.service")) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.to_string()),
            _ => {}
        }
    }
    for output in outputs {
        replace_file(&directory.join(output.name), output.mode, &output.content)?;
    }
    // /etc/localtime points here.
    let rule = timezone::rule(&config.zone).expect("checked by the parser");
    replace_bytes(&directory.join("localtime"), 0o644, &timezone::tzif(rule))?;
    let fallback = directory.join("fallback");
    if matches!(config.network, Network::Static(_)) && fallback.exists() {
        fs::remove_file(&fallback).map_err(|e| e.to_string())?;
    }
    let flag = directory.join("ssh-enabled");
    if config.ssh.enabled {
        replace_file(&flag, 0o644, "")?;
    } else if flag.exists() {
        fs::remove_file(&flag).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Write the files under `root`. Returns warnings; on errors nothing changes.
pub fn apply(config_path: &Path, root: &Path) -> Result<Vec<Msg>, Vec<Msg>> {
    let config = load(config_path)?;
    let (outputs, warnings) = outputs(&config, root).map_err(|e| vec![Msg::raw(e)])?;
    write_all(&config, root, &outputs).map_err(|e| vec![Msg::raw(e)])?;
    Ok(warnings)
}

fn run(program: &str, args: &[&str], failures: &mut Vec<Msg>) {
    match Command::new(program).args(args).status() {
        Ok(status) if status.success() => {}
        Ok(status) => failures.push(Msg::raw(format!("{program} {}: {status}", args.join(" ")))),
        Err(e) => failures.push(Msg::raw(format!("{program}: {e}"))),
    }
}

/// Apply to the running system and restart what reads the files.
pub fn apply_live(config_path: &Path) -> Result<Vec<Msg>, Vec<Msg>> {
    // The job on the disks ends in another thread than the pages run in.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let root = Path::new("/");
    let config = load(config_path)?;
    let (mut outputs, mut warnings) = outputs(&config, root).map_err(|e| vec![Msg::raw(e)])?;

    // The network is restarted only if it changes, and ifdown must still see
    // the old file.
    let current = fs::read_to_string("/run/ts201/interfaces").unwrap_or_default();
    let mut new_network = false;
    for output in &mut outputs {
        if output.name == "interfaces" && output.content != current {
            output.name = "interfaces.new";
            new_network = true;
        }
    }
    write_all(&config, root, &outputs).map_err(|e| vec![Msg::raw(e)])?;

    let db = Path::new("/config/ksmbd/ksmbdpwd.db");
    if let Ok(text) = fs::read_to_string(db) {
        let users: Vec<&str> = config.users.iter().map(|u| u.name.as_str()).collect();
        replace_file(db, 0o600, &prune_passwords(&text, &users)).map_err(|e| vec![Msg::raw(e)])?;
    }

    run("hostname", &[&config.hostname], &mut warnings);
    run("/etc/init.d/S50avahi-daemon", &["restart"], &mut warnings);
    run("/etc/init.d/S49ntp", &["restart"], &mut warnings);
    run("/etc/init.d/S50dropbear", &["restart"], &mut warnings);
    run("/etc/init.d/S60ksmbd", &["restart"], &mut warnings);
    if new_network {
        // In the background and in its own session: the caller may be cut off by
        // the change, and the web interface must still answer before it happens.
        let script = "{ sleep 2; ifdown -a; mv /run/ts201/interfaces.new /run/ts201/interfaces; \
                      ifup -a; } </dev/null >/dev/null 2>&1 &";
        run("setsid", &["sh", "-c", script], &mut warnings);
    }
    Ok(warnings)
}

/// Set the SMB password of a user in the password file of the server.
pub fn set_smb_password(passwords: &str, user: &str, password: &str) -> Result<(), String> {
    // Through its prompt, which asks twice: an argument would show up in ps.
    let mut child = Command::new("ksmbd.adduser")
        .args(["-C", "/run/ts201/ksmbd.conf", "-P", passwords, user])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("ksmbd.adduser: {e}"))?;
    let mut input = child.stdin.take().expect("piped");
    write!(input, "{password}\n{password}\n").map_err(|e| e.to_string())?;
    drop(input);
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("ksmbd.adduser: {status}"));
    }
    Ok(())
}
