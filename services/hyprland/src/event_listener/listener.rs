use crate::monitor::MonitorEvent;
use crate::workspace::WorkspaceEvent;
use futures_util::StreamExt;
use hyprland_ctl_dbus_client::HyprlandCtlClient;
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::debug;
use tracing::error;
use tracing::trace;

/// Maximum number of fast reconnect attempts before switching to slow backoff.
const MAX_RECONNECT_ATTEMPTS: u32 = 10;

/// Unified event dispatched from the consolidated listener to the worker.
pub enum HyprlandEvent {
    /// Workspace-related event (compositor-unified).
    Workspace(WorkspaceEvent),
    /// Monitor-related event (compositor-unified).
    Monitor(MonitorEvent),
}

/// Spawn the consolidated Hyprland event listener thread.
///
/// The daemon's `Event` signal stream is consumed once and each event is
/// routed through the per-domain `map_event` functions to the unified
/// worker via a single channel.
pub fn spawn_event_listener(event_sender: mpsc::UnboundedSender<HyprlandEvent>, enable_workspace_tracking: bool, enable_monitor_events: bool) {
    std::thread::spawn(move || {
        debug!("Hyprland event listener thread starting");
        let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt,
            Err(err) => {
                error!("Hyprland event listener: failed to create runtime: {err}");
                return;
            }
        };

        rt.block_on(async move {
            debug!(
                "Hyprland event listener: starting event loop with workspace_tracking={}, monitor_events={}",
                enable_workspace_tracking, enable_monitor_events
            );
            let mut reconnect_attempts: u32 = 0;
            loop {
                let Some(client) = HyprlandCtlClient::shared().await else {
                    error!("Hyprland event listener: hyprland-ctld unreachable, reconnecting in 5s");
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    continue;
                };
                match client.subscribe_events().await {
                    Ok(stream) => {
                        tokio::pin!(stream);
                        reconnect_attempts = 0;
                        while let Some(event) = stream.next().await {
                            if enable_workspace_tracking && let Some(e) = crate::workspace::map_event(&event) {
                                let _ = event_sender.send(HyprlandEvent::Workspace(e));
                                continue;
                            }
                            if enable_monitor_events && let Some(e) = crate::monitor::map_event(&event) {
                                let _ = event_sender.send(HyprlandEvent::Monitor(e));
                            }
                        }
                        debug!("Hyprland event stream ended, reconnecting in 5s");
                    }
                    Err(err) => {
                        reconnect_attempts += 1;
                        if reconnect_attempts >= MAX_RECONNECT_ATTEMPTS {
                            trace!("Hyprland event listener: {} fast retries exhausted, switching to 30s backoff", reconnect_attempts);
                            tokio::time::sleep(Duration::from_secs(30)).await;
                            continue;
                        }
                        error!("Hyprland event listener stopped: {err}, reconnecting in 5s (attempt {reconnect_attempts}/{MAX_RECONNECT_ATTEMPTS})");
                    }
                }
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        });
    });
}
