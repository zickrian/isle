// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! A pretend EDS on a private bus, for tests.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, connection, fdo, interface};

pub const NAME: &str = "org.gnome.evolution.dataserver.Calendar8";
pub const LIST: &str = "/list";
pub const VIEW: &str = "/view";

/// A bus that starts nothing by itself: the usual session's would start the real EDS, on the user's own accounts,
/// once the pretend one is gone.
pub const CONFIG: &str = r#"<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen>
    <policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/>
    <allow own="*"/></policy></busconfig>"#;

pub struct Bus {
    daemon: Child,
    address: String,
    config: std::path::PathBuf,
}

impl Bus {
    pub fn start() -> Option<Self> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let config = std::env::temp_dir().join(format!(
            "isle-test-bus-{}-{number}.conf",
            std::process::id()
        ));
        std::fs::write(&config, CONFIG).ok()?;
        let mut daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
        let mut address = String::new();
        BufReader::new(daemon.stdout.take()?)
            .read_line(&mut address)
            .ok()?;
        Some(Self {
            daemon,
            address: address.trim().to_owned(),
            config,
        })
    }

    pub async fn connect(&self) -> Connection {
        connection::Builder::address(self.address.as_str())
            .unwrap()
            .build()
            .await
            .unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
        let _ = std::fs::remove_file(&self.config);
    }
}

/// What the pretend EDS holds and was asked.
#[derive(Default)]
pub struct Server {
    pub objects: Vec<(String, String)>,
    pub calls: Vec<String>,
    pub read_only: bool,
    pub offline: bool,
    pub hangs: bool,
    /// Its account wants signing in to again, though the network is there.
    pub signed_out: bool,
    /// The view ends with an error, half told.
    pub half: bool,
    /// The view can't be started.
    pub no_start: bool,
    pub fails: Option<&'static str>,
}

pub type Shared = Arc<Mutex<Server>>;

pub fn object(uid: &str, title: &str) -> String {
    format!("BEGIN:VTODO\r\nUID:{uid}\r\nSUMMARY:{title}\r\nX-OWN:kept\r\nEND:VTODO\r\n")
}

pub struct Factory(pub Shared);

#[interface(name = "org.gnome.evolution.dataserver.CalendarFactory")]
impl Factory {
    fn open_task_list(&self, source: &str) -> fdo::Result<(String, String)> {
        self.0
            .lock()
            .unwrap()
            .calls
            .push(format!("OpenTaskList {source}"));
        if source != "home" {
            return Err(fdo::Error::Failed("no such source".into()));
        }
        Ok((LIST.into(), NAME.into()))
    }
}

pub struct List(pub Shared);

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.gtk.GDBus.UnmappedGError.Quark._e_2dclient_2derror_2dquark")]
pub enum Refusal {
    #[zbus(error)]
    ZBus(zbus::Error),
    Code21(String),
    Code8(String),
}

#[interface(name = "org.gnome.evolution.dataserver.Calendar")]
impl List {
    fn open(&self) -> fdo::Result<Vec<String>> {
        match self.0.lock().unwrap().fails {
            Some("open") => Err(fdo::Error::Failed("not yet".into())),
            _ => Ok(Vec::new()),
        }
    }

    fn close(&self) {
        self.0.lock().unwrap().calls.push("Close".into());
    }

    fn refresh(&self) {
        self.0.lock().unwrap().calls.push("Refresh".into());
    }

    fn get_view(&self, query: &str) -> OwnedObjectPath {
        self.0
            .lock()
            .unwrap()
            .calls
            .push(format!("GetView {query}"));
        ObjectPath::try_from(VIEW).unwrap().into()
    }

    fn get_object(&self, uid: &str, _rid: &str) -> fdo::Result<String> {
        let server = self.0.lock().unwrap();
        let found = server.objects.iter().find(|(id, _)| id == uid);
        // In its calendar, as EDS 3.56 hands it back.
        found
            .map(|(_, object)| format!("BEGIN:VCALENDAR\r\n{object}END:VCALENDAR\r\n"))
            .ok_or_else(|| fdo::Error::Failed("gone".into()))
    }

    fn get_object_list(&self, _query: &str) -> Vec<String> {
        let server = self.0.lock().unwrap();
        server
            .objects
            .iter()
            .map(|(_, object)| object.clone())
            .collect()
    }

    async fn create_objects(&self, objects: Vec<String>, _flags: u32) -> fdo::Result<Vec<String>> {
        let (hangs, fails) = {
            let mut server = self.0.lock().unwrap();
            server.calls.push(format!("Create {}", objects[0]));
            (server.hangs, server.fails)
        };
        if fails == Some("no reply") {
            return Err(fdo::Error::NoReply("gone".into()));
        }
        if hangs {
            std::future::pending::<()>().await;
        }
        Ok(vec!["server-made".into()])
    }

    fn modify_objects(&self, objects: Vec<String>, scope: &str, flags: u32) -> Result<(), Refusal> {
        let mut server = self.0.lock().unwrap();
        server
            .calls
            .push(format!("Modify {scope} {flags} {}", objects[0]));
        match server.fails {
            Some("conflict") => Err(Refusal::Code21("out of sync".into())),
            Some(_) => Err(Refusal::Code8("denied".into())),
            None => Ok(()),
        }
    }

    fn remove_objects(
        &self,
        ids: Vec<(String, String)>,
        scope: &str,
        _flags: u32,
    ) -> fdo::Result<()> {
        let mut server = self.0.lock().unwrap();
        server.calls.push(format!("Remove {scope} {}", ids[0].0));
        match server.fails {
            Some("no reply") => Err(fdo::Error::NoReply("gone".into())),
            _ => Ok(()),
        }
    }

    #[zbus(property)]
    fn writable(&self) -> bool {
        !self.0.lock().unwrap().read_only
    }

    #[zbus(property)]
    fn online(&self) -> fdo::Result<bool> {
        let server = self.0.lock().unwrap();
        match server.fails {
            Some("online") => Err(fdo::Error::Failed("no".into())),
            _ => Ok(!server.offline),
        }
    }
}

pub struct View(pub Shared);

#[interface(name = "org.gnome.evolution.dataserver.CalendarView")]
impl View {
    async fn start(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) -> fdo::Result<()> {
        if self.0.lock().unwrap().no_start {
            return Err(fdo::Error::Failed("no".into()));
        }
        let objects: Vec<_> = self
            .0
            .lock()
            .unwrap()
            .objects
            .iter()
            .map(|(_, object)| object.clone())
            .collect();
        // In parts, as EDS sends a long list.
        for part in objects.chunks(2) {
            emitter.objects_added(part.to_vec()).await.unwrap();
        }
        let half = self.0.lock().unwrap().half;
        let error = if half { "org.example.Broken" } else { "" };
        emitter.complete(error, "").await.unwrap();
        Ok(())
    }

    fn stop(&self) {
        self.0.lock().unwrap().calls.push("Stop".into());
    }

    fn dispose(&self) {
        self.0.lock().unwrap().calls.push("Dispose".into());
    }

    #[zbus(signal)]
    async fn objects_added(emitter: &SignalEmitter<'_>, objects: Vec<String>) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn objects_modified(
        emitter: &SignalEmitter<'_>,
        objects: Vec<String>,
    ) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn objects_removed(emitter: &SignalEmitter<'_>, ids: Vec<String>) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn complete(emitter: &SignalEmitter<'_>, error: &str, message: &str) -> zbus::Result<()>;
}

pub type Interfaces = HashMap<String, HashMap<String, OwnedValue>>;

/// EDS's source registry, with one list in it.
pub struct Registry(Shared);

#[interface(name = "org.freedesktop.DBus.ObjectManager")]
impl Registry {
    fn get_managed_objects(&self) -> HashMap<OwnedObjectPath, Interfaces> {
        let text = |value: &str| OwnedValue::try_from(Value::from(value.to_owned())).unwrap();
        let server = self.0.lock().unwrap();
        let status = if server.offline || server.signed_out {
            "awaiting-credentials"
        } else {
            "connected"
        };
        let data = "[Data Source]\nDisplayName=Home\n[Task List]\nBackendName=local\n";
        let source = HashMap::from([
            ("UID".to_owned(), text("home")),
            ("Data".to_owned(), text(data)),
            ("ConnectionStatus".to_owned(), text(status)),
        ]);
        let path = ObjectPath::try_from("/source").unwrap().into();
        HashMap::from([(
            path,
            HashMap::from([("org.gnome.evolution.dataserver.Source".to_owned(), source)]),
        )])
    }
}

pub async fn serve(bus: &Bus, server: &Shared) -> Connection {
    let eds = bus.connect().await;
    let at = eds.object_server();
    at.at(
        "/org/gnome/evolution/dataserver/CalendarFactory",
        Factory(server.clone()),
    )
    .await
    .unwrap();
    at.at(LIST, List(server.clone())).await.unwrap();
    at.at(VIEW, View(server.clone())).await.unwrap();
    at.at(
        "/org/gnome/evolution/dataserver/SourceManager",
        Registry(server.clone()),
    )
    .await
    .unwrap();
    eds.request_name("org.gnome.evolution.dataserver.Sources5")
        .await
        .unwrap();
    eds.request_name(NAME).await.unwrap();
    eds
}

pub fn calls(server: &Shared, start: &str) -> Vec<String> {
    let server = server.lock().unwrap();
    server
        .calls
        .iter()
        .filter(|call| call.starts_with(start))
        .cloned()
        .collect()
}

pub fn holding(titles: &[&str]) -> Shared {
    let objects = titles
        .iter()
        .map(|title| ((*title).to_owned(), object(title, title)))
        .collect();
    Arc::new(Mutex::new(Server {
        objects,
        ..Server::default()
    }))
}

macro_rules! private_bus {
    () => {
        match $crate::tasks::pretend::Bus::start() {
            Some(bus) => bus,
            None => {
                eprintln!("no dbus-daemon: skipped");
                return;
            }
        }
    };
}
pub(crate) use private_bus;
