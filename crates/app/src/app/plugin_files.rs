//! A transfer belongs to one run of one fence. Paths selected by a picker stay here.
use super::super::{
    local_plugin::{pin_dirs, private_file},
    search,
};
use super::*;
use pecofence_core::plugins::valid_plain_name;
use std::io::Read;
use std::sync::Weak;

const CHUNK: usize = 192 * 1024;
const IDLE: Duration = Duration::from_secs(30);

enum Destination {
    Read,
    Image(String),
    Export(PathBuf),
}

pub(super) struct Transfer {
    fence: FenceId,
    owner: Weak<Manifest>,
    action: Option<Weak<()>>,
    dest: Destination,
    bytes: Vec<u8>,
    index: usize,
    at: Instant,
}

impl Transfer {
    fn active(&self) -> bool {
        self.at.elapsed() < IDLE
            && self.owner.strong_count() > 0
            && self.action.as_ref().is_none_or(|a| a.strong_count() > 0)
    }
}

fn image_kind(file: &Path, bytes: &[u8]) -> bool {
    let ext = extension(file);
    is_picture(bytes)
        && match ext.as_str() {
            "png" => bytes.starts_with(b"\x89PNG"),
            "jpg" | "jpeg" => bytes.starts_with(&[0xff, 0xd8]),
            "gif" => bytes.starts_with(b"GIF"),
            "webp" => bytes.starts_with(b"RIFF"),
            _ => false,
        }
}

fn validate_image(path: &Path) -> std::io::Result<()> {
    let _com = pecofence_platform::com::OleGuard::init();
    pecofence_platform::wallpaper::decode_scaled_within(path, 1, 1, MAX_IMAGE_SIDE)
        .map(|_| ())
        .map_err(|_| std::io::Error::other("Invalid or oversized image"))
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

// The plugin decides the file format. Only passive data file types can leave through a picker.
fn allowed(ext: &str) -> bool {
    folder_write::DATA_TYPES.contains(&ext) || matches!(ext, "zip" | "jpeg" | "jsonl" | "bin")
}

fn read_file(path: &Path, image: bool) -> Result<Vec<u8>, String> {
    let _held = pin_dirs(path.parent().ok_or("No folder")?)?;
    let file = private_file(path)?;
    let mut bytes = Vec::new();
    (&file)
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err("File exceeds 20 MiB".into());
    }
    if image {
        if !image_kind(path, &bytes) {
            return Err("Image format mismatch".into());
        }
        validate_image(path).map_err(io)?;
    }
    Ok(bytes)
}

impl AppHost {
    pub(super) fn drop_transfers(&self, id: &str) {
        if let Ok(mut transfers) = self.transfers.lock() {
            transfers.retain(|_, t| t.active() && t.owner.upgrade().is_some_and(|m| m.id != id));
        }
    }

    fn reveal(&self, fence: FenceId, own: bool, asked: &str) -> Result<Value, String> {
        let path = if own {
            if !valid_plain_name(asked) {
                return Err("Invalid data name".into());
            }
            self.data_dir(fence)?.join(asked)
        } else {
            if let Some(reason) = folder_write::name_refusal(asked) {
                return Err(reason.into());
            }
            let roots = self.picked(fence)?;
            inside_by_text(asked, &roots)?;
            PathBuf::from(asked)
        };
        let _held = pin_dirs(path.parent().ok_or("No folder")?)?;
        let _file = private_file(&path)?;
        let real = std::fs::canonicalize(&path).map_err(io)?;
        if own {
            let dir = std::fs::canonicalize(self.data_dir(fence)?).map_err(io)?;
            if real.parent() != Some(&dir) {
                return Err("Outside data folder".into());
            }
        } else {
            inside(asked, &self.picked(fence)?)?;
        }
        let s = real.to_str().ok_or("Invalid path")?;
        let plain = match s.strip_prefix(r"\\?\UNC\") {
            Some(unc) => format!(r"\\{unc}"),
            None => s.strip_prefix(r"\\?\").unwrap_or(s).to_string(),
        };
        let _com = pecofence_platform::com::OleGuard::init();
        search::open_containing_folder(Path::new(&plain)).map_err(io)?;
        Ok(Value::Null)
    }

    pub(super) fn plugin_file(
        &self,
        fence: FenceId,
        name: &str,
        args: &Value,
    ) -> Result<Value, String> {
        let owner = self
            .manifest(fence)
            .filter(|m| m.supports_data())
            .ok_or("Requires api 3 and minPecoFence 0.5.8")?;
        let arg = args[0].as_str().ok_or("Missing name")?;
        if matches!(name, "folder.reveal" | "data.reveal") {
            return self.reveal(fence, name == "data.reveal", arg);
        }
        if name.starts_with("transfer.") {
            return self.transfer(fence, &owner, name, arg, args);
        }
        let mut read = None;
        let mut action = None;
        let mut filename = arg.to_owned();
        let dest = match name {
            "image.start" | "image.read" if valid_plain_name(arg) => {
                if name == "image.start" {
                    Destination::Image(arg.into())
                } else {
                    read = Some((self.data.join(&owner.id).join(arg), true));
                    Destination::Read
                }
            }
            "action.open" | "action.save" => {
                let save = name == "action.save";
                let mut exts = Vec::new();
                let suggested = if save {
                    let text = args[1]
                        .as_str()
                        .filter(|s| valid_plain_name(s))
                        .ok_or("Invalid suggested name")?;
                    exts.push(extension(Path::new(text)));
                    Some(text.to_owned())
                } else {
                    let items = args[1]
                        .as_array()
                        .filter(|a| (1..=16).contains(&a.len()))
                        .ok_or("Expected 1 to 16 extensions")?;
                    for item in items {
                        exts.push(
                            item.as_str()
                                .ok_or("Invalid extension")?
                                .to_ascii_lowercase(),
                        );
                    }
                    None
                };
                if !exts.iter().all(|s| allowed(s)) {
                    return Err("Unsupported file type".into());
                }
                let filter = if save {
                    exts[0].clone()
                } else {
                    exts.iter()
                        .map(|s| format!("*.{s}"))
                        .collect::<Vec<_>>()
                        .join(";")
                };
                let id = arg.to_string();
                let Some((path, grant)) =
                    self.on_ui(move |app| app.action_file(fence, &id, suggested, filter))?
                else {
                    return Ok(Value::Null);
                };
                if !exts.contains(&extension(&path))
                    || folder_write::name_refusal(&path.to_string_lossy()).is_some()
                {
                    return Err("Invalid selection".into());
                }
                let _held = pin_dirs(path.parent().ok_or("No folder")?)?;
                let real = real_path(&path).map_err(io)?;
                if folder_write::place_refusal(
                    &real.to_string_lossy(),
                    &forbidden_places(&self.data),
                )
                .is_some()
                {
                    return Err("Protected location".into());
                }
                action = Some(grant);
                filename = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                if save {
                    Destination::Export(path)
                } else {
                    read = Some((path, false));
                    Destination::Read
                }
            }
            _ => return Err("Invalid data call".into()),
        };
        // Reserve a slot before reading or decoding up to 20 MiB. Do not hold the
        // transfer lock during file I/O, and only publish the ID after a successful read.
        let mut active = self.transfers.lock().map_err(|_| "Closing")?;
        active.retain(|_, t| t.active());
        if active.len() >= 8 || active.values().filter(|t| t.fence == fence).count() >= 2 {
            return Err("Too many transfers".into());
        }
        let id = uuid::Uuid::new_v4().to_string();
        active.insert(
            id.clone(),
            Transfer {
                fence,
                owner: Arc::downgrade(&owner),
                action,
                dest,
                bytes: Vec::new(),
                index: 0,
                at: Instant::now(),
            },
        );
        drop(active);
        let mut size = 0;
        if let Some((path, image)) = read {
            let result = read_file(&path, image);
            let mut active = self.transfers.lock().map_err(|_| "Closing")?;
            let mut t = active.remove(&id).ok_or("Expired transfer")?;
            t.bytes = result?;
            if !t.active()
                || !self
                    .manifest(fence)
                    .is_some_and(|m| Arc::ptr_eq(&m, &owner))
            {
                return Err("Expired transfer".into());
            }
            size = t.bytes.len();
            active.insert(id.clone(), t);
        }
        Ok(json!({"id":id,"name":filename,"size":size}))
    }

    fn transfer(
        &self,
        fence: FenceId,
        owner: &Arc<Manifest>,
        name: &str,
        id: &str,
        args: &Value,
    ) -> Result<Value, String> {
        let mut active = self.transfers.lock().map_err(|_| "Closing")?;
        active.retain(|_, t| t.active());
        let t = active
            .get_mut(id)
            .filter(|t| t.fence == fence && t.owner.ptr_eq(&Arc::downgrade(owner)))
            .ok_or("Expired transfer")?;
        if name == "transfer.abort" {
            active.remove(id);
            return Ok(Value::Null);
        }
        if args[1].as_u64() != Some(t.index as u64) {
            return Err("Out-of-order part".into());
        }
        t.at = Instant::now();
        if matches!(t.dest, Destination::Read) {
            if name != "transfer.next" {
                return Err("Read only".into());
            }
            let offset = t.index * CHUNK;
            if offset >= t.bytes.len() {
                active.remove(id);
                return Ok(Value::Null);
            }
            t.index += 1;
            return Ok(base64(&t.bytes[offset..(offset + CHUNK).min(t.bytes.len())]).into());
        }
        if name == "transfer.append" {
            let part = args[2]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() <= CHUNK / 3 * 4)
                .and_then(folder_write::decode_base64)
                .ok_or("Invalid Base64 part")?;
            if (t.bytes.len() + part.len()) as u64 > MAX_FILE {
                return Err("File exceeds 20 MiB".into());
            }
            t.bytes.extend_from_slice(&part);
            t.index += 1;
            return Ok(Value::Null);
        }
        if name != "transfer.finish" {
            return Err("Write only".into());
        }
        let t = active.remove(id).ok_or("Expired transfer")?;
        drop(active);
        let bytes = &t.bytes;
        match t.dest {
            Destination::Image(filename) => {
                let path = self.data_dir(fence)?.join(filename);
                if !image_kind(&path, bytes) {
                    return Err("Image format mismatch".into());
                }
                self.write_data(fence, &path, bytes.len() as u64, |dir| {
                    if !self.manifest(fence).is_some_and(|m| Arc::ptr_eq(&m, owner)) {
                        return Err("Plugin stopped".into());
                    }
                    if path.try_exists().map_err(io)? {
                        private_file(&path)?;
                    }
                    replace_checked(dir, &path, bytes, false, validate_image)
                })?;
            }
            Destination::Export(path) => {
                let dir = path.parent().ok_or("No folder")?;
                let _held = pin_dirs(dir)?;
                let real = real_path(&path).map_err(io)?;
                if folder_write::place_refusal(
                    &real.to_string_lossy(),
                    &forbidden_places(&self.data),
                )
                .is_some()
                {
                    return Err("Protected location".into());
                }
                if path.try_exists().map_err(io)? {
                    private_file(&path)?;
                }
                let ext = extension(&path);
                let image = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif");
                if image && !image_kind(&path, bytes) {
                    return Err("Image format mismatch".into());
                }
                replace_checked(
                    dir,
                    &path,
                    bytes,
                    !folder_write::is_data_file(&path.to_string_lossy()),
                    |temp| {
                        if image {
                            validate_image(temp)?;
                        }
                        if !t.action.is_some_and(|a| a.strong_count() > 0) {
                            return Err(std::io::Error::other("Settings action expired"));
                        }
                        Ok(())
                    },
                )?;
            }
            Destination::Read => unreachable!(),
        }
        Ok(Value::Null)
    }
}
