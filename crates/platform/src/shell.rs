//! Shell services: known folders, desktop entries, icons/thumbnails, launching, shortcut targets.

use crate::bindings::*;
use crate::wide::to_wide;
use pecofence_ipc::shell::FilesRequest;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use windows_core::{GUID, HRESULT, Interface, PCWSTR, PWSTR, Result};

// FOLDERID_Desktop / FOLDERID_PublicDesktop (KnownFolders.h).
const FOLDERID_DESKTOP: GUID = GUID::from_u128(0xB4BFCC3A_DB2C_424C_B029_7FE99A87C641);
const FOLDERID_PUBLIC_DESKTOP: GUID = GUID::from_u128(0xC4AA340D_F20F_4863_AFEF_F87EF2E6BA25);
// FOLDERID_Documents / FOLDERID_Downloads / FOLDERID_Pictures (KnownFolders.h).
const FOLDERID_DOCUMENTS: GUID = GUID::from_u128(0xFDD39AD0_238F_46AF_ADB4_6C85480369C7);
const FOLDERID_DOWNLOADS: GUID = GUID::from_u128(0x374DE290_123F_4565_9164_39C4925E467B);
const FOLDERID_PICTURES: GUID = GUID::from_u128(0x33E28130_4E1E_4676_835A_98395C3BC3BB);
// FOLDERID_Screenshots / FOLDERID_Recent (KnownFolders.h).
const FOLDERID_SCREENSHOTS: GUID = GUID::from_u128(0xB7BEDE81_DF94_4682_A7D8_57A52620B86F);
const FOLDERID_RECENT: GUID = GUID::from_u128(0xAE50C081_EBD2_438A_8655_8A092E34987A);
// FOLDERID_RoamingAppData / FOLDERID_LocalAppData (KnownFolders.h).
const FOLDERID_ROAMING_APP_DATA: GUID = GUID::from_u128(0x3EB685DB_65F9_4CF6_A03A_E3EF65729F3D);
const FOLDERID_LOCAL_APP_DATA: GUID = GUID::from_u128(0xF1B32785_6FBA_4FCF_9D55_7B8E7F157091);

pub(crate) fn take_string(pwstr: PWSTR) -> String {
    if pwstr.is_null() {
        return String::new();
    }
    // SAFETY: shell-allocated NUL-terminated string; freed exactly once.
    unsafe {
        let s = pwstr.to_string().unwrap_or_default();
        CoTaskMemFree(pwstr.0.cast());
        s
    }
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    known_folder_or_error(id).ok()
}

/// [`known_folder`], with Windows' reason when it names none.
fn known_folder_or_error(id: &GUID) -> Result<PathBuf> {
    // SAFETY: plain FFI call; result freed by take_string.
    let p = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }?;
    let s = take_string(p);
    if s.is_empty() {
        return Err(E_FAIL.into());
    }
    Ok(PathBuf::from(s))
}

/// How an application data folder was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppDataFrom {
    /// The environment variable (`APPDATA`, `LOCALAPPDATA`), as every version before 0.5.6.
    Env,
    /// Windows named it: the process was started without the variable.
    KnownFolder,
}

/// The folder the environment variable names; without the variable (or with an empty one) the
/// folder `known` gives, or its error.
fn env_or_known<E>(
    env: Option<std::ffi::OsString>,
    known: impl FnOnce() -> std::result::Result<PathBuf, E>,
) -> std::result::Result<(PathBuf, AppDataFrom), E> {
    match env.filter(|value| !value.is_empty()) {
        Some(value) => Ok((PathBuf::from(value), AppDataFrom::Env)),
        None => known().map(|dir| (dir, AppDataFrom::KnownFolder)),
    }
}

/// The user's roaming application data folder (`%APPDATA%`), where the configuration lives.
/// A process started without `APPDATA` in its environment asks Windows for the folder; the
/// error is Windows' when it names none either.
pub fn roaming_app_data() -> Result<(PathBuf, AppDataFrom)> {
    env_or_known(std::env::var_os("APPDATA"), || {
        known_folder_or_error(&FOLDERID_ROAMING_APP_DATA)
    })
}

/// The user's local application data folder (`%LOCALAPPDATA%`), found as
/// [`roaming_app_data`] is: the logs, the icon marker, WebView2's profiles.
pub fn local_app_data() -> Result<(PathBuf, AppDataFrom)> {
    env_or_known(std::env::var_os("LOCALAPPDATA"), || {
        known_folder_or_error(&FOLDERID_LOCAL_APP_DATA)
    })
}

/// The user's Desktop folder (may be redirected, e.g. OneDrive).
pub fn user_desktop() -> Option<PathBuf> {
    known_folder(&FOLDERID_DESKTOP)
}

/// The shared Public Desktop folder.
pub fn public_desktop() -> Option<PathBuf> {
    known_folder(&FOLDERID_PUBLIC_DESKTOP)
}

/// The user's Documents folder (may be redirected, e.g. OneDrive).
pub fn user_documents() -> Option<PathBuf> {
    known_folder(&FOLDERID_DOCUMENTS)
}

/// The user's Downloads folder.
pub fn user_downloads() -> Option<PathBuf> {
    known_folder(&FOLDERID_DOWNLOADS)
}

/// The user's Pictures folder (may be redirected, e.g. OneDrive).
pub fn user_pictures() -> Option<PathBuf> {
    known_folder(&FOLDERID_PICTURES)
}

/// Where Win+PrtScn saves screenshots (Pictures\Screenshots unless moved).
pub fn user_screenshots() -> Option<PathBuf> {
    known_folder(&FOLDERID_SCREENSHOTS).or_else(|| user_pictures().map(|p| p.join("Screenshots")))
}

/// Windows' Recent Items folder: a shortcut per file and folder opened lately.
pub fn user_recent() -> Option<PathBuf> {
    known_folder(&FOLDERID_RECENT)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryOrigin {
    UserDesktop,
    PublicDesktop,
    /// A shell namespace item such as the Recycle Bin: no file behind it, `path` holds the
    /// parsing name (`::{CLSID}`).
    Namespace,
}

/// A file or folder on one of the desktop folders.
#[derive(Clone, Debug)]
pub struct DesktopEntry {
    pub path: PathBuf,
    /// File name including extension.
    pub file_name: String,
    pub origin: EntryOrigin,
    pub is_folder: bool,
    pub attributes: u32,
    /// Last write time as Unix seconds.
    pub mtime: i64,
    pub size: u64,
    /// Creation time as Unix seconds (time-of-day / weekday rules).
    pub created: i64,
}

fn filetime_to_unix(ft: u64) -> i64 {
    // FILETIME: 100-ns intervals since 1601-01-01.
    (ft as i64 / 10_000_000) - 11_644_473_600
}

/// False when the user's Desktop folder cannot be read right now (removable drive unplugged,
/// network share offline). Syncing then must not orphan every item.
pub fn desktop_available() -> bool {
    user_desktop().is_some_and(|d| std::fs::read_dir(&d).is_ok())
}

/// Lists desktop entries, skipping hidden/system files and `desktop.ini`.
pub fn enumerate_desktop() -> Vec<DesktopEntry> {
    enumerate_desktop_reporting().0
}

/// [`enumerate_desktop`], plus the desktop folders it could not read in full (access denied,
/// an error part way): some of what they hold is missing from the list.
pub fn enumerate_desktop_reporting() -> (Vec<DesktopEntry>, Vec<EntryOrigin>) {
    let mut out = Vec::new();
    let mut unread = Vec::new();
    for (dir, origin) in [
        (user_desktop(), EntryOrigin::UserDesktop),
        (public_desktop(), EntryOrigin::PublicDesktop),
    ] {
        let Some(dir) = dir else { continue };
        if !enumerate_dir_into(&dir, origin, &mut out) {
            unread.push(origin);
        }
    }
    (out, unread)
}

/// The shell namespace items Windows can draw on the desktop and whether Windows shows them
/// by default: `(CLSID, shown by default)`. Users toggle them in "Desktop icon settings".
const SPECIAL_DESKTOP_ITEMS: [(&str, bool); 6] = [
    (RECYCLE_BIN_CLSID, true),
    ("{20D04FE0-3AEA-1069-A2D8-08002B30309D}", false), // This PC
    ("{59031a47-3f72-44a7-89c5-5595fe6b30ee}", false), // User's Files
    ("{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}", false), // Network
    ("{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}", false), // Control Panel
    (SPOTLIGHT_CLSID, true),
];
pub const RECYCLE_BIN_CLSID: &str = "{645FF040-5081-101B-9F08-00AA002F954E}";
/// Windows Spotlight's "Learn about this picture": Windows adds it to the desktop namespace
/// only while Spotlight is the background.
const SPOTLIGHT_CLSID: &str = "{2CC5CA98-6485-489A-920E-B3E88A6CCCE3}";
const DESKTOP_NAMESPACE_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Desktop\NameSpace";
const DESKTOP_ICON_SETTINGS_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel";
/// Group Policy "Remove X icon from desktop": `{CLSID} = 1` here hides it regardless of the
/// user's own choice.
const NON_ENUM_POLICY_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\NonEnum";

/// True for a shell parsing name of a namespace item (`::{CLSID}`) rather than a file path.
pub fn is_namespace_path(path: &Path) -> bool {
    path.to_string_lossy().starts_with("::{")
}

/// True for a path on a local fixed drive (`C:\...`): asking whether it exists is quick. A
/// share or a mapped network drive may keep the caller waiting until the network gives up.
pub fn is_on_fixed_drive(path: &Path) -> bool {
    let s = path.to_string_lossy();
    let mut chars = s.chars();
    let (Some(letter), Some(':')) = (chars.next(), chars.next()) else {
        return false;
    };
    let root = to_wide(&format!("{letter}:\\"));
    // SAFETY: the string is NUL-terminated and outlives the call.
    unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == DRIVE_FIXED as u32 }
}

/// The kind of place `path` is on, as a fixed name for the log and feedback (the path itself may
/// name the user): `fixed`, `removable`, `network` (a mapped drive), `unc` (`\\server\share`),
/// `cdrom`, `ramdisk`, or `unknown`.
pub fn drive_kind(path: &Path) -> &'static str {
    let s = path.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    if s.starts_with(r"\\") || s.starts_with("UNC\\") {
        return "unc";
    }
    let mut chars = s.chars();
    let (Some(letter), Some(':')) = (chars.next(), chars.next()) else {
        return "unknown";
    };
    let root = to_wide(&format!("{letter}:\\"));
    // SAFETY: the string is NUL-terminated and outlives the call.
    match unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } {
        2 => "removable",
        3 => "fixed",
        4 => "network",
        5 => "cdrom",
        6 => "ramdisk",
        _ => "unknown",
    }
}

windows_core::link!("advapi32.dll" "system" fn GetNamedSecurityInfoW(name: PCWSTR, kind: u32, info: u32, owner: *mut *mut core::ffi::c_void, group: *mut *mut core::ffi::c_void, dacl: *mut *mut core::ffi::c_void, sacl: *mut *mut u8, descriptor: *mut *mut core::ffi::c_void) -> u32);
windows_core::link!("kernel32.dll" "system" fn LocalFree(memory: *mut core::ffi::c_void) -> *mut core::ffi::c_void);
const SE_FILE_OBJECT: u32 = 1;

/// The integrity label on the folder `dir` itself, in fixed words: `low`, `medium`, `high`,
/// `none` (no label, which counts as medium) or `unreadable`. Windows takes the files of a
/// folder labelled low for files from the internet: every open from it asks ("打开文件 -
/// 安全警告") or is refused ("Internet 安全设置阻止打开文件"), in File Explorer as in a fence
/// (GitHub #282, feedback #363). Asks the disk: not for the UI thread.
pub fn integrity_label(dir: &Path) -> &'static str {
    const LABEL_SECURITY_INFORMATION: u32 = 0x10;
    const SYSTEM_MANDATORY_LABEL_ACE_TYPE: u8 = 0x11;
    let name = to_wide(&dir.to_string_lossy());
    let (mut sacl, mut descriptor) = (std::ptr::null_mut::<u8>(), std::ptr::null_mut());
    // SAFETY: the name is a terminated string; Windows writes a pointer into the descriptor
    // it allocates, which is freed below.
    let error = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(name.as_ptr()),
            SE_FILE_OBJECT,
            LABEL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut sacl,
            &mut descriptor,
        )
    };
    if error != 0 {
        return "unreadable";
    }
    // SAFETY: `sacl` points into `descriptor` (or is null): an ACL header (8 bytes, the count
    // of its entries at offset 4), then the entries; a label entry is header (4 bytes: type,
    // flags, size), mask (4), then the SID: revision, count of sub-authorities, authority
    // (6 bytes), the sub-authorities (4 bytes each), the last of which is the level.
    unsafe {
        let mut label = "none";
        if !sacl.is_null() {
            let count = sacl.add(4).cast::<u16>().read_unaligned();
            let mut entry = sacl.add(8);
            for _ in 0..count {
                let size = entry.add(2).cast::<u16>().read_unaligned() as usize;
                if *entry == SYSTEM_MANDATORY_LABEL_ACE_TYPE && size >= 20 {
                    let sid = entry.add(8);
                    let last = (*sid.add(1) as usize).max(1) - 1;
                    label = match sid.add(8 + 4 * last).cast::<u32>().read_unaligned() {
                        0..0x2000 => "low",
                        0x2000..0x3000 => "medium",
                        _ => "high",
                    };
                }
                if size == 0 {
                    break;
                }
                entry = entry.add(size);
            }
        }
        LocalFree(descriptor);
        label
    }
}

/// What Windows makes of a file at an open that did not end in a program ([`open_facts`]),
/// as numbers and booleans for the log (feedback #363: Windows' box about the Internet
/// security settings; feedback #161: the kind's program).
pub struct OpenFacts {
    /// The security zone Windows counts the file to: 0 this computer, 1 local intranet,
    /// 2 trusted sites, 3 internet, 4 restricted sites; -1 when Windows did not say.
    pub zone: i32,
    /// Windows' setting 「启动应用程序和不安全文件」 as it applies to the file: 0 allow, 1 ask,
    /// 3 disable; -1 when Windows did not say. In zone 3 or 4, "ask" brings the security
    /// warning or SmartScreen and "disable" the box that the file cannot be opened, for
    /// programs and shortcuts, in File Explorer as in a fence.
    pub launch: i32,
    /// The file carries a `Zone.Identifier` stream (a download, or unpacked from one).
    /// Without one, a zone other than 0 comes from where the file is: a network place, or a
    /// low integrity label.
    pub marked: bool,
    /// The file's own integrity label is low ([`integrity_label`]).
    pub low_label: bool,
    /// The kind's verb has a command line (a program file and its arguments).
    pub command: bool,
    /// The program file of that command line is not there ([`kind_program_gone`]).
    pub program_gone: bool,
    /// The kind opens with an app of a package (a Store app).
    pub app: bool,
    /// The kind's verb is a handler object (`DelegateExecute`) and no command line.
    pub handler_object: bool,
}

/// [`OpenFacts`] of `path`; `kind_of` is the file whose kind decides the program (a
/// shortcut's target, else the file itself). Asks the disk, the registry and urlmon: for the
/// thread of the open, after it failed.
pub fn open_facts(path: &Path, kind_of: &Path) -> OpenFacts {
    type Create = unsafe extern "system" fn(
        *mut core::ffi::c_void,
        *mut *mut core::ffi::c_void,
        u32,
    ) -> HRESULT;
    type MapUrlToZone =
        unsafe extern "system" fn(*mut core::ffi::c_void, PCWSTR, *mut u32, u32) -> HRESULT;
    type ProcessUrlAction = unsafe extern "system" fn(
        *mut core::ffi::c_void,
        PCWSTR,
        u32,
        *mut u32,
        u32,
        *const u8,
        u32,
        u32,
        u32,
    ) -> HRESULT;
    type Release = unsafe extern "system" fn(*mut core::ffi::c_void) -> u32;
    // IInternetSecurityManager's methods after IUnknown's three: SetSecuritySite,
    // GetSecuritySite, MapUrlToZone, GetSecurityId, ProcessUrlAction.
    const RELEASE: usize = 2;
    const MAP_URL_TO_ZONE: usize = 5;
    const PROCESS_URL_ACTION: usize = 7;
    // "Launching applications and unsafe files"; no box of its own, the name is a file's.
    const URLACTION_SHELL_EXECUTE_HIGHRISK: u32 = 0x1806;
    const PUAF_NOUI_ISFILE: u32 = 0x1 | 0x2;
    let (mut zone, mut launch) = (-1, -1);
    let file = path_wide(path);
    let urlmon = to_wide("urlmon.dll");
    // SAFETY: a system library loaded by name from System32 (Windows' own open has loaded it
    // already) and its documented export; the manager's table has the methods of
    // IInternetSecurityManager in the order Windows fixes; the strings and the out values
    // outlive the calls, and the manager is released once.
    unsafe {
        let dll = LoadLibraryExW(
            PCWSTR(urlmon.as_ptr()),
            None,
            LOAD_LIBRARY_SEARCH_SYSTEM32 as u32,
        );
        let create = (!dll.0.is_null())
            .then(|| {
                GetProcAddress(
                    dll,
                    windows_core::PCSTR(c"CoInternetCreateSecurityManager".as_ptr().cast()),
                )
            })
            .flatten()
            .map(|p| std::mem::transmute::<unsafe extern "system" fn() -> isize, Create>(p));
        let mut manager = std::ptr::null_mut();
        if let Some(create) = create
            && create(std::ptr::null_mut(), &mut manager, 0).is_ok()
            && !manager.is_null()
        {
            let table = *(manager as *const *const usize);
            let map: MapUrlToZone = std::mem::transmute(*table.add(MAP_URL_TO_ZONE));
            let action: ProcessUrlAction = std::mem::transmute(*table.add(PROCESS_URL_ACTION));
            let release: Release = std::mem::transmute(*table.add(RELEASE));
            let mut z = 0u32;
            if map(manager, PCWSTR(file.as_ptr()), &mut z, 0).is_ok() {
                zone = z as i32;
            }
            let mut policy = 0u32;
            // S_OK allows, S_FALSE asks or refuses: the policy says which.
            if action(
                manager,
                PCWSTR(file.as_ptr()),
                URLACTION_SHELL_EXECUTE_HIGHRISK,
                &mut policy,
                size_of::<u32>() as u32,
                std::ptr::null(),
                0,
                PUAF_NOUI_ISFILE,
                0,
            )
            .is_ok()
            {
                launch = (policy & 0xF) as i32;
            }
            release(manager);
        }
    }

    let query = |what: ASSOCSTR| kind_string(kind_of, what);
    OpenFacts {
        zone,
        launch,
        marked: std::fs::metadata(format!("{}:Zone.Identifier", path.display())).is_ok(),
        low_label: integrity_label(path) == "low",
        command: query(ASSOCSTR_COMMAND).is_ok(),
        program_gone: kind_program_gone(kind_of),
        app: query(ASSOCSTR_PROGID).is_ok_and(|id| id.starts_with("AppX")),
        handler_object: query(ASSOCSTR_DELEGATEEXECUTE).is_ok(),
    }
}

/// Whether `path` carries Windows' mark of a downloaded file (its `Zone.Identifier` stream,
/// `folder_write::marked_as_download`). False without the stream and on a drive that has none
/// (FAT). An online-only file of a cloud folder is not fetched for it.
pub fn marked_as_download(path: &Path) -> bool {
    use std::io::Read;
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_OPEN_NO_RECALL: u32 = 0x0010_0000;
    let mut text = Vec::new();
    let read = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_NO_RECALL)
        .open(format!("{}:Zone.Identifier", path.display()))
        .and_then(|stream| stream.take(4096).read_to_end(&mut text));
    read.is_ok()
        && pecofence_core::folder_write::marked_as_download(&String::from_utf8_lossy(&text))
}

// Not in the generated bindings.
const ASSOCSTR_COMMAND: ASSOCSTR = 1;
const ASSOCSTR_EXECUTABLE: ASSOCSTR = 2;
const ASSOCSTR_DELEGATEEXECUTE: ASSOCSTR = 18;
const ASSOCSTR_PROGID: ASSOCSTR = 20;

/// One string of the registration that opens files of `path`'s kind (its default verb), as
/// Windows resolves it for this user: the user's pick first, then the classes. A namespace
/// item (This PC, the Recycle Bin) is no file and has no kind: asked for one, Windows answers
/// for the files without an extension.
fn kind_string(path: &Path, what: ASSOCSTR) -> Result<String> {
    const NO_ASSOCIATION: HRESULT = HRESULT(0x80070483_u32 as i32);
    if is_namespace_path(path) {
        return Err(NO_ASSOCIATION.into());
    }
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    let assoc = to_wide(&format!(".{ext}"));
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: COM calls on a live object; the string and the buffer outlive the calls, and
    // `len` is the buffer's length.
    unsafe {
        let qa = AssocCreate::<IQueryAssociations>(CLSID_QueryAssociations)?;
        qa.Init(ASSOCF::default(), PCWSTR(assoc.as_ptr()), None, None)
            .ok()?;
        qa.GetString(
            ASSOCF::default(),
            what,
            PCWSTR::null(),
            Some(PWSTR(buf.as_mut_ptr())),
            &mut len,
        )
        .ok()?;
    }
    Ok(crate::wide::from_wide(&buf))
}

/// Whether the program registered for files of `path`'s kind is gone: the kind has a command
/// line and Windows answers the question for its program file with "application not found"
/// (`CO_E_APPNOTFOUND`), as after an uninstall or an update into another folder that left the
/// registration behind. ShellExecute then ends in Windows' box 「找不到应用程序」; File
/// Explorer's own double-click brings Windows' "Open with" window instead (feedback #161).
/// COM must be initialized on the calling thread; reads the registry and asks the disk.
pub fn kind_program_gone(path: &Path) -> bool {
    const CO_E_APPNOTFOUND: HRESULT = HRESULT(0x800401F5_u32 as i32);
    kind_string(path, ASSOCSTR_EXECUTABLE).is_err_and(|e| e.code() == CO_E_APPNOTFOUND)
}

/// Where `path` is, as fixed words for the log (the path itself may name the user): its
/// [`drive_kind`], then `+system` on the Windows drive, `+cloud` in a OneDrive folder,
/// `+public` in the folders all accounts share (the Public Desktop: a change there asks
/// for an administrator), `+package` in a Store package's own folders, `+long` past 259
/// characters (`fixed+system+cloud`).
pub fn path_place(path: &Path) -> String {
    let text = path.to_string_lossy().to_lowercase();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let under = |var: &str| {
        std::env::var(var).is_ok_and(|dir| {
            let dir = dir.to_lowercase();
            !dir.is_empty() && text.starts_with(dir.trim_end_matches('\\'))
        })
    };
    let mut place = drive_kind(path).to_string();
    let system = std::env::var("SystemDrive").is_ok_and(|d| {
        let d = d.to_lowercase();
        d.len() == 2 && text.starts_with(&d)
    });
    for (tag, on) in [
        ("+system", system),
        (
            "+cloud",
            ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
                .iter()
                .any(|v| under(v)),
        ),
        ("+public", under("PUBLIC")),
        ("+package", text.contains(r"\appdata\local\packages\")),
        ("+long", text.chars().count() > 259),
    ] {
        if on {
            place.push_str(tag);
        }
    }
    place
}

/// True for the Recycle Bin's parsing name in any letter case (item keys are lower-cased).
pub fn is_recycle_bin_path(path: &Path) -> bool {
    path.to_string_lossy()
        .strip_prefix("::")
        .is_some_and(|clsid| clsid.eq_ignore_ascii_case(RECYCLE_BIN_CLSID))
}

/// The paths of a selection as handed to the shell (context menu, verbs, drag data). The
/// shell serves one parent folder at a time, and namespace items live under the desktop root
/// while files live under their folder: a selection holding both keeps only the files.
pub fn paths_for_shell(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mixed =
        paths.iter().any(|p| is_namespace_path(p)) && paths.iter().any(|p| !is_namespace_path(p));
    if !mixed {
        return paths;
    }
    paths
        .into_iter()
        .filter(|p| !is_namespace_path(p))
        .collect()
}

/// Reads `HKxx\key\name` as a DWORD; `None` when absent or not a DWORD.
pub(crate) fn reg_dword(root: HKEY, key: &str, name: &str) -> Option<u32> {
    let key = to_wide(key);
    let name = to_wide(name);
    let mut value: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the strings outlive the call; `value` is a live DWORD-sized out buffer.
    let status = unsafe {
        RegGetValueW(
            root,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_DWORD as u32,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    (status.0 == 0).then_some(value)
}

/// Whether Windows hides `clsid` from the desktop, the way Explorer decides it: a policy entry
/// wins, then the user's "Desktop icon settings" (HKCU, HKLM as fallback), then the Windows
/// default (only the Recycle Bin is shown out of the box).
fn desktop_icon_hidden_in_windows(clsid: &str, default_visible: bool) -> bool {
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        if reg_dword(root, NON_ENUM_POLICY_KEY, clsid).is_some_and(|v| v != 0) {
            return true;
        }
    }
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        if let Some(v) = reg_dword(root, DESKTOP_ICON_SETTINGS_KEY, clsid) {
            return v != 0;
        }
    }
    !default_visible
}

/// Whether `clsid` is registered in the desktop's namespace (HKCU or HKLM).
fn in_desktop_namespace(clsid: &str) -> bool {
    let path = to_wide(&format!(r"{DESKTOP_NAMESPACE_KEY}\{clsid}"));
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .any(|root| {
            let mut key = HKEY::default();
            // SAFETY: the string outlives the call; `key` is a local out-pointer, closed below.
            unsafe {
                let status = RegOpenKeyExW(
                    root,
                    PCWSTR(path.as_ptr()),
                    None,
                    ACCESS_MASK(KEY_QUERY_VALUE as u32),
                    &mut key,
                );
                if status.0 != 0 {
                    return false;
                }
                let _ = RegCloseKey(key);
            }
            true
        })
}

/// The Recycle Bin is asked again (see `recycle_bin_has_items`) only after this (a folder
/// change, the shell's notice) or ten minutes after the last answer. A worker that rests
/// after its first ask in a row asks at once; one that rests after more of them goes on
/// resting (`rest_ends`).
pub fn recycle_bin_changed() {
    RECYCLE_BIN_STALE.store(true, Ordering::Relaxed);
    wake_recycle_bin_worker();
}

/// PecoFence itself changed the Recycle Bin (清空回收站; a delete: `recycle_bin_took_items`),
/// or the user asks for its state (the bin's menu, F5): the bin is asked at once, also while
/// the worker rests. An undo that Windows runs comes as a notice: a bin that such an undo
/// can empty is counted in a millisecond, so its rests are over in a moment. With the rest of up to a minute that
/// follows a slow count, the icon and 「清空回收站」 of a bin of 20,000 files stayed "full"
/// for half a minute after the bin was emptied from PecoFence's own menu.
pub fn recycle_bin_changed_by_us() {
    RECYCLE_BIN_NOW.store(true, Ordering::Relaxed);
    RECYCLE_BIN_STALE.store(true, Ordering::Relaxed);
    wake_recycle_bin_worker();
    start_recycle_bin_worker();
}

/// PecoFence put items into the Recycle Bin (a delete, an undo of new items). A bin known as
/// empty is asked at once; one that holds items already stays "full" whatever was added, and
/// is not counted for it (2 s with 20,000 items, after every delete).
pub fn recycle_bin_took_items() {
    if RECYCLE_BIN_FULL.load(Ordering::Relaxed) {
        recycle_bin_changed();
    } else {
        recycle_bin_changed_by_us();
    }
}

/// Lets a resting worker look at what it waits on again. The lock is taken so that a worker
/// about to wait cannot miss the wake.
fn wake_recycle_bin_worker() {
    drop(RECYCLE_BIN_WAKE.0.lock().unwrap_or_else(|e| e.into_inner()));
    RECYCLE_BIN_WAKE.1.notify_all();
}

/// Starts the worker unless one is asking or resting.
fn start_recycle_bin_worker() {
    if !RECYCLE_BIN_ASKING.swap(true, Ordering::AcqRel) {
        let spawned = std::thread::Builder::new()
            .name("recycle bin".into())
            .spawn(ask_recycle_bin);
        if spawned.is_err() {
            RECYCLE_BIN_ASKING.store(false, Ordering::Release);
        }
    }
}

/// Where the Recycle Bin worker posts `message` (wparam 1) when its answer changed: `hwnd`
/// should list the desktop items again.
pub fn notify_recycle_bin_changes(hwnd: HWND, message: u32) {
    let _ = RECYCLE_BIN_NOTIFY.set((hwnd.0 as usize, message));
}

static RECYCLE_BIN_STALE: AtomicBool = AtomicBool::new(true);
static RECYCLE_BIN_FULL: AtomicBool = AtomicBool::new(false);
static RECYCLE_BIN_ASKING: AtomicBool = AtomicBool::new(false);
static RECYCLE_BIN_ASKED: std::sync::Mutex<Option<std::time::Instant>> =
    std::sync::Mutex::new(None);
static RECYCLE_BIN_NOTIFY: std::sync::OnceLock<(usize, u32)> = std::sync::OnceLock::new();
/// What a resting worker waits on (`wake_recycle_bin_worker`).
static RECYCLE_BIN_WAKE: (std::sync::Mutex<()>, std::sync::Condvar) =
    (std::sync::Mutex::new(()), std::sync::Condvar::new());
/// `recycle_bin_changed_by_us`: ask at once.
static RECYCLE_BIN_NOW: AtomicBool = AtomicBool::new(false);
/// Asks answered so far (wraps), for `recycle_bin_has_items_now`.
static RECYCLE_BIN_ANSWERS: AtomicU32 = AtomicU32::new(0);
/// How often the Recycle Bin was asked and how long that took in all (microseconds), since
/// `take_recycle_bin_asks`.
static RECYCLE_BIN_ASKS: AtomicU32 = AtomicU32::new(0);
static RECYCLE_BIN_ASK_US: AtomicU64 = AtomicU64::new(0);

/// How often the Recycle Bin was asked since the last call, and how long the asks took in all
/// (for the App's busy line).
pub fn take_recycle_bin_asks() -> (u32, std::time::Duration) {
    (
        RECYCLE_BIN_ASKS.swap(0, Ordering::Relaxed),
        std::time::Duration::from_micros(RECYCLE_BIN_ASK_US.swap(0, Ordering::Relaxed)),
    )
}

/// How long the worker rests after an ask that took `took` before it asks again: 20 times as
/// long, twice that for each ask in a row after the first that brought the answer of the one
/// before (`unchanged` counts them all, up to 160 times), a minute at most. GitHub #270: on
/// one machine a shell notice came every 0.6 s, each one had the bin asked again, and
/// counting its items (0.17 s for 2,000 of them) kept a quarter of a core busy all day.
/// With the rest such notices cost under 2 % of a core in the first minute and under 1 %
/// from then on; a bin that answers in a millisecond is asked again 20 ms later.
fn rest_after_ask(took: std::time::Duration, unchanged: u32) -> std::time::Duration {
    (took * (20 << unchanged.saturating_sub(1).min(3))).min(std::time::Duration::from_secs(60))
}

/// Whether the worker's rest is over before its time. `now`: PecoFence's own change, always.
/// A notice (`stale`): after an ask whose answer changed and after the first unchanged one
/// (the first notice after a quiet time is not followed by a rest that a second one has to
/// wait out). Notices that keep coming and change nothing wait from the second unchanged
/// ask on.
fn rest_ends(now: bool, stale: bool, unchanged: u32) -> bool {
    now || (stale && unchanged <= 1)
}

/// Whether the Recycle Bin holds anything (decides between the full and empty icon), as last
/// known. Asking touches every fixed drive (a sleeping one wakes, which can take seconds) and
/// counts every item in the bin (seconds when it holds tens of thousands), so a worker asks:
/// after `recycle_bin_changed`, or ten minutes after the last answer, this starts it and
/// returns the last answer; a different answer is posted as `notify_recycle_bin_changes` says.
/// The worker rests after each ask (`rest_after_ask`); a change that comes in meanwhile is
/// asked about when the rest is over.
pub fn recycle_bin_has_items() -> bool {
    let due = RECYCLE_BIN_STALE.load(Ordering::Relaxed)
        || RECYCLE_BIN_ASKED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(600));
    if due {
        start_recycle_bin_worker();
    }
    RECYCLE_BIN_FULL.load(Ordering::Relaxed)
}

/// Asks the Recycle Bin afresh, also while the worker rests, and waits up to `wait` for the
/// answer; `None` when it takes longer (a bin with tens of thousands of items). A different
/// answer is posted as usual.
pub fn recycle_bin_has_items_now(wait: std::time::Duration) -> Option<bool> {
    let answers = RECYCLE_BIN_ANSWERS.load(Ordering::Acquire);
    recycle_bin_changed_by_us();
    let started = std::time::Instant::now();
    while started.elapsed() < wait {
        // An ask that began after this call has answered (one that was under way leaves the
        // bin stale, and the worker asks again at once).
        if RECYCLE_BIN_ANSWERS.load(Ordering::Acquire) != answers
            && !RECYCLE_BIN_STALE.load(Ordering::Relaxed)
        {
            return Some(RECYCLE_BIN_FULL.load(Ordering::Relaxed));
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    None
}

/// Empties the Recycle Bin of every drive, with Windows' own confirmation, progress and sound.
/// Blocks until it is done: call it off the UI thread.
pub fn empty_recycle_bin(owner: Option<HWND>) -> Result<bool> {
    // Windows loads the copy hooks of other programs for it (measured with a folder in the
    // bin): in `pecofence.exe` the helper does it.
    if let Some(done) = files_outside("empty", &[], "", false, false, owner) {
        return done.result;
    }
    // SAFETY: plain FFI call; no root path means every drive.
    unsafe { SHEmptyRecycleBinW(owner, PCWSTR::null(), 0) }.ok()?;
    Ok(true)
}

/// The worker behind `recycle_bin_has_items`: asks, rests, and asks again until no change
/// came in meanwhile. A different answer is posted right after its ask.
fn ask_recycle_bin() {
    let _com = crate::com::MtaGuard::init();
    // Asks in a row that brought the answer of the one before.
    let mut unchanged = 0u32;
    loop {
        RECYCLE_BIN_STALE.store(false, Ordering::Relaxed);
        RECYCLE_BIN_NOW.store(false, Ordering::Relaxed);
        let started = std::time::Instant::now();
        *RECYCLE_BIN_ASKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(started);
        let before = RECYCLE_BIN_FULL.load(Ordering::Relaxed);
        let answer = query_recycle_bin();
        let took = started.elapsed();
        RECYCLE_BIN_ASKS.fetch_add(1, Ordering::Relaxed);
        RECYCLE_BIN_ASK_US.fetch_add(took.as_micros() as u64, Ordering::Relaxed);
        if let Some(full) = answer {
            RECYCLE_BIN_FULL.store(full, Ordering::Relaxed);
            if full != before
                && let Some(&(hwnd, message)) = RECYCLE_BIN_NOTIFY.get()
            {
                // SAFETY: plain FFI call; a window that is gone just drops the message.
                unsafe {
                    let _ = PostMessageW(Some(HWND(hwnd as *mut _)), message, WPARAM(1), LPARAM(0));
                }
            }
        }
        RECYCLE_BIN_ANSWERS.fetch_add(1, Ordering::AcqRel);
        unchanged = if answer.is_some_and(|full| full != before) {
            0
        } else {
            unchanged + 1
        };
        let rest = rest_after_ask(took, unchanged);
        tracing::debug!(
            ?answer,
            before,
            unchanged,
            took_ms = took.as_secs_f32() * 1000.0,
            rest_ms = rest.as_millis() as u64,
            "recycle bin asked; the worker rests before it asks again"
        );
        let rested = std::time::Instant::now();
        let over = || {
            rest_ends(
                RECYCLE_BIN_NOW.load(Ordering::Relaxed),
                RECYCLE_BIN_STALE.load(Ordering::Relaxed),
                unchanged,
            )
        };
        let guard = RECYCLE_BIN_WAKE.0.lock().unwrap_or_else(|e| e.into_inner());
        drop(
            RECYCLE_BIN_WAKE
                .1
                .wait_timeout_while(guard, rest, |_| !over())
                .unwrap_or_else(|e| e.into_inner()),
        );
        if rested.elapsed() + std::time::Duration::from_millis(50) < rest {
            tracing::debug!(
                rest_ms = rest.as_millis() as u64,
                rested_ms = rested.elapsed().as_millis() as u64,
                own_change = RECYCLE_BIN_NOW.load(Ordering::Relaxed),
                unchanged,
                "recycle bin: the worker's rest ended early (PecoFence's own change, or a notice after the first ask in a row)"
            );
        }
        RECYCLE_BIN_ASKING.store(false, Ordering::Release);
        // A change that came in while asking or resting: ask again, unless a new worker took
        // over.
        if !RECYCLE_BIN_STALE.load(Ordering::Relaxed)
            || RECYCLE_BIN_ASKING.swap(true, Ordering::AcqRel)
        {
            break;
        }
    }
}

/// Whether the user's own folder in the Recycle Bin of the drive `root` ("C:\") holds a deleted
/// file: the record of one (`$I…`, first by name) with the file itself (`$R…`) beside it.
/// False says nothing (no such folder, a drive without folders per user): Windows is asked.
fn bin_folder_holds_a_file(root: &str, sid: &str) -> bool {
    let bin = Path::new(root).join("$Recycle.Bin").join(sid);
    let Ok(entries) = std::fs::read_dir(&bin) else {
        return false;
    };
    let file_of = |record: std::fs::DirEntry| {
        let name = record.file_name();
        Some(bin.join(format!("$R{}", name.to_str()?.strip_prefix("$I")?)))
    };
    (entries.flatten().take(32).filter_map(file_of)).any(|file| file.symlink_metadata().is_ok())
}

/// Whether any fixed drive's Recycle Bin holds anything; `None` when no drive answered (the
/// last answer then stays rather than flipping to "empty"). Each fixed drive is asked on its
/// own: the all-drives form fails as a whole when one volume (card reader without media,
/// offline mapped drive) cannot answer. Windows counts every item for its answer (8 to 13 s
/// with 100,000 files, GitHub #355), so a look into the bin's folder comes first: one deleted
/// file in it is enough.
fn query_recycle_bin() -> Option<bool> {
    let sid = crate::process::user_sid();
    // SAFETY: no arguments; returns a bitmask.
    let drives = unsafe { GetLogicalDrives() };
    let mut answered = false;
    let mut full = false;
    for i in 0..26u32 {
        if drives & (1 << i) == 0 {
            continue;
        }
        let drive = format!("{}:\\", (b'A' + i as u8) as char);
        let root = to_wide(&drive);
        // SAFETY: the string is NUL-terminated and outlives the call.
        if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != DRIVE_FIXED as u32 {
            continue;
        }
        if (sid.as_deref()).is_some_and(|sid| bin_folder_holds_a_file(&drive, sid)) {
            return Some(true);
        }
        let mut info = SHQUERYRBINFO {
            cbSize: size_of::<SHQUERYRBINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` is a live struct with `cbSize` set; `root` is a NUL-terminated path.
        if unsafe { SHQueryRecycleBinW(PCWSTR(root.as_ptr()), &mut info) }.is_ok() {
            answered = true;
            if info.i64NumItems > 0 {
                full = true;
                break;
            }
        }
    }
    answered.then_some(full)
}

/// The special desktop items the user has enabled in Windows (Recycle Bin, This PC, ...), as
/// entries whose `path` is the shell parsing name. Hiding the real desktop icons hides these
/// too, so the inbox fence shows them instead. The Recycle Bin's `mtime` encodes whether it
/// holds anything, so its icon is re-read when the state flips. Display names are fixed for
/// the session (they follow the Windows display language), so the shell is asked only once.
pub fn enumerate_special_desktop_items() -> Vec<DesktopEntry> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static NAMES: OnceLock<Mutex<HashMap<&'static str, String>>> = OnceLock::new();
    let names = NAMES.get_or_init(Default::default);
    let cached_name = |clsid: &str| {
        names
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(clsid)
            .cloned()
    };
    let mut out = Vec::new();
    for (clsid, default_visible) in SPECIAL_DESKTOP_ITEMS {
        if desktop_icon_hidden_in_windows(clsid, default_visible)
            || (clsid == SPOTLIGHT_CLSID && !in_desktop_namespace(clsid))
        {
            continue;
        }
        let path = PathBuf::from(format!("::{clsid}"));
        let name = cached_name(clsid).or_else(|| {
            let name = display_name(&path)?;
            names
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(clsid, name.clone());
            Some(name)
        });
        // The shell cannot resolve the item (feature removed on this edition): skip it.
        let Some(file_name) = name else {
            continue;
        };
        let mtime = if clsid == RECYCLE_BIN_CLSID && recycle_bin_has_items() {
            1
        } else {
            0
        };
        out.push(DesktopEntry {
            path,
            file_name,
            origin: EntryOrigin::Namespace,
            is_folder: false,
            attributes: 0,
            mtime,
            size: 0,
            created: 0,
        });
    }
    out
}

/// Lists one folder the same way the desktop is listed (folder portals).
pub fn enumerate_folder(dir: &Path) -> Vec<DesktopEntry> {
    let mut out = Vec::new();
    enumerate_dir_into(dir, EntryOrigin::UserDesktop, &mut out);
    out
}

/// False when `dir` could not be read in full.
fn enumerate_dir_into(dir: &Path, origin: EntryOrigin, out: &mut Vec<DesktopEntry>) -> bool {
    let shown = PlaceholdersShown::in_cloud_folder(dir);
    let Ok(rd) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut complete = true;
    for entry in rd {
        let Ok(entry) = entry else {
            return false;
        };
        let Ok(meta) = entry.metadata() else {
            complete = false;
            continue;
        };
        // A symbolic link in a cloud folder is no file of the cloud folder's.
        let attrs = match &shown {
            Some(_) if !meta.file_type().is_symlink() => {
                PlaceholdersShown::noted(meta.file_attributes())
            }
            _ => meta.file_attributes(),
        };
        if attrs & (FILE_ATTRIBUTE_HIDDEN as u32 | FILE_ATTRIBUTE_SYSTEM as u32) != 0 {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        if file_name.eq_ignore_ascii_case("desktop.ini") {
            continue;
        }
        out.push(DesktopEntry {
            path: entry.path(),
            file_name,
            origin,
            is_folder: meta.is_dir(),
            attributes: attrs,
            mtime: filetime_to_unix(meta.last_write_time()),
            size: meta.file_size(),
            created: filetime_to_unix(meta.creation_time()),
        });
    }
    complete
}

/// Reads one entry (for watcher events). `None` if it vanished or is hidden/system.
pub fn stat_entry(path: &Path, origin: EntryOrigin) -> Option<DesktopEntry> {
    let shown = path.parent().and_then(PlaceholdersShown::in_cloud_folder);
    let meta = std::fs::metadata(path).ok()?;
    let attrs = match shown {
        Some(_) => PlaceholdersShown::noted(meta.file_attributes()),
        None => meta.file_attributes(),
    };
    if attrs & (FILE_ATTRIBUTE_HIDDEN as u32 | FILE_ATTRIBUTE_SYSTEM as u32) != 0 {
        return None;
    }
    let file_name = path.file_name()?.to_string_lossy().to_string();
    if file_name.eq_ignore_ascii_case("desktop.ini") {
        return None;
    }
    Some(DesktopEntry {
        path: path.to_path_buf(),
        file_name,
        origin,
        is_folder: meta.is_dir(),
        attributes: attrs,
        mtime: filetime_to_unix(meta.last_write_time()),
        size: meta.file_size(),
        created: filetime_to_unix(meta.creation_time()),
    })
}

fn path_wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn shell_item(path: &Path) -> Result<IShellItem> {
    let w = path_wide(path);
    // SAFETY: string outlives the call.
    unsafe { SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None) }
}

/// Explorer-style editing name: no `.lnk`, respects the "hide extensions" setting.
pub fn display_name(path: &Path) -> Option<String> {
    let item = shell_item(path).ok()?;
    // SAFETY: COM call on a live item.
    let name = unsafe { item.GetDisplayName(SIGDN_PARENTRELATIVEEDITING) }.ok()?;
    let s = take_string(name);
    (!s.is_empty()).then_some(s)
}

/// The name Explorer's title bar shows for `path`: "Local Disk (C:)" for a drive's root.
pub fn normal_display_name(path: &Path) -> Option<String> {
    let item = shell_item(path).ok()?;
    // SAFETY: COM call on a live item.
    let name = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok()?;
    let s = take_string(name);
    (!s.is_empty()).then_some(s)
}

/// [`display_name`] of every item the shell lists in `dir`, keyed by lowercase file name. One
/// bind of the folder instead of a parse of each full path (several ms per item on OneDrive).
pub fn display_names_in(dir: &Path) -> std::collections::HashMap<String, String> {
    let mut names = std::collections::HashMap::new();
    let Ok(folder) = shell_item(dir) else {
        return names;
    };
    // SAFETY: COM calls on live interfaces; every returned string is freed by `take_string`.
    unsafe {
        let items: Result<IEnumShellItems> = folder.BindToHandler(None, &BHID_EnumItems);
        let Ok(items) = items else {
            return names;
        };
        loop {
            let mut item: Option<IShellItem> = None;
            if items.Next(1, &mut item, None) != S_OK {
                break;
            }
            let Some(item) = item else { break };
            let file = item
                .GetDisplayName(SIGDN_PARENTRELATIVEPARSING)
                .map(take_string);
            let edit = item
                .GetDisplayName(SIGDN_PARENTRELATIVEEDITING)
                .map(take_string);
            if let (Ok(file), Ok(edit)) = (file, edit)
                && !file.is_empty()
                && !edit.is_empty()
            {
                names.insert(file.to_lowercase(), edit);
            }
        }
    }
    names
}

/// Opaque BGRA (premultiplied) image returned by the icon/thumbnail extractor.
#[derive(Clone, Debug)]
pub struct ShellImage {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// Gets the item's icon (or thumbnail, for media files) at `size_px`, premultiplied BGRA.
///
/// Uses `IShellItemImageFactory::GetImage`, the same source Explorer uses, so custom icons,
/// shortcut targets and image thumbnails all behave like the real desktop.
pub fn shell_image(path: &Path, size_px: u32, icon_only: bool) -> Result<ShellImage> {
    // Internet shortcuts first: the shell's own handler hands back the generic globe whenever
    // the `IconFile` .ico has no image at (or above) the requested size — Steam's 32 px icons
    // at 64 / 96 px, typically — while Explorer shows the icon scaled up. Reading the .url and
    // extracting the icon ourselves matches Explorer; anything odd falls through to the shell.
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("url"))
        && let Some(img) = url_icon(path, size_px)
    {
        return Ok(img);
    }
    let item = shell_item(path)?;
    let factory: IShellItemImageFactory = item.cast()?;
    let mut flags = SIIGBF_BIGGERSIZEOK as u32;
    if icon_only {
        flags |= SIIGBF_ICONONLY as u32;
    }
    // SAFETY: COM/GDI/WIC calls; the HBITMAP is deleted after conversion.
    unsafe {
        let hbitmap = factory.GetImage(
            SIZE {
                cx: size_px as i32,
                cy: size_px as i32,
            },
            flags as i32,
        )?;
        let result = hbitmap_to_bgra(hbitmap, size_px);
        let _ = DeleteObject(HGDIOBJ(hbitmap.0));
        result
    }
}

/// True while another program has the file open for writing, or open without letting others
/// read it: a copy or an unpacker still writing it, a virus scanner checking a new program. The
/// shell then cannot read the icon out of the file and hands back the generic one as if it were
/// the file's own. The check opens the file for an instant, for reading, sharing reading and
/// deleting but not writing, so that a writer shows. A cloud file that is only online is not
/// opened and counts as free: Windows downloads such a file as soon as it is opened for reading
/// (feedback #226: a folder fence downloaded every online-only program and shortcut of a cloud
/// folder for its icon, which File Explorer does not).
pub fn file_busy(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    if file_attributes(path) & ATTRS_NOT_HERE != 0 {
        return false;
    }
    const FILE_SHARE_READ: u32 = 0x1;
    const FILE_SHARE_DELETE: u32 = 0x4;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .open(path)
        .is_err_and(|e| e.raw_os_error() == Some(ERROR_SHARING_VIOLATION))
}

/// What Explorer shows for each file of a type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilePicture {
    /// The icon of the type, the same for every file.
    TypeIcon,
    /// An icon of its own: from an icon handler, or from the file itself (a DefaultIcon of
    /// `%1`, as for programs).
    OwnIcon,
    /// A thumbnail of the file, from a thumbnail handler (IThumbnailProvider or IExtractImage)
    /// such as a PDF reader's.
    Thumbnail,
}

/// [`FilePicture`] of the files of type `ext` (`.pdf`), from what the shell has registered for
/// it, found through the file association as Explorer finds it (the ProgID,
/// `SystemFileAssociations`, the perceived type).
pub fn file_picture(ext: &str) -> FilePicture {
    let assoc = to_wide(ext);
    // One association object for the four questions: AssocQueryString would look the type up
    // again for each of them (about three times as long).
    // SAFETY: COM calls on a live object; the string outlives the call.
    let qa = unsafe {
        AssocCreate::<IQueryAssociations>(CLSID_QueryAssociations)
            .ok()
            .filter(|qa| {
                qa.Init(ASSOCF::default(), PCWSTR(assoc.as_ptr()), None, None)
                    .is_ok()
            })
    };
    let Some(qa) = qa else {
        return FilePicture::TypeIcon;
    };
    let query = |what: ASSOCSTR, extra: Option<&str>| {
        let extra = extra.map(to_wide);
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        // SAFETY: NUL-terminated input outlives the call; `len` is the buffer's length.
        let hr = unsafe {
            qa.GetString(
                ASSOCF::default(),
                what,
                extra
                    .as_ref()
                    .map_or(PCWSTR::null(), |e| PCWSTR(e.as_ptr())),
                Some(PWSTR(buf.as_mut_ptr())),
                &mut len,
            )
        };
        hr.is_ok().then(|| crate::wide::from_wide(&buf))
    };
    let handler = |name: &str| query(ASSOCSTR_SHELLEXTENSION, Some(name)).is_some();
    // IThumbnailProvider, IExtractImage.
    if handler("{e357fccd-a995-4576-b01f-234630154e96}")
        || handler("{BB2E617C-0920-11d1-9A0B-00C04FC2D6C1}")
    {
        FilePicture::Thumbnail
    } else if handler("IconHandler")
        || query(ASSOCSTR_DEFAULTICON, None).is_some_and(|icon| icon.contains("%1"))
    {
        FilePicture::OwnIcon
    } else {
        FilePicture::TypeIcon
    }
}

/// Converts the shell bitmap to premultiplied BGRA, minifying it to fit `max_px` on its long
/// side with WIC's Fant filter when the shell handed back a bigger image (`SIIGBF_BIGGERSIZEOK`
/// returns the 256 px jumbo icon / thumbnail for 64 and 96 px requests). Explorer downsamples
/// the jumbo list the same way; drawing the 256 px bitmap into a 96 px box with a 2x2 linear
/// tap would alias and shimmer instead. Exact-size returns are left untouched.
/// `IconFile=` / `IconIndex=` of an Internet shortcut, when the file names an icon.
fn url_icon_source(path: &Path) -> Option<(PathBuf, i32)> {
    let text = url_file_text(path)?;
    let mut file = None;
    let mut index = 0;
    for line in text.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("IconFile=") {
            let v = v.trim();
            if !v.is_empty() {
                file = Some(PathBuf::from(v));
            }
        } else if let Some(v) = line.strip_prefix("IconIndex=") {
            index = v.trim().parse().unwrap_or(0);
        }
    }
    file.map(|f| (f, index))
}

/// The text of an Internet shortcut (`.url`).
fn url_file_text(path: &Path) -> Option<String> {
    Some(url_text(std::fs::read(path).ok()?, CP_ACP as u32))
}

/// The text of a `.url` file's bytes; `ansi` is the code page of bytes that are not UTF-8.
fn url_text(bytes: Vec<u8>, ansi: u32) -> String {
    // .url files are ANSI or UTF-8 in practice; a UTF-16 one starts with a BOM.
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        match String::from_utf8(bytes) {
            Ok(text) => text,
            // Not UTF-8: the system ANSI code page (GBK on a Chinese Windows), as Windows
            // itself reads the file.
            Err(e) => crate::wide::from_code_page(e.as_bytes(), ansi),
        }
    }
}

/// The icon of an Internet shortcut at `size_px`, extracted from its `IconFile`. None when the
/// .url names no icon, the icon file is gone or extraction fails.
fn url_icon(path: &Path, size_px: u32) -> Option<ShellImage> {
    let (file, index) = url_icon_source(path)?;
    icon_file_image(&file, index, size_px)
}

/// The Recycle Bin's `full` or empty icon at `size_px` (see `recycle_bin_icon_source`); None
/// when neither DefaultIcon key names one that can be extracted (`shell_image` then).
pub fn recycle_bin_image(full: bool, size_px: u32) -> Option<ShellImage> {
    let (file, index) = recycle_bin_icon_source(full)?;
    icon_file_image(&file, index, size_px)
}

/// The Recycle Bin's full or empty icon (`file`, `index`) from the `full` / `empty` entries of
/// its DefaultIcon key, the user's own (Desktop icon settings) before the Windows default. The
/// shell's extraction reads the key's default value instead, which Explorer switches only some
/// time after the bin filled or emptied: asked right after a file was recycled it still hands
/// back the empty bin, and that image would stay cached as the full one.
fn recycle_bin_icon_source(full: bool) -> Option<(PathBuf, i32)> {
    let name = if full { "full" } else { "empty" };
    [
        (
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID",
        ),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Classes\CLSID"),
    ]
    .into_iter()
    .find_map(|(root, clsids)| {
        let key = format!(r"{clsids}\{RECYCLE_BIN_CLSID}\DefaultIcon");
        let location = reg_string(root, &key, name)?;
        let (file, index) = location.rsplit_once(',').unwrap_or((&location, "0"));
        Some((
            PathBuf::from(file.trim().trim_matches('"')),
            index.trim().parse().ok()?,
        ))
    })
}

/// Reads `HKxx\key\name` as a string, environment variables expanded; `None` when absent or
/// empty.
fn reg_string(root: HKEY, key: &str, name: &str) -> Option<String> {
    const RRF_RT_REG_SZ: u32 = 0x02;
    let key = to_wide(key);
    let name = to_wide(name);
    let mut buf = [0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: the strings outlive the call; `buf` is a live out buffer of `size` bytes.
    let status = unsafe {
        RegGetValueW(
            root,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.0 != 0 {
        return None;
    }
    // `size` can be that of the unexpanded value, shorter than the expanded one when a
    // variable stands for a longer path: the string ends at the first NUL of the zeroed buffer.
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..len]);
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// When a file was last written, when it last changed on disk and when it was created
/// (`FILETIME` units). No one of them tells alone that a file was replaced: an installer gives
/// a new program file the day it was built as its written time (the changed time is then the
/// moment of the installation), a copy takes the written and the changed time of the file it
/// was copied from (the created time is then the moment of the copy, unless a file of that
/// name was there or went less than 15 seconds before).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    pub written: i64,
    pub changed: i64,
    pub created: i64,
}

impl FileStamp {
    /// The latest of the three times.
    pub fn latest(&self) -> i64 {
        self.written.max(self.changed).max(self.created)
    }
}

/// `FILE_BASIC_INFO` (winbase.h).
#[repr(C)]
#[derive(Default)]
struct FileBasicInfo {
    creation: i64,
    last_access: i64,
    last_write: i64,
    change: i64,
    attributes: u32,
}

windows_core::link!("kernel32.dll" "system" fn GetFileInformationByHandleEx(file: HANDLE, class: i32, info: *mut core::ffi::c_void, size: u32) -> windows_core::BOOL);

/// The time now in `FILETIME` units (100 ns since 1601), to compare with a [`FileStamp`].
pub fn filetime_now() -> i64 {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    (unix.as_secs() as i64 + 11_644_473_600) * 10_000_000 + i64::from(unix.subsec_nanos() / 100)
}

/// The [`FileStamp`] of `path`; None when the file cannot be opened.
pub fn file_stamp(path: &Path) -> Option<FileStamp> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    const FILE_READ_ATTRIBUTES: u32 = 0x80;
    const SHARE_ALL: u32 = 0x7;
    const FILE_BASIC_INFO_CLASS: i32 = 0;
    let file = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(SHARE_ALL)
        .open(path)
        .ok()?;
    let mut info = FileBasicInfo::default();
    // SAFETY: `info` is a live out-struct of the size given; the handle is open.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            FILE_BASIC_INFO_CLASS,
            (&raw mut info).cast(),
            size_of::<FileBasicInfo>() as u32,
        )
    };
    ok.as_bool().then_some(FileStamp {
        written: info.last_write,
        changed: info.change,
        created: info.creation,
    })
}

/// The file an item's own icon is read out of: for a shortcut the icon file it names, else its
/// target; for a program or an icon file the file itself; for an Internet shortcut its
/// `IconFile`. With the file's [`FileStamp`] as it is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconSource {
    pub file: PathBuf,
    pub index: i32,
    pub stamp: FileStamp,
}

/// The [`IconSource`] of `path`. None for any other kind of file, for a shortcut that is not
/// on this disk (reading it would fetch it), and unless the icon file is a program, a library
/// or an icon file that is on a local fixed drive: asking after a file on a share can keep the
/// caller waiting, and a shortcut to a document shows the picture of the document's type.
pub fn icon_source(path: &Path) -> Option<IconSource> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    let (file, index) = match ext.as_str() {
        "exe" | "ico" | "scr" => (path.to_path_buf(), 0),
        "url" => url_icon_source(path)?,
        "lnk" => {
            if file_attributes(path) & ATTRS_RECALL != 0 {
                return None;
            }
            let link = load_shortcut(path)?;
            let mut buf = [0u16; 1024];
            let mut index = 0i32;
            // SAFETY: the buffer is sized and NUL-terminated.
            let named = unsafe {
                link.GetIconLocation(PWSTR(buf.as_mut_ptr()), buf.len() as i32, &mut index)
            }
            .is_ok()
            .then(|| expand_env(&crate::wide::from_wide(&buf)))
            .filter(|file| !file.trim().is_empty());
            match named {
                Some(file) => (PathBuf::from(file), index),
                None => (PathBuf::from(shortcut_path(&link, 0)?), 0),
            }
        }
        _ => return None,
    };
    let holds_icons = file.extension().is_some_and(|e| {
        ["exe", "dll", "ico", "icl", "scr", "cpl"]
            .iter()
            .any(|kind| e.eq_ignore_ascii_case(kind))
    });
    if !holds_icons || !file.is_absolute() || !is_on_fixed_drive(&file) {
        return None;
    }
    // A cloud file that is not on this disk: reading its icon would fetch it.
    if file_attributes(&file) & ATTRS_NOT_HERE != 0 {
        return None;
    }
    let stamp = file_stamp(&file)?;
    Some(IconSource { file, index, stamp })
}

/// Whether the user has picked a program for files of `path`'s kind in Windows (「始终」 in its
/// "Open with" window, or 默认应用 in Settings); `None` for a path without an extension. For
/// the log of an open: Windows opens a kind with the program the user picked. Without a pick
/// it asks in its "Open with" window when no program or more than one can open the kind, and
/// with one it asks once more after another program has announced itself for the kind, until
/// the window is answered (feedback #296; File Explorer gets the same window).
pub fn kind_has_user_choice(path: &Path) -> Option<bool> {
    let ext = path.extension()?.to_string_lossy().to_string();
    let kind = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.{ext}");
    // Newer builds of Windows 11 keep the pick in a second key as well, `UserChoiceLatest`, with
    // its ProgId one key further down (feedback #338, build 26300: Word opened a kind whose
    // `UserChoice` was empty).
    let picked = |key: &str| reg_string(HKEY_CURRENT_USER, &format!(r"{kind}\{key}"), "ProgId");
    Some(picked("UserChoice").is_some() || picked(r"UserChoiceLatest\ProgId").is_some())
}

/// The program Windows starts for files of `path`'s kind, for the log of an open: the file name
/// of its executable in lower case (`winword.exe`) when that is 1 to 40 ASCII letters, digits,
/// `.`, `_`, `-` and `+`; `other` for any other name, `itself` for a program or a batch file,
/// `none` when Windows has no program for the kind, when several can open it and the user
/// picked none (Windows then asks in its "Open with" window) or when `path` has no extension.
/// Windows picks it, by the user's pick first and the kind's class next; a kind that goes to a
/// program that cannot read it (feedback #338: Google Docs pointer files, `.gdoc`, went to
/// Word) shows here. Read from the registry: no shell extension is loaded for it.
pub fn log_program(path: &Path) -> String {
    // Not in the generated bindings.
    const ASSOCSTR_EXECUTABLE: ASSOCSTR = 2;
    const ASSOCF_INIT_IGNOREUNKNOWN: ASSOCF = ASSOCF(0x400);
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return "none".to_string();
    };
    let assoc = to_wide(&format!(".{ext}"));
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: COM calls on a live object; the string and the buffer outlive the calls, and
    // `len` is the buffer's length.
    let found = unsafe {
        AssocCreate::<IQueryAssociations>(CLSID_QueryAssociations).is_ok_and(|qa| {
            qa.Init(
                ASSOCF_INIT_IGNOREUNKNOWN,
                PCWSTR(assoc.as_ptr()),
                None,
                None,
            )
            .is_ok()
                && qa
                    .GetString(
                        ASSOCF::default(),
                        ASSOCSTR_EXECUTABLE,
                        PCWSTR::null(),
                        Some(PWSTR(buf.as_mut_ptr())),
                        &mut len,
                    )
                    .is_ok()
        })
    };
    if !found {
        return "none".to_string();
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    program_for_log(&String::from_utf16_lossy(&buf[..end]))
}

/// [`log_program`]'s word for the executable at `exe`; `itself` for a kind that is its own
/// program (Windows answers `%1` for a program and a batch file).
fn program_for_log(exe: &str) -> String {
    if exe == "%1" {
        return "itself".to_string();
    }
    let name = exe.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    let plain = (1..=40).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b));
    match plain {
        true => name,
        false => "other".to_string(),
    }
}

/// Icon `index` of `file` at `size_px`, extracted the way Explorer does (`SHDefExtractIcon`
/// picks the nearest image and scales it). None when the file is gone or extraction fails.
pub fn icon_file_image(file: &Path, index: i32, size_px: u32) -> Option<ShellImage> {
    if !file.exists() {
        return None;
    }
    let wide = path_wide(file);
    let mut hicon = HICON::default();
    // SAFETY: NUL-terminated path outlives the call; the icon is destroyed after conversion.
    unsafe {
        let hr = SHDefExtractIconW(
            PCWSTR(wide.as_ptr()),
            index,
            0,
            Some(&mut hicon),
            None,
            size_px.clamp(16, 256),
        );
        if hr.is_err() || hicon.0.is_null() {
            return None;
        }
        let image = (|| -> Result<ShellImage> {
            let factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let wic = factory.CreateBitmapFromHICON(hicon)?;
            wic_to_bgra(&factory, wic.cast()?, size_px)
        })();
        let _ = DestroyIcon(hicon);
        image.ok()
    }
}

/// `SFGAO_LINK`: the shell draws its shortcut arrow on the item.
const SFGAO_LINK: u32 = 0x0001_0000;
/// `SIID_LINK` / `SHGSI_ICONLOCATION` (shellapi.h).
const SIID_LINK: i32 = 29;
const SHGSI_ICONLOCATION: u32 = 0;

/// `SHSTOCKICONINFO` (shellapi.h).
#[repr(C)]
struct StockIconInfo {
    size: u32,
    icon: HICON,
    system_image_index: i32,
    icon_index: i32,
    path: [u16; 260],
}

windows_core::link!("shell32.dll" "system" fn SHGetStockIconInfo(siid: i32, flags: u32, info: *mut StockIconInfo) -> windows_core::HRESULT);

/// True when Explorer draws its shortcut arrow on the item: the shell reports it as a link
/// (`SFGAO_LINK`), which .lnk, .url, .appref-ms and every other file type marked `IsShortcut`
/// are.
pub fn is_link(path: &Path) -> bool {
    shell_item(path)
        // SAFETY: COM call on a live item.
        .and_then(|item| unsafe { item.GetAttributes(SFGAOF(SFGAO_LINK)) })
        .is_ok_and(|a| a.0 & SFGAO_LINK != 0)
}

/// Draws Windows' shortcut arrow over `image` at `size_px`, aligned to its bottom-left like
/// Explorer's overlay: the icon `SHGetStockIconInfo(SIID_LINK)` names (the user's own arrow, or
/// a blank one that removes it, when `Shell Icons` value 29 is set). The arrow is extracted once
/// per size on each worker thread.
pub fn add_link_overlay(image: &mut ShellImage, size_px: u32) {
    thread_local! {
        static OVERLAYS: std::cell::RefCell<std::collections::HashMap<u32, Option<ShellImage>>> =
            Default::default();
    }
    OVERLAYS.with_borrow_mut(|overlays| {
        let overlay = overlays.entry(size_px).or_insert_with(|| {
            let (file, index) = link_overlay_source()?;
            icon_file_image(&file, index, size_px)
        });
        if let Some(o) = overlay {
            draw_over_bottom_left(image, o);
        }
    });
}

/// The icon file and index of the shell's shortcut arrow.
fn link_overlay_source() -> Option<(PathBuf, i32)> {
    stock_icon_source(SIID_LINK)
}

/// `SIID_DOCNOASSOC` and `SIID_APPLICATION` (shellapi.h): the white page of a file without an
/// icon, and the window of a program without one.
const SIID_DOCNOASSOC: i32 = 0;
const SIID_APPLICATION: i32 = 2;

/// Why `image`, a picture the shell handed back for a file, is no picture of the file: `blank`
/// (every pixel transparent), `generic` (the white page of a file without an icon) or
/// `generic_program` (the window of a program without one). The shell hands the last two back
/// without an error when it could not read the file's icon. None for any other picture. The
/// two stock pictures are extracted once per size on each worker thread.
pub fn dull_icon(image: &ShellImage) -> Option<&'static str> {
    if image.bgra.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        return Some("blank");
    }
    thread_local! {
        static STOCK: std::cell::RefCell<std::collections::HashMap<(i32, u32), Option<ShellImage>>> =
            Default::default();
    }
    let size_px = image.width.max(image.height);
    STOCK.with_borrow_mut(|stock| {
        [
            (SIID_DOCNOASSOC, "generic"),
            (SIID_APPLICATION, "generic_program"),
        ]
        .into_iter()
        .find(|(siid, _)| {
            stock
                .entry((*siid, size_px))
                .or_insert_with(|| {
                    let (file, index) = stock_icon_source(*siid)?;
                    icon_file_image(&file, index, size_px)
                })
                .as_ref()
                .is_some_and(|s| same_picture(image, s))
        })
        .map(|(_, reason)| reason)
    })
}

/// The two images show one picture: the same size, and channels no further apart than two
/// extractions of one icon are (2 levels on average).
fn same_picture(a: &ShellImage, b: &ShellImage) -> bool {
    a.width == b.width
        && a.height == b.height
        && a.bgra.len() == b.bgra.len()
        && a.bgra
            .iter()
            .zip(&b.bgra)
            .map(|(x, y)| u64::from(x.abs_diff(*y)))
            .sum::<u64>()
            <= a.bgra.len() as u64 * 2
}

/// File attributes of a cloud file that is not on this disk: reading it makes its program
/// download it (`RECALL_ON_OPEN`, `RECALL_ON_DATA_ACCESS`).
const ATTRS_RECALL: u32 = 0x4_0000 | 0x40_0000;
/// File attributes that say reading the file fetches it first: offline storage
/// (`FILE_ATTRIBUTE_OFFLINE`), or such a cloud file.
const ATTRS_NOT_HERE: u32 = 0x1000 | ATTRS_RECALL;

/// Whether `path` is a cloud file that is only online (OneDrive's 「仅联机可用」): Windows
/// downloads it when it is opened for reading.
pub fn is_online_only(path: &Path) -> bool {
    attrs_online_only(file_attributes(path))
}

/// [`is_online_only`] for file attributes already read.
pub fn attrs_online_only(attrs: u32) -> bool {
    attrs & ATTRS_RECALL != 0
}

/// In the attributes of a listing ([`DesktopEntry::attributes`]): the file or folder is one a
/// cloud folder has taken as its own (OneDrive's Files On-Demand). Windows shows such a file
/// to a program like this one as a plain file: one that is on this disk has the attributes
/// of a file the cloud folder has not taken. The listings read a cloud folder with the reparse
/// points of its files shown ([`PlaceholdersShown`]) and note what they saw here, in the bit
/// of `FILE_ATTRIBUTE_VIRTUAL`, which no listing returns; the other bits stay as this program
/// sees them everywhere else.
pub const ATTR_IN_CLOUD: u32 = 0x1_0000;
const ATTR_REPARSE_POINT: u32 = 0x400;
/// What a cloud file shows more with its reparse point shown: that, `OFFLINE` and `SPARSE`.
const ATTRS_OF_PLACEHOLDER: u32 = ATTR_REPARSE_POINT | 0x1000 | 0x200;

/// Where a cloud file is, as File Explorer marks it on the icon (GitHub #185).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CloudMark {
    /// Only online (a cloud): opening it downloads it.
    Online,
    /// On this PC (a green tick).
    Here,
    /// Always kept on this PC (a white tick on green).
    Kept,
}

/// The mark for the attributes of a listing; None for a file no cloud folder has taken. A
/// folder's attributes do not say whether everything in it is on this PC, so a folder has a
/// mark only where they do say something: not here at all, or always kept.
pub fn cloud_mark(attrs: u32, is_folder: bool) -> Option<CloudMark> {
    const PINNED: u32 = 0x8_0000;
    match attrs {
        a if a & ATTR_IN_CLOUD == 0 => None,
        a if a & ATTRS_RECALL != 0 => Some(CloudMark::Online),
        a if a & PINNED != 0 => Some(CloudMark::Kept),
        _ => (!is_folder).then_some(CloudMark::Here),
    }
}

/// While it lives, the calling thread sees the reparse points of cloud files; made for a
/// listing of a cloud folder only, so every other listing is as it was.
struct PlaceholdersShown(i8);

windows_core::link!("ntdll.dll" "system" fn RtlSetThreadPlaceholderCompatibilityMode(mode: i8) -> i8);
windows_core::link!("kernel32.dll" "system" fn FindFirstFileW(name: PCWSTR, data: *mut WIN32_FIND_DATAW) -> HANDLE);
windows_core::link!("kernel32.dll" "system" fn FindClose(find: HANDLE) -> windows_core::BOOL);

impl PlaceholdersShown {
    /// For a listing of `dir`: None when `dir` is not a cloud folder's (its own reparse
    /// point is not a cloud file's, `IO_REPARSE_TAG_CLOUD` to `_CLOUD_F`).
    fn in_cloud_folder(dir: &Path) -> Option<Self> {
        const PHCM_EXPOSE_PLACEHOLDERS: i8 = 2;
        let wide = path_wide(dir);
        let mut data = WIN32_FIND_DATAW::default();
        // SAFETY: the mode is the calling thread's own and `Drop` puts the old one back;
        // `wide` ends with a NUL and `data` is a find record for the call to fill.
        unsafe {
            let shown = Self(RtlSetThreadPlaceholderCompatibilityMode(
                PHCM_EXPOSE_PLACEHOLDERS,
            ));
            let find = FindFirstFileW(PCWSTR(wide.as_ptr()), &mut data);
            if find.0 as isize == -1 {
                return None;
            }
            let _ = FindClose(find);
            (data.dwFileAttributes & ATTR_REPARSE_POINT != 0
                && data.dwReserved0 & 0xFFFF_0FFF == 0x9000_001A)
                .then_some(shown)
        }
    }

    /// The attributes of one of the folder's files as the listings keep them.
    fn noted(attrs: u32) -> u32 {
        if attrs & ATTR_REPARSE_POINT == 0 {
            return attrs;
        }
        attrs & !ATTRS_OF_PLACEHOLDER | ATTR_IN_CLOUD
    }
}

impl Drop for PlaceholdersShown {
    fn drop(&mut self) {
        // SAFETY: the calling thread's own mode, as it was before.
        unsafe {
            RtlSetThreadPlaceholderCompatibilityMode(self.0);
        }
    }
}

/// The file attributes of `path` (of a link itself, not of what it points to); 0 when they
/// cannot be read.
pub fn file_attributes(path: &Path) -> u32 {
    std::fs::symlink_metadata(path).map_or(0, |m| m.file_attributes())
}

/// The extension of `path` for the log: in lower case when it is 1 to 10 ASCII letters and
/// digits (`lnk`, `exe`), `other` for any other (it could say anything), `none` without one.
pub fn log_ext(path: &Path) -> String {
    match path.extension().map(|e| e.to_string_lossy().to_lowercase()) {
        None => "none".to_string(),
        Some(e) if (1..=10).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_alphanumeric()) => e,
        Some(_) => "other".to_string(),
    }
}

/// `text` with its `%NAME%` environment variables filled in; one that is not set stays as
/// written.
fn expand_env(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else { break };
        out.push_str(&rest[..start]);
        match std::env::var(&after[..end]) {
            Ok(value) => out.push_str(&value),
            Err(_) => {
                out.push('%');
                out.push_str(&after[..end]);
                out.push('%');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// The icon of shortcut `path` read out of the shortcut itself, for when the shell hands back a
/// blank or generic picture for it: the icon the shortcut names (its icon location), else the
/// icon of its target. None when neither file is on this disk (gone, offline, a cloud file that
/// would have to be fetched) or when the target's icon is blank or generic too. A shortcut that
/// is itself a cloud file not on this disk is not read: that would download it.
pub fn shortcut_icon(path: &Path, size_px: u32) -> Option<ShellImage> {
    if file_attributes(path) & ATTRS_RECALL != 0 {
        return None;
    }
    let link = load_shortcut(path)?;
    let here = |p: &Path| p.is_absolute() && p.exists() && file_attributes(p) & ATTRS_NOT_HERE == 0;
    let mut buf = [0u16; 1024];
    let mut index = 0i32;
    // SAFETY: the buffer is sized and NUL-terminated.
    let named =
        unsafe { link.GetIconLocation(PWSTR(buf.as_mut_ptr()), buf.len() as i32, &mut index) }
            .is_ok()
            .then(|| PathBuf::from(expand_env(&crate::wide::from_wide(&buf))))
            .filter(|file| !file.as_os_str().is_empty());
    if let Some(image) = named
        .as_deref()
        .filter(|file| here(file))
        .and_then(|file| icon_file_image(file, index, size_px))
    {
        return Some(image);
    }
    let target = PathBuf::from(shortcut_path(&link, 0)?);
    if here(&target) {
        return shell_image(&target, size_px, true)
            .ok()
            .filter(|image| dull_icon(image).is_none());
    }
    // GitHub #244: neither file is seen. In the Store edition installed on another drive that
    // is also so for a file that is there (`hidden_in_package_view`): its icon is read from a
    // copy that a process outside the package makes.
    [(named, index), (Some(target), 0)]
        .into_iter()
        .filter_map(|(file, index)| file.map(|file| (file, index)))
        .find(|(file, _)| hidden_in_package_view(file))
        .and_then(|(file, index)| icon_through_outside_copy(&file, index, size_px))
}

/// Whether `file`, a program or an icon file, lies where this process cannot see it although
/// it may be there: the Store edition installed on another drive, and a file under that
/// drive's `Users\<name>\AppData` ([`under_package_view_of_appdata`]). False in every other
/// edition and for every other place, before the disk is asked.
fn hidden_in_package_view(file: &Path) -> bool {
    crate::process::is_packaged()
        && under_package_view_of_appdata(file)
        && file.extension().is_some_and(|e| {
            ["exe", "dll", "ico", "icl", "scr", "cpl"]
                .iter()
                .any(|kind| e.eq_ignore_ascii_case(kind))
        })
        && !file.exists()
}

/// The icon `index` of `file`, which this process cannot see ([`hidden_in_package_view`]),
/// read from a copy: `robocopy`, a child process and as such outside the package, copies that
/// one file into a folder of its own under the temporary folder, which a packaged process
/// reads as it is (measured on a Store package installed on D:, GitHub #244); the copy and
/// its folder are removed again. A file over 512 MB is left alone (`/MAX`). Blocks for the
/// child's run: the caller is the icon worker.
fn icon_through_outside_copy(file: &Path, index: i32, size_px: u32) -> Option<ShellImage> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let (from, name) = (file.parent()?, file.file_name()?);
    let to = std::env::temp_dir().join(format!(
        "PecoFence-icon-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let windows =
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let started = std::time::Instant::now();
    // robocopy's exit codes below 8 are kinds of success; 1 is "one file copied".
    let code = Command::new(windows.join("System32").join("robocopy.exe"))
        .arg(from)
        .arg(&to)
        .arg(name)
        .args([
            "/R:0",
            "/W:0",
            "/MAX:536870912",
            "/NP",
            "/NJH",
            "/NJS",
            "/NFL",
            "/NDL",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .ok()
        .and_then(|status| status.code());
    let copy = to.join(name);
    let image = copy
        .exists()
        .then(|| icon_file_image(&copy, index, size_px))
        .flatten();
    let _ = std::fs::remove_file(&copy);
    let removed = std::fs::remove_dir(&to).is_ok() || !to.exists();
    // The extension as `log_ext` gives it: letters and digits or "other", never a name.
    let ext = log_ext(file);
    tracing::info!(
        file_ext = ext.as_str(),
        code,
        read = image.is_some(),
        removed,
        size_px,
        ms = started.elapsed().as_millis() as u64,
        "icon read from a copy that a process outside the package made"
    );
    image
}

/// The icon file and index of one of the shell's stock icons.
fn stock_icon_source(siid: i32) -> Option<(PathBuf, i32)> {
    // SAFETY: plain-data struct; all-zero is a valid value.
    let mut info: StockIconInfo = unsafe { std::mem::zeroed() };
    info.size = size_of::<StockIconInfo>() as u32;
    // SAFETY: `info` is a live out-struct of the declared size.
    unsafe { SHGetStockIconInfo(siid, SHGSI_ICONLOCATION, &mut info) }
        .ok()
        .ok()?;
    let len = info.path.iter().position(|&c| c == 0).unwrap_or(0);
    (len > 0).then(|| {
        (
            PathBuf::from(String::from_utf16_lossy(&info.path[..len])),
            info.icon_index,
        )
    })
}

/// Premultiplied source-over of `top` onto `image`, their bottom-left corners aligned, clipped
/// to `image`.
fn draw_over_bottom_left(image: &mut ShellImage, top: &ShellImage) {
    let dy = image.height as i32 - top.height as i32;
    let w = top.width.min(image.width) as usize;
    for ty in 0..top.height as i32 {
        let iy = dy + ty;
        if iy < 0 || iy >= image.height as i32 {
            continue;
        }
        for x in 0..w {
            let s = (ty as usize * top.width as usize + x) * 4;
            let d = (iy as usize * image.width as usize + x) * 4;
            let keep = 255 - top.bgra[s + 3] as u32;
            for c in 0..4 {
                let v = top.bgra[s + c] as u32 + (image.bgra[d + c] as u32 * keep + 127) / 255;
                image.bgra[d + c] = v.min(255) as u8;
            }
        }
    }
}

unsafe fn hbitmap_to_bgra(hbitmap: HBITMAP, max_px: u32) -> Result<ShellImage> {
    // SAFETY: caller owns the bitmap for the duration of the call.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let wic = factory.CreateBitmapFromHBITMAP(
            hbitmap,
            HPALETTE::default(),
            WICBitmapUsePremultipliedAlpha,
        )?;
        let mut image = wic_to_bgra(&factory, wic.cast()?, 0)?;
        premultiply_if_straight(&mut image.bgra);
        if fit_within(image.width, image.height, max_px).is_some() {
            // A thumbnail comes larger than it was asked for (an icon never does). Made smaller
            // with straight alpha, it took the black of its clear pixels into its edge: a round
            // logo had a dark ring.
            let premul = factory.CreateBitmapFromMemory(
                image.width,
                image.height,
                &GUID_WICPixelFormat32bppPBGRA,
                image.width * 4,
                image.bgra.len() as u32,
                image.bgra.as_ptr(),
            )?;
            image = wic_to_bgra(&factory, premul.cast()?, max_px)?;
        }
        Ok(image)
    }
}

/// `IShellItemImageFactory::GetImage` hands icons back with straight alpha, although the bitmap
/// is read as premultiplied (thumbnails can be either). Straight data shows itself by a colour
/// channel above its alpha, which premultiplied data cannot have; left as is, those anti-aliased
/// edge pixels draw too bright and the icon outline looks jagged.
fn premultiply_if_straight(bgra: &mut [u8]) {
    let straight = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[0].max(p[1]).max(p[2]) > p[3]);
    if !straight {
        return;
    }
    for p in bgra.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        for c in &mut p[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
}

/// Minifies `source` to fit `max_px` (Fant) and converts it to tightly packed premultiplied
/// BGRA.
unsafe fn wic_to_bgra(
    factory: &IWICImagingFactory,
    mut source: IWICBitmapSource,
    max_px: u32,
) -> Result<ShellImage> {
    // SAFETY: WIC calls on live objects; the pixel buffer is sized from the reported size.
    unsafe {
        let (mut w, mut h) = (0u32, 0u32);
        source.GetSize(&mut w, &mut h).ok()?;
        if let Some((dst_w, dst_h)) = fit_within(w, h, max_px) {
            let scaler = factory.CreateBitmapScaler()?;
            scaler
                .Initialize(&source, dst_w, dst_h, WICBitmapInterpolationModeFant)
                .ok()?;
            source = scaler.cast()?;
            (w, h) = (dst_w, dst_h);
        }
        // Convert to PBGRA in case the DIB was 24-bit or straight alpha.
        let converter = factory.CreateFormatConverter()?;
        converter
            .Initialize(
                &source,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;
        let converted: IWICBitmapSource = converter.cast()?;
        let stride = w * 4;
        let mut bgra = vec![0u8; (stride * h) as usize];
        (Interface::vtable(&converted).CopyPixels)(
            Interface::as_raw(&converted),
            core::ptr::null(),
            stride,
            bgra.len() as u32,
            bgra.as_mut_ptr(),
        )
        .ok()?;
        Ok(ShellImage {
            width: w,
            height: h,
            bgra,
        })
    }
}

/// Size an `w` x `h` image shrinks to so its long side is at most `max_px` (aspect kept,
/// rounded, at least 1 px); None when it already fits (never upscales).
fn fit_within(w: u32, h: u32, max_px: u32) -> Option<(u32, u32)> {
    if max_px == 0 || w == 0 || h == 0 || (w <= max_px && h <= max_px) {
        return None;
    }
    let k = (max_px as f32 / w as f32).min(max_px as f32 / h as f32);
    Some((
        ((w as f32 * k).round() as u32).max(1),
        ((h as f32 * k).round() as u32).max(1),
    ))
}

/// Moves files/folders into `dest` with the shell's own file operation: progress UI, collision
/// prompts and Ctrl+Z undo in Explorer (plan §5.9 / §5.12 `IFileOperation`).
/// Returns `Ok(false)` when the user cancelled.
pub fn move_to_folder(paths: &[PathBuf], dest: &Path, owner: Option<HWND>) -> Result<bool> {
    transfer_to_folder(paths, dest, owner, false, false, true, None)
}

/// An item a copy or a move wrote at its destination, as the shell reported it to the progress
/// sink: its path and its creation time as read at that moment.
pub type MadeItem = (PathBuf, Option<std::time::SystemTime>);

/// Of the items a copy reported, the ones it was asked to make: what a copied folder holds is
/// reported too (under the folder's own path) and is no copy of its own. Told by the reported
/// paths alone, however the destination folder is spelled.
pub fn top_made(items: Vec<MadeItem>) -> Vec<MadeItem> {
    // An item is under another one when a folder above it is in the list too: a look-up per
    // folder above it. (Each item against every other: the reports of 2,000 duplicated files
    // took 3.2 s on the UI thread, those of 10,000 kept it for 43 s at a stretch.)
    let keep: Vec<bool> = {
        let all: std::collections::HashSet<&Path> =
            items.iter().map(|(p, _)| p.as_path()).collect();
        (items.iter())
            .map(|(p, _)| !p.ancestors().skip(1).any(|above| all.contains(above)))
            .collect()
    };
    (items.into_iter().zip(keep))
        .filter_map(|(item, keep)| keep.then_some(item))
        .collect()
}

/// How a file operation ended that the helper process ran: what the function that asked
/// returns, whether an item went into the Recycle Bin, and the items it wrote at the
/// destination (the ones it was asked to make).
pub struct FilesDone {
    pub result: Result<bool>,
    pub recycled: bool,
    pub made: Vec<MadeItem>,
}

/// Has the helper process run a [`FilesRequest`] and waits for it; the window is the one that
/// owned Windows' boxes. `None`: the process could not be created, nothing was asked of it.
pub type FilesOutside = Box<dyn Fn(&FilesRequest, Option<HWND>) -> Option<FilesDone> + Send + Sync>;
static FILES_OUTSIDE: std::sync::OnceLock<FilesOutside> = std::sync::OnceLock::new();

/// `pecofence.exe` at its start: from here on a copy, move, delete, recycle or rename of a
/// folder runs in the helper process (`pecofence-shell.exe --verb files`). Windows asks other
/// programs' copy hooks about a folder inside the process that runs the operation; one that
/// crashes or hangs there takes the helper, and PecoFence stays. The helper sets nothing and
/// runs the operation itself.
pub fn set_files_outside(run: FilesOutside) {
    let _ = FILES_OUTSIDE.set(run);
}

/// The error of an operation whose helper process ended, or was ended, without its answer:
/// what it did is not known.
pub const E_HELPER_LOST: HRESULT = HRESULT(0xA004_0001_u32 as i32);

/// The five file operations below begin here. `Some`: the helper ran it (`set_files_outside`
/// was called and a source is a folder, or a link or junction to one). `None`: it runs in
/// this process, as every operation on files alone does: those ask no copy hook (measured)
/// and are the most frequent.
fn files_outside(
    verb: &str,
    sources: &[&Path],
    to: &str,
    flag: bool,
    record_undo: bool,
    owner: Option<HWND>,
) -> Option<FilesDone> {
    let run = FILES_OUTSIDE.get()?;
    // `is_dir` follows a link and a junction. The Recycle Bin (no source) may hold folders.
    if !sources.is_empty() && !sources.iter().any(|p| p.is_dir()) {
        return None;
    }
    let (x, y) = owner.map_or((0, 0), |h| {
        let r = crate::window::window_rect(h);
        ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
    });
    let request = FilesRequest {
        version: pecofence_ipc::shell::VERSION,
        verb: verb.into(),
        sources: sources
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
        to: to.into(),
        flag,
        record_undo,
        x,
        y,
        front: crate::desktop::foreground_window().0 as i64,
    };
    run(&request, owner)
}

/// What the helper process does with a [`FilesRequest`]: the operation, by the function of
/// this file that `pecofence.exe` was in. `owner` owns Windows' boxes.
pub fn run_files(request: &FilesRequest, owner: HWND) -> FilesDone {
    let sources: Vec<PathBuf> = request.sources.iter().map(PathBuf::from).collect();
    let made = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let recycled = std::sync::Arc::new(AtomicBool::new(false));
    let first = sources
        .first()
        .map(PathBuf::as_path)
        .unwrap_or(Path::new(""));
    let result = match request.verb.as_str() {
        verb @ ("copy" | "move") => transfer_to_folder(
            &sources,
            Path::new(&request.to),
            Some(owner),
            verb == "copy",
            request.flag,
            request.record_undo,
            Some(&made),
        ),
        "delete" => delete_items(&sources, Some(owner), request.flag, &recycled),
        "recycle" => recycle_only(first, request.record_undo).map(|()| true),
        "rename" => {
            let to = |(from, name): (&PathBuf, &str)| (from.clone(), from.with_file_name(name));
            let files: Vec<_> = sources.iter().zip(request.to.split('|')).map(to).collect();
            rename_with_prompt(&files, request.record_undo, Some(owner))
        }
        "empty" => empty_recycle_bin(Some(owner)),
        _ => Err(E_FAIL.into()),
    };
    let made = made.lock().map(|mut m| std::mem::take(&mut *m));
    FilesDone {
        result,
        recycled: recycled.load(Ordering::Relaxed),
        made: top_made(made.unwrap_or_default()),
    }
}

/// One shell file operation (`IFileOperation`, with undo and the shell's own conflict /
/// progress UI): moves or copies `paths` into `dest`. Blocks until it finishes — callers on
/// the UI thread run it on a worker thread with its own STA (the operation takes hundreds of
/// milliseconds on a OneDrive folder). Returns false when the user aborted. `record_undo`: the
/// operation gets a record in Windows' undo list; false for one the caller undoes itself.
/// `made` gets the path of every item the operation wrote at the destination, as the shell
/// tells its progress sink item by item: a file the user let it replace is in it, one the user
/// skipped in Windows' question is not, whatever stands at that path.
pub fn transfer_to_folder(
    paths: &[PathBuf],
    dest: &Path,
    owner: Option<HWND>,
    copy: bool,
    rename_on_collision: bool,
    record_undo: bool,
    made: Option<&std::sync::Arc<std::sync::Mutex<Vec<MadeItem>>>>,
) -> Result<bool> {
    if paths.is_empty() {
        return Ok(true);
    }
    let sources: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
    let (verb, to) = (if copy { "copy" } else { "move" }, dest.to_string_lossy());
    if let Some(done) = files_outside(verb, &sources, &to, rename_on_collision, record_undo, owner)
    {
        if let Some(mut list) = made.and_then(|m| m.lock().ok()) {
            list.extend(done.made);
        }
        return done.result;
    }
    // SAFETY: COM calls on objects created here; the caller's thread has COM initialized.
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL as u32)?;
        let mut flags = FOF_NOCONFIRMMKDIR as u32;
        if record_undo {
            flags |= (FOF_ALLOWUNDO | FOFX_ADDUNDORECORD) as u32;
        }
        if rename_on_collision {
            flags |= FOF_RENAMEONCOLLISION as u32;
        }
        op.SetOperationFlags(flags).ok()?;
        if let Some(h) = owner {
            let _ = op.SetOwnerWindow(h);
        }
        let dest_item = shell_item(dest)?;
        let sink = match made {
            Some(made) => {
                let sink: IDeleteSink = DeleteSink {
                    refuse_nuke: None,
                    recycled: Default::default(),
                    made: Some(made.clone()),
                }
                .into();
                Some(sink.cast::<IFileOperationProgressSink>()?)
            }
            None => None,
        };
        // Recycle Bin items get back the name they had before the delete, as Explorer gives
        // them; the wide names live until the operation has run.
        let mut recycled = Vec::new();
        let mut names = Vec::new();
        for p in paths {
            let item = shell_item(p)?;
            let name = recycled_original_name(p).map(|n| to_wide(&n));
            let new_name = name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
            if copy {
                op.CopyItem(&item, &dest_item, new_name, sink.as_ref())
                    .ok()?;
            } else {
                op.MoveItem(&item, &dest_item, new_name, sink.as_ref())
                    .ok()?;
            }
            if name.is_some() {
                recycled.push(p);
            }
            names.push(name);
        }
        let performed = op.PerformOperations();
        // An item moved out of the bin leaves no `$I` record behind, as with Explorer's
        // restore.
        if !copy {
            for p in recycled.into_iter().filter(|p| !p.exists()) {
                if let Some(info) = recycle_info_path(p) {
                    let _ = std::fs::remove_file(info);
                }
            }
        }
        // Cancel in the shell's conflict or error dialog, or a declined administrator prompt,
        // fails the operation too: report that as a cancel, not an error.
        if op.GetAnyOperationsAborted().is_ok_and(|b| b.as_bool())
            || performed == COPYENGINE_E_USER_CANCELLED
            || performed == E_CANCELLED
        {
            return Ok(false);
        }
        performed.ok()?;
        Ok(true)
    }
}

/// Moves `path` to the Recycle Bin silently and without a record in Windows' undo list
/// (`FOFX_RECYCLEONDELETE` alone, neither `FOF_ALLOWUNDO` nor `FOFX_ADDUNDORECORD`): for a
/// delete that is itself the undo of something. Never deletes for good, as [`recycle_quietly`]:
/// an item the bin cannot take stays where it is, and the error says so. Blocks like
/// [`transfer_to_folder`]; false when the operation was aborted.
pub fn recycle_unrecorded(path: &Path) -> Result<bool> {
    match recycle_only(path, false) {
        Ok(()) => Ok(true),
        Err(e) if e.code() == E_CANCELLED => Ok(false),
        Err(e) => Err(e),
    }
}

/// Moves `path` to the Recycle Bin without Windows' questions, progress or error boxes, for a
/// plugin's `pf.folder.trash`. Never deletes for good: an item the shell would delete instead
/// (a network folder, a USB stick, one too large for the bin, a drive whose bin is switched
/// off) is left where it is, and the error says so. Blocks like [`transfer_to_folder`].
pub fn recycle_quietly(path: &Path) -> Result<()> {
    recycle_only(path, true)
}

/// [`recycle_quietly`] and [`recycle_unrecorded`]: `record_undo` puts the delete into Windows'
/// undo list (`FOF_ALLOWUNDO`).
fn recycle_only(path: &Path, record_undo: bool) -> Result<()> {
    const FOFX_RECYCLEONDELETE: u32 = 0x0008_0000;
    const FOF_NOERRORUI: u32 = 0x0400;
    if let Some(done) = files_outside("recycle", &[path], "", false, record_undo, None) {
        return done.result.map(|_| ());
    }
    let mut flags = (FOF_NOCONFIRMATION | FOF_SILENT) as u32;
    if record_undo {
        flags |= FOF_ALLOWUNDO as u32;
    }
    let nuke = std::sync::Arc::new(AtomicBool::new(false));
    // An item larger than the whole bin is deleted for good, though the shell's sink is told
    // it would be recycled.
    let max = bin_capacity_mb(path);
    // A folder counts with all it holds (its own entry says 0): the walk stops once it is
    // past the bin's size.
    let limit = max.map_or(u64::MAX, |mb| u64::from(mb) * 1024 * 1024);
    let size = size_up_to(path, limit);
    tracing::debug!(
        size,
        ?max,
        "move to the Recycle Bin: the item's size and the bin's"
    );
    if max.is_some_and(|mb| size > u64::from(mb) * 1024 * 1024) {
        return Err(not_recyclable());
    }
    // SAFETY: COM calls on objects created here; the caller's thread has COM initialized.
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL as u32)?;
        op.SetOperationFlags(FOFX_RECYCLEONDELETE | FOF_NOERRORUI | flags)
            .ok()?;
        let sink: IDeleteSink = DeleteSink {
            refuse_nuke: Some(nuke.clone()),
            recycled: Default::default(),
            made: None,
        }
        .into();
        let sink = sink.cast::<IFileOperationProgressSink>()?;
        op.DeleteItem(&shell_item(path)?, &sink).ok()?;
        let performed = op.PerformOperations();
        if nuke.load(Ordering::Relaxed) {
            return Err(not_recyclable());
        }
        if op.GetAnyOperationsAborted().is_ok_and(|b| b.as_bool()) {
            return Err(E_CANCELLED.into());
        }
        performed.ok()
    }
}

/// The bytes of the file at `path`, or of all the files in the folder there, counted until
/// they pass `limit` (the count then is some number above it).
fn size_up_to(path: &Path, limit: u64) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    let mut total = 0u64;
    let mut folders = vec![path.to_path_buf()];
    while let Some(dir) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                folders.push(entry.path());
            } else {
                total = total.saturating_add(meta.len());
                if total > limit {
                    return total;
                }
            }
        }
    }
    total
}

fn not_recyclable() -> windows_core::Error {
    windows_core::Error::new(
        COPYENGINE_E_RECYCLE_BIN_NOT_FOUND,
        "it cannot go to the Recycle Bin (a network folder, a USB stick, too large for the bin, or the bin is off for that drive); nothing was deleted",
    )
}

/// The most MB the Recycle Bin of `path`'s drive holds, as Windows keeps it for the user
/// (`BitBucket\Volume\{GUID}\MaxCapacity`), when it says.
fn bin_capacity_mb(path: &Path) -> Option<u32> {
    windows_core::link!("kernel32.dll" "system" fn GetVolumePathNameW(file: PCWSTR, root: PWSTR, len: u32) -> i32);
    windows_core::link!("kernel32.dll" "system" fn GetVolumeNameForVolumeMountPointW(root: PCWSTR, name: PWSTR, len: u32) -> i32);
    let file = to_wide(&path.to_string_lossy());
    let (mut root, mut name) = ([0u16; 261], [0u16; 64]);
    // SAFETY: a NUL-terminated input and buffers of the lengths passed.
    let found = unsafe {
        GetVolumePathNameW(PCWSTR(file.as_ptr()), PWSTR(root.as_mut_ptr()), 261) != 0
            && GetVolumeNameForVolumeMountPointW(
                PCWSTR(root.as_ptr()),
                PWSTR(name.as_mut_ptr()),
                64,
            ) != 0
    };
    let name = String::from_utf16_lossy(&name);
    let guid = name
        .get(name.find('{')?..=name.find('}')?)
        .filter(|_| found)?;
    let key =
        format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{guid}");
    reg_dword(HKEY_CURRENT_USER, &key, "MaxCapacity")
}

// The shell's progress sink of [`recycle_quietly`] and [`delete_items`], with the SDK's method
// names.
mod recycle_sink {
    #![allow(non_snake_case)]
    use super::*;

    /// `TSF_DELETE_RECYCLE_IF_POSSIBLE`: in `PreDeleteItem`, the item goes to the Recycle Bin.
    const TSF_DELETE_RECYCLE_IF_POSSIBLE: u32 = 0x80;
    pub const COPYENGINE_E_RECYCLE_BIN_NOT_FOUND: windows_core::HRESULT =
        windows_core::HRESULT(0x8027_003A_u32 as _);
    type Raw = *mut core::ffi::c_void;

    // IFileOperationProgressSink (shobjidl_core.h) as the shell calls it.
    windows_core::interface_decl! {
        unsafe trait IDeleteSink(IDeleteSink_Vtbl, IDeleteSink_Impl) : windows_core::IUnknown
            = 0x04b0f1a7_9490_44bc_96e1_4296a31252e2
        {
            unsafe fn StartOperations(&self) -> HRESULT;
            unsafe fn FinishOperations(&self, result: HRESULT) -> HRESULT;
            unsafe fn PreRenameItem(&self, flags: u32, item: Raw, name: Raw) -> HRESULT;
            unsafe fn PostRenameItem(&self, flags: u32, item: Raw, name: Raw, result: HRESULT, made: Raw) -> HRESULT;
            unsafe fn PreMoveItem(&self, flags: u32, item: Raw, to: Raw, name: Raw) -> HRESULT;
            unsafe fn PostMoveItem(&self, flags: u32, item: Raw, to: Raw, name: Raw, result: HRESULT, made: Raw) -> HRESULT;
            unsafe fn PreCopyItem(&self, flags: u32, item: Raw, to: Raw, name: Raw) -> HRESULT;
            unsafe fn PostCopyItem(&self, flags: u32, item: Raw, to: Raw, name: Raw, result: HRESULT, made: Raw) -> HRESULT;
            unsafe fn PreDeleteItem(&self, flags: u32, item: Raw) -> HRESULT;
            unsafe fn PostDeleteItem(&self, flags: u32, item: Raw, result: HRESULT, made: Raw) -> HRESULT;
            unsafe fn PreNewItem(&self, flags: u32, to: Raw, name: Raw) -> HRESULT;
            unsafe fn PostNewItem(&self, flags: u32, to: Raw, name: Raw, template: Raw, attributes: u32, result: HRESULT, made: Raw) -> HRESULT;
            unsafe fn UpdateProgress(&self, total: u32, done: u32) -> HRESULT;
            unsafe fn ResetTimer(&self) -> HRESULT;
            unsafe fn PauseTimer(&self) -> HRESULT;
            unsafe fn ResumeTimer(&self) -> HRESULT;
        }
    }

    /// What the shell says about the items of a delete.
    pub struct DeleteSink {
        /// For [`recycle_quietly`]: an item the shell would delete for good (its
        /// `PreDeleteItem` lacks TSF_DELETE_RECYCLE_IF_POSSIBLE) stops the operation before
        /// anything is deleted, and this is set.
        pub refuse_nuke: Option<std::sync::Arc<AtomicBool>>,
        /// Set once an item went into the Recycle Bin (`PostDeleteItem` names the item it
        /// became there; none for an item deleted for good).
        pub recycled: std::sync::Arc<AtomicBool>,
        /// For [`transfer_to_folder`]: the path of each item a copy or a move wrote at the
        /// destination (`PostCopyItem` / `PostMoveItem` name it).
        pub made: Option<std::sync::Arc<std::sync::Mutex<Vec<MadeItem>>>>,
    }

    impl DeleteSink {
        /// A copy or a move of one item is over: `made` is the item it wrote, none when
        /// nothing was written (skipped in Windows' question, failed, cancelled).
        fn note_made(&self, what: &'static str, result: HRESULT, made: Raw) {
            let Some(list) = &self.made else {
                return;
            };
            // SAFETY: the shell's item for the duration of the call, or null.
            let path = unsafe { IShellItem::from_raw_borrowed(&made) }
                .and_then(|item| unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }.ok())
                .map(take_string)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);
            tracing::debug!(
                what,
                hresult = result.0,
                written = path.is_some(),
                "file operation: the shell reports one item"
            );
            if result.is_ok()
                && let Some(path) = path
                && let Ok(mut list) = list.lock()
            {
                // Its creation time, read now: what tells this item later from another one
                // that came to stand at its path (the undo of a paste recycles only this one).
                let born = std::fs::metadata(&path).and_then(|m| m.created()).ok();
                list.push((path, born));
            }
        }
    }

    windows_core::implement_decl! {
        impl DeleteSink as pub DeleteSink_Impl: [IDeleteSink]
    }

    impl IDeleteSink_Impl for DeleteSink_Impl {
        unsafe fn PreDeleteItem(&self, flags: u32, _: Raw) -> HRESULT {
            let Some(nuke) = &self.refuse_nuke else {
                return S_OK;
            };
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE != 0 {
                return S_OK;
            }
            tracing::info!(
                flags,
                "move to the Recycle Bin: the shell would delete the item for good, stopped"
            );
            nuke.store(true, Ordering::Relaxed);
            COPYENGINE_E_RECYCLE_BIN_NOT_FOUND
        }
        unsafe fn PostDeleteItem(&self, _: u32, _: Raw, result: HRESULT, made: Raw) -> HRESULT {
            if result.is_ok() && !made.is_null() {
                self.recycled.store(true, Ordering::Relaxed);
            }
            S_OK
        }
        unsafe fn StartOperations(&self) -> HRESULT {
            S_OK
        }
        unsafe fn FinishOperations(&self, _: HRESULT) -> HRESULT {
            S_OK
        }
        unsafe fn PreRenameItem(&self, _: u32, _: Raw, _: Raw) -> HRESULT {
            S_OK
        }
        unsafe fn PostRenameItem(&self, _: u32, _: Raw, _: Raw, _: HRESULT, _: Raw) -> HRESULT {
            S_OK
        }
        unsafe fn PreMoveItem(&self, _: u32, _: Raw, _: Raw, _: Raw) -> HRESULT {
            S_OK
        }
        unsafe fn PostMoveItem(
            &self,
            _: u32,
            _: Raw,
            _: Raw,
            _: Raw,
            result: HRESULT,
            made: Raw,
        ) -> HRESULT {
            self.note_made("move", result, made);
            S_OK
        }
        unsafe fn PreCopyItem(&self, _: u32, _: Raw, _: Raw, _: Raw) -> HRESULT {
            S_OK
        }
        unsafe fn PostCopyItem(
            &self,
            _: u32,
            _: Raw,
            _: Raw,
            _: Raw,
            result: HRESULT,
            made: Raw,
        ) -> HRESULT {
            self.note_made("copy", result, made);
            S_OK
        }
        unsafe fn PreNewItem(&self, _: u32, _: Raw, _: Raw) -> HRESULT {
            S_OK
        }
        unsafe fn PostNewItem(
            &self,
            _: u32,
            _: Raw,
            _: Raw,
            _: Raw,
            _: u32,
            _: HRESULT,
            _: Raw,
        ) -> HRESULT {
            S_OK
        }
        unsafe fn UpdateProgress(&self, _: u32, _: u32) -> HRESULT {
            S_OK
        }
        unsafe fn ResetTimer(&self) -> HRESULT {
            S_OK
        }
        unsafe fn PauseTimer(&self) -> HRESULT {
            S_OK
        }
        unsafe fn ResumeTimer(&self) -> HRESULT {
            S_OK
        }
    }
}
use recycle_sink::{COPYENGINE_E_RECYCLE_BIN_NOT_FOUND, DeleteSink, IDeleteSink};

/// Deletes `paths` as Explorer's Delete key does: to the Recycle Bin with a record in Windows'
/// undo list, or for good with `permanent` (Shift+Delete), with Windows' own questions,
/// progress and error boxes. Paths that are gone already are left out. Blocks like
/// [`transfer_to_folder`]; false when the user said no or cancelled. `recycled` is set once an
/// item went into the Recycle Bin, as the shell tells its progress sink: only such a delete is
/// in Windows' undo list. (Counting the bin before and after the delete took 2 s each with
/// 20,000 items in it, and the delete waited for the first count: feedback #213.)
///
/// The items' `delete` verb (`shell_menu`) ends in the same file operation, but for a verb
/// the shell first loads the menu extension of every installed program, also when no menu is
/// shown, and a fault in one of them ended PecoFence at the press of Delete (GitHub #167,
/// #178). The file operation itself loads none of them.
pub fn delete_items(
    paths: &[PathBuf],
    owner: Option<HWND>,
    permanent: bool,
    recycled: &std::sync::Arc<AtomicBool>,
) -> Result<bool> {
    let sources: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
    if let Some(done) = files_outside("delete", &sources, "", permanent, !permanent, owner) {
        recycled.store(done.recycled, Ordering::Relaxed);
        return done.result;
    }
    let started = std::time::Instant::now();
    // The Store edition: an item this process may not delete is deleted by File Explorer,
    // which asks for the administrator's permission as it does on its own desktop.
    let refused = match crate::process::is_packaged() {
        true => paths
            .iter()
            .find(|path| delete_refusal(path) == Some(ERROR_ACCESS_DENIED)),
        false => None,
    };
    if let Some(path) = refused {
        return in_explorer("delete", path, "this process may not", started, || {
            delete_in_explorer(paths, permanent)
        });
    }
    let done = delete_here(paths, owner, permanent, recycled);
    if let (Err(error), Some(path)) = (&done, paths.first()) {
        log_refused("delete", path, error, started);
        if admin_step_failed(error) {
            return in_explorer(
                "delete",
                path,
                "the administrator step failed",
                started,
                || delete_in_explorer(paths, permanent),
            );
        }
    }
    done
}

/// [`delete_items`] by Windows' file operation in this process.
fn delete_here(
    paths: &[PathBuf],
    owner: Option<HWND>,
    permanent: bool,
    recycled: &std::sync::Arc<AtomicBool>,
) -> Result<bool> {
    const FOFX_RECYCLEONDELETE: u32 = 0x0008_0000;
    // Ask before an item that does not fit the bin is deleted for good, as Explorer does.
    const FOF_WANTNUKEWARNING: u32 = 0x4000;
    // SAFETY: COM calls on objects created here; the caller's thread has COM initialized.
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL as u32)?;
        let mut flags = FOF_WANTNUKEWARNING;
        if !permanent {
            // With Windows' progress window, as every operation here: a delete that takes long
            // (thousands of files, a drive without a bin where Windows deletes for good) shows
            // it and can be stopped there. While that window is hidden it is kept from the
            // keyboard by the app (`watch_progress_windows`, tests/delete-then-key.ps1).
            flags |= FOFX_RECYCLEONDELETE | (FOF_ALLOWUNDO | FOFX_ADDUNDORECORD) as u32;
        }
        op.SetOperationFlags(flags).ok()?;
        if let Some(h) = owner {
            let _ = op.SetOwnerWindow(h);
        }
        let sink: IDeleteSink = DeleteSink {
            refuse_nuke: None,
            recycled: recycled.clone(),
            made: None,
        }
        .into();
        let sink = sink.cast::<IFileOperationProgressSink>()?;
        let mut queued = 0;
        for item in paths.iter().filter_map(|p| shell_item(p).ok()) {
            op.DeleteItem(&item, &sink).ok()?;
            queued += 1;
        }
        if queued == 0 {
            return Err(E_FAIL.into());
        }
        let performed = op.PerformOperations();
        // No in Windows' question and Cancel in its error box fail the operation too: report
        // that as a cancel, not an error.
        if op.GetAnyOperationsAborted().is_ok_and(|b| b.as_bool())
            || performed == COPYENGINE_E_USER_CANCELLED
            || performed == E_CANCELLED
        {
            return Ok(false);
        }
        performed.ok()?;
        Ok(true)
    }
}

const ERROR_ACCESS_DENIED: u32 = 5;

/// Windows' step for an administrator's permission could not be made in this process: after
/// its question and the UAC prompt the operation ends with "Class not registered". Seen in a
/// process with a Store package's identity, never in the portable edition (feedback #380).
fn admin_step_failed(error: &windows_core::Error) -> bool {
    const REGDB_E_CLASSNOTREG: HRESULT = HRESULT(0x8004_0154_u32 as i32);
    error.code() == REGDB_E_CLASSNOTREG
}

/// The error of this process's own open of `path` for deleting it; `None` when it opens.
/// Windows' file operation meets the same refusal: at ERROR_ACCESS_DENIED it asks for an
/// administrator's permission, at a sharing violation it names the program that has the file.
fn delete_refusal(path: &Path) -> Option<u32> {
    const DELETE: u32 = 0x0001_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    let wide = long_path_wide(path);
    // SAFETY: the path is NUL-terminated and outlives the call; the handle is closed here.
    unsafe {
        let handle = CreateFileW(
            PCWSTR(wide.as_ptr()),
            DELETE,
            (FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE) as u32,
            None,
            OPEN_EXISTING as u32,
            FILE_FLAG_BACKUP_SEMANTICS as u32 | FILE_FLAG_OPEN_REPARSE_POINT,
            None,
        );
        if handle == INVALID_HANDLE_VALUE || handle.0.is_null() {
            return Some(GetLastError());
        }
        let _ = CloseHandle(handle);
        None
    }
}

/// Who owns `path`, in fixed words for the log: `user` (the account this process runs as),
/// `administrators`, `system`, `service` (Windows' installer service among them), `other`
/// or `unreadable`.
fn owned_by(path: &Path) -> &'static str {
    const OWNER_SECURITY_INFORMATION: u32 = 1;
    let name = long_path_wide(path);
    let (mut owner, mut descriptor) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: the name is a terminated string; Windows writes a pointer into the descriptor
    // it allocates, which is freed below, and the SID's text is freed here too.
    let sid = unsafe {
        let error = GetNamedSecurityInfoW(
            PCWSTR(name.as_ptr()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut descriptor,
        );
        if error != 0 {
            return "unreadable";
        }
        let mut text = PWSTR::null();
        let read = ConvertSidToStringSidW(PSID(owner), &mut text).as_bool();
        let sid = read.then(|| text.to_string().unwrap_or_default());
        LocalFree(text.0.cast());
        LocalFree(descriptor);
        sid
    };
    match sid.as_deref() {
        None => "unreadable",
        Some(sid) if crate::pipe::current_user_sid().is_ok_and(|user| user == sid) => "user",
        Some("S-1-5-32-544") => "administrators",
        Some("S-1-5-18") => "system",
        Some(sid) if sid.starts_with("S-1-5-80-") => "service",
        Some(_) => "other",
    }
}

/// One line for a delete or rename that Windows' file operation did not make (feedback
/// #380): `error` is the operation's, `direct` what this process's own open of the item for
/// deleting it answers now (0: it opens; 5: access denied, where Windows asks for an
/// administrator's permission; 32: another program has it open), `owned_by` who owns it
/// ([`owned_by`]), `window_shown` whether Windows showed a window of the operation (its
/// question or its progress). An item its user owns that answers 5 is refused by something
/// else than its rights: a security program, for one.
fn log_refused(
    verb: &'static str,
    path: &Path,
    error: &windows_core::Error,
    started: std::time::Instant,
) {
    tracing::warn!(
        verb,
        error = %error,
        direct = delete_refusal(path).unwrap_or(0),
        owned_by = owned_by(path),
        window_shown = crate::progress_front::window_shown_since(started),
        packaged = crate::process::is_packaged(),
        place = path_place(path),
        ms = started.elapsed().as_millis() as u64,
        "file operation refused: Windows did not make it (direct: this process's own open of the item for deleting it; window_shown: Windows showed its question or progress)"
    );
}

/// `run` has File Explorer make the operation `verb` ([`delete_in_explorer`],
/// [`rename_in_explorer`]), with one log line of why and how it went.
fn in_explorer(
    verb: &'static str,
    path: &Path,
    reason: &'static str,
    started: std::time::Instant,
    run: impl FnOnce() -> Result<bool>,
) -> Result<bool> {
    let (direct, owned_by, place) = (delete_refusal(path), owned_by(path), path_place(path));
    let asked = std::time::Instant::now();
    let done = run();
    tracing::info!(
        verb,
        reason,
        direct = direct.unwrap_or(0),
        owned_by,
        place,
        changed = done.as_ref().is_ok_and(|changed| *changed),
        error = ?done.as_ref().err().map(|e| e.to_string()),
        before_ms = asked.duration_since(started).as_millis() as u64,
        ms = asked.elapsed().as_millis() as u64,
        "file operation handed to File Explorer, which is outside the package (reason: why; changed: the files went or have the new name; ms: until Explorer came back)"
    );
    done
}

/// The name `path` gets in the folder [`transfer_to_folder`] moves or copies it to.
pub fn transferred_name(path: &Path) -> Option<std::ffi::OsString> {
    recycled_original_name(path)
        .map(Into::into)
        .or_else(|| path.file_name().map(Into::into))
}

/// The name a Recycle Bin item had before it was deleted, None for a path outside the bin.
/// The bin keeps the item as `$R<id>.ext` and writes its original path into `$I<id>.ext`
/// beside it, where Explorer reads it to restore the item (feedback #50).
fn recycled_original_name(path: &Path) -> Option<String> {
    let bytes = std::fs::read(recycle_info_path(path)?).ok()?;
    let original = recycle_info_original_path(&bytes)?;
    Path::new(&original)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
}

/// `$I<id>.ext` beside `path` when `path` is a Recycle Bin item (`…\$Recycle.Bin\<SID>\$R<id>.ext`).
fn recycle_info_path(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let id = name
        .strip_prefix("$R")
        .or_else(|| name.strip_prefix("$r"))?;
    let in_bin = path.ancestors().any(|a| {
        a.file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("$Recycle.Bin"))
    });
    in_bin.then(|| path.with_file_name(format!("$I{id}")))
}

/// The original path in a `$I` file: version 1 (Windows Vista to 8.1) keeps it in a fixed
/// field of 260 characters at byte 24, version 2 (Windows 10 and later) has its length in
/// characters at byte 24 and the path from byte 28.
fn recycle_info_original_path(bytes: &[u8]) -> Option<String> {
    let version = u64::from_le_bytes(bytes.get(..8)?.try_into().ok()?);
    let field = match version {
        1 => bytes.get(24..24 + 520)?,
        2 => {
            let len = u32::from_le_bytes(bytes.get(24..28)?.try_into().ok()?) as usize;
            bytes.get(28..28 + len.checked_mul(2)?)?
        }
        _ => return None,
    };
    let units: Vec<u16> = field
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .take_while(|&u| u != 0)
        .collect();
    (!units.is_empty()).then(|| String::from_utf16_lossy(&units))
}

const COPYENGINE_E_USER_CANCELLED: windows_core::HRESULT =
    windows_core::HRESULT(0x8027_0000_u32 as i32);
/// HRESULT_FROM_WIN32(ERROR_CANCELLED).
const E_CANCELLED: windows_core::HRESULT = windows_core::HRESULT(0x8007_04C7_u32 as i32);

/// Renames each file to its new path (another name in the same folder) with the shell's file
/// operation, so a folder the user may not write to (the Public Desktop) gets Explorer's own
/// administrator-permission prompt, one for all of them. Blocks like [`transfer_to_folder`];
/// returns false when the user cancelled. `record_undo`: as there.
pub fn rename_with_prompt(
    files: &[(PathBuf, PathBuf)],
    record_undo: bool,
    owner: Option<HWND>,
) -> Result<bool> {
    let name_of = |p: &Path| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let sources: Vec<&Path> = files.iter().map(|(from, _)| from.as_path()).collect();
    let names: Vec<String> = files.iter().map(|(_, to)| name_of(to)).collect();
    // No file name holds a `|`.
    let to = names.join("|");
    if let Some(done) = files_outside("rename", &sources, &to, false, record_undo, owner) {
        return done.result;
    }
    let started = std::time::Instant::now();
    // The Store edition: a rename this process is refused is made by File Explorer, which
    // asks for the administrator's permission as it does on its own desktop (for each file).
    // The rename is tried once more here, since the caller's try: what refuses it may have
    // let go.
    let by_explorer = |files: &[(PathBuf, PathBuf)], reason: &'static str| {
        for (path, new) in files {
            let run = || rename_in_explorer(path, &name_of(new));
            if !in_explorer("rename", path, reason, started, run)? {
                return Ok(false);
            }
        }
        Ok(true)
    };
    let mut files = files.to_vec();
    if crate::process::is_packaged() {
        let mut refused = Vec::new();
        files.retain(|(path, new)| match rename_no_replace(path, new) {
            Ok(()) => false,
            Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
                refused.push((path.clone(), new.clone()));
                false
            }
            Err(_) => true,
        });
        if !by_explorer(&refused, "this process may not")? {
            return Ok(false);
        }
        if files.is_empty() {
            return Ok(true);
        }
    }
    let done = rename_here(&files, record_undo, owner);
    if let Err(error) = &done {
        log_refused("rename", &files[0].0, error, started);
        if admin_step_failed(error) {
            return by_explorer(&files, "the administrator step failed");
        }
    }
    done
}

/// [`rename_with_prompt`] by Windows' file operation in this process.
fn rename_here(
    files: &[(PathBuf, PathBuf)],
    record_undo: bool,
    owner: Option<HWND>,
) -> Result<bool> {
    // SAFETY: COM calls on objects created here; the caller's thread has COM initialized and
    // each `name` outlives its call, which copies it.
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL as u32)?;
        let flags = match record_undo {
            true => FOF_ALLOWUNDO | FOFX_ADDUNDORECORD,
            false => 0,
        };
        op.SetOperationFlags(flags as u32).ok()?;
        if let Some(h) = owner {
            let _ = op.SetOwnerWindow(h);
        }
        for (path, new) in files {
            let name = path_wide(Path::new(new.file_name().unwrap_or_default()));
            op.RenameItem(&shell_item(path)?, PCWSTR(name.as_ptr()), None)
                .ok()?;
        }
        // Declining the prompt fails the operation too: report that as a cancel, not an error.
        let performed = op.PerformOperations();
        if op.GetAnyOperationsAborted().is_ok_and(|b| b.as_bool()) {
            return Ok(false);
        }
        performed.ok()?;
        Ok(true)
    }
}

/// `path` for a file API: as is when short, beyond that in the `\\?\` form `std::fs` uses
/// (`\\?\C:\…`, `\\?\UNC\server\share\…`), without which the call fails on a long path. The
/// threshold is std's: 248 UTF-16 units including the NUL (the limit for a folder). A name that
/// ends in a dot or a space (`x...`, made outside Explorer) also needs that form: Win32 drops
/// those when it normalises a path, and then finds no such file.
fn long_path_wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Prefix};
    let plain = path_wide(path);
    let odd_name = path
        .components()
        .any(|c| matches!(c, Component::Normal(n) if n.to_string_lossy().ends_with(['.', ' '])));
    if plain.len() < 248 && !odd_name {
        return plain;
    }
    // The prefix turns normalisation off, so the path must be absolute and clean first. An
    // absolute one with such a name is taken as it is: normalising it would drop them again.
    let abs = if odd_name && path.is_absolute() {
        PathBuf::from(path.to_string_lossy().replace('/', "\\"))
    } else {
        std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
    };
    let abs_w: Vec<u16> = abs.as_os_str().encode_wide().collect();
    let mut w: Vec<u16> = r"\\?\".encode_utf16().collect();
    match abs.components().next() {
        Some(Component::Prefix(p)) => match p.kind() {
            Prefix::Disk(_) => w.extend(&abs_w),
            // `\\server\share\…` keeps one of its leading backslashes.
            Prefix::UNC(..) => {
                w.extend("UNC".encode_utf16());
                w.extend(&abs_w[1..]);
            }
            _ => return plain,
        },
        _ => return plain,
    }
    w.push(0);
    w
}

/// Renames `from` to `to`. `std::fs::rename` replaces a file already at `to`; this fails with
/// `ErrorKind::AlreadyExists` instead, so a rename never overwrites another file.
pub fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    let (from, to) = (long_path_wide(from), long_path_wide(to));
    // SAFETY: plain FFI call; both strings are NUL-terminated and outlive it.
    let ok = unsafe { MoveFileExW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr()), 0) };
    if ok.as_bool() {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// On some Windows 10 desktops the Recycle Bin's default verb brings up a "no association"
/// dialog (GitHub #394). Explorer opens the folder when it is asked directly. This is the second
/// try: the first one names the fence's monitor for the folder's window (feedback #164).
fn recycle_bin_launch(path: &Path, verb: Option<&str>) -> Option<(PathBuf, &'static str)> {
    if verb.is_some() || !is_recycle_bin_path(path) {
        return None;
    }
    let explorer = PathBuf::from(crate::crashlog::windows_dir()).join("explorer.exe");
    explorer
        .is_absolute()
        .then_some((explorer, "shell:RecycleBinFolder"))
}

/// Opens an item with the shell (default verb), or runs `verb` (`"runas"`, `"properties"`,
/// `"openas"`…). A file or a namespace item goes in as its id list, as Explorer opens it: as a
/// path, one without an extension (a folder `Foo`, a file `README`) was completed with `.com`,
/// `.exe`, `.bat`, `.lnk`… first, so a `Foo.lnk` beside it opened instead (feedback #51).
pub fn shell_execute(path: &Path, verb: Option<&str>, owner: Option<HWND>) -> Result<()> {
    // Feedback #384: the Store edition is a package's process, and to such a process Windows
    // refuses a program that asks for administrator rights together with uiAccess (Lenovo
    // Legion Toolkit 2.36 and later): its box "The request is not supported", then the open
    // ends as cancelled. Explorer's own process opens it: the UAC prompt comes to the front
    // then, while the prompt of a rundll32 child waits in the taskbar (measured with UAC
    // asking), which is left for when Explorer cannot be asked.
    if verb.is_none()
        && crate::process::is_packaged()
        && let Some((program, asks)) = program_asks(path)
        && asks.refused_to_a_package()
    {
        let asked = run_verb_in_explorer(path, "open");
        let by_explorer = asked.is_ok();
        let outcome =
            asked.or_else(|_| shell_execute_outside(path).map_err(windows_core::Error::from));
        let place = path_place(&program);
        tracing::info!(
            place,
            by_explorer,
            started = outcome.is_ok(),
            error = outcome.as_ref().err().map(|e| e.to_string()),
            "open: the program asks for administrator rights with uiAccess; Windows refuses that to the Store edition, a package's process (its box: The request is not supported), so Explorer's own process opens it (by_explorer: false, Explorer could not be asked and a rundll32 child opens it)"
        );
        return outcome;
    }
    let file = path_wide(path);
    let verb_w = verb.map(to_wide);
    let mut pidl: LPITEMIDLIST = std::ptr::null_mut();
    if path.is_absolute() || is_namespace_path(path) {
        // SAFETY: the string outlives the call; the id list is freed below. A path the shell
        // cannot parse (gone) goes in as a path, so Windows reports it as before.
        let _ =
            unsafe { SHParseDisplayName(PCWSTR(file.as_ptr()), None, &mut pidl, SFGAOF(0), None) };
    }
    // The folder the file is in becomes the working directory of what starts, as a double-click
    // on Windows' desktop gives it (a shortcut's own "Start in" still wins). Without it a
    // program, a batch file and a shortcut without "Start in" started in PecoFence's own current
    // directory, where a script's relative paths find nothing (stress round 2026-11-27).
    let dir_w = path
        .is_absolute()
        .then(|| path.parent())
        .flatten()
        .map(path_wide);
    tracing::debug!(
        verb = verb.unwrap_or("default"),
        by_id_list = !pidl.is_null(),
        in_its_folder = dir_w.is_some(),
        "shell_execute"
    );
    // The monitor the open is asked from is named to Windows, as its own desktop names the
    // monitor of the icon: the owner's (a fence, or the hidden window made at the place the
    // open comes from), else the pointer's. File Explorer opens a folder's window on the
    // monitor named and on the primary monitor when none is named; the owner, the pointer
    // and the window's last place do not count (measured on Windows Server 2022, the
    // Windows 10 desktop, feedback #164: with a small primary monitor beside a big one,
    // every folder opened from a fence on the big one came up on the small one, each time
    // anew). A program's first window already follows the owner's monitor.
    const SEE_MASK_HMONITOR: u32 = 0x0020_0000; // not in the generated bindings
    let monitor = match owner {
        Some(owner) => crate::monitors::monitor_from_window(owner),
        None => {
            let at = crate::window::cursor_pos();
            crate::monitors::monitor_from_point(at.x, at.y)
        }
    };
    if let Some(on) = crate::monitors::query(monitor) {
        tracing::info!(
            by_owner = owner.is_some(),
            primary = on.primary,
            left = on.bounds.left,
            top = on.bounds.top,
            width = on.bounds.right - on.bounds.left,
            height = on.bounds.bottom - on.bounds.top,
            dpi = on.dpi,
            "open: the monitor named to Windows for the window that opens (by_owner: the monitor of the window the open is asked from, else the pointer's); a folder's window opens on it"
        );
    }
    let bin_in_explorer = recycle_bin_launch(path, verb);
    let quiet = if bin_in_explorer.is_some() {
        SEE_MASK_FLAG_NO_UI
    } else {
        0
    };
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: (SEE_MASK_INVOKEIDLIST | SEE_MASK_NOASYNC | quiet) as u32 | SEE_MASK_HMONITOR,
        hwnd: owner.unwrap_or_default(),
        Anonymous: SHELLEXECUTEINFOW_0 {
            hMonitor: HANDLE(monitor.0),
        },
        lpVerb: verb_w
            .as_ref()
            .map(|v| PCWSTR(v.as_ptr()))
            .unwrap_or(PCWSTR::null()),
        lpFile: if pidl.is_null() {
            PCWSTR(file.as_ptr())
        } else {
            PCWSTR::null()
        },
        lpDirectory: dir_w
            .as_ref()
            .map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        lpIDList: pidl.cast(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // SAFETY: all referenced buffers outlive the call.
    let mut result = unsafe { ShellExecuteExW(&mut info).ok() };
    if !pidl.is_null() {
        // SAFETY: the id list came from SHParseDisplayName and is freed once.
        unsafe { ILFree(Some(pidl)) };
    }
    if let (Err(error), Some((exe, folder))) = (&result, &bin_in_explorer) {
        let (exe, folder) = (path_wide(exe), to_wide(folder));
        info.fMask = SEE_MASK_NOASYNC as u32 | SEE_MASK_HMONITOR;
        info.lpIDList = std::ptr::null_mut();
        info.lpFile = PCWSTR(exe.as_ptr());
        info.lpParameters = PCWSTR(folder.as_ptr());
        let refused = error.to_string();
        // SAFETY: as above; the id list is no longer named.
        result = unsafe { ShellExecuteExW(&mut info).ok() };
        tracing::info!(
            error = refused,
            started = result.is_ok(),
            "open: the Recycle Bin does not open by its default verb here, File Explorer is asked for its folder"
        );
    }
    result
}

/// What a program's manifest asks Windows for when the program starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgramAsks {
    /// Administrator rights (`requireAdministrator`, or `highestAvailable`, which is the
    /// same for an administrator).
    pub admin: bool,
    /// `uiAccess="true"`: it may drive the windows of programs with more rights.
    pub ui_access: bool,
}

impl ProgramAsks {
    fn of(manifest: &str) -> Self {
        let level = manifest.find("requestedExecutionLevel").map(|at| {
            let element = &manifest[at..];
            &element[..element.find('>').unwrap_or(element.len())]
        });
        let asks = |name: &str, values: &[&str]| {
            level
                .and_then(|element| attribute(element, name))
                .is_some_and(|v| values.iter().any(|w| v.eq_ignore_ascii_case(w)))
        };
        Self {
            admin: asks("level", &["requireAdministrator", "highestAvailable"]),
            ui_access: asks("uiAccess", &["true"]),
        }
    }

    /// Windows refuses to start the program for a process that has a package identity, with
    /// its box "The request is not supported". Measured (feedback #384, Windows Server 2025
    /// build 26100 and Windows 11 build 26300) with a process that has the Store edition's
    /// package identity: Lenovo Legion Toolkit 2.38 and test programs that ask for
    /// `requireAdministrator` or `highestAvailable` with uiAccess are refused, whether
    /// they name a package of their own or not; a program that asks for administrator rights
    /// without uiAccess starts, and so does one with uiAccess and no administrator rights
    /// (Windows' On-Screen Keyboard), which is refused in its turn when the "runas" verb
    /// elevates it ([`run_as_admin_file`]). A process without a package identity, a child of
    /// the packaged one included, starts every one of them.
    pub fn refused_to_a_package(&self) -> bool {
        self.admin && self.ui_access
    }
}

/// The value of the attribute `name` in the text of one XML element.
fn attribute<'a>(element: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = element;
    while let Some(at) = rest.find(name) {
        rest = &rest[at + name.len()..];
        if let Some(value) = rest.trim_start().strip_prefix('=') {
            let value = value.trim_start();
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let value = &value[1..];
            return value.find(quote).map(|end| &value[..end]);
        }
    }
    None
}

/// The program that `path` (a program, or a shortcut to one) starts, and what its manifest
/// asks for. None for every other file and for a program without a manifest. The program's
/// file is opened for it: call it off the UI thread.
pub fn program_asks(path: &Path) -> Option<(PathBuf, ProgramAsks)> {
    let is = |p: &Path, ext: &str| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext));
    let program = match path {
        p if is(p, "exe") => p.to_path_buf(),
        p if is(p, "lnk") => shortcut_target_expanded(p).filter(|t| is(t, "exe"))?,
        _ => return None,
    };
    let asks = ProgramAsks::of(&program_manifest(&program)?);
    Some((program, asks))
}

/// The manifest in the resources of the program at `exe` (the one Windows reads when it
/// starts the program), as text. The file is mapped as data: nothing of it runs.
fn program_manifest(exe: &Path) -> Option<String> {
    windows_core::link!("kernel32.dll" "system" fn FreeLibrary(module: HMODULE) -> windows_core::BOOL);
    // LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE; the manifest's resource type
    // (RT_MANIFEST) and the id a program's own manifest has.
    const AS_DATA: u32 = 0x2 | 0x20;
    const MANIFEST: usize = 24;
    const OF_PROGRAM: usize = 1;
    let file = path_wide(exe);
    // SAFETY: the file is mapped for its resources only; the resource's bytes are copied
    // before the mapping is given back.
    unsafe {
        let module = LoadLibraryExW(PCWSTR(file.as_ptr()), None, AS_DATA);
        if module.0.is_null() {
            return None;
        }
        let found = FindResourceW(
            Some(module),
            PCWSTR(OF_PROGRAM as *const u16),
            PCWSTR(MANIFEST as *const u16),
        );
        let text = (!found.0.is_null())
            .then(|| {
                let size = SizeofResource(Some(module), found) as usize;
                let data = LockResource(LoadResource(Some(module), found)) as *const u8;
                (!data.is_null() && size > 0).then(|| {
                    String::from_utf8_lossy(std::slice::from_raw_parts(data, size)).into_owned()
                })
            })
            .flatten();
        let _ = FreeLibrary(module);
        text
    }
}

/// Whether Windows has the "runas" verb for files of `path`'s type: programs, batch files and
/// management consoles (`.exe`, `.bat`, `.cmd`, `.msc`, …), the types Explorer's own menu
/// shows "Run as administrator" for; an installer package (`.msi`), a document and a folder have
/// none. Read from the file association in the registry: no shell extension is loaded for it.
fn has_runas_verb(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let assoc = to_wide(&format!(".{ext}"));
    let verb = to_wide("runas");
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: COM calls on a live object; the strings and the buffer outlive the calls, and
    // `len` is the buffer's length.
    unsafe {
        AssocCreate::<IQueryAssociations>(CLSID_QueryAssociations).is_ok_and(|qa| {
            qa.Init(ASSOCF::default(), PCWSTR(assoc.as_ptr()), None, None)
                .is_ok()
                && qa
                    .GetString(
                        ASSOCF::default(),
                        ASSOCSTR_COMMAND,
                        PCWSTR(verb.as_ptr()),
                        Some(PWSTR(buf.as_mut_ptr())),
                        &mut len,
                    )
                    .is_ok()
        })
    }
}

/// Whether Windows can start `path` with its "runas" verb, as far as that is decided without a
/// menu: a file whose type has the verb (see [`has_runas_verb`]: the files Explorer's own menu
/// offers "Run as administrator" for), or a shortcut to such a file. Reading a shortcut's target
/// reads the link file; one that is only online is not read (reading it would download it, on
/// the UI thread that builds the menu). Whether a shortcut to a packaged app
/// ([`is_app_shortcut`]) may be elevated is not answered here: that app's own menu decides it
/// (Windows Terminal can, many Store apps cannot), and `pecofence.exe` reads it from the verbs
/// of the menu the shell helper built.
pub fn can_run_as_admin_file(path: &Path) -> bool {
    has_runas_verb(path)
        || (path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
            && file_attributes(path) & ATTRS_NOT_HERE == 0
            && shortcut_target_expanded(path).is_some_and(|t| has_runas_verb(&t)))
}

/// True when `path` is a shortcut to a packaged app: no file target, an item of the AppsFolder
/// instead. Reads the link file; no menu extension is loaded for it.
pub fn is_app_shortcut(path: &Path) -> bool {
    match shortcut_app_idlist(path) {
        Some(pidl) => {
            // SAFETY: the id list came from `GetIDList` and is freed once.
            unsafe { ILFree(Some(pidl)) };
            true
        }
        None => false,
    }
}

/// The id list a `.lnk` points at when its target is a shell item rather than a file: a packaged
/// app in the AppsFolder, whose file-system path is empty. `None` for a shortcut with a normal
/// file target, one that is only online, or one that cannot be read. The caller frees the
/// returned id list with [`ILFree`].
fn shortcut_app_idlist(path: &Path) -> Option<*const ITEMIDLIST> {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        || file_attributes(path) & ATTRS_NOT_HERE != 0
    {
        return None;
    }
    // A shortcut with a real file target is launched by that target, not as a shell item.
    if shortcut_target_expanded(path).is_some() {
        return None;
    }
    let link = load_shortcut(path)?;
    // SAFETY: COM call on a live shortcut; the id list is handed to the caller to free.
    let pidl = unsafe { link.GetIDList() }.ok()?;
    (!pidl.is_null()).then_some(pidl as *const ITEMIDLIST)
}

/// True when `error` is Windows' "the user cancelled": a refused UAC prompt, or a file
/// operation's dismissed prompt.
pub fn is_user_cancelled(error: &windows_core::Error) -> bool {
    error.code() == E_CANCELLED
}

/// Starts `path` with Windows' administrator prompt (the shell's "runas" verb). PecoFence is not
/// elevated itself, and nothing is recorded to run the program elevated later: every call asks
/// through UAC, and a refused prompt fails with [`is_user_cancelled`]'s code.
///
/// A `.lnk` to a file is resolved first, so its target starts with the shortcut's own arguments
/// and working directory, as Explorer's "Run as administrator" on that shortcut does; any other
/// file starts by its path, in its own folder. No file goes in as its id list
/// ([`shell_execute`]): the shell asks the item's menu for the verb then and loads every menu
/// extension into this process. A shortcut to a packaged app ([`is_app_shortcut`]) has no other
/// way than that menu, so the shell helper starts it in a process of its own
/// ([`run_app_shortcut_as_admin`]).
///
/// The Store edition and a program with uiAccess (feedback #384): to a process that has a
/// package identity Windows starts no such program elevated, with its box "The request is not
/// supported", whether the program's manifest asks for administrator rights or the verb does.
/// Explorer's own process runs the verb then ([`run_verb_in_explorer`]).
///
/// `Ok` names the way taken, for the log: `shortcut target`, `file` or `Explorer`.
pub fn run_as_admin_file(path: &Path, owner: Option<HWND>) -> Result<&'static str> {
    if crate::process::is_packaged() && program_asks(path).is_some_and(|(_, asks)| asks.ui_access) {
        return run_verb_in_explorer(path, "runas").map(|()| "Explorer");
    }
    if let Some((target, arguments, directory)) = shortcut_launch_info(path, owner)? {
        return execute_elevated(&target, arguments.as_deref(), directory.as_deref(), owner)
            .map(|()| "shortcut target");
    }
    execute_elevated(path, None, path.parent(), owner).map(|()| "file")
}

/// 以管理员身份运行 for a shortcut to a packaged app, as the shell helper runs it in a process
/// of its own: the "runas" verb of the app's own menu, which loads every menu extension.
/// `Ok(false)`: `path` is no such shortcut, or the app does not offer the verb (it cannot be
/// elevated). A refused UAC prompt is an error with [`is_user_cancelled`]'s code.
pub fn run_app_shortcut_as_admin(path: &Path, owner: HWND, at: POINT) -> Result<bool> {
    let Some(pidl) = shortcut_app_idlist(path) else {
        return Ok(false);
    };
    let ran = crate::shell_menu::ShellContextMenu::for_idlist(pidl).and_then(|menu| {
        if !menu.has_verb("runas") {
            return Ok(false);
        }
        menu.invoke_verb("runas", owner, at, false).map(|()| true)
    });
    // SAFETY: the id list came from `GetIDList` and is freed once.
    unsafe { ILFree(Some(pidl)) };
    ran
}

/// `runas` on a file by its path, with the arguments and working directory a shortcut keeps. For
/// a file that is no program (a batch file, a management console) Windows runs the command its
/// type has registered for the verb.
fn execute_elevated(
    program: &Path,
    arguments: Option<&str>,
    directory: Option<&Path>,
    owner: Option<HWND>,
) -> Result<()> {
    let file = path_wide(program);
    let verb = to_wide("runas");
    let arguments = arguments.map(to_wide);
    let directory = directory.map(path_wide);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC as u32,
        hwnd: owner.unwrap_or_default(),
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: arguments
            .as_ref()
            .map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())),
        lpDirectory: directory
            .as_ref()
            .map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // SAFETY: all referenced buffers outlive the call.
    unsafe { ShellExecuteExW(&mut info) }.ok()
}

/// What a shortcut starts, for [`run_as_admin_file`]: its target (environment variables expanded),
/// its command-line arguments and its working directory. None for a file that is no `.lnk` or
/// cannot be read as one.
///
/// A target that is no longer where the shortcut says (moved or renamed) is looked for by
/// Windows, as for a double-click and for Explorer's own "Run as administrator": found, the
/// program starts from its new place and the shortcut is corrected; not found, Windows shows
/// its "Problem with Shortcut" box (owned by `owner`) and the answer is
/// [`is_user_cancelled`]'s code.
fn shortcut_launch_info(
    path: &Path,
    owner: Option<HWND>,
) -> Result<Option<(PathBuf, Option<String>, Option<PathBuf>)>> {
    // Not in the generated bindings.
    const SLR_UPDATE: u32 = 0x0004;
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
    {
        return Ok(None);
    }
    let Some(link) = load_shortcut(path) else {
        return Ok(None);
    };
    let Some(mut target) = shortcut_path(&link, 0).map(PathBuf::from) else {
        return Ok(None);
    };
    if !target.exists() {
        // SAFETY: COM call on a live shortcut; the window handle may be null.
        let hr = unsafe { link.Resolve(owner.unwrap_or_default(), SLR_UPDATE) };
        let found = shortcut_path(&link, 0)
            .map(PathBuf::from)
            .filter(|_| hr == S_OK);
        tracing::info!(
            found = found.is_some(),
            hr = hr.0,
            "run as administrator: the shortcut's target is not where the shortcut says; Windows looked for it"
        );
        match found {
            Some(now) => target = now,
            None => return Err(E_CANCELLED.into()),
        }
    }
    // SAFETY: the buffers are sized, NUL-terminated, and live for the calls.
    let (arguments, directory) = unsafe {
        // As long as a command line can be: a program must not start as administrator with
        // only the first part of its arguments.
        let mut args = vec![0u16; 32768];
        let arguments = link
            .GetArguments(PWSTR(args.as_mut_ptr()), args.len() as i32)
            .ok()
            .ok()
            .map(|_| crate::wide::from_wide(&args).trim().to_string())
            .filter(|a| !a.is_empty());
        let mut dir = [0u16; 1024];
        let directory = link
            .GetWorkingDirectory(PWSTR(dir.as_mut_ptr()), dir.len() as i32)
            .ok()
            .ok()
            .map(|_| expand_env(crate::wide::from_wide(&dir).trim()))
            .filter(|d| !d.is_empty())
            .map(PathBuf::from);
        (arguments, directory)
    };
    Ok(Some((target, arguments, directory)))
}

/// Whether `path` lies where the Store edition, installed on another drive, sees its own data
/// instead of the real folders: `<that drive>:\Users\<this user's profile name>\AppData\...`.
/// Windows keeps a packaged program's data for that drive in `<drive>:\WpSystem\<SID>\AppData`
/// and shows it to the program at that path (measured in a test guest, GitHub #244), so a
/// program installed under such a folder is "not there" for PecoFence and only for it.
pub fn under_package_view_of_appdata(path: &Path) -> bool {
    let profile = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let Some(name) = profile.as_deref().and_then(Path::file_name) else {
        return false;
    };
    let system = std::env::var("SystemDrive").unwrap_or_default();
    in_appdata_view(path, &name.to_string_lossy(), &system)
}

/// [`under_package_view_of_appdata`] for a given profile folder name and system drive (`C:`).
fn in_appdata_view(path: &Path, profile_name: &str, system_drive: &str) -> bool {
    let text = path.to_string_lossy().to_lowercase();
    let tail = format!(r":\users\{}\appdata\", profile_name.to_lowercase());
    system_drive.len() == 2
        && !text.starts_with(&system_drive.to_lowercase())
        && text.get(1..).is_some_and(|rest| rest.starts_with(&tail))
}

/// Opens `path` with the shell in a `rundll32` process of its own. A program the Store edition
/// starts runs outside its package and sees the real folders (see
/// [`under_package_view_of_appdata`]), so a shortcut to a program installed there opens as it
/// does from Explorer.
pub fn shell_execute_outside(path: &Path) -> std::io::Result<()> {
    let windows =
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    std::process::Command::new(windows.join("System32").join("rundll32.exe"))
        .arg("shell32.dll,ShellExec_RunDLL")
        .arg(path)
        .spawn()
        .map(drop)
}

/// Has Explorer's own process run `verb` (`"properties"`, `"opencontaining"`) on `path`, as if the user had chosen
/// it on Explorer's desktop: the desktop's shell view hands out Explorer's `Shell.Application`,
/// whose `ShellExecute` runs there. For an item the Store edition cannot see itself
/// ([`under_package_view_of_appdata`], GitHub #244): Explorer is outside the package, and
/// what it shows is its own window. COM must be initialized on the calling thread; the calls
/// wait for Explorer, so not on the UI thread.
pub fn run_verb_in_explorer(path: &Path, verb: &str) -> Result<()> {
    // SAFETY: COM calls on interfaces this function owns; every result is checked.
    unsafe {
        let explorer = explorer_application()?;
        // What Explorer shows for it (a window, the UAC prompt) may come to the front as
        // after a click here.
        crate::window::allow_foreground(crate::desktop::window_pid(crate::desktop::shell_window()));
        let run = |directory: &VARIANT| {
            with_text(verb, |operation| {
                explorer.ShellExecute(
                    &windows_core::BSTR::from(path.to_string_lossy().as_ref()),
                    &VARIANT::default(),
                    directory,
                    operation,
                    &VARIANT::default(),
                )
            })
        };
        // The file's folder is where a program starts, as from a double-click (a shortcut's
        // own "Start in" wins).
        match path.parent() {
            Some(dir) if path.is_absolute() => with_text(&dir.to_string_lossy(), run),
            _ => run(&VARIANT::default()),
        }
        .ok()
    }
}

/// File Explorer's own `Shell.Application`: the desktop's shell view hands it out, and what
/// is asked of it runs in Explorer's process, outside the Store edition's package. COM must be
/// initialized on the calling thread; the calls wait for Explorer, so not on the UI thread.
unsafe fn explorer_application() -> Result<IShellDispatch2> {
    // SAFETY: COM calls on interfaces this function owns; every result is checked.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL as u32)?;
        // CSIDL_DESKTOP is 0: an integer VARIANT of 0, and an empty one for the root.
        let mut desktop = VARIANT::default();
        (*desktop.Anonymous.Anonymous).vt = VARTYPE(VT_I4 as u16);
        let mut hwnd = 0i32;
        let view = windows
            .FindWindowSW(
                &desktop,
                &VARIANT::default(),
                SWC_DESKTOP,
                &mut hwnd,
                SWFO_NEEDDISPATCH,
            )?
            .cast::<IServiceProvider>()?
            .QueryService::<IShellBrowser>(&SID_STopLevelBrowser)?
            .QueryActiveShellView()?;
        view.GetItemObject::<IDispatch>(SVGIO_BACKGROUND)?
            .cast::<IShellFolderViewDual>()?
            .Application()?
            .cast()
    }
}

/// `call` with `text` as a string VARIANT, which is freed afterwards.
unsafe fn with_text<R>(text: &str, call: impl FnOnce(&VARIANT) -> R) -> R {
    let mut variant = VARIANT::default();
    // SAFETY: the VARIANT owns the one string it is given, and VariantClear frees it.
    unsafe {
        (*variant.Anonymous.Anonymous).vt = VARTYPE(VT_BSTR as u16);
        (*variant.Anonymous.Anonymous).Anonymous.bstrVal =
            std::mem::ManuallyDrop::new(windows_core::BSTR::from(text));
        let result = call(&variant);
        let _ = VariantClear(&mut variant);
        result
    }
}

/// Has File Explorer delete `paths` as its own Delete key does (to the Recycle Bin, with its
/// questions), one operation per folder, and returns when Explorer is done. A delete for good
/// (`permanent`) is Explorer's to decide by the Shift key, and the log says so. For the Store
/// edition: Windows' step for an administrator's permission ends with "Class not registered"
/// in a process with a package's identity (feedback #380, #345), and Explorer has none.
fn delete_in_explorer(paths: &[PathBuf], permanent: bool) -> Result<bool> {
    if permanent {
        // Explorer's Delete cannot be told "for good": Explorer goes by the Shift key at the
        // moment it gets the operation, as on its own desktop. Held, it asks whether to
        // delete for good; let go by then, the items go to the Recycle Bin.
        const VK_SHIFT: i32 = 0x10;
        // SAFETY: plain FFI call.
        let shift_held = unsafe { GetAsyncKeyState(VK_SHIFT) } < 0;
        tracing::info!(
            count = paths.len(),
            shift_held,
            "delete for good handed to File Explorer: with Shift still held it asks and deletes for good, else the items go to the Recycle Bin (shift_held: at this moment; Explorer reads the key a moment later)"
        );
    }
    // SHCONTF_FOLDERS, SHCONTF_NONFOLDERS, SHCONTF_INCLUDEHIDDEN.
    const EVERY_ITEM: i32 = 0x20 | 0x40 | 0x80;
    let mut folders: Vec<(&Path, Vec<String>)> = Vec::new();
    for path in paths {
        let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
            continue;
        };
        let name = name.to_string_lossy().into_owned();
        match folders.iter_mut().find(|(d, _)| *d == dir) {
            Some((_, names)) => names.push(name),
            None => folders.push((dir, vec![name])),
        }
    }
    // SAFETY: COM calls on interfaces this function owns; every result is checked.
    unsafe {
        let explorer = explorer_application()?;
        // Explorer's question comes to the front when this process had it.
        crate::process::allow_foreground_handoff();
        for (dir, names) in folders {
            let folder = with_text(&dir.to_string_lossy(), |dir| explorer.NameSpace(dir))?;
            // One operation for the folder's items, so that Windows asks once for all of
            // them: the folder's list narrowed to their names. A name with `;` would split
            // the filter, and a list that came out shorter would leave an item behind: those
            // go item by item.
            let list: FolderItems3 = folder.Items()?.cast()?;
            let one_list = names.len() > 1
                && !names.iter().any(|name| name.contains(';'))
                && list
                    .Filter(EVERY_ITEM, &windows_core::BSTR::from(names.join(";")))
                    .is_ok()
                && list.Count().is_ok_and(|n| n as usize == names.len());
            if one_list {
                with_text("delete", |verb| {
                    list.InvokeVerbEx(verb, &VARIANT::default())
                })
                .ok()?;
                continue;
            }
            for name in &names {
                let item = folder.ParseName(&windows_core::BSTR::from(name.as_str()))?;
                with_text("delete", |verb| item.InvokeVerb(verb)).ok()?;
            }
        }
    }
    Ok(paths.iter().any(|path| !path.exists()))
}

/// Has File Explorer rename `path` to `new_name` (the complete file name), with its
/// questions, and returns when Explorer is done: see [`delete_in_explorer`]. False when the
/// file still has its name (the person said no).
fn rename_in_explorer(path: &Path, new_name: &str) -> Result<bool> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(E_INVALIDARG.into());
    };
    let name = name.to_string_lossy();
    // Explorer takes a name as its own name box does: without the extension it hides for
    // this item, which it then keeps. A new name that changes a hidden extension cannot be
    // said that way.
    let hidden = display_name(path)
        .and_then(|shown| name.strip_prefix(shown.as_str()).map(str::to_string))
        .unwrap_or_default();
    let cut = new_name.len().saturating_sub(hidden.len());
    let keeps_hidden = new_name
        .get(cut..)
        .is_some_and(|end| end.eq_ignore_ascii_case(&hidden));
    if !keeps_hidden {
        return Err(E_INVALIDARG.into());
    }
    // SAFETY: COM calls on interfaces this function owns; every result is checked.
    unsafe {
        let explorer = explorer_application()?;
        crate::process::allow_foreground_handoff();
        let folder = with_text(&dir.to_string_lossy(), |dir| explorer.NameSpace(dir))?;
        folder
            .ParseName(&windows_core::BSTR::from(&*name))?
            .SetName(&windows_core::BSTR::from(&new_name[..cut]))
            .ok()?;
    }
    // The same name in another case: the old path still answers.
    let renamed = path.with_file_name(new_name).exists();
    Ok(renamed && (!path.exists() || name.eq_ignore_ascii_case(new_name)))
}

#[link(name = "shlwapi")]
unsafe extern "system" {
    // Not in the generated bindings.
    fn AssocIsDangerous(assoc: PCWSTR) -> windows_core::BOOL;
}

#[link(name = "shell32")]
unsafe extern "system" {
    // Not in the generated bindings.
    fn SHObjectProperties(
        hwnd: HWND,
        object_type: u32,
        object_name: PCWSTR,
        property_page: PCWSTR,
    ) -> windows_core::BOOL;
}

/// Opens the property sheet of the file or folder `path`, as 属性 does, without the item's
/// menu: the `properties` verb goes through that menu, and the shell loads every menu
/// extension for it. For when the Windows part of the item menus is off after a crash in one.
/// False when the sheet could not be opened.
pub fn show_properties_sheet(path: &Path, owner: HWND) -> bool {
    const SHOP_FILEPATH: u32 = 2;
    let file = path_wide(path);
    // SAFETY: the string is NUL-terminated and outlives the call.
    unsafe { SHObjectProperties(owner, SHOP_FILEPATH, PCWSTR(file.as_ptr()), PCWSTR::null()) }
        .as_bool()
}

/// Opens 属性 for `paths` at the screen point `at`, as the shell helper does in a process of
/// its own. The items go to Windows as a data object that carries the point ("Shell Object
/// Offsets"), which is how the `properties` verb of a menu hands on its invoke point: the
/// sheet's top left is at the point, moved into the work area where it would not fit, the
/// place PecoFence's sheets had when the verb ran in its own process. The items' menu is not
/// built, so of other programs only property sheet pages are loaded. The sheet runs on a
/// thread of Windows and takes no count on the process reference. A sheet of the same items
/// that is open already comes to the front where it is, and nothing else opens.
///
/// This PC and Network have no sheet: their 属性 is a window of another program, and only
/// [`show_properties_sheet`] opens it (the way above shows Windows' box "not available").
/// False when Windows could not be asked.
pub fn show_properties(paths: &[&Path], owner: HWND, at: POINT) -> bool {
    windows_core::link!("shell32.dll" "system" fn SHMultiFileProperties(data: *mut core::ffi::c_void, flags: u32) -> windows_core::HRESULT);
    static OFFSETS: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
    // `SFGAO_FILESYSTEM`: the user's folder among the desktop's own icons is a folder.
    let on_disk = |path: &Path| {
        let asked = shell_item(path).and_then(|item| {
            // SAFETY: COM call on a live item.
            unsafe { item.GetAttributes(SFGAOF(0x4000_0000)) }
        });
        asked.is_ok_and(|have| have.0 != 0)
    };
    if let [one] = paths
        && is_namespace_path(one)
        && !is_recycle_bin_path(one)
        && !on_disk(one)
    {
        return show_properties_sheet(one, owner);
    }
    let pidls = crate::shell_menu::id_lists_for(paths);
    // Windows makes the sheet, and the hidden window that places it, on a thread that knows
    // the system's DPI only, whatever this program is, and reads the point as that thread has
    // the screen. On a monitor of another scale our point names another place there: the
    // sheet stood 1.2 times as far from the screen's corner on a monitor of 125 % beside a
    // primary of 150 %, or at the primary's edge where that place was on no monitor.
    let (px, py) = (at.x, at.y);
    let (x, y) = crate::monitors::point_for_system_aware_thread(px, py).unwrap_or((px, py));
    tracing::info!(
        px,
        py,
        x,
        y,
        "properties: the point as the sheet's thread has it"
    );
    // The point, then each item's place relative to it (none: all at the point).
    let mut points = [x.to_le_bytes(), y.to_le_bytes()].concat();
    points.resize(8 * (pidls.len() + 1), 0);
    // SAFETY: the array copies the id lists, which are freed once below; the data object
    // lives until the call returns.
    unsafe {
        let data = SHCreateShellItemArrayFromIDLists(&pidls)
            .and_then(|items| items.BindToHandler::<_, IDataObject>(None, &BHID_DataObject));
        for pidl in pidls {
            ILFree(Some(pidl));
        }
        data.is_ok_and(|data| {
            let format = crate::dragdrop::registered_format("Shell Object Offsets", &OFFSETS);
            let format = crate::dragdrop::hglobal_format(format);
            if let Err(e) = crate::dragdrop::set_hglobal(&data, &format, &points) {
                tracing::warn!(error = %e, "properties: no point for the sheet, Windows places it");
            }
            SHMultiFileProperties(data.as_raw(), 0).is_ok()
        })
    }
}

/// Windows classes files of this extension (without the dot) as dangerous to open: programs,
/// scripts, shortcuts, installers and the like (`AssocIsDangerous`, what the "Open File -
/// Security Warning" asks about).
pub fn is_dangerous_type(ext: &str) -> bool {
    let ext = to_wide(&format!(".{ext}"));
    // SAFETY: the string outlives the call.
    unsafe { AssocIsDangerous(PCWSTR(ext.as_ptr())) }.as_bool()
}

/// Resolves a `.lnk` file's target path (raw, unexpanded), or `None`.
pub fn shortcut_target(path: &Path) -> Option<String> {
    shortcut_info(path).map(|(target, _)| target)
}

/// A `.lnk` file's target path with its environment variables expanded (the path the shell
/// opens), or `None`.
pub fn shortcut_target_expanded(path: &Path) -> Option<PathBuf> {
    let link = load_shortcut(path)?;
    shortcut_path(&link, 0).map(PathBuf::from)
}

/// What File Explorer's tip of a `.lnk` is made of: its comment (the description field, `None`
/// when empty) and the path it leads to (`None` for a link to something that is no file or
/// folder). `None` when the file cannot be read as a shortcut, and for a link file that is not
/// on this disk (a cloud file that is only online, offline storage): reading it would fetch
/// it, and the caller is the UI thread with the pointer resting on the icon.
pub fn shortcut_tip(path: &Path) -> Option<(Option<String>, Option<PathBuf>)> {
    let attrs = file_attributes(path);
    if attrs & ATTRS_NOT_HERE != 0 {
        tracing::debug!(
            attrs,
            "shortcut tip: the link file is not on this disk, not read"
        );
        return None;
    }
    let link = load_shortcut(path)?;
    // SAFETY: the buffer is sized and NUL-terminated.
    let comment = unsafe {
        let mut text = [0u16; 1024];
        link.GetDescription(PWSTR(text.as_mut_ptr()), text.len() as i32)
            .ok()
            .ok()
            .map(|_| crate::wide::from_wide(&text).trim().to_string())
            .filter(|c| !c.is_empty())
    };
    Some((comment, shortcut_path(&link, 0).map(PathBuf::from)))
}

/// A `.lnk`'s target path and its command-line arguments (`None` when it has none).
pub fn shortcut_info(path: &Path) -> Option<(String, Option<String>)> {
    let link = load_shortcut(path)?;
    let target = shortcut_path(&link, SLGP_RAWPATH)?;
    // SAFETY: the buffer is sized and NUL-terminated.
    unsafe {
        // Longer arguments come back truncated, which is enough to tell shortcuts apart.
        let mut args = [0u16; 1024];
        let arguments = link
            .GetArguments(PWSTR(args.as_mut_ptr()), args.len() as i32)
            .ok()
            .ok()
            .map(|_| crate::wide::from_wide(&args).trim().to_string())
            .filter(|a| !a.is_empty());
        Some((target, arguments))
    }
}

/// Reads shortcut `path`. A shortcut that is a cloud file only online is not read (None, as
/// for one that cannot be read): Windows would download it, and the caller would wait for that
/// (feedback #226: the log line about a shortcut's generic icon downloaded it).
fn load_shortcut(path: &Path) -> Option<IShellLinkW> {
    if is_online_only(path) {
        return None;
    }
    let w = path_wide(path);
    // SAFETY: standard IShellLink usage; the path is NUL-terminated and outlives the call.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = link.cast().ok()?;
        persist
            .Load(PCWSTR(w.as_ptr()), STGM_READ as u32)
            .ok()
            .ok()?;
        Some(link)
    }
}

/// The target path of a loaded `.lnk` (`SLGP_RAWPATH` in `flags` keeps environment variables),
/// or `None` when it has none.
fn shortcut_path(link: &IShellLinkW, flags: SLGP_FLAGS) -> Option<String> {
    let mut buf = [0u16; 1024];
    // SAFETY: the buffer is sized and NUL-terminated.
    unsafe {
        link.GetPath(
            PWSTR(buf.as_mut_ptr()),
            buf.len() as i32,
            core::ptr::null_mut(),
            flags,
        )
        .ok()
        .ok()?;
    }
    Some(crate::wide::from_wide(&buf)).filter(|t| !t.is_empty())
}

/// Creates the `.lnk` Explorer writes for "在当前位置创建快捷方式": `<name> - 快捷方式.lnk` in
/// `dir` pointing at `target` (a file or a folder), with a ` (2)` … suffix on collision. Returns
/// the shortcut's path. A target that is no absolute file-system path (the Start menu's
/// `{known-folder GUID}\Steam\steam.exe`) is refused: `SetPath` would write a link to nowhere.
pub fn create_shortcut(target: &Path, dir: &Path) -> Result<PathBuf> {
    if !target.is_absolute() && !is_namespace_path(target) {
        return Err(windows_core::Error::from_hresult(E_INVALIDARG));
    }
    // A drive's root has no file name: Explorer names its shortcut by the drive's display name
    // without the colon ("Windows (C) - Shortcut").
    let name = match target.file_name() {
        Some(n) => n.to_string_lossy().into_owned(),
        None => normal_display_name(target)
            .unwrap_or_default()
            .replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], ""),
    };
    let base = if target.is_dir() {
        name
    } else {
        target
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or(name)
    };
    // Named in the Windows display language, as Explorer names the shortcuts it makes: the
    // file stays on disk for every other program, whatever language PecoFence shows.
    use pecofence_core::i18n;
    let windows_language = i18n::Language::from_locale(crate::locale::ui_language());
    let path = unique_path(
        dir,
        &i18n::interpolate(
            i18n::text_in(windows_language, "{0} - 快捷方式"),
            std::slice::from_ref(&base),
        ),
        ".lnk",
    );
    let target_w = path_wide(target);
    let dir_w = target.parent().map(path_wide);
    let path_w = path_wide(&path);
    // SAFETY: standard IShellLink usage; all strings outlive the calls.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(PCWSTR(target_w.as_ptr())).ok()?;
        if let Some(d) = &dir_w {
            let _ = link.SetWorkingDirectory(PCWSTR(d.as_ptr()));
        }
        let persist: IPersistFile = link.cast()?;
        persist.Save(PCWSTR(path_w.as_ptr()), true).ok()?;
    }
    Ok(path)
}

/// `dir\<base><ext>`, or `dir\<base> (n)<ext>` for the first free n ≥ 2 (Explorer's collision
/// naming).
pub fn unique_path(dir: &Path, base: &str, ext: &str) -> PathBuf {
    let mut path = dir.join(format!("{base}{ext}"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{base} ({n}){ext}"));
        n += 1;
    }
    path
}

/// Reads a `.url` internet shortcut's URL.
pub fn url_shortcut_target(path: &Path) -> Option<String> {
    let text = url_file_text(path)?;
    text.lines()
        .find_map(|l| l.strip_prefix("URL=").map(|u| u.trim().to_string()))
}

#[cfg(test)]
mod app_data_tests {
    use super::*;

    fn known(dir: &str) -> impl FnOnce() -> std::result::Result<PathBuf, &'static str> {
        let dir = PathBuf::from(dir);
        move || Ok(dir)
    }

    #[test]
    fn the_variable_wins_and_windows_is_not_asked() {
        let asked = std::cell::Cell::new(false);
        let found = env_or_known(Some(r"C:\Users\a\AppData\Roaming".into()), || {
            asked.set(true);
            Ok::<_, &str>(PathBuf::from(r"D:\other"))
        });
        assert_eq!(
            found,
            Ok((
                PathBuf::from(r"C:\Users\a\AppData\Roaming"),
                AppDataFrom::Env
            ))
        );
        assert!(!asked.get());
    }

    #[test]
    fn without_the_variable_the_folder_is_the_one_windows_names() {
        let named = r"C:\Users\a\AppData\Roaming";
        let want = Ok((PathBuf::from(named), AppDataFrom::KnownFolder));
        assert_eq!(env_or_known(None, known(named)), want);
        // A variable that is there and empty names no folder.
        assert_eq!(env_or_known(Some("".into()), known(named)), want);
    }

    #[test]
    fn without_the_variable_and_without_a_named_folder_the_error_is_windows_own() {
        let found = env_or_known(None, || Err::<PathBuf, _>("0x80070002"));
        assert_eq!(found, Err("0x80070002"));
    }

    /// What the fallback rests on: Windows names the folders the variables name.
    #[test]
    fn windows_names_the_folders_of_the_variables() {
        let same = |var: &str, id: &GUID| {
            let env = PathBuf::from(std::env::var_os(var).unwrap());
            let named = known_folder_or_error(id).unwrap();
            assert_eq!(
                env.to_string_lossy().to_lowercase(),
                named.to_string_lossy().to_lowercase(),
                "{var}"
            );
        };
        same("APPDATA", &FOLDERID_ROAMING_APP_DATA);
        same("LOCALAPPDATA", &FOLDERID_LOCAL_APP_DATA);
        assert_eq!(roaming_app_data().unwrap().1, AppDataFrom::Env);
        assert_eq!(local_app_data().unwrap().1, AppDataFrom::Env);
    }
}

#[cfg(test)]
mod url_tests {
    use super::{url_shortcut_target, url_text};

    /// PowerShell 5.1 writes UTF-16 with a BOM; an ANSI file may hold bytes that are not UTF-8.
    #[test]
    fn url_target_reads_utf16_and_ansi_files() {
        let dir = std::env::temp_dir().join(format!("pecofence-url-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let utf16 = dir.join("utf16.url");
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "[InternetShortcut]\r\nURL=https://github.com/\r\n".encode_utf16() {
            bytes.extend(unit.to_le_bytes());
        }
        std::fs::write(&utf16, bytes).unwrap();
        // The URL ends in 桌面 in GBK. The bytes are read with a Chinese Windows' code page (936)
        // whatever this PC's is: where the system code page is UTF-8 (65001, "Beta: Use Unicode
        // UTF-8") they are not text, for Windows' own reading of the file too (GitHub #333).
        let gbk = b"[InternetShortcut]\r\nURL=https://example.com/\xd7\xc0\xc3\xe6\r\nIconFile=C:\\a.ico\r\n";
        let text = url_text(gbk.to_vec(), 936);
        assert!(
            text.contains("URL=https://example.com/桌面\r\n"),
            "{text:?}"
        );
        // The file itself goes through the system's code page: the URL is found in any.
        let ansi = dir.join("ansi.url");
        std::fs::write(&ansi, gbk).unwrap();
        assert_eq!(
            url_shortcut_target(&utf16).as_deref(),
            Some("https://github.com/")
        );
        let target = url_shortcut_target(&ansi).unwrap();
        assert!(target.starts_with("https://example.com/"), "{target:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod size_tests {
    use super::size_up_to;

    /// The Recycle Bin's size check: a folder weighs what it holds, not the 0 of its own entry
    /// (a copied folder larger than the bin passed the check and was then deleted for good).
    #[test]
    fn a_folder_counts_with_all_it_holds() {
        let dir = std::env::temp_dir().join(format!("pecofence-size-{}", std::process::id()));
        let inner = dir.join("a").join("b");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(dir.join("one.bin"), vec![0u8; 1000]).unwrap();
        std::fs::write(dir.join("a").join("two.bin"), vec![0u8; 2000]).unwrap();
        std::fs::write(inner.join("three.bin"), vec![0u8; 3000]).unwrap();
        assert_eq!(size_up_to(&dir, u64::MAX), 6000);
        assert_eq!(size_up_to(&dir.join("one.bin"), u64::MAX), 1000);
        // The walk stops once it is past the limit: some number above it.
        assert!(size_up_to(&dir, 1500) > 1500);
        assert_eq!(size_up_to(&dir.join("gone"), u64::MAX), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod busy_tests {
    use super::file_busy;

    /// Busy while another handle may write the file or shares no reading; free once closed, and
    /// while it is only being read.
    #[test]
    fn a_file_open_for_writing_is_busy() {
        use std::os::windows::fs::OpenOptionsExt;
        let path = std::env::temp_dir().join(format!("pecofence-busy-{}.exe", std::process::id()));
        std::fs::write(&path, b"MZ").unwrap();
        assert!(!file_busy(&path));
        let writer = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        assert!(file_busy(&path));
        drop(writer);
        let reader = std::fs::File::open(&path).unwrap();
        assert!(!file_busy(&path));
        drop(reader);
        let exclusive = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        assert!(file_busy(&path));
        drop(exclusive);
        assert!(!file_busy(&path));
        let _ = std::fs::remove_file(&path);
        // A missing file is not busy: the shell's own answer counts then.
        assert!(!file_busy(&path));
    }
}

#[cfg(test)]
mod place_tests {
    use super::path_place;
    use std::path::Path;

    #[test]
    fn places_are_fixed_words() {
        assert_eq!(path_place(Path::new(r"\\server\share\Jane\a.txt")), "unc");
        assert_eq!(path_place(Path::new(r"\\?\UNC\server\share\a.txt")), "unc");
        let long = format!(r"\\server\share\{}", "x".repeat(300));
        assert_eq!(path_place(Path::new(&long)), "unc+long");
        let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let packaged = format!(r"{system}\Users\jane\AppData\Local\Packages\x\LocalCache\a.json");
        assert_eq!(path_place(Path::new(&packaged)), "fixed+system+package");
        // The Public Desktop, where a delete asks for an administrator.
        if let Ok(public) = std::env::var("PUBLIC") {
            let shared = format!(r"{public}\Desktop\a.lnk");
            assert!(
                path_place(Path::new(&shared)).ends_with("+public"),
                "{shared}"
            );
        }
        assert_eq!(path_place(Path::new("relative")), "unknown");
    }

    /// GitHub #244: only `<other drive>:\Users\<this profile>\AppData\...` is shown to a Store
    /// package on that drive as its own data (measured in a guest with the package on D:).
    #[test]
    fn the_package_view_of_appdata_is_the_profile_name_on_another_drive() {
        let view = |p: &str| super::in_appdata_view(Path::new(p), "Jane", "C:");
        assert!(view(
            r"D:\Users\jane\AppData\Local\Programs\WorkBuddy\WorkBuddy.exe"
        ));
        assert!(view(r"E:\USERS\Jane\AppData\Roaming\x.exe"));
        assert!(!view(r"C:\Users\jane\AppData\Local\Programs\x.exe"));
        assert!(!view(
            r"D:\Users\someone\AppData\Local\Programs\Tool\Tool.exe"
        ));
        assert!(!view(r"D:\X\AppData\Local\Programs\Other\Other.exe"));
        assert!(!view(r"D:\Users\jane\Desktop\a.lnk"));
        assert!(!view(r"\\server\Users\jane\AppData\x.exe"));
    }
}

#[cfg(test)]
mod path_tests {
    use super::long_path_wide;
    use std::path::Path;

    /// Only a long path (248 UTF-16 units with the NUL, as in std) gets the prefix; a network
    /// path keeps one backslash.
    #[test]
    fn long_paths_get_the_verbatim_prefix() {
        let wide = |s: &str| {
            s.encode_utf16()
                .chain(std::iter::once(0))
                .collect::<Vec<_>>()
        };
        let short = r"C:\Users\Me\Desktop\note.txt";
        assert_eq!(long_path_wide(Path::new(short)), wide(short));
        let deep = format!(r"C:\Users\Me\Desktop\{}\note.txt", "x".repeat(250));
        assert_eq!(
            long_path_wide(Path::new(&deep)),
            wide(&format!(r"\\?\{deep}"))
        );
        let unc = format!(r"\\server\share\{}\note.txt", "x".repeat(250));
        assert_eq!(
            long_path_wide(Path::new(&unc)),
            wide(&format!(r"\\?\UNC\{}", &unc[2..]))
        );
        let verbatim = format!(r"\\?\{deep}");
        assert_eq!(long_path_wide(Path::new(&verbatim)), wide(&verbatim));
        // Names ending in dots or spaces keep them, whatever the length.
        for odd in [
            r"C:\Users\me\Desktop\x...",
            r"C:\Users\me\Desktop\notes ",
            r"C:\dir.\a.txt",
        ] {
            assert_eq!(
                long_path_wide(Path::new(odd)),
                wide(&format!(r"\\?\{odd}")),
                "{odd}"
            );
        }
        assert_eq!(
            long_path_wide(Path::new("C:/Users/me/x.")),
            wide(r"\\?\C:\Users\me\x.")
        );
    }

    /// A drive's root, which has no file name, gets Explorer's "Local Disk (C:)", or only its
    /// label where Explorer hides drive letters.
    #[test]
    fn a_drive_root_has_a_display_name() {
        let _com = crate::com::OleGuard::init().expect("COM");
        let name = super::normal_display_name(Path::new(r"C:\")).expect("display name");
        if explorer_hides_drive_letters() {
            assert!(!name.is_empty() && !name.contains(':'), "{name}");
        } else {
            assert!(name.contains("(C:)"), "{name}");
        }
    }

    /// Explorer's `ShowDriveLettersFirst` is 2 when it hides every drive letter; the user's
    /// value wins over the machine's.
    fn explorer_hides_drive_letters() -> bool {
        use crate::bindings::{
            HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW,
        };
        [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
            .into_iter()
            .find_map(|root| {
                let mut value = 0u32;
                let mut size = 4u32;
                // SAFETY: the out-pointers reference locals of the declared size.
                let status = unsafe {
                    RegGetValueW(
                        root,
                        windows_core::w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer"),
                        windows_core::w!("ShowDriveLettersFirst"),
                        RRF_RT_REG_DWORD as u32,
                        None,
                        Some((&mut value as *mut u32).cast()),
                        Some(&mut size),
                    )
                };
                (status.0 == 0).then_some(value)
            })
            == Some(2)
    }
}

#[cfg(test)]
mod scale_tests {
    use super::fit_within;

    /// Only oversized shell images are minified: exact / smaller returns stay untouched, the
    /// aspect is kept and the long side lands on the requested size.
    #[test]
    fn fit_within_only_shrinks_oversized_images() {
        assert_eq!(fit_within(256, 256, 96), Some((96, 96)));
        assert_eq!(fit_within(256, 256, 64), Some((64, 64)));
        assert_eq!(fit_within(256, 144, 96), Some((96, 54)));
        assert_eq!(fit_within(144, 256, 96), Some((54, 96)));
        assert_eq!(fit_within(96, 96, 96), None);
        assert_eq!(fit_within(48, 48, 96), None, "never upscales");
        assert_eq!(fit_within(0, 256, 96), None);
        assert_eq!(fit_within(256, 256, 0), None);
        assert_eq!(fit_within(1000, 1, 96), Some((96, 1)));
    }

    /// Straight-alpha edge pixels get premultiplied; already premultiplied data is left alone.
    #[test]
    fn premultiply_if_straight_fixes_only_straight_data() {
        use super::premultiply_if_straight;
        let mut straight = vec![255, 128, 0, 128, 10, 20, 30, 255, 200, 200, 200, 0];
        premultiply_if_straight(&mut straight);
        assert_eq!(straight, vec![128, 64, 0, 128, 10, 20, 30, 255, 0, 0, 0, 0]);
        let mut premultiplied = vec![100, 64, 0, 128, 10, 20, 30, 255, 0, 0, 0, 0];
        let before = premultiplied.clone();
        premultiply_if_straight(&mut premultiplied);
        assert_eq!(premultiplied, before);
    }
}

#[cfg(test)]
mod link_overlay_tests {
    use super::*;

    #[test]
    fn overlays_are_drawn_at_the_bottom_left() {
        // A 4x4 opaque blue image under a 2x2 overlay: one opaque white pixel, one half-covered
        // white pixel and two transparent ones.
        let mut image = ShellImage {
            width: 4,
            height: 4,
            bgra: [255, 0, 0, 255].repeat(16),
        };
        let top = ShellImage {
            width: 2,
            height: 2,
            bgra: [[255, 255, 255, 255], [128, 128, 128, 128], [0; 4], [0; 4]].concat(),
        };
        draw_over_bottom_left(&mut image, &top);
        let px = |x: usize, y: usize| &image.bgra[(y * 4 + x) * 4..][..4];
        assert_eq!(px(0, 2), [255, 255, 255, 255]);
        assert_eq!(px(1, 2), [255, 128, 128, 255]);
        assert_eq!(px(0, 3), [255, 0, 0, 255]);
        assert_eq!(px(0, 0), [255, 0, 0, 255]);
        assert_eq!(px(3, 3), [255, 0, 0, 255]);
    }

    #[test]
    fn shortcuts_are_links_and_the_arrow_has_a_source() {
        let _com = crate::com::OleGuard::init().expect("COM");
        let dir = std::env::temp_dir().join(format!("pf-link-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.txt");
        std::fs::write(&file, "x").unwrap();
        let link = create_shortcut(&file, &dir).unwrap();
        assert!(is_link(&link));
        assert!(!is_link(&file));
        assert!(!is_link(&dir));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(link_overlay_source().is_some_and(|(file, _)| file.exists()));
    }
}

#[cfg(test)]
mod move_tests {
    use super::*;

    /// `IFileOperation` moves a file into a folder (headless: no collision, no prompt).
    #[test]
    fn move_to_folder_moves_a_file() {
        let _com = crate::com::OleGuard::init().expect("COM");
        let base = std::env::temp_dir().join(format!("pecofence-move-{}", std::process::id()));
        let src_dir = base.join("src");
        let dst_dir = base.join("dst");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();
        let file = src_dir.join("probe.txt");
        std::fs::write(&file, b"x").unwrap();
        let ok = move_to_folder(std::slice::from_ref(&file), &dst_dir, None).expect("move");
        assert!(ok);
        assert!(!file.exists());
        assert!(dst_dir.join("probe.txt").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A link to `%TEMP%\…` keeps the variable in its raw target (what the rules compare) and
    /// opens the expanded folder.
    /// Feedback #290: the file an icon is read out of, and a stamp that moves when the file
    /// is replaced.
    #[test]
    fn icon_source_names_the_icon_file_and_its_stamp_follows_the_file() {
        // The shortcuts below are written through COM: without this the test passed only while
        // another test's thread happened to keep a multithreaded apartment alive.
        let _com = crate::com::OleGuard::init().expect("COM");
        let dir =
            std::env::temp_dir().join(format!("pecofence-icon-source-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ico = dir.join("a.ico");
        std::fs::write(&ico, "x").unwrap();
        let first = icon_source(&ico).unwrap();
        assert_eq!((first.file.as_path(), first.index), (ico.as_path(), 0));
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(&ico, "yy").unwrap();
        let second = icon_source(&ico).unwrap();
        assert!(
            second.stamp.latest() > first.stamp.latest(),
            "{first:?} {second:?}"
        );
        assert_eq!(second.stamp.created, first.stamp.created);
        assert!(second.stamp.latest() <= filetime_now());
        // A document has no icon file of its own.
        let txt = dir.join("a.txt");
        std::fs::write(&txt, "x").unwrap();
        assert!(icon_source(&txt).is_none());
        // A shortcut to a program: the program; to a document: none.
        let exe = std::env::current_exe().unwrap();
        let to_exe = create_shortcut(&exe, &dir).unwrap();
        let source = icon_source(&to_exe).unwrap();
        assert!(
            source
                .file
                .as_os_str()
                .eq_ignore_ascii_case(exe.as_os_str()),
            "{source:?}"
        );
        assert_eq!(Some(source.stamp), file_stamp(&exe));
        let to_txt = create_shortcut(&txt, &dir).unwrap();
        assert!(icon_source(&to_txt).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shortcut_target_expanded_expands_environment_variables() {
        let _com = crate::com::OleGuard::init().expect("COM");
        let name = format!("pecofence-envlnk-{}", std::process::id());
        let folder = std::env::temp_dir().join(&name);
        std::fs::create_dir_all(&folder).unwrap();
        let lnk = folder.join("env.lnk");
        let target = to_wide(&format!(r"%TEMP%\{name}"));
        let lnk_w = path_wide(&lnk);
        // SAFETY: standard IShellLink usage; all strings outlive the calls.
        unsafe {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(PCWSTR(target.as_ptr())).ok().unwrap();
            let persist: IPersistFile = link.cast().unwrap();
            persist.Save(PCWSTR(lnk_w.as_ptr()), true).ok().unwrap();
        }
        assert!(
            shortcut_target(&lnk)
                .expect("raw target")
                .starts_with("%TEMP%")
        );
        let expanded = shortcut_target_expanded(&lnk).expect("expanded target");
        assert_eq!(
            std::fs::canonicalize(expanded).unwrap(),
            std::fs::canonicalize(&folder).unwrap()
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The log names a program by its executable's file name, never by a path or by a name
    /// that could say anything.
    #[test]
    fn program_for_log_keeps_plain_file_names_only() {
        for (exe, word) in [
            (
                r"C:\Program Files\Microsoft Office\root\Office16\WINWORD.EXE",
                "winword.exe",
            ),
            (
                r"C:\Program Files\Google\Drive File Stream\135.0.1.0\GoogleDriveFS.exe",
                "googledrivefs.exe",
            ),
            (r"C:\Users\jane.doe\Tools\my own tool.exe", "other"),
            (r"C:\Users\jane.doe\Tools\报告.exe", "other"),
            ("notepad++.exe", "notepad++.exe"),
            ("%1", "itself"),
            ("a name of more than forty letters and digits.exe", "other"),
            ("", "other"),
        ] {
            assert_eq!(program_for_log(exe), word, "{exe}");
        }
    }

    /// The log keeps a file's type, never a word a user put after the last dot.
    #[test]
    fn log_ext_keeps_plain_extensions_only() {
        for (path, ext) in [
            (r"C:\Users\x\Desktop\Chrome.LNK", "lnk"),
            (r"C:\x\setup.exe", "exe"),
            (r"C:\x\notes", "none"),
            (r"C:\x\letter.to anna", "other"),
            (r"C:\x\报告.文档", "other"),
            (r"C:\x\a.abcdefghijk", "other"),
        ] {
            assert_eq!(log_ext(Path::new(path)), ext, "{path}");
        }
    }

    /// A shortcut's icon location may name its file through an environment variable.
    #[test]
    fn expand_env_fills_in_set_variables() {
        // SAFETY: a variable of this test's own; no other thread reads it.
        unsafe { std::env::set_var("PECOFENCE_TEST_ICON_DIR", r"C:\Icons") };
        assert_eq!(
            expand_env(r"%PECOFENCE_TEST_ICON_DIR%\app.ico"),
            r"C:\Icons\app.ico"
        );
        assert_eq!(
            expand_env(r"%PECOFENCE_NOT_SET_1%\a%b"),
            r"%PECOFENCE_NOT_SET_1%\a%b"
        );
        assert_eq!(expand_env(r"C:\plain\50%.ico"), r"C:\plain\50%.ico");
    }

    /// The Link drop effect writes Explorer's `<stem> - 快捷方式.lnk` (folders keep their full
    /// name), in the Windows display language, and never overwrites an existing shortcut.
    #[test]
    fn create_shortcut_writes_explorer_named_lnk() {
        use pecofence_core::i18n;
        let _com = crate::com::OleGuard::init().expect("COM");
        let language = i18n::Language::from_locale(crate::locale::ui_language());
        let named = |stem: &str| {
            i18n::interpolate(
                i18n::text_in(language, "{0} - 快捷方式"),
                &[stem.to_string()],
            )
        };
        let base = std::env::temp_dir().join(format!("pecofence-lnk-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("probe.txt");
        std::fs::write(&file, b"x").unwrap();
        let lnk = create_shortcut(&file, &base).expect("shortcut");
        assert_eq!(lnk, base.join(format!("{}.lnk", named("probe"))));
        assert!(lnk.exists());
        // Canonicalize both sides: the temp directory may be an 8.3 short path (as on
        // CI runners) while the shell stores the long form in the link.
        let target = shortcut_target(&lnk).expect("target");
        assert_eq!(
            std::fs::canonicalize(&target).expect("canonical target"),
            std::fs::canonicalize(&file).expect("canonical file")
        );
        let second = create_shortcut(&file, &base).expect("shortcut 2");
        assert_eq!(second, base.join(format!("{} (2).lnk", named("probe"))));
        let folder = base.join("sub.dir");
        std::fs::create_dir_all(&folder).unwrap();
        let flnk = create_shortcut(&folder, &base).expect("folder shortcut");
        assert_eq!(flnk, base.join(format!("{}.lnk", named("sub.dir"))));
        // The Start menu's known-folder-relative app path is no file: no link to nowhere.
        let start_menu = Path::new(r"{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}\Steam\steam.exe");
        assert!(create_shortcut(start_menu, &base).is_err());
        assert!(!base.join(format!("{}.lnk", named("steam"))).exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The shell rename takes the complete file name: a shortcut's hidden `.lnk` is not added
    /// a second time.
    #[test]
    fn rename_with_prompt_takes_the_full_file_name() {
        let _com = crate::com::OleGuard::init().expect("COM");
        let base = std::env::temp_dir().join(format!("pecofence-ren-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("probe.txt");
        std::fs::write(&file, b"x").unwrap();
        let lnk = create_shortcut(&file, &base).expect("shortcut");
        let to = |from: &Path, name: &str| (from.to_path_buf(), from.with_file_name(name));
        let files = [to(&file, "renamed.txt"), to(&lnk, "renamed.lnk")];
        assert!(rename_with_prompt(&files, true, None).expect("rename file and link"));
        let mut names: Vec<String> = std::fs::read_dir(&base)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["renamed.lnk", "renamed.txt"]);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// GitHub #185. The attributes are the ones a cloud folder made without an account had on a
    /// test PC, read with the reparse points shown (0x420 on this PC, 0x80420 always kept,
    /// 0x401620 only online; OneDrive's own only-online file has 0x501620), as a listing notes
    /// them.
    #[test]
    fn the_mark_of_a_cloud_file_follows_its_attributes() {
        let noted = PlaceholdersShown::noted;
        assert_eq!(noted(0x0040_1620), 0x0040_0020 | ATTR_IN_CLOUD);
        assert_eq!(
            cloud_mark(noted(0x0040_1620), false),
            Some(CloudMark::Online)
        );
        assert_eq!(
            cloud_mark(noted(0x0050_1620), false),
            Some(CloudMark::Online)
        );
        assert_eq!(cloud_mark(noted(0x0000_0420), false), Some(CloudMark::Here));
        assert_eq!(cloud_mark(noted(0x0008_0420), false), Some(CloudMark::Kept));
        // A file the cloud folder has not taken keeps its attributes and has no mark.
        assert_eq!(noted(0x20), 0x20);
        assert_eq!(cloud_mark(0x20, false), None);
        // Outside a cloud folder nothing is noted: a symbolic link (0x420 as any program sees
        // it), a file with `attrib +P`, a file on offline storage.
        for attrs in [0x420, 0x0008_0020, 0x1020] {
            assert_eq!(cloud_mark(attrs, false), None, "{attrs:#x}");
        }
        // A folder: only what its attributes say.
        assert_eq!(cloud_mark(noted(0x410), true), None);
        assert_eq!(cloud_mark(noted(0x0008_0410), true), Some(CloudMark::Kept));
        assert_eq!(
            cloud_mark(noted(0x0040_0410), true),
            Some(CloudMark::Online)
        );
    }

    #[test]
    fn rename_no_replace_keeps_an_existing_target() {
        let base = std::env::temp_dir().join(format!("pecofence-mv-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let (a, b) = (base.join("a.txt"), base.join("b.txt"));
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(&b, b"b").unwrap();
        let err = rename_no_replace(&a, &b).expect_err("b.txt must not be replaced");
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&b).unwrap(), b"b");
        // A case-only rename is the same file and goes through.
        rename_no_replace(&a, &base.join("A.txt")).expect("case change");
        rename_no_replace(&base.join("A.txt"), &base.join("c.txt")).expect("plain rename");
        assert_eq!(std::fs::read(base.join("c.txt")).unwrap(), b"a");
        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod namespace_tests {
    use super::*;

    #[test]
    fn parsing_names_are_recognized() {
        assert!(is_namespace_path(Path::new(
            "::{645FF040-5081-101B-9F08-00AA002F954E}"
        )));
        assert!(!is_namespace_path(Path::new(
            r"C:\Users\me\Desktop\notes.txt"
        )));
        assert!(!is_namespace_path(Path::new("")));
        assert!(is_recycle_bin_path(Path::new(
            "::{645ff040-5081-101b-9f08-00aa002f954e}"
        )));
        assert!(!is_recycle_bin_path(Path::new(
            "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"
        )));
    }

    /// Feedback #450: Windows was asked for the files without an extension in its place; with
    /// their program gone, This PC and the Recycle Bin went to the "Open with" verb.
    #[test]
    fn a_namespace_item_has_no_kind() {
        let _com = crate::com::OleGuard::init();
        for clsid in ["{20D04FE0-3AEA-1069-A2D8-08002B30309D}", RECYCLE_BIN_CLSID] {
            let item = PathBuf::from(format!("::{clsid}"));
            for what in [ASSOCSTR_COMMAND, ASSOCSTR_EXECUTABLE, ASSOCSTR_DEFAULTICON] {
                assert!(kind_string(&item, what).is_err());
            }
            assert!(!kind_program_gone(&item));
        }
    }

    #[test]
    fn only_the_recycle_bin_default_open_goes_through_explorer() {
        let bin = PathBuf::from(format!("::{RECYCLE_BIN_CLSID}"));
        let (exe, folder) = recycle_bin_launch(&bin, None).unwrap();
        assert!(exe.is_absolute());
        assert!(exe.ends_with("explorer.exe"));
        assert_eq!(folder, "shell:RecycleBinFolder");
        assert!(recycle_bin_launch(&bin, Some("properties")).is_none());
        let pc = Path::new("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}");
        assert!(recycle_bin_launch(pc, None).is_none());
        assert!(recycle_bin_launch(Path::new("Recycle Bin.lnk"), None).is_none());
    }

    #[test]
    fn mixed_selections_keep_only_files_for_the_shell() {
        let bin = PathBuf::from(format!("::{RECYCLE_BIN_CLSID}"));
        let file = PathBuf::from(r"C:\Users\me\Desktop\notes.txt");
        assert_eq!(paths_for_shell(vec![bin.clone()]), vec![bin.clone()]);
        assert_eq!(paths_for_shell(vec![file.clone()]), vec![file.clone()]);
        assert_eq!(paths_for_shell(vec![bin, file.clone()]), vec![file]);
    }

    /// The Recycle Bin resolves through the same parsing-name path as files: display name and
    /// icon come back, so it can be drawn and launched like any other item.
    #[test]
    fn recycle_bin_resolves_like_a_file() {
        let _com = crate::com::OleGuard::init().expect("COM");
        let bin = PathBuf::from(format!("::{RECYCLE_BIN_CLSID}"));
        let name = display_name(&bin).expect("recycle bin display name");
        assert!(!name.is_empty() && !name.starts_with("::"), "{name}");
        let image = shell_image(&bin, 32, true).expect("recycle bin icon");
        assert!(image.width > 0 && image.height > 0);
        // Querying the bin never fails on a desktop session; the answer itself may be either.
        let _ = query_recycle_bin();
        assert_eq!(
            crate::fileinfo::type_name(&bin, false)
                .as_deref()
                .map(str::is_empty),
            Some(false),
            "the shell names the bin's type"
        );
    }

    /// A deleted file is a record and the file itself: a record alone, which Windows leaves
    /// behind now and then and does not count, and `desktop.ini` are none.
    #[test]
    fn a_bin_folder_with_one_deleted_file_is_full() {
        let root = std::env::temp_dir().join(format!("pf-bin-{}", std::process::id()));
        let sid = crate::process::user_sid().expect("the user's SID");
        assert!(sid.starts_with("S-1-"), "{sid}");
        let bin = root.join("$Recycle.Bin").join(&sid);
        let drive = root.to_string_lossy().into_owned();
        assert!(!bin_folder_holds_a_file(&drive, &sid));
        std::fs::create_dir_all(&bin).unwrap();
        for name in ["desktop.ini", "$IAAAAAA.txt", "$RBBBBBB.txt"] {
            std::fs::write(bin.join(name), "x").unwrap();
            assert!(!bin_folder_holds_a_file(&drive, &sid), "{name}");
        }
        std::fs::write(bin.join("$IBBBBBB.txt"), "x").unwrap();
        assert!(bin_folder_holds_a_file(&drive, &sid));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_recycle_bin_worker_rests_longer_the_longer_its_ask_took() {
        let ms = std::time::Duration::from_millis;
        assert_eq!(rest_after_ask(ms(0), 0), ms(0));
        // An answer that changed (0) and the first unchanged one (1): 20 times the ask.
        assert_eq!(rest_after_ask(ms(1), 0), ms(20));
        // GitHub #270: 2,000 items took 0.17 s to count, so at most one ask in 3.6 s.
        assert_eq!(rest_after_ask(ms(170), 0), ms(3400));
        assert_eq!(rest_after_ask(ms(170), 1), ms(3400));
        // More asks in a row that changed nothing (notices that keep coming): twice as long
        // each time, up to 160 times the ask.
        assert_eq!(rest_after_ask(ms(170), 2), ms(6800));
        assert_eq!(rest_after_ask(ms(170), 4), ms(27_200));
        assert_eq!(rest_after_ask(ms(170), 9), ms(27_200));
        assert_eq!(rest_after_ask(ms(5000), 0), ms(60_000), "a minute at most");
    }

    #[test]
    fn the_rest_ends_for_an_own_change_and_for_a_notice_after_the_first_ask_in_a_row() {
        // PecoFence's own change (清空回收站 from its menu): at once, however long the row.
        assert!(rest_ends(true, true, 9));
        // A notice after an answer that changed, and after the first unchanged ask (the
        // first notice after a quiet time): at once.
        assert!(rest_ends(false, true, 0));
        assert!(rest_ends(false, true, 1));
        // Notices that keep coming and change nothing (GitHub #270) wait out the rest.
        assert!(!rest_ends(false, true, 2));
        assert!(!rest_ends(false, true, 9));
        // Nothing came in: the rest runs its time.
        assert!(!rest_ends(false, false, 0));
    }

    /// The bin's full and empty icons come from its own DefaultIcon entries, not from whatever
    /// state the shell last noticed.
    #[test]
    fn recycle_bin_has_a_full_and_an_empty_icon() {
        let _com = crate::com::OleGuard::init().expect("COM");
        let full = recycle_bin_icon_source(true).expect("full icon entry");
        let empty = recycle_bin_icon_source(false).expect("empty icon entry");
        assert_ne!(full, empty);
        for (file, index) in [full, empty] {
            let image = icon_file_image(&file, index, 48).expect("bin icon");
            assert_eq!((image.width, image.height), (48, 48), "{file:?},{index}");
        }
    }

    /// Every special item comes back as a namespace entry with a shell-provided name.
    #[test]
    fn special_items_are_namespace_entries() {
        let _com = crate::com::OleGuard::init().expect("COM");
        for entry in enumerate_special_desktop_items() {
            assert!(is_namespace_path(&entry.path), "{:?}", entry.path);
            assert_eq!(entry.origin, EntryOrigin::Namespace);
            assert!(!entry.is_folder);
            assert!(!entry.file_name.is_empty());
        }
    }
}

#[cfg(test)]
mod recycle_tests {
    use super::{recycle_info_original_path, recycle_info_path, transferred_name};
    use std::path::{Path, PathBuf};

    fn info_v2(path: &str) -> Vec<u8> {
        let units: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let mut b = Vec::new();
        b.extend(2u64.to_le_bytes());
        b.extend(1234u64.to_le_bytes());
        b.extend(0u64.to_le_bytes());
        b.extend((units.len() as u32).to_le_bytes());
        units.iter().for_each(|u| b.extend(u.to_le_bytes()));
        b
    }

    /// Both `$I` layouts give the path from before the delete; anything else gives none.
    #[test]
    fn info_file_gives_the_original_path() {
        let path = r"C:\Users\me\Desktop\年终总结.docx";
        assert_eq!(
            recycle_info_original_path(&info_v2(path)).as_deref(),
            Some(path)
        );

        let mut v1 = Vec::new();
        v1.extend(1u64.to_le_bytes());
        v1.extend([0; 16]);
        let mut field = [0u16; 260];
        path.encode_utf16()
            .enumerate()
            .for_each(|(i, u)| field[i] = u);
        field.iter().for_each(|u| v1.extend(u.to_le_bytes()));
        assert_eq!(v1.len(), 544);
        assert_eq!(recycle_info_original_path(&v1).as_deref(), Some(path));

        let mut short = info_v2(path);
        short.truncate(40);
        assert_eq!(recycle_info_original_path(&short), None);
        let mut v3 = info_v2(path);
        v3[0] = 3;
        assert_eq!(recycle_info_original_path(&v3), None);
    }

    /// Only a `$R` item inside a `$Recycle.Bin` folder has a `$I` record.
    #[test]
    fn info_file_sits_beside_bin_items_only() {
        let bin = r"C:\$Recycle.Bin\S-1-5-21-1-2-3-1001";
        assert_eq!(
            recycle_info_path(&Path::new(bin).join("$R7AB12C.docx")),
            Some(PathBuf::from(bin).join("$I7AB12C.docx"))
        );
        assert_eq!(
            recycle_info_path(Path::new(r"D:\$RECYCLE.BIN\S-1-5-21-1\$RQ1W2E3")),
            Some(PathBuf::from(r"D:\$RECYCLE.BIN\S-1-5-21-1\$IQ1W2E3"))
        );
        assert_eq!(
            recycle_info_path(Path::new(r"C:\Users\me\$Report.docx")),
            None
        );
        assert_eq!(recycle_info_path(&Path::new(bin).join("desktop.ini")), None);
    }

    /// A bin item lands under its old name; any other file, or a bin item whose record is
    /// gone, keeps its own.
    #[test]
    fn transferred_name_restores_bin_names() {
        let root = std::env::temp_dir().join(format!("pecofence-bin-{}", std::process::id()));
        let dir = root.join("$Recycle.Bin").join("S-1-5-21-1");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("$R7AB12C.docx"), b"x").unwrap();
        std::fs::write(
            dir.join("$I7AB12C.docx"),
            info_v2(r"C:\Users\me\Desktop\年终总结.docx"),
        )
        .unwrap();
        std::fs::write(dir.join("$R000000.txt"), b"x").unwrap();
        assert_eq!(
            transferred_name(&dir.join("$R7AB12C.docx")).unwrap(),
            "年终总结.docx"
        );
        assert_eq!(
            transferred_name(&dir.join("$R000000.txt")).unwrap(),
            "$R000000.txt"
        );
        assert_eq!(
            transferred_name(Path::new(r"C:\Users\me\a.txt")).unwrap(),
            "a.txt"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod admin_tests {
    use super::*;

    /// Feedback #384: which programs the Store edition has a process outside its package
    /// start. Lenovo Legion Toolkit 2.38's manifest asks for administrator rights with
    /// uiAccess; a program that asks for one of the two starts from the Store edition itself.
    /// A system program's manifest is read from its file.
    #[test]
    fn a_program_that_asks_for_administrator_rights_with_ui_access() {
        for (rights, ui_access, outside) in [
            ("requireAdministrator", "true", true),
            ("highestAvailable", "true", true),
            ("requireAdministrator", "false", false),
            ("asInvoker", "true", false),
        ] {
            let manifest = format!(
                r#"<assembly><requestedExecutionLevel level="{rights}" uiAccess="{ui_access}" /></assembly>"#
            );
            let asks = ProgramAsks::of(&manifest);
            assert_eq!(asks.refused_to_a_package(), outside, "{manifest}");
        }
        // As Lenovo Legion Toolkit 2.38 writes it, and with the other quotes and a prefix.
        let asks = ProgramAsks::of(
            r#"<requestedExecutionLevel  level="requireAdministrator" uiAccess="true" /> <msix xmlns="urn:schemas-microsoft-com:msix.v1"   publisher="CN=LenovoLegionToolkit" />"#,
        );
        assert!(asks.admin && asks.ui_access);
        let asks =
            ProgramAsks::of("<v3:requestedExecutionLevel uiAccess = 'TRUE' level='asInvoker'/>");
        assert!(!asks.admin && asks.ui_access);
        assert!(!ProgramAsks::of("<assembly/>").refused_to_a_package());
        let windows = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        let regedit =
            program_manifest(&windows.join("regedit.exe")).expect("regedit.exe has a manifest");
        let asks = ProgramAsks::of(&regedit);
        assert!(asks.admin && !asks.ui_access, "{regedit}");
        let (osk, asks) = program_asks(&windows.join("System32").join("osk.exe")).unwrap();
        assert!(osk.ends_with("osk.exe") && !asks.admin && asks.ui_access);
        assert!(program_manifest(&windows.join("win.ini")).is_none());
        assert!(program_asks(&windows.join("win.ini")).is_none());
    }

    /// A shortcut keeps the target, arguments and working directory that "Run as
    /// administrator" must pass on; only programs and shortcuts to programs are offered.
    #[test]
    fn a_shortcut_keeps_its_target_arguments_and_folder() {
        let _com = crate::com::StaGuard::init().unwrap();
        let dir = std::env::temp_dir().join(format!("pecofence-runas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("Demo App.exe");
        std::fs::write(&program, b"MZ").unwrap();
        let link_path = dir.join("Demo.lnk");
        save_link(&link_path, &program, "--flag \"two words\"", &dir);
        let (target, arguments, directory) =
            shortcut_launch_info(&link_path, None).unwrap().unwrap();
        // The temp folder can be an 8.3 short path (RUNNER~1 on GitHub's runners) while the
        // shortcut gives the long one: compare what both stand for.
        let same = |a: &Path, b: &Path| {
            std::fs::canonicalize(a).unwrap() == std::fs::canonicalize(b).unwrap()
        };
        assert!(same(&target, &program), "{target:?} / {program:?}");
        assert_eq!(arguments.as_deref(), Some("--flag \"two words\""));
        assert!(
            directory.as_deref().is_some_and(|d| same(d, &dir)),
            "{directory:?} / {dir:?}"
        );
        assert!(can_run_as_admin_file(&link_path));
        assert!(can_run_as_admin_file(&program));
        let text = dir.join("notes.txt");
        std::fs::write(&text, b"x").unwrap();
        assert!(!can_run_as_admin_file(&text));
        // The other types Explorer's menu has the entry for, and those it has none for.
        for (name, offered) in [
            ("run.bat", true),
            ("run.cmd", true),
            ("tool.msc", true),
            ("setup.msi", false),
            ("no extension", false),
        ] {
            let file = dir.join(name);
            std::fs::write(&file, b"x").unwrap();
            assert_eq!(can_run_as_admin_file(&file), offered, "{name}");
        }
        // A shortcut to a batch file is offered like the batch file, a shortcut to a document
        // is not; arguments longer than the 1,023 characters of the other readers stay whole.
        let long = format!("--first {} --last", "x".repeat(3000));
        let to_batch = dir.join("Batch.lnk");
        save_link(&to_batch, &dir.join("run.bat"), &long, &dir);
        assert!(can_run_as_admin_file(&to_batch));
        let (_, arguments, _) = shortcut_launch_info(&to_batch, None).unwrap().unwrap();
        assert_eq!(arguments.as_deref(), Some(long.as_str()));
        let to_text = dir.join("Notes.lnk");
        save_link(&to_text, &text, "", &dir);
        assert!(!can_run_as_admin_file(&to_text));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writes the shortcut `link_path` to `target` with these arguments and working directory.
    fn save_link(link_path: &Path, target: &Path, arguments: &str, work: &Path) {
        let target = path_wide(target);
        let args = to_wide(arguments);
        let work = path_wide(work);
        let file = path_wide(link_path);
        // SAFETY: standard IShellLink usage; every string outlives the calls.
        unsafe {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(PCWSTR(target.as_ptr())).ok().unwrap();
            link.SetArguments(PCWSTR(args.as_ptr())).ok().unwrap();
            link.SetWorkingDirectory(PCWSTR(work.as_ptr()))
                .ok()
                .unwrap();
            let persist: IPersistFile = link.cast().unwrap();
            persist.Save(PCWSTR(file.as_ptr()), true).ok().unwrap();
        }
    }

    /// A refused UAC prompt arrives as ERROR_CANCELLED, which the menu reports as a cancel
    /// rather than a failure; other errors keep their warning.
    #[test]
    fn a_refused_prompt_is_a_cancel() {
        let cancelled = windows_core::Error::from_hresult(E_CANCELLED);
        assert!(is_user_cancelled(&cancelled));
        let denied =
            windows_core::Error::from_hresult(windows_core::HRESULT(0x8007_0005_u32 as i32));
        assert!(!is_user_cancelled(&denied));
    }

    /// A shortcut that points at a shell item with no file-system path (as a packaged app's
    /// shortcut does) is found as an id-list shortcut, not a file one; but it is run elevated
    /// only when its item truly carries the "runas" verb. The Recycle Bin stands in for such a
    /// target on any machine: a namespace item, no file path, and no "runas", so it is
    /// recognised yet refused: the rule never assumes an item can be elevated.
    #[test]
    fn a_namespace_shortcut_is_run_only_with_the_runas_verb() {
        // `run_app_shortcut_as_admin` has Windows build the item's menu.
        let _turn = crate::shell_menu::one_shell_menu_test_at_a_time();
        let _com = crate::com::StaGuard::init().unwrap();
        let dir = std::env::temp_dir().join(format!("pecofence-runas-ns-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let link_path = dir.join("Recycle.lnk");
        let bin = to_wide(&format!("::{RECYCLE_BIN_CLSID}"));
        // SAFETY: the Recycle Bin parses to an id list, freed below; standard IShellLink usage.
        unsafe {
            let mut pidl: LPITEMIDLIST = std::ptr::null_mut();
            SHParseDisplayName(PCWSTR(bin.as_ptr()), None, &mut pidl, SFGAOF(0), None)
                .ok()
                .unwrap();
            assert!(!pidl.is_null());
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetIDList(pidl).ok().unwrap();
            let persist: IPersistFile = link.cast().unwrap();
            persist
                .Save(PCWSTR(path_wide(&link_path).as_ptr()), true)
                .ok()
                .unwrap();
            ILFree(Some(pidl));
        }
        // It has no file target (so the file-launch path declines it)…
        assert!(shortcut_launch_info(&link_path, None).unwrap().is_none());
        // …but it is recognised as an id-list (namespace/packaged) shortcut…
        let pidl = shortcut_app_idlist(&link_path).expect("an id-list shortcut");
        // SAFETY: from `shortcut_app_idlist`, freed once here.
        unsafe { ILFree(Some(pidl)) };
        assert!(is_app_shortcut(&link_path));
        // …and, lacking the "runas" verb, it is neither offered without a menu nor run.
        assert!(!can_run_as_admin_file(&link_path));
        assert_eq!(
            run_app_shortcut_as_admin(&link_path, HWND::default(), POINT::default()).ok(),
            Some(false)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
