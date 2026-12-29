use std::io::Write;
use std::process::ExitCode;

use ts201_web::storage::{self, Error, Health, Mode};

const USAGE: &str = "usage: ts201-web --version
       ts201-web storage list|mount
       ts201-web storage create --mode raid1|raid0|single --erase <disk>...
       ts201-web storage replace --erase <volume> <disk>
       ts201-web storage destroy --erase <volume>";

fn wrong_call() -> Error {
    Error { code: 2, message: USAGE.into() }
}

fn list() -> Result<(), Error> {
    let found = storage::list()?;
    // Not println!: it panics when the reader of a pipe has stopped.
    let mut out = std::io::stdout().lock();
    for volume in &found.volumes {
        let mode = format!("{:?}", volume.mode).to_lowercase();
        let health = match volume.health {
            Health::Clean => "clean".into(),
            Health::Degraded => "degraded".into(),
            Health::Resync(percent) => format!("resync {percent}%"),
        };
        let _ = writeln!(out, "vol{} {mode} {health} {}", volume.index, volume.disks.join(" "));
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

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("--version") => {
            println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
            Ok(())
        }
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
