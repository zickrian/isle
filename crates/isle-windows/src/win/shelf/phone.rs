// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Sharing the Shelf with a phone on Windows: what isled's Share1 does on Linux (crates/isle-daemon/src/share/
//! mod.rs) and GNOME's Shelf page and controller with it. The server is isled's (`crate::share`); here are the
//! network it listens on (the one Windows routes through, from its adapters), how far that network is trusted
//! (a public address, or Wi-Fi without a password), what ends it (Stop, ten idle minutes, the screen locked, the
//! computer asleep, another network), the shelf it serves, and the island's alerts.
//!
//! The first time Isle listens on the network, Windows Firewall asks whether to let it in; the Phone tab says so
//! until a phone gets through, with a way to Windows' list of allowed apps should it have been turned down.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use isle_core::shelf::{CAPACITY, ShelfItem};
use windows::Networking::Connectivity::{
    NetworkEncryptionType, NetworkInformation, NetworkStatusChangedEventHandler,
};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
    GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6,
};
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};
use windows::core::w;

use super::{MESSAGE, PHONE};
use crate::look;
use crate::share::session::{Config, Ended, Limits, Session, Status};
use crate::share::{Lan, PORTS, Trust, is_private, qr_rows, server};
use crate::shelf::{file_name, uri_from_path};
use crate::win::App;
use crate::win::alert::{Alert, Lead};
use crate::win::decision::{Button, Decision};
use crate::win::island::now_ms;
use crate::win::pages::shelf::{Ask, PhoneAsk, PhoneRow, Sharing, Tab};
use crate::win::pages::{Action, Kind};

/// How long "Couldn't start sharing" stays in the Files tab's hint (SHARE_ERROR_MS).
const SHARE_ERROR_MS: u64 = 5000;
/// A phone's ask waits on the island as long as the phone waits (isled gives up after two minutes); the other
/// alerts show as long as a notification (NOTIFICATION_DURATION).
const ASK_MS: u32 = 120_000;
const ALERT_MS: u32 = 4000;
/// Windows' message for the screen locking or the session switched away from, and its kinds; the computer going to
/// sleep (winuser.h, wtsapi32.h).
pub const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const WTS_CONSOLE_DISCONNECT: usize = 2;
const WTS_REMOTE_DISCONNECT: usize = 4;
const WTS_SESSION_LOCK: usize = 7;
pub const WM_POWERBROADCAST: u32 = 0x0218;
const PBT_APMSUSPEND: usize = 4;

/// What the server finds and tells, from its threads: the shelf as last told, and what came for the island.
#[derive(Clone)]
pub struct Host {
    items: Arc<Mutex<Vec<ShelfItem>>>,
    inbox: Arc<Mutex<Inbox>>,
    window: usize,
}

#[derive(Default)]
struct Inbox {
    landed: Vec<PathBuf>,
    received: Vec<String>,
    changed: bool,
}

impl Host {
    fn post(&self) {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(self.window as *mut _)),
                MESSAGE,
                WPARAM(PHONE),
                LPARAM(0),
            );
        }
    }

    fn inbox(&self) -> std::sync::MutexGuard<'_, Inbox> {
        self.inbox.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl server::Host for Host {
    fn items(&self) -> Vec<ShelfItem> {
        self.items
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn shelve(&self, path: PathBuf) -> bool {
        let mut items = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        if items.len() >= CAPACITY {
            return false;
        }
        let text = path.to_string_lossy().into_owned();
        items.insert(
            0,
            ShelfItem {
                uri: uri_from_path(&text),
                name: file_name(&text).to_owned(),
                added_at_ms: now_ms(),
            },
        );
        drop(items);
        mark_from_elsewhere(&path);
        self.inbox().landed.push(path);
        self.post();
        true
    }

    fn changed(&self) {
        self.inbox().changed = true;
        self.post();
    }

    fn received(&self, name: String) {
        self.inbox().received.push(name);
        self.post();
    }
}

/// Marks a file a phone sent as come from elsewhere, as a browser marks what it downloads (the "mark of the web",
/// its `Zone.Identifier` stream): opened, a program from it is checked by SmartScreen and a document opens in
/// Office's Protected View. A disk without streams (FAT, exFAT) takes no mark.
fn mark_from_elsewhere(path: &std::path::Path) {
    let mut zone = path.as_os_str().to_owned();
    zone.push(":Zone.Identifier");
    let _ = std::fs::write(zone, "[ZoneTransfer]\r\nZoneId=3\r\n");
}

/// Sharing as it stands.
pub struct Phone {
    session: Option<Arc<Session>>,
    host: Host,
    qr: Vec<String>,
    trust: Trust,
    /// Windows' event for another network, while sharing.
    network: Option<i64>,
    /// Asks already alerted, and the names of files that came together.
    asked: Vec<String>,
    names: Vec<String>,
    /// Phone was pressed: the Phone tab opens once sharing starts.
    starting: bool,
    /// Whether the window was asked here to be told of the screen locking (see `phone_start`).
    notices: bool,
}

impl Phone {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            session: None,
            host: Host {
                items: Arc::default(),
                inbox: Arc::default(),
                window: hwnd.0 as usize,
            },
            qr: Vec::new(),
            trust: Trust::Unknown,
            network: None,
            asked: Vec::new(),
            names: Vec::new(),
            starting: false,
            notices: false,
        }
    }

    /// The shelf as the server serves it, and pages waiting for a change hear of it.
    pub fn shelf_changed(&self, items: &[ShelfItem]) {
        *self
            .host
            .items
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = items.to_vec();
        if let Some(session) = &self.session {
            session.bump();
        }
    }

    pub fn sharing(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.ended().is_none())
    }
}

/// The adapters' IPv4 networks that are up, and every address of this computer.
fn adapters() -> (Vec<(Lan, bool)>, Vec<IpAddr>) {
    let mut lans = Vec::new();
    let mut own = vec![
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
    ];
    let flags = GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER
        | GAA_FLAG_INCLUDE_GATEWAYS;
    let mut size = 16 * 1024u32;
    let mut buffer: Vec<u64> = Vec::new();
    for _ in 0..3 {
        buffer = vec![0u64; (size as usize).div_ceil(8)];
        let result = unsafe {
            GetAdaptersAddresses(
                u32::from(AF_UNSPEC.0),
                flags,
                None,
                Some(buffer.as_mut_ptr().cast()),
                &mut size,
            )
        };
        match result {
            0 => break,
            // ERROR_BUFFER_OVERFLOW: `size` is what it needs.
            111 => continue,
            _ => return (lans, own),
        }
    }
    let mut adapter = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    unsafe {
        while let Some(this) = adapter.as_ref() {
            let up = this.OperStatus == IfOperStatusUp;
            // IF_TYPE_SOFTWARE_LOOPBACK.
            let loopback = this.IfType == 24;
            let gateway = !this.FirstGatewayAddress.is_null();
            let name = this.FriendlyName.to_string().unwrap_or_default();
            let mut address = this.FirstUnicastAddress;
            while let Some(unicast) = address.as_ref() {
                let socket = unicast.Address.lpSockaddr;
                if let Some(family) = socket.as_ref().map(|s| s.sa_family) {
                    if family == AF_INET {
                        let v4 = &*socket.cast::<SOCKADDR_IN>();
                        let ip = Ipv4Addr::from(u32::from_be(v4.sin_addr.S_un.S_addr));
                        own.push(IpAddr::V4(ip));
                        if up && !loopback {
                            lans.push((
                                Lan {
                                    ip,
                                    prefix: unicast.OnLinkPrefixLength.min(32),
                                    interface: name.clone(),
                                },
                                gateway,
                            ));
                        }
                    } else if family == AF_INET6 {
                        let v6 = &*socket.cast::<SOCKADDR_IN6>();
                        own.push(IpAddr::V6(Ipv6Addr::from(v6.sin6_addr.u.Byte)));
                    }
                }
                address = unicast.Next;
            }
            adapter = this.Next;
        }
    }
    (lans, own)
}

/// The network a phone would be on: the one Windows routes through (no packet is sent to find it), else the first
/// private one with a way out.
fn lan(lans: &[(Lan, bool)]) -> Option<Lan> {
    let routed = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .and_then(|socket| {
            socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9))?;
            socket.local_addr()
        })
        .ok()
        .and_then(|address| match address.ip() {
            IpAddr::V4(ip) => Some(ip),
            IpAddr::V6(_) => None,
        });
    routed
        .and_then(|ip| lans.iter().find(|(lan, _)| lan.ip == ip))
        .or_else(|| {
            lans.iter()
                .find(|(lan, gateway)| *gateway && is_private(lan.ip))
        })
        .map(|(lan, _)| lan.clone())
}

/// How far the network on `ip` is trusted: a public address; Wi-Fi without a password (Windows' connection
/// profile says so); else home.
fn trust(ip: Ipv4Addr) -> Trust {
    if !is_private(ip) {
        return Trust::Public;
    }
    let open = NetworkInformation::GetInternetConnectionProfile().and_then(|profile| {
        if !profile.IsWlanConnectionProfile()? {
            return Ok(false);
        }
        Ok(profile.NetworkSecuritySettings()?.NetworkEncryptionType()?
            == NetworkEncryptionType::None)
    });
    match open {
        Ok(true) => Trust::Open,
        Ok(false) => Trust::Home,
        Err(_) => Trust::Unknown,
    }
}

impl App {
    /// Phone was pressed: sharing starts, and the Phone tab opens once it does (shelf.js's `_startSharing`).
    pub(super) fn phone_start(&mut self) {
        if self.shelf.phone.sharing() {
            if let Some(session) = &self.shelf.phone.session {
                session.touch();
            }
            self.island.shelf.show_tab(Tab::Phone);
            self.shelf_redraw();
            return;
        }
        let (lans, own) = adapters();
        let Some(lan) = lan(&lans) else {
            self.phone_error("Not on a network \u{b7} connect to Wi-Fi first");
            return;
        };
        let trust = trust(lan.ip);
        self.shelf.phone.shelf_changed(self.shelf.shelf.items());
        let config = Config {
            lan,
            own,
            ports: PORTS,
            dir: self.shelf.own_dir.clone(),
            // Previews aren't kept as files on Windows: a picture shows its kind's sign on the phone.
            previews: self.shelf.own_dir.join("previews"),
            limits: Limits::default(),
        };
        let session = match server::start(config, self.shelf.phone.host.clone()) {
            Ok(session) => session,
            Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
                self.phone_error(&format!(
                    "Ports {}\u{2013}{} are all in use \u{b7} try again later",
                    PORTS.0, PORTS.1
                ));
                return;
            }
            Err(err) => {
                self.phone_error(&format!("Couldn\u{2019}t start sharing: {err}"));
                return;
            }
        };
        let hwnd = self.island.hwnd;
        let window = hwnd.0 as usize;
        let phone = &mut self.shelf.phone;
        phone.qr = qr_rows(&session.url);
        phone.trust = trust;
        phone.asked.clear();
        phone.session = Some(session);
        phone.starting = true;
        // Another network ends sharing; so do the screen locking and the computer sleeping.
        phone.network = NetworkInformation::NetworkStatusChanged(
            &NetworkStatusChangedEventHandler::new(move |_| {
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(window as *mut _)),
                        MESSAGE,
                        WPARAM(PHONE),
                        LPARAM(1),
                    );
                }
                Ok(())
            }),
        )
        .ok();
        // The screen locking is told to the island's window, as Apps asked as Isle started; asked here only should
        // that have failed, then kept: taken back, it would be taken from Apps as well.
        if !self.apps.told_of_sessions() && !self.shelf.phone.notices {
            self.shelf.phone.notices =
                unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) }.is_ok();
        }
        self.phone_sync();
    }

    /// Says why sharing could not start, in the Files tab's hint, for a few seconds.
    fn phone_error(&mut self, why: &str) {
        self.island
            .shelf
            .set_share_error(Some(why.to_owned()), SHARE_ERROR_MS);
        self.shelf_redraw();
    }

    /// Stop was pressed.
    pub(super) fn phone_stop(&mut self) {
        if let Some(session) = &self.shelf.phone.session {
            session.end(Ended::Stopped);
        }
        self.phone_sync();
    }

    /// The server or Windows said something: files that came, phones that ask, the network, the end.
    pub(super) fn phone_message(&mut self, network: bool) {
        if network
            && let Some(session) = &self.shelf.phone.session
            && session.ended().is_none()
        {
            let (lans, _) = adapters();
            let ip = session.config.lan.ip;
            if !lans.iter().any(|(lan, _)| lan.ip == ip) {
                session.end(Ended::Network);
            }
        }
        let (landed, received) = {
            let mut inbox = self.shelf.phone.host.inbox();
            inbox.changed = false;
            (
                std::mem::take(&mut inbox.landed),
                std::mem::take(&mut inbox.received),
            )
        };
        if !landed.is_empty() {
            let now = now_ms();
            for path in landed {
                let text = path.to_string_lossy().into_owned();
                let item = ShelfItem {
                    uri: uri_from_path(&text),
                    name: file_name(&text).to_owned(),
                    added_at_ms: now,
                };
                if !self.shelf.shelf.add(item) {
                    let _ = std::fs::remove_file(&path);
                }
            }
            self.shelf.save();
            self.shelf_sync();
        }
        if !received.is_empty() {
            self.phone_received(received);
        }
        self.phone_sync();
    }

    /// The screen locked, the session switched away from (another user, or a remote desktop leaving), or the
    /// computer is going to sleep: sharing ends (isled's `guard`).
    pub(in crate::win) fn phone_power(&mut self, message: u32, wparam: WPARAM) {
        let why = match (message, wparam.0) {
            (
                WM_WTSSESSION_CHANGE,
                WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT,
            ) => Ended::Locked,
            (WM_POWERBROADCAST, PBT_APMSUSPEND) => Ended::Asleep,
            _ => return,
        };
        if let Some(session) = &self.shelf.phone.session
            && session.end(why)
        {
            self.phone_sync();
        }
    }

    /// Files came from a phone: one alert counts those that come together, as long as it is up (controller.js's
    /// `_onPhoneReceived`).
    fn phone_received(&mut self, names: Vec<String>) {
        let waiting = self
            .island
            .alerts
            .shown
            .as_ref()
            .is_some_and(|alert| alert.key == "phone-received");
        if waiting {
            self.shelf.phone.names.extend(names);
        } else {
            self.shelf.phone.names = names;
        }
        let names = &self.shelf.phone.names;
        let one = names.len() == 1;
        let alert = Alert {
            key: "phone-received",
            motion: Some(crate::motion::IconMotion::Bounce),
            lead: Lead::Icon("isle-smartphone-symbolic"),
            title: if one {
                names[0].clone()
            } else {
                format!("{} files from your phone", names.len())
            },
            subtitle: if one {
                "From your phone \u{b7} on the Shelf".into()
            } else {
                "On the Shelf".into()
            },
            tone: Some(look::GREEN),
            action: None,
            millis: ALERT_MS,
            page: Some(Kind::Shelf),
            trail: crate::win::osd::Trail::None,
            ..Default::default()
        };
        // Its click opens the Files tab.
        self.island.shelf.show_tab(Tab::Files);
        self.shelf_tell(alert);
    }

    /// The Phone tab, its code and rows, and the island's alerts follow sharing as it stands (shelf.js's
    /// `_syncShare`, controller.js's phone asks).
    pub(super) fn phone_sync(&mut self) {
        let ended = self
            .shelf
            .phone
            .session
            .as_ref()
            .and_then(|session| session.ended());
        if let Some(why) = ended {
            let phone = &mut self.shelf.phone;
            phone.session = None;
            phone.qr.clear();
            phone.starting = false;
            if let Some(token) = phone.network.take() {
                let _ = NetworkInformation::RemoveNetworkStatusChanged(token);
            }
            self.shelf.phone.asked.clear();
            self.shelf_forget_alert("phone-ask");
            // Stopped because this computer's network changed: said once, so it isn't a mystery.
            if why == Ended::Network {
                self.shelf_tell(Alert {
                    key: "phone-stopped",
                    lead: Lead::Icon("isle-smartphone-symbolic"),
                    title: "Phone sharing stopped".into(),
                    subtitle: "This computer\u{2019}s network changed".into(),
                    tone: None,
                    action: None,
                    millis: ALERT_MS,
                    page: None,
                    trail: crate::win::osd::Trail::None,
                    ..Default::default()
                });
            }
        }
        let shown = match &self.shelf.phone.session {
            Some(session) => {
                let row = |phone: crate::share::session::Phone| PhoneRow {
                    id: phone.id,
                    device: phone.device,
                    address: phone.address,
                    code: phone.code,
                    here: phone.here,
                };
                Some(Sharing {
                    qr: self.shelf.phone.qr.clone(),
                    url: session.url.clone(),
                    trust: self.shelf.phone.trust,
                    firewall: !session.has_been_reached(),
                    asking: session
                        .phones(Status::Asking)
                        .into_iter()
                        .map(row)
                        .collect(),
                    phones: session
                        .phones(Status::Allowed)
                        .into_iter()
                        .map(row)
                        .collect(),
                })
            }
            None => None,
        };
        // New asks get an alert; answered ones' go.
        let asking: Vec<PhoneRow> = shown.as_ref().map(|s| s.asking.clone()).unwrap_or_default();
        let gone: Vec<String> = self
            .shelf
            .phone
            .asked
            .iter()
            .filter(|id| !asking.iter().any(|ask| ask.id == **id))
            .cloned()
            .collect();
        for id in gone {
            self.shelf.phone.asked.retain(|asked| *asked != id);
        }
        // The ask just answered on its alert stays its moment, to say how ("Allowed").
        if self.shelf.phone.asked.is_empty() && !self.phone_answered() {
            self.shelf_forget_alert("phone-ask");
        }
        for ask in asking {
            if self.shelf.phone.asked.contains(&ask.id) {
                continue;
            }
            self.shelf.phone.asked.push(ask.id.clone());
            self.shelf_tell(ask_alert(&ask));
        }
        let sharing = shown.is_some();
        let opens = sharing && std::mem::take(&mut self.shelf.phone.starting);
        let was = self.island.shelf.sharing();
        self.island.shelf.set_phone(shown);
        if opens {
            self.island.shelf.show_tab(Tab::Phone);
        }
        if was != sharing {
            // The closed island's phone dot comes or goes: another width.
            self.island.changed(&self.graphics, &self.settings);
        }
        self.shelf_redraw();
    }

    /// Whether the alert on show is a phone's ask just answered on it.
    fn phone_answered(&self) -> bool {
        self.island.alerts.shown.as_ref().is_some_and(|alert| {
            alert.key == "phone-ask"
                && alert
                    .decision
                    .as_ref()
                    .is_some_and(|decision| decision.answered.is_some())
        })
    }

    /// A click on the phone's parts.
    pub(super) fn phone_ask(&mut self, ask: PhoneAsk) {
        match ask {
            PhoneAsk::Start => self.phone_start(),
            PhoneAsk::Stop => self.phone_stop(),
            PhoneAsk::Answer(id, allow) => {
                if let Some(session) = &self.shelf.phone.session {
                    session.answer(&id, allow);
                }
                // Answered on the Phone tab: its alert goes. Answered on the alert, it says how first.
                if self.island.state == crate::layout::State::Alert
                    && !self.phone_answered()
                    && self
                        .island
                        .alerts
                        .shown
                        .as_ref()
                        .is_some_and(|alert| alert.key == "phone-ask")
                {
                    self.alert_done();
                }
                self.phone_sync();
            }
            PhoneAsk::Remove(id) => {
                if let Some(session) = &self.shelf.phone.session {
                    session.remove(&id);
                }
                self.island.shelf.phone_leaving(&id);
                self.phone_sync();
            }
            PhoneAsk::CopyLink => {
                if let Some(session) = &self.shelf.phone.session {
                    // Isle's own: a secret address, never kept in the history.
                    let own = super::clipboard::put_text(self.island.hwnd, &session.url);
                    // "Copied" only once it is (another app holding the clipboard refuses it).
                    if own.is_some() {
                        self.shelf.set_own(own);
                        self.island.shelf.phone_copied();
                        self.shelf_redraw();
                    }
                }
            }
            PhoneAsk::Firewall => unsafe {
                // Windows' list of apps let through its firewall.
                let _ = ShellExecuteW(
                    None,
                    w!("open"),
                    w!("control.exe"),
                    w!("/name Microsoft.WindowsFirewall /page pageConfigureApps"),
                    None,
                    SW_SHOWNORMAL,
                );
            },
        }
    }
}

/// A phone asks to connect (alerts.js's `phoneAsks`): its code, the phone's own, shown big on its screen; Deny
/// and Allow under it, Allow the one to press, the answer said a moment before the alert goes. It waits on the
/// user as long as the phone waits. A newer ask takes its place; each is on the Phone tab too.
fn ask_alert(ask: &PhoneRow) -> Alert {
    let answer = |allow: bool| Button {
        answer: Some(allow),
        primary: allow,
        ..Button::new(
            if allow { "Allow" } else { "Deny" },
            Action::Shelf(Ask::Phone(PhoneAsk::Answer(ask.id.clone(), allow))),
        )
    };
    Alert {
        key: "phone-ask",
        motion: Some(crate::motion::IconMotion::Bounce),
        lead: Lead::Icon("isle-smartphone-symbolic"),
        title: format!("Allow {} \u{2014} code {}?", ask.device, ask.code),
        // A long browser name goes on to a second line rather than losing the code.
        title_lines: 2,
        subtitle: format!("{} \u{b7} the same code on the phone?", ask.address),
        tone: None,
        decision: Some(Box::new(Decision {
            buttons: vec![answer(false), answer(true)],
            waits: true,
            ..Decision::default()
        })),
        millis: ASK_MS,
        page: Some(Kind::Shelf),
        trail: crate::win::osd::Trail::None,
        ..Default::default()
    }
}
