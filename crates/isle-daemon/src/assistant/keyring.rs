// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::Notify;
use tokio::task::JoinHandle;

/// agy's item: as agy 1.5 stores it.
const AGY: [(&str, &str); 2] = [("service", "gemini"), ("username", "antigravity")];

/// Whether the keyring held it, as last asked (`watch`, `refresh`).
static AGY_IN: AtomicBool = AtomicBool::new(false);

#[zbus::proxy(
    interface = "org.freedesktop.Secret.Service",
    default_service = "org.freedesktop.secrets",
    default_path = "/org/freedesktop/secrets"
)]
trait Secrets {
    fn search_items(
        &self,
        attributes: HashMap<&str, &str>,
    ) -> zbus::Result<(Vec<zbus::OwnedObjectPath>, Vec<zbus::OwnedObjectPath>)>;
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
    let changes = Changes::of(&bus, &[ITEMS]).await;
    loop {
        ask(&bus).await;
        changes.next().await;
    }
}

/// Tells of the keyring's items added, changed or removed.
pub const ITEMS: &str = "org.freedesktop.Secret.Collection";
/// Tells of a whole keyring made, unlocked, locked or removed.
pub const KEYRINGS: &str = "org.freedesktop.Secret.Service";

/// The keyring's signals, many at once as one. They are taken in as they come, whatever else goes on: left waiting,
/// they would hold up all else on isled's bus, the answers to its own questions too.
pub struct Changes {
    came: Arc<Notify>,
    listening: JoinHandle<()>,
}

impl Changes {
    /// Listens to `interfaces` (`ITEMS`, `KEYRINGS`) from here on; never tells of one that can't be heard.
    pub async fn of(bus: &zbus::Connection, interfaces: &[&'static str]) -> Self {
        use futures_util::StreamExt;
        let mut heard = Vec::new();
        for interface in interfaces {
            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface(*interface)
                .build();
            if let Ok(rule) = rule
                && let Ok(stream) = zbus::MessageStream::for_match_rule(rule, bus, None).await
            {
                heard.push(stream);
            }
        }
        let came = Arc::<Notify>::default();
        let tell = came.clone();
        let listening = tokio::spawn(async move {
            let mut heard = futures_util::stream::select_all(heard);
            while heard.next().await.is_some() {
                tell.notify_one();
            }
        });
        Self { came, listening }
    }

    /// Waits for news since the last time.
    pub async fn next(&self) {
        self.came.notified().await;
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        self.listening.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;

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
        ) -> (Vec<zbus::OwnedObjectPath>, Vec<zbus::OwnedObjectPath>) {
            let item =
                zbus::OwnedObjectPath::try_from("/org/freedesktop/secrets/collection/login/1")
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
            item: zbus::ObjectPath<'_>,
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
            zbus::ObjectPath::try_from("/org/freedesktop/secrets/collection/login/1").unwrap();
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
