// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! agy 1.5 and later keep their sign-in in the desktop's keyring (the Secret Service) rather than in a file, under a
//! service of their own, which every agy of the user reads, Isle's in its own home too. Only whether that item is
//! there is asked, by its attributes; the secret is never read. (Codex's keyring item is tied to its own folder, which
//! Isle's Codex, in a home of its own sharing `auth.json`, would not find: it stays a file sign-in here.)

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// agy's item: as agy 1.5 stores it.
const AGY: [(&str, &str); 2] = [("service", "gemini"), ("username", "antigravity")];

/// Whether the keyring held it, as last asked (`watch`, `refresh`).
static AGY_IN: AtomicBool = AtomicBool::new(false);

#[zbus::proxy(
    interface = "org.freedesktop.Secret.Service",
    default_service = "org.freedesktop.secrets",
    default_path = "/org/freedesktop/secrets",
    gen_blocking = false
)]
trait Secrets {
    fn search_items(
        &self,
        attributes: HashMap<&str, &str>,
    ) -> zbus::Result<(
        Vec<zbus::zvariant::OwnedObjectPath>,
        Vec<zbus::zvariant::OwnedObjectPath>,
    )>;
}

/// Whether agy's sign-in is in the keyring.
pub fn agy() -> bool {
    AGY_IN.load(Ordering::Relaxed)
}

/// Asks the keyring on `bus` for agy's item, locked or not (none without a keyring), and keeps the answer.
async fn ask(bus: &zbus::Connection) {
    let found = match SecretsProxy::new(bus).await {
        Ok(secrets) => secrets
            .search_items(HashMap::from(AGY))
            .await
            .is_ok_and(|(unlocked, locked)| !unlocked.is_empty() || !locked.is_empty()),
        Err(_) => false,
    };
    AGY_IN.store(found, Ordering::Relaxed);
}

/// The keyring asked once, for a run that watches nothing (`isled --doctor`).
pub async fn refresh() {
    if let Ok(bus) = zbus::Connection::session().await {
        ask(&bus).await;
    }
}

/// Keeps what `agy` says true: asked now, and again whenever one of the keyring's items is added, changed or removed
/// (agy signing in or out).
pub async fn watch(bus: zbus::Connection) {
    use futures_util::StreamExt;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.Secret.Collection")
        .map(|rule| rule.build());
    let changes = match rule {
        Ok(rule) => zbus::MessageStream::for_match_rule(rule, &bus, None)
            .await
            .ok(),
        Err(_) => None,
    };
    ask(&bus).await;
    let Some(mut changes) = changes else {
        return;
    };
    while changes.next().await.is_some() {
        ask(&bus).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;
    use std::sync::Arc;

    /// A keyring on a bus of the test's own: the items it holds (their attributes), and its collection's ItemCreated
    /// signal.
    struct FakeKeyring {
        items: Arc<std::sync::Mutex<Vec<HashMap<String, String>>>>,
    }

    #[zbus::interface(name = "org.freedesktop.Secret.Service")]
    impl FakeKeyring {
        fn search_items(
            &self,
            attributes: HashMap<String, String>,
        ) -> (
            Vec<zbus::zvariant::OwnedObjectPath>,
            Vec<zbus::zvariant::OwnedObjectPath>,
        ) {
            let item = zbus::zvariant::OwnedObjectPath::try_from(
                "/org/freedesktop/secrets/collection/login/1",
            )
            .unwrap();
            let matches = self.items.lock().unwrap().iter().any(|held| {
                attributes
                    .iter()
                    .all(|(key, value)| held.get(key) == Some(value))
            });
            // Locked, as a keyring is before its first unlock: still a sign-in.
            if matches {
                (Vec::new(), vec![item])
            } else {
                (Vec::new(), Vec::new())
            }
        }
    }

    struct FakeCollection;

    #[zbus::interface(name = "org.freedesktop.Secret.Collection")]
    impl FakeCollection {
        #[zbus(signal)]
        async fn item_created(
            emitter: &zbus::object_server::SignalEmitter<'_>,
            item: zbus::zvariant::ObjectPath<'_>,
        ) -> zbus::Result<()>;
    }

    #[tokio::test]
    async fn a_sign_in_kept_in_the_keyring_is_seen_and_followed() {
        let Ok(mut daemon) = std::process::Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
        else {
            eprintln!("no dbus-daemon: skipped");
            return;
        };
        let mut address = String::new();
        std::io::BufRead::read_line(
            &mut std::io::BufReader::new(daemon.stdout.take().unwrap()),
            &mut address,
        )
        .unwrap();
        let connect = || async {
            zbus::connection::Builder::address(address.trim())
                .unwrap()
                .build()
                .await
                .unwrap()
        };
        let items = Arc::new(std::sync::Mutex::new(Vec::<HashMap<String, String>>::new()));
        let item_of = |pairs: &[(&str, &str)]| -> HashMap<String, String> {
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let keyring = connect().await;
        keyring
            .object_server()
            .at(
                "/org/freedesktop/secrets",
                FakeKeyring {
                    items: items.clone(),
                },
            )
            .await
            .unwrap();
        let collection = "/org/freedesktop/secrets/collection/login";
        keyring
            .object_server()
            .at(collection, FakeCollection)
            .await
            .unwrap();
        keyring
            .request_name("org.freedesktop.secrets")
            .await
            .unwrap();

        let isled = connect().await;
        let watcher = tokio::spawn(watch(isled));
        let settles = || tokio::time::sleep(std::time::Duration::from_millis(300));
        settles().await;
        assert!(!agy(), "an empty keyring holds no sign-in");

        // agy signs in: its item comes, and the collection says so.
        items.lock().unwrap().push(item_of(&[
            ("service", "gemini"),
            ("username", "antigravity"),
            ("xdg:schema", "org.freedesktop.Secret.Generic"),
        ]));
        let item =
            zbus::zvariant::ObjectPath::try_from("/org/freedesktop/secrets/collection/login/1")
                .unwrap();
        let emitter = zbus::object_server::SignalEmitter::new(&keyring, collection).unwrap();
        FakeCollection::item_created(&emitter, item.clone())
            .await
            .unwrap();
        settles().await;
        assert!(agy(), "signing in is seen without asking again");

        // Another app's item comes and goes beside it.
        items.lock().unwrap().push(item_of(&[
            ("service", "Codex Auth"),
            ("username", "cli|5f3a"),
        ]));
        FakeCollection::item_created(&emitter, item.clone())
            .await
            .unwrap();
        settles().await;
        assert!(agy(), "another app's item beside it changes nothing");

        // And out.
        items.lock().unwrap().clear();
        FakeCollection::item_created(&emitter, item).await.unwrap();
        settles().await;
        assert!(!agy(), "signing out is seen too");

        watcher.abort();
        let _ = daemon.kill();
        let _ = daemon.wait();
    }
}
