//! A file as a COM stream, for a web plugin's file that is too long to hold in memory
//! (`web_files::Body::File`): Windows' own file-backed `IStream` (`SHCreateStreamOnFileEx`) read
//! by the browser as it takes the answer, from the place the request started at.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

windows_core::link!("shlwapi.dll" "system" fn SHCreateStreamOnFileEx(pszfile: windows_core::PCWSTR, grfmode: u32, dwattributes: u32, fcreate: windows_core::BOOL, pstmtemplate: *mut c_void, ppstm: *mut *mut c_void) -> windows_core::HRESULT);

/// `STGM_READ | STGM_SHARE_DENY_NONE`: read only, and the file may be read or written by others.
const READ_SHARED: u32 = 0x40;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
const STREAM_SEEK_SET: u32 = 0;
/// The places of `Release` and `Seek` in an `IStream`'s table of methods (`IUnknown`'s three, then
/// `Read`, `Write`, `Seek`).
const RELEASE: usize = 2;
const SEEK: usize = 5;

/// A read-only stream of the file at `path`, put at byte `start`: an `IStream` pointer the caller
/// owns (the response takes it over), or None when the file cannot be opened or moved there.
pub fn open(path: &Path, start: u64) -> Option<*mut c_void> {
    // The shell's functions do not take the `\\?\` prefix a canonical path has.
    let text = path.to_string_lossy();
    let plain = match text.strip_prefix(r"\\?\UNC\") {
        Some(unc) => format!(r"\\{unc}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_string(),
    };
    let wide: Vec<u16> = std::ffi::OsStr::new(&plain)
        .encode_wide()
        .chain([0])
        .collect();
    let mut stream: *mut c_void = std::ptr::null_mut();
    // SAFETY: `wide` ends in a null; `stream` is written only on success.
    let made = unsafe {
        SHCreateStreamOnFileEx(
            windows_core::PCWSTR(wide.as_ptr()),
            READ_SHARED,
            FILE_ATTRIBUTE_NORMAL,
            windows_core::BOOL(0),
            std::ptr::null_mut(),
            &mut stream,
        )
    };
    if made.is_err() || stream.is_null() {
        return None;
    }
    if start > 0 {
        // SAFETY: `stream` is an `IStream` whose table has `Seek` and `Release` where
        // `IStream` has them (the order of its methods is fixed by Windows).
        unsafe {
            let table = *(stream as *const *const usize);
            let seek: unsafe extern "system" fn(
                *mut c_void,
                i64,
                u32,
                *mut u64,
            ) -> windows_core::HRESULT = std::mem::transmute(*table.add(SEEK));
            if seek(stream, start as i64, STREAM_SEEK_SET, std::ptr::null_mut()).is_err() {
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(*table.add(RELEASE));
                release(stream);
                return None;
            }
        }
    }
    Some(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ISequentialStream::Read` is the fourth method of the table (after `IUnknown`'s three).
    const READ: usize = 3;

    /// Everything the stream gives from where it is, then the stream released.
    fn read_all(stream: *mut c_void) -> Vec<u8> {
        let mut out = Vec::new();
        // SAFETY: `stream` is an `IStream` pointer `open` made; its table has `Read` and `Release`.
        unsafe {
            let table = *(stream as *const *const usize);
            let read: unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                u32,
                *mut u32,
            ) -> windows_core::HRESULT = std::mem::transmute(*table.add(READ));
            loop {
                let mut chunk = [0u8; 4];
                let mut got = 0u32;
                let _ = read(stream, chunk.as_mut_ptr().cast(), 4, &mut got);
                if got == 0 {
                    break;
                }
                out.extend_from_slice(&chunk[..got as usize]);
            }
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*table.add(RELEASE));
            release(stream);
        }
        out
    }

    #[test]
    fn a_file_stream_starts_where_asked_and_runs_to_the_end() {
        let dir =
            std::env::temp_dir().join(format!("pecofence-file-stream-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // The real path of a file has the `\?\` prefix, which the shell does not take.
        let file = std::fs::canonicalize({
            let file = dir.join("a.bin");
            std::fs::write(&file, b"0123456789").unwrap();
            file
        })
        .unwrap();
        for (start, want) in [(0, "0123456789"), (4, "456789"), (10, "")] {
            let stream = open(&file, start).expect("a stream");
            assert_eq!(read_all(stream), want.as_bytes(), "from byte {start}");
        }
        assert!(open(&dir.join("missing.bin"), 0).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
