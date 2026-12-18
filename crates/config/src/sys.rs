//! What the system says about the computer and what runs on it, on the BSD base: the
//! apps read /proc and /sys on Linux, and here the same facts come from sysctl, kenv
//! (SMBIOS), getifaddrs and the system's own tools (pciconf, iostat, usbconfig, geom).
//! The parsers of those tools' text are plain functions (tested on every system); the
//! readers exist only on FreeBSD.

/// A display device on the PCI bus: (vendor, device), in lowercase hex without "0x".
pub fn parse_pciconf_displays(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for l in text.lines() {
        let field = |k: &str| l.split_whitespace().find_map(|w| w.strip_prefix(k)).map(|v| v.trim_start_matches("0x").to_lowercase());
        // Class 0x03: display controllers (VGA, 3D, other).
        if field("class=").is_some_and(|c| c.starts_with("03")) {
            if let (Some(v), Some(d)) = (field("vendor="), field("device=")) {
                out.push((v, d));
            }
        }
    }
    out
}

/// The vendor's and the device's names in a PCI database (pci.ids, or FreeBSD's
/// pci_vendors, the same format): ("NVIDIA Corporation", "GP104 [GeForce GTX 1080]").
pub fn pci_name(db: &str, vendor: &str, device: &str) -> (String, String) {
    let (mut v, mut d) = (String::new(), String::new());
    let mut inside = false;
    for l in db.lines() {
        if l.starts_with('#') || l.trim().is_empty() {
            continue;
        }
        if !l.starts_with('\t') {
            if inside {
                break;
            }
            if l.len() > 5 && l[..4].eq_ignore_ascii_case(vendor) {
                inside = true;
                v = l[4..].trim().to_string();
            }
        } else if inside && !l.starts_with("\t\t") {
            let t = l.trim_start();
            if t.len() > 5 && t[..4].eq_ignore_ascii_case(device) {
                d = t[4..].trim().to_string();
            }
        }
    }
    (v, d)
}

/// Totals since boot of `iostat -I -x -d`: (bytes read, bytes written, reads, writes) of
/// the whole disks (not the CD, not the memory disks).
pub fn parse_iostat_totals(text: &str) -> (u64, u64, u64, u64) {
    let mut t = (0u64, 0u64, 0u64, 0u64);
    for l in text.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 5 {
            continue;
        }
        let name = f[0];
        if !["ada", "nda", "nvd", "da", "vtbd", "mmcsd"].iter().any(|p| name.starts_with(p) && name[p.len()..].chars().all(|c| c.is_ascii_digit())) {
            continue;
        }
        let n = |i: usize| f[i].parse::<f64>().unwrap_or(0.0);
        // r/i w/i kr/i kw/i: operations and kilobytes.
        t.2 += n(1) as u64;
        t.3 += n(2) as u64;
        t.0 += (n(3) * 1024.0) as u64;
        t.1 += (n(4) * 1024.0) as u64;
    }
    t
}

/// The names of `usbconfig list` ("ugen0.2: <Logitech USB Receiver> at usbus0…"), without
/// the controllers' own hubs.
pub fn parse_usbconfig(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let (a, b) = (l.find('<')?, l.find('>')?);
            let name = l.get(a + 1..b)?.trim();
            (!name.is_empty() && !name.contains("root HUB")).then(|| name.to_string())
        })
        .collect()
}

/// The sound devices of /dev/sndstat ("pcm0: <Realtek ALC892 (Analog)> (play/rec) default").
pub fn parse_sndstat(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| l.starts_with("pcm"))
        .filter_map(|l| {
            let (a, b) = (l.find('<')?, l.find('>')?);
            let mut name = l.get(a + 1..b)?.trim().to_string();
            if l.trim_end().ends_with("default") {
                name.push_str(" *");
            }
            Some(name)
        })
        .collect()
}

/// The disks of `geom disk list`: (name, bytes, description).
pub fn parse_geom_disks(text: &str) -> Vec<(String, u64, String)> {
    let mut out: Vec<(String, u64, String)> = Vec::new();
    for l in text.lines() {
        let l = l.trim();
        if let Some(n) = l.strip_prefix("Geom name:") {
            out.push((n.trim().to_string(), 0, String::new()));
        } else if let Some(m) = l.strip_prefix("Mediasize:") {
            if let Some(d) = out.last_mut() {
                d.1 = m.split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0);
            }
        } else if let Some(s) = l.strip_prefix("descr:") {
            if let Some(d) = out.last_mut() {
                d.2 = s.trim().to_string();
            }
        }
    }
    out.retain(|d| !d.0.starts_with("cd") && d.1 > 0);
    out
}

/// The SMBIOS chassis type as kenv gives it ("Notebook", "Desktop"…) in the number of the
/// standard (the one /sys/class/dmi/id/chassis_type gives on Linux).
pub fn chassis_number(name: &str) -> Option<u32> {
    let n = match name.trim().to_lowercase().as_str() {
        "desktop" => 3,
        "low profile desktop" => 4,
        "pizza box" => 5,
        "mini tower" => 6,
        "tower" => 7,
        "portable" => 8,
        "laptop" => 9,
        "notebook" => 10,
        "hand held" => 11,
        "all in one" | "all-in-one" => 13,
        "sub notebook" => 14,
        "convertible" => 31,
        "detachable" => 32,
        "tablet" => 30,
        "mini pc" => 35,
        "stick pc" => 36,
        o => return o.parse().ok(),
    };
    Some(n)
}

/// What one process is doing (the fields Activity Monitor shows).
#[derive(Clone, Debug)]
pub struct Process {
    pub pid: i32,
    pub ppid: i32,
    pub name: String,
    pub uid: u32,
    /// CPU time in the ticks of `cpu_fields` (the same unit, to compare).
    pub ticks: u64,
    pub rss_kb: u64,
    pub threads: u64,
}

/// Memory in KB (the fields of /proc/meminfo the apps use).
#[derive(Clone, Copy, Debug, Default)]
pub struct Memory {
    pub total: u64,
    pub free: u64,
    pub cached: u64,
    pub available: u64,
    pub swap_total: u64,
    pub swap_free: u64,
}

/// A network interface.
#[derive(Clone, Debug, Default)]
pub struct Interface {
    pub name: String,
    pub mac: String,
    pub ipv4: String,
    pub up: bool,
}

#[cfg(target_os = "freebsd")]
pub use bsd::*;

#[cfg(target_os = "freebsd")]
mod bsd {
    use super::*;
    use std::ffi::{c_char, c_int, c_void, CStr, CString};

    fn raw(name: &str) -> Option<Vec<u8>> {
        let c = CString::new(name).ok()?;
        let mut len: libc::size_t = 0;
        unsafe {
            if libc::sysctlbyname(c.as_ptr(), std::ptr::null_mut(), &mut len, std::ptr::null(), 0) != 0 {
                return None;
            }
            // Room for what appears between the two calls.
            len += len / 8 + 64;
            let mut buf = vec![0u8; len];
            if libc::sysctlbyname(c.as_ptr(), buf.as_mut_ptr() as *mut c_void, &mut len, std::ptr::null(), 0) != 0 {
                return None;
            }
            buf.truncate(len);
            Some(buf)
        }
    }

    /// A number (of 4 or 8 bytes).
    pub fn sysctl_u64(name: &str) -> Option<u64> {
        let b = raw(name)?;
        match b.len() {
            4 => Some(u32::from_ne_bytes(b[..4].try_into().ok()?) as u64),
            8 => Some(u64::from_ne_bytes(b[..8].try_into().ok()?)),
            _ => None,
        }
    }

    pub fn sysctl_string(name: &str) -> Option<String> {
        let b = raw(name)?;
        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        Some(String::from_utf8_lossy(&b[..end]).trim().to_string()).filter(|s| !s.is_empty())
    }

    unsafe extern "C" {
        fn kenv(action: c_int, name: *const c_char, value: *mut c_char, len: c_int) -> c_int;
    }

    /// A value of the kernel environment (the loader puts the SMBIOS there: smbios.*).
    pub fn kenv_get(name: &str) -> Option<String> {
        let c = CString::new(name).ok()?;
        let mut buf = [0 as c_char; 256];
        // KENV_GET = 0.
        let n = unsafe { kenv(0, c.as_ptr(), buf.as_mut_ptr(), buf.len() as c_int) };
        if n < 0 {
            return None;
        }
        let v = unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().trim().to_string();
        Some(v).filter(|v| !v.is_empty())
    }

    /// The SMBIOS field under the name of /sys/class/dmi/id on Linux.
    pub fn dmi(field: &str) -> Option<String> {
        let key = match field {
            "sys_vendor" => "smbios.system.maker",
            "product_name" => "smbios.system.product",
            "product_family" => "smbios.system.family",
            "product_version" => "smbios.system.version",
            "product_serial" => "smbios.system.serial",
            "board_vendor" => "smbios.planar.maker",
            "board_name" => "smbios.planar.product",
            "bios_vendor" => "smbios.bios.vendor",
            "bios_version" => "smbios.bios.version",
            "chassis_type" => return kenv_get("smbios.chassis.type").and_then(|t| chassis_number(&t)).map(|n| n.to_string()),
            _ => return None,
        };
        kenv_get(key)
    }

    pub fn has_battery() -> bool {
        sysctl_u64("hw.acpi.battery.units").is_some_and(|n| n > 0)
    }

    pub fn cpu_model() -> Option<String> {
        sysctl_string("hw.model")
    }

    pub fn cpu_logical() -> usize {
        sysctl_u64("hw.ncpu").unwrap_or(1) as usize
    }

    pub fn cpu_cores() -> Option<usize> {
        sysctl_u64("kern.smp.cores").map(|n| n as usize)
    }

    /// The highest frequency in kHz (the first of dev.cpu.0.freq_levels, "3600/95000 …").
    pub fn cpu_max_khz() -> Option<u64> {
        let levels = sysctl_string("dev.cpu.0.freq_levels")?;
        levels.split_whitespace().next()?.split('/').next()?.parse::<u64>().ok().map(|mhz| mhz * 1000)
    }

    /// The CPU times in the layout of the first line of /proc/stat: user, nice, system,
    /// idle, iowait, irq, softirq (kern.cp_time: user, nice, system, interrupt, idle).
    pub fn cpu_fields() -> Vec<u64> {
        let Some(b) = raw("kern.cp_time") else { return Vec::new() };
        let v: Vec<u64> = b.chunks_exact(8).map(|c| u64::from_ne_bytes(c.try_into().unwrap_or([0; 8]))).collect();
        if v.len() < 5 {
            return Vec::new();
        }
        vec![v[0], v[1], v[2], v[4], 0, v[3], 0]
    }

    pub fn memory() -> Memory {
        let page = sysctl_u64("hw.pagesize").unwrap_or(4096) / 1024;
        let count = |n: &str| sysctl_u64(&format!("vm.stats.vm.{n}")).unwrap_or(0) * page;
        let total = sysctl_u64("hw.physmem").unwrap_or(0) / 1024;
        let free = count("v_free_count");
        // The ZFS cache gives memory back when asked for it: it counts as cache.
        let arc = sysctl_u64("kstat.zfs.misc.arcstats.size").unwrap_or(0) / 1024;
        let cached = count("v_inactive_count") + count("v_laundry_count") + arc;
        let (swap_total, swap_used) = swap();
        Memory { total, free, cached, available: (free + cached).min(total), swap_total, swap_free: swap_total.saturating_sub(swap_used) }
    }

    /// (total, used) of the swap in KB: vm.swap_info.N, one struct xswdev per device.
    fn swap() -> (u64, u64) {
        let page = sysctl_u64("hw.pagesize").unwrap_or(4096) / 1024;
        let mut mib = [0 as c_int; 16];
        let mut n: libc::size_t = mib.len();
        let c = CString::new("vm.swap_info").unwrap_or_default();
        if unsafe { libc::sysctlnametomib(c.as_ptr(), mib.as_mut_ptr(), &mut n) } != 0 {
            return (0, 0);
        }
        // struct xswdev { u_int version; dev_t dev; int flags; int nblks; int used; }
        #[repr(C)]
        struct XswDev {
            version: u32,
            dev: u64,
            flags: c_int,
            nblks: c_int,
            used: c_int,
        }
        let (mut total, mut used) = (0u64, 0u64);
        for i in 0..16 {
            mib[n] = i;
            let mut x: XswDev = unsafe { std::mem::zeroed() };
            let mut len = std::mem::size_of::<XswDev>();
            if unsafe { libc::sysctl(mib.as_ptr(), (n + 1) as u32, &mut x as *mut XswDev as *mut c_void, &mut len, std::ptr::null(), 0) } != 0 {
                break;
            }
            total += x.nblks.max(0) as u64 * page;
            used += x.used.max(0) as u64 * page;
        }
        (total, used)
    }

    pub fn uptime_secs() -> u64 {
        let Some(b) = raw("kern.boottime") else { return 0 };
        let sec = i64::from_ne_bytes(b.get(..8).and_then(|s| s.try_into().ok()).unwrap_or([0; 8]));
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        (now - sec).max(0) as u64
    }

    /// The statistics clock (the ticks of kern.cp_time): kern.clockrate's stathz.
    fn stathz() -> u64 {
        raw("kern.clockrate").and_then(|b| b.get(12..16).map(|s| u32::from_ne_bytes(s.try_into().unwrap_or([0; 4])) as u64)).filter(|&h| h > 0).unwrap_or(127)
    }

    pub fn processes() -> Vec<Process> {
        let mib = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PROC];
        let mut len: libc::size_t = 0;
        unsafe {
            if libc::sysctl(mib.as_ptr(), 3, std::ptr::null_mut(), &mut len, std::ptr::null(), 0) != 0 {
                return Vec::new();
            }
        }
        let size = std::mem::size_of::<libc::kinfo_proc>();
        len += 16 * size;
        let mut buf: Vec<libc::kinfo_proc> = Vec::with_capacity(len / size);
        unsafe {
            if libc::sysctl(mib.as_ptr(), 3, buf.as_mut_ptr() as *mut c_void, &mut len, std::ptr::null(), 0) != 0 {
                return Vec::new();
            }
            buf.set_len(len / size);
        }
        let hz = stathz();
        let page = sysctl_u64("hw.pagesize").unwrap_or(4096) / 1024;
        buf.iter()
            .filter(|k| k.ki_structsize as usize == size)
            .map(|k| Process {
                pid: k.ki_pid,
                ppid: k.ki_ppid,
                name: unsafe { CStr::from_ptr(k.ki_comm.as_ptr()) }.to_string_lossy().into_owned(),
                uid: k.ki_uid,
                ticks: k.ki_runtime * hz / 1_000_000,
                rss_kb: k.ki_rssize.max(0) as u64 * page,
                threads: k.ki_numthreads.max(1) as u64,
            })
            .collect()
    }

    /// The program of a process (kern.proc.pathname.PID).
    pub fn process_path(pid: i32) -> Option<std::path::PathBuf> {
        let mib = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PATHNAME, pid];
        let mut buf = vec![0u8; 1024];
        let mut len = buf.len();
        if unsafe { libc::sysctl(mib.as_ptr(), 4, buf.as_mut_ptr() as *mut c_void, &mut len, std::ptr::null(), 0) } != 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(len);
        Some(std::path::PathBuf::from(String::from_utf8_lossy(&buf[..end]).into_owned())).filter(|p| !p.as_os_str().is_empty())
    }

    /// The arguments of a process (kern.proc.args.PID), as /proc/PID/cmdline: NUL-separated.
    pub fn process_args(pid: i32) -> Option<Vec<u8>> {
        let mib = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_ARGS, pid];
        let mut buf = vec![0u8; 8192];
        let mut len = buf.len();
        if unsafe { libc::sysctl(mib.as_ptr(), 4, buf.as_mut_ptr() as *mut c_void, &mut len, std::ptr::null(), 0) } != 0 {
            return None;
        }
        buf.truncate(len);
        Some(buf)
    }

    /// The parent of a process.
    pub fn process_parent(pid: i32) -> Option<i32> {
        let mib = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PID, pid];
        let mut k: libc::kinfo_proc = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of::<libc::kinfo_proc>();
        if unsafe { libc::sysctl(mib.as_ptr(), 4, &mut k as *mut _ as *mut c_void, &mut len, std::ptr::null(), 0) } != 0 || len == 0 {
            return None;
        }
        Some(k.ki_ppid)
    }

    /// The interfaces, with their link address, first IPv4 address and state.
    pub fn interfaces() -> Vec<Interface> {
        let mut out: Vec<Interface> = Vec::new();
        let mut ifa: *mut libc::ifaddrs = std::ptr::null_mut();
        if unsafe { libc::getifaddrs(&mut ifa) } != 0 {
            return out;
        }
        let mut p = ifa;
        while !p.is_null() {
            let a = unsafe { &*p };
            p = a.ifa_next;
            let name = unsafe { CStr::from_ptr(a.ifa_name) }.to_string_lossy().into_owned();
            if name.starts_with("lo") || a.ifa_addr.is_null() {
                continue;
            }
            let i = match out.iter().position(|x| x.name == name) {
                Some(i) => i,
                None => {
                    out.push(Interface { name: name.clone(), ..Default::default() });
                    out.len() - 1
                }
            };
            let up = a.ifa_flags & (libc::IFF_UP as u32) != 0 && a.ifa_flags & (libc::IFF_RUNNING as u32) != 0;
            out[i].up |= up;
            let family = unsafe { (*a.ifa_addr).sa_family } as c_int;
            if family == libc::AF_LINK {
                let dl = unsafe { &*(a.ifa_addr as *const libc::sockaddr_dl) };
                let start = dl.sdl_nlen as usize;
                let n = dl.sdl_alen as usize;
                let data = unsafe { std::slice::from_raw_parts(dl.sdl_data.as_ptr() as *const u8, start + n) };
                if n == 6 {
                    out[i].mac = data[start..start + n].iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":");
                }
            } else if family == libc::AF_INET && out[i].ipv4.is_empty() {
                let sin = unsafe { &*(a.ifa_addr as *const libc::sockaddr_in) };
                out[i].ipv4 = std::net::Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr)).to_string();
            }
        }
        unsafe { libc::freeifaddrs(ifa) };
        out
    }

    /// Bytes received and sent by every interface but the loopback.
    pub fn net_counters() -> (u64, u64) {
        let mut t = (0u64, 0u64);
        let mut ifa: *mut libc::ifaddrs = std::ptr::null_mut();
        if unsafe { libc::getifaddrs(&mut ifa) } != 0 {
            return t;
        }
        let mut p = ifa;
        while !p.is_null() {
            let a = unsafe { &*p };
            p = a.ifa_next;
            let lo = unsafe { CStr::from_ptr(a.ifa_name) }.to_bytes().starts_with(b"lo");
            if lo || a.ifa_addr.is_null() || a.ifa_data.is_null() || unsafe { (*a.ifa_addr).sa_family } as c_int != libc::AF_LINK {
                continue;
            }
            let d = unsafe { &*(a.ifa_data as *const libc::if_data) };
            t.0 += d.ifi_ibytes;
            t.1 += d.ifi_obytes;
        }
        unsafe { libc::freeifaddrs(ifa) };
        t
    }

    fn output(cmd: &str, args: &[&str]) -> String {
        std::process::Command::new(cmd).args(args).stderr(std::process::Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
    }

    pub fn disk_counters() -> (u64, u64, u64, u64) {
        parse_iostat_totals(&output("/usr/sbin/iostat", &["-I", "-x", "-d", "-n", "64"]))
    }

    pub fn displays() -> Vec<(String, String)> {
        parse_pciconf_displays(&output("/usr/sbin/pciconf", &["-l"]))
    }

    /// The names of the PCI devices (the same format as pci.ids).
    pub fn pci_database() -> String {
        std::fs::read_to_string("/usr/share/misc/pci_vendors").or_else(|_| std::fs::read_to_string("/usr/local/share/pciids/pci.ids")).unwrap_or_default()
    }

    pub fn disks() -> Vec<(String, u64, String)> {
        parse_geom_disks(&output("/sbin/geom", &["disk", "list"]))
    }

    pub fn usb_devices() -> Vec<String> {
        parse_usbconfig(&output("/usr/sbin/usbconfig", &["list"]))
    }

    pub fn sound_cards() -> Vec<String> {
        parse_sndstat(&std::fs::read_to_string("/dev/sndstat").unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_tools_of_the_bsd_base() {
        let pci = "vgapci0@pci0:1:0:0:\tclass=0x030000 rev=0xa1 hdr=0x00 vendor=0x10de device=0x1b80 subvendor=0x1458 subdevice=0x3702\nhdac0@pci0:1:0:1:\tclass=0x040300 rev=0xa1 hdr=0x00 vendor=0x10de device=0x10f0\n";
        assert_eq!(parse_pciconf_displays(pci), vec![("10de".to_string(), "1b80".to_string())]);
        let io = "                        extended device statistics  \ndevice       r/i         w/i         kr/i         kw/i qlen   tsvc_t/i      sb/i  \nnda0     12000.0      3000.0     480000.0     120000.0    0      0.0      0.0 \ncd0          5.0         0.0         10.0          0.0    0 0.0 0.0\nmd0         10.0        10.0         10.0         10.0    0 0.0 0.0\n";
        assert_eq!(parse_iostat_totals(io), (480000 * 1024, 120000 * 1024, 12000, 3000));
        let usb = "ugen0.1: <Intel XHCI root HUB> at usbus0, cfg=0 md=HOST spd=SUPER (5.0Gbps) pwr=SAVE (0mA)\nugen0.2: <Logitech USB Receiver> at usbus0, cfg=0 md=HOST spd=FULL (12Mbps) pwr=ON (98mA)\n";
        assert_eq!(parse_usbconfig(usb), vec!["Logitech USB Receiver".to_string()]);
        let snd = "Installed devices:\npcm0: <Realtek ALC892 (Analog)> (play/rec) default\npcm1: <NVIDIA (0x0083) (HDMI/DP 8ch)> (play)\n";
        assert_eq!(parse_sndstat(snd), vec!["Realtek ALC892 (Analog) *".to_string(), "NVIDIA (0x0083) (HDMI/DP 8ch)".to_string()]);
        let geom = "Geom name: nda0\nProviders:\n1. Name: nda0\n   Mediasize: 512110190592 (477G)\n   descr: Samsung SSD 970 EVO\nGeom name: cd0\n   Mediasize: 0 (0B)\n";
        assert_eq!(parse_geom_disks(geom), vec![("nda0".to_string(), 512110190592, "Samsung SSD 970 EVO".to_string())]);
        let db = "# comment\n10de  NVIDIA Corporation\n\t1b80  GP104 [GeForce GTX 1080]\n\t\t1458 3702  sub\n10df  Other\n";
        assert_eq!(pci_name(db, "10de", "1b80"), ("NVIDIA Corporation".to_string(), "GP104 [GeForce GTX 1080]".to_string()));
        assert_eq!(chassis_number("Notebook"), Some(10));
        assert_eq!(chassis_number("Desktop"), Some(3));
        assert_eq!(chassis_number("17"), Some(17));
    }
}
