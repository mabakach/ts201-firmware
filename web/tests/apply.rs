use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use ts201_web::apply::{apply, prune_passwords, replace_file};

/// What the build was given, or the default (local/network.conf).
fn built(value: Option<&'static str>, default: &'static str) -> &'static str {
    value.filter(|v| !v.is_empty()).unwrap_or(default)
}

const CONFIG: &str = "hostname = box
[ssh]
key = ssh-ed25519 AAAA one
[user anna]
uid = 1000
[user bert]
uid = 1001
[share photos]
rw = anna
ro = bert
[share nobodys]
[share later]
volume = 2
rw = anna
";

/// A root directory with volume 1 mounted and the given configuration.
fn root(name: &str, config: &str) -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("ts201-apply-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for dir in ["proc", "etc", "config/ssh", "data/vol1", "data/vol2"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    fs::write(root.join("proc/mounts"), "/dev/md1 /data/vol1 ext4 rw 0 0\n").unwrap();
    let file = root.join("config/ts201.conf");
    fs::write(&file, config).unwrap();
    (root, file)
}

fn read(root: &Path, name: &str) -> String {
    fs::read_to_string(root.join("run/ts201").join(name)).unwrap()
}

#[test]
fn shares_accounts_and_keys_are_written() {
    let (root, file) = root("outputs", CONFIG);
    fs::write(root.join("config/ssh/authorized_keys"), "ssh-rsa BBBB by-hand\n").unwrap();
    let warnings = apply(&file, &root).unwrap();

    let smb = read(&root, "ksmbd.conf");
    let photos = smb.split("[photos]").nth(1).expect("share photos");
    for line in [
        "path = /data/vol1/photos",
        "valid users = anna, bert",
        "write list = anna",
        "read only = yes",
        "force user = nas",
    ] {
        assert!(photos.contains(line), "{line} in {photos}");
    }
    assert!(root.join("data/vol1/photos").is_dir());
    // An empty list of valid users would let everybody in.
    assert!(!smb.contains("[nobodys]"));
    assert!(!smb.contains("[later]"), "volume 2 is not mounted");
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings.iter().any(|w| w.to_string().contains("later")));

    let passwd = read(&root, "passwd");
    assert!(passwd.starts_with("root:x:0:0:"), "{passwd}");
    assert!(passwd.contains("\nnas:x:500:500:"));
    assert!(passwd.contains("\nanna:x:1000:1000::/dev/null:/bin/false\n"));
    assert!(read(&root, "group").contains("\nnas:x:500:\n"));
    assert_eq!(read(&root, "hostname"), "box\n");
    let interfaces = read(&root, "interfaces");
    for line in ["iface eth0 inet manual", "udhcpc -i eth0 ", "-x hostname:box", "ip addr flush dev eth0"] {
        assert!(interfaces.contains(line), "{line} in {interfaces}");
    }
    assert_eq!(read(&root, "authorized_keys"), "ssh-ed25519 AAAA one\nssh-rsa BBBB by-hand\n");
    assert!(root.join("run/ts201/ssh-enabled").exists());
}

#[test]
fn accounts_of_the_system_are_kept() {
    let (root, file) = root("system", "");
    fs::write(root.join("etc/passwd.system"), "root:x:0:0:r:/root:/bin/sh\nx:x:9:9::/:/bin/false\n")
        .unwrap();
    apply(&file, &root).unwrap();
    assert!(read(&root, "passwd").contains("\nx:x:9:9:"));
}

#[test]
fn a_static_address_and_disabled_ssh() {
    let config = "[network]\nmode = static\naddress = 10.0.0.2/20\ngateway = 10.0.0.1\n\
                  dns = 10.0.0.1\n[ssh]\nenabled = no\n";
    let (root, file) = root("static", config);
    apply(&file, &root).unwrap();
    let interfaces = read(&root, "interfaces");
    for line in ["iface eth0 inet static", "address 10.0.0.2", "netmask 255.255.240.0",
                 "gateway 10.0.0.1", "nameserver 10.0.0.1"] {
        assert!(interfaces.contains(line), "{line} in {interfaces}");
    }
    assert!(!root.join("run/ts201/ssh-enabled").exists());
}

#[test]
fn a_faulty_file_changes_nothing() {
    let (root, file) = root("faulty", CONFIG);
    apply(&file, &root).unwrap();
    let before = read(&root, "passwd");
    fs::write(&file, "[user root]\n").unwrap();
    let errors = apply(&file, &root).unwrap_err();
    assert!(errors[0].to_string().starts_with("line 1:"), "{errors:?}");
    assert_eq!(read(&root, "passwd"), before);
}

#[test]
fn outputs_are_replaced_not_rewritten() {
    let (root, file) = root("rename", CONFIG);
    apply(&file, &root).unwrap();
    let inode = |name: &str| fs::metadata(root.join("run/ts201").join(name)).unwrap().ino();
    let names = ["passwd", "group", "ksmbd.conf", "hostname", "interfaces", "authorized_keys"];
    // Keep the old files open so that their numbers are not used again.
    let held: Vec<_> = names.iter().map(|n| fs::File::open(root.join("run/ts201").join(n)).unwrap()).collect();
    let before: Vec<u64> = names.iter().map(|n| inode(n)).collect();
    apply(&file, &root).unwrap();
    for (name, old) in names.iter().zip(before) {
        assert_ne!(inode(name), old, "{name}");
    }
    drop(held);
}

#[test]
fn passwords_of_removed_users_are_dropped() {
    let db = "anna:aaaa\nold:bbbb\n";
    assert_eq!(prune_passwords(db, &["anna"]), "anna:aaaa\n");
}

#[test]
fn dhcp_writes_the_fallback_for_the_hook() {
    let (root, file) = root("fallback", "");
    apply(&file, &root).unwrap();
    let (address, prefix) = built(option_env!("TS201_FALLBACK_ADDRESS"), "192.168.1.50/24")
        .split_once('/')
        .unwrap();
    let expected = format!(
        "ADDRESS={address}\nPREFIX={prefix}\nGATEWAY={}\nDNS=\"{}\"\n",
        built(option_env!("TS201_FALLBACK_GATEWAY"), "192.168.1.1"),
        built(option_env!("TS201_FALLBACK_DNS"), "192.168.1.1 9.9.9.9"),
    );
    assert_eq!(read(&root, "fallback"), expected);

    // A changed fallback must restart the network, so it shows in interfaces.
    let before = read(&root, "interfaces");
    fs::write(&file, "[network]\naddress = 10.0.0.5/8\n").unwrap();
    apply(&file, &root).unwrap();
    assert_ne!(read(&root, "interfaces"), before);

    fs::write(&file, "[network]\nmode = static\naddress = 10.0.0.2/8\ngateway = 10.0.0.1\n").unwrap();
    apply(&file, &root).unwrap();
    assert!(!root.join("run/ts201/fallback").exists());
}

#[test]
fn the_device_is_announced_with_its_services() {
    let (root, file) = root("mdns", "hostname = box\n");
    apply(&file, &root).unwrap();
    let daemon = read(&root, "avahi-daemon.conf");
    assert!(daemon.contains("host-name=box\n"), "{daemon}");
    // Built without D-Bus, the daemon refuses to start on this key.
    assert!(!daemon.contains("enable-dbus"), "{daemon}");
    for (name, kind, port) in [("smb", "_smb", 445), ("https", "_https", 443), ("ssh", "_ssh", 22)] {
        let service = read(&root, &format!("avahi-services/{name}.service"));
        assert!(service.contains(&format!("<type>{kind}._tcp</type>")), "{service}");
        assert!(service.contains(&format!("<port>{port}</port>")), "{service}");
    }

    fs::write(&file, "[ssh]\nenabled = no\n").unwrap();
    apply(&file, &root).unwrap();
    assert!(!root.join("run/ts201/avahi-services/ssh.service").exists());
    assert!(root.join("run/ts201/avahi-services/smb.service").exists());
}

#[test]
fn the_time_servers_are_written() {
    let (root, file) = root("ntp", "[time]\nserver = 192.168.1.1\nserver = ch.pool.ntp.org\n");
    apply(&file, &root).unwrap();
    assert_eq!(read(&root, "ntp.conf"), "server 192.168.1.1\nserver ch.pool.ntp.org\n");
}

#[test]
fn a_share_that_cannot_be_made_is_skipped() {
    let (root, file) = root("blocked", "[user anna]\nuid = 1000\n[share photos]\nrw = anna\n\
                                        [share music]\nrw = anna\n");
    fs::write(root.join("data/vol1/photos"), "a file").unwrap();
    let warnings = apply(&file, &root).unwrap();
    assert!(warnings.iter().any(|w| w.to_string().contains("photos")), "{warnings:?}");
    let conf = read(&root, "ksmbd.conf");
    assert!(conf.contains("[music]") && !conf.contains("[photos]"), "{conf}");
}

#[test]
fn two_writers_of_one_file_do_not_disturb_each_other() {
    let (root, _) = root("writers", "");
    let file = root.join("config/shared");
    let whole = |c: char| c.to_string().repeat(64 * 1024);
    let threads: Vec<_> = ['a', 'b', 'c', 'd']
        .into_iter()
        .map(|c| {
            let (file, content) = (file.clone(), whole(c));
            std::thread::spawn(move || {
                for _ in 0..200 {
                    replace_file(&file, 0o600, &content).unwrap();
                    let seen = fs::read_to_string(&file).unwrap();
                    assert_eq!(seen.len(), content.len());
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
}

#[test]
fn a_group_stands_for_its_members_and_writing_wins() {
    let root = std::env::temp_dir().join(format!("ts201-apply-{}-groups", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("proc")).unwrap();
    std::fs::write(root.join("proc/mounts"), "/dev/md1 /data/vol1 ext4 rw 0 0\n").unwrap();
    let file = root.join("ts201.conf");
    std::fs::write(&file, "[user anna]\nuid = 1000\n[user bert]\nuid = 1001\n[user carl]\nuid = 1002\n\
                           [group family]\nmembers = anna bert\n[group guests]\nmembers = bert carl\n\
                           [group none]\n\
                           [share photos]\nrw = @family\nro = @guests anna\n[share empty]\nrw = @none\n").unwrap();
    let warnings = apply(&file, &root).unwrap();
    let smb = std::fs::read_to_string(root.join("run/ts201/ksmbd.conf")).unwrap();
    assert!(smb.contains("valid users = anna, bert, carl\n"), "{smb}");
    assert!(smb.contains("write list = anna, bert\n"), "{smb}");
    assert!(!smb.contains("[empty]") && !smb.contains('@'), "{smb}");
    assert!(warnings.iter().any(|w| w.to_string().contains("empty")), "{warnings:?}");
    let group = std::fs::read_to_string(root.join("run/ts201/group")).unwrap();
    assert!(group.contains("family:x:60001:anna,bert\n"), "{group}");
    assert!(group.contains("guests:x:60002:bert,carl\n"), "{group}");
}
