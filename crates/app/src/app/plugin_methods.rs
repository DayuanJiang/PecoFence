//! A CLI connection waits on its pipe thread. The desktop thread only routes calls and replies.
use super::{App, FenceId, TIMER_PLUGIN_METHODS};
use crate::ipc_server::MethodConnection;
use crate::web_plugin::WebFence;
use pecofence_core::plugins::MethodValidator;
use pecofence_ipc::{ErrorCode, IpcError, Response};
use pecofence_platform::window;
use serde_json::{Value, json};
use std::rc::{Rc, Weak};
use std::time::Instant;

pub(super) enum Runtime {
    Light(u32),
    Web(Weak<WebFence>),
}

impl PartialEq for Runtime {
    fn eq(&self, rhs: &Self) -> bool {
        match (self, rhs) {
            (Self::Light(a), Self::Light(b)) => a == b,
            (Self::Web(a), Self::Web(b)) => a.ptr_eq(b),
            _ => false,
        }
    }
}

pub(super) struct PendingMethod {
    fence: FenceId,
    runtime: Runtime,
    output: MethodValidator,
    client: MethodConnection,
    live: std::sync::Arc<()>,
    web_args: Option<(String, Value)>,
}

fn not_ready() -> IpcError {
    IpcError::new(
        ErrorCode::PluginNotReady,
        "Plugin runtime or handler is unavailable on this fence",
    )
}

/// The wire and schemas preserve 64-bit integers. JavaScript handlers receive IEEE doubles.
fn integers_round_trip(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().all(integers_round_trip),
        Value::Object(fields) => fields.values().all(integers_round_trip),
        Value::Number(n) => n
            .as_i64()
            .map(i128::from)
            .or_else(|| n.as_u64().map(i128::from))
            .is_none_or(|i| (i as f64) as i128 == i),
        _ => true,
    }
}

impl App {
    pub(super) fn installed_methods(&self) -> Value {
        let lang = pecofence_core::i18n::language().tag();
        Value::Array(self.plugins.installed.values().map(|p| {
            let m = &p.manifest;
            json!({"pluginId":m.id, "name":pecofence_core::plugins::pick(&m.name, lang), "version":m.version,
                "hasMethods":!m.methods.is_empty()})
        }).collect())
    }

    fn method_plugin(&self, id: &str) -> Result<&super::plugins::Installed, IpcError> {
        self.plugin(id).ok_or_else(|| {
            IpcError::new(
                ErrorCode::PluginNotFound,
                format!("Plugin {id:?} is not installed"),
            )
        })
    }

    pub(super) fn describe_methods(&self, id: &str) -> Result<Value, IpcError> {
        let m = &self.method_plugin(id)?.manifest;
        Ok(json!({"pluginId":m.id,"version":m.version,"methods":m.methods}))
    }

    fn current_method_runtime(&self, fence: FenceId) -> Option<Runtime> {
        let spec = self.state.config.scripts.get(&fence)?;
        if spec.held || !self.state.config.settings.tools.enabled {
            return None;
        }
        let id = super::plugins::plugin_id(&spec.path)?;
        let installed = self.plugin(id).filter(|p| p.usable())?;
        if installed.manifest.layer == "web" {
            let page = self.window_for(fence)?.web()?;
            (page.fence == fence
                && page.plugin.id == id
                && page.plugin.dir == installed.dir
                && page.runs()
                && page.methods_ready.get())
            .then(|| Runtime::Web(Rc::downgrade(&page)))
        } else {
            self.light_method_generation(fence, id, &installed.manifest.version)
                .map(Runtime::Light)
        }
    }

    pub(super) fn start_method(
        &mut self,
        plugin: &str,
        name: String,
        fence: &str,
        args: Value,
        client: MethodConnection,
    ) -> Result<(), IpcError> {
        let installed = self.method_plugin(plugin)?;
        let method = installed
            .manifest
            .methods
            .iter()
            .find(|m| m.name == name)
            .ok_or_else(|| {
                IpcError::new(
                    ErrorCode::PluginMethodNotFound,
                    format!("Unknown method {name:?}"),
                )
            })?;
        let fence = FenceId::parse_str(fence)
            .map_err(|_| IpcError::usage("--fence requires a full fence UUID"))?;
        if self.state.fence(fence).is_none() {
            return Err(IpcError::new(
                ErrorCode::FenceNotFound,
                format!("Fence {fence} does not exist"),
            ));
        }
        let id = self
            .state
            .config
            .scripts
            .get(&fence)
            .and_then(|s| super::plugins::plugin_id(&s.path));
        if id != Some(plugin) {
            return Err(IpcError::new(
                ErrorCode::PluginFenceMismatch,
                "Fence does not run the requested plugin",
            ));
        }
        let runtime = self.current_method_runtime(fence).ok_or_else(not_ready)?;
        let input = method
            .input_schema
            .validator()
            .map_err(IpcError::internal)?;
        let output = method
            .output_schema
            .validator()
            .map_err(IpcError::internal)?;
        let id = uuid::Uuid::new_v4().to_string();
        let jobs = self.light.jobs.clone();
        let control = self.control.hwnd().0 as isize;
        let key = id.clone();
        client.check(Box::new(move || {
            if !integers_round_trip(&args) {
                return Some(Response::err(IpcError::new(ErrorCode::ValidationFailed,
                    "Plugin arguments contain an integer that JavaScript cannot represent exactly; use a string for large identifiers")));
            }
            if let Err(e) = input.validate(&args) {
                let location = json!({
                    "path": e.instance_path.to_string(),
                    "schemaPath": e.schema_path.to_string()
                });
                let err = IpcError::new(ErrorCode::ValidationFailed, "Plugin arguments do not match inputSchema").details(location);
                return Some(Response::err(err));
            }
            Self::post_job(&jobs, control, Box::new(move |app| app.dispatch_method(&key, name, args)));
            None
        }));
        if self.plugin_calls.is_empty() {
            window::set_timer(self.control.hwnd(), TIMER_PLUGIN_METHODS, 50);
        }
        self.plugin_calls.insert(
            id,
            PendingMethod {
                fence,
                runtime,
                output,
                client,
                live: std::sync::Arc::new(()),
                web_args: None,
            },
        );
        Ok(())
    }

    pub(super) fn expire_methods(&mut self) {
        self.plugin_calls.retain(|_, p| p.client.active());
        let ended: Vec<_> = self
            .plugin_calls
            .iter()
            .filter(|(_, p)| self.current_method_runtime(p.fence).as_ref() != Some(&p.runtime))
            .map(|(id, _)| id.clone())
            .collect();
        for id in ended {
            self.method_runtime_gone(&id);
        }
        if self.plugin_calls.is_empty() {
            window::kill_timer(self.control.hwnd(), TIMER_PLUGIN_METHODS);
        }
    }

    fn method_runtime_gone(&mut self, id: &str) {
        if let Some(p) = self.plugin_calls.remove(id) {
            p.client.respond(Err(IpcError::new(
                ErrorCode::PluginRuntimeGone,
                "The plugin runtime was paused, stopped or replaced",
            )));
        }
    }

    fn accepts_method_reply(&mut self, id: &str, fence: FenceId, runtime: &Runtime) -> bool {
        if !self
            .plugin_calls
            .get(id)
            .is_some_and(|p| p.fence == fence && p.runtime == *runtime)
        {
            return false;
        }
        if self.current_method_runtime(fence).as_ref() == Some(runtime) {
            return true;
        }
        self.method_runtime_gone(id);
        false
    }

    fn dispatch_method(&mut self, id: &str, name: String, args: Value) {
        let Some(p) = self.plugin_calls.get(id) else {
            return;
        };
        if !p.client.active() {
            return;
        }
        if self.current_method_runtime(p.fence).as_ref() != Some(&p.runtime) {
            self.method_runtime_gone(id);
            return;
        }
        let sent = match &p.runtime {
            Runtime::Light(generation) => {
                p.client.begin_dispatch()
                    && self.light_send(pecofence_plugin_host::Command::Method {
                        fence: p.fence,
                        generation: *generation,
                        id: id.into(),
                        name,
                        args,
                        deadline: p.client.deadline,
                        live: std::sync::Arc::downgrade(&p.live),
                    })
            }
            Runtime::Web(page) => {
                let sent = page
                    .upgrade()
                    .is_some_and(|web| web.post_method(json!({"methodOffer":id})));
                if sent && let Some(p) = self.plugin_calls.get_mut(id) {
                    p.web_args = Some((name, args));
                }
                sent
            }
        };
        if !sent && let Some(p) = self.plugin_calls.remove(id) {
            p.client.respond(Err(not_ready()));
        }
    }

    /// The renderer has started its monotonic stopwatch for this delivery.
    pub(super) fn deliver_web_method(&mut self, web: &Rc<WebFence>, id: &str, since: f64) {
        let runtime = Runtime::Web(Rc::downgrade(web));
        if !self.accepts_method_reply(id, web.fence, &runtime) {
            return;
        }
        let Some(p) = self.plugin_calls.get_mut(id) else {
            return;
        };
        let Some((name, args)) = p.web_args.take() else {
            return;
        };
        if !p.client.begin_dispatch() {
            return;
        }
        let remaining = p.client.deadline.saturating_duration_since(Instant::now());
        let delivery = json!({
            "methodCall": id, "name": name, "args": args, "since": since,
            "remaining": remaining.as_millis() as u64
        });
        // A CLI delivery has no user gesture; discard any credit from a preceding press.
        web.take_press();
        if !web.post_method(delivery)
            && let Some(p) = self.plugin_calls.remove(id)
        {
            p.client.respond(Err(not_ready()));
        }
    }

    pub(super) fn finish_method(
        &mut self,
        fence: FenceId,
        runtime: Runtime,
        id: &str,
        mut answer: Value,
    ) {
        if !self.accepts_method_reply(id, fence, &runtime) {
            return;
        }
        let p = self.plugin_calls.remove(id).expect("call checked above");
        if !p.client.active() {
            return;
        }
        let from_page = matches!(p.runtime, Runtime::Web(_));
        p.client.check(Box::new(move || {
            if from_page {
                // Decode the body separately so a malformed or too-deep result retains its call ID.
                answer = answer
                    .as_str()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or(Value::Null);
            }
            let response = match answer["status"].as_str() {
                Some("expired") => Err(IpcError::plugin_timeout(from_page)),
                Some("not_ready") => Err(not_ready()),
                Some("error") => Err(IpcError::new(
                    ErrorCode::PluginError,
                    answer["message"].as_str().unwrap_or("Plugin method failed"),
                )
                .details(json!({"pluginCode":answer["code"]}))),
                Some("ok") if answer.get("result").is_some_and(|v| p.output.is_valid(v)) => {
                    Ok(answer["result"].take())
                }
                _ => Err(IpcError::new(
                    ErrorCode::ValidationFailed,
                    "Plugin result is too large or does not match outputSchema",
                )),
            };
            Some(Response::from(response))
        }));
    }
}
