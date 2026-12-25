//! Monitor enumeration and DPI queries.

use crate::bindings::*;
use crate::wide::from_wide;
use windows_core::BOOL;

pub use crate::bindings::HMONITOR;

#[derive(Clone, Debug)]
pub struct MonitorInfo {
    pub handle: HMONITOR,
    /// GDI device name such as `\\.\DISPLAY1`.
    pub device_name: String,
    /// Full monitor rectangle in virtual-screen pixels.
    pub bounds: RECT,
    /// Work area (excluding taskbar) in virtual-screen pixels.
    pub work_area: RECT,
    /// Effective DPI (96 = 100%).
    pub dpi: u32,
    pub primary: bool,
}

impl MonitorInfo {
    pub fn scale(&self) -> f32 {
        self.dpi as f32 / USER_DEFAULT_SCREEN_DPI as f32
    }
}

pub fn enumerate() -> Vec<MonitorInfo> {
    let mut monitors: Vec<MonitorInfo> = Vec::new();
    // SAFETY: the callback only runs during this call and receives a pointer to `monitors`.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_proc),
            LPARAM(&mut monitors as *mut Vec<MonitorInfo> as isize),
        );
    }
    monitors
}

unsafe extern "system" fn enum_proc(
    monitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    // SAFETY: `data` is the `Vec` pointer passed by `enumerate` on this same thread.
    let monitors = unsafe { &mut *(data.0 as *mut Vec<MonitorInfo>) };
    if let Some(info) = query(monitor) {
        monitors.push(info);
    }
    BOOL(1)
}

/// Queries a single monitor handle.
pub fn query(monitor: HMONITOR) -> Option<MonitorInfo> {
    let mut info = MONITORINFOEXW {
        Base: MONITORINFO {
            cbSize: size_of::<MONITORINFOEXW>() as u32,
            ..Default::default()
        },
        szDevice: [0; 32],
    };
    // SAFETY: `info.cbSize` announces the EX layout; out-pointers reference locals.
    unsafe {
        if !GetMonitorInfoW(monitor, (&mut info as *mut MONITORINFOEXW).cast()).as_bool() {
            return None;
        }
        let mut dpi_x = USER_DEFAULT_SCREEN_DPI as u32;
        let mut dpi_y = dpi_x;
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        Some(MonitorInfo {
            handle: monitor,
            device_name: from_wide(&info.szDevice),
            bounds: info.Base.rcMonitor,
            work_area: info.Base.rcWork,
            dpi: dpi_x,
            primary: info.Base.dwFlags & MONITORINFOF_PRIMARY as u32 != 0,
        })
    }
}

const ERROR_INSUFFICIENT_BUFFER: i32 = 122;

/// What Windows' display configuration (the database behind Settings > Display) knows about
/// the monitor on one GDI source. `\\.\DISPLAYn` names the source, which Windows may hand to
/// another monitor after a replug, a dock or a driver update; this names the monitor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayTarget {
    /// The source it shows, as in [`MonitorInfo::device_name`].
    pub gdi_name: String,
    /// EDID manufacturer and product code, `GSM7787` as Device Manager shows it; `None` when
    /// the monitor reports no EDID.
    pub model: Option<String>,
    /// Device instance from the monitor's device path, `GSM7787#5&2C948443&0&UID24832`: it
    /// changes with the port and the dock. Empty when the monitor has no device node (seen
    /// with an HDMI monitor whose device Windows lists as not present).
    pub instance: String,
    /// Output technology and connector index on the adapter, which tell identical monitors
    /// without an instance apart.
    pub connector: (i32, u32),
    /// How far Windows turns the picture for this monitor, in degrees: 0, 90, 180 or 270. A
    /// monitor set to portrait in Windows' display settings has 90 or 270 and the graphics
    /// driver turns its picture; a monitor whose own mode is taller than wide has 0.
    pub rotation: u16,
}

/// The monitors on the active display paths. Empty when the query fails (session 0).
pub fn display_targets() -> Vec<DisplayTarget> {
    // The topology can change between sizing and querying: then the query asks for more room.
    for _ in 0..3 {
        let (mut paths_n, mut modes_n) = (0u32, 0u32);
        // SAFETY: out-pointers reference locals.
        if unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS as u32, &mut paths_n, &mut modes_n)
        } != 0
        {
            return Vec::new();
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); paths_n as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); modes_n as usize];
        // SAFETY: the buffers hold the element counts passed with them.
        let r = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS as u32,
                &mut paths_n,
                paths.as_mut_ptr(),
                &mut modes_n,
                modes.as_mut_ptr(),
                std::ptr::null_mut(),
            )
        };
        if r == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if r != 0 {
            return Vec::new();
        }
        paths.truncate(paths_n as usize);
        return paths.iter().filter_map(target_of).collect();
    }
    Vec::new()
}

fn target_of(path: &DISPLAYCONFIG_PATH_INFO) -> Option<DisplayTarget> {
    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
            adapterId: path.sourceInfo.adapterId,
            id: path.sourceInfo.id,
        },
        ..Default::default()
    };
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
            adapterId: path.targetInfo.adapterId,
            id: path.targetInfo.id,
        },
        ..Default::default()
    };
    // SAFETY: each header announces the size of the packet it heads.
    unsafe {
        if DisplayConfigGetDeviceInfo(&mut source.header) != 0
            || DisplayConfigGetDeviceInfo(&mut target.header) != 0
        {
            return None;
        }
    }
    // SAFETY: plain-data union; the bitfield view is always valid.
    let edid = unsafe { target.flags.Anonymous.Anonymous }.edidIdsValid();
    Some(DisplayTarget {
        gdi_name: from_wide(&source.viewGdiDeviceName),
        model: edid.then(|| edid_model(target.edidManufactureId, target.edidProductCodeId)),
        instance: device_instance(&from_wide(&target.monitorDevicePath)),
        connector: (target.outputTechnology, target.connectorInstance),
        // DISPLAYCONFIG_ROTATION: 1 identity, 2 by 90, 3 by 180, 4 by 270 degrees.
        rotation: match path.targetInfo.rotation {
            2 => 90,
            3 => 180,
            4 => 270,
            _ => 0,
        },
    })
}

/// `GSM7787`: the EDID manufacturer's three 5-bit letters (big-endian in the EDID, which
/// Windows hands over byte-swapped), then the product code in hex.
fn edid_model(manufacturer: u16, product: u16) -> String {
    let m = manufacturer.swap_bytes();
    let letter = |shift: u16| char::from(b'@' + ((m >> shift) & 0x1f) as u8);
    format!("{}{}{}{product:04X}", letter(10), letter(5), letter(0))
}

/// `GSM7787#5&2C948443&0&UID24832` from
/// `\\?\DISPLAY#GSM7787#5&2c948443&0&UID24832#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}`.
fn device_instance(path: &str) -> String {
    let path = path.to_ascii_uppercase();
    let Some((_, rest)) = path.split_once("DISPLAY#") else {
        return String::new();
    };
    rest.rsplit_once("#{")
        .map_or(rest, |(id, _)| id)
        .to_string()
}

pub fn monitor_from_window(hwnd: HWND) -> HMONITOR {
    // SAFETY: plain FFI call.
    unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST as u32) }
}

pub fn monitor_from_point(x: i32, y: i32) -> HMONITOR {
    // SAFETY: plain FFI call.
    unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST as u32) }
}

/// A screen point of this program, which has every monitor in that monitor's own pixels, as
/// a thread has it that knows the system's DPI only. Windows makes some windows on such a
/// thread whatever the program is (the property sheet of a file, and the hidden window that
/// places it). For that thread a monitor of another scale has another size and lies
/// elsewhere, so the same numbers name another place there, or none on any monitor. The
/// point keeps its place inside its monitor: Windows is asked for that monitor's rectangle
/// in both views.
///
/// Windows keeps such a sheet on the monitor of the hidden window, the one that holds most
/// of it (it is of the smallest size a window has). Near an edge shared with another monitor
/// that is the neighbour, and the point is then given as the neighbour's scale has it: the
/// sheet stands at the neighbour's edge at the point's height, as between two monitors of
/// one scale. `None` when Windows gave no rectangle.
pub fn point_for_system_aware_thread(x: i32, y: i32) -> Option<(i32, i32)> {
    windows_core::link!("user32.dll" "system" fn SetThreadDpiAwarenessContext(context: DPI_AWARENESS_CONTEXT) -> DPI_AWARENESS_CONTEXT);
    const SYSTEM_AWARE: DPI_AWARENESS_CONTEXT = DPI_AWARENESS_CONTEXT(-2 as _);
    const SM_CXMINTRACK: i32 = 34;
    const SM_CYMINTRACK: i32 = 35;
    let monitor = monitor_from_point(x, y);
    let ours = query(monitor)?.bounds;
    // SAFETY: plain FFI calls; the thread has its own awareness again afterwards.
    let (theirs, most, most_theirs) = unsafe {
        let before = SetThreadDpiAwarenessContext(SYSTEM_AWARE);
        let theirs = query(monitor).map(|m| m.bounds);
        // The hidden window at the point as that thread has it, and the monitor it is on.
        let most = theirs.map(|theirs| {
            let (left, top) = map_point((x, y), &ours, &theirs);
            let window = RECT {
                left,
                top,
                right: left + GetSystemMetrics(SM_CXMINTRACK),
                bottom: top + GetSystemMetrics(SM_CYMINTRACK),
            };
            MonitorFromRect(&window, MONITOR_DEFAULTTONEAREST as u32)
        });
        let most_theirs = most.and_then(query).map(|m| m.bounds);
        if !before.0.is_null() {
            SetThreadDpiAwarenessContext(before);
        }
        (theirs?, most?, most_theirs)
    };
    if most != monitor
        && let (Some(ours), Some(theirs)) = (query(most).map(|m| m.bounds), most_theirs)
    {
        return Some(map_point((x, y), &ours, &theirs));
    }
    Some(map_point((x, y), &ours, &theirs))
}

/// Where a point of the rectangle `from` lies in `to`, the same area in other units.
fn map_point((x, y): (i32, i32), from: &RECT, to: &RECT) -> (i32, i32) {
    let along = |v: i32, f0: i32, f1: i32, t0: i32, t1: i32| {
        if f1 == f0 {
            return t0;
        }
        t0 + (f64::from(v - f0) * f64::from(t1 - t0) / f64::from(f1 - f0)).round() as i32
    };
    (
        along(x, from.left, from.right, to.left, to.right),
        along(y, from.top, from.bottom, to.top, to.bottom),
    )
}

pub fn dpi_for_window(hwnd: HWND) -> u32 {
    // SAFETY: plain FFI call.
    unsafe { GetDpiForWindow(hwnd) }
}

pub fn system_dpi() -> u32 {
    // SAFETY: plain FFI call.
    unsafe { GetDpiForSystem() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edid_ids_read_like_device_manager() {
        // An LG UltraFine as QueryDisplayConfig reports it: 27934 / 30599.
        assert_eq!(edid_model(27934, 30599), "GSM7787");
    }

    #[test]
    fn a_point_keeps_its_place_inside_its_monitor() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        // A second monitor of 1600 x 900 at 125 % to the right of a primary at 150 %, and
        // where a thread that knows 150 % only has it: 1.2 times as large, further right.
        let (ours, theirs) = (rect(2560, 0, 4160, 900), rect(3072, 0, 4992, 1080));
        assert_eq!(map_point((2712, 196), &ours, &theirs), (3254, 235));
        assert_eq!(map_point((2560, 0), &ours, &theirs), (3072, 0));
        assert_eq!(map_point((4160, 900), &ours, &theirs), (4992, 1080));
        // To the left of the primary and above it: the far corner stays the far corner.
        let (ours, theirs) = (rect(-1600, -900, 0, 0), rect(-1920, -1080, 0, 0));
        assert_eq!(map_point((-1600, -900), &ours, &theirs), (-1920, -1080));
        assert_eq!(map_point((-800, -450), &ours, &theirs), (-960, -540));
        // The same scale: the same point.
        let same = rect(0, 0, 2560, 1440);
        assert_eq!(map_point((470, 376), &same, &same), (470, 376));
    }

    #[test]
    fn device_instance_drops_the_interface_parts() {
        assert_eq!(
            device_instance(
                r"\\?\DISPLAY#GSM7787#5&2c948443&0&UID24832#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}"
            ),
            "GSM7787#5&2C948443&0&UID24832"
        );
        assert_eq!(device_instance(""), "");
    }
}
