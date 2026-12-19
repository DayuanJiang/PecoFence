//! What the 电脑状态 example shows, read from Windows directly: the CPU load, the memory in
//! use, the local drives' free space and this PC's IPv4 address on the network. The example's
//! PowerShell asks WMI for the same numbers; PowerShell kept running for that took about
//! 100 MB of memory, these calls take next to none. Plugins get the same numbers through
//! `pf.sys`, and each graphics card's load and temperature.

use crate::bindings::*;
use crate::wide::to_wide;
use std::net::Ipv4Addr;
use windows_core::PCWSTR;

/// Idle and total CPU time of all processors since Windows started, in 100 ns units.
#[derive(Clone, Copy, Debug, Default)]
pub struct CpuTimes {
    idle: u64,
    total: u64,
}

impl CpuTimes {
    pub fn now() -> Option<Self> {
        let (mut idle, mut kernel, mut user) = Default::default();
        // SAFETY: three live FILETIMEs.
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }
            .ok()
            .ok()?;
        let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        // Kernel time includes the idle time.
        Some(Self {
            idle: ticks(idle),
            total: ticks(kernel) + ticks(user),
        })
    }

    /// The CPU load between `earlier` and these times, in percent.
    pub fn load_since(&self, earlier: &Self) -> u32 {
        let total = self.total.saturating_sub(earlier.total);
        let idle = self.idle.saturating_sub(earlier.idle).min(total);
        if total == 0 {
            return 0;
        }
        ((total - idle) as f64 * 100.0 / total as f64).round() as u32
    }
}

/// The physical memory in use, in percent (what is not available, as Task Manager counts it).
pub fn memory_load() -> Option<u32> {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: a live struct with its length set.
    unsafe { GlobalMemoryStatusEx(&mut m) }.ok().ok()?;
    if m.ullTotalPhys.0 == 0 {
        return None;
    }
    Some((100.0 - m.ullAvailPhys.0 as f64 * 100.0 / m.ullTotalPhys.0 as f64).round() as u32)
}

/// The battery's charge in percent and whether the charger is plugged in; None on a PC
/// without a battery (or when Windows does not know).
pub fn battery() -> Option<(u8, bool)> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: a live struct for Windows to fill.
    unsafe { GetSystemPowerStatus(&mut status) }.ok().ok()?;
    // BatteryFlag 128: no battery; 255: unknown. BatteryLifePercent 255: unknown.
    let known = status.BatteryFlag & 128 == 0 && status.BatteryFlag != 255;
    (known && status.BatteryLifePercent <= 100)
        .then_some((status.BatteryLifePercent, status.ACLineStatus == 1))
}

/// A local drive with a disk in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    pub letter: char,
    pub free: u64,
    pub size: u64,
}

/// Removable drives, fixed drives and RAM disks with a disk in them, by letter. Network drives
/// (a lost one can hang) and CD/DVD drives are never asked.
pub fn local_drives() -> Vec<Drive> {
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    const RAMDISK: u32 = 6;
    // An empty card reader answers with an error instead of a "no disk" message box.
    // SAFETY: plain flag; the old mode is not needed back on this worker thread.
    unsafe {
        let _ = SetThreadErrorMode(SEM_FAILCRITICALERRORS as u32, None);
    }
    // SAFETY: no arguments; returns a bitmask.
    let drives = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u8 {
        if drives & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i) as char;
        let root = to_wide(&format!("{letter}:\\"));
        // SAFETY: the string is NUL-terminated and outlives the calls.
        let kind = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
        if ![REMOVABLE, FIXED, RAMDISK].contains(&kind) {
            continue;
        }
        let (mut size, mut free) = (0u64, 0u64);
        // SAFETY: as above; two live out values.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR(root.as_ptr()),
                None,
                Some(&mut size),
                Some(&mut free),
            )
        }
        .as_bool();
        if ok && size > 0 {
            out.push(Drive { letter, free, size });
        }
    }
    out
}

/// A network adapter as the address choice needs it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Adapter {
    pub up: bool,
    /// It has an IPv4 default gateway.
    pub gateway: bool,
    /// A Wi-Fi or Ethernet card (a connector is present); a VPN or a virtual switch is not.
    pub physical: bool,
    pub metric: u32,
    pub addresses: Vec<Ipv4Addr>,
    /// The bytes it received and sent since Windows started (the adapter's counters).
    pub received: u64,
    pub sent: u64,
}

/// This PC's IPv4 address on the network: from a connected adapter with a default gateway (an
/// unplugged adapter can keep an old address, virtual networks have none), Wi-Fi and Ethernet
/// before VPNs, then the one Windows uses first; no loopback or link-local address.
pub fn pick_ipv4(adapters: &[Adapter]) -> Option<Ipv4Addr> {
    let mut usable: Vec<&Adapter> = adapters.iter().filter(|a| a.up && a.gateway).collect();
    usable.sort_by_key(|a| (!a.physical, a.metric));
    usable
        .iter()
        .flat_map(|a| a.addresses.iter())
        .find(|ip| !ip.is_loopback() && !ip.is_link_local())
        .copied()
}

/// The adapters with their IPv4 addresses.
pub fn adapters() -> Vec<Adapter> {
    let flags = (GAA_FLAG_INCLUDE_GATEWAYS
        | GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER
        | GAA_FLAG_SKIP_FRIENDLY_NAME) as u32;
    // Microsoft's advice: start with 15 KB and grow when told.
    let mut buf: Vec<u64> = vec![0; 15 * 1024 / 8];
    let mut list = std::ptr::null_mut::<IP_ADAPTER_ADDRESSES_LH>();
    for _ in 0..3 {
        let mut len = (buf.len() * 8) as u32;
        let first = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: `buf` is `len` bytes, 8-byte aligned, and lives until the list is read.
        let r = unsafe { GetAdaptersAddresses(AF_INET as u32, flags, None, Some(first), &mut len) };
        if r == ERROR_BUFFER_OVERFLOW as u32 {
            buf = vec![0; (len as usize).div_ceil(8)];
            continue;
        }
        if r == 0 {
            list = first;
        }
        break;
    }
    let mut out = Vec::new();
    let mut at = list;
    while !at.is_null() {
        // SAFETY: a node of the list Windows wrote into `buf`.
        let a = unsafe { &*at };
        let mut addresses = Vec::new();
        let mut u = a.FirstUnicastAddress;
        while !u.is_null() {
            // SAFETY: a node of the same list.
            let ua = unsafe { &*u };
            if let Some(ip) = ipv4_of(&ua.Address) {
                addresses.push(ip);
            }
            u = ua.Next;
        }
        let mut gateway = false;
        let mut g = a.FirstGatewayAddress;
        while !g.is_null() {
            // SAFETY: a node of the same list.
            let ga = unsafe { &*g };
            gateway |= ipv4_of(&ga.Address).is_some();
            g = ga.Next;
        }
        let (physical, received, sent) = interface_row(a.Luid);
        out.push(Adapter {
            up: a.OperStatus == IfOperStatusUp,
            gateway,
            physical,
            metric: a.Ipv4Metric,
            addresses,
            received,
            sent,
        });
        at = a.Next;
    }
    out
}

fn ipv4_of(address: &SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    if address.lpSockaddr.is_null() || (address.iSockaddrLength as usize) < size_of::<SOCKADDR_IN>()
    {
        return None;
    }
    // SAFETY: a socket address of at least SOCKADDR_IN's size, from the adapter list.
    let sa = unsafe { &*address.lpSockaddr.cast::<SOCKADDR_IN>() };
    if i32::from(sa.sin_family.0) != AF_INET {
        return None;
    }
    // SAFETY: the union's plain 32-bit form, in network byte order.
    let raw = unsafe { sa.sin_addr.S_un.S_addr };
    Some(Ipv4Addr::from(u32::from_be(raw)))
}

/// The adapter's row of Windows: whether it has a hardware connector (Get-NetAdapter's
/// ConnectorPresent), and the bytes it received and sent.
fn interface_row(luid: IF_LUID) -> (bool, u64, u64) {
    let mut row = MIB_IF_ROW2 {
        InterfaceLuid: luid,
        ..Default::default()
    };
    // SAFETY: a live row with its LUID set.
    if unsafe { GetIfEntry2(&mut row) }.is_err() {
        return (false, 0, 0);
    }
    // The flags are a C bit field: HardwareInterface, FilterInterface, ConnectorPresent, ...
    // Read as a byte (the binding's bool may hold other values than 0 and 1).
    // SAFETY: a one-byte field of the live row.
    let flags = unsafe { *std::ptr::addr_of!(row.InterfaceAndOperStatusFlags).cast::<u8>() };
    (flags & 0b100 != 0, row.InOctets, row.OutOctets)
}

/// A graphics card: an adapter that renders on hardware with a driver of its own. Windows'
/// software renderer and the basic display adapter are none, so a PC or a virtual machine
/// without a graphics card has no card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gpu {
    /// Windows' id of the adapter (the LUID's high and low part), which the performance
    /// counters name it by.
    pub id: (i32, u32),
    pub name: String,
    /// In whole degrees Celsius; None when the driver tells none (most built-in graphics).
    pub temperature: Option<u32>,
}

/// `D3DKMT_ADAPTERTYPE`: bit 0 RenderSupported, bit 2 SoftwareDevice.
fn renders_on_hardware(kind: u32) -> bool {
    kind & 0b001 != 0 && kind & 0b100 == 0
}

/// The driver's temperature (tenths of a degree Celsius; 0 when it has none) in whole degrees.
fn whole_degrees(tenths: u32) -> Option<u32> {
    (tenths > 0).then_some((tenths + 5) / 10)
}

/// One `D3DKMTQueryAdapterInfo` answer of the plain struct `T`, asked with `T`'s zero value.
fn adapter_info<T: Default>(adapter: D3DKMT_HANDLE, kind: KMTQUERYADAPTERINFOTYPE) -> Option<T> {
    let mut data = T::default();
    let mut query = D3DKMT_QUERYADAPTERINFO {
        hAdapter: adapter,
        Type: kind,
        pPrivateDriverData: std::ptr::addr_of_mut!(data).cast(),
        PrivateDriverDataSize: size_of::<T>() as u32,
    };
    // SAFETY: `data` is a live `T` of the size given, which Windows fills.
    (unsafe { D3DKMTQueryAdapterInfo(&mut query) }.0 >= 0).then_some(data)
}

/// The graphics cards, read from the graphics kernel (gdi32's D3DKMT calls, a few system
/// calls a standard user may make), and every adapter Windows listed with what decided whether
/// it counts, for the log. `software`: Windows' software renderer counts too (tests on PCs
/// without a card).
pub fn gpus(software: bool) -> (Vec<Gpu>, String) {
    // Windows lists at most 16 adapters (MAX_ENUM_ADAPTERS).
    let mut list = [D3DKMT_ADAPTERINFO::default(); 16];
    let mut all = D3DKMT_ENUMADAPTERS2 {
        NumAdapters: list.len() as u32,
        pAdapters: list.as_mut_ptr(),
    };
    // SAFETY: room for `NumAdapters` entries; Windows opens each adapter it lists.
    let status = unsafe { D3DKMTEnumAdapters2(&mut all) };
    let count = if status.0 >= 0 {
        (all.NumAdapters as usize).min(list.len())
    } else {
        0
    };
    let mut gpus = Vec::new();
    let mut seen = format!("status={:#x} adapters={count}", status.0);
    for a in &list[..count] {
        let kind = adapter_info::<D3DKMT_ADAPTERTYPE>(a.hAdapter, KMTQAITYPE_ADAPTERTYPE)
            // SAFETY: the union's plain 32-bit form.
            .map(|t| unsafe { t.Anonymous.Value });
        let counts = kind.is_some_and(|k| renders_on_hardware(k) || (software && k & 0b001 != 0));
        let mut warmth = "not asked";
        if counts {
            // Since Windows 10 1803, from drivers that measure it; others refuse or say 0.
            let perf =
                adapter_info::<D3DKMT_ADAPTER_PERFDATA>(a.hAdapter, KMTQAITYPE_ADAPTERPERFDATA);
            let temperature = perf.and_then(|p| whole_degrees(p.Temperature));
            warmth = match (perf, temperature) {
                (None, _) => "refused",
                (_, None) => "none",
                _ => "given",
            };
            let name = adapter_info::<D3DKMT_ADAPTERREGISTRYINFO>(
                a.hAdapter,
                KMTQAITYPE_ADAPTERREGISTRYINFO,
            )
            .map(|r| {
                String::from_utf16_lossy(
                    r.AdapterString
                        .split(|c| *c == 0)
                        .next()
                        .unwrap_or_default(),
                )
            })
            .unwrap_or_default();
            gpus.push(Gpu {
                id: (a.AdapterLuid.HighPart, a.AdapterLuid.LowPart),
                name,
                temperature,
            });
        }
        seen.push_str(&format!(
            "; kind={kind:x?} counts={counts} temperature={warmth}"
        ));
        // SAFETY: the handle D3DKMTEnumAdapters2 opened, closed once.
        let _ = unsafe {
            D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
                hAdapter: a.hAdapter,
            })
        };
    }
    (gpus, seen)
}

/// The adapter, the card in a linked set and the engine of one instance of Windows' "GPU
/// Engine" counters, named `pid_4712_luid_0x00000000_0x0000D3A1_phys_0_eng_3_engtype_3D`.
fn engine_of(instance: &str) -> Option<((i32, u32), u32, u32)> {
    let parts: Vec<&str> = instance.split('_').collect();
    let after = |key: &str| Some(&parts[parts.iter().position(|p| *p == key)? + 1..]);
    let hex = |s: &&str| u32::from_str_radix(s.strip_prefix("0x")?, 16).ok();
    let luid = after("luid")?;
    let (high, low) = (hex(luid.first()?)?, hex(luid.get(1)?)?);
    let card = after("phys")?.first()?.parse().ok()?;
    let engine = after("eng")?.first()?.parse().ok()?;
    Some(((high as i32, low), card, engine))
}

/// Each adapter's load in percent, as Task Manager's GPU figure: every process' share of an
/// engine added up, then the busiest engine of the adapter. `shares`: the counter instances
/// with their percent.
fn busiest_engines<'a>(shares: impl Iterator<Item = (&'a str, f64)>) -> Vec<((i32, u32), u32)> {
    let mut engines = std::collections::BTreeMap::new();
    for (instance, percent) in shares {
        if let Some(engine) = engine_of(instance) {
            *engines.entry(engine).or_insert(0.0) += percent.max(0.0);
        }
    }
    let mut adapters = std::collections::BTreeMap::new();
    for ((adapter, _, _), percent) in engines {
        let most: &mut f64 = adapters.entry(adapter).or_insert(0.0);
        *most = most.max(percent);
    }
    (adapters.into_iter())
        .map(|(adapter, percent)| (adapter, (percent.round() as u32).min(100)))
        .collect()
}

const PDH_MORE_DATA: i32 = 0x8000_07D2_u32 as i32;
const PDH_NO_DATA: i32 = 0x8000_07D5_u32 as i32;
/// What [`GpuLoads::read`] gives when the counters have no loads this time: a load is measured
/// between two samples, and an engine that came after the sample before has one. PDH lists the
/// engines by process id and answers with the status of the last one for the whole list, so a
/// read right after a new process (with the highest id) came to a graphics card gives no load
/// at all; the read after it has that process in both samples.
pub const PDH_CSTATUS_INVALID_DATA: u32 = 0xC000_0BBA;

/// Windows' "GPU Engine" performance counters (Windows 10 1709 and later), which Task Manager
/// shows and a standard user may read: how much of the time each engine of each adapter ran
/// for each process. Opened once and asked again and again; pdh.dll is loaded with the first
/// one (the app delay-loads it).
pub struct GpuLoads {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    /// The answer's buffer, kept between reads (8-byte units: the items hold pointers).
    buffer: Vec<u64>,
}

// SAFETY: the handles are plain values PDH takes on any thread; `&mut self` keeps two threads
// from asking at once.
unsafe impl Send for GpuLoads {}

impl GpuLoads {
    /// Opens the counters and takes the first sample (a load is measured between two); the
    /// PDH status when Windows has no such counters or they cannot be read.
    pub fn open() -> Result<Self, u32> {
        let mut loads = Self {
            query: PDH_HQUERY::default(),
            counter: PDH_HCOUNTER::default(),
            buffer: Vec::new(),
        };
        let path = to_wide(r"\GPU Engine(*)\Utilization Percentage");
        // SAFETY (the three calls): live out values, the path is NUL-terminated, and the query
        // is the one just opened. A query that was opened is closed by Drop, also on the
        // error paths.
        let mut status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut loads.query) }.0;
        if status == 0 {
            status = unsafe {
                PdhAddEnglishCounterW(loads.query, PCWSTR(path.as_ptr()), 0, &mut loads.counter)
            }
            .0;
        }
        if status == 0 {
            status = unsafe { PdhCollectQueryData(loads.query) }.0;
        }
        // No instance yet (no program draws on a card right now) is no error.
        if status == 0 || status == PDH_NO_DATA {
            Ok(loads)
        } else {
            Err(status as u32)
        }
    }

    /// Each adapter's load since the last read (or since `open`), by its id; an adapter no
    /// program used in that time is not in the list (its load is 0). The PDH status when the
    /// counters do not answer; [`PDH_CSTATUS_INVALID_DATA`] is for this read alone.
    /// Counter IDs can be absent from a separate adapter enumeration. Match the readings to
    /// the adapters being displayed.
    pub fn read(&mut self) -> Result<Vec<((i32, u32), u32)>, u32> {
        // SAFETY: the query `open` made.
        let status = unsafe { PdhCollectQueryData(self.query) }.0;
        if status == PDH_NO_DATA {
            return Ok(Vec::new());
        }
        if status != 0 {
            return Err(status as u32);
        }
        let mut count = 0u32;
        // The instances come and go with the programs: ask for the size, and again when more
        // arrived in between.
        for _ in 0..4 {
            let mut bytes = (self.buffer.len() * 8) as u32;
            let items = self
                .buffer
                .as_mut_ptr()
                .cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            // SAFETY: `buffer` is `bytes` long and 8-byte aligned; with 0 bytes PDH only
            // tells the size.
            let status = unsafe {
                PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE | PDH_FMT_NOCAP100,
                    &mut bytes,
                    &mut count,
                    (bytes > 0).then_some(items),
                )
            }
            .0;
            if status == PDH_MORE_DATA {
                self.buffer = vec![0; (bytes as usize).div_ceil(8) + 64];
                continue;
            }
            if status != 0 {
                return Err(status as u32);
            }
            // SAFETY (both blocks): PDH wrote `count` items at the start of the buffer, each
            // with a NUL-terminated name inside the buffer.
            let items = unsafe { std::slice::from_raw_parts(items, count as usize) };
            let names: Vec<String> = (items.iter())
                .map(|i| unsafe { i.szName.to_string() }.unwrap_or_default())
                .collect();
            // CStatus 0 and 1: valid data, new data. An instance that came after the last
            // read has no load yet.
            let shares = (items.iter().zip(&names))
                .filter(|(i, _)| i.FmtValue.CStatus <= 1)
                // SAFETY: the value was asked for as a double.
                .map(|(i, name)| (name.as_str(), unsafe { i.FmtValue.Anonymous.doubleValue }));
            return Ok(busiest_engines(shares));
        }
        Err(PDH_MORE_DATA as u32)
    }
}

impl Drop for GpuLoads {
    fn drop(&mut self) {
        if !self.query.0.is_null() {
            // SAFETY: the query `open` made, closed once (its counter goes with it).
            let _ = unsafe { PdhCloseQuery(self.query) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(up: bool, ips: &[&str], gateway: bool, physical: bool, metric: u32) -> Adapter {
        Adapter {
            up,
            gateway,
            physical,
            metric,
            addresses: ips.iter().map(|s| s.parse().unwrap()).collect(),
            ..Adapter::default()
        }
    }

    /// This PC's adapter that is up and has a gateway (a test machine has one) has received
    /// and sent bytes since Windows started.
    #[test]
    fn the_connected_adapter_counts_its_bytes() {
        let online: Vec<Adapter> = (adapters().into_iter())
            .filter(|a| a.up && a.gateway)
            .collect();
        if let Some(a) = online.first() {
            assert!(a.received > 0 && a.sent > 0, "{a:?}");
        }
    }

    // The cases of scripts/test-pc-status.ps1, which checks the PowerShell example.
    #[test]
    fn the_address_comes_from_a_connected_gateway_adapter() {
        let pick = |list: &[Adapter]| pick_ipv4(list).map(|ip| ip.to_string()).unwrap_or_default();
        // Disconnected stale IP and virtual adapters before Wi-Fi.
        assert_eq!(
            pick(&[
                adapter(false, &["192.168.8.117"], true, true, 35),
                adapter(true, &["172.21.208.1"], false, true, 35),
                adapter(true, &["172.20.192.1"], false, true, 35),
                adapter(true, &["192.168.40.162"], true, true, 35),
            ]),
            "192.168.40.162"
        );
        // Several addresses on one adapter: the first.
        assert_eq!(
            pick(&[adapter(true, &["10.0.0.2", "10.0.0.3"], true, true, 35)]),
            "10.0.0.2"
        );
        // No loopback or link-local address.
        assert_eq!(
            pick(&[adapter(
                true,
                &["127.0.0.1", "169.254.1.2", "10.0.0.2"],
                true,
                true,
                35
            )]),
            "10.0.0.2"
        );
        // No connected adapter with a gateway.
        assert_eq!(
            pick(&[
                adapter(false, &["192.168.8.117"], true, true, 35),
                adapter(true, &["172.21.208.1"], false, true, 35),
            ]),
            ""
        );
        assert_eq!(pick(&[adapter(true, &[], false, true, 35)]), "");
        // A VPN with its own gateway and a lower metric comes after Wi-Fi.
        assert_eq!(
            pick(&[
                adapter(true, &["198.18.0.1"], true, false, 5),
                adapter(true, &["192.168.40.162"], true, true, 35),
            ]),
            "192.168.40.162"
        );
        // Of two cards, the lower metric.
        assert_eq!(
            pick(&[
                adapter(true, &["192.168.40.162"], true, true, 35),
                adapter(true, &["192.168.40.20"], true, true, 25),
            ]),
            "192.168.40.20"
        );
        // Only a virtual switch has the gateway (a Hyper-V external switch).
        assert_eq!(
            pick(&[
                adapter(true, &[], false, true, 25),
                adapter(true, &["192.168.1.50"], true, false, 15),
            ]),
            "192.168.1.50"
        );
    }

    #[test]
    fn cpu_load_is_the_busy_share_of_the_time_between() {
        let a = CpuTimes {
            idle: 100,
            total: 1000,
        };
        let b = CpuTimes {
            idle: 175,
            total: 1100,
        };
        assert_eq!(b.load_since(&a), 25);
        assert_eq!(a.load_since(&a), 0);
    }

    #[test]
    fn gpu_load_is_the_busiest_engine_and_only_hardware_adapters_count() {
        assert_eq!(
            engine_of("pid_4712_luid_0x00000000_0x0000D3A1_phys_0_eng_3_engtype_3D"),
            Some(((0, 0xD3A1), 0, 3))
        );
        assert_eq!(
            engine_of("pid_88_luid_0x00000001_0x00012f4b_phys_1_eng_11_engtype_VideoDecode"),
            Some(((1, 0x12F4B), 1, 11))
        );
        assert_eq!(engine_of("_Total"), None);
        assert_eq!(engine_of("pid_1_luid_0x0_phys_0_eng_0"), None);

        let (intel, nvidia) = ((0, 0xD3A1), (0, 0x12F4B));
        let loads = busiest_engines(
            [
                // Two programs on the 3D engine of one card, one on its video decoder.
                (
                    "pid_10_luid_0x00000000_0x0000D3A1_phys_0_eng_0_engtype_3D",
                    12.4,
                ),
                (
                    "pid_20_luid_0x00000000_0x0000D3A1_phys_0_eng_0_engtype_3D",
                    8.3,
                ),
                (
                    "pid_20_luid_0x00000000_0x0000D3A1_phys_0_eng_1_engtype_VideoDecode",
                    15.0,
                ),
                // A measuring slip never shows more than 100 %.
                (
                    "pid_30_luid_0x00000000_0x00012F4B_phys_0_eng_0_engtype_3D",
                    70.0,
                ),
                (
                    "pid_40_luid_0x00000000_0x00012F4B_phys_0_eng_0_engtype_3D",
                    45.0,
                ),
                (
                    "pid_40_luid_0x00000000_0x00012F4B_phys_0_eng_5_engtype_Copy",
                    1.0,
                ),
                ("something else", 99.0),
            ]
            .into_iter(),
        );
        assert_eq!(loads, [(intel, 21), (nvidia, 100)]);
        assert_eq!(busiest_engines(std::iter::empty()), []);

        // A real card renders (bit 0) and is no software device (bit 2).
        assert!(renders_on_hardware(0b1011));
        // The Microsoft Basic Render Driver (0x105), the basic display adapter (0x10a) and
        // the display of a Remote Desktop session (0x342), as the test boxes list them.
        assert!(!renders_on_hardware(0x105));
        assert!(!renders_on_hardware(0x10a));
        assert!(!renders_on_hardware(0x342));

        assert_eq!(whole_degrees(0), None);
        assert_eq!(whole_degrees(565), Some(57));
        assert_eq!(whole_degrees(404), Some(40));
    }

    /// On this PC: adapters can be enumerated repeatedly and the counters return valid loads
    /// on consecutive reads.
    #[test]
    fn gpu_reads_end_on_this_pc() {
        assert_eq!(size_of::<D3DKMT_ADAPTER_PERFDATA>(), 64);
        assert_eq!(size_of::<D3DKMT_ADAPTERINFO>(), 20);
        let start = std::time::Instant::now();
        for _ in 0..200 {
            let _ = gpus(false);
        }
        let (cards, seen) = gpus(false);
        println!(
            "gpu cards: {cards:?} | {seen} | 201 lists in {:?}",
            start.elapsed()
        );
        assert!(seen.starts_with("status=0x0 "), "{seen}");

        let (all, _) = gpus(true);
        let start = std::time::Instant::now();
        let mut loads = match GpuLoads::open() {
            Ok(loads) => loads,
            // A Windows without the counters: nothing more to check.
            Err(status) => return println!("gpu counters: not there, status {status:#x}"),
        };
        let opened = start.elapsed();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let start = std::time::Instant::now();
        let first = loads.read();
        let read = start.elapsed();
        println!(
            "gpu counters: adapters with the software renderer {all:?} | loads {first:?} | opened in {opened:?}, read in {read:?}"
        );
        // A process that came to a graphics card since the open (another test's PowerShell,
        // which is there when this test starts with the first ones) leaves this read without
        // loads, as it leaves the app's (which keeps the loads it had): the sample just taken
        // has that process, so the next read has it in both.
        let first = match first {
            Err(PDH_CSTATUS_INVALID_DATA) => {
                println!("gpu counters: a process came between the two samples; read again");
                loads.read()
            }
            answer => answer,
        };
        // PDH counters and D3DKMT enumeration are separate sources. The app starts with the
        // displayed cards and matches counter readings by ID, so extra counter IDs are valid.
        let first = first.expect("the counters answer");
        let second = loads.read().expect("the counters answer again");
        assert!(first.iter().chain(&second).all(|(_, load)| *load <= 100));
    }
}
