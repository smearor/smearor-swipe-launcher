use futures_util::Stream;
use futures_util::StreamExt;
use hyprland_ctl_dbus::HyprlandCtlProxy;
use hyprland_ctl_dbus::variant_to_json;
use hyprland_ctl_model::dispatch::DispatchType;
use hyprland_ctl_model::event::Event;
use tokio::sync::OnceCell;
use tracing::warn;
use zbus::Connection;

/// Process-wide daemon client, connecting lazily on first use.
static CLIENT: OnceCell<DaemonClient> = OnceCell::const_new();

/// Returns the shared client, or `None` when the session bus or the
/// daemon activation is unreachable.
pub(crate) async fn daemon_client() -> Option<&'static DaemonClient> {
    CLIENT.get_or_try_init(DaemonClient::connect).await.ok()
}

/// Async client for the `hyprland-ctld` daemon: one session-bus
/// connection behind the generated proxy. Connecting activates the
/// `io.smearor.HyprlandCtl` service on demand.
pub(crate) struct DaemonClient {
    /// Queries, generic commands and signals.
    pub ctl: HyprlandCtlProxy<'static>,
}

impl DaemonClient {
    /// Opens the session-bus connection and builds the proxy.
    async fn connect() -> zbus::Result<Self> {
        let conn = Connection::session().await?;
        let ctl = HyprlandCtlProxy::new(&conn).await?;
        Ok(Self { ctl })
    }

    /// Dispatches a [`DispatchType`], rendered by its `Display` impl
    /// into the daemon's dispatcher line.
    pub async fn dispatch(&self, dispatch_type: &DispatchType) -> zbus::Result<()> {
        self.ctl.dispatch(&dispatch_type.to_string()).await.map(|_| ())
    }

    /// A stream of compositor events decoded into the typed
    /// [`hyprland_ctl_model::event::Event`] enum. Undecodable payloads
    /// are logged and skipped.
    pub async fn subscribe_events(&self) -> zbus::Result<impl Stream<Item = Event>> {
        let stream = self.ctl.receive_event().await?;
        Ok(stream.filter_map(|signal| async move {
            let args = match signal.args() {
                Ok(args) => args,
                Err(error) => {
                    warn!(%error, "malformed HyprlandCtl event signal");
                    return None;
                }
            };
            match variant_to_json(&args.data).map(serde_json::from_value::<Event>) {
                Ok(Ok(event)) => Some(event),
                Ok(Err(error)) => {
                    warn!(%error, name = %args.name, "undecodable HyprlandCtl event payload");
                    None
                }
                Err(error) => {
                    warn!(%error, name = %args.name, "undecodable HyprlandCtl event variant");
                    None
                }
            }
        }))
    }
}
