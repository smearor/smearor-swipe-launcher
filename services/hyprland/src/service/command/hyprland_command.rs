use crate::service::state::handle_snapshot_request;
use crate::service::workspace::handle_create_workspace;
use crate::service::workspace::handle_switch_workspace;
use smearor_model_compositor::CreateWorkspaceMessage;
use smearor_model_compositor::SwitchWorkspaceMessage;
use smearor_model_compositor::WorkspaceSnapshotRequestMessage;
use smearor_swipe_launcher_plugin_api::MessageBroadcasterInner;

/// Internal union of all command types the service handles.
pub enum HyprlandCommand {
    SwitchWorkspace(SwitchWorkspaceMessage),
    CreateWorkspace(CreateWorkspaceMessage),
    SnapshotRequest(WorkspaceSnapshotRequestMessage),
}

impl HyprlandCommand {
    pub(crate) async fn handle(self, broadcaster: &MessageBroadcasterInner) {
        match self {
            HyprlandCommand::SwitchWorkspace(message) => handle_switch_workspace(message).await,
            HyprlandCommand::CreateWorkspace(message) => handle_create_workspace(message).await,
            HyprlandCommand::SnapshotRequest(message) => handle_snapshot_request(message, broadcaster).await,
        }
    }
}
