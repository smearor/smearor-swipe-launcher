use super::event::MonitorEvent;
use hyprland_ctl_model::event::Event;

/// Maps a daemon [`Event`] to a monitor-tracking event, or `None` when
/// the variant belongs to a different domain.
pub(crate) fn map_event(event: &Event) -> Option<MonitorEvent> {
    match event {
        Event::MonitorAdded(data) => Some(MonitorEvent::Added(data.name.to_string())),
        Event::MonitorRemoved(name) => Some(MonitorEvent::Removed(name.to_string())),
        _ => None,
    }
}
