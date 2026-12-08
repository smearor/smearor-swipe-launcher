use crate::config::AppLauncherServiceConfig;
use freedesktop_entry_parser::Entry;
use futures_util::StreamExt;
use glib::MainContext;
use process_manager_model::Label;
use process_manager_model::ProcessInfo;
use process_manager_model::StartProcessArgs;
use process_manager_model::StdioConfig;
use process_manager_model::dbus::ProcessManagerProxy;
use smearor_app_launcher_model::AppInfo;
use smearor_app_launcher_model::DesktopFileCommandAction;
use smearor_app_launcher_model::DesktopFileCommandMessage;
use smearor_app_launcher_model::DesktopFileStatusMessage;
use smearor_app_launcher_model::SmearorWindowRotationWrapper;
use smearor_model_mcp::InvokePromptMessage;
use smearor_model_mcp::InvokeResourceMessage;
use smearor_model_mcp::InvokeToolMessage;
use smearor_model_mcp::TOPIC_MCP_INVOKE_PROMPT;
use smearor_model_mcp::TOPIC_MCP_INVOKE_RESOURCE;
use smearor_model_mcp::TOPIC_MCP_INVOKE_TOOL;
use smearor_swipe_launcher_plugin_api::FfiCoreContext;
use smearor_swipe_launcher_plugin_api::FfiEnvelope;
use smearor_swipe_launcher_plugin_api::FfiEnvelopePayload;
use smearor_swipe_launcher_plugin_api::McpCapabilitiesRegistrator;
use smearor_swipe_launcher_plugin_api::MessageBroadcaster;
use smearor_swipe_launcher_plugin_api::MessageHandler;
use smearor_swipe_launcher_plugin_api::MessageTopicBroadcaster;
use smearor_swipe_launcher_plugin_api::PluginConfig;
use smearor_swipe_launcher_plugin_api::PluginConstructionError;
use smearor_swipe_launcher_plugin_api::PluginConstructionErrorWrapper;
use smearor_swipe_launcher_plugin_api::PluginMeta;
use smearor_swipe_launcher_plugin_api::PluginMetaGetter;
use smearor_swipe_launcher_plugin_api::ServicePlugin;
use smearor_swipe_launcher_plugin_api::TypedMessage;
use std::collections::HashMap;
use tracing::debug;
use tracing::error;
use tracing::trace;

/// Label prefix isolating this service's processes inside the daemon's
/// shared process table.
const LABEL_PREFIX: &str = "app-launcher:";

/// Builds the daemon-facing label for a desktop file.
fn desktop_file_label(desktop_file: &str) -> Label {
    Label::new(format!("{LABEL_PREFIX}{desktop_file}"))
}

/// Maps a daemon label back to the desktop file; `None` for foreign labels.
fn parse_desktop_file_label(label: &str) -> Option<&str> {
    label.strip_prefix(LABEL_PREFIX)
}

/// Connects to the process-manager daemon's session bus interface.
async fn connect_process_manager() -> zbus::Result<ProcessManagerProxy<'static>> {
    let connection = zbus::Connection::session().await?;
    let proxy = zbus::Proxy::new_owned(
        connection,
        process_manager_model::dbus::BUS_NAME,
        process_manager_model::dbus::OBJECT_PATH,
        process_manager_model::dbus::INTERFACE_NAME,
    )
    .await?;
    Ok(ProcessManagerProxy::from(proxy))
}

/// Decodes `ListProcesses` into the process table.
fn list_processes(proxy: &ProcessManagerProxy<'static>) -> Vec<ProcessInfo> {
    let json = match zbus::block_on(proxy.list_processes()) {
        Ok(json) => json,
        Err(e) => {
            error!("Failed to list daemon processes: {e}");
            return Vec::new();
        }
    };
    serde_json::from_str(&json).unwrap_or_else(|e| {
        error!("Failed to decode process table JSON: {e}");
        Vec::new()
    })
}

/// Looks up the PID of a freshly started process by its `ProcessId`.
fn pid_of(proxy: &ProcessManagerProxy<'static>, id: process_manager_model::ProcessId) -> u32 {
    list_processes(proxy).into_iter().find(|info| info.id == id).map(|info| info.pid).unwrap_or(0)
}

pub struct AppLauncherService {
    pub meta: PluginMeta,
    pub core_context: Option<FfiCoreContext>,
    pub config: AppLauncherServiceConfig,
    pub process_manager: ProcessManagerProxy<'static>,
}

impl AppLauncherService {
    pub(crate) fn new(config: PluginConfig, core_context: Option<FfiCoreContext>) -> Result<Self, PluginConstructionErrorWrapper> {
        smearor_app_launcher_model::register_json_converters(core_context);

        let app_launcher_config: AppLauncherServiceConfig = serde_json::from_value(config.config.clone())
            .map_err(|e| PluginConstructionErrorWrapper::new(PluginConstructionError::FailedToParseWidgetConfig, e.to_string().into()))?;
        let process_manager = zbus::block_on(connect_process_manager())
            .map_err(|e| PluginConstructionErrorWrapper::new(PluginConstructionError::Custom, e.to_string().into()))?;

        let service = AppLauncherService {
            meta: PluginMeta::try_from(&config)?,
            config: app_launcher_config,
            core_context,
            process_manager,
        };

        macro_rules! forward_exit_signal {
            ($receive:ident) => {{
                let proxy = service.process_manager.clone();
                let broadcaster = service.get_broadcaster();
                MainContext::default().spawn_local(async move {
                    match proxy.$receive().await {
                        Ok(mut stream) => {
                            while let Some(signal) = stream.next().await {
                                match signal.args() {
                                    Ok(args) => {
                                        if let Some(desktop_file) = parse_desktop_file_label(args.data().label.as_str()) {
                                            debug!("AppLauncher Service: App exited: {}", args.data().label.as_str());
                                            broadcaster.broadcast_message_to_topic(DesktopFileStatusMessage::stopped(desktop_file));
                                        }
                                    }
                                    Err(e) => error!("AppLauncher Service: Failed to decode process event: {e}"),
                                }
                            }
                        }
                        Err(e) => error!("AppLauncher Service: Failed to subscribe to process events: {e}"),
                    }
                });
            }};
        }
        forward_exit_signal!(receive_process_stopped);
        forward_exit_signal!(receive_process_crashed);
        forward_exit_signal!(receive_process_failed);

        service.register_mcp_capabilities();
        Ok(service)
    }

    pub(crate) fn handle_exec(
        &self,
        desktop_file: &str,
        wrapper: Option<SmearorWindowRotationWrapper>,
        forked: bool,
        terminate_on_exit: bool,
    ) -> Result<(), String> {
        trace!("AppLauncher Service: Launching app: {desktop_file} (forked={forked})");
        trace!("Using wrapper smearor-wrot: {:?}", wrapper);
        let entry = match Entry::parse_file(desktop_file) {
            Ok(entry) => entry,
            Err(e) => {
                error!("AppLauncher Service: Failed to parse desktop file {desktop_file}: {e}");
                return Err(format!("Failed to parse desktop file {desktop_file}: {e}"));
            }
        };
        let Some(exec) = entry.get("Desktop Entry", "Exec") else {
            error!("Failed to get exec attr");
            return Err("Desktop file has no Exec entry".to_string());
        };
        trace!("Exec: {:?}", exec);
        if let Some(exec_first) = exec.first() {
            trace!("program: {exec_first}");
            let mut raw_args = exec_first.split(" ").into_iter().map(|arg| arg.to_string()).collect::<Vec<String>>();
            trace!("args: {:?}", raw_args);
            let Some(mut program) = raw_args.first().cloned() else {
                error!("Failed to get program attr");
                return Err("Failed to get program from Exec entry".to_string());
            };
            trace!("raw_args: {:?}", raw_args);
            raw_args.remove(0);
            trace!("AppLauncher Service: smearor_wrot_path: {:?}", self.config.smearor_wrot_path);
            if let Some(wrapper) = wrapper {
                if let Some(smearor_wrot_path) = &self.config.smearor_wrot_path {
                    trace!("AppLauncher Service: Launching app {desktop_file} with wrapper");
                    let actual_program = program.clone();
                    program = smearor_wrot_path.clone();

                    raw_args.insert(0, actual_program);

                    let launcher_rotation = if wrapper.follows_rotation
                        && let Some(rotation) = self.config.rotation
                    {
                        Some(rotation)
                    } else {
                        None
                    };
                    let mut wrapper_args = wrapper.args(launcher_rotation);
                    wrapper_args.append(&mut raw_args);

                    raw_args = wrapper_args;
                }
            }
            trace!("program: {program}");
            trace!("args: {:?}", raw_args);
            // Sanitize placeholders like %u, %F
            let clean_args: Vec<String> = raw_args
                .iter()
                .map(|arg| arg.trim().to_string())
                .filter(|arg| !arg.is_empty() && !arg.starts_with('%'))
                .collect();
            trace!("clean_args: {:?}", clean_args);
            debug!("full command: {program} {}", clean_args.join(" "));

            let args = StartProcessArgs {
                command: program.clone(),
                args: Some(clean_args),
                forked: Some(forked),
                terminate_on_exit: Some(terminate_on_exit),
                stdin: Some(StdioConfig::Null),
                stdout: Some(StdioConfig::Null),
                stderr: Some(StdioConfig::Null),
                ..Default::default()
            };
            let config_json = match serde_json::to_string(&args) {
                Ok(json) => json,
                Err(e) => {
                    error!("AppLauncher Service: Failed to serialize spawn args: {e}");
                    return Err(format!("Failed to serialize spawn args for {program}: {e}"));
                }
            };

            match zbus::block_on(self.process_manager.start_process(desktop_file_label(desktop_file), &config_json)) {
                Ok(id) => {
                    let pid = pid_of(&self.process_manager, id);
                    debug!("AppLauncher Service: Successfully spawned {} with PID {} (forked={forked})", program, pid);

                    if forked {
                        debug!("AppLauncher Service: Process PID {} is forked/detached, not tracking", pid);
                    } else {
                        self.broadcast_message_to_topic(DesktopFileStatusMessage::running(desktop_file));
                    }
                }
                Err(e) => {
                    error!("AppLauncher Service: Failed to spawn Command {}: {}", program, e);
                    return Err(format!("Failed to spawn {program}: {e}"));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn handle_terminate(&self, desktop_file: &str) {
        trace!("AppLauncher Service: Terminating app: {desktop_file}");
        match zbus::block_on(self.process_manager.stop_label(desktop_file_label(desktop_file))) {
            Ok(_) => {
                debug!("AppLauncher Service: Successfully terminated app: {desktop_file}");
            }
            Err(e) => {
                error!("AppLauncher Service: Failed to terminate app {desktop_file}: {}", e);
            }
        }
        self.broadcast_message_to_topic(DesktopFileStatusMessage::stopped(desktop_file));
    }

    pub(crate) fn running_apps_snapshot(&self) -> Vec<(String, Vec<u32>, bool)> {
        let mut by_desktop_file: HashMap<String, (Vec<u32>, bool)> = HashMap::new();
        for info in list_processes(&self.process_manager) {
            if let Some(desktop_file) = parse_desktop_file_label(info.label.as_str()) {
                let entry = by_desktop_file.entry(desktop_file.to_string()).or_default();
                entry.0.push(info.pid);
                entry.1 = info.terminate_on_exit;
            }
        }
        by_desktop_file
            .into_iter()
            .map(|(desktop_file, (pids, terminate_on_exit))| (desktop_file, pids, terminate_on_exit))
            .collect()
    }

    pub(crate) fn available_apps_snapshot(&self) -> Vec<AppInfo> {
        let mut apps = Vec::new();
        let mut seen = std::collections::HashSet::new();

        let search_dirs: [Option<std::path::PathBuf>; 7] = [
            Some(std::path::PathBuf::from("/usr/share/applications")),
            Some(std::path::PathBuf::from("/usr/local/share/applications")),
            Some(std::path::PathBuf::from("/var/lib/flatpak/exports/share/applications")),
            Some(std::path::PathBuf::from("/var/lib/snapd/desktop/applications")),
            dirs::data_dir().map(|d| d.join("applications")),
            dirs::data_dir().map(|d| d.join("flatpak/exports/share/applications")),
            dirs::data_local_dir().map(|d| d.join("applications")),
        ];

        for dir in search_dirs.into_iter().flatten() {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().map(|e| e == "desktop").unwrap_or(false) {
                        let path_str = path.to_string_lossy().to_string();
                        if seen.insert(path_str.clone()) {
                            let fallback_name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| path_str.clone());
                            let info = Self::parse_desktop_metadata(&path_str, &fallback_name);
                            apps.push(info);
                        }
                    }
                }
            }
        }

        apps.sort_by(|a, b| a.name.cmp(&b.name));
        apps
    }

    /// Parses a `.desktop` file and extracts metadata fields.
    fn parse_desktop_metadata(path: &str, fallback_name: &str) -> AppInfo {
        let entry = match Entry::parse_file(path) {
            Ok(entry) => entry,
            Err(_) => {
                return AppInfo {
                    desktop_file: path.to_string(),
                    name: fallback_name.to_string(),
                    generic_name: None,
                    comment: None,
                    keywords: None,
                    categories: None,
                };
            }
        };
        let first = |section: &str, attr: &str| -> Option<String> { entry.get(section, attr).and_then(|v| v.first()).map(|s| s.to_string()) };
        let joined = |section: &str, attr: &str| -> Option<String> { entry.get(section, attr).map(|v| v.join(";")) };
        AppInfo {
            desktop_file: path.to_string(),
            name: first("Desktop Entry", "Name").unwrap_or_else(|| fallback_name.to_string()),
            generic_name: first("Desktop Entry", "GenericName"),
            comment: first("Desktop Entry", "Comment"),
            keywords: joined("Desktop Entry", "Keywords"),
            categories: joined("Desktop Entry", "Categories"),
        }
    }
}

impl MessageHandler<FfiEnvelopePayload<DesktopFileCommandMessage>> for AppLauncherService {
    fn handle_message(&self, message: FfiEnvelopePayload<DesktopFileCommandMessage>, _sender_id: &str) {
        trace!("handle_message: {message:?}");
        match message.action {
            DesktopFileCommandAction::Exec => {
                let _ = self.handle_exec(&message.desktop_file, message.wrapper.clone(), message.forked, message.terminate_on_exit);
            }
            DesktopFileCommandAction::ExecStart => {
                let _ = self.handle_exec(&message.desktop_file, message.wrapper.clone(), message.forked, message.terminate_on_exit);
            }
            DesktopFileCommandAction::ExecReload => {
                let _ = self.handle_exec(&message.desktop_file, message.wrapper.clone(), message.forked, message.terminate_on_exit);
            }
            DesktopFileCommandAction::Terminate => {
                self.handle_terminate(&message.desktop_file);
            }
        }
    }
}

impl MessageBroadcaster for AppLauncherService {}

impl MessageTopicBroadcaster<DesktopFileStatusMessage> for AppLauncherService {}

impl PluginMetaGetter for AppLauncherService {
    fn meta(&self) -> PluginMeta {
        self.meta.clone()
    }
}

impl AsRef<Option<FfiCoreContext>> for AppLauncherService {
    fn as_ref(&self) -> &Option<FfiCoreContext> {
        &self.core_context
    }
}

impl ServicePlugin for AppLauncherService {
    fn on_message(&mut self, message: *mut core::ffi::c_void) {
        if !message.is_null() {
            unsafe {
                let envelope = &*(message as *mut FfiEnvelope);
                let topic = envelope.topic.to_string();
                if envelope.type_id == FfiEnvelopePayload::<DesktopFileCommandMessage>::TYPE_ID {
                    MessageHandler::<FfiEnvelopePayload<DesktopFileCommandMessage>>::handle_envelope_message(self, envelope);
                } else if topic == TOPIC_MCP_INVOKE_TOOL && envelope.type_id == FfiEnvelopePayload::<InvokeToolMessage>::TYPE_ID {
                    MessageHandler::<FfiEnvelopePayload<InvokeToolMessage>>::handle_envelope_message(self, envelope);
                } else if topic == TOPIC_MCP_INVOKE_RESOURCE && envelope.type_id == FfiEnvelopePayload::<InvokeResourceMessage>::TYPE_ID {
                    MessageHandler::<FfiEnvelopePayload<InvokeResourceMessage>>::handle_envelope_message(self, envelope);
                } else if topic == TOPIC_MCP_INVOKE_PROMPT && envelope.type_id == FfiEnvelopePayload::<InvokePromptMessage>::TYPE_ID {
                    MessageHandler::<FfiEnvelopePayload<InvokePromptMessage>>::handle_envelope_message(self, envelope);
                }
            }
        }
    }
}
