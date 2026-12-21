//! Processor, memory and graphics facts for About and support reports.
//!
//! Read with the operating system's own interfaces (registry, `/proc`,
//! `sysctl`), never by guessing. Every probe may fail; callers show what is
//! known and leave the rest out.
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Physical memory in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Memory {
    pub used: u64,
    pub total: u64,
}

/// Starts the slow probes on a background thread, so About has them ready.
pub(super) fn prefetch() {
    let _ = std::thread::Builder::new()
        .name("hardware-probe".into())
        .spawn(|| {
            let _ = cpu_name();
            #[cfg(target_os = "macos")]
            SYSTEM_GRAPHICS.get_or_init(mac_graphics);
        });
}

/// Filled only by [`prefetch`]: `system_profiler` can take a second.
static SYSTEM_GRAPHICS: OnceLock<Vec<String>> = OnceLock::new();

/// Processor brand string, read once.
pub(super) fn cpu_name() -> Option<&'static str> {
    static NAME: OnceLock<Option<String>> = OnceLock::new();
    NAME.get_or_init(|| {
        cpu_details()
            .map(|n| n.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|n| !n.is_empty())
    })
    .as_deref()
}

/// Logical processors available to this process.
pub(super) fn logical_cpus() -> Option<usize> {
    std::thread::available_parallelism().ok().map(Into::into)
}

/// Memory in use and installed. Cached briefly: About re-renders on every
/// app notification, and on macOS the probe starts a process.
pub(super) fn memory() -> Option<Memory> {
    const FRESH: Duration = Duration::from_secs(2);
    static CACHE: Mutex<Option<(Instant, Option<Memory>)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, value)) = *cache
        && at.elapsed() < FRESH
    {
        return value;
    }
    let value = memory_details().filter(|m| m.total > 0 && m.used <= m.total);
    *cache = Some((Instant::now(), value));
    value
}

/// Graphics adapters reported by the system, for platforms where the window
/// renderer does not name its GPU. Empty until the background probe ends;
/// never blocks the UI thread.
pub(super) fn system_graphics() -> &'static [String] {
    SYSTEM_GRAPHICS.get().map_or(&[], Vec::as_slice)
}

#[cfg(windows)]
fn cpu_details() -> Option<String> {
    use winsafe::{HKEY, RegistryValue, co};
    match HKEY::LOCAL_MACHINE.RegGetValue(
        Some("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"),
        Some("ProcessorNameString"),
        co::RRF::RT_ANY,
    ) {
        Ok(RegistryValue::Sz(name)) => Some(name),
        _ => None,
    }
}

#[cfg(target_os = "linux")]
fn cpu_details() -> Option<String> {
    linux_cpu_name(&std::fs::read_to_string("/proc/cpuinfo").ok()?)
}

#[cfg(target_os = "macos")]
fn cpu_details() -> Option<String> {
    command_output("sysctl", &["-n", "machdep.cpu.brand_string"])
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn cpu_details() -> Option<String> {
    None
}

/// x86 reports `model name`; many ARM kernels only `Hardware` or `Model`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // Tested on every platform.
fn linux_cpu_name(cpuinfo: &str) -> Option<String> {
    ["model name", "Hardware", "Model"].iter().find_map(|key| {
        cpuinfo.lines().find_map(|line| {
            let (k, v) = line.split_once(':')?;
            (k.trim() == *key && !v.trim().is_empty()).then(|| v.trim().to_owned())
        })
    })
}

#[cfg(windows)]
fn memory_details() -> Option<Memory> {
    let status = winsafe::GlobalMemoryStatusEx().ok()?;
    Some(Memory {
        used: status.ullTotalPhys.saturating_sub(status.ullAvailPhys),
        total: status.ullTotalPhys,
    })
}

#[cfg(target_os = "linux")]
fn memory_details() -> Option<Memory> {
    linux_memory(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

#[cfg(target_os = "macos")]
fn memory_details() -> Option<Memory> {
    let total = command_output("sysctl", &["-n", "hw.memsize"])?
        .parse()
        .ok()?;
    let used = mac_used_memory(&command_output("vm_stat", &[])?)?;
    Some(Memory { used, total })
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn memory_details() -> Option<Memory> {
    None
}

/// `MemTotal` minus `MemAvailable` (kB in `/proc/meminfo`).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // Tested on every platform.
fn linux_memory(meminfo: &str) -> Option<Memory> {
    let kib = |key: &str| -> Option<u64> {
        meminfo.lines().find_map(|line| {
            let rest = line.strip_prefix(key)?.strip_prefix(':')?;
            rest.split_whitespace().next()?.parse::<u64>().ok()
        })
    };
    let total = kib("MemTotal")?.checked_mul(1024)?;
    let available = kib("MemAvailable")?.checked_mul(1024)?;
    Some(Memory {
        used: total.saturating_sub(available),
        total,
    })
}

/// Activity Monitor's "Memory Used": app (active), wired and compressed pages.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // Tested on every platform.
fn mac_used_memory(vm_stat: &str) -> Option<u64> {
    let page_size: u64 = vm_stat
        .lines()
        .next()?
        .split("page size of ")
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let pages = |key: &str| -> Option<u64> {
        vm_stat.lines().find_map(|line| {
            let rest = line.strip_prefix(key)?.strip_prefix(':')?;
            rest.trim().trim_end_matches('.').parse().ok()
        })
    };
    let used = pages("Pages active")?
        .checked_add(pages("Pages wired down")?)?
        .checked_add(pages("Pages occupied by compressor").unwrap_or(0))?;
    used.checked_mul(page_size)
}

#[cfg(target_os = "macos")]
fn mac_graphics() -> Vec<String> {
    command_output("system_profiler", &["SPDisplaysDataType"])
        .map(|text| mac_chipsets(&text))
        .unwrap_or_default()
}

/// `Chipset Model` lines of `system_profiler SPDisplaysDataType`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // Tested on every platform.
fn mac_chipsets(profile: &str) -> Vec<String> {
    profile
        .lines()
        .filter_map(|line| line.trim().strip_prefix("Chipset Model:"))
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

/// Trimmed standard output of a successful system command.
#[cfg(target_os = "macos")]
fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_cpu_names_cover_x86_and_arm() {
        assert_eq!(
            linux_cpu_name("processor\t: 0\nmodel name\t: AMD Ryzen 7 7840U\n").as_deref(),
            Some("AMD Ryzen 7 7840U")
        );
        assert_eq!(
            linux_cpu_name("processor : 0\nBogoMIPS : 108\nModel : Raspberry Pi 5 Model B\n")
                .as_deref(),
            Some("Raspberry Pi 5 Model B")
        );
        assert_eq!(linux_cpu_name("processor : 0\nmodel name :\n"), None);
    }

    #[test]
    fn linux_memory_uses_available_not_free() {
        let meminfo =
            "MemTotal:       16000000 kB\nMemFree:  1000000 kB\nMemAvailable:    6000000 kB\n";
        assert_eq!(
            linux_memory(meminfo),
            Some(Memory {
                used: 10_000_000 * 1024,
                total: 16_000_000 * 1024
            })
        );
        assert_eq!(linux_memory("MemTotal: 1 kB\n"), None);
    }

    #[test]
    fn mac_memory_counts_active_wired_and_compressed_pages() {
        let vm_stat = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\n\
                       Pages free:                               10.\n\
                       Pages active:                            100.\n\
                       Pages wired down:                         20.\n\
                       Pages occupied by compressor:              5.\n";
        assert_eq!(mac_used_memory(vm_stat), Some(125 * 16384));
        assert_eq!(mac_used_memory("garbage"), None);
    }

    #[test]
    fn mac_chipsets_lists_every_adapter() {
        let profile = "Graphics/Displays:\n\n    Apple M2 Pro:\n\n      Chipset Model: Apple M2 Pro\n      Type: GPU\n    Radeon:\n      Chipset Model: AMD Radeon Pro 5500M\n";
        assert_eq!(
            mac_chipsets(profile),
            vec!["Apple M2 Pro".to_owned(), "AMD Radeon Pro 5500M".to_owned()]
        );
    }
}
