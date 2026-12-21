use hyprland_ctl_dbus_client::HyprlandCtlClient;
use smearor_model_compositor::WorkspaceInfo;
use smearor_model_compositor::WorkspaceSnapshotMessage;
use smearor_model_compositor::WorkspaceSnapshotRequestMessage;
use smearor_swipe_launcher_plugin_api::MessageBroadcasterInner;
use tracing::debug;
use tracing::error;

/// Handle a WorkspaceSnapshotRequestMessage by querying the daemon for
/// all workspaces and broadcasting a WorkspaceSnapshotMessage.
pub(crate) async fn handle_snapshot_request(_message: WorkspaceSnapshotRequestMessage, broadcaster: &MessageBroadcasterInner) {
    debug!("Hyprland service: building workspace snapshot");

    let Some(client) = HyprlandCtlClient::shared().await else {
        error!("Hyprland service: daemon client unavailable for snapshot request");
        return;
    };

    let workspaces = match client.ctl().workspaces().await {
        Ok(ws) => ws,
        Err(error) => {
            error!("Hyprland service: failed to query workspaces: {error}");
            return;
        }
    };

    let monitors = match client.ctl().monitors().await {
        Ok(monitors) => monitors,
        Err(error) => {
            error!("Hyprland service: failed to query monitors: {error}");
            Vec::new()
        }
    };

    // The active workspace is the one shown on the focused monitor.
    let active = monitors.iter().find(|m| m.focused).map(|m| (m.active_workspace.id, m.id));

    let monitor_index = |name: &str| monitors.iter().find(|m| m.name.as_str() == name).map(|m| m.id as u32).unwrap_or(0);

    let ws_list: Vec<WorkspaceInfo> = workspaces
        .into_iter()
        .map(|ws| WorkspaceInfo {
            workspace_id: ws.id,
            workspace_name: ws.name.to_string().into(),
            monitor_index: monitor_index(&ws.monitor),
            is_active: active.map(|(id, _)| id) == Some(ws.id),
        })
        .collect();

    let snapshot = WorkspaceSnapshotMessage {
        workspaces: ws_list.into_iter().collect(),
        active_workspace_id: active.map(|(id, _)| id).unwrap_or_default(),
        active_monitor_index: active.map(|(_, id)| id as u32).unwrap_or_default(),
    };

    broadcaster.broadcast_message_to_topic(snapshot);
}
