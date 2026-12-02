//! Decode supported containers to one ZIP entry reader. Windows bsdtar transcodes
//! to stdout with stored entries; it never extracts a member to the filesystem.
use super::{Prepared, Result, Stage, error, open_file, web_manifest};
use pecofence_core::plugins::{self as list, MAX_TOTAL};
use pecofence_platform::job::KillOnCloseJob;
use std::fs::{self, File};
use std::io::{Cursor, Read, Seek, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Zip,
    SevenZip,
    TarGzip,
    Tar,
    Rar,
}

const FORMATS: &[(&str, Format)] = &[
    (".zip", Format::Zip),
    (".7z", Format::SevenZip),
    (".tar.gz", Format::TarGzip),
    (".tgz", Format::TarGzip),
    (".tar", Format::Tar),
    (".rar", Format::Rar),
];

pub(in crate::app) fn filter() -> String {
    FORMATS
        .iter()
        .map(|(suffix, _)| format!("*{suffix}"))
        .collect::<Vec<_>>()
        .join(";")
}

fn read(path: &Path, package: &mut Package) -> Result<()> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let (_, format) = FORMATS
        .iter()
        .find(|(suffix, _)| name.ends_with(suffix))
        .ok_or("Unsupported archive format")?;
    let mut file = open_file(path)?;
    if file.metadata().map_err(error)?.len() > MAX_TOTAL * 2 {
        return Err("Archive exceeds the package size limit".into());
    }
    let mut header = [0; 512];
    let length = file.read(&mut header).map_err(error)?;
    file.rewind().map_err(error)?;
    let header = &header[..length];
    let matches = match format {
        Format::Zip => header.starts_with(b"PK\x03\x04") || header.starts_with(b"PK\x05\x06"),
        Format::SevenZip => header.starts_with(b"7z\xbc\xaf\x27\x1c"),
        Format::Rar => {
            header.starts_with(b"Rar!\x1a\x07\x00") || header.starts_with(b"Rar!\x1a\x07\x01\x00")
        }
        Format::TarGzip => header.starts_with(b"\x1f\x8b\x08"),
        // TAR has several dialects. Even old headers include an octal checksum.
        Format::Tar => header.get(148..156).is_some_and(|field| {
            let field = std::str::from_utf8(field)
                .unwrap_or("")
                .trim_matches(['\0', ' ']);
            let sum: u32 = header
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    if (148..156).contains(&i) {
                        32
                    } else {
                        u32::from(*b)
                    }
                })
                .sum();
            u32::from_str_radix(field, 8) == Ok(sum)
        }),
    };
    if !matches {
        return Err(pecofence_core::i18n::text("压缩档内容与扩展名不符。").to_owned());
    }
    match format {
        Format::Zip => package.read_entries(file),
        _ => package.read_entries(Cursor::new(windows_zip(file)?)),
    }
}

fn bounded(reader: impl Read, max: u64) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    reader
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(error)?;
    if bytes.len() as u64 > max {
        return Err("Archive exceeds the package size limit".into());
    }
    Ok(bytes)
}

fn windows_zip(file: File) -> Result<Vec<u8>> {
    let windows = std::env::var_os("SystemRoot").ok_or("Windows system directory unavailable")?;
    let system = PathBuf::from(windows).join("System32");
    let job =
        KillOnCloseJob::with_memory_limit(256 << 20).ok_or("Cannot create archive reader job")?;
    // A file handle on stdin is seekable (7z needs this) and supports Unicode
    // paths without passing an archive-supplied name to tar's argument parser.
    let mut child = Command::new(system.join("tar.exe"))
        .current_dir(&system)
        .args([
            "-cPf",
            "-",
            "-b",
            "1",
            "--format",
            "zip",
            "--options",
            "zip:compression=store",
            "@-",
        ])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .stdin(file)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(error)?;
    if !job.assign(&child) {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Cannot limit the archive reader".into());
    }
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    thread::scope(|scope| {
        let data = scope.spawn(|| bounded(stdout, MAX_TOTAL * 2));
        let warnings = scope.spawn(|| bounded(stderr, 8192));
        let deadline = Instant::now() + Duration::from_secs(30);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
                Ok(None) => break Err("Archive reader timed out".to_string()),
                Err(e) => break Err(error(e)),
            }
        };
        if status.is_err() {
            job.terminate();
            let _ = child.wait();
        }
        let status = status?;
        let bytes = data.join().map_err(|_| "Archive reader failed")??;
        let warnings = warnings.join().map_err(|_| "Archive reader failed")??;
        // bsdtar can skip unsupported entry types with only a warning and exit zero.
        if !status.success() || !warnings.is_empty() {
            return Err(format!(
                "Windows could not decode the complete archive: {}",
                String::from_utf8_lossy(&warnings).trim()
            ));
        }
        Ok(bytes)
    })
}

#[derive(Default)]
struct Package {
    contents: Vec<(String, Vec<u8>)>,
    files: Vec<list::FileEntry>,
    bytes: u64,
}

impl Package {
    fn copy(&mut self, name: &str, size: u64, reader: impl Read) -> Result<()> {
        let max = list::FILES
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(list::OTHER_SIZE, |f| f.1);
        if self.files.len() >= list::MAX_FILES || size > max || size > list::MAX_TOTAL - self.bytes
        {
            return Err(format!("Package exceeds the file or size limit: {name}"));
        }
        let mut bytes = Vec::with_capacity(size as usize);
        reader
            .take(size + 1)
            .read_to_end(&mut bytes)
            .map_err(error)?;
        if bytes.len() as u64 != size {
            return Err(format!("Unexpected size: {name}"));
        }
        self.bytes += size;
        self.files.push(list::FileEntry {
            name: name.to_owned(),
            size,
            sha256: pecofence_platform::http::sha256_hex(&bytes),
        });
        self.contents.push((name.to_owned(), bytes));
        Ok(())
    }

    fn read_entries(&mut self, reader: impl Read + std::io::Seek) -> Result<()> {
        let mut archive = zip::ZipArchive::new(reader).map_err(error)?;
        if archive.len() > list::MAX_FILES * 2 {
            return Err("Too many archive members".into());
        }
        // TAR creators often prefix every entry with "./".
        fn normal(name: &str) -> &str {
            name.trim_start_matches("./")
        }
        let root_manifest = archive.file_names().any(|n| normal(n) == "plugin.json");
        let wrapper = if root_manifest {
            String::new()
        } else {
            let mut roots = archive
                .file_names()
                .map(normal)
                .filter_map(|n| n.strip_suffix("/plugin.json"));
            let root = roots
                .next()
                .filter(|s| list::valid_plain_name(s))
                .ok_or("Missing plugin.json")?;
            if roots.next().is_some() {
                return Err("Multiple plugin manifests".into());
            }
            format!("{root}/")
        };
        for i in 0..archive.len() {
            let member = archive.by_index(i).map_err(error)?;
            let entry = normal(member.name());
            if entry.is_empty() && member.is_dir() {
                continue;
            }
            let name = entry
                .strip_prefix(&wrapper)
                .ok_or("File outside the plugin folder")?;
            let kind = member.unix_mode().unwrap_or(0) & 0o170000;
            if member.encrypted() || !matches!(kind, 0 | 0o100000 | 0o040000) {
                return Err(format!("Unsupported archive entry: {name}"));
            }
            if member.is_dir() && name.is_empty() {
                continue;
            } // enclosing folder
            let name = name.strip_suffix('/').unwrap_or(name);
            if !list::valid_file_name(name) {
                return Err(format!("Invalid archive member: {name}"));
            }
            if !member.is_dir() {
                let name = name.to_owned();
                self.copy(&name, member.size(), member)?;
            }
        }
        Ok(())
    }
}

pub(super) fn prepare(source: PathBuf) -> Result<Prepared> {
    let mut package = Package::default();
    read(&source, &mut package)?;
    let (_, bytes) = package
        .contents
        .iter()
        .find(|(name, _)| name == "plugin.json")
        .ok_or("Missing plugin.json")?;
    let entry = list::Entry {
        manifest: web_manifest(bytes)?,
        files: package.files,
        pictures: Default::default(),
        disabled: None,
        stand_in: false,
    };
    list::check_entry(&entry)?;
    Ok(Prepared {
        source,
        manifest: entry.manifest,
        files: Some(package.contents),
    })
}

/// Keep handles to the staged files across publication and approval. On failure they
/// still identify exactly the files from this attempt, even in an existing directory.
#[derive(Default)]
struct Publication {
    files: Vec<(PathBuf, File)>,
    directories: Vec<(PathBuf, File)>,
}

impl Publication {
    fn create_directory(&mut self, path: &Path) -> Result<()> {
        fs::create_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let dir = File::options()
            .access_mode(0x10000 | 0x80) // DELETE | FILE_READ_ATTRIBUTES
            .share_mode(3)
            .custom_flags(0x0220_0000)
            .open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let meta = dir.metadata().map_err(error)?;
        if !super::regular(&meta) || !meta.is_dir() {
            return Err(format!("Directory changed: {}", path.display()));
        }
        self.directories.push((path.to_owned(), dir));
        Ok(())
    }

    fn publish(&mut self, dest: &Path, name: &str, index: usize) -> Result<()> {
        let mut path = dest.to_owned();
        let mut parts = name.split('/').peekable();
        while let Some(part) = parts.next() {
            path.push(part);
            if parts.peek().is_some()
                && !self
                    .directories
                    .iter()
                    .any(|(p, _)| p.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
            {
                self.create_directory(&path)?;
            }
        }
        pecofence_platform::shell::rename_open_no_replace(&self.files[index].1, &path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        self.files[index].0 = path;
        Ok(())
    }

    fn stage(&mut self, stage: &Stage, bytes: &[u8]) -> Result<()> {
        let path = stage.0.join(self.files.len().to_string());
        let mut file = File::options()
            .create_new(true)
            .write(true)
            .access_mode(0x4000_0000 | 0x10000) // GENERIC_WRITE | DELETE
            .share_mode(1)
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let written = file.write_all(bytes).map_err(error);
        self.files.push((path, file));
        written
    }

    fn rollback(self, reason: String) -> String {
        let mut conflicts = Vec::new();
        for (path, handle) in self
            .files
            .into_iter()
            .chain(self.directories.into_iter().rev())
        {
            if let Err(e) = pecofence_platform::shell::delete_on_close(&handle) {
                conflicts.push(format!("{}: {e}", path.display()));
            }
        }
        if conflicts.is_empty() {
            reason
        } else {
            format!("{reason} ({})", conflicts.join(", "))
        }
    }
}

pub(super) fn extract(
    files: &[(String, Vec<u8>)],
    dest: &Path,
    approve: impl FnOnce() -> Result<()>,
) -> Result<PathBuf> {
    let exists = dest.try_exists().map_err(error)?;
    let parent = if exists {
        dest
    } else {
        dest.parent().ok_or("Missing destination parent")?
    };
    let _parent = super::open_dir(parent)?;
    if exists && fs::read_dir(dest).map_err(error)?.next().is_some() {
        return Err(pecofence_core::i18n::format(
            "请选择空的解压文件夹：{0}",
            &[dest.display().to_string()],
        ));
    }
    let mut published = Publication::default();
    let stage = Stage::new(parent).map_err(error)?;
    let stage_lock = super::open_dir(&stage.0)?;
    let result = (|| {
        for (_, bytes) in files {
            published.stage(&stage, bytes)?;
        }
        if !exists {
            published.create_directory(dest)?;
        }
        for (index, (name, _)) in files.iter().enumerate() {
            published.publish(dest, name, index)?;
        }
        approve()
    })();
    match result {
        Ok(()) => Ok(dest.to_owned()),
        Err(reason) => {
            let reason = published.rollback(reason);
            drop(stage_lock);
            drop(stage);
            if let Some(left) = fs::read_dir(dest)
                .ok()
                .and_then(|mut entries| entries.next())
                .and_then(|entry| entry.ok())
            {
                return Err(format!("{reason} ({})", left.path().display()));
            }
            Err(reason)
        }
    }
}
