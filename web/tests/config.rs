use std::net::Ipv4Addr;

use ts201_web::config::{default_address, parse, serialize, Address, Network};

/// What the build was given, or the default (local/network.conf).
fn built(value: Option<&'static str>, default: &'static str) -> &'static str {
    value.filter(|v| !v.is_empty()).unwrap_or(default)
}

const EXAMPLE: &str = "hostname = nas
[network]
mode = dhcp
[ssh]
enabled = yes
key = ssh-ed25519 AAAA... marc
[user anna]
uid = 1000
[share photos]
volume = 1
rw = anna
";

#[test]
fn reads_the_example_and_writes_it_back() {
    let config = parse(EXAMPLE).unwrap();
    assert_eq!(config.hostname, "nas");
    assert_eq!(config.network, Network::Dhcp { fallback: default_address() });
    assert!(config.ssh.enabled);
    assert_eq!(config.ssh.keys, ["ssh-ed25519 AAAA... marc"]);
    assert_eq!((config.users[0].name.as_str(), config.users[0].uid), ("anna", 1000));
    let share = &config.shares[0];
    assert_eq!((share.name.as_str(), share.volume), ("photos", 1));
    assert_eq!(share.rw, ["anna"]);
    assert!(share.ro.is_empty());
    assert_eq!(parse(&serialize(&config)), Ok(config));
}

#[test]
fn static_network_and_disabled_ssh_survive_a_round_trip() {
    let text = "[network]\nmode = static\naddress = 192.168.1.20/24\ngateway = 192.168.1.1\n\
                dns = 192.168.1.1 9.9.9.9\n[ssh]\nenabled = no\n\
                [user anna]\nuid = 1000\n[user ben]\nuid = 1001\n\
                [share a]\nvolume = 2\nrw = anna\nro = ben\n";
    let config = parse(text).unwrap();
    assert_eq!(
        config.network,
        Network::Static(Address {
            address: Ipv4Addr::new(192, 168, 1, 20),
            prefix: 24,
            gateway: Ipv4Addr::new(192, 168, 1, 1),
            dns: vec![Ipv4Addr::new(192, 168, 1, 1), Ipv4Addr::new(9, 9, 9, 9)],
        })
    );
    assert!(!config.ssh.enabled);
    assert_eq!(parse(&serialize(&config)), Ok(config));
}

#[test]
fn an_empty_file_gives_the_defaults() {
    let config = parse("").unwrap();
    assert_eq!(config.hostname, "ts201");
    assert!(config.ssh.enabled);
    assert!(config.ssh.keys.is_empty() && config.users.is_empty() && config.shares.is_empty());
}

#[test]
fn a_share_is_on_volume_1_unless_told_otherwise() {
    assert_eq!(parse("[share a]\n").unwrap().shares[0].volume, 1);
}

/// The last line of each text is the wrong one.
#[test]
fn rejects_with_the_line_number() {
    let long = format!("[user {}]", "a".repeat(33));
    for text in [
        "[user Anna]",
        "[user 1anna]",
        "[user an/na]",
        "[user ..]",
        "[user an[na]",
        long.as_str(),
        "[user root]",
        "[user nas]",
        "[user nobody]",
        "[share ../x]",
        "[share root]",
        "[share global]",
        "[user a]\nuid = 1000\n[user a]",
        "[share a]\n[share a]",
        "[user a]\nuid = 1000\n[user b]\nuid = 1000",
        "[user a]\nuid = 999",
        "[user a]\nuid = 60001",
        "[user a]\nuid = x",
        "[share a]\nrw = nobody_here",
        "[share a]\nro = nobody_here",
        "[share a]\nvolume = 3",
        "[ssh]\nkey = ssh-dss AAAA",
        "[ssh]\nkey = ssh-ed25519 AA\u{1}AA",
        "[ssh]\nenabled = maybe",
        "[printer]",
        "colour = blue",
        "[network]\nspeed = 1000",
        "[network]\nmode = bridge",
        "hostname = a b",
        "hostname = -a",
        "nonsense",
        "[network]\nmode = static",
        "[network]\nmode = static\ngateway = 1.2.3.4\naddress = 1.2.3.4/33",
        "[user a]",
    ] {
        let errors = parse(&format!("{text}\n")).expect_err(text);
        assert_eq!(errors[0].line, text.lines().count(), "{text:?}: {errors:?}");
    }
}

#[test]
fn reports_every_error() {
    let errors = parse("colour = blue\n[user root]\nuid = 5\n").unwrap_err();
    let lines: Vec<usize> = errors.iter().map(|e| e.line).collect();
    assert_eq!(lines, [1, 2, 3], "{errors:?}");
}

#[test]
fn dhcp_falls_back_to_the_default_address() {
    let Network::Dhcp { fallback } = parse("").unwrap().network else { panic!() };
    assert_eq!(fallback, default_address());
    let address = format!("{}/{}", fallback.address, fallback.prefix);
    assert_eq!(address, built(option_env!("TS201_FALLBACK_ADDRESS"), "192.168.1.50/24"));
    assert_eq!(fallback.gateway.to_string(),
               built(option_env!("TS201_FALLBACK_GATEWAY"), "192.168.1.1"));
    let dns: Vec<String> = fallback.dns.iter().map(Ipv4Addr::to_string).collect();
    assert_eq!(dns.join(" "), built(option_env!("TS201_FALLBACK_DNS"), "192.168.1.1 9.9.9.9"));
}

#[test]
fn the_fallback_can_be_changed() {
    let config = parse("[network]\nmode = dhcp\naddress = 10.0.0.5/8\n").unwrap();
    let Network::Dhcp { fallback } = &config.network else { panic!() };
    assert_eq!(fallback.address.to_string(), "10.0.0.5");
    assert_eq!(fallback.prefix, 8);
    assert_eq!(fallback.gateway, default_address().gateway);
    assert_eq!(parse(&serialize(&config)).unwrap(), config);
}

/// A default written to the file would outlive an image with another one.
#[test]
fn the_default_fallback_is_not_written_to_the_file() {
    let text = serialize(&parse("").unwrap());
    assert!(!text.contains("address") && !text.contains("gateway") && !text.contains("dns"), "{text}");
}

#[test]
fn time_servers_are_read_and_written_back() {
    assert_eq!(parse("").unwrap().ntp, ["pool.ntp.org"]);
    assert!(!serialize(&parse("").unwrap()).contains("[time]"));
    let config = parse("[time]\nserver = 192.168.1.1\nserver = ch.pool.ntp.org\n").unwrap();
    assert_eq!(config.ntp, ["192.168.1.1", "ch.pool.ntp.org"]);
    assert_eq!(parse(&serialize(&config)), Ok(config));
    for server in ["a b", "a;b", "-x", "$(x)"] {
        assert!(parse(&format!("[time]\nserver = {server}\n")).is_err(), "{server}");
    }
}

const GROUPS: &str = "[user anna]\nuid = 1000\n[user bert]\nuid = 1001\n\
                      [share photos]\nrw = @family\nro = bert\n[group family]\nmembers = anna bert\n";

#[test]
fn groups_are_read_and_written() {
    let config = parse(GROUPS).unwrap();
    assert_eq!(config.groups[0].name, "family");
    assert_eq!(config.groups[0].members, ["anna", "bert"]);
    assert_eq!(config.shares[0].rw, ["@family"]);
    assert_eq!(parse(&serialize(&config)).unwrap(), config);
}

#[test]
fn a_wrong_group_is_refused() {
    for text in [
        "[group Family]\n",
        "[group root]\n",
        "[group a]\n[group a]\n",
        "[user a]\nuid = 1000\n[group a]\n",
        "[group a]\nmembers = nobody_here\n",
        "[share s]\nrw = @none\n",
        "[group a]\nuid = 1\n",
        "[group a]\n[group b]\nmembers = @a\n",
    ] {
        assert!(parse(text).is_err(), "{text:?}");
    }
    assert!(parse("[group empty]\n[share s]\nro = @empty\n").is_ok());
}

#[test]
fn a_group_may_not_have_the_name_of_one_of_the_system() {
    for name in ["users", "disk", "wheel", "audio", "www-data", "avahi"] {
        assert!(parse(&format!("[group {name}]\n")).is_err(), "{name}");
    }
}
