//! The programs behind the packaged entries of an icon's menu, started side by side.
//!
//! A packaged program's menu entry (照片, 画图, 终端) lives in a process of its own
//! (dllhost.exe), which ends five seconds after the last menu that used it. Building a menu,
//! Windows starts the missing ones one after the other and waits for each: 0.19 s for the two
//! every Windows 11 has for a picture. Which ones the menu of a kind of file asks for shows
//! while it is built. They are remembered, also over a restart, and the next menu of that kind
//! starts them all at once, before Windows asks for the first. The file has a line for each
//! kind: the kind and its class ids, with tabs between them.

use crate::bindings::*;
use crate::wide::to_wide;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::thread::ThreadId;
use windows_core::{GUID, HRESULT, IUnknown, Interface, PCWSTR};

windows_core::interface_decl! {
    unsafe trait IActivationFilter(IActivationFilter_Vtbl, IActivationFilter_Impl) : windows_core::IUnknown
        = 0x00000017_0000_0000_c000_000000000046
    {
        unsafe fn handle_activation(&self, kind: u32, class: *const GUID, replacement: *mut GUID) -> HRESULT;
    }
}

/// COM tells it every class this process asks for; it changes nothing.
struct Watch;
windows_core::implement_decl! { impl Watch as Watch_Impl: [IActivationFilter] }

/// The classes the menus' thread asked for since the last [`MenuPrograms::start`].
static ASKED: Mutex<Vec<GUID>> = Mutex::new(Vec::new());
/// The thread that builds the menus.
static MENUS: OnceLock<ThreadId> = OnceLock::new();

impl IActivationFilter_Impl for Watch_Impl {
    unsafe fn handle_activation(
        &self,
        _kind: u32,
        class: *const GUID,
        replacement: *mut GUID,
    ) -> HRESULT {
        // SAFETY: COM passes the class that is asked for and the place for the one to take.
        unsafe {
            if class.is_null() || replacement.is_null() {
                return HRESULT(0);
            }
            *replacement = *class;
            if MENUS.get() != Some(&std::thread::current().id()) {
                return HRESULT(0);
            }
            let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
            if !asked.contains(&*class) {
                asked.push(*class);
            }
        }
        HRESULT(0)
    }
}

/// The most classes that are started for one menu: 24 on a PC with many programs' entries.
const MOST: usize = 32;

/// The packaged programs the menus of each kind of file ask for.
pub struct MenuPrograms {
    /// The file they are kept in over a restart; none: they are not.
    file: Option<PathBuf>,
    /// Kind ([`kind_of`]) and class ids.
    kinds: BTreeMap<String, Vec<String>>,
    /// Whether a class seen before is a packaged program's.
    packaged: HashMap<GUID, bool>,
    /// The class ids of the menu that is kept: their programs run.
    running: Vec<String>,
}

impl MenuPrograms {
    /// Reads `file` and begins to note the classes this thread asks for.
    pub fn new(file: Option<PathBuf>) -> Self {
        let _ = MENUS.set(std::thread::current().id());
        windows_core::link!("ole32.dll" "system" fn CoRegisterActivationFilter(filter: *mut core::ffi::c_void) -> HRESULT);
        let watch: IActivationFilter = Watch.into();
        // SAFETY: COM takes no reference of its own: this one is never let go.
        let watched = unsafe { CoRegisterActivationFilter(watch.into_raw()) };
        let text = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok());
        let kinds = from_text(&text.unwrap_or_default());
        tracing::info!(
            kinds = kinds.len(),
            watched = watched.is_ok(),
            "menu programs: known from earlier menus"
        );
        Self {
            file,
            kinds,
            packaged: HashMap::new(),
            running: Vec::new(),
        }
    }

    /// The menu of `path` is about to be built: starts the programs it asked for last time and
    /// that do not run, each on a thread of its own, and does not wait for them; how many.
    pub fn start(&self, path: &Path) -> usize {
        // What was asked for since the menu before (a submenu, a command) is not this menu's.
        ASKED.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let known = self.kinds.get(&kind_of(path));
        let cold = (known.into_iter().flatten()).filter(|id| !self.running.contains(id));
        // One that was uninstalled meanwhile is left out; a list that is no list of ours (a
        // damaged file) starts no crowd of threads.
        cold.filter_map(|id| parse(id))
            .filter(is_packaged)
            .take(MOST)
            .filter(|class| {
                let class = *class;
                std::thread::Builder::new()
                    .name("menu program".into())
                    .spawn(move || start_server(&class))
                    .is_ok()
            })
            .count()
    }

    /// The menu that was kept is let go: its programs end.
    pub fn let_go(&mut self) {
        self.running.clear();
    }

    /// The menu of `path` was built: notes the packaged programs it asked for.
    pub fn learn(&mut self, path: &Path) {
        let asked = std::mem::take(&mut *ASKED.lock().unwrap_or_else(|e| e.into_inner()));
        let mut ids: Vec<String> = asked
            .iter()
            .filter(|class| {
                *self
                    .packaged
                    .entry(**class)
                    .or_insert_with(|| is_packaged(class))
            })
            .map(|class| format!("{class:?}"))
            .collect();
        ids.sort();
        self.running = ids.clone();
        let kind = kind_of(path);
        if self
            .kinds
            .get(&kind)
            .map_or(ids.is_empty(), |known| *known == ids)
        {
            return;
        }
        let programs = ids.len();
        self.kinds.insert(kind, ids);
        let text = to_text(&self.kinds);
        let saved = (self.file.as_ref()).is_some_and(|f| std::fs::write(f, text).is_ok());
        tracing::info!(
            programs,
            saved,
            "menu programs: noted for the next menu of this kind"
        );
    }
}

fn from_text(text: &str) -> BTreeMap<String, Vec<String>> {
    let line = |line: &str| {
        let mut parts = line.split('\t').map(str::to_string);
        Some((parts.next()?, parts.collect()))
    };
    text.lines().filter_map(line).collect()
}

fn to_text(kinds: &BTreeMap<String, Vec<String>>) -> String {
    let line = |(kind, ids): (&String, &Vec<String>)| format!("{kind}\t{}\n", ids.join("\t"));
    kinds.iter().map(line).collect()
}

/// What decides which programs have an entry for a file: its extension, or that it is a folder.
fn kind_of(path: &Path) -> String {
    match path.extension() {
        _ if path.is_dir() => "folder".into(),
        Some(ext) => format!(".{}", ext.to_string_lossy().to_lowercase()),
        None => String::new(),
    }
}

fn parse(id: &str) -> Option<GUID> {
    u128::from_str_radix(&id.replace('-', ""), 16)
        .ok()
        .map(GUID::from_u128)
}

/// Whether `class` belongs to a packaged program.
fn is_packaged(class: &GUID) -> bool {
    let path = to_wide(&format!(
        r"Software\Classes\PackagedCom\ClassIndex\{{{class:?}}}"
    ));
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
                status.0 == 0 && RegCloseKey(key).0 == 0
            }
        })
}

/// Has COM start the process of `class`, makes the entry's object there and lets go of both:
/// the process stays for five seconds, and the menu that is built now asks for it within them.
fn start_server(class: &GUID) {
    /// `CLSCTX_LOCAL_SERVER`: in a process of its own.
    const LOCAL_SERVER: u32 = 4;
    let started = std::time::Instant::now();
    // SAFETY: plain FFI calls; the object is released before this thread leaves its apartment.
    let ok = unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED as u32).is_err() {
            return;
        }
        let ok = CoCreateInstance::<_, IUnknown>(class, None, LOCAL_SERVER).is_ok();
        CoUninitialize();
        ok
    };
    let ms = started.elapsed().as_secs_f32() * 1000.0;
    tracing::debug!(ms, ok, "menu programs: one is started");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_kind_asked_for_is_kept_over_a_restart() {
        let file = std::env::temp_dir().join(format!("pf-programs-{}.txt", std::process::id()));
        let (a, b) = ("BFE0E2A4-C70C-4AD7-AC3D-10D1ECEBB5B4", "no class id");
        std::fs::write(&file, format!(".png\t{a}\t{b}\nfolder\t\n")).unwrap();
        let known = MenuPrograms::new(Some(file.clone())).kinds;
        std::fs::remove_file(&file).unwrap();
        assert_eq!(known[".png"], [a, b]);
        assert_eq!(from_text(&to_text(&known)), known);
        assert_eq!(parse(a).map(|class| format!("{class:?}")), Some(a.into()));
        assert_eq!(parse(b), None);
    }

    #[test]
    fn a_folder_and_a_file_name_their_kind() {
        assert_eq!(kind_of(&std::env::temp_dir()), "folder");
        assert_eq!(kind_of(Path::new("C:\\a\\Photo.PNG")), ".png");
        assert_eq!(
            kind_of(Path::new("::{645FF040-5081-101B-9F08-00AA002F954E}")),
            ""
        );
    }
}
