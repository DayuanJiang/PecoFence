//! A first start in %APPDATA% beside an earlier copy that keeps its layout elsewhere: the
//! Microsoft Store edition (in its package folder) or a ZIP copy started with `--portable`
//! (in `config` beside its program). Three users in a week took the new, empty layout for
//! their own one deleted by an update (feedback #264, GitHub #301): nothing told them where
//! the old one was.
//!
//! When the configuration of this start is a new one (`source=new`), the app looks for the
//! earlier one in four places: the Store package folder; the folder that the run before named
//! in the log (portable copies log into the same %LOCALAPPDATA%\PecoFence); the startup entry
//! when it starts another copy with `--portable` (read before this copy rewrites it);
//! `PecoFence` in the temporary folder, where 0.5.5 and before kept the configuration of a
//! copy started without `APPDATA` in its environment (this version reads %APPDATA% then). A
//! configuration counts when it loads and holds a fence the user made or changed
//! (`pecofence_core::found_layout`); of several, the one saved last. The card 「找到了你之前的
//! 布局」 (`welcome.rs`) offers it once, in place of the first tip. 「接着用」 copies what
//! belongs to it into this copy's folder and shows it at once; the other folder stays as it
//! is. 「不用」, × or the card's 30 seconds leave everything alone, and the tips follow.
//! A portable copy and a test run never look. The Store edition reads %APPDATA%\PecoFence as
//! the setup edition does (`shared_folder.rs`) and looks like it.

use super::settings::ConfigSource;
use super::*;
use pecofence_core::found_layout::{self, Candidate, Edition};

/// The Store edition's own copy of %APPDATA%\PecoFence, under %LOCALAPPDATA% (the package
/// family name of `packaging/msix/identity.json`).
pub(super) const STORE_FOLDER: &str =
    r"Packages\DayuanJiang.PecoFence_0bme5nfnaj27p\LocalCache\Roaming\PecoFence";

/// What 「接着用」 copies from the earlier folder besides config.json, which is read and saved
/// as an imported file is: the daily backups (in place of the one this first start wrote), the
/// installed plugins with their data and cached views, the script fences' data, the theme
/// files and what the cards already told (`notices.json`). Not copied: config.bak, the usage
/// statistics, the Store rating's record and the markers of a run that ended badly.
const COPIED: [&str; 7] = [
    "backups",
    "plugins",
    "plugins-data",
    "plugins-host",
    "scripts-data",
    "themes",
    "notices.json",
];

/// Copies the file or folder `from` to `to`, files of the same name replaced. Returns how many
/// files were copied (0 when `from` does not exist).
pub(super) fn copy_tree(from: &Path, to: &Path) -> std::io::Result<usize> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        let mut files = 0;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            files += copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(files)
    } else if from.exists() {
        std::fs::copy(from, to).map(|_| 1)
    } else {
        Ok(0)
    }
}

/// Looks at one place for an earlier configuration and says in the log what is there.
pub(super) fn look(
    source: &'static str,
    edition: Edition,
    dir: Option<PathBuf>,
) -> Option<Candidate> {
    let Some(dir) = dir else {
        tracing::info!(source, "found layout: this place names no folder");
        return None;
    };
    let file = dir.join("config.json");
    let saved = std::fs::metadata(&file)
        .and_then(|data| data.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|since| since.as_secs() as i64);
    let parsed = saved.map(|_| pecofence_core::ConfigStore::parse_file(&file));
    let fences = match &parsed {
        Some(Ok(cfg)) => found_layout::fences_worth_keeping(cfg),
        _ => None,
    };
    let outcome = match (&parsed, fences) {
        (None, _) => "no config.json there",
        (Some(Err(_)), _) => "config.json unusable",
        (Some(Ok(_)), None) => "no fence the user made or changed",
        (Some(Ok(_)), Some(_)) => "usable",
    };
    let error = parsed.and_then(|parsed| parsed.err().map(|e| e.to_string()));
    tracing::info!(
        source,
        path = %dir.display(),
        outcome,
        fences,
        saved,
        error,
        "found layout: looked for an earlier configuration"
    );
    Some(Candidate {
        edition,
        dir: dir.to_string_lossy().into_owned(),
        fences: fences?,
        saved: saved?,
    })
}

/// Reads the configuration of the earlier layout `found` and copies what belongs to it
/// ([`COPIED`]) into the folder `to` of this copy.
fn bring_files(
    found: &Candidate,
    to: &Path,
) -> std::result::Result<pecofence_core::Config, String> {
    let from = Path::new(&found.dir);
    let cfg = pecofence_core::ConfigStore::parse_file(&from.join("config.json"))
        .map_err(|error| error.to_string())?;
    // The one daily backup here holds the fences this first start made. Not so in the folder
    // the Store edition shares from now on: the backups there are the setup edition's and
    // stay, and the Store edition's own stay in its folder of before.
    let shared = matches!(found.edition, Edition::StoreOwn | Edition::Shared);
    if !shared
        && let Err(error) = std::fs::remove_dir_all(to.join("backups"))
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%error, "found layout: the backup of this first start not removed");
    }
    for what in COPIED
        .into_iter()
        .filter(|what| !shared || *what != "backups")
    {
        match copy_tree(&from.join(what), &to.join(what)) {
            Ok(files) => tracing::info!(what, files, "found layout: copied"),
            Err(error) => tracing::warn!(what, %error, "found layout: not copied whole"),
        }
    }
    Ok(cfg)
}

impl App {
    /// At a start, before the startup entry is rewritten: the earlier layout to offer, when
    /// this start made a new configuration in %APPDATA% (see the module).
    pub(super) fn look_for_earlier_layout(&mut self, args: &Args) {
        let s = &self.state;
        // A take-over whose save never reached the file (`show_found_layout`): this start is
        // not the first one, it shows the first start's fences, and the card comes again.
        let unsaved = (!s.first_run)
            .then(|| self.unsaved_found_layout())
            .flatten();
        // The Store edition asks about the other of its two layouts (`shared_folder.rs`): the
        // record of its own one, taken over a moment ago, is no take-over of a run before.
        if !(s.first_run || unsaved.is_some())
            || !s.load_failures.is_empty()
            || self.found_layout.is_some()
        {
            return;
        }
        let reason = if self.portable {
            Some("a portable copy")
        } else if !self.notices || args.instance.is_some() {
            Some("a test run")
        } else if unsaved.is_none() && self.found_layout_offered() {
            Some("offered before")
        } else {
            None
        };
        if let Some(reason) = reason {
            tracing::info!(reason, "found layout: not looked for");
            return;
        }
        if let Some(found) = unsaved {
            self.found_layout = look(
                "take-over not saved",
                found.edition,
                Some(PathBuf::from(found.dir)),
            );
            tracing::info!(
                offered_again = self.found_layout.is_some(),
                "found layout: the take-over of a run before was not saved"
            );
            return;
        }
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        // The run before, by its log: this run's own file first, where its lines stand when
        // the file could not be put aside at the start.
        let logs = [
            pecofence_core::brand::LOG,
            pecofence_core::brand::PREVIOUS_LOG,
        ];
        let logged = logs.iter().find_map(|suffix| {
            let name = pecofence_core::brand::log_file_name(None, suffix);
            let log = std::fs::read(crate::log_dir()?.join(name)).ok()?;
            found_layout::portable_dir_in_log(&String::from_utf8_lossy(&log)).map(PathBuf::from)
        });
        let entry = pecofence_platform::autostart::product_command()
            .and_then(|command| found_layout::portable_dir_of_startup_entry(&command))
            .map(PathBuf::from);
        let places = [
            (
                "store package",
                Edition::Store,
                local.map(|l| l.join(STORE_FOLDER)),
            ),
            ("log of the run before", Edition::Portable, logged),
            ("startup entry", Edition::Portable, entry),
            (
                "temporary folder",
                Edition::Temp,
                Some(std::env::temp_dir().join("PecoFence")),
            ),
        ];
        let found: Vec<Candidate> = places
            .into_iter()
            .filter_map(|(source, edition, dir)| look(source, edition, dir))
            .collect();
        let usable = found.len();
        self.found_layout = found_layout::saved_last(found);
        let offer = self.found_layout.as_ref();
        tracing::info!(
            usable,
            store = offer.map(|c| c.edition == Edition::Store),
            fences = offer.map(|c| c.fences),
            saved = offer.map(|c| c.saved),
            "found layout: search done"
        );
    }

    /// 「接着用」 on the card: the earlier layout comes into this copy's folder and on screen.
    /// The folder it comes from is only read.
    pub(super) fn take_over_found_layout(&mut self, found: &Candidate) {
        let to = self.state.config_path_on_disk();
        let to = to.parent().unwrap_or(Path::new(".")).to_path_buf();
        let (found, read) = (found.clone(), found.clone());
        // The tips are for a new user: none follows the card. (Taken now: the card is gone
        // before the layout shows, and the tip would come in between.)
        let tip = self.displaced_tip.take();
        // What this first start still has to save is on disk before its files are replaced.
        // The thread that waits for that also reads the earlier configuration and copies the
        // files; this thread did all of it itself until 0.5.6 and stood still meanwhile.
        let waits = self.after_save(
            "found layout",
            move |_saved| bring_files(&read, &to),
            move |app, read| app.show_found_layout(read, found, tip),
        );
        // No save of this first start until the files are in: it would write its daily backup
        // again, beside the ones that are being copied.
        self.state.saves_held = waits;
    }

    /// At a start of the Store edition, before a fence shows: its own layout of before, saved
    /// last, comes into the folder it shares from now on (`shared_folder.rs`). This thread
    /// waits for the files itself: nothing is on screen yet, and the layout saved last shows
    /// first.
    pub(super) fn take_over_at_start(&mut self, found: &Candidate) {
        self.state.save_and_wait("found layout");
        let to = self.state.config_path_on_disk();
        let read = bring_files(found, to.parent().unwrap_or(Path::new(".")));
        self.show_found_layout(read, found.clone(), None);
    }

    /// The configuration is in its file (any save the saver thread told of, or the save at a
    /// quit): a layout taken over from an earlier copy is no longer offered at the next start.
    pub(super) fn note_take_over_saved(&mut self) {
        if std::mem::take(&mut self.found_layout_unsaved) {
            self.note_found_layout(None);
            tracing::info!("found layout: the layout taken over is in the file");
        }
    }

    /// The earlier layout's files are in this copy's folder (`take_over_found_layout`): its
    /// configuration comes on screen and is saved as an imported one is.
    fn show_found_layout(
        &mut self,
        read: std::result::Result<pecofence_core::Config, String>,
        found: Candidate,
        tip: Option<welcome::Welcome>,
    ) {
        self.state.saves_held = false;
        // The folder's files are others now: where config.json really is gets asked again.
        self.state.forget_config_on_disk();
        let cfg = match read {
            Ok(cfg) => cfg,
            Err(error) => {
                tracing::warn!(%error, "found layout: its config.json is not usable any more; nothing changed");
                if let Some(tray) = &self.tray {
                    let text = pecofence_core::i18n::format("无法使用此文件：{0}", &[error]);
                    tray.show_info("PecoFence", &text, true);
                }
                // The user starts anew after all: the tips come.
                self.displaced_tip = tip;
                self.resume_displaced_tip();
                return;
            }
        };
        // The copied notices.json does not know of the card. It also says that this layout is
        // taken over and not saved yet: when the save fails, the next start loads the first
        // start's configuration, and without this record the card never came again
        // (`note_take_over_saved` takes it off once the file is written: by this layout's own
        // save or, when that one fails, by the first later save that reaches the file, of
        // which the saver thread tells; a run ended by force after that has no card to show).
        self.note_found_layout(Some(&found));
        self.found_layout_unsaved = true;
        crate::state::tell_next_write();
        self.reread_plugins();
        // The fences of this first start stay as a snapshot, as before an import: unless the
        // earlier layout fills the snapshot list by itself, which would lose its oldest one.
        let room = cfg.snapshots.len() < pecofence_core::MAX_SNAPSHOTS;
        if room {
            let undo = self.state.save_snapshot(ConfigSource::Found.before());
            self.state.keep_tool_data_in(undo);
        }
        self.adopt_config(cfg, ConfigSource::Found);
        tracing::info!(
            store = found.edition == Edition::Store,
            fences = self.state.fences().len(),
            first_start_kept_as_snapshot = room,
            "found layout: taken over"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::copy_tree;

    #[test]
    fn a_folder_is_copied_with_its_folders_and_replaces_files_of_the_same_name() {
        let dir = std::env::temp_dir().join(format!("pf-found-{}", std::process::id()));
        let (from, to) = (dir.join("from"), dir.join("to"));
        std::fs::create_dir_all(from.join("backups")).unwrap();
        std::fs::create_dir_all(to.join("backups")).unwrap();
        std::fs::write(from.join("backups").join("a.json"), "old copy").unwrap();
        std::fs::write(from.join("notices.json"), "{}").unwrap();
        std::fs::write(to.join("backups").join("a.json"), "first start").unwrap();
        assert_eq!(
            copy_tree(&from.join("backups"), &to.join("backups")).unwrap(),
            1
        );
        assert_eq!(
            copy_tree(&from.join("notices.json"), &to.join("notices.json")).unwrap(),
            1
        );
        assert_eq!(
            copy_tree(&from.join("themes"), &to.join("themes")).unwrap(),
            0
        );
        let copied = std::fs::read_to_string(to.join("backups").join("a.json")).unwrap();
        assert_eq!(copied, "old copy");
        assert!(to.join("notices.json").is_file() && !to.join("themes").exists());
        // The folder it came from is as it was.
        let kept = std::fs::read_to_string(from.join("backups").join("a.json")).unwrap();
        assert_eq!(kept, "old copy");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
