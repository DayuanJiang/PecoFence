//! 「新建栅栏」 in the menu of Windows' bare desktop (feedback #359): an entry of this user's
//! registry that starts `pecofence.exe --new-fence`, which hands the wish to the running copy.
//! Its key is volatile: Windows drops it at the end of the session at the latest, so a copy that
//! was ended by force and whose folder was deleted leaves no dead row for good.
//! Windows 10 shows it in the menu itself, Windows 11 under 「显示更多选项」. A packaged
//! program's writes to this key stay in its package: the Store edition has a command of its
//! package instead (`crates/deskmenu`).

use crate::bindings::*;
use crate::wide::to_wide;
use std::io::{Error, Result};
use windows_core::PCWSTR;

const KEY: &str = r"Software\Classes\DesktopBackground\Shell\PecoFence.NewFence";
/// The keys above it, which other programs may use too: from the inner one outwards.
const ABOVE: [&str; 2] = [
    r"Software\Classes\DesktopBackground\Shell",
    r"Software\Classes\DesktopBackground",
];
const REG_OPTION_VOLATILE: u32 = 1;

#[link(name = "shlwapi")]
unsafe extern "system" {
    // Not in the generated bindings. SHDeleteKeyW takes the keys under it along,
    // SHDeleteEmptyKeyW leaves one that holds anything.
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
    // One that a crash left goes first, so that every key of the entry is a new, volatile one.
    // The keys above are ordinary ones: another program can only make a volatile key under a
    // volatile one.
    remove();
    make(ABOVE[0], 0)?;
    make(KEY, REG_OPTION_VOLATILE)?;
    make(&format!(r"{KEY}\command"), REG_OPTION_VOLATILE)?;
    set("", "MUIVerb", text)?;
    set("", "Icon", &format!("{exe},0"))?;
    set(r"\command", "", &command)
}

fn make(key: &str, options: u32) -> Result<()> {
    let key = to_wide(key);
    let mut made = HKEY::default();
    // SAFETY: a NUL-terminated string and an out-pointer to a local that outlive the call; the
    // key is closed right away.
    let status = unsafe {
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            None,
            PCWSTR::null(),
            options,
            ACCESS_MASK(KEY_SET_VALUE as u32),
            None,
            &mut made,
            None,
        );
        if status.0 == 0 {
            let _ = RegCloseKey(made);
        }
        status.0 as u32
    };
    answer(status)
}

fn answer(status: u32) -> Result<()> {
    match status {
        0 => Ok(()),
        code => Err(Error::from_raw_os_error(code as i32)),
    }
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
    answer(status)
}

/// Takes the entry away, and the two keys above it when nothing else is in them.
pub fn remove() {
    let key = to_wide(KEY);
    // SAFETY: NUL-terminated strings that outlive the calls. A key that is not there is fine.
    unsafe {
        SHDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()));
        for above in ABOVE {
            let above = to_wide(above);
            SHDeleteEmptyKeyW(HKEY_CURRENT_USER, PCWSTR(above.as_ptr()));
        }
    }
}
