// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Super Productivity's access token, which Isle's Settings put in the user's keyring. isled only reads it.

use std::collections::HashMap;
use std::time::Duration;

use oo7::Secret;
use oo7::dbus::Service;
use zbus::Connection;

/// How the item is found: as `prefs.js` stores it.
const ITEM: [(&str, &str); 2] = [
    ("xdg:schema", "io.github.zickrian.isle.Token"),
    ("service", "super-productivity"),
];
const TIMEOUT: Duration = Duration::from_secs(5);

/// The token, or `None` when there is none, or the keyring is locked: isled asks nobody to unlock it. It comes
/// encrypted over the bus.
pub async fn read(bus: &Connection) -> Option<Secret> {
    let read = async {
        let keyring = Service::encrypted_with_connection(bus).await.ok()?;
        let items = keyring
            .default_collection()
            .await
            .ok()?
            .search_items(&HashMap::from(ITEM))
            .await
            .ok()?;
        for item in items {
            if !item.is_locked().await.unwrap_or(true) {
                return item.secret().await.ok();
            }
        }
        None
    };
    tokio::time::timeout(TIMEOUT, read).await.ok().flatten()
}
