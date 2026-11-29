//! The ZIP edition replaces its own files with those of a release's portable zip, the way
//! portable programs usually do it on Windows, where a running exe can be given a second name
//! but not overwritten. The app downloads the zip into `TMP` and has Windows' tar unpack it
//! there; `stage` checks the result and names the folder `NEW`; `apply` puts every file of
//! `NEW` in its place, `pecofence.exe` last, and keeps what was there in `OLD`; the app
//! starts the new exe; once that has run for a minute (or ended as it should) `OLD` goes.
//!
//! Only files the zip holds are replaced: the `config` folder of a `--portable` copy (settings,
//! plugins, themes) and files the user added stay. Before a file moves, the swap is written as
//! a list into the lock file: by it a swap that did not finish (a power cut, a file another
//! program holds) is undone, at once or at the next start, and files that could not be put back
//! keep their backups until they are. Since the exe is swapped last and in one step, the exe
//! that starts after a power cut is the old one with this code. A new version that twice does
//! not get through its first minute is undone the same way.
//!
//! What a later version must keep for an update from this one: its zip holds `pecofence.exe`,
//! which ends with exit code 0 when started with an argument while another PecoFence runs.

use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::{fs, io};

pub const EXE: &str = "pecofence.exe";
/// The downloaded zip and what tar unpacks from it.
pub const TMP: &str = ".update-tmp";
/// The unpacked files after their checks; emptied by the swap.
pub const NEW: &str = ".update-new";
/// The files the swap replaced.
pub const OLD: &str = ".update-old";
/// Locked by the one process that updates, recovers or tidies in the folder (Windows users and
/// test instances may share it). It holds the list of the swap, a line a file in the order of
/// the swap: `=` before one that replaced a file, `+` before one that is new; then a `!` line for
/// every start of the new version before it was confirmed.
pub const LOCK: &str = ".update-lock";
/// A file that antivirus is still reading is tried this many times, 100 ms apart.
const TRIES: u32 = if cfg!(test) { 1 } else { 30 };

/// winget keeps a record of the files of its portable packages and refuses to upgrade or
/// remove a package whose files changed: the copies in its folders under `local_app_data`
/// (`%LOCALAPPDATA%`) are upgraded with winget.
pub fn winget_copy(dir: &Path, local_app_data: &Path) -> bool {
    let lower = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    let winget = lower(&local_app_data.join("Microsoft").join("WinGet"));
    let dir = lower(dir);
    dir.starts_with(winget.join("packages")) || dir.starts_with(winget.join("links"))
}

/// A symbolic link, a junction or another reparse point: the update never goes through one,
/// it could lead out of the program folder.
fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

/// Takes the folder for this process; an error when another process has it.
pub fn lock(dir: &Path) -> io::Result<fs::File> {
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(LOCK))?;
    file.try_lock()?;
    Ok(file)
}

/// The list in the lock file: whether a file replaced one, and its path; and how many starts
/// of the new version are noted after it.
fn listed(lock: &mut fs::File) -> io::Result<(Vec<(bool, PathBuf)>, usize)> {
    let mut text = String::new();
    lock.seek(io::SeekFrom::Start(0))?;
    lock.read_to_string(&mut text)?;
    let files = text
        .lines()
        .filter(|line| line.starts_with(['=', '+']))
        .map(|line| (line.starts_with('='), PathBuf::from(&line[1..])))
        .collect();
    Ok((files, text.lines().filter(|line| *line == "!").count()))
}

/// A swap is listed and the new exe still waits in `NEW`: it did not finish, or was not
/// undone whole. A list that cannot be read counts as that too.
pub fn unfinished(dir: &Path, lock: &mut fs::File) -> bool {
    dir.join(NEW).join(EXE).is_file() && !listed(lock).is_ok_and(|(files, _)| files.is_empty())
}

/// A swap is listed and done: the new version is in place, the old one still in `OLD`.
pub fn unconfirmed(dir: &Path, lock: &mut fs::File) -> bool {
    !dir.join(NEW).join(EXE).is_file() && listed(lock).is_ok_and(|(files, _)| !files.is_empty())
}

/// A start of the new version before it was confirmed: noted in the lock file. Returns how
/// many there were, this one counted.
pub fn note_start(lock: &mut fs::File) -> io::Result<usize> {
    let starts = listed(lock)?.1;
    lock.seek(io::SeekFrom::End(0))?;
    lock.write_all(b"!\n")?;
    lock.sync_all()?;
    Ok(starts + 1)
}

/// Before the download: takes the folder, removes what an earlier update left and makes the
/// empty `TMP`. An error means that this folder does not update itself: it cannot be written,
/// another process is at it, an earlier swap is not undone yet, or its drive gives a file no
/// second name (FAT, exFAT), without which a running exe is not replaced in one step.
pub fn prepare(dir: &Path) -> io::Result<fs::File> {
    let mut lock = lock(dir)?;
    if unfinished(dir, &mut lock) {
        return Err(io::Error::other("an earlier update is not undone yet"));
    }
    let made = (|| {
        for name in [TMP, NEW, OLD] {
            match fs::remove_dir_all(dir.join(name)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        lock.set_len(0)?;
        let tmp = dir.join(TMP);
        fs::create_dir(&tmp)?;
        let (file, link) = (tmp.join("file"), tmp.join("link"));
        fs::write(&file, b"")?;
        fs::hard_link(&file, &link)
            .map_err(|e| io::Error::other(format!("no second name for a file here: {e}")))?;
        fs::remove_file(&file)?;
        fs::remove_file(&link)
    })();
    if let Err(e) = made {
        remove_leftovers(dir);
        return Err(e);
    }
    Ok(lock)
}

/// After tar unpacked the zip into `TMP`: the folder becomes `NEW` when it holds the exe. An
/// entry named `config`, file or folder, in any case, is left out: the user's configuration is
/// never a zip's to replace. The files are written through to the disk first: a power cut right
/// after the swap must not leave a program file with holes.
pub fn stage(dir: &Path) -> Result<(), String> {
    let tmp = dir.join(TMP);
    for entry in fs::read_dir(&tmp).map_err(|e| format!("{TMP}: {e}"))? {
        let entry = entry.map_err(|e| format!("{TMP}: {e}"))?;
        if entry.file_name().eq_ignore_ascii_case("config") {
            let path = entry.path();
            fs::remove_dir_all(&path)
                .or_else(|_| fs::remove_file(&path))
                .map_err(|e| format!("config in the zip: {e}"))?;
        }
    }
    if !tmp.join(EXE).is_file() {
        return Err(format!("the zip holds no {EXE}"));
    }
    for file in files_in(&tmp).map_err(|e| format!("the unpacked zip: {e}"))? {
        fs::OpenOptions::new()
            .write(true)
            .open(tmp.join(&file))
            .and_then(|unpacked| unpacked.sync_all())
            .map_err(|e| format!("{}: {e}", file.display()))?;
    }
    fs::rename(&tmp, dir.join(NEW)).map_err(|e| format!("{NEW}: {e}"))
}

/// The files under `root`, as sorted paths from it. A folder that cannot be read and a link
/// are errors.
fn files_in(root: &Path) -> io::Result<Vec<PathBuf>> {
    fn walk(root: &Path, folder: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
        for entry in fs::read_dir(root.join(folder))? {
            let path = folder.join(entry?.file_name());
            let meta = fs::symlink_metadata(root.join(&path))?;
            if is_link(&meta) {
                return Err(io::Error::other(format!("{} is a link", path.display())));
            } else if meta.is_dir() {
                walk(root, &path, files)?;
            } else {
                files.push(path);
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(root, Path::new(""), &mut files)?;
    files.sort();
    Ok(files)
}

/// What the swap will do, found out before a file moves: the files of `NEW`, the exe last, and
/// whether each replaces a file. An error when a file would take the place of a folder, when a
/// folder on its way is a file, or when either is a link.
fn plan(dir: &Path) -> Result<Vec<(bool, PathBuf)>, String> {
    let mut files = files_in(&dir.join(NEW)).map_err(|e| format!("{NEW}: {e}"))?;
    files.sort_by_key(|file| file.as_os_str() == EXE);
    let mut list = Vec::new();
    for file in files {
        let place = dir.join(&file);
        let name = file.display().to_string();
        if file.to_str().is_none_or(|text| text.contains('\n')) {
            return Err(format!("{name}: a name the list cannot hold"));
        }
        for folder in place
            .ancestors()
            .skip(1)
            .take_while(|folder| *folder != dir)
        {
            if fs::symlink_metadata(folder).is_ok_and(|meta| !meta.is_dir() || is_link(&meta)) {
                return Err(format!("{name}: a folder on its way is a file or a link"));
            }
        }
        match fs::symlink_metadata(&place) {
            Ok(meta) if meta.is_dir() || is_link(&meta) => {
                return Err(format!("{name}: a folder or a link stands in its place"));
            }
            Ok(_) => list.push((true, file)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => list.push((false, file)),
            Err(e) => return Err(format!("{name}: {e}")),
        }
    }
    Ok(list)
}

/// Moves `from` to `to`; a file that was at `to` is at `spare` afterwards. The old file gets
/// a second name first (a hard link), and the new one takes its name in one step, also while
/// the old one runs: there is no moment without the file.
fn put(from: &Path, to: &Path, spare: &Path) -> io::Result<()> {
    if !to.exists() {
        return fs::rename(from, to);
    }
    let _ = fs::remove_file(spare);
    fs::hard_link(to, spare)?;
    fs::rename(from, to).inspect_err(|_| {
        let _ = fs::remove_file(spare);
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

/// The swap: every file of `NEW` to its place, the exe last, the replaced files to `OLD`; the
/// list is on the disk before the first file moves. When a file cannot be swapped, the ones
/// swapped before it go back. Returns how many files were put in place, or what went wrong and
/// how many files could not be put back.
pub fn apply(dir: &Path, lock: &mut fs::File) -> Result<usize, (String, usize)> {
    let list = plan(dir).map_err(|e| (e, 0))?;
    let text: String = list
        .iter()
        .map(|(replaces, file)| {
            format!("{}{}\n", if *replaces { '=' } else { '+' }, file.display())
        })
        .collect();
    lock.set_len(0)
        .and_then(|()| lock.seek(io::SeekFrom::Start(0)))
        .and_then(|_| lock.write_all(text.as_bytes()))
        .and_then(|()| lock.sync_all())
        .map_err(|e| (format!("the list of the swap: {e}"), 0))?;
    for (_, file) in &list {
        if let Err(e) = move_in(dir, file, NEW, OLD) {
            let (back, failed) = roll_back(dir, lock);
            let what = format!(
                "{}: {e}; {back} files put back, {failed} not",
                file.display()
            );
            return Err((what, failed));
        }
    }
    Ok(list.len())
}

/// Undoes a swap by its list, the last file first: a replaced file comes back from `OLD`, a
/// file that was new goes back to `NEW`. A file that is in `NEW` was not swapped or is undone
/// already, so this can run again for what did not go back; once all are back the list is
/// emptied. Returns how many files went back and how many did not.
pub fn roll_back(dir: &Path, lock: &mut fs::File) -> (usize, usize) {
    let Ok((list, _)) = listed(lock) else {
        return (0, 1);
    };
    let (mut back, mut failed) = (0, 0);
    for (replaced, file) in list.iter().rev() {
        let (place, new) = (dir.join(file), dir.join(NEW).join(file));
        if new.exists() || !(place.exists() || *replaced) {
            continue;
        }
        let undone = if *replaced {
            move_in(dir, file, OLD, NEW)
        } else {
            fs::rename(&place, &new).map(|()| {
                // The folders the zip brought go with their last file.
                let brought = place
                    .ancestors()
                    .skip(1)
                    .take_while(|folder| *folder != dir);
                let _ = brought
                    .map(fs::remove_dir)
                    .take_while(Result::is_ok)
                    .count();
            })
        };
        match undone {
            Ok(()) => back += 1,
            Err(_) => failed += 1,
        }
    }
    // Undone whole: what is left are folders to remove, as after any update.
    if failed == 0 {
        let _ = lock.set_len(0);
    }
    (back, failed)
}

/// Removes the folders an update leaves, and then the lock file with its list; false while a
/// folder is still there (files of the old version are in use until its process is gone).
pub fn remove_leftovers(dir: &Path) -> bool {
    let gone = [TMP, NEW, OLD].iter().fold(true, |gone, name| {
        let folder = dir.join(name);
        let _ = fs::remove_dir_all(&folder);
        gone && !folder.exists()
    });
    if gone {
        let _ = fs::remove_file(dir.join(LOCK));
    }
    gone
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program folder: version 1 of three program files, a portable configuration and a
    /// file of the user's; `NEW` holds version 2 as `stage` leaves it (the zip also brought a
    /// file in a new folder and a configuration, in other letters). Returns it with its lock.
    fn folder(name: &str) -> (PathBuf, fs::File) {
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
            write(&dir.join(file), text);
        }
        let lock = prepare(&dir).unwrap();
        for (file, text) in [
            (EXE, "exe 2"),
            ("pecofence-watchdog.exe", "watchdog 2"),
            ("README.md", "readme 2"),
            ("docs/new.md", "new in 2"),
            ("Config/config.json", "the zip's settings"),
        ] {
            write(&dir.join(TMP).join(file), text);
        }
        stage(&dir).unwrap();
        (dir, lock)
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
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

    /// A folder link (a junction on Windows, which needs no right).
    fn link(to: &Path, at: &Path) {
        fs::create_dir_all(to).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, at).unwrap();
        #[cfg(windows)]
        assert!(
            std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .args([at, to])
                .output()
                .unwrap()
                .status
                .success()
        );
    }

    /// As a power cut leaves the folder after the first two files of the list were swapped.
    fn half_done(name: &str) -> (PathBuf, fs::File) {
        let (dir, mut lock) = folder(name);
        let list = format!(
            "=README.md\n+{}\n=pecofence-watchdog.exe\n={EXE}\n",
            Path::new("docs").join("new.md").display()
        );
        lock.write_all(list.as_bytes()).unwrap();
        move_in(&dir, Path::new("README.md"), NEW, OLD).unwrap();
        move_in(&dir, &Path::new("docs").join("new.md"), NEW, OLD).unwrap();
        (dir, lock)
    }

    #[test]
    fn the_swap_replaces_the_zips_files_and_keeps_the_users() {
        let (dir, mut lock) = folder("swap");
        assert_eq!(apply(&dir, &mut lock), Ok(4));
        assert!(is_version(&dir, "2"));
        assert_eq!(text(&dir, "docs/new.md"), "new in 2");
        // A configuration in the zip, whatever its letters, is left out (where names differ
        // by case no second folder came either).
        assert!(user_files_are_there(&dir));
        assert_ne!(text(&dir, "Config/config.json"), "the zip's settings");
        // The replaced files wait in OLD until the new version is confirmed.
        assert_eq!(text(&dir.join(OLD), EXE), "exe 1");
        assert!(!unfinished(&dir, &mut lock) && unconfirmed(&dir, &mut lock));
        assert!(remove_leftovers(&dir));
        assert!(!dir.join(OLD).exists() && !dir.join(NEW).exists() && !dir.join(LOCK).exists());
        assert!(is_version(&dir, "2") && user_files_are_there(&dir));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A file that cannot be swapped (its place in OLD is taken): the files swapped before it
    /// go back, and the file and folder the zip brought go too.
    #[test]
    fn a_file_that_cannot_be_swapped_undoes_the_swap() {
        let (dir, mut lock) = folder("blocked");
        write(
            &dir.join(OLD).join("pecofence-watchdog.exe").join("x"),
            "in the way",
        );
        let (error, not_back) = apply(&dir, &mut lock).unwrap_err();
        assert!(
            error.contains("2 files put back, 0 not") && not_back == 0,
            "{error}"
        );
        assert!(
            is_version(&dir, "1") && user_files_are_there(&dir),
            "{error}"
        );
        assert!(!dir.join("docs").exists(), "the new folder stayed");
        assert!(remove_leftovers(&dir));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The power went after some files were swapped: the exe is still the old one (it goes
    /// last), and its next start puts the old files back by the list.
    #[test]
    fn a_start_after_a_half_done_swap_puts_the_old_files_back() {
        let (dir, mut lock) = half_done("half");
        assert_eq!(text(&dir, EXE), "exe 1");
        assert!(unfinished(&dir, &mut lock) && !unconfirmed(&dir, &mut lock));
        assert_eq!(roll_back(&dir, &mut lock), (2, 0));
        assert!(is_version(&dir, "1") && user_files_are_there(&dir));
        assert!(!dir.join("docs").exists());
        assert!(remove_leftovers(&dir));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A file that cannot be put back keeps its backup: no new update starts, and the
    /// roll-back run again later puts it back.
    #[test]
    fn a_file_that_cannot_be_put_back_keeps_its_backup() {
        let (dir, mut lock) = half_done("kept");
        // Something holds the new README.md's place: here a folder stands there.
        fs::rename(dir.join("README.md"), dir.join("aside")).unwrap();
        write(&dir.join("README.md").join("x"), "in the way");
        assert_eq!(roll_back(&dir, &mut lock), (1, 1));
        assert_eq!(text(&dir.join(OLD), "README.md"), "readme 1");
        assert!(unfinished(&dir, &mut lock));
        drop(lock);
        let refused = prepare(&dir).unwrap_err().to_string();
        assert!(refused.contains("not undone"), "{refused}");
        assert_eq!(text(&dir.join(OLD), "README.md"), "readme 1");
        fs::remove_dir_all(dir.join("README.md")).unwrap();
        fs::rename(dir.join("aside"), dir.join("README.md")).unwrap();
        let mut lock = super::lock(&dir).unwrap();
        assert_eq!(roll_back(&dir, &mut lock), (1, 0));
        assert!(is_version(&dir, "1") && user_files_are_there(&dir));
        // Nothing left to undo: running it again changes nothing.
        assert_eq!(roll_back(&dir, &mut lock), (0, 0));
        assert!(remove_leftovers(&dir));
        drop(lock);
        drop(prepare(&dir).unwrap());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A file of the zip named like a folder of the user's, or a folder of the zip named like
    /// a file: nothing is swapped.
    #[test]
    fn a_file_in_a_folders_place_stops_the_update_before_it_starts() {
        for (users, zips) in [("tools/mine.txt", "tools"), ("docs", "docs/more.md")] {
            let (dir, mut lock) = folder("kinds");
            write(&dir.join(users), "mine");
            write(&dir.join(NEW).join(zips), "the zip's");
            let (error, not_back) = apply(&dir, &mut lock).unwrap_err();
            assert!(error.contains("folder") && not_back == 0, "{error}");
            assert!(
                is_version(&dir, "1") && user_files_are_there(&dir),
                "{error}"
            );
            assert_eq!(text(&dir, users), "mine");
            assert!(!dir.join(OLD).exists() && !unfinished(&dir, &mut lock));
            assert!(!unconfirmed(&dir, &mut lock));
            fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// A link in the unpacked zip, or a link in the program folder on a file's way, could
    /// lead the swap out of the folder: refused before anything moves.
    #[test]
    fn links_stop_the_update() {
        let outside =
            std::env::temp_dir().join(format!("pf-zip-update-out-{}", std::process::id()));
        let (dir, lock) = folder("link-in-zip");
        drop(lock);
        let lock = prepare(&dir).unwrap();
        write(&dir.join(TMP).join(EXE), "exe 2");
        link(&outside, &dir.join(TMP).join("extra"));
        let error = stage(&dir).unwrap_err();
        assert!(error.contains("is a link"), "{error}");
        drop(lock);
        fs::remove_dir_all(&dir).unwrap();

        let (dir, mut lock) = folder("link-in-folder");
        link(&outside, &dir.join("docs"));
        let (error, not_back) = apply(&dir, &mut lock).unwrap_err();
        assert!(
            error.contains("a file or a link") && not_back == 0,
            "{error}"
        );
        assert!(
            is_version(&dir, "1") && !outside.join("new.md").exists(),
            "{error}"
        );
        fs::remove_dir_all(&dir).unwrap();
        fs::remove_dir_all(&outside).unwrap();
    }

    /// A folder of the unpacked zip that cannot be read: no part of a release is installed.
    #[cfg(unix)]
    #[test]
    fn an_unreadable_folder_stops_the_update() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, lock) = folder("unreadable");
        drop(lock);
        let _lock = prepare(&dir).unwrap();
        write(&dir.join(TMP).join(EXE), "exe 2");
        write(&dir.join(TMP).join("sub").join("more.md"), "more");
        let sub = dir.join(TMP).join("sub");
        fs::set_permissions(&sub, fs::Permissions::from_mode(0o000)).unwrap();
        let error = stage(&dir).unwrap_err();
        fs::set_permissions(&sub, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(error.contains("the unpacked zip"), "{error}");
        assert!(is_version(&dir, "1") && !dir.join(NEW).exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// One process at a time in a folder: a second one gets no lock while the first holds it.
    #[test]
    fn the_folder_is_one_process_at_a_time() {
        let (dir, held) = folder("lock");
        assert!(lock(&dir).is_err());
        assert!(prepare(&dir).is_err());
        assert!(
            dir.join(NEW).join(EXE).is_file(),
            "the other process's files were removed"
        );
        drop(held);
        assert!(lock(&dir).is_ok());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The new version's starts before it is confirmed are counted; after the second the
    /// caller undoes the finished swap, the exe too.
    #[test]
    fn a_new_version_that_is_not_confirmed_can_be_undone() {
        let (dir, mut lock) = folder("unconfirmed");
        assert_eq!(apply(&dir, &mut lock), Ok(4));
        assert!(unconfirmed(&dir, &mut lock));
        assert_eq!(note_start(&mut lock).unwrap(), 1);
        assert!(unconfirmed(&dir, &mut lock));
        assert_eq!(note_start(&mut lock).unwrap(), 2);
        assert_eq!(roll_back(&dir, &mut lock), (4, 0));
        assert!(is_version(&dir, "1") && user_files_are_there(&dir));
        assert!(!dir.join("docs").exists());
        // The new exe is back in NEW (it may be running), the list is empty: the next start
        // only tidies.
        assert!(!unfinished(&dir, &mut lock) && !unconfirmed(&dir, &mut lock));
        assert_eq!(text(&dir.join(NEW), EXE), "exe 2");
        assert!(remove_leftovers(&dir));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_zip_without_the_exe_is_not_staged_and_winget_copies_are_left_to_winget() {
        let (dir, lock) = folder("stage");
        drop(lock);
        let _lock = prepare(&dir).unwrap();
        write(&dir.join(TMP).join("README.md"), "no program");
        assert!(stage(&dir).is_err());
        assert!(!dir.join(NEW).exists());
        assert!(is_version(&dir, "1"));
        fs::remove_dir_all(&dir).unwrap();
        let local = Path::new("C:/Users/me/AppData/Local");
        let packages =
            "c:/users/ME/appdata/local/microsoft/winget/Packages/DayuanJiang.PecoFence_x";
        assert!(winget_copy(Path::new(packages), local));
        assert!(winget_copy(&local.join("Microsoft/WinGet/Links"), local));
        // A folder that is only called WinGet updates itself.
        assert!(!winget_copy(Path::new("D:/Tools/WinGet/PecoFence"), local));
        assert!(!winget_copy(&local.join("Microsoft/WinGet"), local));
        assert!(!winget_copy(Path::new("D:/Tools/PecoFence"), local));
    }
}
