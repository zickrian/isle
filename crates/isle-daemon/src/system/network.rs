// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::HashMap;

use zbus::fdo::PropertiesProxy;
use zbus::names::InterfaceName;
use zbus::proxy::CacheProperties;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{Connection, proxy};

use super::{Network, SystemEvent, SystemService, publish, settled};
use zbus::object_server::InterfaceRef;

const DESTINATION: &str = "org.freedesktop.NetworkManager";
const INTERFACE: &str = "org.freedesktop.NetworkManager";
/// NetworkManager's NM_STATE_CONNECTED_SITE; anything above means connected.
const STATE_CONNECTED_SITE: u32 = 60;

/// One active NetworkManager connection, read for its name.
#[proxy(
    interface = "org.freedesktop.NetworkManager.Connection.Active",
    default_service = "org.freedesktop.NetworkManager",
    gen_blocking = false
)]
trait ActiveConnection {
    /// The connection's name, e.g. the Wi-Fi network.
    #[zbus(property)]
    fn id(&self) -> zbus::Result<String>;
}

/// Publishes the network state, with an alert when it connects, drops or switches.
pub async fn watch(system: Connection, iface: InterfaceRef<SystemService>) -> anyhow::Result<()> {
    let properties = PropertiesProxy::builder(&system)
        .destination(DESTINATION)?
        .path("/org/freedesktop/NetworkManager")?
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    let mut changes = properties
        .receive_properties_changed_with_args(&[(0, INTERFACE)])
        .await?;
    let mut seen = Seen::default();
    let mut sleeps = super::sleep::sleeps();

    loop {
        let current = read(&system, &properties).await?;
        let slept = sleeps.has_changed().unwrap_or(false);
        if slept {
            sleeps.mark_unchanged();
        }
        let event = seen
            .changed(&current, slept)
            .then(|| SystemEvent::Network(current.clone()));
        publish(&iface, |state| state.network = current, event).await;

        if !settled(&mut changes).await {
            return Ok(());
        }
    }
}

/// The network last seen, for telling what is worth an alert.
#[derive(Default)]
struct Seen {
    last: Option<Network>,
    /// Asleep since, and not connected again yet: `last` is the network from before.
    waking: bool,
}

impl Seen {
    /// Whether `current` is news: connected, dropped or switched. Going to sleep and waking (`slept`) drop the
    /// connection until it is back: no alert for that, but for another network than before it.
    fn changed(&mut self, current: &Network, slept: bool) -> bool {
        self.waking = (self.waking || slept) && !current.connected;
        if self.waking {
            return false;
        }
        let last = self.last.replace(current.clone());
        last.is_some_and(|last| {
            last.connected != current.connected || (current.connected && last.name != current.name)
        })
    }
}

/// What NetworkManager is connected through, from one `GetAll` and the connection's name.
async fn read(system: &Connection, properties: &PropertiesProxy<'_>) -> zbus::Result<Network> {
    let all: HashMap<String, OwnedValue> = properties
        .get_all(InterfaceName::from_static_str_unchecked(INTERFACE))
        .await?;
    let state = all.get("State").and_then(|v| u32::try_from(v).ok());
    if state.unwrap_or(0) < STATE_CONNECTED_SITE {
        return Ok(Network::default());
    }
    let text = |key: &str| {
        all.get(key)
            .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
            .unwrap_or_default()
    };
    let connection = match text("PrimaryConnectionType").as_str() {
        "802-11-wireless" => "wifi",
        "802-3-ethernet" => "ethernet",
        _ => "other",
    };
    let Some(path) = all
        .get("PrimaryConnection")
        .and_then(|v| OwnedObjectPath::try_from(v.try_clone().ok()?).ok())
    else {
        return Ok(Network {
            connected: true,
            connection: connection.into(),
            name: String::new(),
        });
    };
    let name = match ActiveConnectionProxy::builder(system)
        .path(path)?
        .cache_properties(CacheProperties::No)
        .build()
        .await
    {
        Ok(connection) => connection.id().await.unwrap_or_default(),
        Err(_) => String::new(),
    };
    Ok(Network {
        connected: true,
        connection: connection.into(),
        name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleeping_and_waking_are_no_news() {
        let on = |name: &str| Network {
            connected: true,
            connection: "wifi".into(),
            name: name.into(),
        };
        let off = Network::default();
        let mut seen = Seen::default();
        assert!(!seen.changed(&on("Home"), false));
        assert!(seen.changed(&off, false));
        assert!(seen.changed(&on("Home"), false));
        // Dropped as it sleeps, off still as it wakes, back a moment after.
        assert!(!seen.changed(&off, true));
        assert!(!seen.changed(&off, true));
        assert!(!seen.changed(&off, false));
        assert!(!seen.changed(&on("Home"), false));
        // Awake again, all is news as before; so is another network after a sleep.
        assert!(seen.changed(&off, false));
        assert!(seen.changed(&on("Home"), false));
        assert!(!seen.changed(&off, true));
        assert!(seen.changed(&on("Cafe"), false));
    }
}
