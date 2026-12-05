//! `org.freedesktop.impl.portal.Request`: the object the frontend closes when the app cancels. A backend method that
//! shows a dialog registers one at the `handle` it was given, races the dialog against `Close`, and removes it.
use std::future::Future;
use std::sync::Arc;
use tokio::sync::Notify;
use zbus::interface;
use zbus::object_server::ObjectServer;
use zbus::zvariant::ObjectPath;

pub struct RequestImpl {
    cancel: Arc<Notify>,
}

#[interface(name = "org.freedesktop.impl.portal.Request")]
impl RequestImpl {
    /// The app closed the request: the dialog goes away.
    async fn close(&self) {
        self.cancel.notify_one();
    }
}

/// Response codes of the portal spec.
pub const RESPONSE_OK: u32 = 0;
pub const RESPONSE_CANCELLED: u32 = 1;
pub const RESPONSE_OTHER: u32 = 2;

/// Run `work` as the request at `handle`. None: the request was closed first (the future is dropped, which ends a dialog
/// process started with `kill_on_drop`).
pub async fn run<F, T>(server: &ObjectServer, handle: &ObjectPath<'_>, work: F) -> Option<T>
where
    F: Future<Output = T>,
{
    let cancel = Arc::new(Notify::new());
    let _ = server.at(handle, RequestImpl { cancel: cancel.clone() }).await;
    let out = tokio::select! {
        r = work => Some(r),
        _ = cancel.notified() => None,
    };
    let _ = server.remove::<RequestImpl, _>(handle).await;
    out
}
