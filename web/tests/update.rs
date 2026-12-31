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
    message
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
