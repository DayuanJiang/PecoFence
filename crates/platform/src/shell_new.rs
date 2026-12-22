//! The kinds of files Explorer's 新建 submenu offers, for the fence menu's 新建: Windows keeps
//! them in the registry (`ShellNew` under each kind's extension) and Explorer keeps the list of
//! these extensions for its own menu. Explorer makes that list when its own 新建 is first
//! opened: until then (a new account, or after a Windows upgrade that threw the list away)
//! the extensions are read from the registry's classes here. Kinds that start a program
//! instead of making a file (快捷方式's wizard, the Briefcase) are left to Explorer.

use crate::bindings::*;
use crate::wide::to_wide;
use std::path::{Path, PathBuf};
use windows_core::PCWSTR;

const HKEY_CLASSES_ROOT: HKEY = HKEY(-2147483648 as _);
const RRF_RT_REG_SZ: u32 = 0x02;
const RRF_RT_REG_EXPAND_SZ: u32 = 0x04;
const RRF_RT_REG_BINARY: u32 = 0x08;
const RRF_RT_REG_MULTI_SZ: u32 = 0x20;
const RRF_RT_ANY: u32 = 0xFFFF;

/// What a new file of a kind starts as.
#[derive(Debug, Clone, PartialEq)]
pub enum NewContent {
    Empty,
    /// A copy of this file.
    Template(PathBuf),
    /// These bytes (an empty .zip's header, say).
    Data(Vec<u8>),
}

/// A kind of file Explorer's 新建 offers.
#[derive(Debug, Clone, PartialEq)]
pub struct NewKind {
    /// With its dot, as registered: `.docx`.
    pub ext: String,
    /// The kind's name in Windows' language: 「Microsoft Word 文档」.
    pub name: String,
    pub content: NewContent,
}

/// A registry value's bytes (None: not there, not of the types `flags` name, or over 64 KB).
fn reg_bytes(root: HKEY, key: &str, name: &str, flags: u32) -> Option<Vec<u8>> {
    let key = to_wide(key);
    let name = to_wide(name);
    let mut buf = vec![0u8; 64 * 1024];
    let mut size = buf.len() as u32;
    // SAFETY: the strings outlive the call; `buf` is a live out buffer of `size` bytes.
    let status = unsafe {
        RegGetValueW(
            root,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            flags,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.0 != 0 {
        return None;
    }
    buf.truncate(size as usize);
    Some(buf)
}

fn wide_of(bytes: &[u8]) -> Vec<u16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect()
}

/// A string value, variables in it expanded (None: not there or empty).
fn reg_text(root: HKEY, key: &str, name: &str) -> Option<String> {
    let wide = wide_of(&reg_bytes(
        root,
        key,
        name,
        RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
    )?);
    let len = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    let s = String::from_utf16_lossy(&wide[..len]);
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// A name the registry gives as `@file,-id`, read from that file's resources; any other text
/// as it is.
fn indirect(text: &str) -> Option<String> {
    windows_core::link!("shlwapi.dll" "system" fn SHLoadIndirectString(pszsource: PCWSTR, pszoutbuf: *mut u16, cchoutbuf: u32, ppvreserved: *const core::ffi::c_void) -> windows_core::HRESULT);
    if !text.starts_with('@') {
        return Some(text.to_string());
    }
    let source = to_wide(text);
    let mut out = [0u16; 512];
    // SAFETY: the string outlives the call; `out` is a live buffer of the length given.
    let hr = unsafe {
        SHLoadIndirectString(
            PCWSTR(source.as_ptr()),
            out.as_mut_ptr(),
            out.len() as u32,
            std::ptr::null(),
        )
    };
    if hr.is_err() {
        return None;
    }
    let len = out.iter().position(|&c| c == 0).unwrap_or(out.len());
    let s = String::from_utf16_lossy(&out[..len]);
    (!s.trim().is_empty()).then(|| s.trim().to_string())
}

/// The template a `FileName` value names: a full path, or a file in one of the template folders.
fn template(file_name: &str) -> Option<PathBuf> {
    let direct = Path::new(file_name);
    if direct.is_absolute() {
        return direct.is_file().then(|| direct.to_path_buf());
    }
    let dirs = [
        std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Templates")),
        std::env::var_os("ProgramData")
            .map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Templates")),
        std::env::var_os("WINDIR").map(|d| PathBuf::from(d).join("ShellNew")),
    ];
    dirs.into_iter()
        .flatten()
        .map(|d| d.join(file_name))
        .find(|p| p.is_file())
}

/// What the `ShellNew` key `key` (under HKEY_CLASSES_ROOT) says a new file starts as; None when
/// the key is not there, starts a program (`Command`), leaves it to a component (`Handler`),
/// or names a template that is gone.
fn content_of(key: &str) -> Option<NewContent> {
    // `Command` starts a program; with `Handler` a component of the kind's program decides
    // where the kind shows (库 only in the Libraries folder): neither is offered.
    if reg_bytes(HKEY_CLASSES_ROOT, key, "Command", RRF_RT_ANY).is_some()
        || reg_bytes(HKEY_CLASSES_ROOT, key, "Handler", RRF_RT_ANY).is_some()
    {
        return None;
    }
    if let Some(name) = reg_text(HKEY_CLASSES_ROOT, key, "FileName") {
        return template(&name).map(NewContent::Template);
    }
    if let Some(data) = reg_bytes(HKEY_CLASSES_ROOT, key, "Data", RRF_RT_REG_BINARY) {
        return Some(NewContent::Data(data));
    }
    // `Data` as text: the file starts as that text (RTF 文档 on Windows 10: 「{\rtf1}」).
    // Windows writes it in the PC's code page; plain ASCII is the same bytes in every one.
    if let Some(text) = reg_text(HKEY_CLASSES_ROOT, key, "Data") {
        let ascii = text.is_ascii();
        tracing::debug!(
            key,
            ascii,
            "a kind of Explorer's 新建 whose starting bytes are text"
        );
        return ascii.then(|| NewContent::Data(text.into_bytes()));
    }
    reg_bytes(HKEY_CLASSES_ROOT, key, "NullFile", RRF_RT_ANY).map(|_| NewContent::Empty)
}

/// True when HKEY_CLASSES_ROOT has the key.
fn class_key(key: &str) -> bool {
    let wide = to_wide(key);
    let mut opened = HKEY(std::ptr::null_mut());
    // SAFETY: the string outlives the call; `opened` is a live out value, closed when given.
    unsafe {
        let there = RegOpenKeyExW(
            HKEY_CLASSES_ROOT,
            PCWSTR(wide.as_ptr()),
            None,
            ACCESS_MASK(KEY_READ as u32),
            &mut opened,
        )
        .0 == 0;
        if there {
            let _ = RegCloseKey(opened);
        }
        there
    }
}

/// The extensions with a `ShellNew` key, read from the registry's classes: what Explorer
/// puts in its list. Every class is looked at (3,600 on a test box: 41 ms there), so it is
/// read once per run, at the start ([`warm`]).
fn own_classes() -> Vec<String> {
    windows_core::link!("advapi32.dll" "system" fn RegEnumKeyExW(hkey: HKEY, index: u32, name: *mut u16, len: *mut u32, reserved: *const u32, class: *mut u16, class_len: *mut u32, written: *mut core::ffi::c_void) -> LSTATUS);
    const ERROR_MORE_DATA: i32 = 234;
    static FOUND: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    FOUND
        .get_or_init(|| {
            let started = std::time::Instant::now();
            let mut found = Vec::new();
            let mut name = [0u16; 256];
            let mut keys = 0u32;
            for index in 0.. {
                let mut len = name.len() as u32;
                // SAFETY: `name` is a live buffer of `len` characters; the rest is not asked for.
                let status = unsafe {
                    RegEnumKeyExW(
                        HKEY_CLASSES_ROOT,
                        index,
                        name.as_mut_ptr(),
                        &mut len,
                        std::ptr::null(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                };
                if status.0 == ERROR_MORE_DATA {
                    continue; // a name over 255 characters is no extension
                }
                if status.0 != 0 {
                    break;
                }
                keys += 1;
                if name[0] != u16::from(b'.') {
                    continue;
                }
                let ext = String::from_utf16_lossy(&name[..len as usize]);
                let under_kind = reg_text(HKEY_CLASSES_ROOT, &ext, "")
                    .is_some_and(|p| class_key(&format!(r"{ext}\{p}\ShellNew")));
                if under_kind || class_key(&format!(r"{ext}\ShellNew")) {
                    found.push(ext);
                }
            }
            tracing::info!(
                keys,
                found = found.len(),
                ms = started.elapsed().as_millis() as u64,
                "Explorer's list of its 新建 is not there yet: the extensions with a ShellNew key read from the registry's classes"
            );
            found
        })
        .clone()
}

/// Explorer's own list of the extensions that have a ShellNew key (None: it has not made
/// the list yet, or the list names no extension).
fn explorer_classes() -> Option<Vec<String>> {
    reg_bytes(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Discardable\PostSetup\ShellNew",
        "Classes",
        RRF_RT_REG_MULTI_SZ,
    )
    .map(|b| {
        String::from_utf16_lossy(&wide_of(&b))
            .split('\0')
            .map(str::to_string)
            .collect::<Vec<_>>()
    })
    .filter(|listed| listed.iter().any(|c| c.starts_with('.')))
}

/// At PecoFence's start, on a thread of its own: where Explorer's list is not there, the
/// registry's classes are read now and not at the first fence menu, on the thread of the
/// windows.
pub fn warm() {
    if explorer_classes().is_none() {
        own_classes();
    }
}

/// The kinds of files Explorer's 新建 offers on this PC, by name; without `.txt` (the fence
/// menu has its own 文本文档) and the kinds that start a program. Reads the registry: a
/// few milliseconds.
pub fn new_kinds() -> Vec<NewKind> {
    let started = std::time::Instant::now();
    let classes = explorer_classes();
    let from_explorer = classes.is_some();
    let classes = classes.unwrap_or_else(own_classes);
    let mut kinds = Vec::new();
    for ext in classes.iter().filter(|c| c.starts_with('.')) {
        if ext.eq_ignore_ascii_case(".txt") || ext.eq_ignore_ascii_case(".lnk") {
            continue;
        }
        let progid = reg_text(HKEY_CLASSES_ROOT, ext, "");
        let content = progid
            .as_ref()
            .and_then(|p| content_of(&format!(r"{ext}\{p}\ShellNew")))
            .or_else(|| content_of(&format!(r"{ext}\ShellNew")));
        let name = progid.as_ref().and_then(|p| {
            reg_text(HKEY_CLASSES_ROOT, p, "FriendlyTypeName")
                .and_then(|t| indirect(&t))
                .or_else(|| reg_text(HKEY_CLASSES_ROOT, p, ""))
        });
        tracing::debug!(%ext, ?progid, ?name, found = content.is_some(), "a kind of Explorer's 新建");
        if let (Some(content), Some(name)) = (content, name) {
            kinds.push(NewKind {
                ext: ext.to_lowercase(),
                name,
                content,
            });
        }
    }
    kinds.sort_by_key(|k| k.name.to_lowercase());
    kinds.dedup_by(|a, b| a.ext == b.ext);
    kinds.truncate(24);
    tracing::info!(
        listed = classes.len(),
        from_explorer,
        kinds = kinds.len(),
        us = started.elapsed().as_micros() as u64,
        "the kinds of files Explorer's 新建 offers"
    );
    kinds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_name_stays_and_a_resource_name_is_read() {
        assert_eq!(indirect("Text Document").as_deref(), Some("Text Document"));
        // shell32's name of a folder: some text, whatever Windows' language.
        let name = indirect(r"@%SystemRoot%\system32\shell32.dll,-10152");
        assert!(name.is_some_and(|n| !n.starts_with('@')));
    }

    #[test]
    fn the_registrys_classes_give_the_extensions_explorer_lists() {
        // Text Document can be absent when its Explorer registration is removed.
        // Compare enumeration with direct registry lookups for known extensions.
        let found = own_classes();
        assert!(found.iter().all(|e| e.starts_with('.')));
        for ext in [".txt", ".lnk", ".zip"] {
            let direct = class_key(&format!(r"{ext}\ShellNew"));
            let handler = reg_text(HKEY_CLASSES_ROOT, ext, "")
                .is_some_and(|id| class_key(&format!(r"{ext}\{id}\ShellNew")));
            assert_eq!(
                found.iter().any(|value| value.eq_ignore_ascii_case(ext)),
                direct || handler,
                "{ext}: {found:?}"
            );
        }
    }

    #[test]
    fn the_kinds_have_an_extension_a_name_and_no_text_document() {
        for kind in new_kinds() {
            assert!(kind.ext.starts_with('.') && kind.ext != ".txt" && kind.ext != ".lnk");
            assert!(!kind.name.is_empty());
            if let NewContent::Template(path) = &kind.content {
                assert!(path.is_file());
            }
        }
    }
}
