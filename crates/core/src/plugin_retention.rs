//! Data a plugin may keep through an uninstall. No ScriptSpec, credentials or grants on disk.
use crate::{Config, FenceId, ScriptSpec};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

pub const DATA_ID: &str = "__dataId";

pub fn data_id(fence: FenceId, spec: &ScriptSpec) -> FenceId {
    spec.settings
        .get(DATA_ID)
        .and_then(|v| v.as_str())
        .and_then(|s| FenceId::try_parse(s).ok())
        .unwrap_or(fence)
}

/// After clearing the imported file's private fields, keep the bindings of installations
/// on this machine. A matching fence can reuse its own data ID, never a grant or a secret.
pub fn keep_local_bindings(imported: &mut Config, current: &Config) {
    let inventory = &mut imported.plugins;
    inventory.retained.clone_from(&current.plugins.retained);
    inventory.retained.retain(|id, _| {
        current
            .plugins
            .local
            .get(id)
            .is_none_or(|registration| inventory.local.get(id) == Some(registration))
    });
    let scripts = imported.scripts.iter_mut().chain(
        imported
            .snapshots
            .iter_mut()
            .flat_map(|s| s.scripts.iter_mut()),
    );
    for (fence, spec) in scripts {
        if let Some(id) = spec.path.strip_prefix("plugin:")
            && inventory.retained.contains_key(id)
            && let Some(old) = current.scripts.get(fence).filter(|s| s.path == spec.path)
            && let Some(value) = old.settings.get(DATA_ID)
        {
            spec.settings.insert(DATA_ID.into(), value.clone());
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    pub author: String,
    /// None only for an install through the verified store.
    pub local: Option<PathBuf>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instance {
    pub data_id: FenceId,
    pub title: String,
    pub note: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Archive {
    pub source: Source,
    pub instances: Vec<Instance>,
}

impl Archive {
    pub fn capture(source: Source, config: &Config) -> Self {
        let path = format!("plugin:{}", source.id);
        let mut seen = HashSet::new();
        let mut instances = Vec::new();
        for f in config.layouts.iter().flat_map(|l| &l.fences) {
            let Some(spec) = config.scripts.get(&f.id).filter(|s| s.path == path) else {
                continue;
            };
            if seen.insert(f.id) {
                instances.push(Instance {
                    data_id: data_id(f.id, spec),
                    title: f.title.clone(),
                    note: config.notes.get(&f.id).cloned(),
                });
            }
        }
        Self { source, instances }
    }

    pub fn valid_for(&self, source: &Source) -> bool {
        let mut seen = HashSet::new();
        self.source == *source && self.instances.iter().all(|i| seen.insert(i.data_id))
    }
}

/// A snapshot can keep a script long after the last live fence disappears.
pub fn purge(config: &mut Config, id: &str) {
    let path = format!("plugin:{id}");
    let clear = |scripts: &mut std::collections::HashMap<FenceId, ScriptSpec>,
                 notes: &mut std::collections::HashMap<FenceId, String>| {
        scripts.retain(|f, s| {
            if s.path != path {
                return true;
            }
            notes.remove(f);
            false
        });
    };
    clear(&mut config.scripts, &mut config.notes);
    for snapshot in &mut config.snapshots {
        clear(&mut snapshot.scripts, &mut snapshot.notes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_spans_layouts_and_omits_grants_snapshots_and_credentials() {
        use crate::{Anchor, Fence, FenceKind, Layout, NormGeometry, Snapshot};
        let mut config = Config::default();
        for title in ["first", "second"] {
            let f = Fence::new(
                title,
                FenceKind::Virtual,
                NormGeometry {
                    monitor: "M".into(),
                    x: 0.0,
                    y: 0.0,
                    w: 300.0,
                    h: 200.0,
                    work_w: 1920.0,
                    work_h: 1040.0,
                    anchor: Anchor::LeftTop,
                },
            );
            let mut spec = ScriptSpec::new("plugin:probe");
            spec.settings
                .insert("__folders".into(), serde_json::json!(["external"]));
            spec.settings
                .insert("__secrets".into(), serde_json::json!({"token":"secret"}));
            config.notes.insert(f.id, title.to_owned());
            config.scripts.insert(f.id, spec);
            config.layouts.push(Layout {
                fingerprint: vec![],
                fences: vec![f],
                shown: 0,
            });
        }
        config.layouts.push(config.layouts[0].clone());
        let other = FenceId::new_v4();
        config
            .scripts
            .insert(other, ScriptSpec::new("plugin:other"));
        config.notes.insert(other, "unrelated".into());
        config.snapshots.push(Snapshot {
            id: FenceId::new_v4(),
            name: "before".into(),
            ts: 0,
            layouts: vec![],
            notes: config.notes.clone(),
            scripts: config.scripts.clone(),
        });
        let record = Archive::capture(
            Source {
                id: "probe".into(),
                author: "Alice".into(),
                local: None,
            },
            &config,
        );
        assert_eq!(record.instances.len(), 2);
        assert_eq!(record.instances[1].note.as_deref(), Some("second"));
        let saved = serde_json::to_string(&record).unwrap();
        for forbidden in ["external", "secret", "unrelated", "__folders"] {
            assert!(!saved.contains(forbidden));
        }
        purge(&mut config, "probe");
        assert_eq!(config.scripts.len(), 1);
        assert_eq!(config.notes.len(), 1);
        assert_eq!(config.notes[&other], "unrelated");
        assert_eq!(config.snapshots[0].scripts, config.scripts);
        assert_eq!(config.snapshots[0].notes, config.notes);
    }

    #[test]
    fn source_and_instance_must_match() {
        let source = Source {
            id: "probe".into(),
            author: "Alice".into(),
            local: None,
        };
        let id = FenceId::new_v4();
        let instance = || Instance {
            data_id: id,
            title: "A".into(),
            note: None,
        };
        let mut saved = Archive {
            source: source.clone(),
            instances: vec![instance()],
        };
        assert!(saved.valid_for(&source));
        assert!(!saved.valid_for(&Source {
            author: "Bob".into(),
            ..source.clone()
        }));
        assert!(!saved.valid_for(&Source {
            local: Some(PathBuf::from("local")),
            ..source.clone()
        }));
        saved.instances.push(instance());
        assert!(!saved.valid_for(&source));
    }

    #[test]
    fn importing_a_layout_keeps_the_local_profile_and_only_matching_data_ids() {
        let mut current = Config::default();
        let profile = FenceId::new_v4();
        let data = FenceId::new_v4();
        let fence = FenceId::new_v4();
        current.plugins.retained.insert(
            "probe".into(),
            crate::RetainedInstall {
                owner: "local-owner".into(),
                profile: Some(profile),
            },
        );
        let mut spec = ScriptSpec::new("plugin:probe");
        spec.settings
            .insert(DATA_ID.into(), serde_json::json!(data));
        spec.settings
            .insert("__folders".into(), serde_json::json!(["private"]));
        current.scripts.insert(fence, spec);

        let mut imported = current.clone();
        imported.plugins.retained.get_mut("probe").unwrap().profile = Some(FenceId::new_v4());
        imported
            .plugins
            .delete_on_uninstall
            .insert("local-owner".into(), true);
        imported
            .scripts
            .get_mut(&fence)
            .unwrap()
            .settings
            .insert(DATA_ID.into(), serde_json::json!(profile));
        imported.drop_imported_scripts();
        keep_local_bindings(&mut imported, &current);
        assert_eq!(imported.plugins.retained, current.plugins.retained);
        assert!(imported.plugins.delete_on_uninstall.is_empty());
        assert_eq!(data_id(fence, &imported.scripts[&fence]), data);
        assert_eq!(imported.scripts[&fence].settings.len(), 1);

        imported
            .scripts
            .insert(fence, ScriptSpec::new("plugin:other"));
        keep_local_bindings(&mut imported, &current);
        assert_eq!(data_id(fence, &imported.scripts[&fence]), fence);
        current.plugins.local.insert(
            "probe".into(),
            crate::LocalRegistration {
                path: "source".into(),
            },
        );
        keep_local_bindings(&mut imported, &current);
        assert!(imported.plugins.retained.is_empty());
    }

    #[test]
    fn restored_identity_survives_a_new_fence_but_not_a_config_import() {
        let old = FenceId::new_v4();
        let new = FenceId::new_v4();
        let mut spec = ScriptSpec::new("plugin:probe");
        assert_eq!(data_id(new, &spec), new);
        spec.settings.insert(DATA_ID.into(), serde_json::json!(old));
        assert_eq!(data_id(new, &spec), old);
        let mut config = Config::default();
        config.scripts.insert(new, spec);
        config
            .plugins
            .delete_on_uninstall
            .insert("probe".into(), true);
        config.drop_imported_scripts();
        assert_eq!(data_id(new, &config.scripts[&new]), new);
        assert!(config.plugins.delete_on_uninstall.is_empty());
    }
}
