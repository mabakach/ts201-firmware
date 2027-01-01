//! Data volumes on the disks. The state is read from the disks themselves.
//!
//! Volume N is an ext4 file system labelled `ts201-volN`, mounted on
//! `/data/volN`: on `/dev/mdN` for RAID, on the only partition for a single
//! disk. Only file systems with these labels and arrays with these names are
//! ever assembled or mounted.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

const LABEL: &str = "ts201-vol";
const HOMEHOST: &str = "ts201";
const VOLUMES: [u8; 2] = [1, 2];
const MIN_BYTES: u64 = 1 << 30;
/// Linux open(2) flag: fails with EBUSY if a block device is in use.
const O_EXCL: i32 = 0o200;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    Raid1,
    Raid0,
    Single,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Health {
    Clean,
    Degraded,
    Resync(u8),
    /// An array of ours without a file system: create was cut off, or a stripe
    /// lost a disk. It can only be destroyed.
    Incomplete,
}

#[derive(Clone, Debug)]
pub struct Disk {
    pub name: String,
    pub bytes: u64,
    pub model: String,
    pub volume: Option<u8>,
    pub foreign: bool,
}

#[derive(Clone, Debug)]
pub struct Volume {
    pub index: u8,
    pub mode: Mode,
    pub disks: Vec<String>,
    /// Members that md has marked as failed; destroy erases them too.
    pub failed: Vec<String>,
    /// Disks that dropped out earlier; destroy erases them too.
    pub stale: Vec<String>,
    pub health: Health,
}

#[derive(Clone, Debug)]
pub struct Inventory {
    pub disks: Vec<Disk>,
    pub volumes: Vec<Volume>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Smart {
    Passed,
    Failed,
    Unknown,
}

/// The verdict in the output of `smartctl -H`.
pub fn smart_state(output: &str) -> Smart {
    let verdict = output.lines().find_map(|line| {
        line.strip_prefix("SMART overall-health self-assessment test result:")
            .or_else(|| line.strip_prefix("SMART Health Status:"))
    });
    match verdict.map(str::trim) {
        Some("PASSED" | "OK") => Smart::Passed,
        Some(_) => Smart::Failed,
        None => Smart::Unknown,
    }
}

/// Ask a disk about its own health.
pub fn disk_health(disk: &str) -> Smart {
    // The exit status of smartctl has warning bits, so only the text counts.
    Command::new("smartctl")
        .args(["-H", &format!("/dev/{disk}")])
        .output()
        .map_or(Smart::Unknown, |out| smart_state(&String::from_utf8_lossy(&out.stdout)))
}

/// `code` is the exit status of the command: 1 failed, 2 wrong call, 3 the
/// disks do not allow it.
#[derive(Debug)]
pub struct Error {
    pub code: u8,
    pub message: String,
}

fn usage(message: impl Into<String>) -> Error {
    Error { code: 2, message: message.into() }
}

fn unsuitable(message: impl Into<String>) -> Error {
    Error { code: 3, message: message.into() }
}

fn failed(message: impl Into<String>) -> Error {
    Error { code: 1, message: message.into() }
}

struct Array {
    name: String,
    mode: Mode,
    disks: Vec<String>,
    failed: Vec<String>,
    health: Health,
}

/// "sdb1[1]" or "sdb1[1](F)" to "sdb".
fn disk_of(member: &str) -> String {
    let partition = member.split('[').next().unwrap_or(member);
    partition.trim_end_matches(|c: char| c.is_ascii_digit()).to_string()
}

fn parse_mdstat(text: &str) -> Vec<Array> {
    let mut arrays: Vec<Array> = Vec::new();
    let mut current = false;
    for line in text.lines() {
        if !line.starts_with(' ') {
            let words: Vec<&str> = line.split_whitespace().collect();
            current = words.len() > 3
                && words[0].starts_with("md")
                && matches!(words[2], "active" | "inactive");
            if !current {
                continue;
            }
            // "(read-only)" may stand before the level; inactive arrays have none.
            let level = words.iter().position(|w| w.starts_with("raid"));
            let members = &words[level.map_or(3, |l| l + 1)..];
            let pick = |failed: bool| {
                let mut disks: Vec<String> = members
                    .iter()
                    .filter(|w| w.contains('[') && w.ends_with("(F)") == failed)
                    .map(|w| disk_of(w))
                    .collect();
                disks.sort();
                disks
            };
            let mode = match level {
                Some(l) if words[l] == "raid1" => Mode::Raid1,
                _ => Mode::Raid0,
            };
            let health = if words[2] == "active" { Health::Clean } else { Health::Incomplete };
            arrays.push(Array {
                name: words[0].into(),
                mode,
                disks: pick(false),
                failed: pick(true),
                health,
            });
        } else if current {
            let array = arrays.last_mut().expect("an array line came first");
            if let Some(rest) = ["recovery =", "resync ="]
                .iter()
                .find_map(|key| line.split_once(key).map(|(_, rest)| rest))
            {
                let percent = rest.trim().split(['.', '%']).next().unwrap_or("0");
                array.health = Health::Resync(percent.parse().unwrap_or(0));
            } else if line.contains("resync=") {
                array.health = Health::Resync(0);
            } else if line.split_whitespace().any(|w| {
                w.starts_with('[') && w.contains('_') && w.chars().all(|c| "[U_]".contains(c))
            }) {
                array.health = Health::Degraded;
            }
        }
    }
    arrays
}

/// Lines of blkid as (device name without /dev/, label).
fn parse_blkid(text: &str) -> Vec<(String, Option<String>)> {
    text.lines()
        .filter_map(|line| {
            let (device, tags) = line.strip_prefix("/dev/")?.split_once(':')?;
            let label = tags
                .split_once(" LABEL=\"")
                .and_then(|(_, rest)| rest.split_once('"'))
                .map(|(label, _)| label.to_string());
            Some((device.to_string(), label))
        })
        .collect()
}

fn volume_of(label: &str) -> Option<u8> {
    let index = label.strip_prefix(LABEL)?.parse().ok()?;
    VOLUMES.contains(&index).then_some(index)
}

fn is_disk(name: &str) -> bool {
    name.len() >= 3 && name.starts_with("sd") && name[2..].chars().all(|c| c.is_ascii_lowercase())
}

/// What is on the disks, from /sys/block, /proc/mdstat and the output of blkid.
pub fn inventory(sys_block: &Path, mdstat: &str, blkid: &str) -> Inventory {
    let arrays = parse_mdstat(mdstat);
    let found = parse_blkid(blkid);
    let mut volumes = Vec::new();
    for (device, label) in &found {
        let Some(index) = label.as_deref().and_then(volume_of) else { continue };
        if let Some(array) = arrays.iter().find(|a| &a.name == device) {
            volumes.push(Volume {
                index,
                mode: array.mode,
                disks: array.disks.clone(),
                failed: array.failed.clone(),
                stale: Vec::new(),
                health: array.health,
            });
        } else if is_disk(&disk_of(device)) && disk_of(device) != *device {
            volumes.push(Volume {
                index,
                mode: Mode::Single,
                disks: vec![disk_of(device)],
                failed: Vec::new(),
                stale: Vec::new(),
                health: Health::Clean,
            });
        }
    }
    // Arrays md1 and md2 are only ever made by this system.
    for index in VOLUMES {
        let name = format!("md{index}");
        let labelled = found.iter().any(|(device, label)| {
            device == &name && label.as_deref().and_then(volume_of).is_some()
        });
        if let Some(array) = arrays.iter().find(|a| a.name == name && !labelled) {
            volumes.push(Volume {
                index,
                mode: array.mode,
                disks: array.disks.clone(),
                failed: array.failed.clone(),
                stale: Vec::new(),
                health: Health::Incomplete,
            });
        }
    }
    volumes.sort_by_key(|v| v.index);

    let mut names: Vec<String> = fs::read_dir(sys_block)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| is_disk(name))
        .collect();
    names.sort();
    let disks = names
        .into_iter()
        .map(|name| {
            let dir = sys_block.join(&name);
            let read = |file: &str| fs::read_to_string(dir.join(file)).unwrap_or_default();
            let volume = volumes
                .iter()
                .find(|v| v.disks.contains(&name) || v.failed.contains(&name))
                .map(|v| v.index);
            let partitioned = fs::read_dir(&dir).into_iter().flatten().any(|entry| {
                entry.is_ok_and(|e| e.file_name().to_string_lossy().starts_with(&name))
            });
            let used = partitioned || found.iter().any(|(device, _)| device == &name);
            Disk {
                bytes: read("size").trim().parse::<u64>().unwrap_or(0) * 512,
                model: read("device/model").trim().to_string(),
                foreign: volume.is_none() && used,
                volume,
                name,
            }
        })
        .collect();
    Inventory { disks, volumes }
}

/// Members of an array of ours that md could not start, as a stripe with a
/// missing disk: /proc/mdstat does not show it. `examined` is (disk, output of
/// `mdadm --examine --export` for its first partition).
pub fn add_unassembled(found: &mut Inventory, examined: &[(String, String)]) {
    let present: Vec<u8> = found.volumes.iter().map(|v| v.index).collect();
    for (name, export) in examined {
        let tag = |key: &str| export.lines().find_map(|line| line.strip_prefix(key));
        let Some(array) = tag("MD_NAME=") else { continue };
        let array = array.strip_prefix(&format!("{HOMEHOST}:")).unwrap_or(array);
        let Some(index) = volume_of(array) else { continue };
        if present.contains(&index) {
            continue;
        }
        let Some(disk) = found.disks.iter_mut().find(|d| &d.name == name) else { continue };
        if disk.volume.is_some() {
            continue;
        }
        disk.volume = Some(index);
        disk.foreign = false;
        match found.volumes.iter_mut().find(|v| v.index == index) {
            Some(volume) => volume.disks.push(name.clone()),
            None => found.volumes.push(Volume {
                index,
                mode: if tag("MD_LEVEL=") == Some("raid1") { Mode::Raid1 } else { Mode::Raid0 },
                disks: vec![name.clone()],
                failed: Vec::new(),
                stale: Vec::new(),
                health: Health::Incomplete,
            }),
        }
    }
    found.volumes.sort_by_key(|v| v.index);
}

/// Disks that carry the UUID of a mirror or stripe without being a member of
/// it now: a disk that dropped out earlier. `export` is examine().
pub fn add_stale(found: &mut Inventory, export: impl Fn(&str) -> Option<String>) {
    let uuid = |disk: &str| {
        let text = export(disk)?;
        text.lines().find_map(|line| line.strip_prefix("MD_UUID=")).map(String::from)
    };
    for volume in &mut found.volumes {
        if volume.mode == Mode::Single && volume.health != Health::Incomplete {
            continue;
        }
        let members = [volume.disks.as_slice(), volume.failed.as_slice()].concat();
        let Some(array) = members.iter().find_map(|disk| uuid(disk)) else { continue };
        volume.stale = found
            .disks
            .iter()
            .filter(|d| d.volume.is_none() && !members.contains(&d.name))
            .filter(|d| uuid(&d.name).as_ref() == Some(&array))
            .map(|d| d.name.clone())
            .collect();
    }
}

pub fn check_count(mode: Mode, count: usize) -> Result<(), Error> {
    let ok = match mode {
        Mode::Raid1 | Mode::Raid0 => count == 2,
        Mode::Single => count == 1 || count == 2,
    };
    if ok {
        Ok(())
    } else {
        Err(usage("raid1 and raid0 need two disks, single needs one or two"))
    }
}

fn run(program: &str, args: &[&str]) -> Result<String, Error> {
    let out = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| failed(format!("{program}: {e}")))?;
    if !out.status.success() {
        let message = String::from_utf8_lossy(&out.stderr);
        return Err(failed(format!("{program} {}: {}", args.join(" "), message.trim())));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The inventory of the running system.
pub fn list() -> Result<Inventory, Error> {
    let mdstat = fs::read_to_string("/proc/mdstat").map_err(|e| failed(e.to_string()))?;
    let blkid = run("blkid", &[])?;
    let mut found = inventory(Path::new("/sys/block"), &mdstat, &blkid);
    let examined: Vec<(String, String)> = found
        .disks
        .iter()
        .filter(|d| d.foreign)
        .filter_map(|d| Some((d.name.clone(), examine(&d.name)?)))
        .collect();
    add_unassembled(&mut found, &examined);
    add_stale(&mut found, examine);
    Ok(found)
}

/// What the first partition of a disk says about its array.
fn examine(disk: &str) -> Option<String> {
    run("mdadm", &["--examine", "--export", &format!("/dev/{disk}1")]).ok()
}

/// A disk that exists and that nothing uses (not mounted, not in an array).
fn free_disk<'a>(found: &'a Inventory, name: &str) -> Result<&'a Disk, Error> {
    let disk = found
        .disks
        .iter()
        .find(|d| d.name == name)
        .ok_or_else(|| usage(format!("{name}: no such disk")))?;
    if let Some(volume) = disk.volume {
        return Err(unsuitable(format!("{name}: belongs to vol{volume}, destroy it first")));
    }
    OpenOptions::new()
        .read(true)
        .custom_flags(O_EXCL)
        .open(format!("/dev/{name}"))
        .map_err(|e| unsuitable(format!("{name}: in use ({e})")))?;
    if disk.bytes < MIN_BYTES {
        return Err(unsuitable(format!("{name}: smaller than 1 GiB")));
    }
    Ok(disk)
}

/// Overwrite the first MiB, so that no old signature comes back later.
fn wipe(device: &str) -> Result<(), Error> {
    let io = |e: std::io::Error| failed(format!("{device}: {e}"));
    let mut file = OpenOptions::new().write(true).open(device).map_err(io)?;
    file.write_all(&vec![0; 1 << 20]).map_err(io)?;
    file.sync_all().map_err(io)
}

/// Remove everything from a disk, including the partition table.
fn erase(disk: &str) -> Result<(), Error> {
    let partitions: Vec<String> = fs::read_dir(format!("/sys/block/{disk}"))
        .map_err(|e| failed(e.to_string()))?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with(disk))
        .collect();
    for partition in partitions {
        let device = format!("/dev/{partition}");
        // Fails if there is no RAID superblock, which is fine.
        let _ = run("mdadm", &["--zero-superblock", &device]);
        wipe(&device)?;
    }
    // The table first: sgdisk fails on a half destroyed one.
    run("sgdisk", &["--zap-all", &format!("/dev/{disk}")])?;
    wipe(&format!("/dev/{disk}"))
}

/// Erase a disk and give it one partition; returns the partition device.
fn partition(disk: &str, kind: &str) -> Result<String, Error> {
    erase(disk)?;
    let device = format!("/dev/{disk}");
    run("sgdisk", &["-n", "1:0:0", "-t", &format!("1:{kind}"), &device])?;
    let partition = format!("{device}1");
    for _ in 0..50 {
        if Path::new(&partition).exists() {
            wipe(&partition)?;
            return Ok(partition);
        }
        sleep(Duration::from_millis(100));
    }
    Err(failed(format!("{partition} did not appear")))
}

/// Make the file system. The label comes last: a volume that was interrupted
/// half way has none and is never mounted.
fn format_volume(device: &str, index: u8) -> Result<(), Error> {
    // An array can begin where an older one did: its file system, label and
    // all, would be mounted if the power failed now.
    wipe(device)?;
    run("mkfs.ext4", &["-q", "-F", device])?;
    run("e2label", &[device, &format!("{LABEL}{index}")])?;
    mount(device, index)
}

fn is_mounted(point: &str) -> Result<bool, Error> {
    let mounts = fs::read_to_string("/proc/mounts").map_err(|e| failed(e.to_string()))?;
    Ok(mounts.lines().any(|line| line.split(' ').nth(1) == Some(point)))
}

fn mount(device: &str, index: u8) -> Result<(), Error> {
    run("mount", &["-t", "ext4", "-o", "noatime", device, &format!("/data/vol{index}")])?;
    Ok(())
}

pub fn create(mode: Mode, disks: &[String]) -> Result<(), Error> {
    check_count(mode, disks.len())?;
    let found = list()?;
    for (position, name) in disks.iter().enumerate() {
        if disks[..position].contains(name) {
            return Err(usage(format!("{name}: given twice")));
        }
        free_disk(&found, name)?;
    }
    let mut free = VOLUMES.into_iter().filter(|i| {
        !found.volumes.iter().any(|v| v.index == *i) && !Path::new(&format!("/dev/md{i}")).exists()
    });
    let needed = if mode == Mode::Single { disks.len() } else { 1 };
    let indices: Vec<u8> = free.by_ref().take(needed).collect();
    if indices.len() < needed {
        return Err(unsuitable("no free volume, destroy one first"));
    }

    if mode == Mode::Single {
        for (disk, index) in disks.iter().zip(indices) {
            format_volume(&partition(disk, "8300")?, index)?;
        }
        return Ok(());
    }
    let first = partition(&disks[0], "FD00")?;
    let second = partition(&disks[1], "FD00")?;
    let index = indices[0];
    let array = format!("/dev/md{index}");
    // A write-intent bitmap shortens the resync of a mirror; a stripe has none.
    let level: &[&str] = match mode {
        Mode::Raid1 => &["--level=1", "--bitmap=internal"],
        _ => &["--level=0"],
    };
    let homehost = format!("--homehost={HOMEHOST}");
    let name = format!("--name={LABEL}{index}");
    let mut args = vec!["--create", &array, "--run", "--raid-devices=2", "--metadata=1.2"];
    args.extend_from_slice(level);
    args.extend([homehost.as_str(), name.as_str(), first.as_str(), second.as_str()]);
    run("mdadm", &args)?;
    if mode == Mode::Raid1 {
        // A monitor that found no array at boot has ended.
        let _ = run("/etc/init.d/S45monitor", &["start"]);
    }
    format_volume(&array, index)
}

impl Inventory {
    /// The one volume with this number.
    pub fn volume(&self, index: u8) -> Result<&Volume, Error> {
        let mut named = self.volumes.iter().filter(|v| v.index == index);
        let first = named
            .next()
            .ok_or_else(|| unsuitable(format!("vol{index}: no such volume")))?;
        if named.next().is_some() {
            return Err(unsuitable(format!(
                "vol{index}: two volumes have this name, remove the disks of one"
            )));
        }
        Ok(first)
    }
}

/// Put a new disk into a degraded RAID 1.
pub fn replace(index: u8, new_disk: &str) -> Result<(), Error> {
    let found = list()?;
    let target = found.volume(index)?;
    if target.mode != Mode::Raid1 || target.health != Health::Degraded {
        return Err(unsuitable(format!("vol{index}: only a degraded raid1 takes a new disk")));
    }
    let disk = free_disk(&found, new_disk)?;
    let needed = found.disks.iter().filter(|d| target.disks.contains(&d.name)).map(|d| d.bytes).max();
    if Some(disk.bytes) < needed {
        return Err(unsuitable(format!("{new_disk}: smaller than the remaining disk")));
    }
    let new_partition = partition(new_disk, "FD00")?;
    run("mdadm", &[&format!("/dev/md{index}"), "--add", &new_partition])?;
    Ok(())
}

pub fn destroy(index: u8) -> Result<(), Error> {
    let found = list()?;
    let target = found.volume(index)?;
    let point = format!("/data/vol{index}");
    if is_mounted(&point)? {
        run("umount", &[&point]).map_err(|e| unsuitable(e.message))?;
    }
    // A disk that dropped out earlier would bring the old volume back.
    let members = [target.disks.clone(), target.failed.clone(), target.stale.clone()].concat();
    if target.mode != Mode::Single || target.health == Health::Incomplete {
        let array = format!("/dev/md{index}");
        // Before it stops: no new array may find the old file system.
        if target.health != Health::Incomplete {
            wipe(&array)?;
        }
        // An array that could not start is not there to stop.
        let mdstat = fs::read_to_string("/proc/mdstat").map_err(|e| failed(e.to_string()))?;
        if mdstat.lines().any(|line| line.starts_with(&format!("md{index} :"))) {
            run("mdadm", &["--stop", &array])?;
        }
    }
    for disk in &members {
        // A failed member may be gone altogether.
        if found.disks.iter().any(|d| &d.name == disk) {
            erase(disk)?;
        }
    }
    Ok(())
}

/// Volume and UUID of an `mdadm --examine --scan` line, if the array is ours.
pub fn our_array(line: &str) -> Option<(u8, &str)> {
    let tag = |key: &str| line.split_whitespace().find_map(|w| w.strip_prefix(key));
    let name = tag("name=").or_else(|| line.split_whitespace().nth(1)?.strip_prefix("/dev/md/"))?;
    let name = name.strip_prefix(&format!("{HOMEHOST}:")).unwrap_or(name);
    Some((volume_of(name)?, tag("UUID=")?))
}

/// At boot: assemble our arrays, also degraded ones, and mount our volumes.
pub fn mount_all() -> Result<(), Error> {
    for line in run("mdadm", &["--examine", "--scan"])?.lines() {
        let Some((index, uuid)) = our_array(line) else { continue };
        let array = format!("/dev/md{index}");
        if let Err(error) = run("mdadm", &["--assemble", "--run", &array, "--uuid", uuid]) {
            eprintln!("vol{index}: {}", error.message);
        }
    }
    for (device, label) in parse_blkid(&run("blkid", &[])?) {
        let Some(index) = label.as_deref().and_then(volume_of) else { continue };
        let point = format!("/data/vol{index}");
        if is_mounted(&point)? {
            eprintln!("vol{index}: /dev/{device} has the same name, not mounted");
            continue;
        }
        if let Err(error) = mount(&format!("/dev/{device}"), index) {
            eprintln!("vol{index}: {}", error.message);
        }
    }
    Ok(())
}
