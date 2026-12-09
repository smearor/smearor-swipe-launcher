use crate::config::TerminalCommandServiceConfig;
use futures_util::StreamExt;
use glib::MainContext;
use process_manager_model::Label;
use process_manager_model::ProcessEventData;
use process_manager_model::ProcessInfo;
use process_manager_model::StartProcessArgs;
use process_manager_model::StdioConfig;
use process_manager_model::dbus::ProcessManagerProxy;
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
use smearor_terminal_command_model::TerminalCommandAction;
use smearor_terminal_command_model::TerminalCommandMessage;
use smearor_terminal_command_model::TerminalCommandStatusMessage;
use smearor_terminal_command_model::register_json_converters;
use std::collections::HashMap;
use tracing::debug;
use tracing::error;
use tracing::trace;

/// Namespace isolating this service's processes inside the daemon's
/// shared process table - the daemon registers them as
/// `"terminal-command:<command_id>"`.
const NAMESPACE: &str = "terminal-command";

/// Label prefix of this service's registered processes.
const LABEL_PREFIX: &str = "terminal-command:";

/// Builds the daemon-facing label for a command id.
fn command_label(command_id: &str) -> Label {
    Label::new(format!("{LABEL_PREFIX}{command_id}"))
}

/// Maps a daemon label back to the command id; `None` for foreign labels.
fn parse_command_label(label: &str) -> Option<&str> {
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
pub(crate) fn list_processes(proxy: &ProcessManagerProxy<'static>) -> Vec<ProcessInfo> {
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

/// Groups this service's daemon processes into `(command_id, pids, terminate_on_exit)` rows.
pub(crate) fn group_processes_by_command(proxy: &ProcessManagerProxy<'static>) -> Vec<(String, Vec<u32>, bool)> {
    let mut by_command: HashMap<String, (Vec<u32>, bool)> = HashMap::new();
    for info in list_processes(proxy) {
        if let Some(command_id) = parse_command_label(info.label.as_str()) {
            let entry = by_command.entry(command_id.to_string()).or_default();
            entry.0.push(info.pid);
            entry.1 = info.terminate_on_exit;
        }
    }
    by_command
        .into_iter()
        .map(|(command_id, (pids, terminate_on_exit))| (command_id, pids, terminate_on_exit))
        .collect()
}

/// Looks up the PID of a freshly started process by its `ProcessId`.
fn pid_of(proxy: &ProcessManagerProxy<'static>, id: process_manager_model::ProcessId) -> u32 {
    list_processes(proxy).into_iter().find(|info| info.id == id).map(|info| info.pid).unwrap_or(0)
}

pub struct TerminalCommandService {
    pub meta: PluginMeta,
    pub core_context: Option<FfiCoreContext>,
    pub config: TerminalCommandServiceConfig,
    pub process_manager: ProcessManagerProxy<'static>,
}

impl TerminalCommandService {
    pub(crate) fn new(config: PluginConfig, core_context: Option<FfiCoreContext>) -> Result<Self, PluginConstructionErrorWrapper> {
        register_json_converters(core_context.clone());

        let service_config: TerminalCommandServiceConfig = serde_json::from_value(config.config.clone())
            .map_err(|e| PluginConstructionErrorWrapper::new(PluginConstructionError::FailedToParseWidgetConfig, e.to_string().into()))?;
        let process_manager = zbus::block_on(connect_process_manager())
            .map_err(|e| PluginConstructionErrorWrapper::new(PluginConstructionError::Custom, e.to_string().into()))?;

        let service = TerminalCommandService {
            meta: PluginMeta::try_from(&config)?,
            config: service_config,
            core_context,
            process_manager,
        };

        // The daemon owns restarts (`restart_on_exit` in `StartProcessArgs`) -
        // signal streams only forward status changes to the message bus.
        macro_rules! forward_daemon_signal {
            ($receive:ident, $make:expr) => {{
                let proxy = service.process_manager.clone();
                let broadcaster = service.get_broadcaster();
                MainContext::default().spawn_local(async move {
                    match proxy.$receive().await {
                        Ok(mut stream) => {
                            while let Some(signal) = stream.next().await {
                                match signal.args() {
                                    Ok(args) => {
                                        let data: &ProcessEventData = args.data();
                                        if let Some(command_id) = parse_command_label(data.label.as_str()) {
                                            let make: fn(&str, &ProcessEventData) -> TerminalCommandStatusMessage = $make;
                                            broadcaster.broadcast_message_to_topic(make(command_id, data));
                                        }
                                    }
                                    Err(e) => error!("TerminalCommand Service: Failed to decode process event: {e}"),
                                }
                            }
                        }
                        Err(e) => error!("TerminalCommand Service: Failed to subscribe to process events: {e}"),
                    }
                });
            }};
        }
        forward_daemon_signal!(receive_process_spawned, |command_id, data: &ProcessEventData| TerminalCommandStatusMessage::running(
            command_id, data.pid
        ));
        forward_daemon_signal!(receive_process_running, |command_id, data: &ProcessEventData| TerminalCommandStatusMessage::running(
            command_id, data.pid
        ));
        forward_daemon_signal!(receive_process_restarted, |command_id, data: &ProcessEventData| TerminalCommandStatusMessage::running(
            command_id, data.pid
        ));
        forward_daemon_signal!(receive_process_stopped, |command_id, _data: &ProcessEventData| TerminalCommandStatusMessage::stopped(
            command_id
        ));
        forward_daemon_signal!(receive_process_crashed, |command_id, _data: &ProcessEventData| TerminalCommandStatusMessage::stopped(
            command_id
        ));
        forward_daemon_signal!(receive_process_failed, |command_id, _data: &ProcessEventData| TerminalCommandStatusMessage::failed(
            command_id
        ));

        service.register_mcp_capabilities();
        Ok(service)
    }

    /// Launches a configured command by `command_id`.
    pub(crate) fn handle_launch(&self, command_id: &str, forked: bool, terminate_on_exit: bool) {
        trace!("TerminalCommand Service: Launching command: {command_id} (forked={forked})");

        let Some(definition) = self.config.commands.get(command_id) else {
            error!("TerminalCommand Service: Unknown command_id: {command_id}");
            self.broadcast_message_to_topic(TerminalCommandStatusMessage::failed(command_id));
            return;
        };

        if let Some(working_dir) = &definition.working_dir {
            if !working_dir.is_dir() {
                error!("TerminalCommand Service: working_dir is not a directory: {:?}", working_dir);
                self.broadcast_message_to_topic(TerminalCommandStatusMessage::failed(command_id));
                return;
            }
        }

        let args = StartProcessArgs {
            namespace: NAMESPACE.parse().ok(),
            command: definition.command.clone(),
            args: Some(definition.args.clone()),
            env: Some(definition.env.clone()),
            working_dir: definition.working_dir.as_ref().map(|path| path.to_string_lossy().to_string()),
            forked: Some(forked),
            terminate_on_exit: Some(terminate_on_exit),
            kill_signal: Some(definition.kill_signal),
            terminate_timeout_ms: Some(definition.terminate_timeout_ms),
            restart_on_exit: Some(definition.restart_on_exit),
            stdin: Some(StdioConfig::Null),
            stdout: Some(StdioConfig::Null),
            stderr: Some(StdioConfig::Null),
            ..Default::default()
        };
        let config_json = match serde_json::to_string(&args) {
            Ok(json) => json,
            Err(e) => {
                error!("TerminalCommand Service: Failed to serialize spawn args: {e}");
                self.broadcast_message_to_topic(TerminalCommandStatusMessage::failed(command_id));
                return;
            }
        };

        match zbus::block_on(self.process_manager.start_process(Label::new(command_id), &config_json)) {
            Ok(id) => {
                let pid = pid_of(&self.process_manager, id);
                debug!("TerminalCommand Service: Successfully spawned {} with PID {} (forked={forked})", definition.command, pid);
                if !forked {
                    self.broadcast_message_to_topic(TerminalCommandStatusMessage::running(command_id, pid));
                } else {
                    debug!("TerminalCommand Service: Process PID {} is forked/detached, not broadcasting running status", pid);
                }
            }
            Err(e) => {
                error!("TerminalCommand Service: Failed to spawn command {}: {}", definition.command, e);
                self.broadcast_message_to_topic(TerminalCommandStatusMessage::failed(command_id));
            }
        }
    }

    /// Terminates all tracked processes for the given `command_id`.
    pub(crate) fn handle_terminate(&self, command_id: &str) {
        trace!("TerminalCommand Service: Terminating command: {command_id}");

        if self.config.commands.get(command_id).is_none() {
            debug!("TerminalCommand Service: Unknown command_id for terminate: {command_id}");
            self.broadcast_message_to_topic(TerminalCommandStatusMessage::stopped(command_id));
            return;
        }

        match zbus::block_on(self.process_manager.stop_label(command_label(command_id))) {
            Ok(_) => {
                debug!("TerminalCommand Service: Successfully terminated command: {command_id}");
            }
            Err(e) => {
                error!("TerminalCommand Service: Failed to terminate command {command_id}: {}", e);
            }
        }
        self.broadcast_message_to_topic(TerminalCommandStatusMessage::stopped(command_id));
    }

    /// Restart a command: terminate then launch.
    pub(crate) fn handle_restart(&self, command_id: &str, forked: bool, terminate_on_exit: bool) {
        trace!("TerminalCommand Service: Restarting command: {command_id}");
        self.handle_terminate(command_id);
        self.handle_launch(command_id, forked, terminate_on_exit);
    }
}

impl MessageHandler<FfiEnvelopePayload<TerminalCommandMessage>> for TerminalCommandService {
    fn handle_message(&self, message: FfiEnvelopePayload<TerminalCommandMessage>, _sender_id: &str) {
        trace!("handle_message: {message:?}");
        match message.action {
            TerminalCommandAction::Launch => {
                self.handle_launch(&message.command_id, message.forked, message.terminate_on_exit);
            }
            TerminalCommandAction::Terminate => {
                self.handle_terminate(&message.command_id);
            }
            TerminalCommandAction::Restart => {
                self.handle_restart(&message.command_id, message.forked, message.terminate_on_exit);
            }
        }
    }
}

impl MessageBroadcaster for TerminalCommandService {}

impl MessageTopicBroadcaster<TerminalCommandStatusMessage> for TerminalCommandService {}

impl PluginMetaGetter for TerminalCommandService {
    fn meta(&self) -> PluginMeta {
        self.meta.clone()
    }
}

impl AsRef<Option<FfiCoreContext>> for TerminalCommandService {
    fn as_ref(&self) -> &Option<FfiCoreContext> {
        &self.core_context
    }
}

impl ServicePlugin for TerminalCommandService {
    fn on_message(&mut self, message: *mut core::ffi::c_void) {
        if !message.is_null() {
            unsafe {
                let envelope = &*(message as *mut FfiEnvelope);
                let topic = envelope.topic.to_string();
                if envelope.type_id == FfiEnvelopePayload::<TerminalCommandMessage>::TYPE_ID {
                    MessageHandler::<FfiEnvelopePayload<TerminalCommandMessage>>::handle_envelope_message(self, envelope);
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
