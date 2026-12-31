//! The update package, written by board/ts201/mkupdate.py: a text header ending
//! with an empty line, then the kernel, then the system.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::Path;
use std::process::{Command, Stdio};

/// The partitions of the two parts.
pub const KERNEL_SIZE: u64 = 0x200000;
pub const SYSTEM_SIZE: u64 = 0xc00000;

const HEADER_LIMIT: u64 = 4096;
const NOT_A_PACKAGE: &str = "Die Datei ist kein Update-Paket.";

#[derive(Debug)]
pub struct Package {
    pub version: String,
    pub built: String,
    /// Where the parts are in the package.
    pub kernel: Range<u64>,
    pub system: Range<u64>,
}

/// One part as the header describes it.
struct Part {
    length: u64,
    sha256: String,
}

fn read_error(error: io::Error) -> String {
    format!("Die Datei lässt sich nicht lesen: {error}")
}

fn part(value: &str, name: &str, room: u64) -> Result<Part, String> {
    let (length, sha256) = value.split_once(' ').ok_or(NOT_A_PACKAGE)?;
    let length: u64 = length.parse().map_err(|_| NOT_A_PACKAGE)?;
    if length > room {
        return Err(format!("{name} ist zu gross für seine Partition."));
    }
    Ok(Part { length, sha256: sha256.into() })
}

/// The SHA-256 of what is read, with the sha256sum of the system.
fn sha256(data: &mut impl Read) -> io::Result<String> {
    let mut child = Command::new("sha256sum").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let copied = io::copy(data, &mut child.stdin.take().expect("piped"));
    let out = child.wait_with_output()?;
    copied?;
    if !out.status.success() {
        return Err(io::Error::other("sha256sum failed"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).split(' ').next().unwrap_or_default().into())
}

/// Check a package; the message is for the page.
pub fn check(path: &Path) -> Result<Package, String> {
    check_stream(&mut File::open(path).map_err(read_error)?)
}

/// check for a package that is already open or in memory.
pub fn check_stream(data: &mut (impl Read + Seek)) -> Result<Package, String> {
    let total = data.seek(SeekFrom::End(0)).map_err(read_error)?;
    data.seek(SeekFrom::Start(0)).map_err(read_error)?;
    let mut head = Vec::new();
    data.by_ref().take(HEADER_LIMIT).read_to_end(&mut head).map_err(read_error)?;
    if !head.starts_with(b"TS201-UPDATE 1\n") {
        return Err(NOT_A_PACKAGE.into());
    }
    let end = head.windows(2).position(|w| w == b"\n\n").ok_or("Der Kopf des Pakets hat kein Ende.")?;
    let text = std::str::from_utf8(&head[..end]).map_err(|_| NOT_A_PACKAGE)?;
    let lines: Vec<(&str, &str)> =
        text.lines().skip(1).map(|line| line.split_once(' ').unwrap_or((line, ""))).collect();
    let [("board", board), ("version", version), ("built", built), ("kernel", kernel), ("system", system)] =
        lines[..]
    else {
        return Err(NOT_A_PACKAGE.into());
    };
    if board != "ts201" {
        return Err("Das Paket ist für ein anderes Gerät.".into());
    }
    let kernel = part(kernel, "Der Kernel", KERNEL_SIZE)?;
    let system = part(system, "Das System", SYSTEM_SIZE)?;
    // Both lengths fit their partition: no overflow.
    let start = end as u64 + 2;
    let between = start + kernel.length;
    if total != between + system.length {
        return Err("Die Datei ist unvollständig oder hat überzählige Daten.".into());
    }
    let parts = [
        ("Der Kernel", &kernel, start, b"\x27\x05\x19\x56".as_slice()),
        ("Das System", &system, between, b"hsqs".as_slice()),
    ];
    for (name, part, at, magic) in parts {
        data.seek(SeekFrom::Start(at)).map_err(read_error)?;
        let mut first = [0; 4];
        if part.length < 4 || data.read_exact(&mut first).is_err() || first != magic {
            return Err(format!("{name} im Paket hat nicht das erwartete Format."));
        }
        data.seek(SeekFrom::Start(at)).map_err(read_error)?;
        let sum = sha256(&mut data.by_ref().take(part.length))
            .map_err(|e| format!("Die Prüfsumme lässt sich nicht berechnen: {e}"))?;
        if sum != part.sha256 {
            return Err(format!("{name} ist beschädigt: die Prüfsumme stimmt nicht."));
        }
    }
    Ok(Package {
        version: version.into(),
        built: built.into(),
        kernel: start..between,
        system: between..total,
    })
}
