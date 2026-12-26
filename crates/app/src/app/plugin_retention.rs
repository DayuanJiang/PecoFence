//! Only host-generated paths participate in a move or a purge. Never follow paths in user data.
use super::{
    App, FenceId,
    local_plugin::{ensure_dirs, pin_dirs, private_file},
    plugins::Installed,
};
use pecofence_core::{
    FenceTool, ScriptSpec, i18n,
    plugin_retention::{self as policy, Archive, Source},
};
use serde_json::json;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

impl Installed {
    fn source(&self) -> Source {
        Source {
            id: self.manifest.id.clone(),
            author: self.manifest.author.clone(),
            local: self.local_source.then(|| self.dir.clone()),
        }
    }

    pub(super) fn retention_key(&self) -> Option<String> {
        self.manifest.data_retention.as_ref()?;
        Some(key(&self.source()))
    }
}

pub(super) fn key(source: &Source) -> String {
    pecofence_platform::http::sha256_hex(
        &serde_json::to_vec(source).expect("validated plugin source"),
    )
}

#[derive(Clone)]
struct Paths {
    active: PathBuf,
    archive: PathBuf,
}

impl Paths {
    fn new(root: &Path, source: &Source) -> Self {
        Self {
            active: root.join(&source.id),
            archive: root
                .with_file_name("plugins-retained")
                .join(&source.id)
                .join(key(source)),
        }
    }

    fn metadata(&self) -> PathBuf {
        self.archive.join("metadata.json")
    }
    fn parked(&self) -> PathBuf {
        self.archive.join("data")
    }

    fn park(&self, record: &Archive) -> io::Result<()> {
        if !record.valid_for(&record.source) {
            return Err(io::Error::other("Duplicate data identity"));
        }
        let _root = ensure_dirs(&self.archive)?;
        let _active = ensure_dirs(self.active.parent().unwrap())?;
        if self.parked().try_exists()? || self.metadata().try_exists()? {
            return Err(io::Error::other("An earlier restore is still pending"));
        }
        if !self.active.try_exists()? {
            fs::create_dir(&self.active)?;
        }
        validate_data(&self.active)?;
        let bytes = serde_json::to_vec(record)?;
        let temp = self.archive.join(uuid::Uuid::new_v4().to_string());
        let mut f = fs::File::create_new(&temp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(temp, self.metadata())?;
        // On the same volume this is a single rename. An interrupted operation leaves either
        // the complete original or the complete archive, with a recovery record in both cases.
        if let Err(e) = fs::rename(&self.active, self.parked()) {
            let _ = fs::remove_file(self.metadata());
            return Err(e);
        }
        Ok(())
    }

    fn restore(&self, source: &Source) -> io::Result<Option<Archive>> {
        if !self.metadata().try_exists()? {
            if self.parked().try_exists()? {
                return Err(io::Error::other("Missing retention record"));
            }
            return Ok(None);
        }
        let _root = pin_dirs(&self.archive).map_err(io::Error::other)?;
        let f = private_file(&self.metadata()).map_err(io::Error::other)?;
        let record: Archive = serde_json::from_reader(io::BufReader::new(f))?;
        if !record.valid_for(source) {
            return Err(io::Error::other("Plugin source changed"));
        }
        let _active = ensure_dirs(self.active.parent().unwrap())?;
        if self.parked().try_exists()? {
            validate_data(&self.parked())?;
            if self.active.try_exists()? {
                return Err(io::Error::other("Existing data would be overwritten"));
            }
            fs::rename(self.parked(), &self.active)?;
        } else {
            // The move completed, but saving the new fences was interrupted.
            validate_data(&self.active)?;
        }
        Ok(Some(record))
    }

    fn erase(&self) -> io::Result<()> {
        for dir in [&self.active, &self.archive] {
            if dir.try_exists()? {
                let _held = pin_dirs(dir.parent().unwrap()).map_err(io::Error::other)?;
                super::local_plugin::open_dir(dir).map_err(io::Error::other)?;
                fs::remove_dir_all(dir)?;
            }
        }
        Ok(())
    }
}

fn validate_data(dir: &Path) -> io::Result<()> {
    let _held = pin_dirs(dir).map_err(io::Error::other)?;
    for entry in fs::read_dir(dir)? {
        let file = entry?.path();
        private_file(&file).map_err(io::Error::other)?;
    }
    Ok(())
}

impl App {
    pub(super) fn data_id(&self, fence: FenceId) -> FenceId {
        self.state
            .config
            .scripts
            .get(&fence)
            .map_or(fence, |s| policy::data_id(fence, s))
    }

    pub(super) fn plugin_profile(&self, id: &str) -> String {
        self.state
            .config
            .plugins
            .retained
            .get(id)
            .and_then(|r| r.profile)
            .map_or_else(|| id.to_string(), |v| v.to_string())
    }

    pub(super) fn retention_choice(&self, id: &str) -> Option<(String, bool)> {
        let key = self.plugin(id)?.retention_key()?;
        let erase = self.state.config.plugins.delete_on_uninstall.get(&key) == Some(&true);
        Some((key, erase))
    }

    fn retention_failed(&mut self, id: &str) {
        self.plugins.managing.remove(id);
        tracing::warn!(
            id,
            "plugin data operation failed, check the installation and storage"
        );
        self.settings_error(i18n::text(
            "无法完成插件数据操作。请检查磁盘空间和文件权限后重试。",
        ));
        self.push_settings_state();
    }

    /// Stop producers before moving the data. The worker waits for in-flight writes.
    pub(super) fn begin_retention(&mut self, id: &str, erase: bool) {
        let Some(p) = self.plugin(id) else { return };
        let source = p.source();
        self.plugins.managing.insert(id.to_owned());
        for fence in self.plugin_fences(id) {
            self.close_plugin_input(fence);
            if let Some(text) = crate::note_edit::take_committed(fence) {
                self.note_edited(fence, &text);
            }
            self.stop_script(fence);
            if let Some(w) = self.window_for(fence) {
                w.drop_web(fence);
            }
        }
        self.expire_actions();
        let paths = Paths::new(&self.plugins_data(), &source);
        let record = Archive::capture(source.clone(), &self.state.config);
        let host = self.light_host();
        let name = id.to_owned();
        let started = self.after_save(
            "plugin data",
            move |saved| {
                if !saved {
                    return false;
                }
                host.forget(&record.source.id);
                if erase {
                    paths.erase()
                } else {
                    paths.park(&record)
                }
                .is_ok()
            },
            move |app, ok| {
                let id = &name;
                app.plugins.managing.remove(id);
                if !ok || !app.plugin(id).is_some_and(|p| p.source() == source) {
                    app.retention_failed(id);
                    for f in app.plugin_fences(id) {
                        app.start_script(f);
                        app.push_tool_view(app.state.host_of(f));
                    }
                    return;
                }
                tracing::info!(id, erase, "plugin data prepared for uninstall");
                app.finish_uninstall(id, true);
                app.push_settings_state();
            },
        );
        if !started {
            self.retention_failed(id);
            for f in self.plugin_fences(id) {
                self.start_script(f);
                self.push_tool_view(self.state.host_of(f));
            }
        }
    }

    /// Restore before creating the default fence. Each retained instance gets a separate fence.
    pub(super) fn restore_retention(&mut self, id: &str, first: bool) {
        let Some(p) = self
            .plugin(id)
            .filter(|p| p.manifest.data_retention.is_some())
        else {
            return;
        };
        let source = p.source();
        let paths = Paths::new(&self.plugins_data(), &source);
        if first || !self.state.config.plugins.retained.contains_key(id) {
            self.state.config.plugins.retained.insert(
                id.into(),
                pecofence_core::RetainedInstall {
                    owner: key(&source),
                    profile: Some(uuid::Uuid::new_v4()),
                },
            );
            // An imported script or snapshot must never replay a grant of a previous install.
            self.state.config.drop_plain_secrets(|plugin, k| {
                plugin == id && k.starts_with("__") && k != policy::DATA_ID
            });
            self.state.mark_dirty();
        }
        self.plugins.managing.insert(id.to_owned());
        let name = id.to_owned();
        let meta = paths.metadata();
        let started = self.after_save(
            "plugin data recovery",
            move |saved| {
                let result = if saved {
                    paths.restore(&source)
                } else {
                    Err(io::Error::other("Configuration not saved"))
                };
                (source, result)
            },
            move |app, (source, result)| {
                let id = &name;
                app.plugins.managing.remove(id);
                let same = app
                    .plugin(id)
                    .is_some_and(|p| p.source() == source && p.manifest.data_retention.is_some());
                if !same || result.is_err() {
                    return app.retention_failed(id);
                }
                if let Ok(Some(record)) = result {
                    let count = record.instances.len();
                    if !app.restore_instances(record) {
                        return app.retention_failed(id);
                    }
                    tracing::info!(id, count, "plugin data restored to its fences");
                    let retry = name.clone();
                    if !app.after_save(
                        "restored plugin fences",
                        move |saved| saved && fs::remove_file(meta).is_ok(),
                        move |app, ok| {
                            if !ok {
                                app.retention_failed(&retry);
                            }
                        },
                    ) {
                        app.retention_failed(id);
                    }
                }
                let fences = app.plugin_fences(id);
                if fences.is_empty() && first {
                    app.add_plugin_fence(id);
                }
                for f in fences {
                    app.start_script(f);
                    app.push_tool_view(app.state.host_of(f));
                }
                app.push_settings_state();
            },
        );
        if !started {
            self.retention_failed(id);
        }
    }

    fn restore_instances(&mut self, record: Archive) -> bool {
        let id = &record.source.id;
        let existing: std::collections::HashSet<_> = self
            .state
            .local_plugin_fences(id)
            .into_iter()
            .map(|(_, f)| self.data_id(f))
            .collect();
        let needed = record
            .instances
            .iter()
            .filter(|i| !existing.contains(&i.data_id))
            .count();
        if needed == 0 {
            return true;
        }
        if needed + self.state.fences().len() > pecofence_core::config_store::MAX_FENCES {
            return false;
        }
        let Some(area) = self.state.work_areas.first() else {
            return false;
        };
        let (x, y) = ((area.left + area.right) / 2, (area.top + area.bottom) / 2);
        for item in record.instances {
            if existing.contains(&item.data_id) {
                continue;
            }
            let rect = self.place_new_tool(280.0, 240.0, x, y);
            let Some(fence) = self
                .state
                .new_tool_fence(&item.title, rect, FenceTool::Script)
            else {
                return false;
            };
            let mut spec = ScriptSpec::new(&format!("plugin:{id}"));
            spec.settings
                .insert(policy::DATA_ID.into(), json!(item.data_id));
            self.state.config.scripts.insert(fence, spec);
            if let Some(text) = item.note {
                self.state.config.notes.insert(fence, text);
            }
            self.seed_plugin_keys(fence, None);
        }
        self.state.mark_dirty();
        self.resync_windows();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use policy::Instance;

    #[test]
    fn plugin_data_survives_uninstall_restart_and_reinstall_without_external_files() {
        let root = std::env::temp_dir().join(format!("pf-retention-{}", FenceId::new_v4()));
        let data = root.join("plugins-data");
        let source = Source {
            id: "probe".into(),
            author: "one".into(),
            local: None,
        };
        let p = Paths::new(&data, &source);
        fs::create_dir_all(&p.active).unwrap();
        let external = root.join("backup.zip");
        fs::write(&external, b"backup").unwrap();
        let mut archive = Archive {
            source: source.clone(),
            instances: Vec::new(),
        };
        for title in ["A", "B"] {
            let data_id = FenceId::new_v4();
            fs::write(p.active.join(format!("{data_id}-draft.txt")), title).unwrap();
            archive.instances.push(Instance {
                data_id,
                title: title.into(),
                note: Some(title.into()),
            });
        }
        fs::write(
            p.active.join("path.txt"),
            external.to_string_lossy().as_bytes(),
        )
        .unwrap();
        p.park(&archive).unwrap();
        assert!(!p.active.exists());
        let other = Source {
            author: "two".into(),
            ..source.clone()
        };
        assert!(Paths::new(&data, &other).restore(&other).unwrap().is_none());
        assert!(p.restore(&other).is_err());
        let p = Paths::new(&data, &source);
        assert_eq!(p.restore(&source).unwrap().unwrap(), archive);
        // A restart between the directory rename and saving the new fence IDs.
        assert_eq!(p.restore(&source).unwrap().unwrap(), archive);
        fs::remove_file(p.metadata()).unwrap();
        for i in &archive.instances {
            assert_eq!(
                fs::read_to_string(p.active.join(format!("{}-draft.txt", i.data_id))).unwrap(),
                i.title
            );
        }
        p.park(&archive).unwrap();
        fs::create_dir(&p.active).unwrap();
        fs::write(p.active.join("new.txt"), "new").unwrap();
        assert!(p.restore(&source).is_err());
        assert!(p.park(&archive).is_err());
        assert_eq!(fs::read(p.active.join("new.txt")).unwrap(), b"new");
        p.erase().unwrap();
        assert!(!p.active.exists() && !p.archive.exists());
        assert_eq!(fs::read(external).unwrap(), b"backup");
        fs::remove_dir_all(root).unwrap();
    }
}
