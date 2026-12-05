//! Capture backend methods accept only the bus-authenticated portal frontend.
//! Apps use org.freedesktop.portal.Desktop, never the impl interfaces directly.
pub async fn frontend(conn: &zbus::Connection, header: &zbus::message::Header<'_>) -> bool {
    let Some(sender) = header.sender() else {
        return false;
    };
    let Ok(bus) = zbus::fdo::DBusProxy::new(conn).await else {
        return false;
    };
    let Ok(name) = "org.freedesktop.portal.Desktop".try_into() else {
        return false;
    };
    bus.get_name_owner(name)
        .await
        .is_ok_and(|owner| owner.as_str() == sender.as_str())
}
