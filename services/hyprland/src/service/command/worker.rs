use crate::service::command::HyprlandCommand;
use smearor_swipe_launcher_plugin_api::FfiCoreContext;
use smearor_swipe_launcher_plugin_api::MessageBroadcasterInner;
use smearor_swipe_launcher_plugin_api::PluginMeta;
use tokio::sync::mpsc;
use tracing::error;

pub(crate) fn spawn_command_worker(
    mut command_receiver: mpsc::UnboundedReceiver<HyprlandCommand>,
    core_context: Option<FfiCoreContext>,
    service_meta: PluginMeta,
) {
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt,
            Err(error) => {
                error!("Hyprland Service: failed to create tokio runtime: {error}");
                return;
            }
        };

        let broadcaster = MessageBroadcasterInner {
            meta: service_meta.clone(),
            core_context: core_context.clone(),
        };

        rt.block_on(async move {
            while let Some(command) = command_receiver.recv().await {
                command.handle(&broadcaster).await;
            }
        });
    });
}
