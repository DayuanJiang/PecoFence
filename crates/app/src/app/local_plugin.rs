//! Register unpacked WebView plugins in place, or extract an archive to the chosen folder.
mod archive;
pub(super) use archive::filter as archive_filter;

use pecofence_core::plugins as list;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::Read;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

// Not a valid plugin file name. This is written by the installer, never by the package.
pub(super) const SOURCE_MARKER: &str = ".local-source";

pub(super) struct Prepared {
    pub source: PathBuf,
    pub manifest: list::Manifest,
    files: Option<Vec<(String, Vec<u8>)>>,
}

pub(super) struct Stage(pub PathBuf);

impl Stage {
    fn new(root: &Path) -> std::io::Result<Self> {
        let path = root.join(format!(".new-local-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // Publication owns its individual files. Keep anything another process added.
        let _ = fs::remove_dir(&self.0);
    }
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
        return Err("Select a WebView plugin compatible with this PecoFence version".into());
    }
    Ok(m)
}

pub(super) fn from_dir(path: &Path) -> Result<list::Manifest> {
    let manifest = web_manifest(&read_asset(path, "plugin.json")?)?;
    read_asset(path, manifest.main_file())?;
    read_asset(path, "README.md")?;
    Ok(manifest)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum DefaultPathError {
    InvalidPath,
    FolderUnavailable,
}

pub(super) fn default_path(value: &str) -> std::result::Result<Option<String>, DefaultPathError> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    let text = value.replace('/', "\\");
    let parts = if let Some(unc) = text.strip_prefix(r"\\") {
        let mut names = unc.split('\\');
        if names.next().is_none_or(str::is_empty) || names.next().is_none_or(str::is_empty) {
            None
        } else {
            Some(unc)
        }
    } else if text.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && text.get(1..3) == Some(":\\")
    {
        text.get(3..)
    } else {
        None
    };
    if parts.is_none_or(|s| {
        !s.split('\\')
            .filter(|v| !v.is_empty())
            .all(pecofence_core::folder_write::valid_directory_name)
    }) {
        return Err(DefaultPathError::InvalidPath);
    }
    match fs::metadata(&text) {
        Ok(meta) if meta.is_dir() => Ok(Some(text)),
        _ => Err(DefaultPathError::FolderUnavailable),
    }
}

pub(super) fn prepare(source: PathBuf, archive: bool) -> Result<Prepared> {
    if archive {
        return archive::prepare(source);
    }
    Ok(Prepared {
        manifest: from_dir(&source)?,
        source,
        files: None,
    })
}

impl Prepared {
    pub fn is_archive(&self) -> bool {
        self.files.is_some()
    }

    pub fn load(
        &self,
        destination: Option<&Path>,
        approve: impl FnOnce() -> Result<()>,
    ) -> Result<PathBuf> {
        let Some(files) = &self.files else {
            if from_dir(&self.source)? != self.manifest {
                return Err("Plugin manifest changed".into());
            }
            approve()?;
            return Ok(self.source.clone());
        };
        archive::extract(
            files,
            destination.ok_or("Choose a destination folder")?,
            approve,
        )
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::io::Write;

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

    fn archive(path: &Path, prefix: &str, extra: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, bytes) in FILES.iter().chain(extra) {
            zip.start_file(
                format!("{prefix}{name}"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn folder_runs_in_place_and_sees_edits() {
        let tmp = tree();
        let src = tmp.0.join("source");
        fs::create_dir(&src).unwrap();
        for (name, body) in FILES {
            fs::write(src.join(name), body).unwrap();
        }
        let p = prepare(src.clone(), false).unwrap();
        fs::write(src.join("index.html"), b"edited").unwrap();
        assert_eq!(p.load(None, || Ok(())).unwrap(), src);
        assert_eq!(read_asset(&src, "index.html").unwrap(), b"edited");
    }

    #[test]
    fn root_and_wrapped_zips_extract_only_to_a_new_destination() {
        for prefix in ["", "webdemo/"] {
            let tmp = tree();
            let zip = tmp.0.join("source.zip");
            archive(&zip, prefix, &[("images/icon.svg", b"<svg/>")]);
            let p = prepare(zip, true).unwrap();
            let dest = tmp.0.join("webdemo");
            let dir = p.load(Some(&dest), || Ok(())).unwrap();
            assert_eq!(dir, tmp.0.join("webdemo"));
            assert!(dir.join("images/icon.svg").is_file());
            assert!(p.load(Some(&dest), || Ok(())).is_err());
        }
    }

    #[test]
    fn approval_failure_preserves_the_destination_and_allows_the_same_retry() {
        let tmp = tree();
        let zip = tmp.0.join("source.zip");
        archive(&zip, "", &[("images/icon.svg", b"icon")]);
        let p = prepare(zip, true).unwrap();
        for existing in [false, true] {
            let dest = tmp.0.join(format!("chosen-{existing}"));
            if existing {
                fs::create_dir(&dest).unwrap();
            }
            let err = p
                .load(Some(&dest), || Err("approval refused".into()))
                .unwrap_err();
            assert_eq!(err, "approval refused");
            assert_eq!(dest.exists(), existing);
            if existing {
                assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
            }
            p.load(Some(&dest), || Ok(())).unwrap();
            assert_eq!(from_dir(&dest).unwrap(), p.manifest);
        }
        let dest = tmp.0.join("concurrent");
        let other = dest.join("images/user.txt");
        let err = p
            .load(Some(&dest), || {
                fs::write(&other, "keep").unwrap();
                assert!(fs::write(dest.join("index.html"), "edit").is_err());
                Err("approval refused".into())
            })
            .unwrap_err();
        assert!(err.contains("images"), "{err}");
        assert_eq!(fs::read_to_string(other).unwrap(), "keep");
        assert!(!dest.join("plugin.json").exists());
        assert!(!dest.join("images/icon.svg").exists());
    }

    #[test]
    fn all_supported_archives_use_the_same_preview_and_destination() {
        use std::process::Command;
        // A locally generated RAR4 sample with three uncompressed plugin files.
        const RAR: &[u8] =
            include_bytes!("../../../../scripts/wintest/assets/local-plugin-test-sample.rar");
        let tmp = tree();
        let source = tmp.0.join("source");
        fs::create_dir(&source).unwrap();
        for (name, body) in FILES {
            fs::write(source.join(name), body).unwrap();
        }
        let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\tar.exe");
        for (ext, format) in [
            ("zip", "zip"),
            ("7z", "7zip"),
            ("tar", "ustar"),
            ("tar.gz", "ustar"),
            ("tgz", "ustar"),
            ("rar", "rar"),
        ] {
            let path = tmp.0.join(format!("測試.{ext}"));
            if ext == "rar" {
                fs::write(&path, RAR).unwrap();
            } else {
                let mut command = Command::new(&tar);
                command
                    .current_dir(&source)
                    .args(["-cf", "-", "--format", format]);
                if matches!(ext, "tgz" | "tar.gz") {
                    command.arg("-z");
                }
                let result = command.arg(".").output().unwrap();
                assert!(result.status.success(), "{ext}: {:?}", result.stderr);
                fs::write(&path, result.stdout).unwrap();
            }
            let preview = prepare(path.clone(), true).unwrap_or_else(|err| panic!("{ext}: {err}"));
            fs::remove_file(path).unwrap();
            let dest = tmp.0.join(format!("chosen-{ext}"));
            fs::create_dir(&dest).unwrap();
            assert_eq!(preview.load(Some(&dest), || Ok(())).unwrap(), dest);
            assert_eq!(from_dir(&dest).unwrap(), preview.manifest);
            assert!(preview.load(Some(&dest), || Ok(())).is_err());
        }
    }

    #[test]
    fn default_directory_handles_windows_paths_and_invalid_edits() {
        let tmp = tree();
        let path = tmp.0.display().to_string();
        assert_eq!(default_path(&format!("  {path}   ")).unwrap(), Some(path));
        assert_eq!(default_path("   ").unwrap(), None);
        for invalid in [
            r"C:relative",
            r"C:\Downloads?",
            r"C:\a|b",
            r"C:\a:b",
            r"C:\CON.txt",
            r"\\server",
            r"\\?\C:\windows",
            r"C:\aa\..\bb",
        ] {
            assert_eq!(
                default_path(invalid),
                Err(DefaultPathError::InvalidPath),
                "{invalid}"
            );
        }
        let file = tmp.0.join("file.txt");
        fs::write(&file, "x").unwrap();
        for path in [tmp.0.join("missing"), file] {
            assert_eq!(
                default_path(path.to_str().unwrap()),
                Err(DefaultPathError::FolderUnavailable)
            );
        }
    }

    #[test]
    fn invalid_archives_leave_no_installed_or_staged_files() {
        let tmp = tree();
        let zip = tmp.0.join("source.zip");
        let root = tmp.0.join("plugins");
        for name in ["../outside", ".local-source", "INDEX.html"] {
            archive(&zip, "", &[(name, b"unexpected")]);
            assert!(prepare(zip.clone(), true).is_err(), "{name}");
            assert!(!root.exists());
        }
        assert!(!tmp.0.join("outside").exists());
    }
}
