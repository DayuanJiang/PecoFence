//! Settings actions use the method transport, but have no IPC client or public method name.
use super::{App, FenceId, TIMER_PLUGIN_METHODS, plugin_methods::Runtime, plugins::plugin_id};
use crate::web_plugin::WebFence;
use pecofence_core::i18n;
use pecofence_platform::{filedialog, window};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(30);

pub(super) struct Action {
    pub(super) fence: FenceId,
    runtime: Runtime,
    key: String,
    deadline: Instant,
    live: Arc<()>,
    delivered: bool,
    picked: bool,
    dialog: bool,
}

impl App {
    fn action_result(&self, fence: FenceId, key: &str, status: &str) {
        tracing::info!(%fence, ok = status == "ok", "plugin settings action ended");
        if let Some(settings) = &self.settings {
            settings.post_json(
                &json!({"type":"pluginActionResult", "fence":fence,
                "key":key, "status":status})
                .to_string(),
            );
        }
    }

    pub(super) fn start_settings_action(&mut self, v: &Value) {
        let Some(fence) = v["fence"].as_str().and_then(|s| FenceId::try_parse(s).ok()) else {
            return;
        };
        let key = v["key"].as_str().unwrap_or_default();
        let target = self
            .state
            .config
            .scripts
            .get(&fence)
            .and_then(|s| plugin_id(&s.path))
            .filter(|id| Some(*id) == v["id"].as_str())
            .and_then(|id| self.plugin(id));
        if !target.is_some_and(|p| {
            p.manifest.version == v["version"]
                && p.manifest
                    .settings
                    .iter()
                    .any(|s| s.key == key && s.kind == "action")
        }) {
            return self.action_result(fence, key, "error");
        }
        let Ok(runtime) = self.method_runtime(fence) else {
            return self.action_result(fence, key, "gone");
        };
        if self.plugin_actions.values().any(|a| a.fence == fence) || self.has_active_method(fence) {
            return self.action_result(fence, key, "busy");
        }
        let id = uuid::Uuid::new_v4().to_string();
        let deadline = Instant::now() + TIMEOUT;
        let live = Arc::new(());
        let sent = match &runtime {
            Runtime::Light(generation) => self.light_send(pecofence_plugin_host::Command::Method {
                fence,
                generation: *generation,
                id: id.clone(),
                name: "@settings".into(),
                args: json!({"key":key}),
                deadline,
                live: Arc::downgrade(&live),
            }),
            Runtime::Web(page) => page.upgrade().is_some_and(|web| {
                web.wake_for(TIMEOUT);
                web.post_method(json!({"methodOffer":id}))
            }),
        };
        if !sent {
            return self.action_result(fence, key, "gone");
        }
        let delivered = matches!(runtime, Runtime::Light(_));
        self.plugin_actions.insert(
            id,
            Action {
                fence,
                runtime,
                key: key.into(),
                deadline,
                live,
                delivered,
                picked: false,
                dialog: false,
            },
        );
        window::set_timer(self.control.hwnd(), TIMER_PLUGIN_METHODS, 50);
    }

    pub(super) fn deliver_web_action(&mut self, page: &Rc<WebFence>, id: &str, since: f64) {
        let runtime = Runtime::Web(Rc::downgrade(page));
        if self.method_runtime(page.fence).as_ref() != Ok(&runtime) {
            return;
        }
        let Some(a) = self.plugin_actions.get_mut(id) else {
            return;
        };
        if a.fence != page.fence || a.runtime != runtime || a.delivered {
            return;
        }
        a.delivered = true;
        page.take_press();
        let remaining = a
            .deadline
            .saturating_duration_since(Instant::now())
            .as_millis() as u64;
        if !page.post_method(json!({"methodCall":id, "name":"@settings", "args":{"key":a.key}, "since":since,"remaining":remaining})) {
            self.end_action(id, "gone");
        }
    }

    fn end_action(&mut self, id: &str, status: &str) {
        if let Some(a) = self.plugin_actions.remove(id) {
            self.action_result(a.fence, &a.key, status);
        }
    }

    pub(super) fn expire_actions(&mut self) {
        let ended: Vec<_> = self
            .plugin_actions
            .iter()
            .filter_map(|(id, a)| {
                if self.method_runtime(a.fence).as_ref() != Ok(&a.runtime) {
                    Some((id.clone(), "gone"))
                } else if !a.dialog && Instant::now() >= a.deadline {
                    Some((id.clone(), "expired"))
                } else {
                    None
                }
            })
            .collect();
        for (id, status) in ended {
            self.end_action(&id, status);
        }
    }

    pub(super) fn finish_action(
        &mut self,
        fence: FenceId,
        runtime: Runtime,
        id: &str,
        mut reply: Value,
    ) {
        self.expire_actions();
        if !self
            .plugin_actions
            .get(id)
            .is_some_and(|a| a.fence == fence && a.runtime == runtime)
        {
            return;
        }
        if matches!(runtime, Runtime::Web(_)) {
            reply = reply
                .as_str()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();
        }
        self.end_action(
            id,
            match reply["status"].as_str() {
                Some(s @ ("ok" | "expired" | "cancelled" | "gone" | "not_ready")) => s,
                _ => "error",
            },
        );
    }

    /// The native picker is the only place that grants file access. No folder is remembered.
    pub(super) fn action_file(
        &mut self,
        fence: FenceId,
        id: &str,
        save: Option<String>,
        filter: String,
    ) -> Result<Option<(PathBuf, Weak<()>)>, String> {
        self.expire_actions();
        let a = self
            .plugin_actions
            .get_mut(id)
            .filter(|a| a.fence == fence && a.delivered && !a.picked)
            .ok_or("No active settings action")?;
        a.picked = true;
        a.dialog = true;
        let owner = self.settings.as_ref().map(|s| s.hwnd());
        let result = if let Some(name) = save {
            filedialog::save_file_of(owner, i18n::text("导出插件数据"), &name, &filter)
        } else {
            filedialog::open_file_of(owner, i18n::text("导入插件数据"), &filter)
        };
        self.expire_actions();
        let a = self
            .plugin_actions
            .get_mut(id)
            .ok_or("The plugin stopped")?;
        a.dialog = false;
        a.deadline = Instant::now() + TIMEOUT;
        if let Runtime::Web(page) = &a.runtime
            && let Some(web) = page.upgrade()
        {
            web.wake_for(TIMEOUT);
        }
        result
            .map(|p| p.map(|p| (p, Arc::downgrade(&a.live))))
            .map_err(|_| "File dialog failed".into())
    }
}
