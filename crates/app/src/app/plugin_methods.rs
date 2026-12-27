//! A CLI connection waits on its pipe thread. The desktop thread only routes calls and replies.
use super::{App, FenceId, TIMER_PLUGIN_METHODS};
use crate::ipc_server::MethodConnection;
use crate::web_plugin::WebFence;
use pecofence_core::method_schema::{MethodSchema, Mismatch};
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
    plugin: String,
    method: String,
    fence: FenceId,
    runtime: Runtime,
    output: MethodSchema,
    client: MethodConnection,
    live: std::sync::Arc<()>,
    web_args: Option<(String, Value)>,
}

impl PendingMethod {
    /// Answers the caller without the plugin, with the line for the log.
    fn end(self, error: IpcError) {
        log_call(&self.plugin, &self.method, &self.fence, Some(&error));
        self.client.respond(Err(error));
    }
}

/// One line for each call that failed (one that went well only at debug: a script may ask every
/// second for weeks).
pub(super) fn log_call(
    plugin: &str,
    method: &str,
    fence: &dyn std::fmt::Display,
    error: Option<&IpcError>,
) {
    match error {
        None => tracing::debug!(plugin, method, %fence, "plugin method: answered"),
        Some(e) => {
            tracing::info!(plugin, method, %fence, outcome = ?e.code, error = %e.message, "plugin method: failed")
        }
    }
}

fn not_ready(why: &str) -> IpcError {
    IpcError::new(ErrorCode::PluginNotReady, why)
}

const NO_HANDLER: &str =
    "The plugin declares this method and has no handler for it (pf.methods.handle)";
const NOT_STARTED: &str = "The plugin is not running on this fence yet, or it stopped: look at the fence and try again in a moment";

/// The arguments or the result do not fit the schema in plugin.json.
fn mismatch(what: &str, schema: &str, at: Mismatch) -> IpcError {
    let place = if at.path.is_empty() { "/" } else { &at.path };
    let message = format!(
        "{what} not fit {schema} at {place}: expected {}",
        at.expected
    );
    IpcError::new(ErrorCode::ValidationFailed, message)
        .details(json!({ "path": at.path, "expected": at.expected }))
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

    /// The run of the plugin on `fence` that a call goes to, or why there is none. A fence that
    /// is rolled up or hidden has one: its light plugin waits, its page is woken for the call.
    pub(super) fn method_runtime(&self, fence: FenceId) -> Result<Runtime, &'static str> {
        let spec = self.state.config.scripts.get(&fence).ok_or(NOT_STARTED)?;
        if !self.state.config.settings.tools.enabled {
            return Err("Tools are switched off (settings set tools.enabled true)");
        }
        if spec.held {
            return Err("The fence waits for the user's yes before its plugin runs");
        }
        let id = super::plugins::plugin_id(&spec.path).ok_or(NOT_STARTED)?;
        let installed = self.plugin(id).filter(|p| p.usable()).ok_or(NOT_STARTED)?;
        let runtime = if installed.manifest.layer == "web" {
            let page = self.window_for(fence).and_then(|w| w.web_of(fence));
            page.filter(|page| {
                page.fence == fence
                    && page.plugin.id == id
                    && page.plugin.dir == installed.dir
                    && page.methods_ready.get()
            })
            .map(|page| Runtime::Web(Rc::downgrade(&page)))
        } else {
            self.light_method_generation(fence, id, &installed.manifest.version)
                .map(Runtime::Light)
        };
        runtime.ok_or(NOT_STARTED)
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
        let fence = self.resolve_fence(fence)?;
        let id = self
            .state
            .config
            .scripts
            .get(&fence)
            .and_then(|s| super::plugins::plugin_id(&s.path));
        if id != Some(plugin) {
            return Err(IpcError::new(
                ErrorCode::PluginFenceMismatch,
                format!("Fence {fence} does not run plugin {plugin:?}"),
            )
            .hint("Run `pecofence-cli fence list --fields 'id,title,script.path'` to find one that does"));
        }
        let runtime = self.method_runtime(fence).map_err(not_ready)?;
        let (input, output) = (method.input_schema.clone(), method.output_schema.clone());
        let (plugin, method) = (plugin.to_string(), name.clone());
        let says = (plugin.clone(), method.clone());
        let id = uuid::Uuid::new_v4().to_string();
        let jobs = self.light.jobs.clone();
        let control = self.control.hwnd().0 as isize;
        let key = id.clone();
        client.check(Box::new(move || {
            let refused = if integers_round_trip(&args) {
                input.validate(&args).err().map(|e| mismatch("The arguments do", "inputSchema", e))
            } else {
                Some(IpcError::new(ErrorCode::ValidationFailed,
                    "The arguments hold an integer that JavaScript cannot keep exactly (over 2^53): give it as a string"))
            };
            if let Some(error) = refused {
                log_call(&says.0, &says.1, &fence, Some(&error));
                return Some(Response::err(error));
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
                plugin,
                method,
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
        self.plugin_calls.retain(|_, p| {
            let active = p.client.active();
            // Over before its time: refused, which is logged there, or its caller is gone.
            if !active && Instant::now() >= p.client.deadline {
                let late = IpcError::plugin_timeout(true);
                log_call(&p.plugin, &p.method, &p.fence, Some(&late));
            }
            active
        });
        let ended: Vec<_> = self
            .plugin_calls
            .iter()
            .filter(|(_, p)| self.method_runtime(p.fence).as_ref() != Ok(&p.runtime))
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
            p.end(IpcError::new(
                ErrorCode::PluginRuntimeGone,
                "The plugin stopped or started again during the call",
            ));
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
        if self.method_runtime(fence).as_ref() == Ok(runtime) {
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
        if self.method_runtime(p.fence).as_ref() != Ok(&p.runtime) {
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
                let waits = p.client.deadline.saturating_duration_since(Instant::now());
                let sent = page.upgrade().is_some_and(|web| {
                    web.wake_for(waits);
                    web.post_method(json!({"methodOffer":id}))
                });
                if sent && let Some(p) = self.plugin_calls.get_mut(id) {
                    p.web_args = Some((name, args));
                }
                sent
            }
        };
        if !sent && let Some(p) = self.plugin_calls.remove(id) {
            p.end(not_ready(NOT_STARTED));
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
            p.end(not_ready(NOT_STARTED));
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
            // An answer too late, and the timer has not looked since: the timeout has no line yet.
            if Instant::now() >= p.client.deadline {
                let late = IpcError::plugin_timeout(true);
                log_call(&p.plugin, &p.method, &p.fence, Some(&late));
            }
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
                Some("not_ready") => Err(not_ready(NO_HANDLER)),
                Some("gone") => Err(not_ready(NOT_STARTED)),
                Some("error") => Err(IpcError::new(
                    ErrorCode::PluginError,
                    answer["message"].as_str().unwrap_or("Plugin method failed"),
                )
                .details(json!({"pluginCode":answer["code"]}))),
                Some("ok") => (p.output.validate(&answer["result"]))
                    .map_err(|e| mismatch("The plugin's result does", "outputSchema", e))
                    .map(|()| answer["result"].take()),
                _ => Err(IpcError::new(
                    ErrorCode::ValidationFailed,
                    "The plugin's result is no JSON value, or it is larger than 1 MB",
                )),
            };
            let error = response.as_ref().err();
            log_call(&p.plugin, &p.method, &fence, error);
            Some(Response::from(response))
        }));
    }
}
