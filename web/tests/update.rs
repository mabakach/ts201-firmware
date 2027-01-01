use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ts201_web::update::package::{check, KERNEL_SIZE, SYSTEM_SIZE};

fn kernel() -> Vec<u8> {
    [b"\x27\x05\x19\x56".as_slice(), &[b'k'; 3000]].concat()
}

fn system() -> Vec<u8> {
    [b"hsqs".as_slice(), &[b's'; 5000]].concat()
}

fn sha(data: &[u8]) -> String {
    let mut child = Command::new("sha256sum").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    let out = child.wait_with_output().unwrap();
    String::from_utf8_lossy(&out.stdout).split(' ').next().unwrap().to_string()
}

fn header(kernel: &[u8], system: &[u8]) -> String {
    format!(
        "TS201-UPDATE 1\nboard ts201\nversion 9.9.9 (test)\nbuilt 2026-12-31 12:00 UTC\n\
         kernel {} {}\nsystem {} {}\n\n",
        kernel.len(), sha(kernel), system.len(), sha(system)
    )
}

fn file(name: &str, data: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("ts201-update-{}-{name}", std::process::id()));
    std::fs::write(&path, data).unwrap();
    path
}

fn package(header: &str, kernel: &[u8], system: &[u8]) -> Vec<u8> {
    [header.as_bytes(), kernel, system].concat()
}

fn good() -> Vec<u8> {
    package(&header(&kernel(), &system()), &kernel(), &system())
}

/// The message a package with these bytes is refused with.
fn refused(name: &str, data: &[u8]) -> String {
    let path = file(name, data);
    let message = check(&path).expect_err(name);
    std::fs::remove_file(path).unwrap();
    german(&message)
}

fn german(message: &ts201_web::i18n::Msg) -> String {
    ts201_web::i18n::translate(&message.html(), "de")
}

fn says(message: &str, part: &str) {
    assert!(message.contains(part), "{message:?} does not contain {part:?}");
}

#[test]
fn gutes_paket() {
    let path = file("good", &good());
    let found = check(&path).unwrap();
    assert_eq!(found.version, "9.9.9 (test)");
    assert_eq!(found.built, "2026-12-31 12:00 UTC");
    let data = std::fs::read(&path).unwrap();
    assert_eq!(&data[found.kernel.start as usize..found.kernel.end as usize], kernel());
    assert_eq!(&data[found.system.start as usize..found.system.end as usize], system());
}

#[test]
fn falsche_kennung() {
    says(&refused("magic", b"PK\x03\x04 something else\n\n"), "kein Update-Paket");
    says(&refused("empty", b""), "kein Update-Paket");
}

#[test]
fn anderes_geraet() {
    let text = header(&kernel(), &system()).replace("board ts201", "board ts209");
    says(&refused("board", &package(&text, &kernel(), &system())), "anderes Gerät");
}

#[test]
fn kopf_ohne_ende() {
    let data = [b"TS201-UPDATE 1\n".as_slice(), &[b'x'; 10_000]].concat();
    says(&refused("endless", &data), "Kopf");
}

#[test]
fn datei_zu_kurz() {
    let mut data = good();
    data.pop();
    says(&refused("short", &data), "unvollständig");
}

#[test]
fn datei_zu_lang() {
    let mut data = good();
    data.push(0);
    says(&refused("long", &data), "unvollständig");
}

#[test]
fn kernel_beschaedigt() {
    let mut data = good();
    let at = data.len() - system().len() - 1;
    data[at] ^= 1;
    says(&refused("badkernel", &data), "Kernel ist beschädigt");
}

#[test]
fn system_beschaedigt() {
    let mut data = good();
    *data.last_mut().unwrap() ^= 1;
    says(&refused("badsystem", &data), "System ist beschädigt");
}

#[test]
fn kein_uimage() {
    let other = vec![b'x'; 100];
    let data = package(&header(&other, &system()), &other, &system());
    says(&refused("nouimage", &data), "Kernel");
}

#[test]
fn kein_squashfs() {
    let other = vec![b'x'; 100];
    let data = package(&header(&kernel(), &other), &kernel(), &other);
    says(&refused("nosquashfs", &data), "System");
}

#[test]
fn kernel_zu_gross() {
    let big = [kernel(), vec![0; KERNEL_SIZE as usize]].concat();
    let data = package(&header(&big, &system()), &big, &system());
    says(&refused("bigkernel", &data), "zu gross");
    let big = [system(), vec![0; SYSTEM_SIZE as usize]].concat();
    let data = package(&header(&kernel(), &big), &kernel(), &big);
    says(&refused("bigsystem", &data), "zu gross");
}

#[test]
fn laenge_ueberlaeuft() {
    for length in ["18446744073709551615", "99999999999999999999999", "-1", "0"] {
        let text = header(&kernel(), &system())
            .replace(&format!("system {}", system().len()), &format!("system {length}"));
        let message = refused("overflow", &package(&text, &kernel(), &system()));
        assert!(!message.is_empty(), "{length}");
    }
}

#[test]
fn von_mkupdate_erzeugt() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../board/ts201/mkupdate.py");
    let kernel = file("mk-kernel", &kernel());
    let system = file("mk-system", &system());
    let release = file("mk-release", b"version\t9.9.9 (test)\nbuilt\tnow\n");
    let output = file("mk-output", b"");
    let done = Command::new("python3").arg(script)
        .args([&kernel, &system, &release, &output]).status().unwrap();
    assert!(done.success());
    assert_eq!(check(&output).unwrap().version, "9.9.9 (test)");
}

use ts201_web::update::flash::{write_image, Mtd};

const SECTOR: usize = 64;

/// A flash in memory: writing without erasing only clears bits.
struct Flash {
    data: Vec<u8>,
    erased: Vec<usize>,
    /// How many writes still go wrong.
    faults: usize,
}

impl Flash {
    fn new(sectors: usize) -> Flash {
        Flash { data: vec![0; sectors * SECTOR], erased: Vec::new(), faults: 0 }
    }
}

impl Mtd for Flash {
    fn sector(&self) -> usize {
        SECTOR
    }

    fn size(&self) -> usize {
        self.data.len()
    }

    fn read(&mut self, offset: usize, buf: &mut [u8]) -> std::io::Result<()> {
        buf.copy_from_slice(&self.data[offset..offset + buf.len()]);
        Ok(())
    }

    fn erase(&mut self, offset: usize) -> std::io::Result<()> {
        assert_eq!(offset % SECTOR, 0);
        self.erased.push(offset);
        self.data[offset..offset + SECTOR].fill(0xff);
        Ok(())
    }

    fn write(&mut self, offset: usize, data: &[u8]) -> std::io::Result<()> {
        for (at, byte) in data.iter().enumerate() {
            self.data[offset + at] &= byte;
        }
        if self.faults > 0 {
            self.faults -= 1;
            self.data[offset] ^= 0x10;
        }
        Ok(())
    }
}

/// Two and a half sectors that differ from each other.
fn image() -> Vec<u8> {
    (0..SECTOR * 5 / 2).map(|i| (i % 251) as u8).collect()
}

#[test]
fn schreibt_image() {
    let mut flash = Flash::new(4);
    assert_eq!(write_image(&mut flash, &image()), Ok(4));
    assert_eq!(flash.data[..image().len()], image());
    assert!(flash.data[image().len()..].iter().all(|&b| b == 0xff));
}

#[test]
fn gleiche_sektoren_bleiben() {
    let mut flash = Flash::new(4);
    write_image(&mut flash, &image()).unwrap();
    flash.erased.clear();
    assert_eq!(write_image(&mut flash, &image()), Ok(0));
    assert!(flash.erased.is_empty());
    let mut changed = image();
    changed[SECTOR + 3] ^= 1;
    assert_eq!(write_image(&mut flash, &changed), Ok(1));
    assert_eq!(flash.erased, [SECTOR]);
}

#[test]
fn ein_fehlversuch_wird_wiederholt() {
    let mut flash = Flash::new(4);
    flash.faults = 2;
    assert_eq!(write_image(&mut flash, &image()), Ok(4));
    assert_eq!(flash.data[..image().len()], image());
}

#[test]
fn dreimal_falsch_ist_ein_fehler() {
    let mut flash = Flash::new(4);
    flash.faults = 3;
    let message = write_image(&mut flash, &image()).unwrap_err();
    says(&message, "0x0");
    assert_eq!(flash.erased, [0, 0, 0]);
}

#[test]
fn image_groesser_als_partition() {
    let mut flash = Flash::new(2);
    says(&write_image(&mut flash, &image()).unwrap_err(), "Partition");
    assert!(flash.erased.is_empty());
}

use ts201_web::update::install::{partitions, ready};

/// /proc/mtd of the TS-201.
const PROC_MTD: &str = "dev:    size   erasesize  name\n\
    mtd0: 00200000 00020000 \"Kernel\"\n\
    mtd1: 00c00000 00020000 \"System\"\n\
    mtd2: 00100000 00020000 \"Vendor\"\n\
    mtd3: 00040000 00020000 \"U-Boot\"\n\
    mtd4: 00020000 00020000 \"U-Boot Config\"\n\
    mtd5: 000a0000 00020000 \"Config\"\n";

const CMDLINE: &str = "console=ttyS0,115200 root=/dev/mtdblock1 rootfstype=squashfs ro\n";

#[test]
fn partitionen_des_geraets() {
    let (kernel, system) = partitions(PROC_MTD).unwrap();
    assert_eq!((kernel.number, kernel.size, kernel.sector), (0, 0x200000, 0x20000));
    assert_eq!((system.number, system.size, system.sector), (1, 0xc00000, 0x20000));
    assert_eq!(ready(PROC_MTD, CMDLINE), Ok(()));
}

#[test]
fn partition_fehlt_oder_passt_nicht() {
    says(&german(&partitions(&PROC_MTD.replace("\"System\"", "\"Other\"")).unwrap_err()), "System");
    says(&german(&partitions(&PROC_MTD.replace("00c00000", "00d00000")).unwrap_err()), "System");
    says(&german(&partitions(&PROC_MTD.replace("00200000 00020000", "00200000 00000000")).unwrap_err()), "Kernel");
    assert!(partitions("").is_err());
}

#[test]
fn nur_das_system_aus_dem_flash() {
    for cmdline in ["root=/dev/ram0", "root=/dev/mtdblock0", "root=/dev/mtdblock10",
                    "root=/dev/mtdblock1 root=/dev/sda", "console=ttyS0"] {
        says(&german(&ready(PROC_MTD, cmdline).unwrap_err()), "Flash");
    }
}
