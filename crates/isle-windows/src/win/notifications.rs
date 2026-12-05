// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The notifications in Windows' own list, for the Notifications page and its alerts. Windows' notification
//! listener gives them to an app with a package identity (Isle's, `identity.rs`) once the person allows it, asked
//! once from the island's thread. They are read on a thread of their own whenever Windows says one came or went, and
//! handed to the island with a message when they changed. Windows may not tell a desktop app of changes at all: until
//! its word has come once, the list is looked at every half minute, and every 2 s from the moment a look finds what
//! Windows didn't say (or from the start, where it refuses to tell). Each app's logo is read once.
//!
//! An Isle without that identity (not signed) is turned away by the listener. It may read the same list where
//! Windows keeps it (`toasts.rs`), once the person turned that on (the page offers it, Settings has its switch):
//! the same thread's place, the same messages, and beyond the listener's the notification's own picture, link,
//! buttons and urgency, which only its XML holds. With an identity the listener is the way, and this is not
//! offered. Windows' own banners are Windows' in either case: Isle neither hides nor answers them.
//!
//! A new one shows as an alert (alerts.js's `notification`): its app's logo, its title and what it says, for
//! NOTIFICATION_DURATION; not when Settings leaves notifications to Windows' own banners, nor under Windows' Do Not
//! Disturb, nor while the island is open (the page shows them) or hidden by something full screen. One that must
//! not be missed (an alarm, a reminder, a call, one its app marked urgent) shows in red, longer, and under Do Not
//! Disturb too, as Windows' own does. Past three waiting their turn they come as one ("5 new notifications"), each
//! still unread in the list; one put away (here, in Windows' own list, or by its app) takes its alert with it. Do
//! Not Disturb is Windows' own: its notifications' mode as Windows tells it (ToastNotificationManager's
//! NotificationMode, and its word of each change; no app may switch it), its switch is in Windows' notification
//! settings.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use windows::Foundation::{Size, TypedEventHandler};
use windows::Storage::Streams::DataReader;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{
    KnownNotificationBindings, NotificationKinds, ToastNotificationManager,
    ToastNotificationManagerForUser, ToastNotificationMode, UserNotification,
};
use windows::Win32::Foundation::{E_FAIL, FILETIME, HWND, LPARAM, SYSTEMTIME, WPARAM};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, PostMessageW, SW_SHOWNORMAL, SetTimer, WM_APP,
};
use windows::core::{HSTRING, PCWSTR, w};

use super::App;
use super::alert::{Alert, Lead};
use super::decision::{Button, Decision};
use super::identity;
use super::pages::notifications::{Ask, Reach};
use super::pages::{Action, Kind};
use super::toasts::{self, Told, Wake};
use crate::layout::State;
use crate::notifications::{self, Item};
use crate::package::Status;

/// What its work off the island's thread sends the island's window.
pub const MESSAGE: u32 = WM_APP + 6;
/// Its timers' ids on the island's window: 10 and 11. The first looks at access every 2 s while the island is open
/// (Windows doesn't tell of it).
pub const TIMERS: [usize; 2] = [10, 11];
const WATCH_TIMER: usize = TIMERS[0];
const WATCH_MS: u32 = 2000;
/// What a MESSAGE says (its wparam): a new read waits; the service's reach changed (its lparam, Windows' answer to
/// the question, or -1).
const READ: usize = 0;
const REACH: usize = 1;
/// Do Not Disturb went on or off.
const MODE_CHANGED: usize = 2;
/// Windows' own list, read where it is kept, could not be read.
const UNREADABLE: usize = 3;
/// Windows' list looked at this often where it tells nothing of changes, and until its word has come once.
const POLL: Duration = Duration::from_secs(2);
const CHECK: Duration = Duration::from_secs(30);
/// An app's logo asked of Windows at this size (the alert's 28 px at 200%, a card's 20 at 300%), and one larger
/// than this many bytes left out.
const LOGO: f32 = 64.0;
const MOST_LOGO: u64 = 1024 * 1024;
/// As long as GNOME's own banner (NOTIFICATION_DURATION in alerts.js); one that must not be missed, as long as
/// GNOME's critical one stays (CRITICAL_DURATION).
const ALERT_MS: u32 = 4000;
const URGENT_MS: u32 = 20_000;
/// The notifications put away in Isle while Windows' own list still holds them (`toasts.rs`), beside Settings.
pub(super) const PUT_AWAY: &str = "notifications-put-away";
/// Each notification's alert, its number as its id (alerts.js's `notification:<n>`): one coming behind another waits
/// its turn, the same one again replaces itself. Past MOST_WAITING waiting, they come as one, the summary
/// (MAX_QUEUED_NOTIFICATIONS in controller.js, alerts.js's `notificationsSummary`).
const KEY: &str = "notification";
const SUMMARY: &str = "notifications-summary";
const MOST_WAITING: usize = 3;
/// Windows' Do Not Disturb as Windows last said (its notifications' mode not unrestricted: priority only, or alarms
/// only), and its manager, kept for as long as Isle follows it.
static QUIET: AtomicBool = AtomicBool::new(false);
/// Whether that mode is alarms only: what Windows turns on by itself while something is full screen (Do Not Disturb
/// the user turns on, or schedules, lets priority notifications through instead).
static ALARMS_ONLY: AtomicBool = AtomicBool::new(false);
static MODE: OnceLock<ToastNotificationManagerForUser> = OnceLock::new();

/// What the reading thread is asked: a read (by the island), a read as Windows said the list changed, a
/// notification put away, all of them.
pub(super) enum Work {
    Read,
    Changed,
    Remove(u32),
    Clear,
}

/// A read of Windows' list: the notifications, and the logo of each app among them.
struct Read {
    items: Vec<Item>,
    logos: HashMap<String, Arc<Vec<u8>>>,
}

/// The island's window, as a number a thread can carry.
#[derive(Clone, Copy)]
struct Window(usize);

impl Window {
    fn post(self, what: usize, value: isize) {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(self.0 as *mut _)),
                MESSAGE,
                WPARAM(what),
                LPARAM(value),
            );
        }
    }
}

pub struct Service {
    window: Window,
    /// The listener, on the island's thread: to ask for access and to look at it.
    listener: Option<UserNotificationListener>,
    reach: Reach,
    /// The reading thread, once allowed, and its last read waiting for the island.
    work: Option<Sender<Work>>,
    read: Arc<Mutex<Option<Read>>>,
    /// The notifications the summary alert counts, while it shows or waits.
    summed: Vec<u32>,
    /// Windows shares none with this Isle (no identity, or no listener): its own list may be read where it is
    /// kept, if the person turned that on (`direct`, Settings' `notifications_direct`); `wake` rouses that thread.
    turned_away: bool,
    direct: bool,
    wake: Option<Arc<Wake>>,
    dir: PathBuf,
}

impl Service {
    /// Starts it for the island's window `hwnd`, its files in `dir` (beside Settings): with Isle's identity, asks
    /// Windows for the notifications (the question once, if never answered); without, reads Windows' own list
    /// where it is kept if the person turned that on (`direct`), else leaves it offered.
    pub fn start(hwnd: HWND, dir: &Path, direct: bool) -> Self {
        let window = Window(hwnd.0 as usize);
        let mut service = Self {
            window,
            listener: None,
            reach: Reach::Waiting,
            work: None,
            read: Arc::default(),
            summed: Vec::new(),
            turned_away: false,
            direct,
            wake: None,
            dir: dir.to_path_buf(),
        };
        service.reach = match identity::status() {
            Status::NotInstalled | Status::Unsigned | Status::Refused => service.turned_away(),
            Status::Present => match UserNotificationListener::Current() {
                Err(_) => service.turned_away(),
                Ok(listener) => {
                    let reach = match listener.GetAccessStatus() {
                        Ok(UserNotificationListenerAccessStatus::Allowed) => Reach::Reading,
                        Ok(UserNotificationListenerAccessStatus::Denied) => Reach::Denied,
                        Ok(_) => ask(&listener, window),
                        Err(_) => Reach::Unsupported,
                    };
                    service.listener = Some(listener);
                    reach
                }
            },
        };
        if service.reach == Reach::Reading {
            service.begin();
        }
        follow_mode(window);
        // The page learns where it stands once the island's loop runs.
        window.post(REACH, -1);
        service
    }

    /// Reads Windows' list from now on (the thread started the first time), and now.
    fn begin(&mut self) {
        if let Some(work) = &self.work {
            let _ = work.send(Work::Read);
            return;
        }
        let (work, inbox) = channel();
        let again = work.clone();
        let read = self.read.clone();
        let window = self.window;
        let started = std::thread::Builder::new()
            .name("isle-notifications".into())
            .spawn(move || run(window, inbox, again, read));
        if started.is_ok() {
            self.work = Some(work);
        }
    }

    /// Windows shares no notifications with this Isle: its own list read where it is kept, if turned on.
    fn turned_away(&mut self) -> Reach {
        self.turned_away = true;
        crate::panel::notifications_turned_away(true);
        if self.direct && self.begin_direct() {
            Reach::Reading
        } else if self.direct {
            Reach::Unreadable
        } else {
            Reach::Offered
        }
    }

    /// Reads Windows' own list where it is kept from now on (`toasts::follow`, on a thread of its own); whether it
    /// started.
    fn begin_direct(&mut self) -> bool {
        if self.work.is_some() {
            return true;
        }
        let Some(wake) = Wake::new().map(Arc::new) else {
            return false;
        };
        let (work, inbox) = channel();
        let read = self.read.clone();
        let window = self.window;
        let kept = self.dir.join(PUT_AWAY);
        // Windows' own folder beside Isle's (%LOCALAPPDATA%).
        let local = super::paths::local()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let roused = wake.clone();
        let started = std::thread::Builder::new()
            .name("isle-notifications".into())
            .spawn(move || {
                toasts::follow(inbox, roused, local, kept, move |told| match told {
                    Told::Read(items, logos) => {
                        if let Ok(mut slot) = read.lock() {
                            *slot = Some(Read { items, logos });
                        }
                        window.post(READ, 0);
                    }
                    Told::Failed(why) => {
                        window.post(UNREADABLE, isize::from(why == toasts::Failed::Busy));
                    }
                });
            });
        if started.is_ok() {
            self.work = Some(work);
            self.wake = Some(wake);
        }
        started.is_ok()
    }

    /// Settings' switch for reading Windows' own list (`notifications_direct`) is now `on`; whether that changed
    /// anything (it changes nothing for an Isle with its identity, which Windows' listener serves).
    fn set_direct(&mut self, on: bool) -> bool {
        if self.direct == on {
            return false;
        }
        self.direct = on;
        if !self.turned_away {
            return false;
        }
        if on {
            self.reach = if self.begin_direct() {
                Reach::Reading
            } else {
                Reach::Unreadable
            };
        } else {
            // Its thread ends as its inbox goes.
            self.work = None;
            if let Some(wake) = self.wake.take() {
                wake.set();
            }
            if let Ok(mut read) = self.read.lock() {
                *read = None;
            }
            self.reach = Reach::Offered;
        }
        true
    }

    /// Access looked at again (the person may have changed it in Windows' settings); the reach now.
    fn recheck(&mut self) -> Reach {
        let Some(listener) = &self.listener else {
            return self.reach;
        };
        let status = listener.GetAccessStatus().ok();
        self.reach = match status {
            Some(UserNotificationListenerAccessStatus::Allowed) => {
                if self.reach != Reach::Reading {
                    self.reach = Reach::Reading;
                    self.begin();
                }
                Reach::Reading
            }
            Some(UserNotificationListenerAccessStatus::Denied) => Reach::Denied,
            // Still asking: the answer comes as a message.
            Some(_) if self.reach == Reach::Waiting => Reach::Waiting,
            Some(_) => Reach::Unspecified,
            None => self.reach,
        };
        self.reach
    }

    fn tell(&self, work: Work) {
        if let Some(sender) = &self.work {
            let _ = sender.send(work);
        }
        if let Some(wake) = &self.wake {
            wake.set();
        }
    }
}

/// Asks Windows (it may ask the person) whether Isle may read the notifications, from the island's thread as it
/// must be; the answer comes as a message. Waiting meanwhile.
fn ask(listener: &UserNotificationListener, window: Window) -> Reach {
    let asked = listener.RequestAccessAsync().and_then(|operation| {
        operation.when(move |answer| {
            let answer = answer.map(|status| status.0 as isize).unwrap_or(0);
            window.post(REACH, answer);
        })
    });
    match asked {
        Ok(()) => Reach::Waiting,
        Err(_) => Reach::Unspecified,
    }
}

impl App {
    /// A click on its page.
    pub(super) fn notifications_ask(&mut self, ask: Ask) {
        match ask {
            Ask::Open(id) => match self.notification_opens(id) {
                Some(target) => {
                    open_link(&target);
                    self.notifications_remove(id);
                    // Opened: the island closes, as GNOME's does (`request-close`).
                    self.island
                        .go(&self.graphics, State::Closed, &self.settings);
                    self.follow_ticks();
                }
                // No app Windows can name: put away, as a click in Windows' own list does, the island staying.
                None => self.notifications_remove(id),
            },
            Ask::Button(id, index) => {
                let link = self
                    .island
                    .notifications
                    .list
                    .get_mut()
                    .get(id)
                    .and_then(|item| item.buttons.get(index))
                    .map(|button| button.link.clone());
                let Some(link) = link else {
                    return;
                };
                let alerted = self.island.state == State::Alert;
                // Pressed, the notification is done with, as Windows' own goes once its button is.
                self.notifications_remove(id);
                if !link.is_empty() {
                    open_link(&link);
                    if !alerted {
                        self.island
                            .go(&self.graphics, State::Closed, &self.settings);
                        self.follow_ticks();
                    }
                }
            }
            Ask::TurnOn => {
                let next = crate::settings::Settings {
                    notifications_direct: true,
                    ..self.settings.clone()
                };
                self.adopt(next);
            }
            Ask::Dismiss(id) => self.notifications_remove(id),
            Ask::Clear => {
                self.notifications.tell(Work::Clear);
                self.island.notifications.list.get_mut().clear();
                self.island.changed(&self.graphics, &self.settings);
                self.notifications_withdrawn();
            }
            // Windows' own: only Windows switches it, in its settings; the island closes as Isle hands over.
            Ask::WindowsDoNotDisturb => {
                open_link("ms-settings:notifications");
                self.island
                    .go(&self.graphics, State::Closed, &self.settings);
                self.follow_ticks();
            }
            Ask::DoNotDisturb => {
                let next = crate::settings::Settings {
                    notifications_muted: !self.settings.notifications_muted,
                    ..self.settings.clone()
                };
                self.adopt(next);
                self.island.changed(&self.graphics, &self.settings);
            }
            Ask::Privacy => {
                open_link("ms-settings:privacy-notifications");
                self.island
                    .go(&self.graphics, State::Closed, &self.settings);
                self.follow_ticks();
            }
        }
    }

    /// Its MESSAGE came.
    pub(super) fn notifications_message(&mut self, wparam: WPARAM, lparam: LPARAM) {
        match wparam.0 {
            READ => {
                // Read where Windows keeps it, after a time it could not be: it can again.
                if self.notifications.wake.is_some() {
                    self.notifications.reach = Reach::Reading;
                }
                self.notifications_read();
            }
            REACH => {
                if lparam.0 >= 0 {
                    // Windows' answer to the question: allowed, they are read from now on.
                    if lparam.0 == UserNotificationListenerAccessStatus::Allowed.0 as isize {
                        self.notifications.reach = Reach::Reading;
                        self.notifications.begin();
                    } else {
                        self.notifications.reach = Reach::Unspecified;
                    }
                }
                self.notifications_check();
            }
            MODE_CHANGED => self.notifications_check(),
            UNREADABLE if self.notifications.turned_away && self.notifications.direct => {
                self.notifications.reach = if lparam.0 == 1 {
                    Reach::Held
                } else {
                    Reach::Unreadable
                };
                *self.island.notifications.list.get_mut() = notifications::List::default();
                self.notifications_withdrawn();
                self.notifications_check();
                self.island.changed(&self.graphics, &self.settings);
            }
            _ => {}
        }
    }

    /// One of its TIMERS fired: while the island is open, access looked at again.
    pub(super) fn notifications_timer(&mut self, id: usize) {
        if id != WATCH_TIMER {
            return;
        }
        if self.island.state != State::Open {
            unsafe {
                let _ = KillTimer(Some(self.island.hwnd), WATCH_TIMER);
            }
            return;
        }
        self.notifications_check();
    }

    /// Settings changed: reading Windows' own list turned on or off (`notifications_direct`). Off, the list is
    /// let go of, and its alerts with it; on again, what is there then came before Isle looked.
    pub(super) fn notifications_settings(&mut self) {
        self.capture_settings();
        if !self
            .notifications
            .set_direct(self.settings.notifications_direct)
        {
            return;
        }
        *self.island.notifications.list.get_mut() = notifications::List::default();
        self.island.notifications.set_logos(HashMap::new());
        self.notifications_withdrawn();
        self.island.notifications.reach = self.notifications.reach;
        self.island.changed(&self.graphics, &self.settings);
    }

    /// The island opened: Do Not Disturb and access as they are now, and looked at while it stays open.
    pub(super) fn notifications_opened(&mut self) {
        // Read where Windows keeps it: once more now, so one past its time since is gone from the page.
        if self.notifications.wake.is_some() {
            self.notifications.tell(Work::Read);
        }
        self.notifications_check();
        unsafe {
            SetTimer(Some(self.island.hwnd), WATCH_TIMER, WATCH_MS, None);
        }
    }

    /// A click on the alert on show: a notification's opens what it says to open, else its app, as GNOME's banner
    /// did; whether it was one. One whose app Windows doesn't name opens the page instead, as the summary does.
    pub(super) fn notifications_alert_clicked(&mut self) -> bool {
        let Some(id) = self
            .island
            .alerts
            .shown
            .as_ref()
            .filter(|alert| alert.key == KEY)
            .and_then(|alert| alert.id.parse::<u32>().ok())
        else {
            return false;
        };
        let Some(target) = self.notification_opens(id) else {
            return false;
        };
        open_link(&target);
        self.notifications_remove(id);
        if self.island.state == State::Alert {
            self.alert_done();
        }
        true
    }

    /// What a click on notification `id` opens: the link it names itself, else its app (its id in Windows' apps
    /// folder), when Windows names one.
    fn notification_opens(&mut self, id: u32) -> Option<String> {
        let item = self.island.notifications.list.get_mut().get(id)?;
        if !item.link.is_empty() {
            return Some(item.link.clone());
        }
        (!item.app.is_empty()).then(|| format!("shell:AppsFolder\\{}", item.app))
    }

    /// Puts notification `id` away: from Windows' list, the page, and its alert.
    fn notifications_remove(&mut self, id: u32) {
        self.notifications.tell(Work::Remove(id));
        if self.island.notifications.list.get_mut().remove(id) {
            self.island.changed(&self.graphics, &self.settings);
        }
        self.notifications_withdrawn();
    }

    /// The alerts of notifications no longer in the list go, on show or waiting (alerts.js's `onWithdrawn`); the
    /// summary counts only those still there, and goes with the last.
    fn notifications_withdrawn(&mut self) {
        let list = self.island.notifications.list.get_mut();
        let gone: Vec<String> = self
            .island
            .alerts
            .of(KEY)
            .filter(|alert| {
                alert
                    .id
                    .parse::<u32>()
                    .ok()
                    .is_none_or(|id| list.get(id).is_none())
            })
            .map(|alert| alert.id.clone())
            .collect();
        let before = self.notifications.summed.len();
        self.notifications
            .summed
            .retain(|id| list.get(*id).is_some());
        let summed = self.notifications.summed.len();
        for id in gone {
            self.notifications_unalert(KEY, &id);
        }
        let shown = self
            .island
            .alerts
            .shown
            .as_ref()
            .is_some_and(|alert| alert.key == SUMMARY);
        if self.island.alerts.of(SUMMARY).next().is_none() {
            self.notifications.summed.clear();
        } else if summed == 0 {
            self.notifications_unalert(SUMMARY, "");
        } else if summed != before && !shown {
            // Waiting: its count as it is now (one on show keeps its words for its moment).
            self.post(summary_alert(summed));
        }
    }

    /// Takes `key`'s alert `id` away; the one on show gives way to the next, or the island closes.
    fn notifications_unalert(&mut self, key: &'static str, id: &str) {
        if self.island.alerts.remove(key, id) && self.island.state == State::Alert {
            self.alert_done();
        }
    }

    /// Do Not Disturb and access as they are now, shown if they changed.
    fn notifications_check(&mut self) {
        let reach = self.notifications.recheck();
        let dnd = do_not_disturb();
        let page = &mut self.island.notifications;
        if page.reach != reach || page.dnd != dnd {
            page.reach = reach;
            page.dnd = dnd;
            self.island.changed(&self.graphics, &self.settings);
        }
    }

    /// A new read of Windows' list: the page shows it, and those new since the last show as alerts.
    fn notifications_read(&mut self) {
        let Some(read) = self
            .notifications
            .read
            .lock()
            .ok()
            .and_then(|mut r| r.take())
        else {
            return;
        };
        // Windows' Do Not Disturb, or Isle's own (the page's bell).
        let dnd = self.windows_holds() || self.settings.notifications_muted;
        // A focus session with Do Not Disturb while focusing on (`focus-dnd`): as under Do Not Disturb, they wait.
        let quiet = self.quiet();
        let windows_banners = self.settings.windows_banners;
        // Open (or the assistant open), the page shows them; hidden behind something full screen, only if Settings
        // brings alerts out over it (`alerts-over-fullscreen`).
        let can_show = !matches!(self.island.state, State::Open | State::Voice)
            && (!self.island.hidden || self.settings.alerts_over_fullscreen);
        let on_page = self.island.showing() == Some(Kind::Notifications);
        // As the service stands: access taken back since, Windows' list reads empty.
        let reach = self.notifications.recheck();
        let page = &mut self.island.notifications;
        page.dnd = do_not_disturb();
        page.muted = self.settings.notifications_muted;
        page.reach = reach;
        page.set_logos(read.logos);
        let list = page.list.get_mut();
        let arrived = list.update(read.items);
        if on_page {
            // On screen: seen at once, the tab's dot never lit.
            list.see_all();
        }
        let mut fresh = Vec::new();
        for item in arrived {
            // Under Do Not Disturb they wait unseen, in the list; but one that must not be missed.
            if on_page || ((dnd || quiet) && !item.urgent) {
                continue;
            }
            if windows_banners {
                // Windows showed its own banner: seen there, as GNOME's are once its banner shows.
                list.see(item.id);
            } else if can_show {
                fresh.push(item);
            }
        }
        self.island.changed(&self.graphics, &self.settings);
        self.notifications_withdrawn();
        for item in fresh {
            self.notifications_alert(item);
        }
    }

    /// Notification `item`'s alert: shown now, or waiting its turn; past MOST_WAITING waiting (and with the page
    /// there to read them on), those waiting come as one, each left unread in the list (controller.js's `_enqueue`).
    fn notifications_alert(&mut self, item: Item) {
        let alerts = &self.island.alerts;
        let shown_key = alerts.shown.as_ref().map(|alert| alert.key);
        let waiting: Vec<u32> = alerts
            .of(KEY)
            .skip(usize::from(shown_key == Some(KEY)))
            .filter_map(|alert| alert.id.parse().ok())
            .collect();
        let summary_waiting = alerts.of(SUMMARY).count() > usize::from(shown_key == Some(SUMMARY));
        let listed = !self
            .settings
            .hidden_pages
            .iter()
            .any(|page| page == "notifications");
        if shown_key.is_some() && listed && (summary_waiting || waiting.len() + 1 > MOST_WAITING) {
            for id in &waiting {
                self.island.alerts.remove(KEY, &id.to_string());
            }
            let summed = &mut self.notifications.summed;
            for id in waiting.into_iter().chain([item.id]) {
                if !summed.contains(&id) {
                    summed.push(id);
                }
            }
            let count = summed.len();
            self.post(summary_alert(count));
            return;
        }
        let page = &mut self.island.notifications;
        page.list.get_mut().see(item.id);
        let lead = if page.has_logo(&item.logo) {
            Lead::App(item.logo.clone())
        } else {
            Lead::Icon("isle-info-symbolic")
        };
        // Its own buttons: one beside its words; two or three under them, the one to press marked (alerts.js's
        // `notification`).
        let press = |index: usize| Action::Notifications(Ask::Button(item.id, index));
        let beside = match item.buttons.as_slice() {
            [one] => word(&one.label).map(|label| (label, press(0))),
            _ => None,
        };
        let decision = (beside.is_none() && !item.buttons.is_empty()).then(|| {
            let main = notifications::main_button(&item.buttons);
            Box::new(Decision {
                buttons: item
                    .buttons
                    .iter()
                    .enumerate()
                    .map(|(index, button)| Button {
                        primary: Some(index) == main,
                        ..Button::new(&button.label, press(index))
                    })
                    .collect(),
                ..Decision::default()
            })
        });
        self.post(Alert {
            key: KEY,
            id: item.id.to_string(),
            lead,
            title: item.title,
            subtitle: item.body,
            // One that must not be missed stands out in red, and stays.
            tone: item.urgent.then_some(crate::look::RED),
            millis: if item.urgent { URGENT_MS } else { ALERT_MS },
            action: beside,
            decision,
            page: Some(Kind::Notifications),
            ..Default::default()
        });
    }
}

/// `label` for an alert's one button, whose word lives as long as Isle (as its own alerts' are written into it):
/// each word kept once, and only the first few dozen apps use; past that none, and the button goes under the words
/// with its own.
fn word(label: &str) -> Option<&'static str> {
    const MOST: usize = 48;
    static WORDS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut words = WORDS.lock().ok()?;
    if let Some(known) = words.iter().find(|known| **known == label) {
        return Some(known);
    }
    if words.len() >= MOST || label.len() > 64 {
        return None;
    }
    let kept: &'static str = Box::leak(label.to_owned().into_boxed_str());
    words.push(kept);
    Some(kept)
}

/// Several notifications that came while another alert showed, as one (alerts.js's `notificationsSummary`).
fn summary_alert(count: usize) -> Alert {
    Alert {
        key: SUMMARY,
        lead: Lead::Icon("isle-bell"),
        motion: Some(crate::motion::IconMotion::Bounce),
        title: if count == 1 {
            "1 new notification".to_owned()
        } else {
            format!("{count} new notifications")
        },
        subtitle: if count == 1 {
            "Open the island to read it"
        } else {
            "Open the island to read them"
        }
        .to_owned(),
        millis: ALERT_MS,
        page: Some(Kind::Notifications),
        ..Default::default()
    }
}

/// Opens `link` (a settings page, an app) as Windows does, saying nothing if it can't.
pub(super) fn open_link(link: &str) {
    let link = HSTRING::from(link);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(link.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        let _ = ShellExecuteExW(&mut info);
    }
}

/// Whether Windows' Do Not Disturb is on, as Windows last said (off where it can't say).
pub(super) fn do_not_disturb() -> bool {
    QUIET.load(Ordering::Relaxed)
}

/// Whether Windows holds banners back as alarms only (see ALARMS_ONLY).
pub(super) fn alarms_only() -> bool {
    ALARMS_ONLY.load(Ordering::Relaxed)
}

/// Reads Windows' notifications' mode: whether it holds banners back (Do Not Disturb's priority only, or alarms
/// only), and whether as alarms only.
fn read_mode() {
    let mode = ToastNotificationManager::GetDefault()
        .and_then(|manager| manager.NotificationMode())
        .unwrap_or(ToastNotificationMode::Unrestricted);
    QUIET.store(
        mode != ToastNotificationMode::Unrestricted,
        Ordering::Relaxed,
    );
    ALARMS_ONLY.store(mode == ToastNotificationMode::AlarmsOnly, Ordering::Relaxed);
}

/// Follows Windows' Do Not Disturb from a short thread of its own (asking Windows may wait on another process, never
/// on the island's thread): read once, then Windows' word of each change, which tells the island's window.
fn follow_mode(window: Window) {
    let _ = std::thread::Builder::new()
        .name("isle-do-not-disturb".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                return;
            }
            let Ok(manager) = ToastNotificationManager::GetDefault() else {
                return;
            };
            read_mode();
            let changed = manager.NotificationModeChanged(&TypedEventHandler::new(move |_, _| {
                read_mode();
                window.post(MODE_CHANGED, 0);
                Ok(())
            }));
            // Kept, its word of changes with it, for as long as Isle runs.
            if changed.is_ok() {
                let _ = MODE.set(manager);
            }
            window.post(MODE_CHANGED, 0);
        });
}

/// The reading thread: reads Windows' list when asked or told it changed, and puts away what the island asks.
/// Windows' word of changes may never come to a desktop app, though it takes the handler: until it has come once,
/// the list is looked at every CHECK; a look finding a change it didn't tell of means it won't, and from then on the
/// list is looked at every POLL, as where it refuses the handler.
fn run(window: Window, inbox: Receiver<Work>, again: Sender<Work>, read: Arc<Mutex<Option<Read>>>) {
    unsafe {
        if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
            return;
        }
    }
    let Ok(listener) = UserNotificationListener::Current() else {
        return;
    };
    let mut told = listener
        .NotificationChanged(&TypedEventHandler::new(move |_, _| {
            let _ = again.send(Work::Changed);
            Ok(())
        }))
        .is_ok();
    let mut heard = false;
    // Each notification as read (they don't change; one that won't read, as none), and each app's logo.
    let mut known: HashMap<u32, Option<Item>> = HashMap::new();
    let mut logos: HashMap<String, Option<Arc<Vec<u8>>>> = HashMap::new();
    let mut last: Option<Vec<Item>> = None;
    let mut next = Some(Work::Read);
    loop {
        let (work, looked) = match next.take() {
            Some(work) => (work, false),
            None => {
                let allowed = listener.GetAccessStatus().ok()
                    == Some(UserNotificationListenerAccessStatus::Allowed);
                let wait = match (allowed, told, heard) {
                    (false, ..) | (true, true, true) => None,
                    (true, true, false) => Some(CHECK),
                    (true, false, _) => Some(POLL),
                };
                match wait {
                    None => match inbox.recv() {
                        Ok(work) => (work, false),
                        Err(_) => return,
                    },
                    Some(wait) => match inbox.recv_timeout(wait) {
                        Ok(work) => (work, false),
                        Err(RecvTimeoutError::Timeout) => (Work::Read, true),
                        Err(RecvTimeoutError::Disconnected) => return,
                    },
                }
            }
        };
        match work {
            Work::Read | Work::Changed => {
                heard |= matches!(work, Work::Changed);
                // Several changes at once: one read for them all.
                while let Ok(more) = inbox.try_recv() {
                    match more {
                        Work::Read => {}
                        Work::Changed => heard = true,
                        other => {
                            next = Some(other);
                            break;
                        }
                    }
                }
                let Some(items) = read_all(&listener, &mut known, &mut logos) else {
                    continue;
                };
                if last.as_ref() == Some(&items) {
                    continue;
                }
                if looked && told && !heard && last.is_some() {
                    told = false;
                }
                last = Some(items.clone());
                let present: HashMap<String, Arc<Vec<u8>>> = logos
                    .iter()
                    .filter_map(|(app, logo)| Some((app.clone(), logo.clone()?)))
                    .collect();
                if let Ok(mut slot) = read.lock() {
                    *slot = Some(Read {
                        items,
                        logos: present,
                    });
                }
                window.post(READ, 0);
            }
            Work::Remove(id) => {
                let _ = listener.RemoveNotification(id);
            }
            Work::Clear => {
                let _ = listener.ClearNotifications();
            }
        }
    }
}

/// Windows' toasts as they are now, each read once; the logos of the apps among them (each app's read once).
fn read_all(
    listener: &UserNotificationListener,
    known: &mut HashMap<u32, Option<Item>>,
    logos: &mut HashMap<String, Option<Arc<Vec<u8>>>>,
) -> Option<Vec<Item>> {
    let found = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .ok()?
        .join()
        .ok()?;
    let mut items = Vec::new();
    let mut present = HashSet::new();
    for notification in &found {
        let Ok(id) = notification.Id() else {
            continue;
        };
        present.insert(id);
        // One that won't read is left out (and not read again); the others still show.
        let item = known
            .entry(id)
            .or_insert_with(|| read_one(&notification, id, logos));
        if let Some(item) = item {
            items.push(item.clone());
        }
    }
    known.retain(|id, _| present.contains(id));
    let apps: HashSet<&str> = items.iter().map(|item| item.app.as_str()).collect();
    logos.retain(|app, _| apps.contains(app.as_str()));
    Some(items)
}

fn read_one(
    notification: &UserNotification,
    id: u32,
    logos: &mut HashMap<String, Option<Arc<Vec<u8>>>>,
) -> Option<Item> {
    let info = notification.AppInfo().ok();
    let app = info
        .as_ref()
        .and_then(|i| i.AppUserModelId().ok())
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let display = info.as_ref().and_then(|i| i.DisplayInfo().ok());
    let app_name = display
        .as_ref()
        .and_then(|d| d.DisplayName().ok())
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let texts: Vec<String> = notification
        .Notification()
        .ok()
        .and_then(|n| n.Visual().ok())
        .and_then(|visual| {
            let generic = KnownNotificationBindings::ToastGeneric().ok()?;
            visual.GetBinding(&generic).ok()
        })
        .and_then(|binding| binding.GetTextElements().ok())
        .map(|elements| {
            elements
                .into_iter()
                .filter_map(|text| text.Text().ok())
                .map(|text| text.to_string_lossy())
                .collect()
        })
        .unwrap_or_default();
    let (title, body) = notifications::texts(&texts, &app_name);
    if title.is_empty() && body.is_empty() {
        return None;
    }
    let universal = notification.CreationTime().map(|t| t.universal_time).ok()?;
    let (weekday, day, month) = local_day(universal);
    if !app.is_empty() && !logos.contains_key(&app) {
        // A desktop program's notifications carry no logo: its icon as the Start menu shows it, as Windows' own
        // notification centre does.
        let logo = display
            .as_ref()
            .and_then(read_logo)
            .or_else(|| start_menu_logo(&app));
        logos.insert(app.clone(), logo);
    }
    Some(Item {
        id,
        app: app.clone(),
        app_name,
        title,
        body,
        at_ms: notifications::unix_ms(universal),
        weekday,
        day,
        month,
        // The listener gives a notification's words and no more: no picture, link or buttons of its own, nor how
        // urgent it is.
        logo: app.clone(),
        ..Item::default()
    })
}

/// An app's logo, as Windows gives it (PNG), at LOGO pixels or the nearest it has.
fn read_logo(display: &windows::ApplicationModel::AppDisplayInfo) -> Option<Arc<Vec<u8>>> {
    let reference = display
        .GetLogo(Size {
            Width: LOGO,
            Height: LOGO,
        })
        .ok()?;
    let stream = reference.OpenReadAsync().ok()?.join().ok()?;
    let size = stream
        .Size()
        .ok()
        .filter(|&size| size > 0 && size <= MOST_LOGO)?;
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let loaded = reader.LoadAsync(size as u32).ok()?;
    let operation: windows_future::IAsyncOperation<u32> =
        windows::core::Interface::cast(&loaded).ok()?;
    operation.join().ok()?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    Some(Arc::new(bytes))
}

/// `app`'s icon as the Start menu shows it, LOGO pixels square, as PNG (how a logo is kept): for a desktop program,
/// whose notifications give none.
pub(super) fn start_menu_logo(app: &str) -> Option<Arc<Vec<u8>>> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{DeleteObject, HPALETTE};
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
        IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
        WICBitmapPaletteTypeMedianCut, WICBitmapUsePremultipliedAlpha,
    };
    use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, CoCreateInstance, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET,
    };
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY,
    };
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{app}")), None)
                .ok()?;
        let side = LOGO as i32;
        let bitmap = factory
            .GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY)
            .ok()?;
        let png = (|| -> windows::core::Result<Vec<u8>> {
            let imaging: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let source = imaging.CreateBitmapFromHBITMAP(
                bitmap,
                HPALETTE::default(),
                WICBitmapUsePremultipliedAlpha,
            )?;
            // PNG keeps straight alpha.
            let straight = imaging.CreateFormatConverter()?;
            straight.Initialize(
                &source,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )?;
            let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
            let encoder = imaging.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
            let frame = frame.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
            frame.Initialize(None)?;
            frame.WriteSource(&straight, std::ptr::null())?;
            frame.Commit()?;
            encoder.Commit()?;
            let mut stat = STATSTG::default();
            stream.Stat(&mut stat, STATFLAG_NONAME)?;
            let size = usize::try_from(stat.cbSize)
                .unwrap_or(0)
                .min(MOST_LOGO as usize);
            stream.Seek(0, STREAM_SEEK_SET, None)?;
            let mut bytes = vec![0u8; size];
            let mut read = 0u32;
            stream
                .Read(bytes.as_mut_ptr().cast(), size as u32, Some(&mut read))
                .ok()?;
            bytes.truncate(read as usize);
            Ok(bytes)
        })();
        let _ = DeleteObject(bitmap.into());
        png.ok().filter(|bytes| !bytes.is_empty()).map(Arc::new)
    }
}

/// The day WinRT's time `universal` was where Isle is: its weekday (0 Sunday), day and month.
fn local_day(universal: i64) -> (u32, u32, u32) {
    let time = FILETIME {
        dwLowDateTime: universal as u32,
        dwHighDateTime: (universal >> 32) as u32,
    };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        if FileTimeToSystemTime(&time, &mut utc).is_err()
            || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err()
        {
            local = utc;
        }
    }
    (
        u32::from(local.wDayOfWeek),
        u32::from(local.wDay),
        u32::from(local.wMonth),
    )
}
