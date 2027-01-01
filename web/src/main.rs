use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::{Mutex, PoisonError};

use ts201_web::apply;
use ts201_web::i18n::Msg;
use ts201_web::storage::{self, Error, Health, Mode, Smart};
use ts201_web::{serve, ui, update};

const CONFIG: &str = "/config/ts201.conf";
const PASSWORDS: &str = "/config/ksmbd/ksmbdpwd.db";

const USAGE: &str = "usage: ts201-web --version
       ts201-web apply [--config <file>] [--root <dir>]
       ts201-web passwd <user>
       ts201-web serve
       ts201-web flash <package>
       ts201-web storage list|status|mount
       ts201-web storage create --mode raid1|raid0|single --erase <disk>...
       ts201-web storage replace --erase <volume> <disk>
       ts201-web storage destroy --erase <volume>";

fn wrong_call() -> Error {
    Error { code: 2, message: USAGE.into() }
}

fn describe(health: Health) -> String {
    match health {
        Health::Clean => "clean".into(),
        Health::Degraded => "degraded".into(),
        Health::Resync(percent) => format!("resync {percent}%"),
        Health::Incomplete => "incomplete".into(),
    }
}

/// Health of the volumes and disks; fails if something needs attention.
fn status() -> Result<(), Error> {
    let found = storage::list()?;
    let mut out = std::io::stdout().lock();
    let mut problem = false;
    for volume in &found.volumes {
        problem |= volume.health != Health::Clean;
        let _ = writeln!(out, "vol{} {}", volume.index, describe(volume.health));
    }
    for disk in &found.disks {
        let health = storage::disk_health(&disk.name);
        problem |= health == Smart::Failed;
        let _ = writeln!(out, "{} {}", disk.name, format!("{health:?}").to_lowercase());
    }
    if problem {
        return Err(failed("a volume or disk needs attention"));
    }
    Ok(())
}

fn list() -> Result<(), Error> {
    let found = storage::list()?;
    // Not println!: it panics when the reader of a pipe has stopped.
    let mut out = std::io::stdout().lock();
    for volume in &found.volumes {
        let mode = format!("{:?}", volume.mode).to_lowercase();
        let health = describe(volume.health);
        // The level of an array that never became a volume says nothing.
        let mode = match volume.health {
            Health::Incomplete => String::new(),
            _ => mode + " ",
        };
        let _ = writeln!(out, "vol{} {mode}{health} {}", volume.index, volume.disks.join(" "));
    }
    for disk in &found.disks {
        let state = match disk.volume {
            Some(index) => format!("vol{index}"),
            None if disk.foreign => "foreign".into(),
            None => "empty".into(),
        };
        let _ = writeln!(out, "{} {} {state} {}", disk.name, disk.bytes, disk.model);
    }
    Ok(())
}

/// Take `--erase` out of the arguments; without it nothing is destroyed.
fn confirmed(args: &[String]) -> Result<Vec<String>, Error> {
    let rest: Vec<String> = args.iter().filter(|a| *a != "--erase").cloned().collect();
    if rest.len() == args.len() {
        return Err(Error {
            code: 2,
            message: "this erases data: repeat with --erase to confirm".into(),
        });
    }
    Ok(rest)
}

fn storage_command(args: &[String]) -> Result<(), Error> {
    let Some((command, args)) = args.split_first() else {
        return Err(wrong_call());
    };
    let index = |text: &str| text.parse::<u8>().map_err(|_| wrong_call());
    match command.as_str() {
        "list" if args.is_empty() => list(),
        "status" if args.is_empty() => status(),
        "mount" if args.is_empty() => storage::mount_all(),
        "create" => match confirmed(args)?.as_slice() {
            [flag, mode, disks @ ..] if flag == "--mode" => {
                let mode = match mode.as_str() {
                    "raid1" => Mode::Raid1,
                    "raid0" => Mode::Raid0,
                    "single" => Mode::Single,
                    _ => return Err(wrong_call()),
                };
                storage::create(mode, disks)
            }
            _ => Err(wrong_call()),
        },
        "replace" => match confirmed(args)?.as_slice() {
            [volume, disk] => storage::replace(index(volume)?, disk),
            _ => Err(wrong_call()),
        },
        "destroy" => match confirmed(args)?.as_slice() {
            [volume] => storage::destroy(index(volume)?),
            _ => Err(wrong_call()),
        },
        _ => Err(wrong_call()),
    }
}

fn failed(message: impl Into<String>) -> Error {
    Error { code: 1, message: message.into() }
}

fn lines(messages: &[Msg]) -> String {
    messages.iter().map(Msg::to_string).collect::<Vec<_>>().join("\n")
}

/// Without --root the running system is changed and its services restarted.
fn apply_command(args: &[String]) -> Result<(), Error> {
    let mut config = PathBuf::from(CONFIG);
    let mut root = None;
    let mut args = args.iter();
    while let Some(option) = args.next() {
        match (option.as_str(), args.next()) {
            ("--config", Some(path)) => config = path.into(),
            ("--root", Some(path)) => root = Some(PathBuf::from(path)),
            _ => return Err(wrong_call()),
        }
    }
    let result = match &root {
        Some(root) => apply::apply(&config, root),
        None => apply::apply_live(&config),
    };
    let warnings = result.map_err(|errors| failed(lines(&errors)))?;
    for warning in warnings {
        eprintln!("warning: {warning}");
    }
    // Remember the last file that was good, for a boot with a faulty one.
    if config == Path::new(CONFIG) && root.as_deref().is_none_or(|r| r == Path::new("/")) {
        if let Ok(text) = std::fs::read_to_string(&config) {
            let good = Path::new("/config/ts201.conf.good");
            if std::fs::read_to_string(good).ok().as_ref() != Some(&text) {
                apply::replace_file(good, 0o644, &text).map_err(failed)?;
            }
        }
    }
    Ok(())
}

/// Set the SMB password of a user; it is read from standard input.
fn passwd_command(args: &[String]) -> Result<(), Error> {
    let [user] = args else {
        return Err(wrong_call());
    };
    let config = apply::load(Path::new(CONFIG)).map_err(|errors| failed(lines(&errors)))?;
    if !config.users.iter().any(|u| &u.name == user) {
        return Err(Error { code: 2, message: format!("{user}: no such user") });
    }
    let mut password = String::new();
    std::io::stdin().lock().read_line(&mut password).map_err(|e| failed(e.to_string()))?;
    let password = password.trim_end_matches(['\r', '\n']);
    if password.is_empty() {
        return Err(Error { code: 2, message: "empty password".into() });
    }
    apply::set_smb_password(PASSWORDS, user, password).map_err(failed)
}

const SOCKET: &str = "/run/ts201/web.sock";
/// Set for a `flash` started by the web interface.
const ENCODED: &str = "TS201_ENCODED";

/// The device the web interface runs on.
#[derive(Default)]
struct Device {
    /// The running update.
    update: Mutex<Option<Child>>,
}
impl ui::System for Device {
    fn now(&self) -> String {
        let out = Command::new("date").arg("+%Y-%m-%d %H:%M %Z").output();
        out.map_or_else(|_| "?".into(), |o| String::from_utf8_lossy(&o.stdout).trim().into())
    }

    fn set_time(&self, time: &str) -> Result<(), Msg> {
        let done = Command::new("date").args(["-s", time]).stdout(Stdio::null()).status();
        if !done.is_ok_and(|s| s.success()) {
            return Err(Msg::new("k.system.no_such_time", &[]));
        }
        // Into the battery backed clock, where the device has one.
        let _ = Command::new("hwclock").args(["-w", "-u"]).stderr(Stdio::null()).status();
        Ok(())
    }

    fn power(&self, reboot: bool) -> Result<(), Msg> {
        let command = if reboot { "reboot" } else { "poweroff" };
        let script = format!("{{ sleep 2; {command}; }} </dev/null >/dev/null 2>&1 &");
        match Command::new("setsid").args(["sh", "-c", &script]).status() {
            Ok(status) if status.success() => Ok(()),
            _ => Err(Msg::new("k.system.command_failed", &[command])),
        }
    }

    fn inventory(&self) -> Result<storage::Inventory, String> {
        storage::list().map_err(|e| e.message)
    }

    fn storage(&self, action: &ui::Action) -> Result<(), String> {
        match action {
            ui::Action::Create { mode, disks } => storage::create(*mode, disks),
            ui::Action::Replace { volume, disk } => storage::replace(*volume, disk),
            ui::Action::Destroy { volume } => storage::destroy(*volume),
        }
        .map_err(|e| e.message)
    }

    fn address(&self) -> Option<String> {
        let out = Command::new("ip").args(["-4", "-o", "addr", "show", "eth0"]).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        // "2: eth0    inet 192.168.1.50/24 brd ..."
        let address = text.split_whitespace().skip_while(|w| *w != "inet").nth(1)?;
        Some(address.split('/').next()?.to_string())
    }

    fn smart(&self, disk: &str) -> String {
        // The exit status of smartctl has warning bits, so only the text counts.
        Command::new("smartctl")
            .args(["-i", "-H", "-A", "-l", "selftest", &format!("/dev/{disk}")])
            .output()
            .map_or_else(|_| String::new(), |out| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn health(&self, disk: &str) -> Smart {
        storage::disk_health(disk)
    }

    fn usage(&self, volume: u8) -> Option<(String, String, u8)> {
        let point = format!("/data/vol{volume}");
        let out = Command::new("df").args(["-h", &point]).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        // Filesystem Size Used Available Use% Mounted on; an unmounted volume
        // would report the file system below it.
        let fields: Vec<&str> = text.lines().last()?.split_whitespace().collect();
        match fields.as_slice() {
            [.., size, used, _, percent, mounted] if *mounted == point => {
                let percent = percent.trim_end_matches('%').parse().ok()?;
                Some((used.to_string(), size.to_string(), percent))
            }
            _ => None,
        }
    }

    fn install(&self, package: &Path) -> Result<(), Msg> {
        let text = |path: &str| {
            std::fs::read_to_string(path).map_err(|e| Msg::raw(format!("{path}: {e}")))
        };
        update::install::ready(&text("/proc/mtd")?, &text("/proc/cmdline")?)?;
        // It detaches itself and stops this process before it writes.
        let child = Command::new("/proc/self/exe")
            .arg("flash")
            .arg(package)
            // Its message comes back to be translated.
            .env(ENCODED, "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Msg::new("k.update.start_failed", &[&e.to_string()]))?;
        *self.update.lock().unwrap_or_else(PoisonError::into_inner) = Some(child);
        Ok(())
    }

    fn install_failure(&self) -> Option<Msg> {
        let mut update = self.update.lock().unwrap_or_else(PoisonError::into_inner);
        // Still running, or nothing was started.
        update.as_mut()?.try_wait().ok()??;
        let out = update.take()?.wait_with_output().ok()?;
        Some(Msg::decode(&String::from_utf8_lossy(&out.stderr)))
    }

    fn set_password(&self, user: &str, password: &str) -> Result<(), String> {
        apply::set_smb_password(PASSWORDS, user, password)
    }

    fn apply(&self) -> Result<Vec<Msg>, Vec<Msg>> {
        apply::apply_live(Path::new(CONFIG))
    }

    fn hash(&self, password: &str, salt: &str) -> Result<String, String> {
        // On standard input (-P 0): an argument would show up in ps.
        let mut child = Command::new("mkpasswd")
            .args(["-m", "sha512", "-P", "0", "-S", salt])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("mkpasswd: {e}"))?;
        let mut input = child.stdin.take().expect("piped");
        writeln!(input, "{password}").map_err(|e| e.to_string())?;
        drop(input);
        let output = child.wait_with_output().map_err(|e| e.to_string())?;
        let hash = String::from_utf8_lossy(&output.stdout).trim_end().to_string();
        if !output.status.success() || !hash.starts_with("$6$") {
            return Err(format!("mkpasswd: {}", output.status));
        }
        Ok(hash)
    }
}

fn serve_command() -> Result<(), Error> {
    let state = ui::State::new(CONFIG.into(), "/".into(), Box::<Device>::default());
    serve::serve(Path::new(SOCKET), state).map_err(failed)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("--version") => {
            println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("apply") => apply_command(&args[1..]),
        Some("passwd") => passwd_command(&args[1..]),
        Some("serve") if args.len() == 1 => serve_command(),
        Some("flash") if args.len() == 2 => update::install::install(Path::new(&args[1])).map_err(|error| {
            let encoded = std::env::var_os(ENCODED).is_some();
            failed(if encoded { error.encode() } else { error.to_string() })
        }),
        Some("storage") => storage_command(&args[1..]),
        _ => Err(wrong_call()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}", error.message);
            ExitCode::from(error.code)
        }
    }
}
