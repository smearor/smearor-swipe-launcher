use crate::event_listener::listener::HyprlandEvent;
use smearor_swipe_launcher_plugin_api::FfiCoreContext;
use smearor_swipe_launcher_plugin_api::PluginMeta;
use tokio::sync::mpsc;

/// Thin dispatch loop: routes events to domain workers. No processing logic here.
pub fn spawn_event_worker(
    mut event_receiver: mpsc::UnboundedReceiver<HyprlandEvent>,
    core_context: Option<FfiCoreContext>,
    meta: PluginMeta,
    enable_workspace_lifecycle: bool,
) {
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt,
            Err(err) => {
                tracing::error!("Hyprland event worker: failed to create runtime: {err}");
                return;
            }
        };
        rt.block_on(async move {
            let mut workspace_state = crate::workspace::WorkspaceState::new();

            while let Some(event) = event_receiver.recv().await {
                match event {
                    HyprlandEvent::Workspace(e) => {
                        crate::workspace::process_event(&mut workspace_state, e, &core_context, &meta, enable_workspace_lifecycle).await;
                    }
                    HyprlandEvent::Monitor(e) => {
                        crate::monitor::process_event(e, &core_context, &meta).await;
                    }
                }
            }
        });
    });
}
