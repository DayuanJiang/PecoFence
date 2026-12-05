//! PecoFence's side of the shell helper `pecofence-shell.exe`: Windows' part of an icon menu
//! comes from it as data, a chosen Windows entry runs in it, and 属性 and 以管理员身份运行 of a
//! Store app's shortcut each run in a process of their own. No other program's menu extension
//! or property sheet page is loaded into PecoFence. The lines and the rules of the two sides are
//! in `pecofence_ipc::shell`.
//!
//! What this module keeps to, whatever the helper does:
//!
//! * The UI thread waits for the helper only inside [`ShellHost::build`] and
//!   [`ShellHost::expand`], until the deadline it is given and no longer; the deadline starts
//!   at the click and covers a helper that has to be started first. While it waits it answers
//!   the calls other threads send to its windows (`window::answer_sent_messages`). Starting
//!   and ending processes and every write to a pipe happen on threads of this module.
//! * Late is not dead: at a deadline the menu shows without Windows' entries and the helper is
//!   kept; its late answer is dropped. A helper is replaced when it is still busy at the next
//!   request, and ended only when it has been busy with a build or an expand for 30 seconds.
//!   Only a helper that ended by itself or was ended that way counts as a death.
//! * Three deaths in ten minutes: no helper until the user turns Windows' entries back on.
//! * A menu belongs to the helper that built it ([`MenuId`]). A chosen entry goes to that
//!   helper or nowhere; an invoke that was written is never written again.
//! * A helper inside a command (a copy that 发送到 started, a wizard) gets no further request:
//!   it is retired, ends itself when it is idle, and the next menu comes from a new one.
//! * Every process of this module ends with PecoFence: its standard input closes.
//!
//! This is the skeleton: the functions are the ones the menus, 属性, the keyboard return and
//! the updater call, and none starts a process yet.
#![allow(dead_code)] // until the callers are in

use pecofence_ipc::shell::Entry;
use pecofence_platform::HWND;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// How long the UI thread waits for Windows' part of a menu, from the click.
pub const BUILD_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);
/// How long it waits for a submenu that fills when it opens.
pub const EXPAND_LIMIT: std::time::Duration = std::time::Duration::from_secs(2);

/// A menu of Windows' entries: the helper process that built it and that build's request id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuId {
    pub helper: u32,
    pub build: u32,
}

/// What a build came back with.
#[derive(Debug)]
pub enum Built {
    /// Windows' entries in their order, with ids in the range that was asked for.
    Menu { menu: MenuId, entries: Vec<Entry> },
    /// The menu shows with PecoFence's own entries only.
    Without(Without),
}

/// Why a menu has no Windows part, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Without {
    /// Windows' entries are off (three deaths, or the marker of an earlier run).
    Off,
    /// No answer by the deadline; the helper is kept.
    Late,
    /// The helper ended while it built the menu, or could not be started.
    Ended,
    /// The helper answered that it could not build it.
    Failed,
}

/// What happened since the last [`ShellHost::events`], for the UI thread.
#[derive(Debug)]
pub enum Event {
    /// The rows of a menu or of one of its submenus (`sub` 0: the menu itself) are now these.
    Changed {
        menu: MenuId,
        sub: u32,
        entries: Vec<Entry>,
    },
    /// A chosen entry has returned. `in_front`: it opened no window, the fence takes the
    /// keyboard back.
    Done {
        menu: MenuId,
        entry: u32,
        in_front: bool,
    },
    /// A chosen entry did not run (the helper was gone or refused it): the notice
    /// 「这一项没有执行，请再试一次」.
    NotRun { menu: MenuId, entry: u32 },
    /// The third death in ten minutes: Windows' entries are off now. `module`: the other
    /// program's module of the last crash, for the notice.
    Off { module: Option<String> },
    /// A single-shot process ended with a failure: the notice for that verb.
    VerbFailed { verb: &'static str },
}

/// The helper and the single-shot processes of this PecoFence. Lives on the UI thread.
pub struct ShellHost {
    off: bool,
}

impl ShellHost {
    /// `off`: Windows' entries are off from the start (the marker of an earlier run). `wake`
    /// is called on a thread of this module when [`ShellHost::events`] has something: it posts
    /// a message to the UI thread.
    pub fn new(off: bool, wake: Box<dyn Fn() + Send + Sync>) -> Self {
        let _ = wake;
        Self { off }
    }

    /// Starts the helper in the background and has it build one menu unseen for `prewarm`
    /// (empty: no prewarm). Returns at once. Does nothing while Windows' entries are off.
    pub fn start(&mut self, prewarm: Vec<PathBuf>) {
        let _ = prewarm;
    }

    /// Windows' entries for `paths` (the first is the item under the pointer) with command ids
    /// in `first..=last`; `extended`: Shift is held. Waits until `deadline` at most.
    pub fn build(
        &mut self,
        paths: &[PathBuf],
        extended: bool,
        first: u32,
        last: u32,
        deadline: Instant,
    ) -> Built {
        let _ = (paths, extended, first, last, deadline);
        Built::Without(Without::Off)
    }

    /// The rows of submenu `sub` of `menu` as it opens; `None`: one grey row. Waits until
    /// `deadline` at most. Rows that come later arrive as [`Event::Changed`].
    pub fn expand(&mut self, menu: MenuId, sub: u32, deadline: Instant) -> Option<Vec<Entry>> {
        let _ = (menu, sub, deadline);
        None
    }

    /// The entry `entry` of `menu` was chosen at screen point `at`. Returns at once; false:
    /// the helper of that menu is gone and nothing runs ([`Event::NotRun`] follows as well when
    /// the helper refuses it or ends before it accepted).
    pub fn invoke(
        &mut self,
        menu: MenuId,
        entry: u32,
        at: (i32, i32),
        shift: bool,
        directory: Option<&Path>,
    ) -> bool {
        let _ = (menu, entry, at, shift, directory);
        false
    }

    /// `menu` is no longer on screen: lines for it are dropped from here on.
    pub fn menu_closed(&mut self, menu: MenuId) {
        let _ = menu;
    }

    /// 属性 for `paths` (`pecofence_ipc::shell::VERB_PROPERTIES`) or 以管理员身份运行 for the one
    /// shortcut to a Store app (`VERB_RUNAS`), in a process of its own, whatever the state of
    /// the menu helper. `fence`: the fence window the keyboard returns to when the window that
    /// process opens is closed. Returns at once.
    pub fn run_verb(
        &mut self,
        verb: &'static str,
        paths: Vec<PathBuf>,
        at: (i32, i32),
        fence: HWND,
    ) {
        let _ = (verb, paths, at, fence);
    }

    /// What happened since the last call. Called on the UI thread after `wake`.
    pub fn events(&mut self) -> Vec<Event> {
        Vec::new()
    }

    /// The fence a window of process `pid` belongs to when that process is one of this
    /// module's (the helper: the fence of the last invoke; a single-shot process: the fence it
    /// was started from). For the foreground hook, which treats such a window as PecoFence's
    /// own dialog.
    pub fn fence_of(&self, pid: u32) -> Option<HWND> {
        let _ = pid;
        None
    }

    /// The ids of the live processes of this module, for the updater: setup waits for them.
    pub fn process_ids(&self) -> Vec<u32> {
        Vec::new()
    }

    /// Windows' entries are off.
    pub fn is_off(&self) -> bool {
        self.off
    }

    /// The tray menu's 「恢复右键菜单里的 Windows 菜单项」: the deaths are forgotten and the next
    /// menu starts a helper.
    pub fn turn_on(&mut self) {
        self.off = false;
    }
}
