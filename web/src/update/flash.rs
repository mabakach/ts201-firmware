//! Writing an image into a partition of the flash, sector by sector.

use std::ffi::{c_int, c_ulong};
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileExt;

/// A partition of the flash.
pub trait Mtd {
    /// The size of an erase sector; 128 KiB on the device.
    fn sector(&self) -> usize;
    fn size(&self) -> usize;
    fn read(&mut self, offset: usize, buf: &mut [u8]) -> io::Result<()>;
    /// Erase one sector.
    fn erase(&mut self, offset: usize) -> io::Result<()>;
    fn write(&mut self, offset: usize, data: &[u8]) -> io::Result<()>;
}

const TRIES: usize = 3;

/// Erase, write and read back, up to TRIES times.
fn write_sector(mtd: &mut dyn Mtd, offset: usize, wanted: &[u8], found: &mut [u8]) -> Result<(), String> {
    let mut reason = String::new();
    for _ in 0..TRIES {
        let done = mtd.erase(offset).and_then(|()| {
            // An erased sector is all 0xff already.
            if wanted.iter().any(|&b| b != 0xff) {
                mtd.write(offset, wanted)?;
            }
            mtd.read(offset, found)
        });
        match done {
            Ok(()) if found == wanted => return Ok(()),
            Ok(()) => reason = "read back differs".into(),
            Err(error) => reason = error.to_string(),
        }
    }
    Err(format!("sector at {offset:#x}: {reason}"))
}

/// Make the partition hold the image, followed by 0xff. Sectors that already
/// do are left alone. Returns the number of sectors written.
pub fn write_image(mtd: &mut dyn Mtd, image: &[u8]) -> Result<usize, String> {
    let (sector, size) = (mtd.sector(), mtd.size());
    if sector == 0 || size % sector != 0 {
        return Err(format!("Partition of {size} bytes with sectors of {sector}"));
    }
    if image.len() > size {
        return Err(format!("Partition of {size} bytes is too small for {} bytes", image.len()));
    }
    let mut wanted = vec![0; sector];
    let mut found = vec![0; sector];
    let mut written = 0;
    for offset in (0..size).step_by(sector) {
        let rest = image.get(offset..).unwrap_or_default();
        let length = rest.len().min(sector);
        wanted[..length].copy_from_slice(&rest[..length]);
        wanted[length..].fill(0xff);
        if mtd.read(offset, &mut found).is_ok() && found == wanted {
            continue;
        }
        write_sector(mtd, offset, &wanted, &mut found)?;
        written += 1;
    }
    Ok(written)
}

/// struct erase_info_user of <mtd/mtd-abi.h>.
#[repr(C)]
struct EraseInfo {
    start: u32,
    length: u32,
}

/// _IOW('M', 2, struct erase_info_user); PowerPC numbers the direction
/// differently.
#[cfg(target_arch = "powerpc")]
const MEMERASE: c_ulong = 0x8008_4d02;
#[cfg(not(target_arch = "powerpc"))]
const MEMERASE: c_ulong = 0x4008_4d02;

extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
}

/// A partition as /dev/mtdN.
pub struct Device {
    file: File,
    size: usize,
    sector: usize,
}

impl Device {
    pub fn open(number: u8, size: usize, sector: usize) -> io::Result<Device> {
        let file = File::options().read(true).write(true).open(format!("/dev/mtd{number}"))?;
        Ok(Device { file, size, sector })
    }
}

impl Mtd for Device {
    fn sector(&self) -> usize {
        self.sector
    }

    fn size(&self) -> usize {
        self.size
    }

    fn read(&mut self, offset: usize, buf: &mut [u8]) -> io::Result<()> {
        self.file.read_exact_at(buf, offset as u64)
    }

    fn erase(&mut self, offset: usize) -> io::Result<()> {
        let info = EraseInfo { start: offset as u32, length: self.sector as u32 };
        // SAFETY: MEMERASE reads the two numbers it is given a pointer to.
        if unsafe { ioctl(self.file.as_raw_fd(), MEMERASE, &info as *const EraseInfo) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn write(&mut self, offset: usize, data: &[u8]) -> io::Result<()> {
        self.file.write_all_at(data, offset as u64)
    }
}
