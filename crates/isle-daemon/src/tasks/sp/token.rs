// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Super Productivity's access token, which Isle's Settings put in the user's keyring. isled only reads it.

use std::collections::HashMap;
use std::time::Duration;

use oo7::Secret;
use oo7::dbus::Service;
use zbus::Connection;

use super::client::Trouble;

/// How the item is found: as `prefs.js` stores it.
const ITEM: [(&str, &str); 2] = [
    ("xdg:schema", "io.github.zickrian.isle.Token"),
    ("service", "super-productivity"),
];
const TIMEOUT: Duration = Duration::from_secs(5);

/// The token, encrypted on its way over the bus; or why there is none. isled asks nobody to unlock the keyring, or to
/// make one.
pub async fn read(bus: &Connection) -> Result<Secret, Trouble> {
    tokio::time::timeout(TIMEOUT, find(bus))
        .await
        .map_err(|_| Trouble::Locked)?
        .map_err(|_| Trouble::Locked)?
        .ok_or(Trouble::Token)?
        .ok_or(Trouble::Locked)
}

/// The item's secret: `None` without such an item, `Some(None)` while it is locked.
async fn find(bus: &Connection) -> Result<Option<Option<Secret>>, oo7::dbus::Error> {
    let keyring = Service::encrypted_with_connection(bus).await?;
    // Not `default_collection`, which has the user make one where there is none.
    let Some(default) = keyring.with_alias(Service::DEFAULT_COLLECTION).await? else {
        return Ok(None);
    };
    let mut locked = None;
    for item in default.search_items(&HashMap::from(ITEM)).await? {
        if !item.is_locked().await? {
            return Ok(Some(Some(item.secret().await?)));
        }
        locked = Some(None);
    }
    Ok(locked)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use zbus::{OwnedObjectPath, OwnedVariant, Variant, interface};

    use super::super::super::pretend::{Bus, private_bus};
    use super::*;

    /// A keyring service with the `default` collection or none; it notes whether it was asked to make one.
    struct Keyring {
        default: &'static str,
        made: Arc<Mutex<bool>>,
    }

    #[interface(name = "org.freedesktop.Secret.Service")]
    impl Keyring {
        fn open_session(
            &self,
            _algorithm: &str,
            _input: Variant<'_>,
        ) -> (OwnedVariant, OwnedObjectPath) {
            let key = Variant::from(vec![2_u8]).try_into().unwrap();
            (key, OwnedObjectPath::try_from("/session").unwrap())
        }

        fn read_alias(&self, _name: &str) -> OwnedObjectPath {
            OwnedObjectPath::try_from(self.default).unwrap()
        }

        fn create_collection(
            &self,
            _properties: HashMap<String, OwnedVariant>,
            _alias: &str,
        ) -> (OwnedObjectPath, OwnedObjectPath) {
            *self.made.lock().unwrap() = true;
            let none = OwnedObjectPath::try_from("/").unwrap();
            (none.clone(), none)
        }
    }

    struct Collection;

    #[interface(name = "org.freedesktop.Secret.Collection")]
    impl Collection {
        fn search_items(&self, _attributes: HashMap<String, String>) -> Vec<OwnedObjectPath> {
            vec![OwnedObjectPath::try_from("/item").unwrap()]
        }
    }

    struct Locked;

    #[interface(name = "org.freedesktop.Secret.Item")]
    impl Locked {
        #[zbus(property)]
        fn locked(&self) -> bool {
            true
        }
    }

    async fn asked(bus: &Bus, default: &'static str) -> (Trouble, bool) {
        let service = bus.connect().await;
        let made = Arc::<Mutex<bool>>::default();
        let keyring = Keyring {
            default,
            made: made.clone(),
        };
        let at = service.object_server();
        at.at("/org/freedesktop/secrets", keyring).await.unwrap();
        at.at("/default", Collection).await.unwrap();
        at.at("/item", Locked).await.unwrap();
        service
            .request_name("org.freedesktop.secrets")
            .await
            .unwrap();
        let trouble = read(&bus.connect().await).await.unwrap_err();
        let made = *made.lock().unwrap();
        (trouble, made)
    }

    #[tokio::test]
    async fn no_keyring_is_made_for_it() {
        let bus = private_bus!();
        assert_eq!(asked(&bus, "/").await, (Trouble::Token, false));
    }

    #[tokio::test]
    async fn a_locked_keyring_is_told_from_no_token() {
        let bus = private_bus!();
        assert_eq!(
            read(&bus.connect().await).await.unwrap_err(),
            Trouble::Locked
        );
        assert_eq!(asked(&bus, "/default").await, (Trouble::Locked, false));
    }
}
