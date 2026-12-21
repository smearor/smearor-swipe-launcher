use super::event::MonitorEvent;
use hyprland_ctl_dbus_client::HyprlandCtlClient;
use smearor_model_compositor::MonitorChangeType;
use smearor_model_compositor::MonitorChangedEvent;
use smearor_swipe_launcher_plugin_api::FfiCoreContext;
use smearor_swipe_launcher_plugin_api::MessageBroadcasterInner;
use smearor_swipe_launcher_plugin_api::MessageTopic;
use smearor_swipe_launcher_plugin_api::PluginMeta;
use smearor_swipe_launcher_plugin_api::TypedMessage;
use tracing::trace;
use tracing::warn;

/// Process a single monitor event. Atomic, focused.
pub async fn process_event(event: MonitorEvent, core_context: &Option<FfiCoreContext>, meta: &PluginMeta) {
    match event {
        MonitorEvent::Added(name) => {
            trace!("Monitor added: {}", name);
            let monitor_index = resolve_monitor_index_by_name(&name).await.unwrap_or(0);
            broadcast_event(
                core_context,
                meta,
                MonitorChangedEvent {
                    monitor_index,
                    connector_name: name.into(),
                    change_type: MonitorChangeType::Connected,
                },
            );
        }
        MonitorEvent::Removed(name) => {
            trace!("Monitor removed: {}", name);
            let monitor_index = resolve_monitor_index_by_name(&name).await.unwrap_or(0);
            broadcast_event(
                core_context,
                meta,
                MonitorChangedEvent {
                    monitor_index,
                    connector_name: name.into(),
                    change_type: MonitorChangeType::Disconnected,
                },
            );
        }
    }
}

/// Resolve a monitor's Hyprland ID by its connector name.
async fn resolve_monitor_index_by_name(name: &str) -> Option<u32> {
    let client = HyprlandCtlClient::shared().await?;
    let monitors = match client.ctl().monitors().await {
        Ok(monitors) => monitors,
        Err(error) => {
            warn!("Failed to query monitors for '{name}': {error}");
            return None;
        }
    };
    for monitor in monitors {
        if monitor.name == name {
            return Some(monitor.id as u32);
        }
    }
    None
}

/// Broadcast an event to all launcher instances via the core context.
fn broadcast_event<T>(core_context: &Option<FfiCoreContext>, meta: &PluginMeta, event: T)
where
    T: Clone + MessageTopic + TypedMessage,
{
    let Some(ctx) = core_context else {
        return;
    };
    let broadcaster = MessageBroadcasterInner {
        meta: meta.clone(),
        core_context: Some(*ctx),
    };
    broadcaster.broadcast_message_to_topic(event);
}
