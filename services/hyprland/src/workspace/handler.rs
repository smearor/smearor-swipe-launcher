use super::event::WorkspaceEvent;
use hyprland_ctl_model::WorkspaceType;
use hyprland_ctl_model::event::Event;
use smearor_model_compositor::WorkspaceChangedEvent;

/// Maps a daemon [`Event`] to a workspace-tracking event, or `None` when
/// the variant belongs to a different domain.
pub(crate) fn map_event(event: &Event) -> Option<WorkspaceEvent> {
    match event {
        Event::WorkspaceChanged(data) => Some(WorkspaceEvent::Changed(WorkspaceChangedEvent {
            workspace_name: workspace_type_name(&data.name).into(),
            workspace_id: data.id,
            monitor_index: 0,
        })),
        _ => None,
    }
}

/// Extracts the plain name from a [`WorkspaceType`] (the special
/// workspace name without its `special:` prefix).
fn workspace_type_name(workspace_type: &WorkspaceType) -> String {
    match workspace_type {
        WorkspaceType::Regular(name) => name.to_string(),
        WorkspaceType::Special(name) => name.clone().map(|n| n.to_string()).unwrap_or_default(),
    }
}
