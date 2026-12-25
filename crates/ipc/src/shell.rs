//! The lines between `pecofence.exe` and its helper `pecofence-shell.exe`.
//!
//! Other programs' right-click menu extensions and property sheet pages run in the helper: one
//! that crashes or hangs takes the helper down, and PecoFence stays. PecoFence asks the helper
//! for Windows' part of an icon menu as data, shows its own menu, and tells the helper which
//! entry was chosen.
//!
//! Two ways to start the helper:
//!
//! * `pecofence-shell.exe --menu --dumps <folder>`: lives as long as PecoFence. PecoFence writes
//!   [`Request`]s to its standard input and reads [`Line`]s from its standard output, one JSON
//!   object a line (UTF-8, `\n`), at most [`MAX_LINE_BYTES`]. The first line is
//!   [`Line::Ready`] with [`VERSION`]: on another version PecoFence uses no helper in that run.
//! * `pecofence-shell.exe --verb properties|runas --dumps <folder>`: one [`Selection`] line on
//!   its standard input, then it does that one thing (属性 for the selection; 以管理员身份运行 for a
//!   shortcut to a Store app) and ends by itself when what it started is over (a property
//!   sheet holds the process reference while it is open). Its exit code is one of the
//!   `EXIT_*` values; its standard output carries [`Line::Log`] only.
//! * `pecofence-shell.exe --verb <another verb> --dumps <folder>`: one request line on its
//!   standard input, a struct of that verb whose `version` is [`VERSION`]
//!   ([`single_request`]). The process answers [`Line::Ready`] before it calls Windows, or
//!   ends with [`EXIT_VERSION`] when the line is of another version or no request. Then it
//!   does that one thing and writes the lines of its verb; [`Line::Shown`] says that its
//!   window is on screen, [`Line::VerbFailed`] that the thing was not done.
//!
//! Either way the process ends itself at once when its standard input closes: that is how it
//! ends with PecoFence, however PecoFence ended.
//!
//! Rules both sides keep:
//!
//! * A menu belongs to the helper process that built it and is named by the `id` of its
//!   [`Request::Build`]. [`Request::Expand`] and [`Request::Invoke`] name it, and the helper
//!   answers [`Line::Failed`] for any menu but the last one it built. PecoFence drops a line
//!   for a menu that is not the one on screen.
//! * Once an [`Request::Invoke`] line is written its outcome is unknown until
//!   [`Line::Done`]: it is never written again and the command is never run in PecoFence.
//! * While an invoked entry has not returned ([`Line::Done`]) the helper gets no request
//!   except [`Request::Retire`]. After that a build may follow at once. The helper builds it
//!   when nothing of the command is left, and answers [`Line::Failed`] with [`ERROR_BUSY`]
//!   when what the command started still runs in it (a copy, a window of its own): PecoFence
//!   then retires that helper and asks a new one, inside the same deadline.
//!
//! * Once the request line of a single-shot process is written, the thing is never done in
//!   PecoFence and never asked a second time, whatever comes back. PecoFence does it itself
//!   only when the process could not be created: nothing was sent then.
//!
//! Bump [`VERSION`] with every change an older peer would misread.

use serde::{Deserialize, Serialize};

/// The version in [`Line::Ready`].
pub const VERSION: u32 = 2;
/// The longest line either side writes or reads.
pub const MAX_LINE_BYTES: usize = 4 << 20;
/// The helper's file name, beside `pecofence.exe`.
pub const EXE: &str = "pecofence-shell.exe";
/// Argument: the long-lived mode that serves [`Request`]s.
pub const ARG_MENU: &str = "--menu";
/// Argument, followed by a verb ([`VERB_PROPERTIES`], [`VERB_RUNAS`], [`VERB_DIALOG`]): the
/// single-shot mode.
pub const ARG_VERB: &str = "--verb";
/// Argument, followed by the folder for crash dumps (PecoFence's log folder).
pub const ARG_DUMPS: &str = "--dumps";
pub const VERB_PROPERTIES: &str = "properties";
pub const VERB_RUNAS: &str = "runas";
/// One of Windows' file or folder dialogs: the request line is a [`Dialog`], the lines back
/// are [`Line::Shown`], then [`Line::Picked`] or [`Line::Cancelled`].
pub const VERB_DIALOG: &str = "dialog";
/// The `error` of the [`Line::Failed`] that answers a [`Request::Build`] the helper did not
/// build because what a command started still runs in it.
pub const ERROR_BUSY: &str = "busy";
/// The `error` of the [`Line::Failed`] the helper writes as the first step of its crash handling,
/// for the prewarm, build or expand that was open when another program's code crashed in it:
/// PecoFence shows the menu without Windows' entries at once and does not wait for the process
/// to end (it writes its crash dump first). The process's end is the death, as without this
/// line. Not written for an invoke: whether a command ran is not known then.
pub const ERROR_CRASHING: &str = "crashing";
/// Single-shot exit codes. Anything else (an exception code) is a crash.
pub const EXIT_OK: i32 = 0;
/// The verb failed: PecoFence shows a notice.
pub const EXIT_FAILED: i32 = 1;
/// The user refused the UAC prompt: no notice.
pub const EXIT_CANCELLED: i32 = 2;
/// The item does not offer the verb (a Store app that cannot be elevated): no notice.
pub const EXIT_NO_VERB: i32 = 3;
/// The request line was of another [`VERSION`] or no request: nothing was asked of Windows.
pub const EXIT_VERSION: i32 = 4;

/// PecoFence to the helper in menu mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
    /// Builds Windows' menu for `paths` unseen and lets go of it, so that the first menu the
    /// user asks for finds the extensions loaded. Answered by [`Line::Prewarmed`].
    /// `dark`: as for [`Request::Build`], so that the first menu finds the mode taken.
    Prewarm {
        id: u32,
        paths: Vec<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        dark: bool,
    },
    /// Builds Windows' menu for `paths` (the first is the item under the pointer) with command
    /// ids in `first..=last`; `extended`: Shift is held; `at`: the screen point the menu opens
    /// at, where the helper puts the window its menu names to the extensions (one that sizes
    /// its icon by that window's scale then sizes it for the menu's monitor); `dark`:
    /// PecoFence's menus are dark, and the helper takes that mode for its own process before
    /// it builds (Windows makes the picture of 「共享」 for the mode of the process it is in).
    /// The helper lets go of the menu it built before a moment after this one's rows went
    /// out. Answered by [`Line::Built`] or [`Line::Failed`].
    Build {
        id: u32,
        paths: Vec<String>,
        extended: bool,
        first: u32,
        last: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<(i32, i32)>,
        #[serde(default, skip_serializing_if = "is_false")]
        dark: bool,
    },
    /// The submenu `sub` ([`Sub::id`]) of menu `menu` opens: the extensions fill it now.
    /// Answered by [`Line::Expanded`] or [`Line::Failed`].
    Expand { id: u32, menu: u32, sub: u32 },
    /// The entry `entry` ([`Entry::id`]) of menu `menu` was chosen at screen point `x, y`;
    /// `shift`: Shift was held; `directory`: the folder the items are in. Answered by
    /// [`Line::Accepted`] before the command runs, or by [`Line::Failed`] when it will not
    /// run; [`Line::Done`] follows an accepted one.
    Invoke {
        id: u32,
        menu: u32,
        entry: u32,
        x: i32,
        y: i32,
        shift: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        directory: Option<String>,
    },
    /// No request follows: the helper ends itself when it is idle. No answer.
    Retire,
}

/// The single-shot verb for Windows' own operations on folders ([`FilesRequest`]).
pub const VERB_FILES: &str = "files";

/// A request line of `--verb files`: one operation of Windows' own (`IFileOperation`) on
/// `sources`, of which at least one is a folder, or the Recycle Bin emptied. Windows asks the
/// copy hooks of other programs before it copies, moves, renames or deletes a folder, inside
/// the process that runs the operation. The answers: [`Line::Ready`], [`Line::Shown`] for
/// each window of Windows that comes up, [`Line::Item`] for what was written, and
/// [`Line::Finished`]. The process then takes the next request line (it has the hooks
/// loaded), and ends itself after five minutes without one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FilesRequest {
    /// [`VERSION`] of the program that asks.
    pub version: u32,
    /// `copy`, `move`, `delete` (with Windows' questions), `recycle` (without), `rename`, or
    /// `empty` (the Recycle Bin: no sources).
    pub verb: String,
    pub sources: Vec<String>,
    /// copy, move: the folder they go to; rename: the new file name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub to: String,
    /// copy, move: a name that is taken gets a number. delete: for good (Shift+Delete).
    #[serde(default, skip_serializing_if = "is_false")]
    pub flag: bool,
    /// The operation gets a record in Windows' undo list.
    #[serde(default, skip_serializing_if = "is_false")]
    pub record_undo: bool,
    /// The middle of the window that owned Windows' boxes in PecoFence: they stand there.
    pub x: i32,
    pub y: i32,
    /// The window that had the foreground when the operation was asked for (0: none): the
    /// hidden progress window gives it the foreground back.
    #[serde(default, skip_serializing_if = "no_window")]
    pub front: i64,
}

fn no_code(n: &i32) -> bool {
    *n == 0
}

fn no_window(n: &i64) -> bool {
    *n == 0
}

/// The single-shot verb for a folder's own drop target ([`DropRequest`]).
pub const VERB_DROP: &str = "drop";

/// The request line of `--verb drop`: PecoFence is about to play a drop (or a paste) of data
/// that is no plain list of files on the own drop target of `folder`. That target loads other
/// programs' drag-and-drop handlers into the process it lives in, so it lives in the helper:
/// the helper answers [`Line::Ready`] and [`Line::Target`], and PecoFence calls the target
/// through COM, as the source of a drag calls a drop target in another program. PecoFence
/// writes [`Request::Retire`] when it has let go of the target; the process ends when
/// nothing the drop started is left.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DropRequest {
    /// [`VERSION`] of the program that asks.
    pub version: u32,
    pub folder: String,
}

/// Bytes as the text a line carries them in (a marshalled interface).
pub fn bytes_to_text(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The bytes of [`bytes_to_text`]; `None` when the text is not that.
pub fn text_to_bytes(text: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(text).ok()
}

/// The helper to PecoFence. A line with an `id` answers the request of that id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "line", rename_all = "snake_case")]
pub enum Line {
    /// The first line of menu mode, written before any extension is loaded.
    Ready {
        version: u32,
        pid: u32,
        /// The helper runs with the Store package's identity.
        packaged: bool,
        elevated: bool,
    },
    /// `modules`: file names of other programs' modules the request loaded into the helper.
    Prewarmed {
        id: u32,
        ms: u32,
        modules: Vec<String>,
    },
    /// The top-level entries of Windows' menu in its order, separators included.
    Built {
        id: u32,
        entries: Vec<Entry>,
        ms: u32,
        modules: Vec<String>,
    },
    /// The entries the submenu has right after the extensions were told that it opens;
    /// [`Line::Changed`] follows for rows that come later.
    Expanded { id: u32, entries: Vec<Entry> },
    /// The invoke is about to run.
    Accepted { id: u32 },
    /// The request did nothing; `error` is for the log.
    Failed { id: u32, error: String },
    /// The rows of menu `menu` changed after they were sent: `entries` is every row, as it is
    /// now, of the submenu `sub` ([`Sub::id`]) or, with `sub` 0, of the menu itself. Windows
    /// changes rows late in two cases: a packaged program's command answers after the menu is
    /// up (its row is grey until then, and then enabled or gone), and 发送到 gets its rows one
    /// by one over the half second after it opened.
    Changed {
        menu: u32,
        sub: u32,
        entries: Vec<Entry>,
    },
    /// The invoked entry has returned. `error`: why it failed, for the log. `in_front`: the
    /// helper's hidden window still has the foreground, so the command opened no window and
    /// the fence takes the keyboard back. `busy`: work the command started still runs in the
    /// helper (a copy, a wizard); [`Line::Idle`] follows when it is over.
    Done {
        menu: u32,
        entry: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
        in_front: bool,
        busy: bool,
    },
    /// Nothing a command started runs in the helper any more.
    Idle,
    /// `--verb files`: one item the operation wrote at its destination, the ones it was asked
    /// to make only (not what a copied folder holds). `born`: its creation time as read when
    /// Windows reported it, in nanoseconds since 1970 (0: not read).
    Item { path: String, born: u64 },
    /// `--verb files`: the operation is over. `outcome`: `done`, `cancelled` (the person
    /// said no or stopped it) or `failed` with Windows' `code` and the `error` text.
    /// `recycled`: an item went into the Recycle Bin. `left`: how many sources still exist.
    Finished {
        outcome: String,
        #[serde(default, skip_serializing_if = "no_code")]
        code: i32,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        error: String,
        recycled: bool,
        left: u32,
    },
    /// `--verb drop`: the folder's drop target, marshalled for PecoFence (base64 of what
    /// `CoMarshalInterface` wrote).
    Target { packet: String },
    /// A line of the helper's log, for PecoFence's log file. `level`: error, warn, info, debug.
    Log { level: String, text: String },
    /// `--verb dialog`: a step on the way to the dialog is done (`made`: Windows' dialog object
    /// is there; `prepared`: its options, folder and name are set, `Show` is called next),
    /// `ms` after the request was taken. For PecoFence's log when no dialog comes: which step
    /// the helper did not get past (feedback #343). `foreign`: the dialog object is another
    /// program's, which shows a window of its own: no `shown` will come (feedback #379).
    Stage { what: String, ms: u64 },
    /// A single-shot process: the window of what it was asked for is on screen. From here
    /// on PecoFence waits for the person, without a limit.
    Shown,
    /// A single-shot process: the thing was not done; `error` is for the log.
    VerbFailed { error: String },
    /// `--verb dialog`: the person chose `path`. `in_front`: the helper's hidden window has
    /// the foreground now that the dialog is closed, so the window that asked takes it back.
    Picked { path: String, in_front: bool },
    /// `--verb dialog`: the dialog was closed without a choice.
    Cancelled { in_front: bool },
}

/// One row of Windows' part of a menu.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// The command id, in the range the build asked for; 0 for a separator and for a submenu
    /// that has none.
    pub id: u32,
    /// As Windows has it, with its `&` and its tab.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The canonical verb (`properties`, `runas`, `cut`), empty when the entry has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub verb: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub separator: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub grey: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub checked: bool,
    /// The check mark is a bullet.
    #[serde(default, skip_serializing_if = "is_false")]
    pub radio: bool,
    /// The default entry (bold).
    #[serde(default, skip_serializing_if = "is_false")]
    pub default: bool,
    /// The extension draws this entry itself. PecoFence shows its text and icon, and leaves
    /// it out when it has no text.
    #[serde(default, skip_serializing_if = "is_false")]
    pub drawn: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<Picture>,
    /// The icon was set the old way (`SetMenuItemBitmaps`, Windows' 「Share」): it stands
    /// where the check mark would, at its own size, and the row is as high as that makes it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub mark: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<Sub>,
}

/// A submenu: the entries it has when the menu is built. [`Request::Expand`] asks again when
/// it opens, because many fill only then (发送到, 打开方式).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sub {
    /// The helper's number for this submenu within its menu, from 1.
    pub id: u32,
    pub entries: Vec<Entry>,
}

/// An entry's small icon as pixels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    pub w: u32,
    pub h: u32,
    /// base64 of `w * h * 4` bytes: rows from the top, blue green red alpha, colour
    /// premultiplied by alpha.
    pub bgra: String,
}

impl Picture {
    /// `None` when `bgra` is not `w * h * 4` bytes.
    pub fn from_bgra(w: u32, h: u32, bgra: &[u8]) -> Option<Self> {
        use base64::Engine;
        (bgra.len() as u64 == u64::from(w) * u64::from(h) * 4).then(|| Self {
            w,
            h,
            bgra: base64::engine::general_purpose::STANDARD.encode(bgra),
        })
    }

    /// The pixels; `None` when the text is not base64 of `w * h * 4` bytes.
    pub fn pixels(&self) -> Option<Vec<u8>> {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&self.bgra)
            .ok()?;
        (bytes.len() as u64 == u64::from(self.w) * u64::from(self.h) * 4).then_some(bytes)
    }
}

/// The one line the single-shot mode reads: what the verb is for.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Selection {
    /// 属性: every selected item; 以管理员身份运行: the one shortcut.
    pub paths: Vec<String>,
    /// The screen point of the click or of the selected icon.
    pub x: i32,
    pub y: i32,
}

/// One of Windows' file or folder dialogs, as generic fields: what PecoFence's dialog
/// functions build, and the one line `--verb dialog` reads.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Dialog {
    /// [`VERSION`] of the side that wrote the line.
    pub version: u32,
    /// "Save as" (`IFileSaveDialog`); otherwise "Open".
    pub save: bool,
    /// The dialog's options as Windows takes them (`FILEOPENDIALOGOPTIONS`).
    pub options: u32,
    /// The file types it offers: a label, already in the user's language, and its patterns
    /// (`*.exe;*.lnk`). Empty: every file.
    pub filters: Vec<(String, String)>,
    /// The extension a typed name gets; empty: none.
    pub extension: String,
    /// The name the dialog suggests; empty: none.
    pub name: String,
    pub title: String,
    /// The screen point of the top-left corner of the window the dialog is for: Windows
    /// places a dialog by its owner, and the helper's hidden owner goes there. `None`: the
    /// dialog has no owner.
    pub at: Option<(i32, i32)>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// A request line for a process that is kept after its request (the verbs `dialog` and
/// `files`): the request with one more field, `again`, the verb it is for. A kept process
/// takes the next request of either verb.
pub fn again<T: Serialize>(verb: &str, request: &T) -> serde_json::Value {
    let mut fields = serde_json::to_value(request).unwrap_or_default();
    if let Some(fields) = fields.as_object_mut() {
        fields.insert("again".into(), verb.into());
    }
    fields
}

/// The verb a line made of [`again`] is for.
pub fn again_verb(line: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Again {
        again: String,
    }
    from_line::<Again>(line).ok().map(|a| a.again)
}

/// The request line of a single-shot verb other than 属性 and 以管理员身份运行. `Err` (for the
/// log) when its `version` is not [`VERSION`] or it is no request of that verb: the process
/// then ends with [`EXIT_VERSION`] before it asks anything of Windows.
pub fn single_request<T: serde::de::DeserializeOwned>(line: &str) -> Result<T, String> {
    #[derive(Deserialize)]
    struct Versioned {
        version: u32,
    }
    match from_line::<Versioned>(line)?.version {
        VERSION => from_line(line),
        other => Err(format!("a request of version {other}, this is {VERSION}")),
    }
}

/// One line for the pipe, with its `\n`.
pub fn to_line<T: Serialize>(message: &T) -> String {
    let mut line = serde_json::to_string(message).unwrap_or_default();
    line.push('\n');
    line
}

/// A line read from the pipe (with or without its line end). `Err` is for the log: the reader
/// skips such a line.
pub fn from_line<'a, T: Deserialize<'a>>(line: &'a str) -> Result<T, String> {
    if line.len() > MAX_LINE_BYTES {
        return Err(format!("a line of {} bytes", line.len()));
    }
    serde_json::from_str(line.trim_end_matches(['\r', '\n'])).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The wire form of every message, written out: a change here is a change of [`VERSION`].
    #[test]
    fn every_message_has_its_line_and_reads_back() {
        let icon = Picture::from_bgra(1, 2, &[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        assert_eq!(icon.bgra, "AQIDBAUGBwg=");
        assert_eq!(icon.pixels().unwrap(), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(Picture::from_bgra(2, 2, &[0; 8]).is_none());
        let wrong = Picture {
            w: 2,
            ..icon.clone()
        };
        assert!(wrong.pixels().is_none());

        // The lines and the request of the verb `files`.
        let files_lines = [
            (
                Line::Item {
                    path: r"C:\Users\a\Desktop\新建文件夹 - 副本".into(),
                    born: 1_796_611_258_123_456_700,
                },
                r#"{"line":"item","path":"C:\\Users\\a\\Desktop\\新建文件夹 - 副本","born":1796611258123456700}"#,
            ),
            (
                Line::Finished {
                    outcome: "done".into(),
                    code: 0,
                    error: String::new(),
                    recycled: true,
                    left: 0,
                },
                r#"{"line":"finished","outcome":"done","recycled":true,"left":0}"#,
            ),
            (
                Line::Finished {
                    outcome: "failed".into(),
                    code: -2147024891,
                    error: "Access is denied.".into(),
                    recycled: false,
                    left: 1,
                },
                r#"{"line":"finished","outcome":"failed","code":-2147024891,"error":"Access is denied.","recycled":false,"left":1}"#,
            ),
        ];
        for (message, json) in files_lines {
            assert_eq!(to_line(&message), format!("{json}\n"));
            assert_eq!(from_line::<Line>(json), Ok(message));
        }
        let files = FilesRequest {
            version: VERSION,
            verb: "move".into(),
            sources: vec![r"C:\Users\a\Desktop\照片".into()],
            to: r"D:\备份".into(),
            flag: false,
            record_undo: true,
            x: 800,
            y: -450,
            front: 0x1A2B3C,
        };
        let json = r#"{"version":2,"verb":"move","sources":["C:\\Users\\a\\Desktop\\照片"],"to":"D:\\备份","record_undo":true,"x":800,"y":-450,"front":1715004}"#;
        assert_eq!(to_line(&files), format!("{json}\n"));
        assert_eq!(single_request::<FilesRequest>(json), Ok(files));
        // The Recycle Bin emptied: no source, and what is left out reads as it was written.
        let empty = FilesRequest {
            version: VERSION,
            verb: "empty".into(),
            ..Default::default()
        };
        let json = r#"{"version":2,"verb":"empty","sources":[],"x":0,"y":0}"#;
        assert_eq!(to_line(&empty), format!("{json}\n"));
        assert_eq!(single_request::<FilesRequest>(json), Ok(empty));
        // A request of another version is none.
        assert!(
            single_request::<FilesRequest>(
                r#"{"version":1,"verb":"empty","sources":[],"x":0,"y":0}"#
            )
            .is_err()
        );

        // The line and the request of the verb `drop`.
        let target = Line::Target {
            packet: bytes_to_text(&[1, 2, 3, 4, 5, 6, 7, 8]),
        };
        let json = r#"{"line":"target","packet":"AQIDBAUGBwg="}"#;
        assert_eq!(to_line(&target), format!("{json}\n"));
        assert_eq!(from_line::<Line>(json), Ok(target));
        assert_eq!(
            text_to_bytes("AQIDBAUGBwg="),
            Some(vec![1, 2, 3, 4, 5, 6, 7, 8])
        );
        assert_eq!(text_to_bytes("not base64"), None);
        let drop = DropRequest {
            version: VERSION,
            folder: r"C:\Users\a\Desktop".into(),
        };
        let json = r#"{"version":2,"folder":"C:\\Users\\a\\Desktop"}"#;
        assert_eq!(to_line(&drop), format!("{json}\n"));
        assert_eq!(single_request::<DropRequest>(json), Ok(drop));

        let requests = [
            (
                Request::Prewarm {
                    id: 1,
                    paths: vec![r"C:\Users\a\Desktop\说明.txt".into()],
                    dark: false,
                },
                r#"{"request":"prewarm","id":1,"paths":["C:\\Users\\a\\Desktop\\说明.txt"]}"#,
            ),
            (
                Request::Build {
                    id: 2,
                    paths: vec![r"C:\a.txt".into(), r"C:\b.txt".into()],
                    extended: true,
                    first: 0x1000,
                    last: 0x6FFF,
                    at: None,
                    dark: false,
                },
                r#"{"request":"build","id":2,"paths":["C:\\a.txt","C:\\b.txt"],"extended":true,"first":4096,"last":28671}"#,
            ),
            (
                Request::Build {
                    id: 5,
                    paths: vec![r"C:\a.txt".into()],
                    extended: false,
                    first: 0x1000,
                    last: 0x6FFF,
                    at: Some((-1920, 300)),
                    dark: true,
                },
                r#"{"request":"build","id":5,"paths":["C:\\a.txt"],"extended":false,"first":4096,"last":28671,"at":[-1920,300],"dark":true}"#,
            ),
            (
                Request::Expand {
                    id: 3,
                    menu: 2,
                    sub: 1,
                },
                r#"{"request":"expand","id":3,"menu":2,"sub":1}"#,
            ),
            (
                Request::Invoke {
                    id: 4,
                    menu: 2,
                    entry: 4100,
                    x: -20,
                    y: 300,
                    shift: false,
                    directory: Some(r"C:\Users\a\Desktop".into()),
                },
                r#"{"request":"invoke","id":4,"menu":2,"entry":4100,"x":-20,"y":300,"shift":false,"directory":"C:\\Users\\a\\Desktop"}"#,
            ),
            (
                Request::Invoke {
                    id: 5,
                    menu: 2,
                    entry: 4101,
                    x: 0,
                    y: 0,
                    shift: true,
                    directory: None,
                },
                r#"{"request":"invoke","id":5,"menu":2,"entry":4101,"x":0,"y":0,"shift":true}"#,
            ),
            (Request::Retire, r#"{"request":"retire"}"#),
        ];
        for (message, json) in requests {
            assert_eq!(to_line(&message), format!("{json}\n"));
            assert_eq!(from_line::<Request>(&format!("{json}\r\n")), Ok(message));
        }

        let send_to = Entry {
            text: "发送到(&N)".into(),
            sub: Some(Sub {
                id: 1,
                entries: vec![],
            }),
            ..Entry::default()
        };
        let properties = Entry {
            id: 4115,
            text: "属性(&R)".into(),
            verb: "properties".into(),
            default: true,
            icon: Some(icon),
            ..Entry::default()
        };
        let lines = [
            (
                Line::Ready {
                    version: VERSION,
                    pid: 4242,
                    packaged: false,
                    elevated: true,
                },
                r#"{"line":"ready","version":2,"pid":4242,"packaged":false,"elevated":true}"#,
            ),
            (
                Line::Prewarmed {
                    id: 1,
                    ms: 932,
                    modules: vec!["7-zip.dll".into()],
                },
                r#"{"line":"prewarmed","id":1,"ms":932,"modules":["7-zip.dll"]}"#,
            ),
            (
                Line::Built {
                    id: 2,
                    entries: vec![
                        send_to,
                        Entry {
                            separator: true,
                            ..Entry::default()
                        },
                        properties,
                    ],
                    ms: 41,
                    modules: vec![],
                },
                r#"{"line":"built","id":2,"entries":[{"id":0,"text":"发送到(&N)","sub":{"id":1,"entries":[]}},{"id":0,"separator":true},{"id":4115,"text":"属性(&R)","verb":"properties","default":true,"icon":{"w":1,"h":2,"bgra":"AQIDBAUGBwg="}}],"ms":41,"modules":[]}"#,
            ),
            (
                Line::Expanded {
                    id: 3,
                    entries: vec![Entry {
                        id: 4200,
                        text: "文档".into(),
                        ..Entry::default()
                    }],
                },
                r#"{"line":"expanded","id":3,"entries":[{"id":4200,"text":"文档"}]}"#,
            ),
            (Line::Accepted { id: 4 }, r#"{"line":"accepted","id":4}"#),
            (
                Line::Failed {
                    id: 5,
                    error: "menu 2 is not the last one built".into(),
                },
                r#"{"line":"failed","id":5,"error":"menu 2 is not the last one built"}"#,
            ),
            (
                Line::Changed {
                    menu: 2,
                    sub: 0,
                    entries: vec![Entry {
                        id: 4120,
                        text: "PF command test".into(),
                        grey: true,
                        ..Entry::default()
                    }],
                },
                r#"{"line":"changed","menu":2,"sub":0,"entries":[{"id":4120,"text":"PF command test","grey":true}]}"#,
            ),
            (
                Line::Done {
                    menu: 2,
                    entry: 4100,
                    error: None,
                    in_front: true,
                    busy: false,
                },
                r#"{"line":"done","menu":2,"entry":4100,"in_front":true,"busy":false}"#,
            ),
            (
                Line::Done {
                    menu: 2,
                    entry: 4101,
                    error: Some("0x80004005".into()),
                    in_front: false,
                    busy: true,
                },
                r#"{"line":"done","menu":2,"entry":4101,"error":"0x80004005","in_front":false,"busy":true}"#,
            ),
            (
                Line::Failed {
                    id: 6,
                    error: ERROR_BUSY.into(),
                },
                r#"{"line":"failed","id":6,"error":"busy"}"#,
            ),
            (
                Line::Failed {
                    id: 7,
                    error: ERROR_CRASHING.into(),
                },
                r#"{"line":"failed","id":7,"error":"crashing"}"#,
            ),
            (Line::Idle, r#"{"line":"idle"}"#),
            (
                Line::Log {
                    level: "info".into(),
                    text: "shell extension loaded module=7-zip.dll".into(),
                },
                r#"{"line":"log","level":"info","text":"shell extension loaded module=7-zip.dll"}"#,
            ),
            (
                Line::Stage {
                    what: "made".into(),
                    ms: 41,
                },
                r#"{"line":"stage","what":"made","ms":41}"#,
            ),
            (Line::Shown, r#"{"line":"shown"}"#),
            (
                Line::Picked {
                    path: r"C:\Users\a\布局.json".into(),
                    in_front: true,
                },
                r#"{"line":"picked","path":"C:\\Users\\a\\布局.json","in_front":true}"#,
            ),
            (
                Line::Cancelled { in_front: false },
                r#"{"line":"cancelled","in_front":false}"#,
            ),
            (
                Line::VerbFailed {
                    error: "0x80004005".into(),
                },
                r#"{"line":"verb_failed","error":"0x80004005"}"#,
            ),
        ];
        for (message, json) in lines {
            assert_eq!(to_line(&message), format!("{json}\n"));
            assert_eq!(from_line::<Line>(json), Ok(message));
        }

        let selection = Selection {
            paths: vec![r"C:\a.txt".into()],
            x: 10,
            y: 20,
        };
        let json = r#"{"paths":["C:\\a.txt"],"x":10,"y":20}"#;
        assert_eq!(to_line(&selection), format!("{json}\n"));
        assert_eq!(from_line::<Selection>(json), Ok(selection));
    }

    /// The request line of a single-shot verb: written out, read back, and refused when it is
    /// of another version or no request.
    #[test]
    fn a_single_shot_request_is_one_line_with_its_version() {
        let dialog = Dialog {
            version: VERSION,
            save: true,
            options: 0x42,
            filters: vec![("JSON 文件 (*.json)".into(), "*.json".into())],
            extension: "json".into(),
            name: "pecofence-2026-12-07.json".into(),
            title: "导出 PecoFence 配置".into(),
            at: Some((-1200, 40)),
        };
        let json = r#"{"version":2,"save":true,"options":66,"filters":[["JSON 文件 (*.json)","*.json"]],"extension":"json","name":"pecofence-2026-12-07.json","title":"导出 PecoFence 配置","at":[-1200,40]}"#;
        assert_eq!(to_line(&dialog), format!("{json}\n"));
        assert_eq!(single_request::<Dialog>(json), Ok(dialog.clone()));
        let older = json.replace(r#""version":2"#, r#""version":1"#);
        assert!(single_request::<Dialog>(&older).is_err());
        // The same request for a process that is kept: one more field names its verb.
        let again = to_line(&again(VERB_DIALOG, &dialog));
        assert!(
            again.starts_with(r#"{"again":"dialog","at":[-1200,40],"#),
            "{again}"
        );
        assert_eq!(again_verb(&again).as_deref(), Some(VERB_DIALOG));
        assert_eq!(single_request::<Dialog>(&again), Ok(dialog.clone()));
        assert_eq!(again_verb(json), None);
        assert!(single_request::<Dialog>(r#"{"paths":["C:\\a.txt"],"x":1,"y":2}"#).is_err());
        assert!(single_request::<Dialog>(r#"{"version":2}"#).is_err());
        assert!(single_request::<Dialog>("").is_err());
    }

    #[test]
    fn a_line_that_is_no_message_is_an_error_and_not_a_panic() {
        assert!(from_line::<Line>("hello from an extension's printf").is_err());
        assert!(from_line::<Line>(r#"{"line":"later","id":1}"#).is_err());
        assert!(from_line::<Request>("").is_err());
        // A field a newer peer added is ignored; one that is missing is an error.
        assert_eq!(
            from_line::<Line>(r#"{"line":"accepted","id":7,"extra":true}"#),
            Ok(Line::Accepted { id: 7 })
        );
        assert!(from_line::<Line>(r#"{"line":"accepted"}"#).is_err());
    }
}
