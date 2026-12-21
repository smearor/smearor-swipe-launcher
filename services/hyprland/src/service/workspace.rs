use hyprland_ctl_dbus_client::HyprlandCtlClient;
use hyprland_ctl_model::dispatch::DispatchType;
use hyprland_ctl_model::identifier::WorkspaceIdentifierWithSpecial;
use smearor_model_compositor::CreateWorkspaceMessage;
use smearor_model_compositor::SwitchWorkspaceMessage;
use smearor_model_compositor::WorkspaceCreatePosition;
use tracing::error;
use tracing::trace;

/// Handle a SwitchWorkspaceMessage by dispatching a workspace switch to the daemon.
pub(crate) async fn handle_switch_workspace(message: SwitchWorkspaceMessage) {
    trace!("Hyprland service: switching to workspace {}", message.workspace_id);
    let Some(client) = HyprlandCtlClient::shared().await else {
        error!("Hyprland service: daemon client unavailable for workspace switch");
        return;
    };
    if let Err(error) = client
        .dispatch(&DispatchType::Workspace(WorkspaceIdentifierWithSpecial::Id(message.workspace_id)))
        .await
    {
        error!("Hyprland service: failed to switch workspace: {error}");
    }
}

/// Handle a CreateWorkspaceMessage by switching to the workspace adjacent to
/// the reference workspace (Hyprland creates it on demand).
pub(crate) async fn handle_create_workspace(message: CreateWorkspaceMessage) {
    let new_id = match message.position {
        WorkspaceCreatePosition::After => message.relative_to + 1,
        WorkspaceCreatePosition::Before => message.relative_to - 1,
    };
    trace!(
        "Hyprland service: creating workspace at {} (relative_to={}, position={:?})",
        new_id, message.relative_to, message.position
    );
    let Some(client) = HyprlandCtlClient::shared().await else {
        error!("Hyprland service: daemon client unavailable for workspace creation");
        return;
    };
    if let Err(error) = client.dispatch(&DispatchType::Workspace(WorkspaceIdentifierWithSpecial::Id(new_id))).await {
        error!("Hyprland service: failed to create workspace: {error}");
    }
}
