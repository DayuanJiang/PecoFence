//! 「新建栅栏」 in the menu of Windows' bare desktop (feedback #359): an entry of this user's
//! registry that starts `pecofence.exe --new-fence`, which hands the wish to the running copy.
//! Windows 10 shows it in the menu itself, Windows 11 under 「显示更多选项」. A packaged
//! program's writes to this key stay in its package, so the Store edition cannot have it.

use crate::bindings::*;
use crate::wide::to_wide;
use std::io::{Error, Result};
use windows_core::PCWSTR;

const KEY: &str = r"Software\Classes\DesktopBackground\Shell\PecoFence.NewFence";

#[link(name = "shlwapi")]
unsafe extern "system" {
    // Not in the generated bindings. SHSetValueW makes the key when it is not there,
    // SHDeleteKeyW takes the keys under it along, SHDeleteEmptyKeyW leaves one that holds
    // anything.
    fn SHSetValueW(
        root: HKEY,
        key: PCWSTR,
        value: PCWSTR,
        kind: u32,
        data: *const core::ffi::c_void,
        bytes: u32,
    ) -> u32;
    fn SHDeleteKeyW(root: HKEY, key: PCWSTR) -> u32;
    fn SHDeleteEmptyKeyW(root: HKEY, key: PCWSTR) -> u32;
}

/// Writes the entry with `text` as its caption, for this copy of PecoFence.
pub fn write(text: &str, portable: bool) -> Result<()> {
    let exe = crate::autostart::exe_path();
    let portable = if portable { " --portable" } else { "" };
    let command = format!(
        "\"{exe}\"{portable} {}",
        pecofence_core::second_start::NEW_FENCE_ARG
    );
    set("", "MUIVerb", text)?;
    set("", "Icon", &format!("{exe},0"))?;
    set(r"\command", "", &command)
}

fn set(under: &str, value: &str, data: &str) -> Result<()> {
    let (key, value, data) = (
        to_wide(&format!("{KEY}{under}")),
        to_wide(value),
        to_wide(data),
    );
    // SAFETY: NUL-terminated strings that outlive the call; the size is the data's, in bytes.
    let status = unsafe {
        SHSetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        )
    };
    match status {
        0 => Ok(()),
        code => Err(Error::from_raw_os_error(code as i32)),
    }
}

/// Takes the entry away, and the two keys above it when nothing else is in them.
pub fn remove() {
    let key = to_wide(KEY);
    // SAFETY: NUL-terminated strings that outlive the calls. A key that is not there is fine.
    unsafe {
        SHDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()));
        for above in [
            r"Software\Classes\DesktopBackground\Shell",
            r"Software\Classes\DesktopBackground",
        ] {
            let above = to_wide(above);
            SHDeleteEmptyKeyW(HKEY_CURRENT_USER, PCWSTR(above.as_ptr()));
        }
    }
}
