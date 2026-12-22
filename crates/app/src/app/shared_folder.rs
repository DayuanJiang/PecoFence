//! One configuration folder for the Microsoft Store edition and the setup edition: the real
//! %APPDATA%\PecoFence. Until 0.5.5 the Store edition kept a copy of its own in its package
//! folder whenever it was the first to start, and a user who changed edition met an empty
//! layout (feedback #264, GitHub #301).
//!
//! Windows sends a packaged program's new files under %APPDATA% to the package folder, but it
//! reads and writes the real folder when that exists and the package has none of the same
//! name, new files included (measured on builds 20348, 26100 and 26300). So at every start of
//! the Store edition, before the configuration is read:
//! 1. its own folder, when there is one, gets another name in the same place ([`KEPT`]). It is
//!    never removed: Windows removes the package folder when the Store app is uninstalled;
//! 2. a real folder that is missing is made by a child process (a packaged program's own new
//!    folder would land in the package again);
//! 3. a probe file is written into the folder. Should Windows put it into the package folder
//!    after all, or refuse it, the folder of step 1 gets its name back and this run goes on
//!    as every version before;
//! 4. after step 1, the files go into the real folder and every one is compared with its
//!    copy; a failure ends as in 3. When both folders hold a layout the user made, the one
//!    saved last shows and the card 「找到了你之前的布局」 asks once about the other
//!    (`welcome.rs`). The real folder's is the later one: nothing is copied. The Store
//!    edition's own is the later one: the real folder's config.json is copied aside
//!    ([`ASIDE`]) and the own layout is taken over as the card's 「接着用」 does it, before
//!    the first fence shows (`App::take_over_at_start`).
//!
//! `--portable` keeps its folder beside the program.

use super::found_layout::{STORE_FOLDER, copy_tree, look};
use super::*;
use pecofence_core::found_layout::{Candidate, Edition, Share, share};

/// The name the Store edition's own folder of before keeps beside its old one.
const KEPT: &str = "PecoFence.before-shared";
/// The folder in %APPDATA%\PecoFence that keeps the config.json which was there before the
/// Store edition's own layout, saved later, came in.
const ASIDE: &str = "before-shared";
/// The file of step 3, removed again at once.
const PROBE: &str = "shared-folder.probe";

/// Whether every file under `from` has a copy under `to` with the same bytes.
fn same_tree(from: &Path, to: &Path) -> std::io::Result<bool> {
    if !from.is_dir() {
        return Ok(std::fs::read(from)? == std::fs::read(to)?);
    }
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        if !same_tree(&entry.path(), &to.join(entry.file_name()))? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Copies the folder `from` into `to`, config.json last: a copy that stops halfway leaves no
/// layout in `to` that the next start would ask about.
fn copy_folder(from: &Path, to: &Path) -> std::io::Result<usize> {
    let mut entries = std::fs::read_dir(from)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name() == "config.json");
    let copy = |entry: &std::fs::DirEntry| copy_tree(&entry.path(), &to.join(entry.file_name()));
    entries.iter().map(copy).sum()
}

/// The steps of the module. Returns the layout the card has to ask about and, when the Store
/// edition's own layout was saved last, that layout: it is taken over at this start.
pub(super) fn share_folder() -> Option<(Candidate, Option<Candidate>)> {
    let own = shell::local_app_data().ok()?.0.join(STORE_FOLDER);
    let kept = own.with_file_name(KEPT);
    let shared = shell::roaming_app_data().ok()?.0.join("PecoFence");
    let (had_own, had_kept) = (own.is_dir(), kept.exists());
    let moving = had_own && !had_kept;
    if moving && let Err(error) = std::fs::rename(&own, &kept) {
        tracing::warn!(%error, "shared folder: the Store edition's own folder cannot get its other name (a file in it is open); it stays in use as before");
        return None;
    }
    // An empty folder of the old name, made in this start by the child process or for the
    // probe, goes; the folder renamed in this start gets its name back.
    let back = |reason: &str| {
        let _ = std::fs::remove_dir(&own);
        let renamed = !moving || std::fs::rename(&kept, &own).is_ok();
        tracing::warn!(
            reason,
            moving,
            renamed,
            "shared folder: this run goes on as before"
        );
    };
    let had_shared = shared.is_dir();
    if !had_shared {
        use std::os::windows::process::CommandExt;
        let made = std::process::Command::new("cmd")
            .args(["/c", "mkdir"])
            .arg(&shared)
            .creation_flags(crate::scripts::CREATE_NO_WINDOW)
            .status();
        tracing::info!(made = ?made.map(|status| status.code()), "shared folder: made by a child process");
    }
    // A test instance stands in for a Windows that sends the probe file to the package folder.
    #[cfg(debug_assertions)]
    if pecofence_core::brand::var("PECOFENCE_TEST_PROBE_PRIVATE").is_ok() {
        let _ = std::fs::create_dir_all(&own);
    }
    let probe = shared.join(PROBE);
    let written = std::fs::write(&probe, "PecoFence");
    let outcome = match &written {
        Err(_) => "not written",
        Ok(()) if crate::state::in_package_folder(&probe) => "package folder",
        Ok(()) => "shared folder",
    };
    let _ = std::fs::remove_file(&probe);
    tracing::info!(
        had_own,
        had_kept,
        had_shared,
        outcome,
        error = written.err().map(|error| error.to_string()),
        path = %shared.display(),
        "shared folder: probe file written"
    );
    if outcome != "shared folder" {
        back(outcome);
        return None;
    }
    if !moving {
        return None;
    }
    let ours = look("own folder", Edition::StoreOwn, Some(kept.clone()));
    let theirs = look("shared folder", Edition::Shared, Some(shared.clone()));
    let config = |dir: &Path| std::fs::read(dir.join("config.json")).ok();
    let same = config(&kept) == config(&shared);
    let saved = |found: &Option<Candidate>| found.as_ref().map(|layout| layout.saved);
    let outcome = share(saved(&ours), saved(&theirs), same);
    tracing::info!(?outcome, kept = %kept.display(), "shared folder: the Store edition's own folder of before keeps this name");
    match outcome {
        Share::AskAboutOwn => return Some((ours?, None)),
        Share::AskAboutShared => {
            let aside = shared.join(ASIDE);
            let copied = std::fs::create_dir_all(&aside).and_then(|()| {
                std::fs::copy(shared.join("config.json"), aside.join("config.json"))
            });
            tracing::info!(
                ?copied,
                "shared folder: the config.json that was there kept aside before the Store edition's own layout comes in"
            );
            // Not kept aside: nothing is replaced, as when the shared folder's was saved last.
            return match copied {
                Ok(_) => Some((
                    Candidate {
                        dir: aside.to_string_lossy().into_owned(),
                        ..theirs?
                    },
                    ours,
                )),
                Err(_) => Some((ours?, None)),
            };
        }
        Share::KeepShared => {}
        Share::Copy => {
            let copied = copy_folder(&kept, &shared)
                .and_then(|files| Ok((files, same_tree(&kept, &shared)?)));
            tracing::info!(
                ?copied,
                "shared folder: files copied, and whether each is the same as its copy"
            );
            if !matches!(copied, Ok((_, true))) {
                back("copy failed");
            }
        }
    }
    None
}

impl App {
    /// 「不用」, × or the card's 30 seconds on the Store edition's question: its own layout of
    /// before stays as a snapshot (the other answer keeps the shared one, as an import does).
    pub(super) fn keep_store_layout(&mut self, found: &Candidate) {
        if found.edition != Edition::StoreOwn {
            return;
        }
        let file = Path::new(&found.dir).join("config.json");
        let name = pecofence_core::i18n::text("微软商店版原来的布局");
        let kept = pecofence_core::ConfigStore::parse_file(&file)
            .map(|cfg| self.state.keep_as_snapshot(cfg, name));
        tracing::info!(
            kept = kept.is_ok(),
            error = kept.err().map(|error| error.to_string()),
            "shared folder: the Store edition's layout of before kept as a snapshot"
        );
        self.push_settings_state();
    }
}
