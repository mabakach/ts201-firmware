use std::fs;
use std::path::PathBuf;

use ts201_web::storage::{add_stale, add_unassembled, check_count, inventory, our_array, smart_state, Health, Mode, Smart};

const GIB: u64 = 1 << 30;

/// A /sys/block with the given disks, each with its partitions.
fn sys_block(name: &str, disks: &[(&str, u64, &[&str])]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ts201-sys-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (disk, bytes, partitions) in disks {
        let dir = root.join(disk);
        fs::create_dir_all(dir.join("device")).unwrap();
        fs::write(dir.join("size"), format!("{}\n", bytes / 512)).unwrap();
        fs::write(dir.join("device/model"), "QEMU HARDDISK   \n").unwrap();
        for partition in *partitions {
            fs::create_dir_all(dir.join(partition)).unwrap();
        }
    }
    fs::create_dir_all(root.join("mtdblock0")).unwrap();
    fs::create_dir_all(root.join("md1")).unwrap();
    root
}

#[test]
fn empty_and_foreign_disks() {
    let sys = sys_block("foreign", &[("sda", 2 * GIB, &[]), ("sdb", 2 * GIB, &["sdb1"])]);
    let blkid = "/dev/sdb1: LABEL=\"DataVol1\" UUID=\"x\" TYPE=\"ext3\"\n";
    let found = inventory(&sys, "Personalities : [raid1]\nunused devices: <none>\n", blkid);

    assert_eq!(found.disks.len(), 2);
    assert_eq!(found.disks[0].name, "sda");
    assert_eq!(found.disks[0].bytes, 2 * GIB);
    assert_eq!(found.disks[0].model, "QEMU HARDDISK");
    assert!(!found.disks[0].foreign);
    assert!(found.disks[1].foreign);
    assert!(found.volumes.is_empty());
}

#[test]
fn a_filesystem_on_the_whole_disk_is_foreign() {
    let sys = sys_block("whole", &[("sda", 2 * GIB, &[])]);
    let found = inventory(&sys, "", "/dev/sda: UUID=\"x\" TYPE=\"ext2\"\n");
    assert!(found.disks[0].foreign);
}

#[test]
fn raid_volume_with_its_health() {
    let sys = sys_block("raid", &[("sda", 2 * GIB, &["sda1"]), ("sdb", 2 * GIB, &["sdb1"])]);
    let blkid = "/dev/md1: LABEL=\"ts201-vol1\" TYPE=\"ext4\"\n";
    let healthy = "md1 : active raid1 sdb1[1] sda1[0]\n      2093 blocks super 1.2 [2/2] [UU]\n";
    let found = inventory(&sys, healthy, blkid);
    let volume = &found.volumes[0];
    assert_eq!((volume.index, volume.mode), (1, Mode::Raid1));
    assert_eq!(volume.disks, ["sda", "sdb"]);
    assert_eq!(volume.health, Health::Clean);
    assert_eq!(found.disks[0].volume, Some(1));
    assert!(!found.disks[0].foreign);

    let degraded = "md1 : active raid1 sda1[0]\n      2093 blocks super 1.2 [2/1] [U_]\n";
    assert_eq!(inventory(&sys, degraded, blkid).volumes[0].health, Health::Degraded);

    let resync = "md1 : active raid1 sdb1[2] sda1[0]\n      2093 blocks super 1.2 [2/1] [U_]\n      [==>..................]  recovery = 12.6% (1/8) finish=1.0min\n";
    assert_eq!(inventory(&sys, resync, blkid).volumes[0].health, Health::Resync(12));

    let stripe = "md1 : active raid0 sdb1[1] sda1[0]\n      4186 blocks super 1.2 512k chunks\n";
    let volume = &inventory(&sys, stripe, blkid).volumes[0];
    assert_eq!((volume.mode, volume.health), (Mode::Raid0, Health::Clean));
}

#[test]
fn single_disk_volume() {
    let sys = sys_block("single", &[("sdc", 2 * GIB, &["sdc1"])]);
    let found = inventory(&sys, "", "/dev/sdc1: LABEL=\"ts201-vol2\" TYPE=\"ext4\"\n");
    assert_eq!((found.volumes[0].index, found.volumes[0].mode), (2, Mode::Single));
    assert_eq!(found.disks[0].volume, Some(2));
}

#[test]
fn number_of_disks_per_mode() {
    for (mode, allowed) in [(Mode::Raid1, &[2][..]), (Mode::Raid0, &[2]), (Mode::Single, &[1, 2])] {
        for count in 0..4 {
            assert_eq!(check_count(mode, count).is_ok(), allowed.contains(&count), "{mode:?} {count}");
        }
    }
}

#[test]
fn only_arrays_named_by_this_system_are_assembled() {
    // mdadm 4.3 gives the name as path only, other versions add name=.
    let uuid = "e1922f0b:6ffb7770:d059401a:6e28a75d";
    let line = |rest: &str| format!("ARRAY {rest} metadata=1.2 UUID={uuid}");
    assert_eq!(our_array(&line("/dev/md/ts201-vol1")), Some((1, uuid)));
    assert_eq!(our_array(&line("/dev/md/ts201:ts201-vol2")), Some((2, uuid)));
    assert_eq!(our_array(&format!("{} name=ts201:ts201-vol2", line("/dev/md/x"))), Some((2, uuid)));
    assert_eq!(our_array(&line("/dev/md/0")), None);
    assert_eq!(our_array(&line("/dev/md/nas:ts201-vol1")), None);
}

#[test]
fn smart_state_from_smartctl_output() {
    let ata = "=== START OF READ SMART DATA SECTION ===\n\
               SMART overall-health self-assessment test result: PASSED\n";
    assert_eq!(smart_state(ata), Smart::Passed);
    let dying = "SMART overall-health self-assessment test result: FAILED!\n\
                 Drive failure expected in less than 24 hours. SAVE ALL DATA.\n";
    assert_eq!(smart_state(dying), Smart::Failed);
    assert_eq!(smart_state("SMART Health Status: OK\n"), Smart::Passed);
    assert_eq!(smart_state("SMART support is: Unavailable - device lacks SMART capability.\n"),
               Smart::Unknown);
    assert_eq!(smart_state(""), Smart::Unknown);
}

#[test]
fn an_array_without_a_file_system_is_an_incomplete_volume() {
    let sys = sys_block("half", &[("sda", 2 * GIB, &["sda1"]), ("sdb", 2 * GIB, &["sdb1"])]);
    let active = "md1 : active raid1 sdb1[1] sda1[0]\n      2093 blocks super 1.2 [2/2] [UU]\n";
    let found = inventory(&sys, active, "");
    assert_eq!(found.volumes[0].health, Health::Incomplete);
    assert_eq!(found.volumes[0].disks, ["sda", "sdb"]);
    assert_eq!(found.disks[0].volume, Some(1));
    assert!(!found.disks[0].foreign);

    // A stripe with a missing member stays inactive and holds its disk.
    let inactive = "md2 : inactive sda1[0](S)\n      2093 blocks super 1.2\n";
    let found = inventory(&sys, inactive, "");
    assert_eq!((found.volumes[0].index, found.volumes[0].health), (2, Health::Incomplete));
    assert_eq!(found.disks[0].volume, Some(2));

    // Arrays with other numbers are not ours.
    let other = "md9 : active raid1 sda1[0]\n      2093 blocks [2/1] [U_]\n";
    assert!(inventory(&sys, other, "").volumes.is_empty());
}

#[test]
fn a_failed_member_still_belongs_to_its_volume() {
    let sys = sys_block("failed", &[("sda", 2 * GIB, &["sda1"]), ("sdb", 2 * GIB, &["sdb1"])]);
    let mdstat = "md1 : active raid1 sdb1[1](F) sda1[0]\n      2093 blocks super 1.2 [2/1] [U_]\n";
    let found = inventory(&sys, mdstat, "/dev/md1: LABEL=\"ts201-vol1\" TYPE=\"ext4\"\n");
    assert_eq!(found.volumes[0].disks, ["sda"]);
    assert_eq!(found.volumes[0].failed, ["sdb"]);
    assert_eq!(found.disks[1].volume, Some(1));
}

#[test]
fn two_volumes_with_one_name_are_not_told_apart() {
    let sys = sys_block("twice", &[("sda", 2 * GIB, &["sda1"]), ("sdb", 2 * GIB, &["sdb1"])]);
    let blkid = "/dev/sda1: LABEL=\"ts201-vol1\" TYPE=\"ext4\"\n\
                 /dev/sdb1: LABEL=\"ts201-vol1\" TYPE=\"ext4\"\n";
    let found = inventory(&sys, "", blkid);
    let error = found.volume(1).unwrap_err();
    assert_eq!(error.code, 3);
    assert!(error.message.contains("two"), "{}", error.message);
}

#[test]
fn members_of_an_array_that_cannot_start_are_an_incomplete_volume() {
    let sys = sys_block("unstarted", &[("sda", 2 * GIB, &["sda1"]), ("sdb", 2 * GIB, &["sdb1"])]);
    let export = |name: &str| format!("MD_LEVEL=raid0\nMD_DEVICES=2\nMD_NAME={name}\nMD_UUID=a\n");
    let examined = [("sda".to_string(), export("ts201:ts201-vol1"))];
    let mut found = inventory(&sys, "", "");
    add_unassembled(&mut found, &examined);
    let volume = found.volume(1).unwrap();
    assert_eq!((volume.mode, volume.health), (Mode::Raid0, Health::Incomplete));
    assert_eq!(volume.disks, ["sda"]);
    assert_eq!(found.disks[0].volume, Some(1));
    assert!(!found.disks[0].foreign);
    // Nobody else's array, and no second entry beside a volume that is there.
    assert!(found.disks[1].foreign);

    let mut found = inventory(&sys, "", "/dev/sdb1: LABEL=\"ts201-vol1\" TYPE=\"ext4\"\n");
    add_unassembled(&mut found, &examined);
    assert_eq!(found.volumes.len(), 1);
    assert!(found.disks[0].foreign);

    let mut found = inventory(&sys, "", "");
    add_unassembled(&mut found, &[("sda".to_string(), export("qnap:0"))]);
    assert!(found.volumes.is_empty());
}

#[test]
fn a_member_that_dropped_out_is_listed_with_its_volume() {
    let sys = sys_block("stale", &[("sda", 2 * GIB, &["sda1"]), ("sdb", 2 * GIB, &["sdb1"]),
                                   ("sdc", 2 * GIB, &["sdc1"])]);
    let mdstat = "md1 : active raid1 sda1[0]\n      1000 blocks [2/1] [U_]\n";
    let blkid = "/dev/md1: LABEL=\"ts201-vol1\" TYPE=\"ext4\"\n\
                 /dev/sdb1: TYPE=\"linux_raid_member\"\n/dev/sdc1: TYPE=\"linux_raid_member\"\n";
    let mut found = inventory(&sys, mdstat, blkid);
    let export = |uuid: &str| format!("MD_UUID={uuid}\n");
    add_stale(&mut found, |disk| match disk {
        "sda" | "sdb" => Some(export("one")),
        _ => Some(export("two")),
    });
    let volume = found.volume(1).unwrap();
    assert_eq!(volume.disks, ["sda"]);
    assert_eq!(volume.stale, ["sdb"]);
}
