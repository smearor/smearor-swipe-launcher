use crate::config::AppLauncherServiceConfig;
use freedesktop_entry_parser::Entry;
use glib::MainContext;
use process_manager_engine::ProcessConfig;
use process_manager_engine::ProcessExitEvent;
use process_manager_engine::ProcessManager;
use process_manager_engine::StdioConfig;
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
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;
use tracing::debug;
use tracing::error;
use tracing::trace;

pub struct AppLauncherService {
    pub meta: PluginMeta,
    pub core_context: Option<FfiCoreContext>,
    pub config: AppLauncherServiceConfig,
    pub process_manager: Arc<ProcessManager>,
}

impl AppLauncherService {
    pub(crate) fn new(config: PluginConfig, core_context: Option<FfiCoreContext>) -> Result<Self, PluginConstructionErrorWrapper> {
        smearor_app_launcher_model::register_json_converters(core_context);

        let app_launcher_config: AppLauncherServiceConfig = serde_json::from_value(config.config.clone())
            .map_err(|e| PluginConstructionErrorWrapper::new(PluginConstructionError::FailedToParseWidgetConfig, e.to_string().into()))?;
        let (exit_sender, exit_receiver) = mpsc::channel::<ProcessExitEvent>();
        let process_manager = Arc::new(
            ProcessManager::with_reaper(Duration::from_secs(2), exit_sender)
                .map_err(|e| PluginConstructionErrorWrapper::new(PluginConstructionError::Custom, e.to_string().into()))?,
        );

        let service = AppLauncherService {
            meta: PluginMeta::try_from(&config)?,
            config: app_launcher_config,
            core_context,
            process_manager,
        };

        let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel::<ProcessExitEvent>();
        std::thread::spawn(move || {
            while let Ok(event) = exit_receiver.recv() {
                if event_tx.send(event).is_err() {
                    break;
                }
            }
        });

        let broadcaster = service.get_broadcaster();
        MainContext::default().spawn_local(async move {
            while let Some(event) = event_rx.recv().await {
                debug!("AppLauncher Service: App exited naturally: {}", event.label);
                broadcaster.broadcast_message_to_topic(DesktopFileStatusMessage::stopped(event.label.as_str()));
            }
        });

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

            let config = ProcessConfig::builder()
                .command(program.clone())
                .args(clean_args)
                .forked(forked)
                .terminate_on_exit(terminate_on_exit)
                .stdin(StdioConfig::Null)
                .stdout(StdioConfig::Null)
                .stderr(StdioConfig::Null)
                .build();

            match self.process_manager.start(desktop_file, &config) {
                Ok(id) => {
                    let pid = self.process_manager.get_pid(id).unwrap_or(0);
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
        match self.process_manager.stop_label(desktop_file) {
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
        self.process_manager
            .labels()
            .into_iter()
            .map(|label| {
                let pids = self.process_manager.pids_by_label(label.as_str());
                let terminate_on_exit = self
                    .process_manager
                    .get_by_label(label.as_str())
                    .first()
                    .map(|(_, p)| p.terminate_on_exit)
                    .unwrap_or(false);
                (label.into_inner(), pids, terminate_on_exit)
            })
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
