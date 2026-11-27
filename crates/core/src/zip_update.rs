//! The ZIP edition replaces its own files with those of a release's portable zip, the way
//! portable programs usually do it on Windows, where a running exe can be renamed and given a
//! second name but not overwritten. The app downloads the zip into `TMP` and has Windows' tar
//! unpack it there; `stage` checks the result and names the folder `NEW`; `apply` puts every
//! file of `NEW` in its place, `pecofence.exe` last, and keeps what was there in `OLD`; the
//! app starts the new exe; the next start removes `OLD`.
//!
//! Only files the zip holds are replaced: the `config` folder of a `--portable` copy (settings,
//! plugins, themes) and files the user added stay. A swap that did not finish (a power cut, a
//! file another program holds) is undone, at once or at the next start: files left in `NEW`
//! beside an `OLD` mean that, and `roll_back` puts the files of `OLD` back. Since the exe is
//! swapped last, the exe that starts after a power cut is the old one with this code.
//!
//! What a later version must keep for an update from this one: its zip holds `pecofence.exe`,
//! which ends with exit code 0 when started with an argument while another PecoFence runs.

use std::path::{Path, PathBuf};
use std::{fs, io};

pub const EXE: &str = "pecofence.exe";
/// The downloaded zip and what tar unpacks from it.
pub const TMP: &str = ".update-tmp";
/// The unpacked files after their checks; emptied by the swap.
pub const NEW: &str = ".update-new";
/// The files the swap replaced.
pub const OLD: &str = ".update-old";
/// A file that antivirus is still reading is tried this many times, 100 ms apart.
const TRIES: u32 = if cfg!(test) { 1 } else { 30 };

/// winget keeps a record of the files of its portable packages and refuses to upgrade or
/// remove a package whose files changed: its copies are upgraded with winget.
pub fn winget_copy(dir: &Path) -> bool {
    dir.components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case("WinGet"))
}

/// Before the download: removes what an earlier update left and makes the empty `TMP`. An
/// error means the program folder cannot be written.
pub fn prepare(dir: &Path) -> io::Result<PathBuf> {
    for name in [TMP, NEW, OLD] {
        match fs::remove_dir_all(dir.join(name)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    let tmp = dir.join(TMP);
    fs::create_dir(&tmp)?;
    Ok(tmp)
}

/// After tar unpacked the zip into `TMP`: the folder becomes `NEW` when it holds the exe.
/// A `config` folder in a zip never replaces the user's. The files are written through to the
/// disk first: a power cut right after the swap must not leave a program file with holes.
pub fn stage(dir: &Path) -> Result<(), String> {
    let tmp = dir.join(TMP);
    let _ = fs::remove_dir_all(tmp.join("config"));
    if !tmp.join(EXE).is_file() {
        return Err(format!("the zip holds no {EXE}"));
    }
    for file in files_in(&tmp) {
        fs::OpenOptions::new()
            .write(true)
            .open(tmp.join(&file))
            .and_then(|unpacked| unpacked.sync_all())
            .map_err(|e| format!("{}: {e}", file.display()))?;
    }
    fs::rename(&tmp, dir.join(NEW)).map_err(|e| format!("{NEW}: {e}"))
}

/// The files under `root`, as paths from it; none when it does not exist.
fn files_in(root: &Path) -> Vec<PathBuf> {
    fn walk(root: &Path, folder: &Path, files: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(root.join(folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = folder.join(entry.file_name());
            if entry.path().is_dir() {
                walk(root, &path, files);
            } else {
                files.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(root, Path::new(""), &mut files);
    files
}

/// Moves `from` to `to`; a file that was at `to` is at `spare` afterwards. With a second
/// name for the old file (a hard link, NTFS) the new one takes its name in one step, also
/// while the old one runs, so there is no moment without the file. Where that does not work
/// (FAT and exFAT have no links) the old file is renamed aside first.
fn put(from: &Path, to: &Path, spare: &Path) -> io::Result<()> {
    if !to.exists() {
        return fs::rename(from, to);
    }
    let _ = fs::remove_file(spare);
    if fs::hard_link(to, spare).is_ok() {
        if fs::rename(from, to).is_ok() {
            return Ok(());
        }
        let _ = fs::remove_file(spare);
    }
    fs::rename(to, spare)?;
    fs::rename(from, to).inspect_err(|_| {
        let _ = fs::rename(spare, to);
    })
}

/// `file` of the folder `from` goes to its place in `dir`; what was there goes to the folder
/// `spare`.
fn move_in(dir: &Path, file: &Path, from: &str, spare: &str) -> io::Result<()> {
    let (to, spare) = (dir.join(file), dir.join(spare).join(file));
    for path in [&to, &spare] {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
    }
    let from = dir.join(from).join(file);
    let mut tries = 1;
    loop {
        match put(&from, &to, &spare) {
            Err(_) if tries < TRIES => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            result => return result,
        }
    }
}

/// The swap: every file of `NEW` to its place, the exe last, the replaced files to `OLD`.
/// When a file cannot be swapped, the ones swapped before it go back. Returns how many files
/// were put in place.
pub fn apply(dir: &Path) -> Result<usize, String> {
    let mut files = files_in(&dir.join(NEW));
    files.sort_by_key(|file| file.as_os_str() == EXE);
    for file in &files {
        if let Err(e) = move_in(dir, file, NEW, OLD) {
            let (back, failed) = roll_back(dir);
            return Err(format!(
                "{}: {e}; {back} files put back, {failed} not",
                file.display()
            ));
        }
    }
    Ok(files.len())
}

/// Puts the files of `OLD` back in their places. Returns how many went back and how many did
/// not.
pub fn roll_back(dir: &Path) -> (usize, usize) {
    let files = files_in(&dir.join(OLD));
    let back = files
        .iter()
        .filter(|file| move_in(dir, file, OLD, NEW).is_ok())
        .count();
    (back, files.len() - back)
}

/// At a start: an earlier swap did not finish (files are left in `NEW` beside an `OLD`).
pub fn interrupted(dir: &Path) -> bool {
    dir.join(OLD).is_dir() && !files_in(&dir.join(NEW)).is_empty()
}

/// Removes the folders an update leaves; false while one of them is still there (files of the
/// old version are in use until its process is gone).
pub fn remove_leftovers(dir: &Path) -> bool {
    [TMP, NEW, OLD].iter().fold(true, |gone, name| {
        let folder = dir.join(name);
        let _ = fs::remove_dir_all(&folder);
        gone && !folder.exists()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program folder: version 1 of three program files, a portable configuration and a
    /// file of the user's; `NEW` holds version 2 as `stage` leaves it.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pf-zip-update-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for (file, text) in [
            (EXE, "exe 1"),
            ("pecofence-watchdog.exe", "watchdog 1"),
            ("README.md", "readme 1"),
            ("config/config.json", "my settings"),
            ("config/plugins/clock/main.js", "my plugin"),
            ("config/themes/mine.json", "my theme"),
            ("my notes.txt", "mine"),
        ] {
            let path = dir.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let tmp = prepare(&dir).unwrap();
        for (file, text) in [
            (EXE, "exe 2"),
            ("pecofence-watchdog.exe", "watchdog 2"),
            ("README.md", "readme 2"),
            ("docs/new.md", "new in 2"),
            ("config/config.json", "the zip's settings"),
        ] {
            let path = tmp.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        stage(&dir).unwrap();
        dir
    }

    fn text(dir: &Path, file: &str) -> String {
        fs::read_to_string(dir.join(file)).unwrap_or_else(|e| e.to_string())
    }

    fn is_version(dir: &Path, version: &str) -> bool {
        [EXE, "pecofence-watchdog.exe", "README.md"]
            .iter()
            .all(|file| text(dir, file).ends_with(version))
    }

    fn user_files_are_there(dir: &Path) -> bool {
        text(dir, "config/config.json") == "my settings"
            && text(dir, "config/plugins/clock/main.js") == "my plugin"
            && text(dir, "config/themes/mine.json") == "my theme"
            && text(dir, "my notes.txt") == "mine"
    }

    #[test]
    fn the_swap_replaces_the_zips_files_and_keeps_the_users() {
        let dir = folder("swap");
        assert_eq!(apply(&dir), Ok(4));
        assert!(is_version(&dir, "2"));
        assert_eq!(text(&dir, "docs/new.md"), "new in 2");
        assert!(user_files_are_there(&dir));
        // The replaced files wait in OLD; the next start sees a finished swap and removes them.
        assert_eq!(text(&dir.join(OLD), EXE), "exe 1");
        assert!(!interrupted(&dir));
        assert!(remove_leftovers(&dir));
        assert!(!dir.join(OLD).exists() && !dir.join(NEW).exists());
        assert!(is_version(&dir, "2") && user_files_are_there(&dir));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A file that cannot be swapped (a folder stands where it belongs): the files swapped
    /// before it go back.
    #[test]
    fn a_file_that_cannot_be_swapped_undoes_the_swap() {
        let dir = folder("blocked");
        fs::create_dir_all(dir.join(NEW).join("zz")).unwrap();
        fs::write(dir.join(NEW).join("zz/late.txt"), "2").unwrap();
        fs::write(dir.join("zz"), "a file where the zip has a folder").unwrap();
        let error = apply(&dir).unwrap_err();
        assert!(error.contains("put back, 0 not"), "{error}");
        assert!(is_version(&dir, "1"), "{error}");
        assert!(user_files_are_there(&dir));
        assert!(remove_leftovers(&dir));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The power went after some files were swapped: the exe is still the old one (it goes
    /// last), and its next start puts the old files back.
    #[test]
    fn a_start_after_a_half_done_swap_puts_the_old_files_back() {
        let dir = folder("half");
        move_in(&dir, Path::new("pecofence-watchdog.exe"), NEW, OLD).unwrap();
        move_in(&dir, Path::new("README.md"), NEW, OLD).unwrap();
        assert_eq!(text(&dir, EXE), "exe 1");
        assert!(interrupted(&dir));
        assert_eq!(roll_back(&dir), (2, 0));
        assert!(is_version(&dir, "1") && user_files_are_there(&dir));
        assert!(remove_leftovers(&dir));
        assert!(!interrupted(&dir));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Where the old file cannot get a second name, it is renamed aside and the new one moved
    /// in; when the new one cannot be moved, the old one is back.
    #[test]
    fn without_a_link_the_old_file_is_renamed_aside() {
        let dir = folder("aside");
        let (to, spare) = (dir.join(EXE), dir.join("spare"));
        // A folder at the spare name: no link can be made there, and no file renamed to it.
        fs::create_dir_all(spare.join("x")).unwrap();
        assert!(put(&dir.join(NEW).join(EXE), &to, &spare).is_err());
        assert_eq!(text(&dir, EXE), "exe 1");
        // A missing new file: the link is made, the move fails, the old file stays.
        let spare = dir.join("spare2");
        assert!(put(&dir.join("missing"), &to, &spare).is_err());
        assert_eq!(text(&dir, EXE), "exe 1");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_zip_without_the_exe_is_not_staged_and_winget_copies_are_left_to_winget() {
        let dir = folder("stage");
        let tmp = prepare(&dir).unwrap();
        fs::write(tmp.join("README.md"), "no program").unwrap();
        assert!(stage(&dir).is_err());
        assert!(!dir.join(NEW).exists());
        assert!(is_version(&dir, "1"));
        fs::remove_dir_all(&dir).unwrap();
        assert!(winget_copy(Path::new(
            "C:/Users/me/AppData/Local/Microsoft/WinGet/Packages/DayuanJiang.PecoFence_x"
        )));
        assert!(winget_copy(Path::new(
            "C:/Users/me/AppData/Local/Microsoft/winget/Links"
        )));
        assert!(!winget_copy(Path::new("D:/Tools/PecoFence")));
    }
}
