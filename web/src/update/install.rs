//! `ts201-web flash`: write a package into the flash and restart. The system
//! runs from the partition that is overwritten, so this process first puts
//! everything it needs into memory and stops all others.

use std::ffi::{c_char, c_int, c_long, c_uint, c_void};
use std::fs::File;
use std::io::{Cursor, Write};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::i18n::Msg;

use super::flash::{write_image, Device};
use super::package::{check_stream, KERNEL_SIZE, SYSTEM_SIZE};

/// A partition of /proc/mtd.
#[derive(Debug)]
pub struct Mtdinfo {
    pub number: u8,
    pub size: usize,
    pub sector: usize,
}

fn find(proc_mtd: &str, name: &str, size: u64) -> Result<Mtdinfo, Msg> {
    // mtd1: 00c00000 00020000 "System"
    let found = proc_mtd.lines().find_map(|line| {
        let (device, rest) = line.split_once(':')?;
        let number = device.strip_prefix("mtd")?.parse().ok()?;
        let (numbers, label) = rest.trim().split_once(" \"")?;
        if label.strip_suffix('"')? != name {
            return None;
        }
        let (size, sector) = numbers.split_once(' ')?;
        Some(Mtdinfo {
            number,
            size: usize::from_str_radix(size, 16).ok()?,
            sector: usize::from_str_radix(sector, 16).ok()?,
        })
    });
    let found = found.ok_or_else(|| Msg::new("k.update.no_partition", &[name]))?;
    if found.size as u64 != size || found.sector == 0 || found.size % found.sector != 0 {
        return Err(Msg::new("k.update.partition_size", &[name]));
    }
    Ok(found)
}

/// The partitions Kernel and System; nothing else is ever written.
pub fn partitions(proc_mtd: &str) -> Result<(Mtdinfo, Mtdinfo), Msg> {
    Ok((find(proc_mtd, "Kernel", KERNEL_SIZE)?, find(proc_mtd, "System", SYSTEM_SIZE)?))
}

/// An update only makes sense for the system that runs from the flash.
pub fn ready(proc_mtd: &str, cmdline: &str) -> Result<(), Msg> {
    let (_, system) = partitions(proc_mtd)?;
    // The last root= counts.
    let root = cmdline.split_whitespace().rev().find_map(|word| word.strip_prefix("root="));
    if root != Some(format!("/dev/mtdblock{}", system.number).as_str()) {
        return Err(Msg::new("k.update.not_flash", &[]));
    }
    Ok(())
}

// PowerPC has its own numbers for these.
#[cfg(target_arch = "powerpc")]
const MCL_ALL: c_int = 0x2000 | 0x4000;
#[cfg(not(target_arch = "powerpc"))]
const MCL_ALL: c_int = 1 | 2;

const PROT_READ: c_int = 1;
const MAP_SHARED: c_int = 1;
const SIG_IGN: usize = 1;
const SIGSTOP: c_int = 19;
/// SIGHUP, SIGINT, SIGPIPE and SIGTERM.
const IGNORED: [c_int; 4] = [1, 2, 13, 15];
const RB_AUTOBOOT: c_uint = 0x0123_4567;

extern "C" {
    fn setsid() -> c_int;
    fn signal(signal: c_int, handler: usize) -> usize;
    fn kill(pid: c_int, signal: c_int) -> c_int;
    fn mmap(address: *mut c_void, length: usize, protection: c_int, flags: c_int,
            fd: c_int, offset: c_long) -> *mut c_void;
    fn mlock(address: *const c_void, length: usize) -> c_int;
    fn mlockall(flags: c_int) -> c_int;
    fn sync();
    fn reboot(command: c_uint) -> c_int;
    fn chdir(path: *const c_char) -> c_int;
}

/// Run a program; a failure is not a reason to stop.
fn run(program: &str, arguments: &[&str]) -> bool {
    let done = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    done.is_ok_and(|status| status.success())
}

/// Stop the file shares and let nothing write to the disks or the settings.
fn quiesce() {
    run("ts201-pic", &["led-red"]);
    run("/etc/init.d/S60ksmbd", &["stop"]);
    for point in ["/data/vol1", "/data/vol2"] {
        if !run("umount", &[point]) {
            run("mount", &["-o", "remount,ro", point]);
        }
    }
    run("mount", &["-o", "remount,ro", "/config"]);
}

/// init keeps running: hold its program and libraries in memory, so it never
/// loads them from the flash that changes under it.
fn pin_init() -> Result<(), String> {
    let maps = std::fs::read_to_string("/proc/1/maps").map_err(|e| format!("/proc/1/maps: {e}"))?;
    let mut paths: Vec<&str> = maps.lines().filter_map(|l| l.find('/').map(|at| &l[at..])).collect();
    paths.sort_unstable();
    paths.dedup();
    for path in paths {
        let fail = |e: std::io::Error| format!("{path}: {e}");
        let file = File::open(path).map_err(fail)?;
        let length = file.metadata().map_err(fail)?.len() as usize;
        // SAFETY: a new read only mapping of an open file; it is never read
        // through this pointer and stays until the restart.
        unsafe {
            let at = mmap(std::ptr::null_mut(), length, PROT_READ, MAP_SHARED, file.as_raw_fd(), 0);
            if at as isize == -1 || mlock(at, length) != 0 {
                return Err(fail(std::io::Error::last_os_error()));
            }
        }
    }
    Ok(())
}

/// Held while one update is under way.
const LOCK: &str = "/run/ts201-flash.lock";

struct Lock;

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(LOCK);
    }
}

/// Write the package and restart. Returns only if something went wrong before
/// the first write; the flash is unchanged then.
pub fn install(package: &Path) -> Result<(), Msg> {
    let text = |path: &str| {
        std::fs::read_to_string(path).map_err(|e| Msg::raw(format!("{path}: {e}")))
    };
    let proc_mtd = text("/proc/mtd")?;
    ready(&proc_mtd, &text("/proc/cmdline")?)?;
    let (kernel, system) = partitions(&proc_mtd)?;
    File::create_new(LOCK)
        .map_err(|e| Msg::new("k.update.already", &[&format!("{LOCK}: {e}")]))?;
    let _lock = Lock;
    // Checked again in memory: this is what gets written.
    let data = std::fs::read(package).map_err(|e| Msg::raw(format!("{}: {e}", package.display())))?;
    let found = check_stream(&mut Cursor::new(&data))?;
    let part = |range: std::ops::Range<u64>| &data[range.start as usize..range.end as usize];
    let open = |p: &Mtdinfo| {
        Device::open(p.number, p.size, p.sector)
            .map_err(|e| Msg::raw(format!("/dev/mtd{}: {e}", p.number)))
    };
    let mut kernel_flash = open(&kernel)?;
    let mut system_flash = open(&system)?;
    let mut console = File::options()
        .write(true)
        .open("/dev/console")
        .map_err(|e| Msg::raw(format!("/dev/console: {e}")))?;

    // SAFETY: plain system calls with constant arguments.
    unsafe {
        setsid();
        for number in IGNORED {
            signal(number, SIG_IGN);
        }
        // Not to keep a volume busy.
        chdir(c"/".as_ptr());
    }
    let _ = writeln!(console, "ts201: update to {} begins, do not switch off", found.version);
    quiesce();
    let held = pin_init().and_then(|()| {
        // SAFETY: locks the memory of this process.
        match unsafe { mlockall(MCL_ALL) } {
            0 => Ok(()),
            _ => Err(format!("mlockall: {}", std::io::Error::last_os_error())),
        }
    });
    if let Err(error) = held {
        // Nothing written yet: a restart brings the old system back.
        let _ = writeln!(console, "ts201: update not started: {error}");
        restart();
    }
    // SAFETY: stops every process but init and this one.
    unsafe {
        kill(-1, SIGSTOP);
        sync();
    }
    std::thread::sleep(Duration::from_secs(1));

    // From here on: no program is started and no file of the system opened.
    let written = write_image(&mut system_flash, part(found.system))
        .map_err(|e| format!("System: {e}"))
        .and_then(|_| {
            write_image(&mut kernel_flash, part(found.kernel)).map_err(|e| format!("Kernel: {e}"))
        });
    match written {
        Ok(_) => {
            // Closing flushes what the driver still holds.
            drop(system_flash);
            drop(kernel_flash);
            let _ = writeln!(console, "ts201: update written, restarting");
            restart();
        }
        Err(error) => loop {
            let _ = writeln!(
                console,
                "ts201: UPDATE FAILED: {error}. Do not switch off; see the recovery guide."
            );
            std::thread::sleep(Duration::from_secs(60));
        },
    }
}

fn restart() -> ! {
    // SAFETY: flush and restart; init is not asked, it could not stop the
    // stopped processes.
    unsafe {
        sync();
        reboot(RB_AUTOBOOT);
    }
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}
