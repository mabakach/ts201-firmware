# Konsolenprotokoll TS-201

Aufgezeichnet am 30.12.2026 mit `picocom`, ohne Platten. MAC- und IP-Adressen sind ersetzt.

## Start der QNAP-Firmware

```
U-Boot 1.1.2 (Aug 28 2005 - 13:37:25) QNAP System, Inc.

CPU:   MPC8245 Revision 1.4 at 266.666 MHz: 16 kB I-Cache 16 kB D-Cache
Board: Sandpoint 8245 Unity ##Test not implemented yet##
I2C:   ready
DRAM:  128 MB
FLASH: S29GL128N, 16 MB
In:    serial
Out:   serial
Err:   serial
Net:   No ethernet found.
Hit any key to stop autoboot:  1  0
## Booting image at ff000000 ...
   Image Name:   QNAP Linux-2.6.12.3
   Image Type:   PowerPC Linux Kernel Image (gzip compressed)
   Data Size:    1964631 Bytes =  1.9 MB
   Load Address: 00000000
   Entry Point:  00000000
   Verifying Checksum ... OK
   Uncompressing Kernel Image ... OK
## Loading RAMDisk Image at ff200000 ...
   Image Name:   QNAP RAM Disk
   Image Type:   PowerPC Linux RAMDisk Image (gzip compressed)
   Data Size:    2744834 Bytes =  2.6 MB
   Load Address: 00000000
   Entry Point:  00000000
   Verifying Checksum ... OK
   Loading Ramdisk to 07c8f000, end 07f2d202 ... OK
Linux version 2.6.12.3 (root@NasPPC.qnap.com.tw) (gcc version 3.4.3) #46 Mon Aug 27 16:25:14 CST 2007
Motorola SPS Sandpoint Test Platform
Port by QNAP Systems, Inc. (sales@qnap.com.tw)
Built 1 zonelists
Kernel command line: console=ttyS0,115200n8 root=/dev/ram
OpenPIC Version 1.2 (1 CPUs and 10 IRQ sources) at fdf40000
PID hash table entries: 1024 (order: 10, 16384 bytes)
Console: colour dummy device 80x25
Dentry cache hash table entries: 32768 (order: 5, 131072 bytes)
Inode-cache hash table entries: 16384 (order: 4, 65536 bytes)
Memory: 122880k available (2564k kernel code, 1388k data, 112k init, 0k highmem)
Mount-cache hash table entries: 512
checking if image is initramfs...it isn't (no cpio magic); looks like an initrd
Freeing initrd memory: 2680k freed
NET: Registered protocol family 16
PCI: Probing PCI hardware
PCI: Cannot allocate resource region 1 of device 0000:00:00.0
SCSI subsystem initialized
usbcore: registered new driver usbfs
usbcore: registered new driver hub
VFS: Disk quotas dquot_6.5.1
Dquot-cache hash table entries: 1024 (order 0, 4096 bytes)
Installing knfsd (copyright (C) 1996 okir@monad.swb.de).
NTFS driver 2.1.22 [Flags: R/W].
i8042.c: No controller found.
Serial: 8250/16550 driver $Revision: 1.1.1.1 $ 1 ports, IRQ sharing disabled
ttyS0 at MMIO 0x0 (irq = 25) is a 16550A
io scheduler noop registered
io scheduler anticipatory registered
io scheduler deadline registered
io scheduler cfq registered
RAMDISK driver initialized: 16 RAM disks of 40960K size 1024 blocksize
loop: loaded (max 8 devices)
Intel(R) PRO/1000 Network Driver - version 6.0.54-k2
Copyright (c) 1999-2004 Intel Corporation.
libata(0000:00:0d.0): cache line size not set.  Driver may not function
libata 0000:00:0d.0: Applying R_ERR on DMA activate FIS errata fix
create proc entry succeed!
ata1: SATA max UDMA/100 cmd 0xC9000E80 ctl 0xC9000E8A bmdma 0xC9000E00 irq 16
ata2: SATA max UDMA/100 cmd 0xC9000EC0 ctl 0xC9000ECA bmdma 0xC9000E08 irq 16
ata1: no device found (phy stat 00000000)
scsi0 : libata
ata2: no device found (phy stat 00000000)
scsi1 : libata
physmap flash device: 1000000 at ff000000
phys_mapped_flash: Found 1 x16 devices at 0x0 in 8-bit bank
 Amd/Fujitsu Extended Query Table at 0x0040
phys_mapped_flash: CFI does not contain boot bank location. Assuming top.
number of CFI chips: 1
cfi_cmdset_0002: Disabling erase-suspend-program due to code brokenness.
cmdlinepart partition parsing not available
RedBoot partition parsing not available
Using physmap partition definition
Creating 7 MTD partitions on "phys_mapped_flash":
0x00f00000-0x00f40000 : "U-Boot"
0x00000000-0x00200000 : "Kernel"
0x00200000-0x00500000 : "RootFS1"
0x00500000-0x00e00000 : "RootFS2"
0x00e00000-0x00f00000 : "Vendor"
0x00f40000-0x00f60000 : "U-Boot Config"
0x00f60000-0x01000000 : "NAS Config"
ehci_hcd 0000:00:0e.2: NEC Corporation USB 2.0
ehci_hcd 0000:00:0e.2: new USB bus registered, assigned bus number 1
ehci_hcd 0000:00:0e.2: irq 17, io mem 0xbfffcf00
ehci_hcd 0000:00:0e.2: park 0
ehci_hcd 0000:00:0e.2: USB 2.0 initialized, EHCI 1.00, driver 10 Dec 2004
hub 1-0:1.0: USB hub found
hub 1-0:1.0: 5 ports detected
ohci_hcd 0000:00:0e.0: NEC Corporation USB
ohci_hcd 0000:00:0e.0: new USB bus registered, assigned bus number 2
ohci_hcd 0000:00:0e.0: irq 17, io mem 0xbfffe000
hub 2-0:1.0: USB hub found
hub 2-0:1.0: 3 ports detected
ohci_hcd 0000:00:0e.1: NEC Corporation USB (#2)
ohci_hcd 0000:00:0e.1: new USB bus registered, assigned bus number 3
ohci_hcd 0000:00:0e.1: irq 17, io mem 0xbfffd000
hub 3-0:1.0: USB hub found
hub 3-0:1.0: 2 ports detected
usbcore: registered new driver usblp
drivers/usb/class/usblp.c: v0.13: USB Printer Device Class driver
Initializing USB Mass Storage driver...
usbcore: registered new driver usb-storage
USB Mass Storage support registered.
create proc entry succeed!
md: linear personality registered as nr 1
md: raid0 personality registered as nr 2
md: raid1 personality registered as nr 3
md: md driver 0.90.1 MAX_MD_DEVS=256, MD_SB_DISKS=27
NET: Registered protocol family 2
IP: routing cache hash table of 1024 buckets, 8Kbytes
TCP established hash table entries: 8192 (order: 4, 65536 bytes)
TCP bind hash table entries: 8192 (order: 3, 32768 bytes)
TCP: Hash tables configured (established 8192 bind 8192)
NET: Registered protocol family 1
NET: Registered protocol family 17
NET: Registered protocol family 4
NET: Registered protocol family 5
md: Autodetecting RAID arrays.
md: autorun ...
md: ... autorun DONE.
RAMDISK: Compressed image found at block 0
VFS: Mounted root (ext2 filesystem) readonly.
Freeing unused kernel memory: 112k init
check_if_hd_ready_TS_201...
dd: /dev/sdareal4: No such device or address
dd: /dev/sdb4: No such device or address
No Valid HD Existed...
dd: /dev/sda4: Invalid argument
sysinfo: Module loaded.
i2c-s3531a: S-353x0A Reset.
i2c-s3531a: Device Type [S-353x0A]
i2c-s3531a: i2c S-3531A/S-353X0A driver, (C) 2001-2005 Copyright QNAP Systems, Inc.
eth0: r10001.03, the Linux device driver for Realtek Ethernet Controllers at 0xbffe00, <MAC>, IRQ 18
eth0: Auto-negotiation Enabled.
Realtek RTL8169/8110 Family Gigabit Ethernet Network Adapter
Driver version:1.03
Released date:2006/05/26
Link Status:Not Linked
I/O Base:0xBFFE00(I/O port)
IRQ:18
initializing MAC address...
EXT2-fs warning: maximal mount count reached, running e2fsck is recommended
/dev/sda NOT existed, mirror=-1.
/dev/sdb NOT existed, mirror=-1.
---------(i=0, valid_hd=0)----------
iden=-1
ret_sync_hwaddr=-1
Umount /dev/sda1 ...OK!!
Umount /dev/sdb1 ...OK!!
Enable_Config_Mirror-----(0)(-1)(-1)-EXT3-fs: unable to read superblock
----
-----
MDADM_Make_Raid....cmd=/sbin/mdadm -C --force --run /dev/md5 --level=1 --raid-devices=2 /dev/sda2 /dev/sdb2 > /dev/null
mdadm: Cannot open /dev/sda2: No such device or address
mdadm: Cannot open /dev/sdb2: No such device or address
mdadm: create aborted
mkswap: error: swap area needs to be at least 40kB
Usage: mkswap [-c] [-v0|-v1] [-pPAGESZ] [-L label] /dev/name [blocks]
Unable to find swap-space signature
swapon: /dev/md5: Invalid argument
MDADM_Make_Raid....cmd=/sbin/mdadm -C --force --run /dev/md5 --level=1 --raid-devices=2 /dev/sda2 /dev/sdb2 > /dev/null
mdadm: Cannot open /dev/sda2: No such device or address
mdadm: Cannot open /dev/sdb2: No such device or address
mdadm: create aborted
mkswap: error: swap area needs to be at least 40kB
Usage: mkswap [-c] [-v0|-v1] [-pPAGESZ] [-L label] /dev/name [blocks]
Unable to find swap-space signature
swapon: /dev/md5: Invalid argument
log hidden config directory not exist, initial 10K log file... [OK]
Starting Disk initialized:
	Volume 1 is a single volume!
	Single-disk 1 dosen't exist!
	Volume 2 is a single volume!
	Single-disk 2 dosen't exist!
Create_Disk_External_Storage_Conf..............
NASAC367D

[: unknown operand
Stopping network...Stopped.
Starting network...DHCP
Speed: 100
ddns update.
add successInitializing random number generator... done.
Starting thttpd services: thttpd.
Starting Qthttpd services: Qthttpd.
Starting FTP services: proftpd.
Volume not ready for btd.
Starting ImRd service:
msgget: Calling msgget(7843,950)
msgget: msgget succeeded: msgid = 32769
.
Starting periodic command scheduler: Jan  1 00:00:44 crond[590]: crond 2.3.2 dillon, started, log level 9

crond.
use PIC1 as default image
Starting ntpdate daemon:
Starting stunnel services:2000.01.01 00:00:46 LOG7[638:1024]: RAND_status claims sufficient entropy for the PRNG
2000.01.01 00:00:46 LOG6[638:1024]: PRNG seeded successfully
2000.01.01 00:00:46 LOG4[638:1024]: Wrong permissions on /etc/stunnel/stunnel.pem
2000.01.01 00:00:46 LOG7[638:1024]: Certificate: /etc/stunnel/stunnel.pem
2000.01.01 00:00:46 LOG7[638:1024]: Key file: /etc/stunnel/stunnel.pem
2000.01.01 00:00:46 LOG7[638:1024]: SSL context initialized for service https
 stunnel.
Starting TwonkyMedia: disabled.
Starting iTune Services: disabled.
Starting rsync server...
EXT2-fs warning: maximal mount count reached, running e2fsck is recommended
Starting autorun script:
telnetd: starting
  port: 13131; login program: /bin/naslogin
Starting AppleTalk Servi

Welcome to QNAP Systems Inc,. uClibc(<IP-Adresse>) development environment.

NASAC367D login:
```

## U-Boot (nur lesende Befehle)

```
U-Boot 1.1.2 (Aug 28 2005 - 13:37:25) QNAP System, Inc.

CPU:   MPC8245 Revision 1.4 at 266.666 MHz: 16 kB I-Cache 16 kB D-Cache
Board: Sandpoint 8245 Unity ##Test not implemented yet##
I2C:   ready
DRAM:  128 MB
FLASH: S29GL128N, 16 MB
In:    serial
Out:   serial
Err:   serial
Net:   No ethernet found.
Hit any key to stop autoboot:  1  0
=> help
?       - alias for 'help'
autoscr - run script from memory
base    - print or set address offset
bdinfo  - print Board Info structure
boot    - boot default, i.e., run 'bootcmd'
bootd   - boot default, i.e., run 'bootcmd'
bootelf - Boot from an ELF image in memory
bootm   - boot application image from memory
bootp	- boot image via network using BootP/TFTP protocol
bootvx  - Boot vxWorks from an ELF image
cmp     - memory compare
coninfo - print console devices and information
cp      - memory copy
crc32   - checksum calculation
echo    - echo args to console
eeprom  - EEPROM sub-system
erase   - erase FLASH memory
flinfo  - print FLASH memory information
go      - start application at address 'addr'
help    - print online help
icrc32  - checksum calculation
iloop   - infinite loop on address range
imd     - i2c memory display
iminfo  - print header information for application image
imls    - list all images found in flash
imm     - i2c memory modify (auto-incrementing)
imw     - memory write (fill)
inm     - memory modify (constant address)
iprobe  - probe to discover valid I2C chip addresses
itest	- return true/false on integer compare
loadb   - load binary file over serial line (kermit mode)
loads   - load S-Record file over serial line
loop    - infinite loop on address range
md      - memory display
mm      - memory modify (auto-incrementing)
mtest   - simple RAM test
mw      - memory write (fill)
nfs	- boot image via network using NFS protocol
nm      - memory modify (constant address)
pci     - list and access PCI Configuraton Space
printenv- print environment variables
protect - enable or disable FLASH write protection
rarpboot- boot image via network using RARP/TFTP protocol
reset   - Perform RESET of the CPU
run     - run commands in an environment variable
saveenv - save environment variables to persistent storage
setenv  - set environment variables
sleep   - delay execution for some time
tftpboot- boot image via network using TFTP protocol
version - print monitor version
=> printenv
baudrate=115200
bootcmd=bootm ff000000 ff200000
bootdelay=1
bootargs=console=ttyS0,115200n8 root=/dev/ram
stdin=serial
stdout=serial
stderr=serial

Environment size: 147/131068 bytes
=> bdinfo
memstart    = 0x00000000
memsize     = 0x08000000
flashstart  = 0xFF000000
flashsize   = 0x01000000
flashoffset = 0x00000000
sramstart   = 0x00000000
sramsize    = 0x00000000
bootflags   = 0x00000001
intfreq     = 266.666 MHz
busfreq     = 133.333 MHz
ethaddr     = <MAC>
IP addr     = 0.0.0.0
baudrate    = 115200 bps
=> flinfo

Bank # 1:
  Brand: AMD Type: S29GL128N (128 Mbit, uniform sector size)
  Size: 16384 KB in 128 Sectors
  Sector Start Addresses:
    FF000000      FF020000      FF040000      FF060000      FF080000
    FF0A0000      FF0C0000      FF0E0000      FF100000      FF120000
    FF140000      FF160000      FF180000      FF1A0000      FF1C0000
    FF1E0000      FF200000      FF220000      FF240000      FF260000
    FF280000      FF2A0000      FF2C0000      FF2E0000      FF300000
    FF320000      FF340000      FF360000      FF380000      FF3A0000
    FF3C0000      FF3E0000      FF400000      FF420000      FF440000
    FF460000      FF480000      FF4A0000      FF4C0000 E    FF4E0000 E
    FF500000      FF520000      FF540000      FF560000      FF580000
    FF5A0000      FF5C0000      FF5E0000      FF600000      FF620000
    FF640000      FF660000      FF680000      FF6A0000      FF6C0000
    FF6E0000      FF700000      FF720000      FF740000      FF760000
    FF780000      FF7A0000      FF7C0000      FF7E0000      FF800000
    FF820000      FF840000      FF860000      FF880000      FF8A0000
    FF8C0000      FF8E0000      FF900000      FF920000      FF940000
    FF960000      FF980000      FF9A0000      FF9C0000      FF9E0000
    FFA00000      FFA20000      FFA40000      FFA60000      FFA80000
    FFAA0000      FFAC0000      FFAE0000      FFB00000      FFB20000
    FFB40000      FFB60000      FFB80000      FFBA0000      FFBC0000
    FFBE0000      FFC00000      FFC20000      FFC40000      FFC60000
    FFC80000      FFCA0000      FFCC0000      FFCE0000      FFD00000
    FFD20000      FFD40000      FFD60000      FFD80000      FFDA0000
    FFDC0000      FFDE0000      FFE00000      FFE20000 E    FFE40000 E
    FFE60000 E    FFE80000      FFEA0000 E    FFEC0000 E    FFEE0000
    FFF00000   RO FFF20000   RO FFF40000   RO FFF60000      FFF80000
    FFFA0000      FFFC0000      FFFE0000
=> md.b ff000000 40
ff000000: 27 05 19 56 2b 06 00 c7 46 d2 8a 6d 00 1d fa 57    '..V+...F..m...W
ff000010: 00 00 00 00 00 00 00 00 64 47 e6 ea 05 07 02 01    ........dG......
ff000020: 51 4e 41 50 20 4c 69 6e 75 78 2d 32 2e 36 2e 31    QNAP Linux-2.6.1
ff000030: 32 2e 33 00 00 00 00 00 00 00 00 00 00 00 00 00    2.3.............
=> md.b fff00000 40
fff00000: 27 05 19 56 55 2d 42 6f 6f 74 20 31 2e 31 2e 32    '..VU-Boot 1.1.2
fff00010: 20 28 41 75 67 20 32 38 20 32 30 30 35 20 2d 20     (Aug 28 2005 -
fff00020: 31 33 3a 33 37 3a 32 35 29 20 51 4e 41 50 20 53    13:37:25) QNAP S
fff00030: 79 73 74 65 6d 2c 20 49 6e 63 2e 00 00 00 00 00    ystem, Inc......
=> iminfo ff000000

## Checking Image at ff000000 ...
   Image Name:   QNAP Linux-2.6.12.3
   Image Type:   PowerPC Linux Kernel Image (gzip compressed)
   Data Size:    1964631 Bytes =  1.9 MB
   Load Address: 00000000
   Entry Point:  00000000
   Verifying Checksum ... OK
```
