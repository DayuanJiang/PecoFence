//! The kinds of files Explorer's 新建 submenu offers, for the fence menu's 新建: Windows keeps
//! them in the registry (`ShellNew` under each kind's extension) and Explorer keeps the list of
//! these extensions for its own menu. Kinds that start a program instead of making a file
//! (快捷方式's wizard, the Briefcase) are left to Explorer.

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
    reg_bytes(HKEY_CLASSES_ROOT, key, "NullFile", RRF_RT_ANY).map(|_| NewContent::Empty)
}

/// The kinds of files Explorer's 新建 offers on this PC, by name; without `.txt` (the fence
/// menu has its own 文本文档) and the kinds that start a program. Reads the registry: a
/// few milliseconds.
pub fn new_kinds() -> Vec<NewKind> {
    let started = std::time::Instant::now();
    // Explorer's own list of the extensions that have a ShellNew key.
    let classes = reg_bytes(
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
    .unwrap_or_default();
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
