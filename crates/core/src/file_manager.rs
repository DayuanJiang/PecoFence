//! A file manager that a plugin brings to 对话框跳转 (`permissions.fileManager` in plugin.json):
//! which window is its own, what that window is asked for its folder (a `WM_COPYDATA` message, as
//! Arke, Total Commander and XYplorer take it), and what of the answer may be believed.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct FileManager {
    /// The class name of its window.
    pub window: String,
    /// Its program files (`arke.exe`): the window has to be one of theirs.
    pub programs: Vec<String>,
    /// `dwData` of the message.
    pub message: u32,
    /// The question. It is part of the manifest: the plugin's code cannot change it.
    pub ask: String,
    #[serde(default)]
    pub encoding: Encoding,
}

/// How the question is sent. The answer says by itself how it is written ([`text_of`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
pub enum Encoding {
    #[default]
    #[serde(rename = "utf-8")]
    Utf8,
    #[serde(rename = "utf-16")]
    Utf16,
}

/// Windows' own windows and those PecoFence knows itself.
const TAKEN: [&str; 9] = [
    "CabinetWClass",
    "ExploreWClass",
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "ApplicationFrameWindow",
    "#32770",
    "dopus.lister",
];

impl FileManager {
    pub fn check(&self) -> Result<(), &'static str> {
        let program = |p: &String| {
            crate::plugins::valid_plain_name(p)
                && p.to_ascii_lowercase().ends_with(".exe")
                && !p.eq_ignore_ascii_case("explorer.exe")
        };
        if self.window.trim().is_empty() || self.window.chars().count() > 256 {
            Err("fileManager.window is the class name of the file manager's window")
        } else if TAKEN.iter().any(|t| t.eq_ignore_ascii_case(&self.window)) {
            Err("fileManager.window is a window of Windows' own")
        } else if !(1..=4).contains(&self.programs.len()) || !self.programs.iter().all(program) {
            Err("fileManager.programs are the names of one to four .exe files")
        } else if self.ask.is_empty() || self.ask.len() > 4096 {
            Err("fileManager.ask is a text of up to 4,096 bytes")
        } else {
            Ok(())
        }
    }

    /// Whether a window of class `class` that belongs to `program` is this file manager's.
    pub fn owns(&self, class: &str, program: &str) -> bool {
        self.window == class
            && self
                .programs
                .iter()
                .any(|p| p.eq_ignore_ascii_case(program))
    }

    pub fn question(&self) -> Vec<u8> {
        match self.encoding {
            Encoding::Utf8 => self.ask.clone().into_bytes(),
            Encoding::Utf16 => (self.ask.encode_utf16().flat_map(u16::to_le_bytes)).collect(),
        }
    }
}

/// The text of an answer, in UTF-8 or UTF-16, without the zeros at its end. A path has a colon
/// or backslashes, whose second byte is zero in UTF-16; no text in UTF-8 has a zero inside.
pub fn text_of(answer: &[u8]) -> String {
    let end = answer.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    let text = if answer[..end].contains(&0) {
        let units = answer.as_chunks::<2>().0.iter();
        let units: Vec<u16> = units.map(|c| u16::from_le_bytes(*c)).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(&answer[..end]).into_owned()
    };
    text.trim_start_matches('\u{FEFF}')
        .trim_end_matches('\0')
        .to_string()
}

/// Whether `path` is a full path that the answer really contains, in one of its texts when the
/// answer is JSON. A plugin only reads: with a path of its own making (`\\server\folder`) it
/// could have Windows sign in to that server.
pub fn answered(answer: &str, path: &str) -> bool {
    fn inside(v: &serde_json::Value, path: &str) -> bool {
        match v {
            serde_json::Value::String(s) => s.contains(path),
            serde_json::Value::Array(a) => a.iter().any(|v| inside(v, path)),
            serde_json::Value::Object(o) => o.values().any(|v| inside(v, path)),
            _ => false,
        }
    }
    let b = path.as_bytes();
    let full = path.starts_with(r"\\")
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'\\' | b'/'));
    full && match serde_json::from_str(answer) {
        Ok(json) => inside(&json, path),
        Err(_) => answer.contains(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arke() -> FileManager {
        FileManager {
            window: "ArkeWindow".into(),
            programs: vec!["arke.exe".into()],
            message: 0x454B_5241,
            ask: r#"{"v":1,"cmd":"state","selection":false}"#.into(),
            encoding: Encoding::Utf8,
        }
    }

    #[test]
    fn a_window_is_the_file_managers_by_class_and_program() {
        assert!(arke().owns("ArkeWindow", "Arke.EXE"));
        assert!(!arke().owns("ArkeWindow.Popup", "arke.exe"));
        assert!(!arke().owns("ArkeWindow", "other.exe"));
    }

    #[test]
    fn windows_own_windows_and_odd_programs_are_refused() {
        assert_eq!(arke().check(), Ok(()));
        let with = |f: fn(&mut FileManager)| {
            let mut m = arke();
            f(&mut m);
            m.check().is_err()
        };
        assert!(with(|m| m.window = "cabinetwclass".into()));
        assert!(with(|m| m.window = "#32770".into()));
        assert!(with(|m| m.window = " ".into()));
        assert!(with(|m| m.programs.clear()));
        assert!(with(|m| m.programs = vec!["explorer.exe".into()]));
        assert!(with(|m| m.programs = vec![r"C:\x\arke.exe".into()]));
        assert!(with(|m| m.programs = vec!["arke".into()]));
        assert!(with(|m| m.ask.clear()));
        assert!(with(|m| m.ask = "x".repeat(4097)));
    }

    #[test]
    fn the_question_in_both_encodings() {
        let mut m = arke();
        m.ask = "<é>".into();
        assert_eq!(m.question(), "<é>".as_bytes());
        m.encoding = Encoding::Utf16;
        assert_eq!(m.question(), [0x3C, 0, 0xE9, 0, 0x3E, 0]);
    }

    /// As Total Commander 11.58 (both kinds, with a zero at the end) and XYplorer 27.20 answer.
    #[test]
    fn an_answer_in_utf_8_or_utf_16() {
        let path = r"C:\pf\文件 A\子目录\";
        let wide = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        assert_eq!(text_of(&wide(&format!("{path}\0"))), path);
        assert_eq!(text_of(&wide(path)), path);
        assert_eq!(text_of(format!("\u{FEFF}{path}\0").as_bytes()), path);
        assert_eq!(text_of(&wide(r"\\x")), r"\\x");
        assert_eq!(text_of(b""), "");
    }

    #[test]
    fn only_a_full_path_from_the_answer_counts() {
        let json = r#"{"panes":[{"path":"C:\\Data\\R&D","tabs":["\\\\nas\\pub"]}],"n":1}"#;
        assert!(answered(json, r"C:\Data\R&D"));
        assert!(answered(json, r"\\nas\pub"));
        assert!(!answered(json, r"\\evil\x"));
        assert!(!answered(json, r"C:\\Data"));
        assert!(!answered(json, "path"));
        assert!(answered("C:\\Temp\\", "C:\\Temp\\"));
        assert!(answered("name|C:/Temp|7", "C:/Temp"));
        assert!(!answered("C:\\Temp", "Temp"));
        assert!(!answered("C:\\Temp", ""));
    }
}
