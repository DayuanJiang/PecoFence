//! A first start beside an earlier PecoFence copy that kept its layout elsewhere (the Store
//! edition in its package folder, a ZIP copy started with `--portable` in `config` beside its
//! program): the parts of the search that need no Windows. The app looks in the places, shows
//! the card 「找到了你之前的布局」 and takes the layout over (`app/found_layout.rs`).

use crate::i18n::{SUPPORTED, text_in};
use crate::model::{AssignedBy, Config, Fence, FenceKind};

/// The fences a first start makes besides 「桌面」, by their names in Simplified Chinese.
const FIRST_RUN_FENCES: [&str; 3] = ["程序", "文件夹", "文件与文档"];

/// Which copy an earlier layout belongs to, as the card names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Edition {
    Portable,
    Store,
    /// No other copy: 0.5.5 and before kept the configuration in the temporary folder when
    /// they were started without `APPDATA` in the environment.
    Temp,
    /// This copy is the Store edition: the folder it kept to itself before it shared
    /// %APPDATA%\PecoFence with the setup edition (`app/shared_folder.rs`).
    StoreOwn,
    /// This copy is the Store edition: the layout %APPDATA%\PecoFence held before the Store
    /// edition's own one, saved later, came into it. Its config.json is kept aside there.
    Shared,
}

/// What the Store edition does with the folder it kept to itself, at its first start that
/// shares %APPDATA%\PecoFence with the setup edition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Share {
    /// Its files go into the shared folder.
    Copy,
    /// The shared folder goes on as it is: only it holds a layout the user made.
    KeepShared,
    /// Both hold a layout the user made, and the shared folder's was saved last (or in the
    /// same second): it goes on, and the card asks once about the Store edition's own.
    AskAboutOwn,
    /// Both hold one, and the Store edition's own was saved last: it comes into the shared
    /// folder at once, and the card asks once about the one that was there.
    AskAboutShared,
}

/// `own`, `shared`: when the folder's layout was saved, for a folder that holds a layout the
/// user made or changed ([`fences_worth_keeping`]). `same_file`: both config.json are the same
/// bytes or both are missing (a copy that an earlier start did not finish is made again).
pub fn share(own: Option<i64>, shared: Option<i64>, same_file: bool) -> Share {
    match (own, shared.filter(|_| !same_file)) {
        (_, None) => Share::Copy,
        (None, Some(_)) => Share::KeepShared,
        (Some(own), Some(shared)) if own > shared => Share::AskAboutShared,
        (Some(_), Some(_)) => Share::AskAboutOwn,
    }
}

/// An earlier layout that can be offered. The notices file keeps the one whose take-over was
/// not saved, so that the next start offers it again.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Candidate {
    pub edition: Edition,
    /// The folder with its config.json.
    pub dir: String,
    /// Its fences besides 「桌面」.
    pub fences: usize,
    /// When its config.json was last written (Unix seconds).
    pub saved: i64,
}

/// Of several earlier layouts, the one saved last; of two saved in the same second, the first.
pub fn saved_last(found: Vec<Candidate>) -> Option<Candidate> {
    found
        .into_iter()
        .rev()
        .max_by_key(|candidate| candidate.saved)
}

/// The fences of the layout shown last, besides 「桌面」.
fn own_fences(cfg: &Config) -> Vec<&Fence> {
    let shown_last = cfg.layouts.iter().max_by_key(|layout| layout.shown);
    shown_last
        .into_iter()
        .flat_map(|layout| &layout.fences)
        .filter(|fence| fence.kind != FenceKind::Inbox)
        .collect()
}

/// How many fences the card names for `cfg`, or None when the user made or changed none: there
/// is no fence besides 「桌面」, or the layout is still the three fences of a first start under
/// their own names (in any interface language), every option as it was and no icon put into
/// them by hand. Where those three stand does not count: a first start places them by the
/// screen and the icons it finds.
pub fn fences_worth_keeping(cfg: &Config) -> Option<usize> {
    let fences = own_fences(cfg);
    let as_made = |fence: &&Fence| {
        let mut made = Fence::new(&fence.title, FenceKind::Virtual, fence.geometry.clone());
        made.id = fence.id;
        made.expanded_h = fence.expanded_h;
        made.view.icon_size = fence.view.icon_size;
        made.items = fence.items.clone();
        let own_name = FIRST_RUN_FENCES.iter().any(|name| {
            SUPPORTED
                .iter()
                .any(|language| text_in(*language, name) == fence.title)
        });
        let by_hand = |item: &crate::model::ItemRef| item.assigned_by == AssignedBy::User;
        own_name && **fence == made && !fence.items.iter().any(by_hand)
    };
    let first_start = fences.len() == FIRST_RUN_FENCES.len() && fences.iter().all(as_made);
    (!fences.is_empty() && !first_start).then_some(fences.len())
}

/// A path without its last part (`C:\Tools\PecoFence` of `C:\Tools\PecoFence\pecofence.exe`).
fn folder_of(path: &str) -> Option<&str> {
    path.rsplit_once(['\\', '/']).map(|(folder, _)| folder)
}

/// The configuration folder of the portable copy whose start is the last one `log` tells of:
/// `config loaded path=C:\Tools\PecoFence\config\config.json storage="portable" …` (the line has
/// this form since 0.2.0; a copy that keeps its configuration in %APPDATA% says another
/// storage).
pub fn portable_dir_in_log(log: &str) -> Option<&str> {
    log.lines().rev().find_map(|line| {
        let (_, rest) = line.split_once("config loaded path=")?;
        let (path, rest) = rest.split_once(" storage=")?;
        rest.trim_start_matches('"')
            .starts_with("portable")
            .then(|| folder_of(path))?
    })
}

/// The configuration folder of the portable copy a startup entry starts
/// (`"C:\Tools\PecoFence\pecofence.exe" --portable`): `config` beside that program. None for an
/// entry without `--portable`, which starts a copy that reads %APPDATA%.
pub fn portable_dir_of_startup_entry(command: &str) -> Option<String> {
    let (program, arguments) = match command.trim().strip_prefix('"') {
        Some(rest) => rest.split_once('"')?,
        None => command.trim().split_once(' ')?,
    };
    let portable = arguments.split_whitespace().any(|a| a == "--portable");
    portable
        .then(|| folder_of(program))?
        .map(|folder| format!("{folder}\\config"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;
    use crate::model::{Anchor, ItemRef, Layout, NormGeometry};

    /// The notices file keeps the layout whose take-over was not saved.
    #[test]
    fn a_candidate_is_written_to_a_file_and_read_back() {
        let found = Candidate {
            edition: Edition::Portable,
            dir: r"C:\Users\me\Downloads\pecofence\config".into(),
            fences: 5,
            saved: 1_796_526_783,
        };
        let text = serde_json::to_string(&found).unwrap();
        assert_eq!(serde_json::from_str::<Candidate>(&text).unwrap(), found);
    }

    fn fence(title: &str, kind: FenceKind) -> Fence {
        let geometry = NormGeometry {
            monitor: "m".into(),
            x: 0.8,
            y: 0.1,
            w: 0.15,
            h: 0.2,
            work_w: 1600.0,
            work_h: 860.0,
            anchor: Anchor::LeftTop,
        };
        Fence::new(title, kind, geometry)
    }

    /// What a first start saves: 「桌面」 and the three fences, filled by the rules.
    fn first_run(language: Language) -> Config {
        let mut fences = vec![fence(text_in(language, "桌面"), FenceKind::Inbox)];
        for name in FIRST_RUN_FENCES {
            let mut f = fence(text_in(language, name), FenceKind::Virtual);
            f.view.icon_size = 32;
            f.items.push(ItemRef {
                item_id: uuid::Uuid::new_v4(),
                manual_index: None,
                assigned_by: AssignedBy::Migration,
            });
            fences.push(f);
        }
        let layout = Layout {
            fingerprint: Vec::new(),
            fences,
            shown: 1,
        };
        Config {
            layouts: vec![layout],
            ..Config::default()
        }
    }

    fn candidate(dir: &str, saved: i64) -> Candidate {
        Candidate {
            edition: Edition::Portable,
            dir: dir.into(),
            fences: 5,
            saved,
        }
    }

    #[test]
    fn the_untouched_fences_of_a_first_start_are_not_worth_keeping() {
        for &language in SUPPORTED {
            let cfg = first_run(language);
            assert_eq!(fences_worth_keeping(&cfg), None, "{}", language.tag());
        }
        // Moved and resized by the first start's fit to the icons, or by the user: no difference.
        let mut cfg = first_run(Language::English);
        cfg.layouts[0].fences[1].geometry.x = 0.2;
        cfg.layouts[0].fences[1].expanded_h = 300.0;
        assert_eq!(fences_worth_keeping(&cfg), None);
        // No fence at all: nothing to go on with.
        cfg.layouts[0].fences.truncate(1);
        assert_eq!(fences_worth_keeping(&cfg), None);
        assert_eq!(fences_worth_keeping(&Config::default()), None);
    }

    #[test]
    fn a_fence_the_user_made_or_changed_is_worth_keeping() {
        let changed: [(&str, fn(&mut Vec<Fence>)); 8] = [
            ("a fence more", |f| {
                f.push(fence("Work", FenceKind::Virtual))
            }),
            ("a fence fewer", |f| {
                f.pop();
            }),
            ("one fence left", |f| f.truncate(2)),
            ("renamed", |f| f[1].title = "Games".into()),
            ("rolled up", |f| f[2].rolled_up = true),
            ("an option", |f| f[3].hide_when_empty = true),
            ("a view", |f| f[1].view.label_lines = 1),
            ("an icon put in by hand", |f| {
                f[2].items[0].assigned_by = AssignedBy::User
            }),
        ];
        for (what, change) in changed {
            let mut cfg = first_run(Language::SimplifiedChinese);
            change(&mut cfg.layouts[0].fences);
            let fences = cfg.layouts[0].fences.len() - 1;
            assert_eq!(fences_worth_keeping(&cfg), Some(fences), "{what}");
        }
        // The layout shown last counts: an older one for other monitors may still be untouched.
        let mut cfg = first_run(Language::German);
        let mut newer = cfg.layouts[0].clone();
        newer.shown = 2;
        newer.fences.push(fence("Work", FenceKind::FolderPortal));
        cfg.layouts.push(newer);
        assert_eq!(fences_worth_keeping(&cfg), Some(4));
    }

    #[test]
    fn the_layout_saved_last_is_the_one_offered() {
        assert_eq!(saved_last(Vec::new()), None);
        let (store, log, entry) = (candidate("s", 20), candidate("l", 30), candidate("e", 30));
        let found = vec![store.clone(), log.clone(), entry];
        assert_eq!(saved_last(found), Some(log.clone()));
        assert_eq!(saved_last(vec![log, store.clone()]).unwrap().dir, "l");
        assert_eq!(saved_last(vec![store.clone()]), Some(store.clone()));
        // The temporary folder of 0.5.5 and before is one more place: saved last, it is the
        // one offered, and the card can say where it is from.
        let temp = Candidate {
            edition: Edition::Temp,
            ..candidate("t", 40)
        };
        let offered = saved_last(vec![store.clone(), temp.clone()]);
        assert_eq!(offered, Some(temp.clone()));
        assert_eq!(saved_last(vec![temp, candidate("l", 50)]).unwrap().dir, "l");
    }

    #[test]
    fn the_store_edition_copies_asks_or_keeps_the_shared_folder() {
        // (own layout saved at, shared layout saved at, same config.json) and what follows.
        let cases = [
            // An existing Store user, no setup edition: the files move.
            (Some(50), None, false, Share::Copy),
            // Nobody made a fence anywhere: the Store edition's settings move all the same.
            (None, None, false, Share::Copy),
            // Only the setup edition was used: its layout goes on, nothing is written over.
            (None, Some(50), false, Share::KeepShared),
            // Both editions were used: the layout saved last shows first, the card asks
            // about the other one. Saved in the same second: nothing is replaced.
            (Some(40), Some(50), false, Share::AskAboutOwn),
            (Some(50), Some(50), false, Share::AskAboutOwn),
            (Some(60), Some(50), false, Share::AskAboutShared),
            // A copy that an earlier start began: made again, no question about one layout.
            (Some(60), Some(50), true, Share::Copy),
            (Some(40), Some(50), true, Share::Copy),
            (None, None, true, Share::Copy),
        ];
        for (own, shared, same, wanted) in cases {
            let what = format!("{own:?} {shared:?} {same}");
            assert_eq!(share(own, shared, same), wanted, "{what}");
        }
    }

    #[test]
    fn a_log_names_the_folder_of_the_portable_copy_that_ran_last() {
        let line = |path: &str, storage: &str| {
            format!(
                "2026-12-04T03:21:11.5Z  INFO pecofence::app: config loaded path={path} storage={storage} source=\"config.json\" schema=1 first_run=false fences=14\n"
            )
        };
        let old = line(r"D:\Old\config\config.json", "\"portable\"");
        let spaces = line(r"C:\My Tools\Peco Fence\config\config.json", "\"portable\"");
        let appdata = line(
            r"C:\Users\pf\AppData\Roaming\PecoFence\config.json",
            "\"appdata\"",
        );
        let log = format!("x process started\n{old}more\n{spaces}the end\n");
        assert_eq!(
            portable_dir_in_log(&log),
            Some(r"C:\My Tools\Peco Fence\config")
        );
        // The first run's own line, written after it in the same file, names %APPDATA%.
        assert_eq!(
            portable_dir_in_log(&format!("{old}{appdata}")),
            Some(r"D:\Old\config")
        );
        // Without the quotes, as the shareable copy writes values.
        assert_eq!(
            portable_dir_in_log(&line(r"C:\p\config\config.json", "portable")),
            Some(r"C:\p\config")
        );
        assert_eq!(portable_dir_in_log(&appdata), None);
        assert_eq!(portable_dir_in_log("config loaded fences=7"), None);
        assert_eq!(portable_dir_in_log(""), None);
    }

    #[test]
    fn a_startup_entry_with_portable_names_the_config_folder_beside_its_program() {
        assert_eq!(
            portable_dir_of_startup_entry(r#""C:\My Tools\PecoFence\pecofence.exe" --portable"#),
            Some(r"C:\My Tools\PecoFence\config".into())
        );
        assert_eq!(
            portable_dir_of_startup_entry(r"C:\Tools\pecofence.exe --portable"),
            Some(r"C:\Tools\config".into())
        );
        // The installed copy's entry, and one of 0.2.2 or earlier: they read %APPDATA%.
        let installed = r#""C:\Users\pf\AppData\Local\Programs\PecoFence\pecofence.exe""#;
        assert_eq!(portable_dir_of_startup_entry(installed), None);
        assert_eq!(
            portable_dir_of_startup_entry(r"C:\Tools\pecofence.exe"),
            None
        );
        assert_eq!(portable_dir_of_startup_entry(""), None);
    }
}
