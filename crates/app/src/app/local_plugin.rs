//! Local plugins: a web plugin in a folder of the user's, registered where it is and read from
//! there each time its page loads.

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

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn regular(meta: &Metadata) -> bool {
    meta.file_attributes() & 0x400 == 0 && (meta.is_file() || meta.is_dir())
}

fn open_file(path: &Path) -> Result<File> {
    // Open the entry itself, including if it was replaced by a reparse point since enumeration.
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(0x0020_0000)
        .open(path)
        .map_err(error)?;
    let meta = f.metadata().map_err(error)?;
    if !regular(&meta) || !meta.is_file() {
        return Err(format!("Not a regular file: {}", path.display()));
    }
    Ok(f)
}

fn open_dir(path: &Path) -> Result<File> {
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

fn web_manifest(bytes: &[u8]) -> Result<list::Manifest> {
    let m = list::parse_manifest(bytes)?;
    if m.layer != "web"
        || list::needs_newer_app(&m, env!("CARGO_PKG_VERSION"))
        || !list::valid_plain_name(&m.id)
    {
        return Err(pecofence_core::i18n::text(
            "只能加载网页插件，并且它需要的 PecoFence 不能比现在这个版本新。",
        )
        .into());
    }
    Ok(m)
}

pub(super) fn from_dir(path: &Path) -> Result<list::Manifest> {
    if !path.join("plugin.json").is_file() {
        return Err(pecofence_core::i18n::text("这个文件夹里没有 plugin.json。").into());
    }
    let manifest = web_manifest(&read_asset(path, "plugin.json")?)?;
    read_asset(path, manifest.main_file())?;
    read_asset(path, "README.md")?;
    Ok(manifest)
}

pub(super) fn prepare(source: PathBuf) -> Result<Prepared> {
    Ok(Prepared {
        manifest: from_dir(&source)?,
        source,
    })
}

impl Prepared {
    /// Registers the folder once `approve` has kept what the user agreed to; refused when its
    /// plugin.json is no longer the one the question showed.
    pub fn load(&self, approve: impl FnOnce() -> Result<()>) -> Result<PathBuf> {
        if from_dir(&self.source)? != self.manifest {
            return Err("Plugin manifest changed".into());
        }
        approve()?;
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
        assert!(prepare(src.clone()).is_err(), "no plugin.json");
        for (name, body) in FILES {
            fs::write(src.join(name), body).unwrap();
        }
        let p = prepare(src.clone()).unwrap();
        // plugin.json asks for something else after the question was shown.
        let mut raw: serde_json::Value = serde_json::from_slice(MANIFEST).unwrap();
        raw["permissions"]["clipboard"] = "read".into();
        fs::write(src.join("plugin.json"), serde_json::to_vec(&raw).unwrap()).unwrap();
        assert!(p.load(|| Ok(())).is_err());
        // A light plugin (main.js only) is none for this way in.
        raw["layer"] = "light".into();
        fs::write(src.join("plugin.json"), serde_json::to_vec(&raw).unwrap()).unwrap();
        assert!(prepare(src).is_err());
    }
}
