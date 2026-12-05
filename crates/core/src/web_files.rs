//! Files of a picked folder for a web plugin's page (`pf.folder.url`): which kinds of files a
//! page may be given an address for, the address (`_files/<number>/<name>`, made by the app and
//! alive as long as the page), and how a request for it is answered, whole or by `Range`, so
//! that an `<audio>` or `<video>` can play and seek in a song or a film without the page ever
//! holding it. Text and arithmetic only: the app resolves links and checks the folder, so the
//! rules run and are tested anywhere.

use std::collections::{HashMap, VecDeque};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The first part of the path of such an address, after the plugin's origin.
pub const PREFIX: &str = "_files/";

/// The most addresses a page holds; the oldest go first (the page asks again).
pub const MAX_FILES: usize = 20_000;

/// The most bytes of an answer held in memory. A longer answer to a request that runs to the end
/// of the file (what a player sends: `bytes=0-`, `bytes=1234567-`) is read from the file as the
/// browser takes it ([`Body::File`]): for an address of its own scheme the browser takes the
/// length of the first answer for the file's length, so an answer cut short ends the song there.
pub const IN_MEMORY: u64 = 4 * 1024 * 1024;

/// The kinds of files a page gets an address for, with the type each is served as: sound and
/// video a browser can play, the pictures of an album, and the texts of lyrics and subtitles.
/// Never a program, a script, a page or a library: nothing a browser would run.
const TYPES: [(&str, &str); 38] = [
    ("mp3", "audio/mpeg"),
    ("mp2", "audio/mpeg"),
    ("m4a", "audio/mp4"),
    ("m4b", "audio/mp4"),
    ("aac", "audio/aac"),
    ("wav", "audio/wav"),
    ("flac", "audio/flac"),
    ("ogg", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("opus", "audio/ogg"),
    ("weba", "audio/webm"),
    ("aif", "audio/aiff"),
    ("aiff", "audio/aiff"),
    ("au", "audio/basic"),
    ("wma", "audio/x-ms-wma"),
    ("mka", "audio/x-matroska"),
    ("mp4", "video/mp4"),
    ("m4v", "video/mp4"),
    ("mov", "video/quicktime"),
    ("webm", "video/webm"),
    ("ogv", "video/ogg"),
    ("mkv", "video/x-matroska"),
    ("avi", "video/x-msvideo"),
    ("wmv", "video/x-ms-wmv"),
    ("asf", "video/x-ms-asf"),
    ("mpg", "video/mpeg"),
    ("mpeg", "video/mpeg"),
    ("m2ts", "video/mp2t"),
    ("mts", "video/mp2t"),
    ("3gp", "video/3gpp"),
    ("3g2", "video/3gpp2"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("png", "image/png"),
    ("webp", "image/webp"),
    ("lrc", "text/plain"),
    ("srt", "text/plain"),
    ("vtt", "text/plain"),
];

/// The playlists a page may ask the user for (`pf.folder.pickFile`), besides the kinds it gets an
/// address for: files it reads as text.
pub const PLAYLISTS: [&str; 4] = ["m3u", "m3u8", "pls", "wpl"];

/// The kinds of files of a `pf.folder.pickFile` request (a list of at most 16 extensions, without
/// a dot or a star), each one a kind of file a page may be given: the ones of [`type_of`] and the
/// playlists. None when the request is anything else, so a plugin cannot ask for a program.
pub fn pick_kinds(request: &serde_json::Value) -> Option<Vec<String>> {
    let list = request.as_array().filter(|l| (1..=16).contains(&l.len()))?;
    list.iter()
        .map(|k| {
            let kind = k.as_str()?.to_ascii_lowercase();
            let known = PLAYLISTS.contains(&kind.as_str()) || type_of(&kind).is_some();
            let plain =
                (1..=8).contains(&kind.len()) && kind.bytes().all(|c| c.is_ascii_alphanumeric());
            (known && plain).then_some(kind)
        })
        .collect()
}

/// The type a file with extension `ext` is served as (any letter case), or None when a page gets
/// no address for it. A `.txt` is one too: the lyrics next to a song.
pub fn type_of(ext: &str) -> Option<&'static str> {
    let ext = ext.to_ascii_lowercase();
    if ext == "txt" {
        return Some("text/plain");
    }
    TYPES.iter().find(|(e, _)| *e == ext).map(|(_, t)| *t)
}

/// The type of the file at `path`, by its extension.
pub fn type_of_path(path: &Path) -> Option<&'static str> {
    type_of(path.extension()?.to_str()?)
}

/// The name of `path` as the address carries it: letters, digits, `.`, `_` and `-` (the rest is
/// `_`), at most 64 characters, the extension kept. Only for the eye in a log: the number
/// finds the file.
fn plain_name(path: &Path) -> String {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let plain: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let skip = plain.chars().count().saturating_sub(64);
    plain.chars().skip(skip).collect()
}

/// The addresses a page was given: a number for each file (its real path, as the app resolved
/// it), the same number for the same file.
#[derive(Debug, Default)]
pub struct Files {
    next: u64,
    by_number: HashMap<u64, PathBuf>,
    by_path: HashMap<PathBuf, u64>,
    order: VecDeque<u64>,
}

impl Files {
    /// The address (the path after the plugin's origin) of the file at `path`, which the caller
    /// made sure is a file of a picked folder of a kind of [`type_of_path`].
    pub fn add(&mut self, path: PathBuf) -> String {
        let name = plain_name(&path);
        if let Some(number) = self.by_path.get(&path) {
            return format!("{PREFIX}{number}/{name}");
        }
        if self.order.len() >= MAX_FILES
            && let Some(old) = self.order.pop_front()
            && let Some(gone) = self.by_number.remove(&old)
        {
            self.by_path.remove(&gone);
        }
        self.next += 1;
        let number = self.next;
        self.order.push_back(number);
        self.by_path.insert(path.clone(), number);
        self.by_number.insert(number, path);
        format!("{PREFIX}{number}/{name}")
    }

    /// The file an address `path` (after the plugin's origin) stands for.
    pub fn get(&self, path: &str) -> Option<&Path> {
        let rest = path.strip_prefix(PREFIX)?;
        let (number, name) = rest.split_once('/')?;
        let number = number.parse::<u64>().ok()?;
        let file = self.by_number.get(&number)?;
        // The name is for the eye, but a wrong one is not this address.
        (name == plain_name(file)).then_some(file.as_path())
    }
}

/// What a `Range` header asks for, against a file of `len` bytes.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// The whole file (no header, or one this server does not read: one range only).
    All,
    /// Bytes `start` to `end`, both inclusive.
    Part(u64, u64),
    /// Nothing the file has.
    Beyond,
}

/// Reads a `Range` header (`bytes=0-`, `bytes=100-199`, `bytes=-500`).
pub fn asked(header: Option<&str>, len: u64) -> Asked {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return Asked::All;
    };
    if spec.contains(',') {
        return Asked::All;
    }
    let Some((from, to)) = spec.split_once('-') else {
        return Asked::All;
    };
    let (from, to) = (from.trim(), to.trim());
    let part = match (from.parse::<u64>(), to.parse::<u64>()) {
        // The last `to` bytes.
        (Err(_), Ok(to)) if from.is_empty() && to > 0 => {
            (len > 0).then(|| (len.saturating_sub(to), len - 1))
        }
        (Ok(from), Ok(to)) if to >= from => (from < len).then(|| (from, to.min(len - 1))),
        (Ok(from), Err(_)) if to.is_empty() => (from < len).then(|| (from, len - 1)),
        _ => return Asked::All,
    };
    part.map_or(Asked::Beyond, |(a, b)| Asked::Part(a, b))
}

/// What an answer carries.
#[derive(Debug, PartialEq, Eq)]
pub enum Body {
    /// These bytes.
    Bytes(Vec<u8>),
    /// The file from `start` to its end, read as the browser takes it (the app opens a stream).
    File { start: u64 },
}

/// An answer to a request for a file's bytes.
#[derive(Debug, PartialEq, Eq)]
pub struct Served {
    pub status: u16,
    pub reason: &'static str,
    /// `Content-Range` of a partial answer (`bytes 0-99/1000`, or `bytes */1000` for none).
    pub content_range: Option<String>,
    /// The bytes the answer carries (`Content-Length`).
    pub length: u64,
    pub body: Body,
}

impl Served {
    fn status(status: u16, reason: &'static str) -> Self {
        Self {
            status,
            reason,
            content_range: None,
            length: 0,
            body: Body::Bytes(Vec::new()),
        }
    }
}

/// The answer to a request for `file`, whose first `Range` header is `range`: 404 when the file
/// is not there (any more) or is not the same file the address was made for, 416 when the range
/// is beyond its end, else 206 (200 without a range) with the bytes asked for: in memory up to
/// [`IN_MEMORY`], and for a longer request that runs to the end of the file, the file itself from
/// where it starts. A longer request that stops before the end gets its first [`IN_MEMORY`]
/// bytes (a client reading by ranges asks for the rest). `file` is the real path the address was
/// made with.
pub fn serve(file: &Path, range: Option<&str>) -> Served {
    // A link put there after the address was made does not lead out.
    if std::fs::canonicalize(file).ok().as_deref() != Some(file) {
        return Served::status(404, "Not Found");
    }
    let Ok(mut open) = std::fs::File::open(file) else {
        return Served::status(404, "Not Found");
    };
    let Ok(meta) = open.metadata() else {
        return Served::status(404, "Not Found");
    };
    if !meta.is_file() {
        return Served::status(404, "Not Found");
    }
    let len = meta.len();
    let (start, end, partial) = match asked(range, len) {
        Asked::Beyond => {
            return Served {
                content_range: Some(format!("bytes */{len}")),
                ..Served::status(416, "Range Not Satisfiable")
            };
        }
        Asked::Part(a, b) => (a, b, true),
        Asked::All => (0, len.saturating_sub(1), false),
    };
    let (status, reason) = if partial {
        (206, "Partial Content")
    } else {
        (200, "OK")
    };
    let to_end = len == 0 || end == len - 1;
    let wanted = if len == 0 { 0 } else { end - start + 1 };
    if wanted > IN_MEMORY && to_end {
        return Served {
            status,
            reason,
            content_range: partial.then(|| format!("bytes {start}-{end}/{len}")),
            length: wanted,
            body: Body::File { start },
        };
    }
    let end = end.min(start.saturating_add(IN_MEMORY).saturating_sub(1));
    let wanted = if len == 0 { 0 } else { end - start + 1 };
    let mut body = Vec::with_capacity(wanted as usize);
    let read = open
        .seek(SeekFrom::Start(start))
        .and_then(|_| open.take(wanted).read_to_end(&mut body));
    if read.is_err() {
        return Served::status(404, "Not Found");
    }
    // A file that shrank while it was read.
    let end = start + body.len().max(1) as u64 - 1;
    Served {
        status,
        reason,
        content_range: partial.then(|| format!("bytes {start}-{end}/{len}")),
        length: body.len() as u64,
        body: Body::Bytes(body),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pecofence-web-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(name);
        std::fs::write(&file, bytes).unwrap();
        std::fs::canonicalize(file).unwrap()
    }

    #[test]
    fn only_media_pictures_and_texts_get_an_address() {
        assert_eq!(type_of("MP3"), Some("audio/mpeg"));
        assert_eq!(type_of("mkv"), Some("video/x-matroska"));
        assert_eq!(type_of("lrc"), Some("text/plain"));
        assert_eq!(type_of("txt"), Some("text/plain"));
        for no in [
            "exe", "ps1", "bat", "js", "html", "svg", "dll", "lnk", "json", "",
        ] {
            assert_eq!(type_of(no), None, "{no}");
        }
        assert_eq!(
            type_of_path(Path::new(r"C:\Music\a.FLAC")),
            Some("audio/flac")
        );
        assert_eq!(type_of_path(Path::new(r"C:\Music\noext")), None);
    }

    #[test]
    fn a_plugin_may_ask_for_a_playlist_or_media_never_a_program() {
        let kinds = |v: serde_json::Value| pick_kinds(&v);
        assert_eq!(
            kinds(serde_json::json!(["m3u", "M3U8", "pls", "wpl"])),
            Some(vec![
                "m3u".into(),
                "m3u8".into(),
                "pls".into(),
                "wpl".into()
            ])
        );
        assert_eq!(
            kinds(serde_json::json!(["mp3", "flac"])).map(|k| k.len()),
            Some(2)
        );
        for no in [
            serde_json::json!([]),
            serde_json::json!("m3u"),
            serde_json::json!(["exe"]),
            serde_json::json!(["m3u", "ps1"]),
            serde_json::json!(["*.m3u"]),
            serde_json::json!([".m3u"]),
            serde_json::json!([3]),
            serde_json::Value::Array(vec!["mp3".into(); 17]),
        ] {
            assert_eq!(kinds(no.clone()), None, "{no}");
        }
    }

    #[test]
    fn an_address_is_the_same_for_a_file_and_needs_its_name() {
        let mut files = Files::default();
        // Joined, not written with backslashes: on the dev box (Linux) a backslash is no separator.
        let path = Path::new("Music").join("Café del Mar - 01.mp3");
        let a = files.add(path.clone());
        assert_eq!(a, "_files/1/Caf__del_Mar_-_01.mp3");
        assert_eq!(files.add(path.clone()), a);
        assert_eq!(files.get(&a), Some(path.as_path()));
        assert_eq!(files.get("_files/1/other.mp3"), None);
        assert_eq!(files.get("_files/2/Caf__del_Mar_-_01.mp3"), None);
        assert_eq!(files.get("_files/x/a.mp3"), None);
        assert_eq!(files.get("other/1/Caf__del_Mar_-_01.mp3"), None);
        // A number is never used twice.
        assert!(
            files
                .add(Path::new("Music").join("b.mp3"))
                .starts_with("_files/2/")
        );
    }

    #[test]
    fn the_oldest_address_goes_when_there_are_too_many() {
        let mut files = Files::default();
        let first = files.add(PathBuf::from(r"C:\Music\0.mp3"));
        for n in 1..=MAX_FILES {
            files.add(PathBuf::from(format!(r"C:\Music\{n}.mp3")));
        }
        assert_eq!(files.get(&first), None);
        assert_eq!(files.order.len(), MAX_FILES);
        assert_eq!(files.by_path.len(), MAX_FILES);
    }

    #[test]
    fn a_range_header_is_read_as_a_browser_writes_it() {
        assert_eq!(asked(None, 1000), Asked::All);
        assert_eq!(asked(Some("bytes=0-"), 1000), Asked::Part(0, 999));
        assert_eq!(asked(Some("bytes=100-199"), 1000), Asked::Part(100, 199));
        assert_eq!(asked(Some("bytes=900-5000"), 1000), Asked::Part(900, 999));
        assert_eq!(asked(Some("bytes=-100"), 1000), Asked::Part(900, 999));
        assert_eq!(asked(Some("bytes=-5000"), 1000), Asked::Part(0, 999));
        assert_eq!(asked(Some("bytes=1000-"), 1000), Asked::Beyond);
        assert_eq!(asked(Some("bytes=0-"), 0), Asked::Beyond);
        // One range only; what is not a range is no range.
        assert_eq!(asked(Some("bytes=0-1,5-6"), 1000), Asked::All);
        assert_eq!(asked(Some("items=0-1"), 1000), Asked::All);
        assert_eq!(asked(Some("bytes=5-1"), 1000), Asked::All);
        assert_eq!(asked(Some("bytes=-"), 1000), Asked::All);
    }

    fn bytes(served: &Served) -> &[u8] {
        match &served.body {
            Body::Bytes(b) => b,
            Body::File { .. } => panic!("a file, not bytes"),
        }
    }

    #[test]
    fn a_file_is_served_whole_or_by_pieces() {
        let data: Vec<u8> = (0..=255u8).cycle().take(10_000).collect();
        let file = temp("serve.mp3", &data);
        let whole = serve(&file, None);
        assert_eq!(
            (whole.status, whole.length, bytes(&whole).len()),
            (200, 10_000, 10_000)
        );
        assert_eq!(whole.content_range, None);
        let part = serve(&file, Some("bytes=100-199"));
        assert_eq!((part.status, part.length), (206, 100));
        assert_eq!(part.content_range.as_deref(), Some("bytes 100-199/10000"));
        assert_eq!(bytes(&part), &data[100..200]);
        let tail = serve(&file, Some("bytes=-4"));
        assert_eq!(tail.content_range.as_deref(), Some("bytes 9996-9999/10000"));
        assert_eq!(bytes(&tail), &data[9996..]);
        let beyond = serve(&file, Some("bytes=10000-"));
        assert_eq!(beyond.status, 416);
        assert_eq!(beyond.content_range.as_deref(), Some("bytes */10000"));
        assert!(serve(&file.with_file_name("gone.mp3"), None).status == 404);
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn a_long_request_to_the_end_is_read_from_the_file_and_the_others_are_cut() {
        let len = IN_MEMORY as usize * 2 + 10;
        let file = temp("big.mp4", &vec![7u8; len]);
        // What a player sends: the whole file, or from a place to the end, with the length of
        // all of it (an answer cut short would end the file there).
        let all = serve(&file, None);
        assert_eq!(
            (all.status, all.length, &all.body),
            (200, len as u64, &Body::File { start: 0 })
        );
        assert_eq!(all.content_range, None);
        let open = serve(&file, Some("bytes=0-"));
        assert_eq!((open.status, open.length), (206, len as u64));
        let want = format!("bytes 0-{}/{len}", len - 1);
        assert_eq!(open.content_range.as_deref(), Some(want.as_str()));
        let from = serve(&file, Some(&format!("bytes={}-", IN_MEMORY * 2)));
        assert_eq!(
            (from.status, from.length, &from.body),
            (206, 10, &Body::Bytes(vec![7; 10]))
        );
        let middle = serve(&file, Some("bytes=5-"));
        assert_eq!(
            (middle.length, &middle.body),
            (len as u64 - 5, &Body::File { start: 5 })
        );
        // A long range that stops before the end gets its first IN_MEMORY bytes.
        let cut = serve(&file, Some(&format!("bytes=0-{}", len - 2)));
        assert_eq!((cut.status, cut.length), (206, IN_MEMORY));
        let want = format!("bytes 0-{}/{len}", IN_MEMORY - 1);
        assert_eq!(cut.content_range.as_deref(), Some(want.as_str()));
        assert_eq!(bytes(&cut).len() as u64, IN_MEMORY);
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn an_empty_file_and_a_folder_are_answered() {
        let file = temp("empty.mp3", b"");
        let whole = serve(&file, None);
        assert_eq!(
            (whole.status, whole.length, bytes(&whole).len()),
            (200, 0, 0)
        );
        assert_eq!(serve(&file, Some("bytes=0-")).status, 416);
        let dir = file.parent().unwrap().to_path_buf();
        assert_eq!(serve(&dir, None).status, 404);
        let _ = std::fs::remove_file(file);
    }

    #[cfg(windows)]
    #[test]
    fn a_path_that_is_not_the_real_one_is_not_served() {
        let file = temp("real.mp3", b"abc");
        // The same file by another spelling (Windows ignores the letter case) is not the real
        // path the address was made with: what is served is what was checked.
        let other = file.with_file_name("REAL.MP3");
        assert_eq!(serve(&other, None).status, 404);
        assert_eq!(serve(&file, None).status, 200);
        let _ = std::fs::remove_file(file);
    }
}
