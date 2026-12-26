//! Local plugins: a plugin in a folder of the user's, registered where it is and read from
//! there each time it starts (a light plugin's main.js) or its page loads (a web plugin).

use pecofence_core::plugins as list;
use std::fs::{File, Metadata, OpenOptions};
use std::io::Read;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// A folder that was read for the question: where it is and what its plugin.json declares.
pub(super) struct Prepared {
    pub source: PathBuf,
    pub manifest: list::Manifest,
}

type Result<T> = std::result::Result<T, String>;

/// Why a folder is not loaded as a local plugin: a fixed sentence for the log (the shareable
/// log keeps no other text; feedback #375 had "local plugin not loaded why=<omitted>") and
/// what Settings shows.
pub(super) type Refused = (&'static str, String);

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn regular(meta: &Metadata) -> bool {
    meta.file_attributes() & 0x400 == 0 && (meta.is_file() || meta.is_dir())
}

fn open_file(path: &Path) -> Result<File> {
    regular_file(path, 7)
}

fn regular_file(path: &Path, share: u32) -> Result<File> {
    // Open the entry itself, including if it was replaced by a reparse point since enumeration.
    let f = OpenOptions::new()
        .read(true)
        .share_mode(share)
        .custom_flags(0x0020_0000)
        .open(path)
        .map_err(error)?;
    let meta = f.metadata().map_err(error)?;
    if !regular(&meta) || !meta.is_file() {
        return Err(format!("Not a regular file: {}", path.display()));
    }
    Ok(f)
}

pub(super) fn open_dir(path: &Path) -> Result<File> {
    let dir = OpenOptions::new()
        .read(true)
        .share_mode(3) // Permit child-file writes, but keep the directory from being renamed.
        .custom_flags(0x0220_0000)
        .open(path)
        .map_err(error)?;
    let meta = dir.metadata().map_err(error)?;
    if !regular(&meta) || !meta.is_dir() {
        return Err("Expected a regular plugin directory".into());
    }
    Ok(dir)
}

pub(super) fn private_file(path: &Path) -> Result<File> {
    let file = regular_file(path, 1)?; // Keep the checked name and contents stable.
    if !pecofence_platform::shell::single_link(&file) {
        return Err("Expected a single, regular file".into());
    }
    Ok(file)
}

pub(super) fn ensure_dirs(dir: &Path) -> std::io::Result<Vec<std::fs::File>> {
    let mut held = vec![];
    let mut chain: Vec<_> = dir.ancestors().filter(|p| p.parent().is_some()).collect();
    chain.reverse();
    for d in chain {
        if !d.try_exists()? {
            std::fs::create_dir(d)?;
        }
        held.push(open_dir(d).map_err(std::io::Error::other)?);
    }
    Ok(held)
}

/// Pin the directory chain before touching an entry. Skip the volume prefix and root.
pub(super) fn pin_dirs(dir: &Path) -> Result<Vec<File>> {
    let mut parents: Vec<_> = dir.ancestors().filter(|p| p.parent().is_some()).collect();
    parents.reverse();
    parents.into_iter().map(open_dir).collect()
}

/// Hold each directory open while reading its child. A changed link must not expand
/// an approved plugin's origin to files outside its directory.
pub(crate) fn read_asset(root: &Path, name: &str) -> Result<Vec<u8>> {
    if !list::valid_file_name(name) {
        return Err("Invalid plugin file name".into());
    }
    let mut held = Vec::new();
    let mut path = root.to_owned();
    for part in name.split('/') {
        held.push(open_dir(&path)?);
        path.push(part);
    }
    let file = open_file(&path)?;
    let max = list::FILES
        .iter()
        .find(|f| f.0 == name)
        .map_or(list::OTHER_SIZE, |f| f.1);
    let mut bytes = vec![];
    file.take(max + 1).read_to_end(&mut bytes).map_err(error)?;
    if bytes.len() as u64 > max {
        return Err(format!("Plugin file too large: {name}"));
    }
    Ok(bytes)
}

fn local_manifest(bytes: &[u8]) -> std::result::Result<list::Manifest, Refused> {
    let m = list::parse_manifest(bytes).map_err(|e| {
        (
            "plugin.json is no valid plugin.json",
            format!("plugin.json: {e}"),
        )
    })?;
    use pecofence_core::i18n;
    let app = list::running_version();
    // The one sentence for the cases without a sentence of their own (a newer interface
    // number without a version to name, the id). Both layers load: a light plugin's main.js
    // and a web plugin's page (`parse_manifest` knows no other layer).
    let general = || i18n::text("这个插件需要的 PecoFence 不能比现在这个版本新。").to_string();
    let (reason, text) = if pecofence_core::updates::is_newer(&m.min_pecofence, app) {
        (
            "the plugin needs a newer PecoFence",
            i18n::format(
                "这个插件需要 PecoFence {0} 或更新的版本，现在是 {1}。",
                &[m.min_pecofence.clone(), app.to_string()],
            ),
        )
    } else if list::needs_newer_app(&m, app) {
        ("the plugin needs a newer PecoFence", general())
    } else if !list::valid_plain_name(&m.id) {
        ("the plugin's id is no plain name", general())
    } else {
        return Ok(m);
    };
    tracing::info!(
        reason,
        api = m.api,
        app_api = list::API,
        "plugins: a local plugin.json is refused"
    );
    Err((reason, text))
}

/// The plugin.json of the folder `path` when the folder can be a local plugin: a plugin for
/// this PecoFence with its main.js (light) or its page file (web) and a README.md.
pub(super) fn from_dir(path: &Path) -> std::result::Result<list::Manifest, Refused> {
    if !path.join("plugin.json").is_file() {
        let text = pecofence_core::i18n::text("这个文件夹里没有 plugin.json。");
        return Err(("the folder has no plugin.json", text.into()));
    }
    // The file's name goes before Windows' own words: "The system cannot find the file
    // specified" alone did not say that it was the README.md.
    let read = |name: &str, reason: &'static str| {
        read_asset(path, name).map_err(|e| (reason, format!("{name}: {e}")))
    };
    let manifest = local_manifest(&read("plugin.json", "plugin.json cannot be read")?)?;
    let missing = match manifest.layer.as_str() {
        "web" => "the page file is missing or cannot be read",
        _ => "main.js is missing or cannot be read",
    };
    read(manifest.main_file(), missing)?;
    read("README.md", "README.md is missing or cannot be read")?;
    Ok(manifest)
}

pub(super) fn prepare(source: PathBuf) -> std::result::Result<Prepared, Refused> {
    Ok(Prepared {
        manifest: from_dir(&source)?,
        source,
    })
}

impl Prepared {
    /// Registers the folder once `approve` has kept what the user agreed to; refused when its
    /// plugin.json is no longer the one the question showed.
    pub fn load(
        &self,
        approve: impl FnOnce() -> Result<()>,
    ) -> std::result::Result<PathBuf, Refused> {
        if from_dir(&self.source)? != self.manifest {
            return Err((
                "plugin.json changed since the question",
                pecofence_core::i18n::text("plugin.json 在确认之后被改过，请重新加载。").into(),
            ));
        }
        approve().map_err(|e| ("the approval could not be kept", e))?;
        Ok(self.source.clone())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::fs;

    const MANIFEST: &[u8] =
        include_bytes!("../../../../scripts/wintest/assets/webdemo/plugin.json");
    const FILES: [(&str, &[u8]); 3] = [
        ("plugin.json", MANIFEST),
        ("index.html", b"preview"),
        ("README.md", b"Web demo"),
    ];

    pub(in crate::app) struct TestDir(pub PathBuf);

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub(in crate::app) fn tree() -> TestDir {
        let path = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&path).unwrap();
        TestDir(path)
    }

    #[test]
    fn folder_runs_in_place_and_sees_edits() {
        let tmp = tree();
        let src = tmp.0.join("source");
        fs::create_dir(&src).unwrap();
        for (name, body) in FILES {
            fs::write(src.join(name), body).unwrap();
        }
        let p = prepare(src.clone()).unwrap();
        fs::write(src.join("index.html"), b"edited").unwrap();
        assert_eq!(p.load(|| Ok(())).unwrap(), src);
        assert_eq!(read_asset(&src, "index.html").unwrap(), b"edited");
    }

    #[test]
    fn a_folder_that_is_no_web_plugin_or_changed_since_the_question_is_refused() {
        let tmp = tree();
        let src = tmp.0.join("source");
        fs::create_dir(&src).unwrap();
        // The reason for the log, and what Settings shows.
        let why = |src: &Path| prepare(src.to_owned()).err().unwrap();
        assert_eq!(why(&src).0, "the folder has no plugin.json");
        // Each missing file is named, in the log and before Windows' own words in Settings.
        fs::write(src.join("plugin.json"), MANIFEST).unwrap();
        let (reason, text) = why(&src);
        assert_eq!(reason, "the page file is missing or cannot be read");
        assert!(text.starts_with("index.html: "), "{text}");
        fs::write(src.join("index.html"), b"preview").unwrap();
        let (reason, text) = why(&src);
        assert_eq!(reason, "README.md is missing or cannot be read");
        assert!(text.starts_with("README.md: "), "{text}");
        fs::write(src.join("README.md"), b"Web demo").unwrap();
        let p = prepare(src.clone()).ok().unwrap();
        // plugin.json asks for something else after the question was shown.
        let mut raw: serde_json::Value = serde_json::from_slice(MANIFEST).unwrap();
        raw["permissions"]["clipboard"] = "read".into();
        fs::write(src.join("plugin.json"), serde_json::to_vec(&raw).unwrap()).unwrap();
        let changed = p.load(|| Ok(())).err().unwrap();
        assert_eq!(changed.0, "plugin.json changed since the question");
        let kept = prepare(src.clone()).ok().unwrap();
        let refused = kept.load(|| Err("disk full".into())).err().unwrap();
        assert_eq!(refused.0, "the approval could not be kept");
        // A light plugin loads with its main.js.
        raw["layer"] = "light".into();
        fs::write(src.join("plugin.json"), serde_json::to_vec(&raw).unwrap()).unwrap();
        let (reason, text) = why(&src);
        assert_eq!(reason, "main.js is missing or cannot be read");
        assert!(text.starts_with("main.js: "), "{text}");
        fs::write(src.join("main.js"), b"pf.show({ rows: [] })").unwrap();
        assert_eq!(prepare(src.clone()).ok().unwrap().manifest.layer, "light");
        raw["layer"] = "web".into();
        raw["minPecoFence"] = "99.0.0".into();
        fs::write(src.join("plugin.json"), serde_json::to_vec(&raw).unwrap()).unwrap();
        let (reason, text) = why(&src);
        assert_eq!(reason, "the plugin needs a newer PecoFence");
        assert!(text.contains("99.0.0"), "{text}");
        fs::write(src.join("plugin.json"), b"{ not json").unwrap();
        let (reason, text) = why(&src);
        assert_eq!(reason, "plugin.json is no valid plugin.json");
        assert!(text.starts_with("plugin.json: "), "{text}");
    }
}
