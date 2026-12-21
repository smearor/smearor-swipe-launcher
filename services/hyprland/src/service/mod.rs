mod command;
pub(crate) mod message_handlers;
mod state;
mod workspace;

pub use command::HyprlandCommand;

use crate::config::HyprlandServiceConfig;
use crate::event_listener::spawn_event_listener;
use crate::event_listener::spawn_event_worker;
use command::spawn_command_worker;
use smearor_model_compositor::WorkspaceSnapshotRequestMessage;
use smearor_swipe_launcher_plugin_api::FfiCoreContext;
use smearor_swipe_launcher_plugin_api::PluginConfig;
use smearor_swipe_launcher_plugin_api::PluginConstructionError;
use smearor_swipe_launcher_plugin_api::PluginConstructionErrorWrapper;
use smearor_swipe_launcher_plugin_api::PluginMeta;
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::debug;

pub struct HyprlandService {
    /// Plugin metadata.
    pub meta: PluginMeta,
    /// Optional core context for broadcasting messages.
    pub core_context: Option<FfiCoreContext>,
    /// Sender for commands into the async worker thread.
    pub command_sender: mpsc::UnboundedSender<HyprlandCommand>,
    /// Shared configuration for the service.
    pub config: Arc<HyprlandServiceConfig>,
}

impl HyprlandService {
    pub(crate) fn new(config: PluginConfig, core_context: Option<FfiCoreContext>) -> Result<Self, PluginConstructionErrorWrapper> {
        debug!(
            "Hyprland service: registering JSON converters, core_context is {}",
            if core_context.is_some() { "Some" } else { "None" }
        );
        smearor_model_compositor::register_json_converters(core_context);
        debug!("Hyprland service: JSON converters registered");

        let service_config: HyprlandServiceConfig = serde_json::from_value(config.config.clone())
            .map_err(|error| PluginConstructionErrorWrapper::new(PluginConstructionError::FailedToParseWidgetConfig, error.to_string().into()))?;

        let (command_sender, command_receiver) = mpsc::unbounded_channel::<HyprlandCommand>();

        let service = HyprlandService {
            meta: PluginMeta::try_from(&config)?,
            core_context,
            command_sender,
            config: Arc::new(service_config),
        };

        spawn_command_worker(command_receiver, service.core_context.clone(), service.meta.clone());
        service.spawn_event_listeners();

        // Prime the workspace snapshot so widgets have data before the first event.
        let _ = service
            .command_sender
            .send(HyprlandCommand::SnapshotRequest(WorkspaceSnapshotRequestMessage { monitor_index: 0 }));

        Ok(service)
    }

    fn spawn_event_listeners(&self) {
        debug!(
            "Hyprland service config: enable_workspace_tracking={}, enable_monitor_events={}, enable_workspace_lifecycle={}",
            self.config.enable_workspace_tracking, self.config.enable_monitor_events, self.config.enable_workspace_lifecycle
        );
        if self.config.enable_workspace_tracking || self.config.enable_monitor_events {
            let (event_sender, event_receiver) = mpsc::unbounded_channel();
            spawn_event_listener(event_sender, self.config.enable_workspace_tracking, self.config.enable_monitor_events);
            spawn_event_worker(event_receiver, self.core_context.clone(), self.meta.clone(), self.config.enable_workspace_lifecycle);
        }
    }
}
