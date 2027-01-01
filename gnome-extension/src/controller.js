// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';
import System from 'system';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as MessageTray from 'resource:///org/gnome/shell/ui/messageTray.js';

import {namesProject} from './actionRules.js';
import * as Alerts from './alerts.js';
import {AlertSwipe} from './alertSwipe.js';
import {AppUsage} from './appUsage.js';
import {BarPins} from './barPins.js';
import {BarView, HANDLE_HEIGHT} from './barView.js';
import {paletteFor} from './bot.js';
import {ClipboardHistory} from './clipboard.js';
import {CompactView} from './compact.js';
import {HAS_ACCENT, cssLength, displayScale, grabsKeyboard, inhibitScanout, isWayland, onUiScale, px, uiScale} from './compat.js';
import {Daemon} from './daemon.js';
import {BOTTOM_PADDING, ExpandedView, PAGE_HEIGHT} from './expanded.js';
import {canHost, edgeHold, hostMode, iconSide, openTarget, restBeforeOpening} from './hostRules.js';
import {Island} from './island.js';
import {BarItems} from './barItems.js';
import {EdgeReveal, hidePanel} from './standalone.js';
import {QuickSettingsLink} from './quickSettings.js';
import {MirrorIsland} from './mirror.js';
import {paced} from './motion.js';
import {AudioOutputs} from './audio.js';
import {CallMonitor} from './call.js';
import {FocusMode} from './focusMode.js';
import * as Format from './format.js';
import {refreshClocks} from './wallClock.js';
import {NotificationCenter, appIcon, holdBanners} from './notifications.js';
import {PrivacyMonitor} from './privacy.js';
import {PeekView} from './peek.js';
import {pageOrder} from './pageOrder.js';
import {PanelHost, barInPlace} from './panelHost.js';
import * as Playback from './playback.js';
import {OtherBars} from './otherBars.js';
import {KeyboardWatcher, OsdHook, REACH_PX, TopBar, windowAtTop} from './shell.js';
import {ShelfHelper} from './shelfHelper.js';
import {isShelfCopy, saveToDownloads, showInFiles} from './downloads.js';
import {AppsPage} from './pages/apps.js';
import {CallPage} from './pages/call.js';
import {CalendarPage} from './pages/calendar.js';
import {DevicesPage} from './pages/devices.js';
import {HomePage} from './pages/home.js';
import {MediaPage} from './pages/media.js';
import {NotificationsPage} from './pages/notifications.js';
import {ShelfPage} from './pages/shelf.js';
import {TasksPage} from './pages/tasks.js';
import {TimerPage} from './pages/timer.js';
import {UsagePage} from './pages/usage.js';
import {SystemPage} from './pages/system.js';
import {ReminderWatcher} from './reminders.js';
import * as Theme from './theme.js';
import {BmsFollow} from './bmsFollow.js';
import {Dock} from './dock.js';
import {OverviewBlur} from './overviewBlur.js';
import {setCoversShown} from './widgets.js';
import {GREETING, InstalledApps, UNDO_MS, VoiceView, stopUnit, actionTypes, aiSettings, openSetUp, openSignIn, runActions, signInHint, stopPending, voiceContext} from './voice.js';
import {autoHide, fullscreenTakes, revealBand} from './visibilityRules.js';
import {TextWriter} from './writer.js';

/** While the pointer rests before the island opens (Settings: hover-delay), it moves at most this far (CSS px). */
const REST_DISTANCE_PX = 10;
/** How long the pointer stays on the small tab before it opens the island (a pointer passing by doesn't). */
const TAB_REST_MS = 100;
/** The views and pages are laid out ahead this long after starting, a step at a time (see `_warmUp`). */
const WARM_START_MS = 3000;
const WARM_STEP_MS = 60;
const IDLE_GC_MS = 4000;
// A ring alert's parts, the alert views' warm-up (see `_warmUp`).
const WARM_ALERT = {key: 'warm', title: '\u2007'.repeat(8), subtitle: '\u2007'.repeat(4), icon: 'isle-bolt', ring: 0,
    value: '\u2007'.repeat(3), tone: 'neutral'};
/** And again this long after the island closes, or a page changes out of sight, while it stays closed... */
const WARM_AFTER_CLOSE_MS = 1500;
/** The capture button's screenshot waits this long for the island to have closed and its view to have faded. */
const CAPTURE_WAIT_MS = 450;
/** Then a frame at a time, no more than this many, for it to be all but at rest. */
const CAPTURE_TRIES = 60;
/** How long a permission notice waits for the island's own ask for it, which may come a moment later. */
const ASK_SETTLE_MS = 1500;
/** An ask this recent for the session covers its permission notice. */
const ASKED_RECENTLY_MS = 60000;
/** ...but for changes, at most this often: a notification updating every second (a download) costs little. */
const WARM_GAP_MS = 10000;
/** Outside an island that shrank under it, the pointer is checked this often, and left this long. */
const MOVE_CHECK_MS = 250;
const STILL_OUTSIDE_MS = 30000;
/** Grace period before closing when the pointer leaves. */
const COLLAPSE_DELAY_MS = 300;
/** The lyrics pinned open wait this long with no song (between one and the next) before they close and unpin. */
const PINNED_GAP_MS = 5000;
/** An alert the pointer rested on stays this long once it leaves, to finish reading. */
const ALERT_LEAVE_MS = 1500;
/** Touchpad travel over an alert that puts it away (up) or opens the island (down); a wheel's click is one. */
const ALERT_SWIPE = 1.5;
/** A pause this long between scroll events starts a new swipe. */
const SWIPE_GAP_MS = 180;
/** A page picked by hand is kept for this long before smart defaults resume. */
const PAGE_MEMORY_MS = 5 * 60 * 1000;
/** An alert's width is checked again this soon after it shows. */
const ALERT_FIT_DELAY_MS = 60;
/** Which switch in Settings each kind of system event answers to. */
const SYSTEM_ALERTS = {power: 'power', battery_low: 'power', battery_full: 'power', network: 'network', bluetooth: 'bluetooth',
    bluetooth_low: 'bluetooth-battery'};
/** The system events that come through Do Not Disturb: a low battery, the laptop's or a device's. */
const URGENT_SYSTEM_ALERTS = ['battery_low', 'bluetooth_low'];
/** The open island's header on a display without the top bar. */
const HEADER_WITHOUT_BAR = 32;
/** GNOME's bar in the island (Settings → Top bar in the island): its room at each side (CSS px), and the corners of the
 * island showing it alone. */
const STRIP_PADDING = 12;
const STRIP_RADIUS = 20;
/** The closed island's pinned icons take at most this share of the display at each side of the clock. */
const PINS_SHARE = 0.2;
/** With the bar in the island: how near its top edge (CSS px) the pointer brings the bar, and how long after the pointer
 * left the bar downwards the header is back. */
const EDGE_PX = 3;
/** The volume a notch of the wheel over the island turns. */
const WHEEL_VOLUME = 0.05;
/** A level shown by the wheel keeps the closed island from opening under the pointer this long (the alert's time). */
const WHEEL_REST_MS = 1700;
/** A menu asked for with the strip away opens this long after the strip starts to show. */
const STRIP_MENU_MS = 140;
/** A window's animation (minimizing, say) is over by then, so whether it covers the display is checked again. */
const SCANOUT_SETTLE_MS = 400;
/** Auto-hidden on a display without the top bar, its top this many px (CSS) still brings it back. */
const REVEAL_EDGE_PX = 2;
/** Pushed up against the top edge over a full-screen app, the island shows this long for the pointer to come onto it. */
const PUSH_HOLD_MS = 1000;
/** isled may be away this long (restarting after an update) before the island does anything about it. */
const SERVICE_GRACE_MS = 5000;
/** Opened from the keyboard without getting it, the island closes this soon unless the pointer is on it. */
const KEYBOARD_LESS_CLOSE_MS = 4000;
/** Notifications waiting to be shown past this many come as one summary. */
const MAX_QUEUED_NOTIFICATIONS = 3;
/** Without input for this long, the user is away and animations rest; sooner on battery. */
/** How far down the display Home's rows of cards may reach (see `_syncNotificationsRoom`). */
const HOME_SHARE = 0.75;
const IDLE_MS = 60 * 1000;
const IDLE_ON_BATTERY_MS = 15 * 1000;

// Corner and shoulder ("ear") radii per presentation, in CSS pixels (see `px`); the shoulders grow with the island.
// The compact island hangs 30 px by default, with a 16 px corner and a 10 px shoulder.
const COMPACT_RADIUS = 16;
const COMPACT_SHOULDER = 10;
// Inside the top bar the closed island is a small notch. Its shoulders only show on a bar that is
// not black, where it hangs from the screen's top edge.
const IN_BAR_RADIUS = 10;
const IN_BAR_SHOULDER = 7;
// A pill's alert floats: a capsule, its corners the badge's radius plus the room round it (see PADDING in peek.js).
const PEEK_RADIUS = 28;
// Hung from the top (the notch), its corners are these however tall it is (one that asks, an answer on three lines):
// it reads as the notch grown, crisp as the closed and the open island, never an oval (Isle for Windows' ALERT_RADIUS).
const PEEK_NOTCH_RADIUS = 18;
// Off a black bar the voice view has no bar to fill, so it starts this far below
// the screen's top instead of below the bar.
const PEEK_TOP_GLASS = 6;
const PEEK_SHOULDER = 13;
const EXPANDED_RADIUS = 32;
const EXPANDED_SHOULDER = 22;
/** Logical px the open island (shoulders included) keeps from the top bar's own items each side. */
const PANEL_CLEAR = 8;
const VOICE_RADIUS = 26;
// The pill (Settings → Shape) floats with room above it: centred in the top bar, 2 px above and below (the bar keeps
// the notch's 32 px, so windows start where they do with a notch); just below a bar it hangs under.
const PILL_IN_BAR_GAP = 2;
const PILL_OPEN_GAP = 8;
const PILL_BELOW_BAR_GAP = 6;
const PILL_EDGE_GAP = 8;
const PILL_HEIGHT = 32;
/** Settings → Size on Large: the closed island this much taller below the bar (a pill and a notch alike), and its
 * corners this much rounder. Inside the bar, the bar itself is taller (see stylesheet.css). */
const LARGE_TALLER = 4;
const LARGE_ROUNDER = 1;
/** Open, a pill's tabs sit this much lower in it (CSS px): 11 px from its edge, clear of its 32 px corners, as the
 * notch's sit in the bar; its pages keep their 20 px to the sides and the bottom. */
const PILL_HEADER_TOP = 8;

/** The pages a shortcut of their own may open from anywhere (Settings → Shortcuts; `shortcut-<page>`, none set at
 * first: the usual ones are GNOME's). As prefs.js lists them. */
const SHORTCUT_PAGES = ['music', 'notifications', 'focus', 'reminders', 'shelf', 'calendar', 'apps', 'devices',
    'usage', 'system'];

/** A question back is shown this long before the island listens for the reply. */
const VOICE_LISTEN_AGAIN_MS = 900;
/** It listens by itself at most this many times in a row; a noisy room can't keep it open. */
const VOICE_MAX_AUTO_LISTENS = 2;
/** How long an answer stays: one that did something, one to read (by its length), and an error. */
const VOICE_DONE_MS = 2500;
const VOICE_READ_MS = {base: 3000, perChar: 45, max: 8000};
const VOICE_ERROR_MS = 4000;
/** Once read with the pointer on it, an answer goes this soon after the pointer leaves. */
const VOICE_LEAVE_MS = 1200;
/** Listening shown this long (ms) without isled recording yet, it says "Getting ready…" instead. */
const MIC_WAIT_MS = 400;
/** Closed while listening, a request isled starts on within this long (ms) was the last words' own. */
const CLOSED_LISTENING_MS = 3000;
/** Where in its flow, and how bright, the still glow of an alert that asks is drawn. */
const ALERT_GLOW_TIME = 2.2;
/** A new song's alert waits up to this long (ms) for its cover, which most often follows its title by a moment. */
const TRACK_ART_WAIT_MS = 400;
const ALERT_GLOW_LEVEL = 0.3;
/** A command the AI wants run waits this long (ms) for Run or Deny, as isled does (see agent.rs). */
const APPROVAL_MS = 10 * 60 * 1000;
/** In the conversation, the field comes back this soon (ms) after an answer. */
const CHAT_TYPE_AGAIN_MS = 250;
/** isled's phases while it works on a request: with the island closed, it carries on in the background. */
const VOICE_WORKING = ['transcribing', 'thinking', 'acting'];

// Pages that open by default when they have something to show, best first, unless one was picked
// by hand lately. Notifications count only when some arrived unseen (others were shown as alerts).
const DEFAULT_PAGE_ORDER = ['call', 'notifications', 'music', 'focus'];
/** With Home on, only these come before it as the island opens. */
const URGENT_PAGES = ['call', 'notifications'];
/** The AI agents Isle can hear from (see `Agents1` in the daemon). */
const AGENT_PROVIDERS = ['claude', 'codex'];

/** Whether `alert` waits on screen while no one is there, its time counted once they are back: a reminder,
 * or a notification, as GNOME's banner does. */
function waitsWhileAway(alert) {
    return alert.sticky || alert.kind === 'notification';
}

/** Builds the island a part at a time, then decides what it shows until `destroy`. */
export class Controller {
    /** Starts building on idle; nothing shows until `_buildIsland`. */
    constructor(extension) {
        this._extension = extension;
        this._settings = extension.getSettings();
        this._standalone = this._settings.get_boolean('standalone-island');
        // Before any view shows a time: 24 or 12 hours, or as GNOME's clock (Settings → Appearance → Clock).
        Format.setClockFormat(this._settings.get_string('clock-format'), this._settings.get_boolean('clock-meridiem'),
            this._settings.get_string('clock-seconds'));
        this._daemon = new Daemon();
        // Heard once everything listening is built (see `_connectAll`).
        this._daemon.hold();
        this._timeouts = new Map();
        /** When the island last asked for each agent session (`provider:session`); see `_onAgentEvent`. */
        this._askedAt = new Map();
        /** The AIs whose hook isled is changing now, and whether to ask again after (see `_hookAgent`). */
        this._hooking = new Map();
        /** Why each AI's hook was last refused, said once on the island, and when its config had last changed then
         * (see `_setHooked`, `_hookNewAgents`). */
        this._agentRefusals = new Map();
        this._presentation = 'compact';
        /** Whether auto-hide has faded the closed island away (see `_syncAutoHide`). */
        this._autoHidden = false;
        /** The islands (the island, copies' own) a push against the top edge brought back over a full-screen app, until
         * the pointer comes onto them or PUSH_HOLD_MS passes (see `_onPushed`). */
        this._pushed = new Set();
        /** Whether `_warmUp` shows the open island's view out of sight. */
        this._warmShown = false;
        /** A warm-up the island opened in the middle of, and whether it was of all (see `_warmUp`); else null. */
        this._warmHeld = null;
        this._expandWanted = false;
        /** GNOME's bar in the island and the icons pinned from it, or null; and whether the open island shows that bar
         * alone, the pages put away (see `showBar`). */
        this._host = null;
        this._pins = null;
        this._barOnly = false;
        /** GNOME's bar in the place of the open island's header; whether it was since the island opened (its width then
         * stays, so nothing shrinks away from the pointer), and whether the pointer came to the edge before it opened. */
        this._barOver = false;
        this._barWidened = false;
        this._openedAtEdge = false;
        /** Set once a smooth scroll was seen over the island (see `_turnVolume`). */
        this._smoothWheel = false;
        /** Where the pointer was as the wheel turned over the pinned icons, or a menu at one closed: until it moves on, the island stays closed. */
        this._stillAt = null;
        this._alert = null;
        this._queue = [];
        this._keyboardGrab = null;
        /** Esc taken from the compositor while the island is open (see `_syncEscape`). */
        this._escape = null;
        this._pagePickedAt = 0;
        this._tint = null;
        this._tintStyle = null;
        this._voiceOpen = false;
        this._voiceBound = false;
        /** The touchpad swipe over an alert under way: {dy, at, done} (see `_onAlertScroll`). */
        this._swipe = null;
        /** Whether the alert and voice views were laid out ahead since the theme last changed (see `_warmUp`). */
        this._viewsWarm = false;
        /** Counts `_listen` calls, so only the latest sends its request. */
        this._listenRequest = 0;
        /** A Listen went to isled and is not over: typing instead cancels it, even before isled says it listens. */
        this._listenSent = false;
        /** The last request handed to isled (see `_listenRequest`). */
        this._sentRequest = -1;
        this._voiceCloseMs = VOICE_ERROR_MS;
        /** The last answer whose actions ran, and the last batch of actions run mid-way (see isled's `step`). */
        this._voiceTurn = 0;
        this._voiceStep = 0;
        /** A request carries on after the island closed; its answer comes as an alert. */
        this._voiceInBackground = false;
        /** Opened by resting the pointer on it while it works: it goes back as the pointer leaves. */
        this._voiceByHover = false;
        /** When it closed while listening (see `CLOSED_LISTENING_MS`), else 0. */
        this._closedListeningAt = 0;
        /** Whether isled's assistant state was seen yet (see `_onAssistant`). */
        this._assistantSeen = false;
        /** Times in a row it listened again by itself; see `VOICE_MAX_AUTO_LISTENS`. */
        this._autoListens = 0;
        /** The window in front when the assistant opened, for it to write into. */
        this._voiceTarget = null;
        /** Actions waiting for the island to close; see `closeThen`. */
        this._voiceAfter = [];
        /** The window text was last selected in, so a selection only goes to the AI from where it was made. */
        this._selectedIn = null;
        /** With the island on every display, its copies on the others (see mirror.js), and what their closed
         * views are told as the island's is (see `_setCompact`). */
        this._mirrors = [];
        this._compactState = {};
        /** The display the pointer took the island to from a copy, until it leaves the island; else null. Taken
         * there by a tap, which no pointer leaves, until it is closed again. */
        this._pointedMonitor = null;
        this._pointedByTap = false;

        // Built a part at a time, frames drawn in between: all at once, it held the screen still for a tenth
        // of a second at every login and unlock. Nothing outside calls in before the last part.
        this._pages = [];
        this._buildSteps = [
            () => this._buildServices(),
            () => this._buildViews(),
            // A page a step: the music and shelf pages alone take a frame's time.
            ...this._pageMakers().map(make => () => this._pages.push(make())),
            () => (this._expanded = this._buildExpanded(this._pages)),
            () => this._buildIsland(),
            () => this._connectAll(),
        ];
        this._building = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            try {
                this._buildSteps.shift()();
            } catch (e) {
                // A part failing (on a GNOME that changed under it) leaves no half-built island: what was built goes.
                console.warn(`Isle: could not start: ${e.message}\n${e.stack}`);
                this._building = 0;
                this._failed = true;
                this._destroyPartial();
                // No island to show them: what was held for it through the lock screen is GNOME's again.
                holdBanners(false);
                return GLib.SOURCE_REMOVE;
            }
            if (this._buildSteps.length)
                return GLib.SOURCE_CONTINUE;
            this._building = 0;
            return GLib.SOURCE_REMOVE;
        });
    }

    /** What the views watch: notifications, privacy, calls, audio, focus mode and the clipboard. */
    _buildServices() {
        // One "system alerts" switch before 0.7: an "off" there carries over to each of its parts.
        if (!this._settings.get_boolean('system-alerts')) {
            for (const category of ['power', 'network', 'bluetooth', 'bluetooth-battery', 'caps-lock'])
                this._settings.set_boolean(`alert-${category}`, false);
            this._settings.set_boolean('system-alerts', true);
        }
        this._notifications = new NotificationCenter(this._settings);
        this._notifications.remindsOf = id => this._expanded?.pageNamed('calendar')?.remindsOf(id) ?? false;
        this._privacy = new PrivacyMonitor(this._daemon);
        this._call = new CallMonitor(this._privacy, this._settings);
        this._audio = new AudioOutputs();
        this._focusMode = new FocusMode(this._daemon, this._notifications, this._settings);
        this._clipboard = new ClipboardHistory(this._daemon, this._settings);
        this._appUsage = new AppUsage(this._daemon);
        this._clearingAppUsage = false;
        this._writer = new TextWriter(this._clipboard);
    }

    /** The island and its closed, alert and voice views; the pages follow a step at a time. */
    _buildViews() {
        this._island = new Island();
        this._bmsFollow = new BmsFollow(this._settings, () => this._syncTheme());
        this._syncTheme();
        this._compact = new CompactView(this._daemon, this._settings, this._privacy, this._call);
        // Two, taking turns: a new alert fades in over the one it replaces, rather than swapping in a frame.
        this._peeks = [new PeekView(), new PeekView()];
        this._peek = this._peeks[0];
        this._botLook = this._readBotLook();
        this._voice = new VoiceView(this._botLook);
        this._voice.chatLook = this._botLook;
    }

    // The bar and the island appear together: the clock gives way to it in the same frame.
    _buildIsland() {
        this._host = this._hostBar();
        // The bar in the island comes before "Hide the top bar": there is one bar, and it is in here.
        if (this._host)
            this._standalone = false;
        this._topBar = this._host ?? new TopBar(this._settings);
        this._otherBars = new OtherBars();
        // Followed from the first layout on: the bar takes Isle's height (32 px, 34 on Large) a frame after it is styled,
        // between this step and the last, and the island's open header must have it (it stayed 2 px short otherwise).
        for (const signal of ['height-changed', 'style-changed', 'moved'])
            this._topBar.connect(signal, () => this._updateGeometry());
        this._barItems = new BarItems(this._settings, this._topBar, this);
        this._dock = new Dock(this._settings, this._extension.uuid);
        this._overviewBlur = new OverviewBlur(this._settings);
        this._barItems.connect('settings-requested', () => this._openSettings());
        this._barItems.connect('assistant-requested', () => this._onVoiceKey());
        this._shelf = this._expanded.pageNamed('shelf');
        this._shelfHelper = new ShelfHelper(this._island, this._shelf);
        this._syncDragDistance();
        for (const view of [this._compact, ...this._peeks, this._expanded, this._voice])
            this._island.addView(view);
        if (this._host) {
            this._barView = new BarView();
            this._island.addView(this._barView);
            this._island.setStrip(this._host.strip);
        }
        Main.layoutManager.addChrome(this._island, this._chromeParams());
        this._chrome = this._chromeParams();
        // GNOME Shell shutting down takes the island with the stage, Isle still on, and GNOME 51 runs on a
        // moment after: nothing of Isle's may run on it then.
        this._island.connect('destroy', () => {
            for (const name of [...this._timeouts.keys()])
                this._cancel(name);
            this._destroying = true;
            // The display outlives it, its windows still going (Xwayland's as it ends, others as they are freed,
            // when no JS may run): not followed. What else it watched may be gone already: see `_syncScanout`.
            if (this._focusChanged)
                global.display.disconnect(this._focusChanged);
            this._focusChanged = 0;
        });
        this._updateGeometry();
        this._render();
    }

    /** GNOME's bar taken into the island if Settings ask for it and it can be, else null. */
    _hostBar() {
        if (!canHost({mode: this._hostMode, inPlace: barInPlace(), locked: Main.sessionMode.isLocked,
            refused: this._extension.barRefused}))
            return null;
        try {
            return new PanelHost(this._settings);
        } catch (e) {
            // All put back: the island goes beside the bar, as without the setting.
            console.warn(`Isle: could not take the top bar in: ${e.message}\n${e.stack}`);
            this._extension.barRefused = true;
            return null;
        }
    }

    /** The design GNOME's bar is in the island by (Settings), or null. */
    get _hostMode() {
        return hostMode(this._settings.get_string('bar-in-island'));
    }

    /** Whether GNOME's bar is in the island. */
    get hostsBar() {
        return Boolean(this._host);
    }

    /** What GNOME's bar in the island asks of it, and the icons pinned from it. */
    _connectHost() {
        const host = this._host;
        if (!host)
            return;
        host.connect('pages-requested', () => this._presentation === 'expanded' ? this._hideBarOver() : this.expand());
        this._expanded._clock.connect('button-release-event', () => {
            this.showBar();
            return Clutter.EVENT_STOP;
        });
        this._barView.connect('pages-requested', () => this.expand());
        // Down from the bar alone to its handle: the pages, as hovering opens the island.
        this._barView.connect('handle-hovered', (_view, hovered) => {
            if (!hovered)
                this._cancel('handle');
            else if (this._settings.get_string('open-on') === 'hover')
                this._later('handle', this._settings.get_int('hover-delay'), () => this._presentation === 'bar' && this.expand());
        });
        this._expanded.hostBar({onScroll: event => this._turnVolume(event)});
        this._island.connect('motion-event', () => {
            this._syncEdge();
            this._syncStillAt();
            return Clutter.EVENT_PROPAGATE;
        });
        host.strip.connect('notify::hover', () => this._leaveBarOver());
        // Before the bar's own handling, which turns workspaces anywhere on it.
        host.strip.connect('captured-event', (_strip, event) => {
            if (event.type() !== Clutter.EventType.SCROLL ||
                host.takesWheel(global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, ...event.get_coords())))
                return Clutter.EVENT_PROPAGATE;
            return this._turnVolume(event);
        });
        host.connect('needs-changed', () => this._render());
        host.connect('menu-requested', (_host, indicator) => this._showBarMenu(indicator, true));
        host.connect('menu-closed', (_host, atPin) => {
            // Still on the icon it closed at: no reason to open the island.
            if (atPin)
                this._stillAt = global.get_pointer();
            // The menu's grab kept the pointer's coming and going from the island.
            this._island.syncHover();
            host.strip.sync_hover();
            this._leaveBarOver();
            this._releaseBar();
            if (atPin)
                this._syncAutoHide();
        });
        host.connect('focus-changed', (_host, focused) => {
            if (focused) {
                if (!host.shown)
                    this.showBar();
                return;
            }
            this._leaveBarOver();
            this._releaseBar();
        });
        host.connect('lost', () => {
            this._extension.barRefused = true;
            this._extension.rebuildIsland();
        });
        this._pins = new BarPins(this._compact, (indicator, pin) => {
            // It has no menu: pressed, it does what it does in the bar.
            if (indicator && indicator === Main.panel.statusArea.activities)
                Main.overview.toggle();
            else if (indicator)
                this._openPinMenu(indicator, pin);
            else
                this.showBar();
        }, page => this._openPage(page));
        // From the icons to the middle or back, the time to rest there starts anew.
        this._pins.onHover(() => this._timeouts.has('expand') && !this._stillAt && this._expandOnRest());
        host.followMicrophone(this._compact.signs.microphone);
        this._settingsChanged.push(this._settings.connect('changed::bar-notification-icons', () => this._syncNotes()),
            this._settings.connect('changed::hidden-pages', () => this._syncNotes()));
        this._syncNotes();
        host.connect('icons-changed', () => this._syncPins());
        for (const key of ['bar-icons-at-rest', 'pinned-icons', 'pinned-sides', 'bar-icons-white']) {
            this._settingsChanged.push(this._settings.connect(`changed::${key}`, () => {
                // Turned off: the island is about to be built anew without it (see extension.js).
                if (this._hostMode)
                    this._syncPins();
            }));
        }
        this._settingsChanged.push(this._settings.connect('changed::bar-keeps-space', () => this._syncAutoHide()));
        Main.overview.connectObject('showing', () => this._syncAutoHide(), 'hidden', () => this._syncAutoHide(), this);
        this._syncPins();
    }

    /** The pinned icons on the closed island, and the list of those there are, for Settings (another process). */
    _syncPins() {
        const icons = this._host.icons;
        const pinned = this._settings.get_boolean('bar-icons-at-rest') ? this._settings.get_strv('pinned-icons') : [];
        const room = (this._monitor?.width ?? 0) * PINS_SHARE / uiScale();
        const sides = this._settings.get_value('pinned-sides').deepUnpack();
        // The system menu is one item, whatever parts of it are pinned.
        this._host.placePinned(new Map(icons.filter(({id, indicator}) => pinned.includes(id) &&
            indicator !== Main.panel.statusArea.quickSettings).map(({id, indicator}) => [indicator, iconSide(id, sides)])));
        this._pins.sync(icons, {pinned, sides, room,
            white: this._settings.get_boolean('bar-icons-white')});
        const known = new Map(icons.map(({id, label}) => [id, label]));
        const offered = new GLib.Variant('a(ss)', [...known]);
        // Only a change: each write goes to disk, and to Settings if open.
        if (!offered.equal(this._settings.get_value('bar-icons')))
            this._settings.set_value('bar-icons', offered);
    }

    /** The apps with notifications beside the closed island's clock, unless the Notifications page is left out. */
    _syncNotes() {
        if (!this._pins)
            return;
        const most = this._settings.get_strv('hidden-pages').includes('notifications') ? 0
            : this._settings.get_int('bar-notification-icons');
        const bySource = new Map();
        for (const notification of most ? this._notifications.notifications : []) {
            if (!bySource.has(notification.source))
                bySource.set(notification.source, appIcon(notification));
        }
        this._pins.setNotes([...bySource.values()], most);
    }

    /** Opens the island on the page (the notifications, the call) whose icons were pointed at. */
    _openPage(name) {
        this.expand(this._expanded.pageNamed(name)?.available ? name : null);
    }

    /** Shows the strip, then opens `indicator`'s menu under it. */
    _showBarMenu(indicator, byKeyboard = false) {
        const open = () => {
            this._host.openMenu(indicator, {byKeyboard});
            this._releaseBar();
        };
        if (this._host.shown) {
            open();
            return;
        }
        this.showBar();
        this._later('strip-menu', STRIP_MENU_MS, open);
    }

    /** Opens `indicator`'s menu at `pin`, its icon on the closed island, which stays as it is: with the bar shown instead,
     * another item would come under the pointer and its menu take this one's place. One with no menu shows the bar. */
    _openPinMenu(indicator, pin) {
        this._cancel('expand');
        const [x] = pin.get_transformed_position();
        const bottom = this._compact.get_transformed_position()[1] + this._compact.get_transformed_size()[1];
        if (!this._host.openMenuAt(indicator, {x, width: pin.get_transformed_size()[0], bottom}))
            this._showBarMenu(indicator);
    }

    /** Nothing in the bar holds the island open any more: it closes, unless the pointer is on it. */
    _releaseBar() {
        if (this._expandWanted && !this._voiceOpen && !this._keyboardGrab && !this._island.hovered)
            this._later('collapse', COLLAPSE_DELAY_MS, () => this._collapseUnlessHeld());
    }

    /** The last step: hooks the island to GNOME and isled, then lets isled's held changes through. */
    _connectAll() {
        this._primaryChanged = global.display.get_selection().connect('owner-changed', (_selection, type) => {
            if (type === Meta.SelectionType.SELECTION_PRIMARY)
                this._selectedIn = global.display.focus_window;
        });
        // Clicking into a window, or one an action opened, puts an answer away.
        this._focusChanged = global.display.connect('notify::focus-window', () => {
            const focus = global.display.focus_window;
            if (this._voiceOpen && this._voiceAnswered && focus && focus !== this._voiceTarget)
                this.collapse();
            if (this._standalone)
                this._syncAutoHide();
            this._passToAgentWindow(focus);
            this._syncMonitor();
        });
        // Drawn into the edge by auto-hide: GNOME may send a window covering the display straight to the screen again.
        this._island.connect('auto-hide-settled', () => this._syncScanout());
        // Hidden by a fullscreen window meanwhile: what waited shows now.
        this._island.connect('notify::visible', () => {
            this._syncScanout();
            this._syncAutoHide();
            // On every display, a fullscreen window sends it to another display, rather than hiding it: what it
            // shows (an agent's ask) goes with it.
            if (!this._island.visible && this._mirrors.length && this._wantedMonitor() !== this._monitor) {
                this._updateGeometry();
                return;
            }
            if (!this._island.visible) {
                this._onHidden();
                return;
            }
            // A pointer on it as it hid told it nothing on leaving.
            this._island.syncHover();
            if (!this._alert)
                this._nextAlert();
        });
        // A window that may now cover the island's display, or no longer: see `_syncScanout`. Again once its
        // animation (minimizing, say) is over, as some signals come as it starts.
        const sync = () => {
            this._syncBand();
            this._syncScanout();
            this._syncAutoHide();
            this._later('scanout', SCANOUT_SETTLE_MS, () => {
                this._syncBand();
                this._syncScanout();
                this._syncAutoHide();
            });
        };
        this._scanoutWatches = [
            [global.display, ['restacked', 'workareas-changed', 'in-fullscreen-changed', 'window-entered-monitor',
                'window-left-monitor', 'grab-op-end']],
            [Main.overview, ['showing', 'hidden']],
            [global.window_manager, ['size-changed', 'minimize', 'unminimize', 'map', 'destroy']],
            [global.workspace_manager, ['active-workspace-changed']],
            [Main.layoutManager.panelBox, ['notify::mapped', 'notify::y', 'notify::translation-y']],
        ].flatMap(([source, signals]) => signals.map(signal => [source, source.connect(signal, sync)]));
        // A top bar another extension shows over a full-screen app, or takes away again: the island and the copies
        // show in it, or go (see `_fullscreenOn`); shown or hidden, the island syncs auto-hide and scanout again.
        this._scanoutWatches.push(...['notify::mapped', 'notify::y', 'notify::translation-y'].map(signal =>
            [Main.layoutManager.panelBox, Main.layoutManager.panelBox.connect(signal, () => this._syncBarOverFullscreen())]));
        this._syncStandalone();
        this._syncBand();
        this._syncScanout();
        // Once GNOME has placed it, which it does right after this; another extension's panel once the bar is in it.
        this._panelAdded = Main.layoutManager.uiGroup.connect('child-added',
            () => this._later('panel', 0, () => this._keepAbovePanel()));
        this._keepAbovePanel();
        this._connectSignals();
        this._keyboard = new KeyboardWatcher();
        this._keyboard.connect('caps-lock', (_watcher, on) => this._postSystemAlert(Alerts.capsLock(on), 'caps-lock'));
        this._extension.releaseLockLevel();
        this._osd = new OsdHook((icon, label, level, maxLevel, displays) => this._showOsd(icon, label, level, maxLevel, displays));
        this._audio.connect('level-changed', () => this._onLevelChanged());
        this._watchIdle();
        this._installedApps = new InstalledApps();
        this._reminders = new ReminderWatcher(this._daemon, (reminder, done) => {
            this._post(Alerts.reminder(reminder, () => {
                this._chime('complete');
                done();
            }));
        });
        this._syncVoiceEnabled();
        this._bindPageShortcuts();
        this._syncUsage();
        this._syncEventAlerts();
        this._syncPages();
        // The pointer met while it was still being built (after unlocking, at rest on it) is told now.
        if (this._island.hovered)
            this._onHoverChanged();
        this._render();
        this._later('warm', WARM_START_MS, () => this._warmUp(true));
        this._daemon.release();
    }

    /** Makes each page, in Isle's own tab order (DEFAULT_ORDER in pageOrder.js); Settings may put them in another. */
    _pageMakers() {
        const size = {height: PAGE_HEIGHT};
        return [
            () => new CallPage(this._daemon, this._call, this._privacy, this._settings, size),
            () => new HomePage(this._daemon, this._notifications, this._settings, size),
            () => new MediaPage(this._daemon, this._audio, this._settings, size),
            () => new NotificationsPage(this._daemon, this._notifications, size),
            () => new TimerPage(this._daemon, size),
            () => new TasksPage(this._daemon, size),
            () => new ShelfPage(this._daemon, this._clipboard, this._settings, size),
            () => new CalendarPage(this._daemon, this._settings, size),
            () => new AppsPage(this._daemon, this._appUsage, size),
            () => new DevicesPage(this._daemon, this._settings, size),
            () => new UsagePage(this._daemon, this._settings, size),
            () => new SystemPage(this._daemon, this._settings, size),
        ];
    }

    /** The open island over `pages`, its signals wired to the keyboard, closing, warm-ups and tints. */
    _buildExpanded(pages) {
        for (const page of pages) {
            page.connect('request-keyboard', (_page, wanted) => this._setKeyboard(wanted));
            page.connect('request-close', () => this.collapse());
            page.connect('cold', () => this._scheduleWarm());
        }
        const expanded = new ExpandedView(this._daemon, this._privacy, this._call, this._settings, pages);
        expanded.order = this._tabOrder();
        // Pages are laid out ahead only while the island holds still (see `ExpandedView._openWarmStep`).
        expanded.islandMoving = () => this._island?.moving ?? false;
        expanded.connect('page-changed', () => {
            // Picked by hand (a tab) while open; not when opening, nor when a page
            // (the call's) goes away by itself.
            if (this._expandWanted && expanded.pickedByHand)
                this._pagePickedAt = Date.now();
            if (expanded.page === this._shelf)
                this._shelfHelper?.prepare();
            this._shelfHelper?.sync();
        });
        expanded.connect('page-settled', () => this._shelfHelper?.sync());
        // Another page shown by itself (Music left out in Settings, say): pinned lyrics no longer hold it open.
        expanded.connect('page-changed', () => {
            if (expanded.pageNamed('music')?.pinned && !this._lyricsHeld)
                this._onLyricsHold();
        });
        expanded.pageNamed('music').connect('hold-changed', () => this._onLyricsHold());
        expanded.pageNamed('shelf').connect('helper-area-changed', () => this._shelfHelper?.sync());
        // Lyrics widen the island and wash it with the cover's colour; a page that lists things may be taller.
        for (const signal of ['width-changed', 'height-changed']) {
            expanded.connect(signal, () => {
                if (this._presentation === 'expanded')
                    this._render();
            });
        }
        expanded.connect('tint-changed', () => this._syncTint());
        expanded.connect('tint-motion', (_view, time, level, bloom) => {
            if (this._presentation === 'expanded')
                this._island.setTintMotion(time, level, 0, bloom);
        });
        // A request still at work shows its progress, as from the closed island; a new one would be lost.
        expanded.connect('voice-requested', () => this._voiceWorking ? this._reopenVoice() : this._openVoice({typing: true}));
        expanded.connect('capture-requested', () => {
            this.collapse();
            this._later('capture', paced(CAPTURE_WAIT_MS), () => this._captureAtRest());
        });
        // Settings open in their own window; the island gets out of its way.
        expanded.connect('settings-requested', () => {
            this.collapse();
            this._openSettings();
        });
        return expanded;
    }

    /** Settings open already, behind another window or on another workspace, come to the front: GNOME only refuses to
     * open them twice. */
    _openSettings() {
        const open = global.display.list_all_windows()
            .find(window => window.get_wm_class() === 'org.gnome.Shell.Extensions' && window.get_title() === this._extension.metadata.name);
        if (open)
            Main.activateWindow(open);
        else
            this._extension.openPreferences();
    }

    /** Opens GNOME's screenshot mode once the island is closed and drawn so. The mode shows a picture of the screen, and
     * of an island still closing, or put in its place but not drawn there yet, it showed one beside its place, which
     * seemed to move as the mode was left. */
    _captureAtRest(tries = CAPTURE_TRIES) {
        if (tries > 0 && !this._island.nearRest) {
            this._later('capture', 16, () => this._captureAtRest(tries - 1));
            return;
        }
        this._island.settle({views: true});
        const drawn = () => {
            global.stage.disconnect(this._captureDrawn);
            this._captureDrawn = 0;
            this._later('capture', 0, () => this._capture());
        };
        this._captureDrawn ||= global.stage.connect('after-paint', drawn);
        // The stage's: the island may be away over a full-screen app, and what isn't shown draws no frame.
        global.stage.queue_redraw();
    }

    async _capture() {
        const ui = Main.screenshotUI;
        const clear = () => ui.disconnectObject(this._expanded);
        clear();
        ui.connectObject('screenshot-taken', (_ui, file) => {
            clear();
            const fresh = sharing => ({
                key: 'capture', priority: 'instant', transient: true, icon: 'isle-capture', motion: 'rise',
                gicon: sharing ? null : new Gio.FileIcon({file}),
                title: 'Screenshot copied', subtitle: 'Paste with Ctrl+V', tone: 'neutral', duration: 4500, fresh,
                action: !sharing && this._voiceBound && !this._voiceWorking ? {
                    label: 'Attach',
                    callback: () => {
                        if (this._sharing || !this._voiceBound || this._voiceWorking)
                            return;
                        this._openVoice({typing: true});
                        this._voice.attachScreenshot(file);
                    },
                } : null,
            });
            this._post(fresh(this._sharing));
        }, 'closed', () => {
            // The image can finish saving after the selector closes.
            this._later('capture-end', 3000, clear);
        }, this._expanded);
        this._cancel('capture-end');
        try {
            await ui.open();
        } catch {
            clear();
            this._post(Alerts.captureFailed());
        }
    }

    /** Everything else it reacts to: pointer, keys, the shelf helper, Settings, isled and notifications. */
    _connectSignals() {
        const island = this._island;
        island.connect('notify::hovered', () => this._onHoverChanged());
        island.connect('pushed', () => this._onPushed());
        // Hidden (under a fullscreen window), nothing can be laid out: it waits until shown again.
        island.connect('notify::mapped', () => this._scheduleWarm());
        // A new theme, accent or text size restyles every view and page: all laid out ahead again once the
        // island rests closed (not before the first warm-up), else each first showing styles them afresh.
        island.connect('style-changed', () => {
            this._viewsWarm = false;
            if (this._warmedAt === undefined)
                return;
            this._expanded.pages.forEach(page => page.markCold());
            if (this._presentation === 'compact')
                this._later('warm', paced(WARM_AFTER_CLOSE_MS), () => this._warmUp(true));
        });
        // Before the field under it sees the press: see `_onFieldPress`.
        island.connect('captured-event', (_actor, event) => this._onFieldPress(event));
        // An alert that can be put away is dragged aside to do so; one that asks (Allow, Deny) stays for its answer.
        this._alertSwipe = new AlertSwipe(island, {
            canStart: () => this._presentation === 'peek' && !this._expandWanted &&
                Boolean(this._alert?.closable) && !this._alert.onDismissed,
            onStart: () => this._cancel('alert'),
            // Back in place it is timed again; under the pointer it waits, and opens, as any alert does.
            onBack: () => {
                this._timeAlert();
                this._onHoverChanged(true);
            },
            onOut: () => this._alert && !this._expandWanted && this._dismissAlert(true),
        });
        island.connect('button-release-event', (_actor, event) => this._onClick(event));
        island.connect('touch-event', (_actor, event) => this._onTap(event));
        island.connect('scroll-event', (_actor, event) => this._onAlertScroll(event));
        island.connect('scroll-event', (_actor, event) => this._onHostScroll(event));
        island.connect('geometry-changed', () => this._shelfHelper.sync());

        // A file dragged towards the island opens the shelf to drop it on.
        this._shelfHelper.connect('drag-near', () => {
            // Left out in Settings: no shelf to drop on.
            if (this._shelf.hidden)
                return;
            this._shelf.showTab('files');
            this._shelf.dropping = true;
            this.expand('shelf');
            // The shelf stays the page to open on, to drag the files out again.
            this._pagePickedAt = Date.now();
        });
        this._shelfHelper.connect('drag-over', (_helper, over) => (this._shelf.dropOver = over));
        this._shelfHelper.connect('drag-files', (_helper, uris) => this._shelf.showDragged(uris));
        // ↓ on a file the Shelf keeps itself, from the island's own tile or the helper's.
        this._shelf.connect('save-requested', (_page, uri) => this._saveToDownloads(uri));
        this._shelfHelper.connect('save', (_helper, uri) => this._saveToDownloads(uri));
        this._shelfHelper.connect('drag-end', (_helper, onShelf = false) => {
            // A full shelf turns the file away: the island shakes its head.
            if (this._shelf.endDrop(onShelf))
                this._island.nudge();
            if (!this._island.hovered)
                this._later('collapse', COLLAPSE_DELAY_MS, () => this._collapseUnlessHeld());
        });
        // It went elsewhere after all.
        this._shelfHelper.connect('drag-away', () => {
            this._shelf.dropping = false;
            this._collapseUnlessHeld();
        });
        this._shelfHelper.connect('available-changed', () =>
            (this._shelf.helperAvailable = this._shelfHelper.available));
        // Found already, a step of the build before this one: told now, or the tab says it is missing.
        this._shelf.helperAvailable = this._shelfHelper.available;

        this._compact.connect('width-changed', () => {
            if (this._presentation === 'compact')
                this._render();
        });

        this._settingsChanged = ['notch-depth', 'island-in-top-bar', 'open-size'].map(key =>
            this._settings.connect(`changed::${key}`, () => this._render()));
        this._settingsChanged.push(this._settings.connect('changed::standalone-island', () => {
            this._syncStandalone();
            this._updateGeometry();
            this._syncBarOverFullscreen();
        }));
        // Notch or pill: where the island starts, whether it blends into a black bar, and its open header.
        this._settingsChanged.push(this._settings.connect('changed::island-shape', () => this._updateGeometry()));
        this._settingsChanged.push(this._settings.connect('changed::split-pills', () => this._updateGeometry()));
        this._settingsChanged.push(this._settings.connect('changed::shelf-drag-distance', () => this._syncDragDistance()));
        // A pill inside the bar or below it: its open header moves, and the taller Notifications page's room with it.
        for (const key of ['island-in-top-bar', 'tall-notifications', 'tall-notifications-fit'])
            this._settingsChanged.push(this._settings.connect(`changed::${key}`, () => this._syncNotificationsRoom()));
        for (const key of ['auto-hide', 'auto-hide-delay', 'auto-hide-rest'])
            this._settingsChanged.push(this._settings.connect(`changed::${key}`, () => this._syncAutoHide(true)));
        for (const key of ['alerts-over-fullscreen', 'reveal-in-fullscreen']) {
            this._settingsChanged.push(this._settings.connect(`changed::${key}`, () => {
                this._trackIsland();
                this._syncFullscreen();
                this._syncAutoHide(true);
                // On every display, the island no longer needs to leave a full-screen app's display, or now does.
                this._syncMonitor();
            }));
        }
        this._settingsChanged.push(this._settings.connect('changed::island-monitor', () => this._updateGeometry()));
        // Notifications left to GNOME again: those in the island, shown or waiting, go as a fresh start has none.
        this._settingsChanged.push(this._settings.connect('changed::gnome-banners', () => {
            if (!this._settings.get_boolean('gnome-banners'))
                return;
            // The waiting ones first: else each would show, with its sound, as the one before it goes.
            const notification = alert => alert?.kind === 'notification' || alert?.key === 'notifications-summary';
            this._queue = this._queue.filter(alert => !notification(alert));
            if (notification(this._alert))
                this._withdrawAlert(this._alert.key);
        }));
        // On the display in use, it follows the window in front, once closed.
        this._focusMonitorChanged = global.display.connect('window-entered-monitor', () => this._syncMonitor());
        // On every display, it leaves one a fullscreen window takes (see `_wantedMonitor`).
        this._fullscreenChanged = global.display.connect('in-fullscreen-changed', () => {
            this._syncMonitor();
            this._syncFullscreen();
            // A copy's display taken or let go mid-alert: the alert goes from it, or comes back.
            this._renderMirrors();
        });
        // The overview over a full-screen app shows the island and its alerts, and takes them back as it closes.
        this._windowsShown = global.window_group.connect('notify::visible', () => this._syncFullscreen());
        this._settingsChanged.push(this._settings.connect('changed::voice-assistant', () => {
            this._syncVoiceEnabled();
            this._syncUsage();
        }));
        this._settingsChanged.push(this._settings.connect('changed::voice-shortcut', () => (this._voice.shortcut = this._voiceShortcut)));
        for (const key of ['bot-shape', 'bot-color', 'bot-glow'])
            this._settingsChanged.push(this._settings.connect(`changed::${key}`, () => this._syncBotLook()));
        for (const key of ['usage-enabled', 'usage-claude', 'usage-codex', 'usage-grok', 'usage-agy', 'usage-opencode',
            'usage-qwen', 'usage-warn', 'usage-critical', 'usage-order', 'usage-layout'])
            this._settingsChanged.push(this._settings.connect(`changed::${key}`, () => this._syncUsage()));
        for (const key of ['event-alerts', 'event-alert-minutes'])
            this._settingsChanged.push(this._settings.connect(`changed::${key}`, () => this._syncEventAlerts()));
        for (const key of ['hidden-pages', 'world-clocks', 'app-usage', 'devices-page', 'system-enabled', 'open-size'])
            this._settingsChanged.push(this._settings.connect(`changed::${key}`, () => this._syncPages()));
        this._settingsChanged.push(this._settings.connect('changed::app-usage-clear', () => this._syncAppUsage()));
        this._settingsChanged.push(this._settings.connect('changed::page-order', () => {
            this._expanded.order = this._tabOrder();
            // The open island fits its tabs again, as it would opened anew.
            if (this._presentation === 'expanded')
                this._render();
        }));
        this._settingsChanged.push(this._settings.connect('changed::album-covers',
            () => setCoversShown(this._settings.get_boolean('album-covers'))));
        setCoversShown(this._settings.get_boolean('album-covers'));
        for (const key of ['island-theme', 'glass-tint', 'blur-my-shell'])
            this._settingsChanged.push(this._settings.connect(`changed::${key}`, () => this._syncTheme()));
        // Changed: the clocks on show change at once, the rest as they next draw.
        for (const key of ['clock-format', 'clock-meridiem', 'clock-seconds']) {
            this._settingsChanged.push(this._settings.connect(`changed::${key}`, () => {
                Format.setClockFormat(this._settings.get_string('clock-format'), this._settings.get_boolean('clock-meridiem'),
                    this._settings.get_string('clock-seconds'));
                refreshClocks();
                // A page on show with times in it writes them again too (the Calendar's, the Usage page's).
                this._expanded?.pages.forEach(page => page.clockChanged?.());
            }));
        }
        for (const provider of AGENT_PROVIDERS) {
            this._settingsChanged.push(this._settings.connect(`changed::agent-alerts-${provider}`, () =>
                this._hookAgent(provider, true)));
        }

        // Codex's cards turned off with one waiting: it goes back to Codex as the next ones will.
        this._settingsChanged.push(this._settings.connect('changed::agent-asks-codex', () => {
            if (!this._settings.get_boolean('agent-asks-codex'))
                this._takeBackAsks(alert => alert.agent === 'codex' && !alert.answered);
        }));
        for (const key of ['island-clock', 'island-clock-with-bar'])
            this._settingsChanged.push(this._settings.connect(`changed::${key}`, () => this._updateGeometry()));
        this._topBar.connect('clock-changed', () => this._updateGeometry());
        this._topBar.connect('calendar-requested', (_bar, page) => this._toggleFromKeyboard(page));
        this._connectHost();
        island.connect('key-press-event', (_actor, event) => {
            // A command waiting on the user: Enter runs it, Esc denies it.
            const key = event.get_key_symbol();
            if (this._voiceOpen && this._voice.cardWaiting && !this._voice.typing &&
                [Clutter.KEY_Return, Clutter.KEY_KP_Enter, Clutter.KEY_Escape].includes(key)) {
                this._voice.decideCard(key !== Clutter.KEY_Escape);
                return Clutter.EVENT_STOP;
            }
            if (event.get_key_symbol() === Clutter.KEY_Escape) {
                this.collapse();
                return Clutter.EVENT_STOP;
            }
            // Open and holding the keyboard: Ctrl+Tab (Shift back) or Ctrl+PageDown/Up turns the tabs, Ctrl+1…9 picks one.
            if (this._presentation === 'expanded' && this._pageKey(event))
                return Clutter.EVENT_STOP;
            // Typing while it listens: the request is typed instead.
            const typed = event.get_key_unicode();
            const modified = event.get_state() & (Clutter.ModifierType.CONTROL_MASK | Clutter.ModifierType.MOD1_MASK |
                Clutter.ModifierType.SUPER_MASK);
            if (this._voiceOpen && !this._voice.typing && this._voice.phase === 'listening' && !modified &&
                typed && /\S/.test(typed)) {
                this._startTyping(typed);
                return Clutter.EVENT_STOP;
            }
            return Clutter.EVENT_PROPAGATE;
        });
        this._monitorsChanged = Main.layoutManager.connect('monitors-changed', () => this._updateGeometry());
        // The top bar's own items coming, going or changing width: the open island keeps clear of them.
        this._panelBoxesChanged = [Main.panel._leftBox, Main.panel._rightBox].flatMap(box =>
            ['notify::width', 'notify::visible'].map(signal => [box, box.connect(signal, () => this._syncExpandedRoom())]));
        // Another scale (display settings, a display of another one): every size is laid out again.
        onUiScale(island, () => this._updateGeometry(), {now: false});

        const daemon = this._daemon;
        daemon.connect('changed', (_daemon, key) => {
            if (key === 'nowPlaying')
                this._onNowPlaying();
            else if (key === 'assistant')
                this._onAssistant();
            else if (key === 'chat')
                this._onHistory();
        });
        daemon.connect('voice-level', (_daemon, level) => {
            // Sound coming in: it records.
            this._micReady();
            this._voice.setLevel(level);
        });
        daemon.connect('assistant-lost', () => this._onAssistantLost());
        daemon.connect('running-changed', () => this._onServiceChanged());
        // Never started at all (a broken install) is the same as stopped.
        this._onServiceChanged();
        daemon.connect('usage-alert', (_daemon, provider, window, percent, resetsAt) => {
            // Not in Do Not Disturb, as other alerts.
            const key = provider === 'OpenCode' ? 'usage-opencode' : provider === 'Qwen Code' ? 'usage-qwen' : null;
            if (!this._notifications.dnd && this._settings.get_boolean('usage-enabled') &&
                (!key || this._settings.get_boolean(key)))
                this._post(Alerts.usage(provider, window, percent, resetsAt, this._settings.get_int('usage-critical')));
        });
        // isled forgets the settings when it restarts; they are sent again whenever it appears.
        daemon.connect('appeared', (_daemon, name) => {
            if (name === 'usage')
                this._syncUsage();
            else if (name === 'updates')
                this._syncUpdates();
            else if (name === 'media')
                this._syncLyrics();
            else if (name === 'calendar')
                this._syncEventAlerts();
            else if (name === 'appUsage')
                this._syncAppUsage();
            else if (name === 'agents') {
                this._syncAgents(true);
                this._sayPresent(true);
            }
        });
        daemon.connect('phone-received', (_daemon, name) => this._onPhoneReceived(name));
        daemon.connect('agent-event', (_daemon, event) => this._onAgentEvent(event));
        daemon.connect('agent-asking', (_daemon, request) => this._onAgentAsking(request));
        daemon.connect('agent-withdrawn', (_daemon, id) => this._withdrawAlert(`agent-ask:${id}`));
        // A command that ended while nobody watched (isled restarted, or the user was logged out).
        daemon.connect('model-switched', (_daemon, provider, plan, picked, used) =>
            this._post(Alerts.modelSwitched(provider, plan, picked, used)));
        daemon.connect('assistant-notice', (_daemon, text, ok) =>
            this._post(Alerts.assistant(ok ? {phase: 'reply', reply: text} : {phase: 'error', error: text},
                () => this._openVoice({typing: true}))));
        this._expanded.pageNamed('calendar').connect('event-soon', (_page, json) => this._onEventSoon(JSON.parse(json)));
        daemon.connect('changed', (_daemon, key) => {
            if (key === 'updates')
                this._onLatest();
            else if (key === 'agents')
                this._agentsUnsynced ? this._syncAgents() : this._hookNewAgents();
            // Back online: an "Offline" still waiting its turn, or on screen, is no longer so.
            else if (key === 'system' && daemon.state.system?.network?.connected)
                this._withdrawAlert('network');
            else if (key === 'share')
                this._onShare();
        });
        this._settingsChanged.push(this._settings.connect('changed::check-updates', () => this._syncUpdates()));
        for (const key of ['lyrics-online', 'lyrics-netease'])
            this._settingsChanged.push(this._settings.connect(`changed::${key}`, () => this._syncLyrics()));
        this._voice.connect('orb-clicked', () => this._onVoiceKey());
        // The × on an answer or an alert puts it away, as a click on the answer or a right click on the alert does.
        this._voice.connect('close-requested', () => this.collapse());
        for (const peek of this._peeks)
            peek.connect('close-requested', () => this._alert && !this._expandWanted && this._dismissAlert(true));
        this._voice.connect('type-requested', () => this._startTyping(''));
        this._voice.connect('typed', (_view, text) => this._ask(text));
        this._voice.connect('typed-with-images', (_view, text, images) => this._ask(text, images));
        // Typing, then speaking after all: the field goes, it listens (the conversation stays open).
        this._voice.connect('speak', () => {
            this._autoListens = 0;
            this._listen();
        });
        this._voice.connect('new-chat', () => this._newChat());
        this._voice.connect('undo-new-chat', () => this._undoNewChat());
        this._voice.connect('card-decided', (_view, run) => this._deciding?.done(run));
        this._voice.connect('card-stop', () => stopUnit(this._daemon.state.assistant?.card?.stop));
        this._voice.connect('stop', () => {
            // A command card still waiting goes with the request: it is never asked again in an alert.
            this._deciding?.done(false);
            this._daemon.call('assistant', 'Cancel');
            this.collapse();
            // Stopped, not left to carry on.
            this._voiceInBackground = false;
            this._closedListeningAt = 0;
            this._syncAssistantBusy();
        });
        // An AI's CLI signs in from a terminal; the island gets out of its way.
        this._voice.connect('sign-in', () => {
            const state = this._daemon.state.assistant ?? {};
            if (openSignIn(state.provider, state.program))
                this.collapse();
            else
                this._voice.setState({...state, hint: signInHint(state.provider)});
        });
        this._voice.connect('set-up', () => {
            if (openSetUp(this._daemon.state.assistant?.model, this._voiceShortcut))
                this.collapse();
        });
        this._voice.connect('frame', (_view, time, level, work, bloom) => this._island.setTintMotion(time, level, work, bloom));
        this._voice.connect('size-changed', () => {
            if (this._presentation === 'voice')
                this._render();
        });
        daemon.connect('pomodoro-finished', (_daemon, finished, next) => {
            this._chime('complete');
            this._post(Alerts.pomodoroFinished(finished, next, daemon.state.pomodoro, daemon));
        });
        daemon.connect('system-event', (_daemon, event) =>
            this._postSystemAlert(Alerts.system(event), SYSTEM_ALERTS[event.kind] ?? 'power',
                URGENT_SYSTEM_ALERTS.includes(event.kind)));

        // Sharing or recording the screen, what others write and what was copied stay out of sight.
        this._privacy.connect('changed', () => this._syncSharing());
        this._syncSharing();
        this._privacy.connect('recording-started', () =>
            this._post(Alerts.recordingStarted(() => this._privacy.stopRecording())));
        // A new call is what the island opens on next, whatever was picked before.
        this._call.connect('started', () => (this._pagePickedAt = 0));

        // GNOME's notifications appear in the island instead of as banners.
        const notifications = this._notifications;
        const alertFor = notification => Alerts.notification(notification,
            notification.urgency === MessageTray.Urgency.CRITICAL, this._settings.get_int('notification-seconds'), {
                // Its sound as it comes; read once someone is there to see it (see `_timeAlert`).
                onShown: () => notification.playSound(),
                onSeen: () => notifications.acknowledge(notification),
                // Taken back by its app: it goes from the island too.
                onWithdrawn: key => !this._destroying && this._withdrawAlert(key),
            }, this._sharing);
        notifications.connect('banner', (_center, notification) => this._post(alertFor(notification)));
        // Its text changed while unread: its alert, on screen or waiting, says the new one (without sounding again).
        notifications.connect('updated', (_center, notification) => {
            if (!notification)
                return;
            const shown = this._alert?.item === notification ? this._alert : null;
            if (!shown && !this._queue.some(alert => alert.item === notification))
                return;
            const fresh = alertFor(notification);
            fresh.shown = Boolean(shown?.shown);
            this._post(fresh);
        });
        notifications.connect('dnd-changed', () => this._syncDnd());
        notifications.connect('changed', () => {
            this._syncNotes();
            this._syncUnseen();
        });
        notifications.connect('seen-changed', () => this._syncUnseen());
        this._syncDnd();
        this._syncUnseen();
    }

    /** Tells the closed island, and its copies on other displays, what it shows: `name` is a CompactView setter. */
    _setCompact(name, value) {
        this._compactState[name] = value;
        for (const compact of [this._compact, ...this._mirrors.map(mirror => mirror.compact)])
            compact[name] = value;
    }

    /** Do Not Disturb, seen from every page: the closed island's sign, and the Notifications tab's bell crossed out. */
    _syncDnd() {
        const {dnd} = this._notifications;
        this._setCompact('doNotDisturb', dnd);
        this._expanded.setTabIcon('notifications', dnd ? 'isle-bell-off' : null);
    }

    /** The unread dot, unless the Notifications page it leads to is left out. */
    _syncUnseen() {
        this._setCompact('unseenNotifications', this._notifications.unseenCount > 0 &&
            !this._settings.get_strv('hidden-pages').includes('notifications'));
    }

    // Layout

    /** Places the island on its display, in or under the top bar, and its copies on the others; then redraws. */
    _updateGeometry() {
        if (this._destroying)
            return;
        const before = this._monitor;
        this._syncMirrors();
        this._monitor = this._wantedMonitor();
        // On a black bar the island grows out of it, its shoulders below the
        // bar; on any other it hangs from the top of the screen like a notch.
        this._island.topInset = this._bandOn(this._onBar);
        this._island.monitor = this._monitor;
        this._syncExpandedRoom();
        // Without a top bar (another display) the open island's header is its own; in the bar, the bar's height
        // (the space below the closed island is the closed one's alone). A pill's is always its own.
        this._expanded.topInset = this._onBar && !this._pill ? this._topBar.height : px(HEADER_WITHOUT_BAR);
        // A copy of the island in the bar keeps the clock away as the island does.
        this._topBar.clockShown = !this._onBar && !this._mirrors.some(mirror => this._isOnBar(mirror.monitor));
        // Settings → Clock in the island off: the closed island, and its copies, keep their size with no clock (#62).
        // Nor while Isle's clock shows in the bar the island is in, unless Settings keep both.
        const inBar = this._topBar.barClockShown && !this._standalone && !this._settings.get_boolean('island-clock-with-bar');
        const clockAway = monitor => !this._settings.get_boolean('island-clock') || inBar && this._isOnBar(monitor);
        for (const [compact, monitor] of [[this._compact, this._monitor], ...this._mirrors.map(mirror => [mirror.compact, mirror.monitor])]) {
            compact.clockAway = clockAway(monitor);
            compact.split = this._settings.get_boolean('split-pills');
        }
        for (const mirror of this._mirrors) {
            mirror.island.topInset = this._bandOn(this._isOnBar(mirror.monitor));
            mirror.shown = mirror.monitor !== this._monitor;
        }
        this._syncNotificationsRoom();
        // Each side has a share of the display.
        if (this._pins)
            this._syncPins();
        this._render();
        if (this._monitor !== before) {
            this._syncFullscreen();
            // Where a copy showed the same, it takes the copy's shape at once rather than growing into it.
            if (before && this._mirrors.length)
                this._island.settle();
        }
        this._syncScanout();
    }

    /** On a display without GNOME's bar, another extension's own bar has its clock where the island hangs. */
    _syncOtherBars() {
        this._otherBars.places = [{compact: this._compact, monitor: this._monitor}, ...this._mirrors.filter(mirror => mirror.shown)]
            .filter(({monitor}) => monitor && !this._isOnBar(monitor))
            .map(({compact, monitor}) => ({monitor, width: this._footprint(compact, false)}));
    }

    /** With the island on every display (Settings), a copy of it on each (see mirror.js); the one on the island's
     * own display stays hidden. Made again as the displays change. */
    _syncMirrors() {
        const {monitors} = Main.layoutManager;
        const wanted = this._settings.get_string('island-monitor') === 'all' && monitors.length > 1 ? monitors : [];
        if (wanted.length === this._mirrors.length && wanted.every((monitor, i) => this._mirrors[i].monitor === monitor))
            return;
        // Displays changed: what was pending for the old copies goes, and the display pointed at is the new one
        // in its place.
        this._cancel('monitor');
        this._cancel('pointed');
        this._pointedMonitor = this._pointedMonitor ? wanted[this._pointedMonitor.index] ?? null : null;
        this._destroyMirrors();
        const services = {daemon: this._daemon, settings: this._settings, privacy: this._privacy, call: this._call};
        this._mirrors = wanted.map(monitor => {
            const mirror = new MirrorIsland(monitor, services, {
                onHover: copy => this._onMirrorHover(copy),
                onRelease: (released, event) => this._onMirrorRelease(released, event),
                // Closed, as copies are but for alerts.
                onResize: resized => this._presentation !== 'peek' && this._renderMirror(resized),
                onShown: shown => {
                    this._renderMirror(shown);
                    this._syncAutoHide();
                },
                onClose: () => this._alert && !this._expandWanted && this._dismissAlert(true),
                fullscreenOn: shownOn => this._fullscreenOn(shownOn),
            });
            mirror.island.connect('auto-hide-settled', () => this._syncScanout());
            mirror.island.connect('pushed', () => this._onPushed(mirror));
            for (const [name, value] of Object.entries(this._compactState))
                mirror.compact[name] = value;
            this._styleIsland(mirror.island);
            return mirror;
        });
        if (this._alert) {
            this._sizeAlerts();
            this._mirrors.forEach(mirror => mirror.setAlert(this._alert, this._alertDone(this._alert)));
        }
        this._keepAbovePanel();
    }

    _destroyMirrors() {
        this._mirrors.forEach(mirror => {
            this._cancel(mirror.autoHideKey);
            mirror.destroy();
        });
        this._mirrors = [];
    }

    /** The pointer came onto a copy (see `_useMirror`), or left it: a hidden copy comes back as the island does. */
    _onMirrorHover(mirror) {
        if (mirror.island.hovered)
            this._useMirror(mirror);
        if (this._mirrors.includes(mirror))
            this._syncAutoHideOf(mirror);
    }

    /** The pointer came onto a copy of the island: the island itself takes the copy's place, unless it is open on
     * another display (then once it closes, see `_render`). Presses on a copy go no further. */
    _useMirror(mirror, {press = false} = {}) {
        if (this._destroying || !this._mirrors.includes(mirror) || !mirror.shown || this._expandWanted || this._voiceOpen)
            return Clutter.EVENT_STOP;
        // A copy that grew under a still pointer (an alert): no hover yet, on the island either (see `_onHoverChanged`).
        const came = !mirror.island.changedUnderPointer;
        this._pointedMonitor = mirror.monitor;
        this._pointedByTap = false;
        this._updateGeometry();
        // A copy a push brought back over a full-screen app: the island comes there as brought back by it.
        if (this._pushed.delete(mirror.island))
            this._onPushed();
        // Under the pointer, where the copy was: a hover as soon as GNOME sees the pointer on it.
        if (came)
            this._island.pointerCame();
        this._island.syncHover();
        // A tap moves no pointer, which may never come: it goes back once closed again (see `_render`).
        if (press) {
            this._pointedByTap = !this._island.hovered;
            return Clutter.EVENT_STOP;
        }
        // Only passed over, the pointer gone by then: back to the display in use.
        this._later('pointed', MOVE_CHECK_MS, () => {
            this._island.syncHover();
            if (!this._island.hovered)
                this._leavePointed();
        });
        return Clutter.EVENT_STOP;
    }

    /** A click or a tap on a copy, without a hover first: the island comes there and takes it as a primary click
     * on the closed island (see `_onClick`, `_onTap`). Open on another display, nothing. */
    _onMirrorRelease(mirror, event) {
        const tap = event.type() === Clutter.EventType.TOUCH_END;
        if (!tap && event.get_button() !== Clutter.BUTTON_PRIMARY)
            return Clutter.EVENT_STOP;
        this._useMirror(mirror, {press: true});
        if (this._monitor !== mirror.monitor || this._expandWanted || this._voiceOpen)
            return Clutter.EVENT_STOP;
        this._openFromClosed();
        if (tap && this._expandWanted && !this._keyboardGrab)
            this._holdOpen();
        return Clutter.EVENT_STOP;
    }

    /** The pointer left the island it took to another display: back to the display in use once closed. */
    _leavePointed() {
        if (!this._pointedMonitor)
            return;
        this._pointedMonitor = null;
        this._pointedByTap = false;
        this._syncMonitor();
    }

    /** GNOME sends a window covering the whole display straight to the screen, hiding the island (or a copy of
     * it) that still takes the pointer. Painting stays on while both show, as for GNOME's own menus and OSDs. */
    _syncScanout() {
        // Until auto-hide has drawn it into the edge, it still shows (see Island.drawn). Not read once the island
        // is gone: GNOME Shell shutting down takes it, and windows still go after.
        const shownOn = () => [...this._island.visible && this._island.drawn ? [this._monitor] : [],
            ...this._mirrors.filter(mirror => mirror.island.visible && mirror.island.drawn).map(mirror => mirror.monitor)];
        const inhibit = !this._destroying && shownOn().some(monitor => this._windowCoversDisplay(monitor));
        if (inhibit === Boolean(this._scanoutInhibited))
            return;
        this._scanoutInhibited = inhibit;
        inhibitScanout(inhibit);
    }

    /** Whether the top window on `monitor` covers all of it with no top bar drawn there. The top one only, as
     * GNOME picks: not the desktop's own (a desktop-icons extension's covers the display under every window). */
    _windowCoversDisplay(monitor) {
        if (!monitor)
            return false;
        const panelBox = Main.layoutManager.panelBox;
        if (this._isOnBar(monitor) && panelBox.mapped && panelBox.opacity > 0 &&
            panelBox.get_transformed_position()[1] >= monitor.y)
            return false;
        const workspace = global.workspace_manager.get_active_workspace();
        const top = global.get_window_actors().map(actor => actor.meta_window).reverse().find(window =>
            !window.minimized && window.get_monitor() === monitor.index && window.located_on_workspace(workspace) &&
            window.get_window_type() !== Meta.WindowType.DESKTOP && !window.is_skip_taskbar() && !window.customJS_ding);
        if (!top)
            return false;
        const rect = top.get_frame_rect();
        return rect.x <= monitor.x && rect.y <= monitor.y && rect.x + rect.width >= monitor.x + monitor.width &&
            rect.y + rect.height >= monitor.y + monitor.height;
    }

    /** Whether the island can stay tracked and visible over a full-screen app (for alerts or top-edge reveal). */
    _canShowOverFullscreen() {
        return this._settings.get_boolean('alerts-over-fullscreen') ||
            this._settings.get_boolean('reveal-in-fullscreen');
    }

    /** Whether a full-screen app takes `monitor` from the island: not in the overview, and not while another
     * extension shows the top bar over it there (#83, #116), the island then in that bar as on any desktop. */
    _fullscreenOn(monitor) {
        return fullscreenTakes({windowsShown: global.window_group.visible, inFullscreen: Boolean(monitor?.inFullscreen),
            onBar: this._isOnBar(monitor), barHidden: this._barHidden(monitor)});
    }

    /** Whether alerts and OSDs can show on the island now: visible, and either not over a full-screen app or
     * allowed over it. */
    get _alertsAllowed() {
        return this._island.visible && (this._settings.get_boolean('alerts-over-fullscreen') ||
            !this._fullscreenOn(this._monitor));
    }

    /** Whether `monitor` has a full-screen app the island waits over for the pointer at the top edge (Settings). */
    _revealsOverFullscreen(monitor) {
        return this._settings.get_boolean('reveal-in-fullscreen') && this._fullscreenOn(monitor);
    }

    // GNOME hides the island under a fullscreen window only when fullscreen changes, not when it moves to another
    // display: its rule (layout.js `_updateActorVisibility`), here; and it does not know of a bar shown over the app.
    _syncFullscreen() {
        if (this._destroying)
            return;
        this._island.visible = !(this._standalone && Main.overview.visible) &&
            (this._canShowOverFullscreen() || !this._fullscreenOn(this._monitor));
        // Hidden under a full-screen app (or kept there for the pointer alone), pinned lyrics let go: kept open,
        // they would hold the alerts back after it.
        if (!this._alertsAllowed && this._lyricsHeld)
            this.collapse();
        // On X11 the band to point at is the island's own over a full-screen app (see `_chromeParams`).
        this._trackIsland();
        this._syncHeldAlerts();
    }

    /** The top bar came or went over a full-screen app: the island, and the copies, follow it there. */
    _syncBarOverFullscreen() {
        this._syncFullscreen();
        for (const mirror of this._mirrors)
            mirror.syncVisible();
        this._syncAutoHide();
    }

    /** Kept over a full-screen app for the pointer alone (Reveal in full screen), alerts wait as under a hidden
     * island: the one on screen and the agents' asks as the app takes the screen (see `_onHidden`). */
    _syncHeldAlerts() {
        // Hidden, or shown again: `notify::visible` has done both.
        if (!this._island.visible)
            return;
        if (this._alertsAllowed) {
            if (!this._alert && this._queue.length)
                this._nextAlert();
        } else if (this._alert || this._queue.some(alert => alert.onDismissed && !alert.answered)) {
            this._onHidden();
        }
    }

    // Auto-hide

    /** Whether `monitor` has a full-screen app that Settings show alerts or edge-reveal over. */
    _overFullscreenOn(monitor) {
        return this._canShowOverFullscreen() && this._fullscreenOn(monitor);
    }

    /** Whether the island, or a copy of it (`mirror`), hides now ('now'), after Settings' wait ('later'), or shows
     * (false); and, hidden, how much of its top still brings it back. Each on its own display, by the same rules. */
    _autoHideState(mirror = null) {
        const island = mirror?.island ?? this._island;
        const monitor = mirror?.monitor ?? this._monitor;
        const configured = this._settings.get_string('auto-hide');
        const mode = this._standalone && configured === 'top-bar' ? 'windows' : configured;
        const fullscreen = this._overFullscreenOn(monitor);
        const revealInFullscreen = this._revealsOverFullscreen(monitor);
        const when = autoHide({
            mode, fullscreen, revealInFullscreen,
            // A copy shows the island's alert (see `_mirrorShowsAlert`), or else the closed island.
            presentation: !mirror ? this._presentation : this._mirrorShowsAlert(mirror) ? 'peek' : 'compact',
            visible: island.visible,
            hovered: island.hovered || this._pushed.has(island) || (!mirror && Boolean(this._host?.menuAtPin)),
            overview: !mirror && this._clearsOverview,
            barHidden: mode === 'top-bar' && this._barHidden(monitor),
            windowAtTop: mode === 'windows' && this._windowAtTop(monitor, island),
        });
        // A bar another extension hid is not there to point at.
        const barHeight = this._isOnBar(monitor) && !this._barHidden(monitor) ? this._topBar.height : 0;
        const band = revealBand({mode, fullscreen, barHeight, edge: px(REVEAL_EDGE_PX)});
        return {when, band};
    }

    /** With the bar in the island and its space given to the windows, GNOME lays the overview's search out where the
     * closed island is: there it rests as the small tab. */
    get _clearsOverview() {
        return Boolean(this._host) && Main.overview.visible && !this._settings.get_boolean('bar-keeps-space');
    }

    /** Hidden over a full-screen app, the island (or a copy, `mirror`) was pushed up against the top edge: it comes
     * back as under the pointer, and the pointer, still at the edge, is on it once Clutter looks again. */
    _onPushed(mirror = null) {
        if (mirror && !this._mirrors.includes(mirror))
            return;
        const island = mirror?.island ?? this._island;
        this._pushed.add(island);
        // Clutter picks again as the island lays out, so the pointer, still at the edge, is on it at once.
        this._syncAutoHideOf(mirror);
        this._later(`${mirror?.autoHideKey ?? 'auto-hide'}-push`, PUSH_HOLD_MS, () => {
            this._pushed.delete(island);
            this._syncAutoHide();
        });
    }

    /** Hides the closed island and its copies as Settings say, unless in use; brings them back the moment they are
     * needed again (an alert, the open island, the pointer at its place). */
    _syncAutoHide(restart = false) {
        if (this._destroying)
            return;
        this._syncAutoHideOf(null, restart);
        for (const mirror of this._mirrors)
            this._syncAutoHideOf(mirror, restart);
    }

    /** Auto-hide for the island, or a copy of it (`mirror`), each with its own wait. */
    _syncAutoHideOf(mirror, restart = false) {
        const key = mirror?.autoHideKey ?? 'auto-hide';
        if (restart)
            this._cancel(key);
        const {when, band} = this._autoHideState(mirror);
        if (when !== 'later')
            this._cancel(key);
        if (!when || when === 'now') {
            this._setAutoHidden(Boolean(when), band, mirror);
            return;
        }
        if (mirror?.autoHidden ?? this._autoHidden) {
            this._setAutoHidden(true, band, mirror);
            return;
        }
        if (this._timeouts.has(key))
            return;
        this._later(key, this._settings.get_int('auto-hide-delay') * 1000, () => {
            if (mirror && !this._mirrors.includes(mirror))
                return;
            const now = this._autoHideState(mirror);
            if (now.when)
                this._setAutoHidden(true, now.band, mirror);
        });
    }

    /** Fades the island, or a copy of it (`mirror`), out or back (see Island.setAutoHidden). */
    _setAutoHidden(hidden, band = 0, mirror = null) {
        // Out of sight, or resting as a small tab at the top edge (Settings → Rest as), still drawn; never a tab over
        // a full-screen app, whose top it would cover: there a push against the edge brings it back (Settings).
        const monitor = mirror?.monitor ?? this._monitor;
        const overApp = this._overFullscreenOn(monitor);
        const tab = (this._settings.get_string('auto-hide-rest') === 'tab' || (!mirror && this._clearsOverview)) && !overApp;
        const push = this._revealsOverFullscreen(monitor);
        if (mirror) {
            mirror.setAutoHidden(hidden, band, this._isOnBar(monitor) || overApp, tab, push);
            this._syncScanout();
            return;
        }
        this._island.setAutoHidden(hidden, band, tab, push);
        this._syncScanout();
        if (hidden === this._autoHidden)
            return;
        this._autoHidden = hidden;
        this._trackIsland();
    }

    /** As chrome: over a full-screen app only for alerts or a push against the top edge (Settings). */
    _chromeParams() {
        const barOverApp = global.window_group.visible && Boolean(this._monitor?.inFullscreen) &&
            !this._fullscreenOn(this._monitor);
        const params = {trackFullscreen: !this._canShowOverFullscreen() && !barOverApp};
        if (!isWayland())
            params.affectsInputRegion = !this._autoHidden || !(this._onBar || this._overFullscreenOn(this._monitor));
        return params;
    }

    /** Tracks the island again if how it should be tracked changed. */
    _trackIsland() {
        const params = this._chromeParams();
        if (!this._chrome || (params.trackFullscreen === this._chrome.trackFullscreen &&
            params.affectsInputRegion === this._chrome.affectsInputRegion))
            return;
        this._chrome = params;
        Main.layoutManager.untrackChrome(this._island);
        // A copy: GNOME fills in its defaults on what it is given.
        Main.layoutManager.trackChrome(this._island, {...params});
    }

    /** Whether the top bar over the island (on `monitor`) is away: hidden or slid off the screen by another
     * extension. */
    _barHidden(monitor = this._monitor) {
        if (!this._isOnBar(monitor))
            return false;
        const panelBox = Main.layoutManager.panelBox;
        return this._standalone || !panelBox.mapped || panelBox.get_transformed_position()[1] + panelBox.height <= monitor.y + 1;
    }

    /** Whether an app's window under the island (or `island`, a copy on `monitor`) reaches the top of its display:
     * maximized, tiled or moved up there. */
    _windowAtTop(monitor = this._monitor, island = this._island) {
        if (this._standalone) {
            const focus = global.display.focus_window;
            return Boolean(monitor && focus && global.window_group.visible && !focus.minimized &&
                focus.get_monitor() === monitor.index &&
                ![Meta.WindowType.DESKTOP, Meta.WindowType.DOCK].includes(focus.get_window_type()));
        }
        const top = monitor ? monitor.y + (this._isOnBar(monitor) ? this._topBar.height : 0) : 0;
        return windowAtTop(monitor, top + REACH_PX * uiScale(), [island.x, island.x + island.width]);
    }

    /** The display the island belongs on: the main one, or the one of the window in use (see Settings). On every
     * display, the one the pointer took it to from a copy, while the pointer stays on it. */
    _wantedMonitor() {
        const {monitors, primaryMonitor} = Main.layoutManager;
        const where = this._settings.get_string('island-monitor');
        if (where !== 'active' && where !== 'all')
            return primaryMonitor;
        if (where === 'all' && monitors.includes(this._pointedMonitor))
            return this._pointedMonitor;
        const index = global.display.focus_window?.get_monitor() ?? -1;
        const inUse = monitors[index] ?? primaryMonitor;
        // On every display, it shows its alerts on another while a fullscreen window hides it on the one in use (unless
        // Settings show alerts or edge-reveal over full-screen apps: then it stays, as do the copies).
        const taken = monitor => fullscreenTakes({windowsShown: true, inFullscreen: monitor.inFullscreen,
            onBar: this._isOnBar(monitor), barHidden: this._barHidden(monitor)});
        if (where === 'all' && taken(inUse) && !this._canShowOverFullscreen())
            return monitors.find(monitor => !taken(monitor)) ?? inUse;
        return inUse;
    }

    /** Moves the island to the display in use, once it is closed (never mid-alert or open). */
    _syncMonitor() {
        if (this._monitor && this._presentation === 'compact' && this._wantedMonitor() !== this._monitor)
            this._updateGeometry();
    }

    /** The open island keeps within its display, beyond its shoulders (none for a pill), and in the top bar clear of
     * the bar's own items: PANEL_CLEAR beyond the wider of its left and right boxes. */
    _syncExpandedRoom() {
        if (!this._monitor)
            return;
        // What the items want, not what the panel leaves them: once open the island takes the bar's centre and
        // squeezes them, which read back as room would widen it again (and again) as it opens.
        const width = box => box.visible ? box.get_preferred_width(-1)[1] : 0;
        const widest = !this._standalone && this._onBar && Main.panel.visible
            ? Math.max(width(Main.panel._leftBox), width(Main.panel._rightBox)) / displayScale() : 0;
        this._expanded.room = {monitor: this._monitor.width / displayScale(),
            shoulder: this._pillOpenGapOn(this._onBar) === null ? EXPANDED_SHOULDER : 0,
            side: widest ? widest + PANEL_CLEAR : 0};
    }

    /** Whether the island is on the main display, in its top bar; not with the bar moved off the top. */
    get _onBar() {
        return this._isOnBar(this._monitor);
    }

    /** Whether `monitor` has the top bar along its top: the main display, unless another extension moved the
     * bar off it (see TopBar.isOn). */
    _isOnBar(monitor) {
        return this._topBar.isOn(monitor);
    }

    /** Whether it grows out of a black top bar there. */
    get _blendsIn() {
        return this._blendsInOn(this._onBar);
    }

    /** Whether the island grows out of a black top bar on a display with the bar (`onBar`): never a pill, which
     * floats, nor while the bar is away (under a full-screen app, say). */
    _blendsInOn(onBar) {
        return onBar && this._topBar.blendsIn && !this._pill && !this._barHidden(Main.layoutManager.primaryMonitor);
    }

    /** The band above the island's shoulders on a display with the bar (`onBar`), in stage px: the black bar it grows
     * out of, else none. */
    _bandOn(onBar) {
        return this._blendsInOn(onBar) ? this._topBar.height : 0;
    }

    /** The bar went away or came back, and with it the band of the island and of its copies (over a full-screen app it
     * stayed as a black block). Only redrawn: an alert on show keeps its display (see `_syncMonitor`). */
    _syncBand() {
        if (this._destroying)
            return;
        let changed = false;
        for (const {island, monitor} of [{island: this._island, monitor: this._monitor}, ...this._mirrors]) {
            const band = this._bandOn(this._isOnBar(monitor));
            if (island.topInset === band)
                continue;
            island.topInset = band;
            changed = true;
        }
        if (changed)
            this._render();
    }

    /** Whether the closed island's contents take the bar's size (a 15 px clock), notch or pill alike; hanging below
     * the bar, or on a display without it, their larger one (17 px). */
    _compactInBar(onBar) {
        return onBar && this._insideBar;
    }

    /** A standalone island keeps its compact height whatever the saved panel placement. */
    get _insideBar() {
        return this._standalone || this._settings.get_boolean('island-in-top-bar');
    }

    /** Whether the island is a pill (Settings → Shape) rather than a notch. */
    get _pill() {
        return this._settings.get_string('island-shape') === 'pill';
    }

    /** A pill's room above it on a display with the top bar (`onBar`) or without, in stage pixels; null for the
     * notch. In the bar it counts from the bar's own top, which another extension's floating bar starts lower. */
    _pillGapOn(onBar) {
        if (!this._pill)
            return null;
        const scale = uiScale();
        // Whole pixels at any Text Size, so the signs in it are centred to the pixel.
        if (!onBar)
            return Math.round(PILL_EDGE_GAP * scale);
        return Math.round(this._insideBar ? this._topBar.offset + PILL_IN_BAR_GAP * scale
            : this._topBar.height + PILL_BELOW_BAR_GAP * scale);
    }

    /** A pill's room above it while it shows more than the closed island: never nearer the top than PILL_OPEN_GAP. */
    _pillOpenGapOn(onBar) {
        const gap = this._pillGapOn(onBar);
        return gap === null ? null : Math.max(gap, PILL_OPEN_GAP * uiScale());
    }

    // Calendar and AI agents

    /** The calendar alarms, as Settings say (see `CalendarPage.alarmLead`); events Isle adds to a desktop calendar
     * remind as long before (isled's `SetAlertMinutes`), so a phone syncing it reminds too. */
    _syncEventAlerts() {
        const minutes = this._settings.get_boolean('event-alerts') ? this._settings.get_int('event-alert-minutes') : null;
        this._expanded.pageNamed('calendar').alarmLead = minutes;
        this._daemon.attemptQuietly('calendar', 'SetAlertMinutes', minutes ?? -1);
    }

    /** The tabs' order (Settings → Island → Pages): the call's first, then as set, else Isle's own order. */
    _tabOrder() {
        return ['call', ...pageOrder(this._settings.get_strv('page-order'))];
    }

    /** The pages left out in Settings lose their tabs; the Calendar page's world clocks as Settings say. */
    _syncPages() {
        const hidden = this._settings.get_strv('hidden-pages');
        for (const page of this._expanded.pages) {
            // Apps has its own switch, which times the app in front too: no tab while nothing is timed.
            if (page.name === 'apps')
                page.hidden = !this._settings.get_boolean('app-usage');
            // Devices is off until turned on, as an app is installed: its own switch, not `hidden-pages`.
            else if (page.name === 'devices')
                page.hidden = !this._settings.get_boolean('devices-page');
            else if (page.name === 'system')
                page.hidden = !this._settings.get_boolean('system-enabled');
            else if (page.name !== 'call' && page.name !== 'usage')
                page.hidden = hidden.includes(page.name);
        }
        this._syncUnseen();
        this._syncLyrics();
        this._syncAppUsage();
        this._expanded.pageNamed('calendar').worldClocks = this._settings.get_boolean('world-clocks');
        // Settings → Appearance → Size: the open island and every page larger, each laid out for it.
        this._expanded.large = this._settings.get_string('open-size') === 'large';
        this._syncNotificationsRoom();
    }

    /** The room down to the middle of the display, which with Settings → Alerts → Taller page (#94) the Notifications
     * page grows into (see `tallPageHeight`); Home's second row of cards may go down to three quarters of it (see
     * `homeLayout`), or a 1366 × 768 or 150% display would keep its cards in one wide row. */
    _syncNotificationsRoom() {
        const scale = uiScale();
        const down = share => this._monitor ? (this._monitor.height * share - this._expandedHeader()) / scale - BOTTOM_PADDING
            : Infinity;
        const room = down(1 / 2);
        this._expanded.pageRoom = down(HOME_SHARE);
        this._expanded.notificationsFit = this._settings.get_boolean('tall-notifications-fit');
        this._expanded.notificationsRoom = this._settings.get_boolean('tall-notifications') && this._monitor ? room : null;
    }

    /** How tall the open island is above its page, in stage px: the top bar, or a header of its own (a pill's below
     * the room above it). */
    _expandedHeader() {
        const scale = uiScale();
        const gap = this._pillOpenGapOn(this._onBar);
        if (gap !== null)
            return gap + (PILL_HEADER_TOP + HEADER_WITHOUT_BAR) * scale;
        return this._onBar ? this._topBar.height : HEADER_WITHOUT_BAR * scale;
    }

    /** How near the island a dragged file opens the shelf (#148). */
    _syncDragDistance() {
        this._shelfHelper.dragDistance = this._settings.get_int('shelf-drag-distance');
    }

    /** Whether Isle is going for good (turned off, or removed), not being turned off and on again by GNOME as it
     * reorders its extensions, nor for the lock screen. */
    _leaving() {
        const uuid = this._extension.uuid;
        const listed = global.settings.get_strv('enabled-extensions').includes(uuid) &&
            !global.settings.get_strv('disabled-extensions').includes(uuid) &&
            !global.settings.get_boolean('disable-user-extensions');
        return !listed || !this._extension.dir.query_exists(null);
    }

    /** How tall GNOME's bar is in the open island, in stage px; 0 without it. */
    get _stripHeight() {
        return this._host ? Math.ceil(this._host.strip.get_preferred_height(-1)[1]) : 0;
    }

    /** The island in Isle's black or in glass, the glass with GNOME's accent (see theme.js). */
    _syncTheme() {
        Theme.setTheme(this._settings.get_string('island-theme'), this._settings.get_int('glass-tint'));
        Theme.setFollowed(this._bmsFollow?.look ?? null);
        this._topBar?.refreshColors();
        this._dock?.refresh();
        for (const island of [this._island, ...this._mirrors.map(mirror => mirror.island)])
            this._styleIsland(island);
        // An agent's alert glows in the new theme's colours on the copies too.
        for (const mirror of this._mirrors) {
            mirror.glowAlert = null;
            this._tintMirror(mirror);
        }
        // An agent's alert on show takes the new theme's glow (see alerts.js); none while still building.
        if (this._expanded)
            this._syncTint();
    }

    /** The theme on `island` (the island, or a copy of it on another display): its style, shape and parts. */
    _styleIsland(island) {
        const see = Theme.translucent();
        // The controls follow the tint in three steps (CSS can't blend): clear, middle, and dark like GNOME's menus.
        const look = Theme.name();
        // A followed look is shaded as the tint that lets as much light through.
        const tint = !see ? 0 : look === 'glass' ? this._settings.get_int('glass-tint')
            : look === 'followed' ? Math.round(100 * (1 - Theme.followedLight())) : 0;
        for (const [name, on] of [['isle-translucent', see], ['isle-accent-system', see && HAS_ACCENT],
            ['isle-glass-mid', see && tint >= 34 && tint < 67], ['isle-glass-dark', see && tint >= 67],
            ['isle-crystal', see && look === 'crystal']]) {
            if (on)
                island.add_style_class_name(name);
            else
                island.remove_style_class_name(name);
        }
        // Crystal is Isle's own glass, whole: only Glass and Clear Glass are handed to Blur My Shell.
        island.refreshTheme(this._settings.get_boolean('blur-my-shell') && ['glass', 'clear'].includes(look));
    }

    /** Times the app in front while the Apps page's switch is on; clears when asked. */
    _syncAppUsage() {
        this._appUsage.enabled = this._settings.get_boolean('app-usage');
        // Settings cannot call isled's shell-only Clear; it leaves this request for the island, which
        // resets it once isled has cleared (asked again when isled appears).
        if (!this._settings.get_boolean('app-usage-clear') || this._clearingAppUsage || !this._daemon.running)
            return;
        this._clearingAppUsage = true;
        this._appUsage.clear().then(cleared => {
            this._clearingAppUsage = false;
            if (!cleared || this._destroying || !this._settings)
                return;
            this._settings.set_boolean('app-usage-clear', false);
            this._expanded?.pageNamed('apps')?.refresh();
        });
    }

    /** Lyrics are looked up online only for the Music page, and only while it is in the island. */
    _syncLyrics() {
        // Before the lyrics are turned on: the first lookup then knows where it may ask. An isled from before
        // NetEase (Isle updated, isled not yet restarted) refuses it, and looks on LRCLIB alone.
        this._daemon.attemptQuietly('media', 'SetLyricsNetease', this._settings.get_boolean('lyrics-netease'));
        this._daemon.call('media', 'SetLyrics', this._settings.get_boolean('lyrics-online') &&
            !this._settings.get_strv('hidden-pages').includes('music'));
    }

    /** A timed event is due for an alert, with Join when it has a meeting link. */
    async _onEventSoon(event) {
        if (this._notifications.dnd)
            return;
        const alertFor = link => Alerts.meeting(event, link, () => {
            try {
                Gio.AppInfo.launch_default_for_uri(link, global.create_app_launch_context(0, -1));
            } catch (e) {
                console.warn(`Isle: could not open the meeting: ${e.message}`);
            }
        }, () => {
            this._expanded?.pageNamed('calendar')?.alertShown(event);
            this._notifications.dropReminders();
        });
        const alert = alertFor('');
        this._post(alert);

        // GNOME's id: the calendar, the event and its recurrence, a line each.
        const [source, uid] = event.id?.split('\n') ?? [];
        if (!source || !uid)
            return;
        const link = (await this._daemon.call('calendar', 'MeetingLink', source, uid))?.[0];
        if (!link || this._destroying || this._notifications.dnd || !this._settings.get_boolean('event-alerts'))
            return;
        // Join added when Evolution Data Server answers, while this alert is still on screen or waiting.
        const withLink = alertFor(link).fresh();
        if (!withLink)
            return;
        if (this._alert?.key === alert.key) {
            withLink.shown = this._alert.shown;
            this._showAlert(withLink, {inPlace: true});
        } else {
            const index = this._queue.findIndex(queued => queued.key === alert.key);
            if (index >= 0)
                this._queue[index] = withLink;
        }
    }

    /** The hooks as Settings say, once isled is there: a switch left on comes back after a reinstall, and one
     * turned off while isled was away takes its hook out. */
    _syncAgents(appeared = false) {
        // Started again, isled's properties may come a moment after it: then on the first of them.
        this._agentsUnsynced = !this._daemon.state.agents && (appeared || this._agentsUnsynced);
        if (this._agentsUnsynced)
            return;
        const agents = this._daemon.state.agents;
        this._agentsFound = Object.fromEntries(AGENT_PROVIDERS.map(provider => [provider, Boolean(agents[provider]?.found)]));
        for (const provider of AGENT_PROVIDERS) {
            const {found, hooked} = agents[provider] ?? {};
            // Not found any more, a hook left behind still goes when its switch is off.
            if ((found || hooked) && Boolean(hooked) !== this._settings.get_boolean(`agent-alerts-${provider}`))
                this._hookAgent(provider);
        }
    }

    /** An AI installed (or found again) while Isle runs gets its hook, if its switch is on. A hook the user took
     * out of the AI's own config by hand stays out: only an agent that just appeared is hooked. */
    _hookNewAgents() {
        const agents = this._daemon.state.agents ?? {};
        for (const provider of AGENT_PROVIDERS) {
            const {found, hooked} = agents[provider] ?? {};
            const appeared = found && !this._agentsFound?.[provider];
            if (this._agentsFound)
                this._agentsFound[provider] = Boolean(found);
            if (appeared && !hooked && this._settings.get_boolean(`agent-alerts-${provider}`))
                this._hookAgent(provider);
            // Refused before (its config not JSON, say) and its config changed since: tried again. A refusal
            // writes nothing, so this never repeats by itself.
            const refused = this._agentRefusals.get(provider);
            if (refused && !appeared && found && !hooked && agents[provider].edited_ms !== refused.edited &&
                this._settings.get_boolean(`agent-alerts-${provider}`))
                this._hookAgent(provider);
        }
    }

    /** `_setHooked`, one call at a time per AI: two at once (isled appearing as its state comes) would race
     * on the AI's config file. One asked meanwhile runs after, `byUser` if either was. */
    async _hookAgent(provider, byUser = false) {
        if (this._hooking.has(provider)) {
            this._hooking.set(provider, {again: true, byUser: byUser || this._hooking.get(provider).byUser});
            return;
        }
        this._hooking.set(provider, {again: false, byUser: false});
        try {
            await this._setHooked(provider, byUser);
        } finally {
            const next = this._hooking.get(provider);
            this._hooking.delete(provider);
            if (next.again && !this._destroying)
                this._hookAgent(provider, next.byUser);
        }
    }

    /** Puts in or takes out `provider`'s hook, as its switch says; refused, it says why, on the island and in
     * Settings' row. */
    async _setHooked(provider, byUser) {
        const on = this._settings.get_boolean(`agent-alerts-${provider}`);
        const {error} = await this._daemon.attempt('agents', 'SetHooked', provider, on);
        if (this._destroying)
            return;
        if (!error)
            this._agentRefusals.delete(provider);
        // On by default: the first time it connects, it says so once, so nothing changes unseen.
        if (!error && on) {
            const told = this._settings.get_strv('agents-announced');
            if (!told.includes(provider)) {
                this._settings.set_strv('agents-announced', [...told, provider]);
                this._post(Alerts.agentConnected(provider, this._botLook, () => this._openSettings()));
            }
            return;
        }
        if (!error || !on)
            return;
        const edited = this._daemon.state.agents?.[provider]?.edited_ms ?? 0;
        const told = this._agentRefusals.get(provider)?.error === error;
        this._agentRefusals.set(provider, {error, edited});
        if (byUser || !told)
            this._post(Alerts.agentRefused(provider, error));
    }

    /** Whether alerts are on for `provider`. Grok runs Claude's hooks, so it follows Claude's switch. */
    _alertsOn(provider) {
        return this._settings.get_boolean(`agent-alerts-${provider === 'grok' ? 'claude' : provider}`);
    }

    /** Claude Code, Codex or Grok needs the user, or is done: an alert, unless its window is the one in front. */
    _onAgentEvent(event) {
        if (!this._alertsOn(event.provider) || this._notifications.dnd)
            return;
        // A permission the island asked for itself needs no second alert; one it could not ask (a long
        // command, too many waiting) does. Its ask may come a moment after this.
        if (event.kind === 'permission') {
            const key = `${event.provider}:${event.session}`;
            this._later(`agent-permission:${key}`, ASK_SETTLE_MS, () => {
                if (Date.now() - (this._askedAt.get(key) ?? 0) > ASKED_RECENTLY_MS)
                    this._showAgentEvent(event);
            });
            return;
        }
        this._showAgentEvent(event);
    }

    /** The alert for `event`, unless the agent's window is the one in front. */
    _showAgentEvent(event) {
        const window = this._agentWindow(event);
        if (window && window === global.display.focus_window)
            return;
        const show = window ? () => Main.activateWindow(window) : null;
        this._post(event.kind === 'done' ? Alerts.agentDone(event, this._botLook, show) : Alerts.agent(event, show));
    }

    /** The window (a terminal, VS Code) the agent runs in: one of the hook's parent processes (`pids`), else the
     * latest whose title names the project. Null when unsure, so nothing is held back or sent there by mistake. */
    _agentWindow({project, pids}) {
        const windows = global.get_window_actors().map(actor => actor.meta_window);
        const named = window => namesProject(window.get_title() ?? '', project);
        const parents = new Set(pids ?? []);
        const own = windows.filter(window => parents.has(window.get_pid()));
        // One process may hold several windows (GNOME Terminal, VS Code): the one naming the project.
        if (own.length === 1)
            return own[0];
        if (own.length > 1) {
            const mine = own.filter(named);
            return mine.length === 1 ? mine[0] : null;
        }
        if (!project)
            return null;
        return windows.filter(named).sort((a, b) => b.get_user_time() - a.get_user_time())[0] ?? null;
    }

    /** Sizes and shapes the island for what it shows now: the assistant, the pages, an alert, or nothing. */
    _render() {
        if (this._destroying)
            return;
        // Several changes made as one (see `_renderOnce`): shown once they are all made.
        if (this._renderHeld) {
            this._renderWaits = true;
            return;
        }
        const presentation = this._voiceOpen ? 'voice'
            : this._expandWanted ? (this._barOnly ? 'bar' : 'expanded') : this._alert ? 'peek' : 'compact';
        this._presentation = presentation;
        this._syncEscape(presentation === 'expanded' || presentation === 'bar');
        // Alerts, the open island and the assistant are never auto-hidden; the resting island waits again.
        this._syncAutoHide();
        if (presentation !== 'compact') {
            this._gcDirty = true;
            this._cancel('idle-gc');
            this._putAwayWarm();
        } else {
            if (this._warmHeld !== null && !this._timeouts.has('warm'))
                this._later('warm', paced(WARM_AFTER_CLOSE_MS), () => this._warmUp(this._warmHeld));
            this._scheduleIdleGc();
        }
        // A display without the top bar: the island hangs from its top edge.
        const scale = uiScale();
        const top = this._onBar ? this._topBar.height : 0;
        // Before measuring it: inside the bar it is smaller.
        this._compact.inBar = this._compactInBar(this._onBar);

        // Alerts hang below the top bar; the open island's header sits in the bar. The compact island either hangs too
        // or sits inside the bar like a notch, covering no window.
        this._island.pillGap = this._pillGapOn(this._onBar);
        const gap = this._pillOpenGapOn(this._onBar);
        // The open island's padding, kept as it will be while it is closed too: the warm-up then lays its pages out
        // styled as they show.
        const stripTop = gap === null ? 0 : gap + PILL_HEADER_TOP * scale;
        const stripHeight = this._stripHeight;
        const stripPadding = Math.round(STRIP_PADDING * scale);
        const stripWidth = this._host && this._monitor
            ? this._host.widthIn(this._monitor.width - 2 * (stripPadding + Math.round(EXPANDED_SHOULDER * scale))) : 0;
        this._expanded.stripWidth = this._barWidened ? stripWidth + 2 * stripPadding : 0;
        const expandedInset = stripTop;
        const expandedStyle = expandedInset === 0 ? null : `padding-top: ${cssLength(expandedInset / scale)};`;
        if (this._expanded.style !== expandedStyle) {
            this._expanded.style = expandedStyle;
            if (this._warmedAt !== undefined) {
                this._expanded.pages.forEach(page => page.markCold());
                this._scheduleWarm();
            }
        }
        let size, view;
        switch (presentation) {
        case 'expanded': {
            const header = this._expandedHeader();
            size = {
                width: this._expanded.preferredWidth,
                height: header + (this._expanded.pageHeight + BOTTOM_PADDING) * scale,
                radius: EXPANDED_RADIUS * scale,
                // Whole pixels at any Text Size: the body, and the cards in it, then sit on whole pixels too.
                shoulder: gap === null ? Math.round(EXPANDED_SHOULDER * scale) : 0,
                gap: gap ?? undefined,
            };
            view = this._expanded;
            break;
        }
        case 'bar':
            size = {
                width: stripWidth + 2 * stripPadding,
                height: stripTop + stripHeight + Math.round(HANDLE_HEIGHT * scale),
                radius: STRIP_RADIUS * scale,
                shoulder: gap === null ? Math.round(PEEK_SHOULDER * scale) : 0,
                gap: gap ?? undefined,
            };
            view = this._barView;
            break;
        case 'voice': {
            // Like an alert, it hangs below the bar (or near the top of the screen); a pill's from where it floats.
            const inset = gap ?? (this._blendsIn ? top : PEEK_TOP_GLASS * scale);
            size = {width: this._voice.preferredWidth, height: inset + this._voice.fit(), radius: VOICE_RADIUS * scale,
                shoulder: gap === null ? PEEK_SHOULDER * scale : 0, gap: gap ?? undefined};
            view = this._voice;
            view.style = `padding-top: ${cssLength(inset / scale)};`;
            break;
        }
        case 'peek':
            size = this._peekShape(this._peek, this._onBar);
            view = this._peek;
            break;
        default:
            size = this._compactShape(this._compact, this._onBar);
            view = this._compact;
        }
        // An even width: centred on the display to the pixel, as much room on either side.
        size.width = 2 * Math.round(size.width / 2);
        view.set_size(size.width, size.height);
        if (this._onBar) {
            const pill = this._pillGapOn(true) !== null;
            // Reserve expanded width only for expanded/voice presentations; transient peeks keep compact footprint
            // so volume/notification ticks do not relayout Main.panel on every alert.
            const span = presentation === 'expanded' || presentation === 'voice'
                ? Math.max(this._footprint(this._compact), size.width + (pill ? 0 : 2 * (size.shoulder ?? 0)))
                : this._footprint(this._compact);
            this._topBar.reserveWidth(span);
        }
        this._syncOtherBars();
        this._island.morph(size, view);
        if (this._host) {
            const over = presentation === 'expanded' && this._barOver;
            const shown = over || presentation === 'bar';
            const left = this._host.shown && !shown;
            this._host.shown = shown;
            this._host.overHeader = over;
            this._expanded.headerAway = over;
            // Its menus and the keyboard in it go with it.
            if (left && !this._quickSettings?.held)
                this._host.letGo();
            this._island.placeStrip(shown, {width: over ? size.width - 2 * stripPadding : stripWidth,
                height: stripHeight, top: stripTop});
            this._syncEdge();
        }
        this._expanded.setActive(presentation === 'expanded');
        this._voice.setActive(presentation === 'voice');
        // A new alert under the pointer: its × shows (or not) at once.
        this._syncClose();
        this._syncTint();
        this._renderMirrors();
        if (presentation === 'compact' && this._pointedByTap && !this._island.hovered)
            this._leavePointed();
        // Closed again, it goes to the display in use if that changed meanwhile; or to a copy the pointer went to
        // while it was open (see `_useMirror`).
        const pointed = (presentation === 'compact' || presentation === 'peek') &&
            this._mirrors.find(mirror => mirror.shown && mirror.island.hovered);
        if (pointed)
            this._later('monitor', 0, () => this._useMirror(pointed));
        else if (presentation === 'compact' && this._monitor && this._wantedMonitor() !== this._monitor)
            this._later('monitor', 0, () => this._syncMonitor());
        // Have the helper running before it is needed: starting takes a moment.
        if (presentation === 'expanded' && this._expanded.page === this._shelf)
            this._shelfHelper.prepare();
        this._shelfHelper.sync();
    }

    /** The closed island's size on a display with the top bar (`onBar`) or without, `compact` styled for it. */
    _compactShape(compact, onBar) {
        const scale = uiScale();
        const top = onBar ? this._topBar.height : 0;
        const inBar = onBar && this._insideBar;
        compact.inBar = this._compactInBar(onBar);
        const large = this._settings.get_string('open-size') === 'large';
        compact.large = large;
        const taller = large ? LARGE_TALLER : 0, rounder = large ? LARGE_ROUNDER : 0;
        const gap = this._pillGapOn(onBar);
        if (gap !== null) {
            // A pill: centred in the bar, as far from its bottom as from its top, or PILL_HEIGHT tall off it; round
            // all over (the island caps the radius).
            const body = Math.round(inBar ? Math.max(0, top - gap - PILL_IN_BAR_GAP * scale) : (PILL_HEIGHT + taller) * scale);
            compact.pill = true;
            compact.bodyHeight = body;
            compact.style = `padding-top: ${cssLength(gap / scale)};`;
            return {width: compact.preferredWidth, height: gap + body, radius: body / 2, shoulder: 0, gap,
                split: compact.splitWidth};
        }
        compact.pill = false;
        // Closed inside the bar, it leaves the bar's last few pixels free (Settings); open, it fills the bar.
        // Whole pixels at any Text Size, as the pill's.
        const band = Math.round(top - (inBar ? this._topBar.gap : 0));
        const depth = Math.round((this._settings.get_int('notch-depth') + taller) * scale);
        compact.bodyHeight = inBar ? band : depth;
        const size = {
            width: compact.preferredWidth,
            height: inBar ? band : top + depth,
            radius: ((inBar ? IN_BAR_RADIUS : COMPACT_RADIUS) + rounder) * scale,
            // Whole pixels, so the body between the shoulders is centred to the pixel at any Text Size.
            shoulder: Math.round((inBar ? IN_BAR_SHOULDER : COMPACT_SHOULDER) * scale),
        };
        compact.style = inBar ? null : `padding-top: ${cssLength(top / scale)};`;
        return size;
    }

    /** How much of the top bar `compact`, closed on it, spans: its body and the shoulders flaring from it (a pill has
     * none), in stage px. The bar's items must keep clear of it all (see TopBar `reserveWidth`). Not `onBar`, of the
     * top of a display without GNOME's. */
    _footprint(compact, onBar = true) {
        const pill = this._pillGapOn(onBar) !== null;
        const inBar = this._compactInBar(onBar);
        const shoulder = pill ? 0 : Math.round((inBar ? IN_BAR_SHOULDER : COMPACT_SHOULDER) * uiScale());
        return compact.preferredWidth + 2 * shoulder;
    }

    /** An alert's size on a display with the top bar (`onBar`) or without, `peek` (showing it) styled for it. */
    _peekShape(peek, onBar) {
        const scale = uiScale();
        // Off a black bar its room above counts from the screen's top, as much as below; a pill's from where it floats.
        const gap = this._pillOpenGapOn(onBar);
        const inset = gap ?? this._bandOn(onBar);
        const radius = (gap === null ? PEEK_NOTCH_RADIUS : PEEK_RADIUS) * scale;
        const size = {width: peek.preferredWidth, height: inset + peek.preferredHeight, radius,
            shoulder: gap === null ? PEEK_SHOULDER * scale : 0, gap: gap ?? undefined};
        peek.style = `padding-top: ${cssLength(inset / scale)};`;
        return size;
    }

    /** The copies of the island on other displays show the alert it shows, else the closed island: only the
     * island itself opens. */
    _renderMirrors() {
        for (const mirror of this._mirrors)
            this._renderMirror(mirror);
    }

    /** Whether the copy on `mirror`'s display shows the island's alert: not over a full-screen app there unless
     * Settings show alerts over them; else it rests there for a push alone, as the island does over one. */
    _mirrorShowsAlert(mirror) {
        return this._presentation === 'peek' &&
            (this._settings.get_boolean('alerts-over-fullscreen') || !this._fullscreenOn(mirror.monitor));
    }

    _renderMirror(mirror) {
        if (this._destroying)
            return;
        const onBar = this._isOnBar(mirror.monitor);
        const alert = this._mirrorShowsAlert(mirror);
        const view = alert ? mirror.peek : mirror.compact;
        mirror.compact.inBar = this._compactInBar(onBar);
        mirror.island.pillGap = this._pillGapOn(onBar);
        const size = alert ? this._peekShape(view, onBar) : this._compactShape(view, onBar);
        size.width = 2 * Math.round(size.width / 2);
        view.set_size(size.width, size.height);
        if (onBar && mirror.shown)
            this._topBar.reserveWidth(this._footprint(mirror.compact));
        this._syncOtherBars();
        mirror.island.morph(size, view);
        this._tintMirror(mirror);
    }

    /** A copy glows with the alert it shows, as the island does (see `_syncTint`). */
    _tintMirror(mirror) {
        const alert = this._presentation === 'peek' && this._alert?.glow ? this._alert : null;
        if (alert === mirror.glowAlert)
            return;
        mirror.glowAlert = alert;
        const island = mirror.island;
        island.breathing = false;
        island.setTint(alert?.glow ?? null, 'aura');
        if (alert?.sticky)
            island.setTintMotion(ALERT_GLOW_TIME, ALERT_GLOW_LEVEL);
        else if (alert)
            island.pulseTint(ALERT_GLOW_TIME, ALERT_GLOW_LEVEL);
        island.breathing = Boolean(alert?.sticky);
    }

    /** Lays out ahead, closed and a step at a time, what the frames showing it would otherwise style and lay
     * out: the pages changed out of sight, and with `all` the alert and voice views. */
    _warmUp(all) {
        const island = this._island;
        const expanded = this._expanded;
        this._warmHeld = null;
        if (!island.mapped)
            return;
        // Every page shown in the tabs, one per step once the island rests closed (as 1.8.2): a page opened for
        // the first time is then not built in the frames the island grows in.
        const pages = expanded.pages.filter(page => page.cold && !page.hidden);
        // The voice view only while the assistant is turned on.
        const steps = [];
        if (all) {
            // Each alert view shown with a ring alert's parts until the next step: a frame lays them out. Those of
            // the copies on other displays too, but on the island's own (hidden, nothing is laid out there).
            const peeks = [...this._peeks.map(peek => [island, peek]),
                ...this._mirrors.filter(mirror => mirror.island.visible).flatMap(mirror => mirror.peeks.map(peek => [mirror.island, peek]))];
            // A copy goes with its display, maybe between two steps.
            const kept = owner => owner === island || this._mirrors.some(mirror => mirror.island === owner);
            for (const [owner, peek] of peeks) {
                steps.push(() => kept(owner) && owner.warmView(peek, true) && peek.setAlert(WARM_ALERT, null, {fresh: true}));
                steps.push(() => kept(owner) && owner.warmView(peek, false));
            }
            if (this._voiceBound)
                steps.push(() => island.warmView(this._voice, true) && island.warmView(this._voice, false));
        }
        // The conversation, when it changed: laid out ahead, a frame given to it, so opening the assistant on it
        // (the ✦) builds none of it in the frames the island grows in.
        if (this._voiceBound && this._chatCold && this._history.length) {
            steps.push(() => {
                this._voice.setHistory(this._history);
                this._voice.warmChat(true);
                this._chatWarming = island.warmView(this._voice, true);
            });
            steps.push(() => {
                if (this._chatWarming)
                    island.warmView(this._voice, false);
                this._voice.warmChat(false);
                this._chatWarming = false;
                this._chatCold = false;
            });
        }
        if (pages.length || all) {
            steps.push(() => {
                this._warmShown = island.warmView(expanded, true);
                expanded.warmTabs();
            });
            // Each page stays shown until the next step, so a frame lays it out too.
            pages.forEach((page, i) => steps.push(() => {
                if (!this._warmShown)
                    return;
                if (i)
                    expanded.warmPage(pages[i - 1], false);
                expanded.warmPage(page, true);
            }));
            steps.push(() => this._putAwayWarm());
        }
        const next = () => {
            // Opened meanwhile: it starts again once the island is closed (see `_render`), not polled meanwhile.
            if (this._presentation !== 'compact') {
                this._warmHeld = all;
                return;
            }
            steps.shift()?.();
            if (steps.length) {
                this._later('warm', WARM_STEP_MS, next);
                return;
            }
            this._warmedAt = GLib.get_monotonic_time() / 1000;
            if (all)
                this._viewsWarm = true;
            this._gcDirty = true;
            this._scheduleIdleGc();
            this._scheduleWarm();
        };
        next();
    }

    /** Reclaims dead GJS/GObject wrappers once after settling closed, with zero idle polling. */
    _scheduleIdleGc() {
        if (!this._gcDirty || this._presentation !== 'compact' || this._timeouts.has('idle-gc'))
            return;
        this._later('idle-gc', IDLE_GC_MS, () => {
            if (this._presentation !== 'compact' || !this._gcDirty)
                return;
            this._gcDirty = false;
            System.gc();
        });
    }

    /** Hides what `_warmUp` showed out of sight. */
    _putAwayWarm() {
        if (!this._warmShown)
            return;
        this._warmShown = false;
        this._expanded.hideWarmPages();
        this._island.warmView(this._expanded, false);
    }

    /** Lays out the pages that changed out of sight, once the island has rested closed a while. */
    _scheduleWarm() {
        const chat = this._voiceBound && this._chatCold && this._history.length > 0;
        if (this._presentation !== 'compact' || !this._island.mapped || this._timeouts.has('warm') ||
            !(chat || this._expanded.pages.some(page => page.cold && !page.hidden)))
            return;
        const sinceLast = GLib.get_monotonic_time() / 1000 - (this._warmedAt ?? -Infinity);
        this._later('warm', Math.max(paced(WARM_AFTER_CLOSE_MS), WARM_GAP_MS - sinceLast), () => this._warmUp(false));
    }

    /** The assistant's shape and colours, from Settings (see bot.js). */
    _readBotLook() {
        const shape = this._settings.get_string('bot-shape');
        return {shape, palette: paletteFor(this._settings.get_string('bot-color'), this._settings.get_string('bot-glow'), shape)};
    }

    /** Settings changed the bot: the voice view and the island's glow follow. */
    _syncBotLook() {
        this._botLook = this._readBotLook();
        this._voice.look = this._botLook;
        this._voice.chatLook = this._botLook;
        this._syncTint();
    }

    /** The island's colours for what it shows: the bot's glow, an alert's, or the open page's tint. */
    _syncTint() {
        const expanded = this._presentation === 'expanded';
        const voice = this._presentation === 'voice';
        // An alert that asks or tells what an agent did glows in its colours, still: drawn once.
        const glow = this._presentation === 'peek' ? this._alert?.glow : null;
        const tint = voice ? this._botLook.palette.glow : glow ?? (expanded ? this._expanded.tint : null);
        const style = voice || glow ? 'aura' : expanded ? this._expanded.tintStyle : null;
        const newGlow = Boolean(glow) && this._alert !== this._glowAlert;
        this._glowAlert = glow ? this._alert : null;
        if (tint !== this._tint || style !== this._tintStyle) {
            this._tint = tint;
            this._tintStyle = style;
            this._island.setTint(tint, style);
        }
        // One that waits for an answer breathes; one that tells something is done lights up once.
        if (newGlow) {
            // A second ask breathes again from the start.
            this._island.breathing = false;
            if (this._alert.sticky)
                this._island.setTintMotion(ALERT_GLOW_TIME, ALERT_GLOW_LEVEL);
            else
                this._island.pulseTint(ALERT_GLOW_TIME, ALERT_GLOW_LEVEL);
        }
        this._island.breathing = Boolean(glow && this._alert?.sticky);
    }

    // Pointer

    /** Whether the pointer is on the island as a hover: not one it grew under that has not moved since. */
    get _pointerOn() {
        return this._island.hovered && !this._hoverUnmoved;
    }

    /** The pointer came or went: holds or times out alerts and answers, and opens or closes the island. */
    _onHoverChanged(moved = false) {
        // With copies, the island stays on the display the pointer is on it in, until the pointer leaves.
        if (this._island.hovered && this._mirrors.length) {
            this._pointedMonitor = this._monitor;
            this._pointedByTap = false;
        }
        else if (!this._island.hovered)
            this._leavePointed();
        // Under the pointer, a hidden island comes back; away, its time to hide starts. One a push brought back
        // counts as hidden until the pointer is on it.
        const wasHidden = this._autoHidden || (this._island.hovered && this._pushed.delete(this._island));
        const wasTab = this._island.tabbed;
        if (!this._island.hovered)
            this._cancel('tab-open');
        // Resting as the small tab, the pointer on it opens it in one move, never by way of the closed island; once
        // it stays TAB_REST_MS, so a pointer only passing along the top edge goes on by.
        if (wasTab && wasHidden && this._island.hovered && !this._expandWanted &&
            this._settings.get_string('open-on') === 'hover' && !this._alertHoldsHover) {
            this._later('tab-open', TAB_REST_MS, () => {
                if (!this._island.hovered || this._expandWanted)
                    return;
                this._syncAutoHide();
                this._stopRevealWait();
                this._hoverUnmoved = false;
                this._cancel('hover');
                this._syncClose();
                if (this._voiceWorking)
                    this._reopenVoice({byHover: true});
                else
                    this._openAt(global.get_pointer());
            });
            return;
        }
        this._syncAutoHide();
        this._stopRevealWait();
        this._syncEdge();
        // Brought back by the pointer, it only shows: it opens once the pointer moves on it and rests again.
        if (wasHidden && !this._autoHidden && this._island.hovered && !this._expandWanted) {
            this._hoverUnmoved = true;
            this._hoverOnIslandMove(global.get_pointer());
            return;
        }
        const unmoved = this._hoverUnmoved;
        this._hoverUnmoved = false;
        this._cancel('hover');
        // Grown under a still pointer is no hover yet: it counts once the pointer moves (see `_hoverOnMove`).
        if (this._island.hovered && !moved && this._island.changedUnderPointer && !this._expandWanted) {
            this._hoverUnmoved = true;
            this._hoverOnMove(global.get_pointer());
            return;
        }
        if (!this._island.hovered && unmoved && !this._expandWanted)
            return;
        this._syncClose();
        // An answer stays while the pointer is on it, and as long again once it leaves. Peeked at by hovering
        // while it works, it goes back to the background as the pointer leaves.
        if (this._voiceOpen) {
            if (this._island.hovered) {
                this._cancel('voice-close');
                this._cancel('collapse');
            } else if (this._voicePeeked) {
                // Answered meanwhile, it closes on its own time instead (see `_onAssistant`).
                this._later('collapse', COLLAPSE_DELAY_MS, () => this._voicePeeked && this.collapse());
            } else {
                this._scheduleVoiceClose(Math.min(this._voiceCloseMs, VOICE_LEAVE_MS));
            }
            return;
        }
        // An alert waits while the pointer is on it, as a notification should; not the volume's.
        if (this._alert && !this._alert.transient && this._presentation === 'peek') {
            if (this._island.hovered)
                this._cancel('alert');
            // One that waits for an answer (Allow) or a reminder (Join) keeps its own time; a notification goes
            // soon, its button with it, as one without does.
            else if (this._alert.sticky || this._alert.actions?.length || (this._alert.action && this._alert.kind !== 'notification'))
                this._timeAlert();
            else
                this._later('alert', Math.min(ALERT_LEAVE_MS, this._alert.duration ?? ALERT_LEAVE_MS),
                    () => this._dismissAlert(true));
        }
        if (this._island.hovered) {
            this._cancel('collapse');
            this._leaveBarOver();
            if (!this._expandWanted && this._settings.get_string('open-on') === 'hover' && !this._alertHoldsHover)
                this._expandOnRest();
        } else {
            this._cancel('expand');
            this._stillAt = null;
            if (!this._expandWanted || this._keyboardGrab)
                return;
            // Shrinking under a still pointer is no reason to close: wait until it moves.
            if (this._island.changedUnderPointer)
                this._collapseOnMove(global.get_pointer());
            else
                this._later('collapse', COLLAPSE_DELAY_MS, () => {
                    // An item's tooltip that closes as the pointer leaves it has GNOME tell of a leave into it after
                    // the pointer is already back on the island, and of nothing since.
                    this._island.syncHover();
                    if (!this._island.hovered)
                        this._collapseUnlessHeld();
                });
        }
    }

    /** Opened by hovering and only showing its work: the pointer leaving puts it back in the background. Once
     * used (the conversation, typing, a click that took the keyboard) it stays. */
    get _voicePeeked() {
        return this._voiceByHover && VOICE_WORKING.includes(this._voice.phase) && !this._voice.chatOpen && !this._keyboardGrab;
    }

    /** Under the pointer, the × on an answer, and on an alert that hovering doesn't open (see `_expandOnRest`). */
    _syncClose() {
        const on = this._pointerOn;
        this._voice.pointerOn = on && this._presentation === 'voice';
        const opens = this._settings.get_string('open-on') === 'hover' && !this._alertHoldsHover;
        this._peek.showClose(on && this._presentation === 'peek' && !opens);
    }

    /** An alert with buttons (Join, Allow…), or one that opens no page (the assistant's answer), is on show: the
     * pointer goes there to press or read it, not to open the island. */
    get _alertHoldsHover() {
        const alert = this._alert;
        return this._presentation === 'peek' &&
            Boolean(alert?.action || alert?.actions?.length || (alert?.onActivate && !this._alertPage));
    }

    /** The page the alert shown opens, unless that page is left out in Settings. */
    get _alertPage() {
        const page = this._alert?.page;
        return page && !this._expanded.pageNamed(page)?.hidden ? page : null;
    }

    // Opens once the pointer rests on the island, so passing over it along the top bar opens nothing.
    _expandOnRest() {
        const [x, y] = global.get_pointer();
        const rest = restBeforeOpening({delay: this._settings.get_int('hover-delay'), overIcons: Boolean(this._pins?.hovered)});
        this._later('expand', rest, () => {
            // Nor an alert held aside (see `AlertSwipe`): the pointer resting there is still dragging it.
            if (this._alertHoldsHover || this._alertSwipe.busy || this._host?.menuAtPin)
                return;
            const [nowX, nowY] = global.get_pointer();
            // The assistant still at work: its progress, rather than the pages (as a click does).
            const rested = Math.hypot(nowX - x, nowY - y) <= px(REST_DISTANCE_PX);
            if (rested && this._voiceWorking)
                this._reopenVoice({byHover: true});
            else if (rested)
                this._openAt([nowX, nowY]);
            else if (this._island.hovered)
                this._expandOnRest();
        });
    }

    // As `_hoverOnMove`, by the island's own motion: nothing runs while the pointer rests on it at the top.
    _hoverOnIslandMove([x, y]) {
        this._revealMotion = this._island.connect('motion-event', () => {
            const [nowX, nowY] = global.get_pointer();
            if (Math.hypot(nowX - x, nowY - y) > px(REST_DISTANCE_PX)) {
                this._stopRevealWait();
                this._onHoverChanged(true);
            }
            return Clutter.EVENT_PROPAGATE;
        });
    }

    /** Stops waiting for the pointer to move on the island (see `_hoverOnIslandMove`, `_hoverOnMove`). */
    _stopRevealWait() {
        if (this._revealMotion)
            this._island.disconnect(this._revealMotion);
        this._revealMotion = 0;
    }

    // Counts the pointer on the island as a hover once it moves from `[x, y]`, looked at every MOVE_CHECK_MS from
    // `since`.
    _hoverOnMove([x, y], since = GLib.get_monotonic_time()) {
        this._revealMotion = this._island.connect('motion-event', () => {
            this._stopRevealWait();
            const waited = (GLib.get_monotonic_time() - since) / 1000;
            this._later('hover', Math.ceil(MOVE_CHECK_MS - waited % MOVE_CHECK_MS), () => {
                const [nowX, nowY] = global.get_pointer();
                if (Math.hypot(nowX - x, nowY - y) > px(REST_DISTANCE_PX))
                    this._onHoverChanged(true);
                else
                    this._hoverOnMove([x, y], since);
            });
            return Clutter.EVENT_PROPAGATE;
        });
    }

    // Closes after the pointer, outside the island, moves away from `[x, y]`, or has rested there a while.
    _collapseOnMove([x, y], waited = 0) {
        this._later('collapse', MOVE_CHECK_MS, () => {
            const [nowX, nowY] = global.get_pointer();
            if (Math.hypot(nowX - x, nowY - y) > px(2) || waited >= STILL_OUTSIDE_MS)
                this._later('collapse', COLLAPSE_DELAY_MS, () => this._collapseUnlessHeld());
            else
                this._collapseOnMove([x, y], waited + MOVE_CHECK_MS);
        });
    }

    /** Closes, unless the pointer is on the shelf helper's window over the island, or the lyrics are pinned open. */
    _collapseUnlessHeld() {
        if (this._quickSettings?.held)
            return;
        // The shelf helper window covers the island; the pointer may be on it.
        if (this._shelfHelper.containsPointer()) {
            this._later('collapse', COLLAPSE_DELAY_MS, () => this._collapseUnlessHeld());
            return;
        }
        // A menu hangs from the bar in the island, or the keyboard is in it: heard of as it lets go (`_releaseBar`).
        if (this._host?.shown && (this._host.menuOpen || this._host.focused))
            return;
        // Pinned: it stays until unpinned, Esc or a click elsewhere while it holds the keyboard, or an alert. One that
        // came while the pointer was on it waits only until the pointer leaves, never as long as the pin lasts.
        if (this._lyricsHeld && !this._queue.some(alert => !alert.transient))
            return;
        this.collapse();
    }

    /** Whether the open island stays open on the pinned lyrics (#62), the pointer away or not. */
    get _lyricsHeld() {
        return this._expandWanted && !this._barOnly && !this._voiceOpen && this._expanded.page?.name === 'music' &&
            this._expanded.page.holdsOpen;
    }

    /** The lyrics pinned or let go: pinned, the keyboard is let go (the windows below are worked in meanwhile); let
     * go with the pointer away, it closes as the pointer leaving would have. */
    _onLyricsHold() {
        if (this._lyricsHeld) {
            if (this._keyboardGrab)
                this._setKeyboard(false);
            return;
        }
        if (this._expandWanted && !this._voiceOpen && !this._keyboardGrab && !this._island.hovered) {
            // Still pinned, only no song just now (one ended, the next not yet told): the pin waits for it.
            const music = this._expanded.pageNamed('music');
            const between = this._expanded.page === music && music?.waitsForSong;
            this._later('collapse', between ? PINNED_GAP_MS : COLLAPSE_DELAY_MS, () => this._collapseUnlessHeld());
        }
    }

    /** The page of the closed island's sign under the pointer (the timer, the song, the call, the bell), if it has
     * one to open: a click there opens that page rather than the one the island would pick. */
    _pagePointedAt() {
        const name = this._compact.pageUnder(...global.get_pointer());
        return name && this._expanded.pageNamed(name) && !this._expanded.pageNamed(name).hidden ? name : null;
    }

    /** What a click on the closed island does: an alert's own action, or else the island opens. */
    _openFromClosed() {
        // Clicking a notification opens it, like GNOME's banner did.
        if (!this._expandWanted && this._alert?.onActivate) {
            // Done with: the assistant it may open puts it back in line no more.
            this._alert.answered = true;
            this._alert.onActivate();
            this._dismissAlert(true);
            return Clutter.EVENT_STOP;
        }
        // isled down: why the island can do little, and how to fix it, rather than the pages.
        if (!this._expandWanted && this._compact.serviceDown) {
            this._post(Alerts.serviceDown(() => this._daemon.start()));
            return Clutter.EVENT_STOP;
        }
        // The assistant still at work: its progress, rather than the pages.
        if (!this._expandWanted && this._voiceWorking) {
            this._reopenVoice();
            return Clutter.EVENT_STOP;
        }
        if (!this._expandWanted) {
            // A sign of the closed island leads to its page; else, where hovering opens it, a click asks for the whole of
            // it, and otherwise the click is what hovering would be.
            const page = this._pagePointedAt();
            if (page)
                this.expand(page);
            else
                this._openAt(null, {click: this._settings.get_string('open-on') === 'hover'});
            return Clutter.EVENT_STOP;
        }
        return Clutter.EVENT_PROPAGATE;
    }

    /** Opens the closed island from the pointer at `point` (null for its middle): with GNOME's bar in it, that bar
     * alone or the pages, as the part pointed at and Settings say (see `openTarget`). An alert opens its page. */
    _openAt(point, {click = false} = {}) {
        const page = point && !this._alert ? this._pins?.page : null;
        if (page) {
            this._openPage(page);
            return;
        }
        const actor = point && this._pins ? global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, point[0], point[1]) : null;
        const zone = this._pins?.contains(actor) ? 'icons' : 'middle';
        const mode = this._host && !this._alert ? this._hostMode : null;
        if (openTarget({mode, zone, click}) === 'bar')
            this.showBar();
        else
            this.expand();
    }

    /** Over an alert, a swipe up puts it away and a swipe down opens it, as on a phone. */
    _onAlertScroll(event) {
        if (this._presentation !== 'peek' || !this._alert || this._expandWanted)
            return Clutter.EVENT_PROPAGATE;
        // The volume the wheel is turning there: more of it.
        if (this._host && this._alert.key === 'osd')
            return this._turnVolume(event);
        const step = this._swipeStep(event);
        if (step === null)
            return Clutter.EVENT_PROPAGATE;
        // Content scrolls down with fingers moving up (and a wheel turned down): the alert goes up and away.
        if (step > 0)
            this._dismissAlert(true);
        else if (step < 0)
            this._openFromClosed();
        return Clutter.EVENT_STOP;
    }

    /** With GNOME's bar in the island, the wheel over the closed island, or beside the bar shown alone, is the volume's. */
    _onHostScroll(event) {
        if (!this._host || (this._presentation !== 'bar' && this._presentation !== 'compact'))
            return Clutter.EVENT_PROPAGATE;
        return this._turnVolume(event);
    }

    /** The pointer moved on from where it used the pinned icons: resting on the island opens it again. */
    _syncStillAt() {
        if (!this._stillAt)
            return;
        const [x, y] = global.get_pointer();
        if (Math.hypot(x - this._stillAt[0], y - this._stillAt[1]) <= px(REST_DISTANCE_PX))
            return;
        this._stillAt = null;
        if (this._island.hovered && !this._expandWanted && this._settings.get_string('open-on') === 'hover')
            this._expandOnRest();
    }

    /** Turns the volume by a wheel or touchpad `event`, up for louder. The closed island then shows the level, and only
     * opens under the pointer after it. */
    _turnVolume(event) {
        // The click-style copies of a smooth scroll count once, as the smooth one; not all are marked as copies.
        const smooth = event.get_scroll_direction() === Clutter.ScrollDirection.SMOOTH;
        this._smoothWheel ||= smooth;
        if (event.get_flags() & Clutter.EventFlags.POINTER_EMULATED || (this._smoothWheel && !smooth))
            return Clutter.EVENT_STOP;
        let notches;
        switch (event.get_scroll_direction()) {
        case Clutter.ScrollDirection.UP:
            notches = 1;
            break;
        case Clutter.ScrollDirection.DOWN:
            notches = -1;
            break;
        case Clutter.ScrollDirection.SMOOTH:
            notches = -event.get_scroll_delta()[1];
            break;
        default:
            return Clutter.EVENT_PROPAGATE;
        }
        if (!notches)
            return Clutter.EVENT_STOP;
        if (!this._expandWanted && this._pins.hovered) {
            this._stillAt = global.get_pointer();
            this._cancel('expand');
        }
        if (!this._host.changeVolume(notches * WHEEL_VOLUME))
            return Clutter.EVENT_PROPAGATE;
        if (!this._expandWanted && !this._stillAt && this._settings.get_string('open-on') === 'hover') {
            this._later('expand', WHEEL_REST_MS, () => {
                if (this._island.hovered && !this._expandWanted && !this._voiceOpen)
                    this._expandOnRest();
            });
        }
        return Clutter.EVENT_STOP;
    }

    /** Which way `event` scrolls: 1 down, -1 up, 0 for a swipe not far enough yet (or already counted), null for
     * sideways. */
    _swipeStep(event) {
        let step;
        switch (event.get_scroll_direction()) {
        case Clutter.ScrollDirection.UP:
            step = -1;
            break;
        case Clutter.ScrollDirection.DOWN:
            step = 1;
            break;
        case Clutter.ScrollDirection.SMOOTH: {
            const now = GLib.get_monotonic_time() / 1000;
            if (now - (this._swipe?.at ?? 0) > SWIPE_GAP_MS)
                this._swipe = {dy: 0, done: false};
            this._swipe.at = now;
            this._swipe.dy += event.get_scroll_delta()[1];
            if (this._swipe.done || Math.abs(this._swipe.dy) < ALERT_SWIPE)
                return 0;
            // Once a swipe, however far it goes.
            this._swipe.done = true;
            step = Math.sign(this._swipe.dy);
            break;
        }
        default:
            return null;
        }
        // The click-style copies of a smooth scroll count once, as the smooth one.
        return event.get_flags() & Clutter.EventFlags.POINTER_EMULATED ? 0 : step;
    }

    /** A press on a text field takes the keyboard first, then puts the field back in focus: the grab moves focus
     * to the island. Pages can't ask from the field's own press, which GNOME 50 gives its gestures instead. */
    _onFieldPress(event) {
        const type = event.type();
        if (!(type === Clutter.EventType.TOUCH_BEGIN ||
            (type === Clutter.EventType.BUTTON_PRESS && event.get_button() === Clutter.BUTTON_PRIMARY)))
            return Clutter.EVENT_PROPAGATE;
        // The field or its text, not its icons (the calendar's chip, the assistant's Send).
        const actor = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, ...event.get_coords());
        const entry = actor instanceof St.Entry ? actor : actor?.get_parent();
        if (!(entry instanceof St.Entry) || (actor !== entry && actor !== entry.clutter_text) ||
            !entry.clutter_text.reactive || !this._island.contains(entry))
            return Clutter.EVENT_PROPAGATE;
        if (!this._keyboardGrab)
            this._setKeyboard(true);
        // Also from one field to another while typing: a Timer length, not editable until focused, takes no press.
        if (this._keyboardGrab && !entry.clutter_text.has_key_focus())
            entry.clutter_text.grab_key_focus();
        return Clutter.EVENT_PROPAGATE;
    }

    /** A tap is a primary click, but for a button's own; opened by one, a tap elsewhere closes it. */
    _onTap(event) {
        if (event.type() !== Clutter.EventType.TOUCH_END)
            return Clutter.EVENT_PROPAGATE;
        for (let actor = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, ...event.get_coords());
            actor && actor !== this._island; actor = actor.get_parent()) {
            if (actor instanceof St.Button)
                return Clutter.EVENT_PROPAGATE;
        }
        const wasOpen = this._expandWanted;
        const result = this._onClick(event, Clutter.BUTTON_PRIMARY);
        if (!wasOpen && this._expandWanted && !this._keyboardGrab)
            this._holdOpen();
        return result;
    }

    /** Left opens or acts, middle plays or pauses, right puts an alert away or brings the call or player forward. */
    _onClick(event, button = event.get_button()) {
        // Released off the island: the press outside that ended typing (see `_setKeyboard`) comes back here.
        const pressed = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, ...event.get_coords());
        if (!this._shelfHelper.containsPointer() && !this._island.contains(pressed))
            return Clutter.EVENT_STOP;
        // GNOME's bar in the island, and the icons pinned from it, take their own clicks.
        if (pressed && (this._host?.strip.contains(pressed) || this._pins?.contains(pressed)))
            return Clutter.EVENT_PROPAGATE;
        // A click puts an answer away; the face and the Sign in button take their own clicks.
        if (this._voiceOpen) {
            // Peeked at by hovering while it works, a click keeps it open, Esc putting it back.
            if (this._voicePeeked) {
                this._voiceByHover = false;
                this._setKeyboard(true);
            }
            if (!this._voiceAnswered || this._voice.chatOpen)
                return Clutter.EVENT_PROPAGATE;
            this.collapse();
            return Clutter.EVENT_STOP;
        }
        switch (button) {
        case Clutter.BUTTON_PRIMARY:
            return this._openFromClosed();
        case Clutter.BUTTON_MIDDLE:
            // Nothing playing, nothing to play or pause (isled would refuse it).
            if (Playback.hasTrack(this._daemon.state.nowPlaying))
                this._daemon.call('media', 'PlayPause');
            return Clutter.EVENT_STOP;
        case Clutter.BUTTON_SECONDARY:
            // On an alert: puts it away without opening what it is about.
            if (!this._expandWanted && this._alert) {
                this._dismissAlert(true);
                return Clutter.EVENT_STOP;
            }
            // Brings the call, or else the music player, to the front from the closed island
            // (the open one has its own controls, cards and fields).
            if (this._expandWanted)
                return Clutter.EVENT_PROPAGATE;
            if (this._call.active) {
                this._call.raise();
                return Clutter.EVENT_STOP;
            }
            if (!Playback.showsClosed(this._daemon.state.nowPlaying))
                return Clutter.EVENT_PROPAGATE;
            this.collapse();
            this._daemon.call('media', 'Raise');
            return Clutter.EVENT_STOP;
        default:
            return Clutter.EVENT_PROPAGATE;
        }
    }

    /** Opens the island, on `pageName` or the most useful page. */
    expand(pageName = null) {
        // An action finishing after Isle was turned off.
        if (this._destroying)
            return;
        // A close still pending (the pointer just left) would shut it again.
        this._cancel('expand');
        this._cancel('collapse');
        const target = pageName ?? this._alertPage ?? this._defaultPage();
        if (target)
            this._expanded.showPage(target, {animate: this._presentation === 'expanded'});
        this._openedAtEdge = !this._expandWanted;
        this._barOnly = this._barOver = false;
        this._takeOver();
    }

    /** Shows GNOME's bar: in the place of the open island's header, or else alone. */
    showBar() {
        if (this._destroying || !this._host)
            return;
        this._cancel('expand');
        this._cancel('collapse');
        this._cancel('header-back');
        if (this._presentation === 'expanded') {
            this._barOver = this._barWidened = true;
            this._render();
            return;
        }
        this._barOnly = true;
        this._unpinLyrics();
        this._takeOver();
    }

    /** The open island's header back in its place. */
    _hideBarOver() {
        this._cancel('header-back');
        if (!this._barOver)
            return;
        this._barOver = false;
        this._render();
    }

    /** The pointer went from the bar down to the pages: the header comes back, unless a menu hangs from the bar or the
     * keyboard is in it. Off the island, that closes instead. */
    _leaveBarOver() {
        this._cancel('header-back');
        const strip = this._host?.strip;
        if (!this._barOver || !strip || strip.hover)
            return;
        this._later('header-back', this._settings.get_int('bar-back'), () => {
            if (this._barOver && !strip.hover && this._island.hovered && !this._host.menuOpen && !this._host.focused)
                this._hideBarOver();
        });
    }

    /** Counts the time the pointer stays at the open island's top edge, after which GNOME's bar takes the header's
     * place (see `edgeHold`); moved away, it is put back. */
    _syncEdge() {
        if (!this._host)
            return;
        const [, y, buttons] = global.get_pointer();
        const gap = this._pillOpenGapOn(this._onBar);
        const edge = (this._monitor?.y ?? 0) + (gap === null ? 0 : gap) + EDGE_PX * uiScale();
        const atEdge = this._presentation === 'expanded' && this._island.hovered && y < edge;
        if (!atEdge && this._presentation === 'expanded')
            this._openedAtEdge = false;
        const ms = edgeHold({hold: this._settings.get_int('bar-hold'), atEdge, shown: this._barOver,
            pressed: Boolean(buttons & Clutter.ModifierType.BUTTON1_MASK), opened: this._openedAtEdge});
        if (ms === null) {
            if (this._timeouts.has('edge'))
                this._expanded.holdEdge(0);
            this._cancel('edge');
            return;
        }
        if (this._timeouts.has('edge'))
            return;
        this._expanded.holdEdge(ms);
        this._later('edge', ms, () => {
            this._expanded.holdEdge(0);
            this.showBar();
        });
    }

    /** The open island, whatever it shows, in place of the alert or the assistant on screen. */
    _takeOver() {
        // Opening the island takes over from the alert being shown; one asking for an answer waits its turn.
        if (this._alert?.key?.startsWith('agent-ask:') || this._alert?.key?.startsWith('task-ask:'))
            this._shelveAlert();
        else
            this._dismissAlert(false);
        this._expandWanted = true;
        // Closed once it is open, a command still waiting for Run or Deny waits its turn as an alert.
        if (this._voiceOpen)
            this._closeVoice();
        // A squeezed box (the island open over it) grows without a new width: measured again as the island opens.
        this._syncExpandedRoom();
        this._render();
    }

    /** Closes the open island or the assistant, then shows what waited. */
    collapse() {
        if (this._destroying)
            return;
        this._cancel('collapse');
        this._setKeyboard(false);
        // Once closed and settled, what changed meanwhile is laid out for next time (see `_warmUp`); the
        // alert and voice views keep their layout, unless the theme changed.
        this._later('warm', paced(WARM_AFTER_CLOSE_MS), () => this._warmUp(!this._viewsWarm));
        if (this._voiceOpen) {
            this._closeVoice();
            this._nextAlert();
            return;
        }
        if (!this._expandWanted)
            return;
        this._expandWanted = false;
        this._barOver = this._barWidened = false;
        this._unpinLyrics();
        this._nextAlert();
    }

    /** Closed, the lyrics' pin is let go: it holds them open only until then. */
    _unpinLyrics() {
        const music = this._expanded.pageNamed('music');
        if (music)
            music.pinned = false;
    }

    /** The page to open on: the one picked lately by hand, else the call or unseen notifications, else Home (which
     * shows the music and the timer too); without Home, one with something live, else the first. */
    _defaultPage() {
        if (Date.now() - this._pagePickedAt < PAGE_MEMORY_MS)
            return null; // stay on the current page
        const home = this._expanded.pageNamed('home');
        const live = home?.available ? URGENT_PAGES : DEFAULT_PAGE_ORDER;
        const page = live.map(name => this._expanded.pageNamed(name)).find(p => p?.available && p.relevant) ??
            (home?.available ? home : null);
        return page?.name ?? this._expanded.pages.find(p => p.available)?.name ?? null;
    }

    // Keyboard

    // Super+V (GNOME's calendar shortcut, taken over) opens the clipboard history, search ready, or the Calendar page
    // (Settings), and holds the island open without the pointer; Super+V again, Esc or a click elsewhere closes it.
    _toggleFromKeyboard(page = 'clipboard') {
        // Hidden by a fullscreen window, it would take the keyboard unseen.
        if (!this._island.visible)
            return;
        const pageName = page === 'clipboard' ? 'shelf' : page;
        // A page's own shortcut while it has no tab (Devices with none connected, a page left out): nothing to open.
        if (pageName && !this._expanded.pageNamed(pageName)?.available)
            return;
        if (this._presentation === 'expanded' && this._keyboardGrab) {
            // Open on that page (or on any, with no page asked for), it closes; on another, it turns to that one.
            if (!pageName || this._expanded.page === this._expanded.pageNamed(pageName)) {
                this.collapse();
                return;
            }
        }
        if (page !== 'clipboard') {
            this.expand(pageName);
            this._holdOpen();
            return;
        }
        this._shelf.showTab('clipboard');
        this.expand('shelf');
        this._holdOpen();
        if (this._keyboardGrab)
            this._shelf.showTab('clipboard', {focusSearch: true});
    }

    /** Turns the open island's tabs from the keyboard (see the key handler); whether `event` did. */
    _pageKey(event) {
        const state = event.get_state();
        if (!(state & Clutter.ModifierType.CONTROL_MASK) || state & (Clutter.ModifierType.MOD1_MASK | Clutter.ModifierType.SUPER_MASK))
            return false;
        const key = event.get_key_symbol();
        const back = Boolean(state & Clutter.ModifierType.SHIFT_MASK);
        if (key === Clutter.KEY_Tab || key === Clutter.KEY_ISO_Left_Tab)
            this._expanded.stepPage(back || key === Clutter.KEY_ISO_Left_Tab ? -1 : 1);
        else if (key === Clutter.KEY_Page_Down || key === Clutter.KEY_Page_Up)
            this._expanded.stepPage(key === Clutter.KEY_Page_Down ? 1 : -1);
        else if (key >= Clutter.KEY_1 && key <= Clutter.KEY_9 && !back)
            this._expanded.showTab(key - Clutter.KEY_1 + 1);
        else
            return false;
        return true;
    }

    /** Each page's own shortcut (Settings), bound once: GNOME follows a key set or cleared later. They open the
     * island on that page as Super+V does (see `_toggleFromKeyboard`); none is set at first. */
    _bindPageShortcuts() {
        for (const page of SHORTCUT_PAGES) {
            Main.wm.addKeybinding(`shortcut-${page}`, this._settings, Meta.KeyBindingFlags.IGNORE_AUTOREPEAT,
                Shell.ActionMode.NORMAL | Shell.ActionMode.OVERVIEW | Shell.ActionMode.POPUP,
                () => this._toggleFromKeyboard(page));
        }
        this._pageShortcutsBound = true;
    }

    _unbindPageShortcuts() {
        if (!this._pageShortcutsBound)
            return;
        for (const page of SHORTCUT_PAGES)
            Main.wm.removeKeybinding(`shortcut-${page}`);
        this._pageShortcutsBound = false;
    }

    /** Opened without the pointer, it takes the keyboard: Esc or a click elsewhere closes it. */
    _holdOpen() {
        this._setKeyboard(true);
        if (!this._keyboardGrab) // another grab holds the keyboard: it closes once the pointer is not on it
            this._later('collapse', KEYBOARD_LESS_CLOSE_MS, () => {
                if (!this._island.hovered)
                    this._collapseUnlessHeld();
            });
    }

    /** Esc closes the open island however it opened. */
    _syncEscape(wanted) {
        if (wanted === Boolean(this._escape))
            return;
        if (!wanted) {
            const {action, name, activated} = this._escape;
            this._escape = null;
            global.display.disconnect(activated);
            global.display.ungrab_accelerator(action);
            Main.wm.allowKeybinding(name, Shell.ActionMode.NONE);
            return;
        }
        const action = global.display.grab_accelerator('Escape', Meta.KeyBindingFlags.NONE);
        // Another holds it: Esc stays theirs.
        if (action === Meta.KeyBindingAction.NONE)
            return;
        const name = Meta.external_binding_name_for_action(action);
        Main.wm.allowKeybinding(name, Shell.ActionMode.NORMAL | Shell.ActionMode.OVERVIEW);
        const activated = global.display.connect('accelerator-activated', (_display, which) => {
            if (which === action && !this._keyboardGrab)
                this.collapse();
        });
        this._escape = {action, name, activated};
    }

    /** Grabs the keyboard for typing into the island (e.g. a new task). */
    _setKeyboard(wanted) {
        if (wanted && !this._keyboardGrab) {
            const grab = Main.pushModal(this._island, {actionMode: Shell.ActionMode.POPUP});
            // Another grab (a menu, a dialog) may hold the keyboard already.
            if (!grabsKeyboard(grab)) {
                Main.popModal(grab);
                return;
            }
            this._keyboardGrab = grab;
            // Clicking anywhere else ends typing and closes the island. Watched on the island: under its grab
            // GNOME 46 hands it the presses outside too, and never shows them to the stage.
            this._stageCapture = this._island.connect('captured-event', (_island, event) => {
                // The shelf helper's window lies over the island: inside too.
                const press = [Clutter.EventType.BUTTON_PRESS, Clutter.EventType.TOUCH_BEGIN].includes(event.type());
                const target = press
                    ? global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, ...event.get_coords())
                    : null;
                if (press && !this._shelfHelper.containsPointer() && !this._island.contains(target)) {
                    this.collapse();
                    // Forward a press on another top-bar indicator so its menu opens on the first click.
                    if (target && Main.panel.contains(target)) {
                        let actor = target;
                        while (actor && actor !== Main.panel) {
                            if (typeof actor.menu?.toggle === 'function') {
                                actor.menu.toggle();
                                break;
                            }
                            actor = actor.get_parent();
                        }
                    }
                    // Nothing in the island takes it; its release is let go in `_onClick`.
                    return Clutter.EVENT_STOP;
                }
                return Clutter.EVENT_PROPAGATE;
            });
        } else if (!wanted && this._keyboardGrab) {
            // Clear the grab first: releasing it moves key focus, which can
            // make a text field ask to release it again.
            const grab = this._keyboardGrab;
            this._keyboardGrab = null;
            this._island.disconnect(this._stageCapture);
            Main.popModal(grab);
            // Left during the grab, the pointer told the island nothing: an alert would wait for it forever.
            // Read now, so the alert shown next is timed by where the pointer really is.
            this._island.syncHover();
            // An open assistant closes on its own timer.
            if (!this._island.hovered && !this._voiceOpen)
                this._later('collapse', COLLAPSE_DELAY_MS, () => this._collapseUnlessHeld());
        }
    }

    // Alerts

    /** Shows `alert` now, or queues it behind the one on screen. */
    _post(alert) {
        if (!alert)
            return;
        // Hidden by a fullscreen window: shown once it is gone, but a volume or Caps Lock change is stale by then.
        if (!this._alertsAllowed) {
            if (!alert.transient)
                this._enqueue(alert);
            return;
        }
        if (this._alert && this._alert.key === alert.key) {
            this._showAlert(alert, {inPlace: true});
            return;
        }
        // The lyrics pinned open with no one at them: an alert must not wait behind them for as long as the pin may
        // last. They close (unpinned) and the alert shows; volume and the like are let pass, as when open.
        if (!alert.transient && this._lyricsHeld && !this._island.hovered && !this._keyboardGrab)
            this.collapse();
        if (this._expandWanted || this._voiceOpen) {
            // Volume and the like are stale by the time the island closes.
            if (!alert.transient)
                this._enqueue(alert);
            return;
        }
        if (this._alert && alert.priority !== 'instant') {
            this._enqueue(alert);
            return;
        }
        // Shown again afterwards, unless it was a passing one (the volume) or answered; a critical notification stays.
        this._shelveAlert();
        this._showAlert(alert);
    }

    /** A system alert of `category` (power, network, bluetooth, caps-lock), if wanted; only a low battery gets
     * through Do Not Disturb. */
    _postSystemAlert(alert, category, urgent = false) {
        if (!alert || !this._settings.get_boolean(`alert-${category}`))
            return;
        if (this._notifications.dnd && !urgent)
            return;
        this._post(alert);
    }

    /** Queues `alert`, replacing one with its key; past a few waiting notifications, they merge into a summary. */
    _enqueue(alert) {
        this._queue = this._queue.filter(queued => queued.key !== alert.key);
        this._queue.push(alert);
        // Many notifications waiting (a long fullscreen video) come as one; each stays unread in the list.
        // With no list (the Notifications page left out), each comes on its own, to be read and clicked.
        if (this._expanded.pageNamed('notifications').hidden)
            return;
        const waiting = this._queue.filter(queued => queued.kind === 'notification' && queued.priority !== 'instant');
        const summary = this._queue.find(queued => queued.key === 'notifications-summary');
        if (waiting.length > (summary ? 0 : MAX_QUEUED_NOTIFICATIONS)) {
            // Counted once each, however often one was updated meanwhile.
            const items = new Set([...summary?.items ?? [], ...waiting.map(queued => queued.item)]);
            this._queue = this._queue.filter(queued => !waiting.includes(queued) && queued !== summary);
            this._queue.push(Alerts.notificationsSummary(items, this._settings.get_int('notification-seconds')));
        }
    }

    /** Settings → Size → Large: alerts' type larger, as the closed island's and the pages'. Before one is set, as its words
     * are cut to the lines they take. */
    _sizeAlerts() {
        const large = this._settings.get_string('open-size') === 'large';
        for (const peek of [...this._peeks, ...this._mirrors.flatMap(mirror => mirror.peeks)]) {
            if (large)
                peek.add_style_class_name('isle-peek-large');
            else
                peek.remove_style_class_name('isle-peek-large');
        }
    }

    /** `inPlace` for a newer version of the alert on screen (the volume moving): it doesn't animate in again. */
    _showAlert(alert, {inPlace = false} = {}) {
        // Another alert on screen takes the other view; the same one (the volume moving) updates in place.
        const turn = this._presentation === 'peek' && this._shownAlertKey !== alert.key;
        if (turn)
            this._peek = this._peeks[1 - this._peeks.indexOf(this._peek)];
        this._shownAlertKey = alert.key;
        this._alert = alert;
        try {
            if (!alert.shown) {
                alert.shown = true;
                alert.onShown?.();
            }
            this._sizeAlerts();
            this._peek.setAlert(alert, this._alertDone(alert), {fresh: !inPlace});
            // Shown on every display: the copies show it too.
            for (const mirror of this._mirrors)
                mirror.setAlert(alert, this._alertDone(alert), {inPlace, turn});
        } catch (e) {
            // One that can't be shown must not hold up those behind it, never timed out.
            console.warn(`Isle: could not show an alert: ${e.message}`);
            this._alert = null;
            this._shownAlertKey = null;
            this._nextAlert();
            return;
        }
        this._timeAlert();
        this._render();
        // Parts shown for the first time are only measured right once styled;
        // fit the island again then.
        this._later('alert-fit', ALERT_FIT_DELAY_MS, () => {
            if (this._presentation === 'peek')
                this._render();
        });
    }

    /** Its button does what it says, and that is the end of `alert` (not of one fading in over it). */
    _alertDone(alert) {
        return () => {
            if (this._alert === alert)
                this._dismissAlert(true);
        };
    }

    // An alert goes after its time; a reminder or a notification only counts it while someone is there.
    _timeAlert() {
        const alert = this._alert;
        if (!alert)
            return;
        // No one there: it waits on screen, a notification unread (see `_watchIdle`).
        if (waitsWhileAway(alert) && this._compact.idle) {
            this._cancel('alert');
            return;
        }
        // On screen with someone there: a notification is read.
        alert.onSeen?.();
        // Not while someone reads it (see `_onHoverChanged`).
        if (this._pointerOn && !alert.transient) {
            this._cancel('alert');
            return;
        }
        // Nor while it is held aside (see `AlertSwipe`).
        if (this._alertSwipe.busy) {
            this._cancel('alert');
            return;
        }
        this._later('alert', alert.duration ?? 3000, () => this._dismissAlert(true));
    }

    /** Puts the alert away; with `showNext`, the next in line comes on. */
    _dismissAlert(showNext) {
        this._cancel('alert');
        this._alertSwipe.reset();
        const alert = this._alert;
        // Put away without an answer, it says so (an agent then asks in its terminal).
        if (alert && !alert.answered)
            alert.onDismissed?.();
        this._alert = null;
        alert?.onGone?.();
        if (showNext)
            this._nextAlert();
    }

    /** Puts the alert on screen back first in line, not put away (an agent's ask keeps waiting for its answer);
     * a passing or answered one just goes. */
    _shelveAlert() {
        const alert = this._alert;
        this._cancel('alert');
        this._alertSwipe.reset();
        this._alert = null;
        if (alert && !alert.transient && !alert.answered)
            this._queue.unshift(alert);
    }

    // Hidden by a fullscreen window: an agent's ask goes to its terminal, as one asked now would (see
    // `_onAgentAsking`); the alert on screen waits to be seen, its time not running out unseen.
    _onHidden() {
        this._passAgentAsks();
        this._shelveAlert();
        this._render();
    }

    /** The agents' asks on screen or waiting, unanswered, go back to their terminals. */
    _passAgentAsks() {
        const asks = [this._alert, ...this._queue].filter(alert => alert?.onDismissed && !alert.answered);
        this._queue = this._queue.filter(alert => !asks.includes(alert));
        for (const alert of asks) {
            alert.answered = true;
            alert.onDismissed();
        }
    }

    /** Tells isled the island is there to answer agents' asks, or not: then they ask in their terminals at once.
     * An isled from before it (not restarted since an update) has no SetPresent, and waits as it did. */
    _sayPresent(present) {
        // Never starting isled just to hear the island goes: one not running has no asks waiting.
        if (present || this._daemon.running)
            this._daemon.attemptQuietly('agents', 'SetPresent', present);
    }

    /** Shows the first alert in line that still has something to say, once nothing else is on screen. */
    _nextAlert() {
        if (this._destroying)
            return;
        // One shows already (the command asked as the assistant closed): the queue waits behind it.
        if (this._alert || !this._alertsAllowed || this._expandWanted || this._voiceOpen || !this._queue.length) {
            this._render();
            return;
        }
        // What waited may have been read, withdrawn or become private meanwhile.
        while (this._queue.length) {
            const queued = this._queue.shift();
            const alert = queued.fresh ? queued.fresh(this._sharing) : queued;
            if (alert) {
                this._showAlert(alert);
                return;
            }
        }
        this._render();
    }

    /** Volume or brightness as an alert in place of GNOME's OSD. `displays`, for an OSD about some displays only
     * (brightness: {index: {level, maxLevel}}), or null for one about all (volume). */
    _showOsd(icon, label, level, maxLevel, displays = null) {
        if (!this._settings.get_boolean('replace-osd') || !this._alertsAllowed)
            return false;
        const own = this._monitor?.index;
        // With GNOME's bar in the island, the open island has the level in its clock's place.
        if (this._host && this._expandWanted && !this._voiceOpen && !displays && Main.layoutManager.monitors.length === 1) {
            const alert = Alerts.osd(icon, label, level, maxLevel);
            if (alert.level !== null) {
                (this._host.shown ? this._host : this._expanded).flashLevel(alert, icon);
                return true;
            }
        }
        // The wheel over the pinned icons: in the clock's place, as an alert would take the icons from under the pointer.
        if (this._stillAt && this._presentation === 'compact' && !displays) {
            const alert = Alerts.osd(icon, label, level, maxLevel);
            if (alert.level !== null && this._compact.flashLevel(alert, icon))
                return true;
        }
        // While the island is open the OSD would cover it; let GNOME show it.
        if (this._expandWanted || this._voiceOpen)
            return false;
        if (displays) {
            // The island's own display's (the laptop's brightness, say) is the island's wherever the pointer is: its
            // change is on that display.
            const mine = displays[own] ?? (this._mirrors.length ? Object.values(displays).find(Boolean) : null);
            if (!mine)
                return false;
            this._postOsd(icon, label, mine.level, mine.maxLevel);
            return this._mirrors.length ? true : [own];
        }
        // The volume, about every display: the island's display's is the island's wherever the pointer is, and GNOME
        // shows its own on the other displays only, where the user may be looking (#66), unless told the island's
        // is enough (#87).
        if (own === undefined && Main.layoutManager.monitors.length > 1)
            return false;
        this._postOsd(icon, label, level, maxLevel);
        return Main.layoutManager.monitors.length > 1 && !this._mirrors.length &&
            !this._settings.get_boolean('volume-island-only') ? [own] : true;
    }

    /** GNOME's volume slider, Sound settings or a headset's own buttons changed the volume: GNOME shows nothing for
     * these, as it does for its brightness slider, so the island shows the level itself. */
    _onLevelChanged() {
        const {iconName, levelLabel, muted, volume, maxVolume} = this._audio;
        // Muted, as GNOME's keys say it: nothing.
        const level = muted ? 0 : volume;
        const alert = Alerts.osd(new Gio.ThemedIcon({name: iconName}), levelLabel, level, maxVolume);
        // The keys' own OSD said it already.
        if (this._alert?.key === 'osd' && this._alert.title === alert.title && this._alert.volume?.muted === muted &&
            (muted || this._alert.levelText === alert.levelText))
            return;
        // No key pressed on at a limit (see `_postOsd`).
        if (this._osdAsked !== `${alert.title} ${alert.level}`)
            this._osdAsked = null;
        const asked = this._osdAsked;
        this._showOsd(new Gio.ThemedIcon({name: iconName}), levelLabel, level, maxVolume);
        this._osdAsked = asked;
    }

    /** Shows an OSD as the island's alert. */
    _postOsd(icon, label, level, maxLevel) {
        const alert = Alerts.osd(icon, label, level, maxLevel);
        // Pressing on at 0% or 100% stretches the island like a rubber band: GNOME asks for the same level again.
        const atLimit = alert.level !== null && (alert.level >= 1 || alert.level <= 0);
        const asked = `${alert.title} ${alert.level}`;
        const repeated = this._alert?.key === 'osd' && this._alert.title === alert.title &&
            this._alert.level === alert.level && this._osdAsked === asked;
        this._osdAsked = asked;
        this._post(alert);
        if (atLimit && repeated)
            this._island.nudge();
    }

    /** A new song that starts playing peeks in, if Settings want that. */
    _onNowPlaying() {
        const nowPlaying = this._daemon.state.nowPlaying;
        const track = Playback.hasTrack(nowPlaying) ? `${nowPlaying.title}\u001f${nowPlaying.artist}` : null;
        // Known to the extension, not this island: one built anew (unlocking, Text Size, a display) peeks at no song
        // already playing.
        const changed = track !== this._extension.lastTrack;
        this._extension.lastTrack = track;
        // Not over the lyrics pinned open: they show the new song already, and an alert would close and unpin them.
        if (changed && track && Playback.isPlaying(nowPlaying) && this._settings.get_boolean('track-peek') &&
            !this._notifications.dnd && !this._expanded.pageNamed('music').hidden && !this._lyricsHeld) {
            this._cancel('track-art');
            this._trackWaiting = null;
            // Its cover most often follows its title by a moment (isled reads or fetches it): the alert waits that
            // long for it, so the new title never shows beside the placeholder or the last song's cover.
            if (!nowPlaying.art_path) {
                this._trackWaiting = track;
                this._later('track-art', TRACK_ART_WAIT_MS, () => {
                    this._trackWaiting = null;
                    this._post(Alerts.track(this._daemon.state.nowPlaying));
                });
                return;
            }
            this._post(Alerts.track(nowPlaying));
            return;
        }
        if (!track || !nowPlaying.art_path)
            return;
        // The cover came: the alert waiting for it shows now, or the one already showing takes it.
        if (this._trackWaiting === track) {
            this._cancel('track-art');
            this._trackWaiting = null;
            this._post(Alerts.track(nowPlaying));
        } else if (this._alert?.key === 'track' && this._alert.title === nowPlaying.title && this._alert.art !== nowPlaying.art_path) {
            this._post(Alerts.track(nowPlaying));
        }
    }

    // isled gone (a crash, or stopped by hand): started again once; still gone, the island says so and offers
    // to restart it, with a warning on the closed island meanwhile.
    _onServiceChanged() {
        if (this._daemon.running) {
            this._cancel('service-check');
            this._setCompact('serviceDown', false);
            if (this._alert?.key === 'service-down')
                this._dismissAlert(true);
            this._queue = this._queue.filter(queued => queued.key !== 'service-down');
            return;
        }
        this._later('service-check', SERVICE_GRACE_MS, () => {
            this._daemon.start();
            this._later('service-check', SERVICE_GRACE_MS, () => {
                if (this._daemon.running)
                    return;
                this._setCompact('serviceDown', true);
                this._post(Alerts.serviceDown(() => this._daemon.start()));
            });
        });
    }

    /** Whether others may see the screen now: shared, or recorded. */
    get _sharing() {
        return this._privacy.screenShare || this._privacy.recording;
    }

    /** While others can see the screen, private text leaves the shelf, the notifications and the alert shown. */
    _syncSharing() {
        this._shelf.sharing = this._sharing;
        this._expanded.pageNamed('notifications').sharing = this._sharing;
        this._expanded.pageNamed('home').sharing = this._sharing;
        // A message on screen as sharing starts loses its text at once; one gone meanwhile goes.
        const redone = this._alert?.fresh?.(this._sharing);
        if (this._alert?.fresh && !redone)
            this._dismissAlert(true);
        else if (redone && redone !== this._alert)
            this._showAlert(redone, {inPlace: true});
    }

    // Updates

    /** Tells isled whether to look for new versions. */
    _syncUpdates() {
        this._daemon.call('updates', 'SetEnabled', this._settings.get_boolean('check-updates'));
    }

    /** A newer Isle is out: said once per version; in Do Not Disturb, next time Isle starts. */
    _onLatest() {
        const latest = this._daemon.state.updates;
        if (!latest || latest === this._settings.get_string('update-shown') || this._notifications.dnd)
            return;
        this._settings.set_string('update-shown', latest);
        // Settings' About page has the Update button (or, for a package, how to update it).
        this._post(Alerts.update(latest, () => {
            this._settings.set_string('prefs-page', 'about');
            this._openSettings();
        }, this._extension.path.startsWith('/usr/')));
    }

    // Usage

    /** Sends the usage settings to isled, and the warning marks to the page. */
    _syncUsage() {
        const config = {
            enabled: this._settings.get_boolean('usage-enabled'),
            claude: this._settings.get_boolean('usage-claude'),
            codex: this._settings.get_boolean('usage-codex'),
            grok: this._settings.get_boolean('usage-grok'),
            agy: this._settings.get_boolean('usage-agy'),
            opencode: this._settings.get_boolean('usage-opencode'),
            qwen: this._settings.get_boolean('usage-qwen'),
            // Off, a plan seen there starts no AI to list its models.
            assistant: this._settings.get_boolean('voice-assistant'),
            warn: this._settings.get_int('usage-warn'),
            critical: this._settings.get_int('usage-critical'),
        };
        const page = this._expanded.pageNamed('usage');
        page?.setMarks(config.warn, config.critical);
        page?.setLook(this._settings.get_strv('usage-order'), this._settings.get_string('usage-layout'));
        this._daemon.call('usage', 'SetConfig', JSON.stringify(config));
    }

    // Voice

    /** Binds the shortcut and shows the mic button while the assistant is turned on. */
    _syncVoiceEnabled() {
        const enabled = this._settings.get_boolean('voice-assistant');
        if (enabled && !this._voiceBound) {
            Main.wm.addKeybinding('voice-shortcut', this._settings, Meta.KeyBindingFlags.IGNORE_AUTOREPEAT,
                Shell.ActionMode.NORMAL | Shell.ActionMode.OVERVIEW | Shell.ActionMode.POPUP,
                () => this._onVoiceKey());
        } else if (!enabled && this._voiceBound) {
            Main.wm.removeKeybinding('voice-shortcut');
            if (this._voiceOpen)
                this.collapse();
            // Turned off, a request at work is stopped: the island would show it, and open on nothing else.
            this._closedListeningAt = 0;
            if (this._voiceInBackground) {
                this._deciding?.done(false);
                this._daemon.call('assistant', 'Cancel');
                this._voiceInBackground = false;
                this._syncAssistantBusy();
            }
        }
        this._voiceBound = enabled;
        if (enabled)
            this._viewsWarm = false;
        this._expanded.voiceEnabled = enabled;
        this._voice.shortcut = this._voiceShortcut;
    }

    // The shortcut (or the face) opens the assistant listening; while listening it finishes,
    // and once answered it listens again for a follow-up.
    _onVoiceKey() {
        // Hidden by a fullscreen window: it would listen unseen.
        if (!this._island.visible)
            return;
        if (!this._voiceOpen) {
            // A request still at work shows its progress; a new one waits until it is done.
            if (this._voiceWorking)
                this._reopenVoice();
            else
                this._openVoice();
            return;
        }
        // isled's phase, not the view's: the view says listening before isled has started.
        const phase = this._daemon.state.assistant?.phase;
        if (phase === 'listening')
            this._daemon.call('assistant', 'Stop');
        else if (this._voiceAnswered) {
            this._autoListens = 0;
            this._listen();
        }
    }

    // Opened by Super+I it listens; with `typing` (opened with the mouse) the field is ready instead, and an
    // ongoing conversation shows above it.
    _openVoice({typing = false} = {}) {
        if (!this._voiceBound)
            return;
        this._renderOnce(() => this._openVoiceNow(typing));
    }

    /** Runs `change`, which may ask to render several times over (the field, then the conversation above it), and
     * renders once after it: each render measures and lays out the island. */
    _renderOnce(change) {
        if (this._renderHeld) {
            change();
            return;
        }
        this._renderHeld = true;
        this._renderWaits = false;
        try {
            change();
        } finally {
            this._renderHeld = false;
            if (this._renderWaits)
                this._render();
        }
    }

    /** `_openVoice`, its renders held (see there). */
    _openVoiceNow(typing) {
        // Opened again before the last answer's actions ran: they belonged to that one.
        this._cancel('voice-after');
        this._voiceAfter = [];
        this._voiceTarget = global.display.focus_window;
        this._cancel('expand');
        this._cancel('collapse');
        this._expandWanted = false;
        this._shelveAnswer();
        this._voiceOpen = true;
        this._voiceByHover = false;
        this._voiceInBackground = false;
        this._voiceTurn = this._daemon.state.assistant?.turn ?? 0;
        this._voiceStep = this._daemon.state.assistant?.step ?? 0;
        this._autoListens = 0;
        // The conversation open last time stays shut, unless opened with the mouse (just below).
        this._voice.closeChat();
        if (!typing) {
            this._listen({greet: true});
            return;
        }
        this._startTyping('');
        this._warm();
        if (this._history.length) {
            this._voice.setHistory(this._history);
            this._voice.openChat();
        }
    }

    /** The AI starts as the field opens, ready by the time the request is typed (see `Warm` in isled). */
    async _warm() {
        try {
            const json = await voiceContext(this._settings, this._notifications,
                {apps: this._installedApps.names, selectedIn: this._selectedIn});
            this._daemon.call('assistant', 'Warm', json);
        } catch (e) {
            console.warn(`Isle: could not get the AI ready: ${e.message}`);
        }
    }

    /** Types the request instead of saying it: listening stops (speech recognition never starts). */
    _startTyping(initial) {
        // Closed, it would take the keyboard from the windows unseen.
        if (!this._voiceOpen)
            return;
        this._voiceByHover = false;
        if (this._listenSent || this._daemon.state.assistant?.phase === 'listening')
            this._daemon.call('assistant', 'Cancel');
        this._listenSent = false;
        this._listenRequest++;
        this._cancel('voice-close');
        this._cancel('voice-listen');
        this._setKeyboard(true);
        this._voice.followUp = null;
        this._voice.greeting = null;
        this._voice.provider = this._settings.get_string('voice-provider');
        this._voice.startTyping(initial, this._daemon.state.assistant?.card);
        this._render();
    }

    /** Asks a typed request (with optional pasted PNG images), with what the island knows, as `_listen` does for a spoken one. */
    async _ask(text, images = []) {
        this._askedTyped = true;
        // In the conversation, what was sent shows at once, as in Messages; isled's own copy replaces it.
        if (this._voice.chatOpen) {
            const sent = {role: 'user', text, at: Date.now()};
            // The daemon has not saved the files yet: draw the pasted bytes until its copy arrives.
            if (images.length > 0)
                sent.imageData = images;
            this._voice.setHistory([...this._history, sent]);
        }
        const request = ++this._listenRequest;
        this._voice.setState({phase: 'thinking', heard: text || (images.length > 0 ? 'Image' : '')});
        this._render();
        let json;
        try {
            json = await voiceContext(this._settings, this._notifications,
                {apps: this._installedApps.names, selectedIn: this._selectedIn});
        } catch (e) {
            console.warn(`Isle: could not gather the request's context: ${e.message}`);
            json = JSON.stringify({...aiSettings(this._settings), actions: actionTypes(this._settings)});
        }
        if (this._voiceOpen && request === this._listenRequest) {
            if (images.length > 0)
                this._sendRequest(request, 'AskWithImages', text, images, json);
            else
                this._sendRequest(request, 'Ask', text, json);
        }
    }

    // Sends a request to isled; not running (or refusing it), it would never answer, so the island says so
    // rather than listen or think forever.
    async _sendRequest(request, method, ...args) {
        this._sentRequest = request;
        const {result, error} = await this._daemon.attempt('assistant', method, ...args);
        if (result || request !== this._listenRequest)
            return;
        // Closed meanwhile: nothing carries on in the background.
        if (!this._voiceOpen) {
            this._voiceInBackground = false;
            this._syncAssistantBusy();
            return;
        }
        const why = error || (this._daemon.running ? 'Isle couldn’t take that' : 'Isle’s service isn’t running');
        this._listenSent = false;
        this._voice.setState({phase: 'error', error: why, hint: this._askAgainHint});
        this._setKeyboard(false);
        this._render();
        this._scheduleVoiceClose(VOICE_ERROR_MS);
    }

    // As the assistant opens: an answer of its own on show has been seen, so it goes rather than come back
    // once the assistant closes; any other alert waits its turn.
    _shelveAnswer() {
        if (this._alert?.key === 'assistant')
            this._alert.answered = true;
        this._shelveAlert();
    }

    /** Shows the assistant again as it is (at work, or with the answer it came to), without listening; `byHover`
     * only while the pointer rests on it, the keyboard left to the app. */
    _reopenVoice({byHover = false} = {}) {
        const state = this._daemon.state.assistant;
        if (!this._voiceBound || !state)
            return;
        // Ended since (another request, or isled restarted), there is nothing to show again: the conversation.
        if (!['reply', 'error', ...VOICE_WORKING].includes(state.phase)) {
            this._openVoice({typing: true});
            return;
        }
        this._cancel('expand');
        this._cancel('collapse');
        this._expandWanted = false;
        this._shelveAnswer();
        this._voiceOpen = true;
        this._voiceByHover = byHover;
        this._voiceInBackground = false;
        this._voiceTarget = global.display.focus_window;
        this._voice.followUp = null;
        this._voice.greeting = null;
        // Its progress or answer in the pill; the chevron opens the conversation.
        this._voice.closeChat();
        this._voice.setState(state);
        this._syncAssistantBusy();
        // At work, Esc and clicks elsewhere put it back in the background, and Enter or Esc answer its card.
        if (VOICE_WORKING.includes(state.phase) && !byHover)
            this._setKeyboard(true);
        this._render();
        if (this._voiceAnswered)
            this._scheduleVoiceClose(VOICE_READ_MS.max);
    }

    /** The assistant's shortcut as people write it, or '' when it has none. */
    get _voiceShortcut() {
        return Format.shortcutLabel(this._settings.get_strv('voice-shortcut')[0] ?? '');
    }

    /** How to ask again, under an error: the shortcut, if there is one. */
    get _askAgainHint() {
        return this._voiceShortcut ? `Press ${this._voiceShortcut} to ask again.` : 'Ask again from the mic in the island.';
    }

    /** Whether the assistant works on a request with the island closed. */
    get _voiceWorking() {
        return this._voiceInBackground && VOICE_WORKING.includes(this._daemon.state.assistant?.phase);
    }

    /** The closed island shows the assistant at work. */
    _syncAssistantBusy() {
        this._setCompact('assistantBusy', this._voiceWorking);
    }

    /** Shows "Listening…" and sends isled a Listen with the request's context; `greet` for a conversation's first. */
    async _listen({greet = false} = {}) {
        this._voiceByHover = false;
        this._askedTyped = false;
        // Read before the keyboard is taken, while the selection is surely the app's.
        // The app list only matters to a conversation's first request.
        const apps = greet ? this._installedApps.names : [];
        const context = voiceContext(this._settings, this._notifications, {apps, selectedIn: this._selectedIn});
        const request = ++this._listenRequest;
        this._cancel('voice-close');
        this._cancel('voice-listen');
        // A follow-up shows what was just said back, one dim line above "Listening…".
        this._voice.followUp = greet ? null : Format.answerPlain(this._voice.exchange?.reply ?? '') || null;
        // Esc and clicks elsewhere close it while it listens and thinks.
        this._setKeyboard(true);
        this._voice.greeting = greet ? GREETING : null;
        this._voice.micWaiting = false;
        this._voice.setState({phase: 'listening'});
        // Not recording yet after a moment (isled getting the AI or the speech model ready): it says so.
        this._later('mic-wait', MIC_WAIT_MS, () => {
            if (this._voiceOpen && request === this._listenRequest && this._voice.phase === 'listening')
                this._voice.micWaiting = true;
        });
        this._render();
        let json;
        try {
            json = await context;
        } catch (e) {
            // Never left listening for nothing: ask without the extras.
            console.warn(`Isle: could not gather the request's context: ${e.message}`);
            json = JSON.stringify({
                ...aiSettings(this._settings),
                actions: actionTypes(this._settings),
                whisper_model: this._settings.get_string('voice-speech-model'),
                language: this._settings.get_string('voice-language'),
            });
        }
        // Closed, or asked to listen again, meanwhile.
        if (this._voiceOpen && request === this._listenRequest) {
            this._listenSent = true;
            this._sendRequest(request, 'Listen', json);
        }
    }

    /** Follows isled's assistant: shows each phase, runs the answer's actions, and closes or alerts once done. */
    _onAssistant() {
        const state = this._daemon.state.assistant;
        if (!state)
            return;
        // Built again (turned back on after a lock) while a request was at work: it carries on as if asked with the
        // island closed. A batch isled still waits on is told as cut short, never run twice (it may have happened).
        if (!this._assistantSeen) {
            this._assistantSeen = true;
            if (!this._voiceOpen && VOICE_WORKING.includes(state.phase)) {
                this._voiceInBackground = true;
                this._voiceTurn = state.turn ?? 0;
                this._voiceStep = state.step ?? 0;
                if (state.phase === 'acting') {
                    const detail = 'Isle was restarted (the screen locked) while this ran; it may not have happened';
                    this._daemon.call('assistant', 'Results', state.step,
                        JSON.stringify((state.actions ?? []).map(action => ({type: action.type, ok: false, detail}))));
                }
            }
        }
        // Closed as the last words were heard, isled had just begun on them unseen (its state lags a moment):
        // the request carries on as one closed while at work, its actions run and its answer told.
        if (!this._voiceOpen && !this._voiceInBackground && VOICE_WORKING.includes(state.phase) &&
            Date.now() - this._closedListeningAt < CLOSED_LISTENING_MS) {
            this._closedListeningAt = 0;
            this._voiceInBackground = true;
        }
        const ours = this._voiceOpen || this._voiceInBackground;
        // Actions it takes mid-way, open or closed: each batch once, and what they did goes back.
        if (ours && state.phase === 'acting' && state.step !== this._voiceStep) {
            this._voiceStep = state.step;
            const step = state.step;
            runActions(state.actions, this._voiceActions()).then(results =>
                this._daemon.call('assistant', 'Results', step, JSON.stringify(results)));
        }
        this._syncAssistantBusy();
        if (!this._voiceOpen) {
            this._onAssistantInBackground(state);
            return;
        }
        if (state.phase === 'idle')
            return;
        if (state.phase === 'listening')
            this._micReady();
        // Typing: the listening it stopped may still report in, "Didn't catch that" too.
        const stopped = ['listening', 'transcribing'].includes(state.phase) || (state.phase === 'error' && state.heard_nothing);
        if (this._voice.typing && stopped)
            return;
        // Nothing said back to a follow-up: it just closes, no error.
        if (state.phase === 'error' && state.heard_nothing && this._voice.followUp) {
            this.collapse();
            return;
        }
        this._voice.setState(state);
        this._render();
        // New text is only measured right once styled; fit the island again then.
        this._later('voice-fit', ALERT_FIT_DELAY_MS, () => {
            if (this._presentation === 'voice')
                this._render();
        });
        // Once answered, typing goes back to the windows; the answer closes on its own.
        if (state.phase === 'reply' || state.phase === 'error') {
            this._listenSent = false;
            this._setKeyboard(false);
        }
        if (state.phase === 'reply' && state.turn !== this._voiceTurn) {
            this._voiceTurn = state.turn;
            runActions(state.actions, this._voiceActions());
            // In the conversation the answer is already in the list: the field is ready for the next word.
            if (this._voice.chatOpen && !state.listen) {
                // Not once closed meanwhile (Esc, or an action that closes it first, as `write` does).
                this._later('chat-type', CHAT_TYPE_AGAIN_MS, () => this._voiceOpen && this._voice.chatOpen && this._startTyping(''));
            } else if (state.listen && this._autoListens < VOICE_MAX_AUTO_LISTENS) {
                this._autoListens++;
                // Asked something back: listen for the reply without a key press.
                this._later('voice-listen', VOICE_LISTEN_AGAIN_MS, () => {
                    if (this._voiceOpen && this._voice.phase === 'reply')
                        this._listen();
                });
            } else {
                const {base, perChar, max} = VOICE_READ_MS;
                this._scheduleVoiceClose(state.actions?.length ? VOICE_DONE_MS
                    : Math.min(max, base + perChar * (state.reply?.length ?? 0)));
            }
        } else if (state.phase === 'error') {
            // Long enough to reach the Sign in button.
            this._scheduleVoiceClose(state.sign_in || state.set_up ? VOICE_READ_MS.max : VOICE_ERROR_MS);
        }
    }

    // Answered with the island closed: its actions run, and the answer (or what went wrong) shows as an
    // alert, which opens it in full.
    _onAssistantInBackground(state) {
        if (!this._voiceInBackground)
            return;
        if (state.phase === 'reply' && state.turn !== this._voiceTurn) {
            this._voiceTurn = state.turn;
            runActions(state.actions, this._voiceActions());
        } else if (state.phase !== 'error') {
            return;
        }
        this._voiceInBackground = false;
        this._syncAssistantBusy();
        // Closed as it turned what was said into text, and nothing was: there is nothing to tell.
        if (state.phase === 'error' && state.heard_nothing)
            return;
        this._post(Alerts.assistant({...state, hint: this._voice.withShortcut(state.hint ?? '')}, () => this._reopenVoice()));
    }

    /** isled records (it said so, or sound comes in): "Listening…" again (see `micWaiting` in voice.js). */
    _micReady() {
        this._cancel('mic-wait');
        this._voice.micWaiting = false;
    }

    /** The conversation, as isled keeps it (see chat.rs). */
    get _history() {
        return Array.isArray(this._daemon.state.chat) ? this._daemon.state.chat : [];
    }

    /** The conversation changed; one brought back by Undo opens again. */
    _onHistory() {
        this._renderOnce(() => this._voice.setHistory(this._history));
        // Laid out ahead once the island next rests closed (see `_warmUp`).
        this._chatCold = true;
        this._scheduleWarm();
        if (this._openWhenBack) {
            this._cancel('chat-undo');
            this._openWhenBack = false;
            if (this._voiceOpen)
                this._voice.openChat();
        }
    }

    // +: isled starts a new conversation; Undo brings the old one back for a moment, then it is deleted.
    _newChat() {
        this._openWhenBack = false;
        this._daemon.call('assistant', 'NewChat');
        this._voice.showUndo(true);
        this._later('chat-undo', UNDO_MS, () => this._voice.showUndo(false));
    }

    /** Asks isled for the old conversation back, opening it when it comes (see `_onHistory`). */
    _undoNewChat() {
        this._openWhenBack = true;
        // Not back by then (isled busy, or it dropped it), it never pops open on a later change.
        this._later('chat-undo', UNDO_MS, () => (this._openWhenBack = false));
        this._daemon.call('assistant', 'UndoNewChat');
    }

    // A command the AI wants run waits for Run or Deny: on its card while the island shows the assistant,
    // else in an alert. Resolves true for Run, false for Deny, and 'unanswered' after APPROVAL_MS.
    _decide(action) {
        return new Promise(resolve => {
            const entry = {
                id: action.id,
                action,
                done: run => {
                    if (this._deciding !== entry)
                        return;
                    this._deciding = null;
                    this._cancel('decide');
                    this._withdrawAlert(`task-ask:${action.id}`);
                    resolve(run);
                },
            };
            this._deciding?.done(false);
            this._deciding = entry;
            this._later('decide', APPROVAL_MS, () => entry.done('unanswered'));
            if (this._voiceOpen)
                this._setKeyboard(true);
            else
                this._askInAlert(action);
        });
    }

    /** Run or Deny for the command, as an alert while the island is closed. */
    _askInAlert(action) {
        // Its buttons answer its own command, never one asked after it.
        this._post(Alerts.taskAsks(action, this._botLook, run => this._deciding?.action === action && this._deciding.done(run)));
    }

    /** Takes the alert with `key` away, shown or waiting its turn; one answered on screen goes once its answer
     * has shown ("Running"). */
    _withdrawAlert(key) {
        this._queue = this._queue.filter(alert => alert.key !== key);
        if (this._alert?.key === key && !this._alert.answered) {
            this._alert.answered = true;
            this._dismissAlert(true);
        }
    }

    // Phone sharing: a phone asking to connect gets an alert to answer (the Phone tab asks too); one answered
    // there, or given up on, goes.
    _onShare() {
        const state = this._daemon.state.share;
        const asking = state?.active ? state.asking ?? [] : [];
        const keys = new Set(asking.map(ask => `phone-ask:${ask.id}`));
        for (const key of this._phoneAsks ?? []) {
            if (!keys.has(key))
                this._withdrawAlert(key);
        }
        for (const ask of asking) {
            if (!this._phoneAsks?.has(`phone-ask:${ask.id}`))
                this._post(Alerts.phoneAsks(ask, allow => this._daemon.call('share', 'Answer', ask.id, allow)));
        }
        this._phoneAsks = keys;
        // Stopped because this computer's network changed: said once, so it isn't a mystery.
        if (this._wasSharing && !state?.active && state?.ended === 'network')
            this._post(Alerts.sharingStopped());
        this._wasSharing = Boolean(state?.active);
    }

    /** Copies `uri` into Downloads (off the shell's thread), then says so, with Show; or why not. */
    async _saveToDownloads(uri) {
        // Only a copy the Shelf keeps itself, whoever asks (the helper's Save signal included).
        if (!isShelfCopy(uri))
            return;
        this._saving ??= new Gio.Cancellable();
        try {
            const file = await saveToDownloads(uri, this._saving);
            // Already being saved: the first press says how it went.
            if (file && !this._destroying)
                this._post(Alerts.savedToDownloads(file.get_basename(), () => showInFiles(file)));
        } catch (e) {
            if (!this._destroying && !this._saving.is_cancelled())
                this._post(Alerts.saveFailed(e.message));
        }
    }

    // A file came from a phone: one alert counts those that come together, as long as it is up or waiting.
    _onPhoneReceived(name) {
        const waiting = [this._alert, ...this._queue].some(alert => alert?.key === 'phone-received');
        this._phoneNames = waiting ? [...this._phoneNames ?? [], name] : [name];
        this._post(Alerts.phoneReceived(this._phoneNames, () => this._shelf.showTab('files')));
    }

    // Claude Code or Codex asks a permission: an alert to answer it, unless the user would not see it
    // (its window in front, Do Not Disturb, alerts off); then it asks in its own terminal.
    _onAgentAsking(request) {
        const now = Date.now();
        for (const [key, at] of this._askedAt) {
            if (now - at > ASKED_RECENTLY_MS)
                this._askedAt.delete(key);
        }
        this._askedAt.set(`${request.provider}:${request.session}`, now);
        const pass = () => this._daemon.call('agents', 'Resolve', request.id, '');
        // Codex's own review may answer what it asks (its "Approve for me"): with its cards off it is never kept waiting
        // for the island (#151).
        const cards = request.provider !== 'codex' || this._settings.get_boolean('agent-asks-codex');
        if (!this._alertsOn(request.provider) || !cards || this._notifications.dnd ||
            !this._alertsAllowed)
            return pass();
        const window = this._agentWindow(request);
        if (window && window === global.display.focus_window)
            return pass();
        const alert = Alerts.agentAsks(request, this._botLook,
            answer => this._daemon.call('agents', 'Resolve', request.id, answer));
        // Put away unanswered: the terminal asks instead.
        alert.onDismissed = pass;
        alert.agentWindow = window;
        alert.agent = request.provider;
        return this._post(alert);
    }

    // Gone to the agent's own window while its ask waits here: it asks there instead (Codex shows its
    // prompt only once Isle lets go).
    _passToAgentWindow(focus) {
        if (!focus)
            return;
        this._takeBackAsks(alert => alert.agentWindow === focus);
    }

    /** Hands the asks waiting that `matches` back to their agents. */
    _takeBackAsks(matches) {
        const asks = [this._alert, ...this._queue].filter(alert => alert && matches(alert));
        for (const alert of asks) {
            this._withdrawAlert(alert.key);
            alert.onDismissed?.();
        }
    }

    /** An answer or an error is on show, no longer listening or thinking. */
    get _voiceAnswered() {
        return ['reply', 'error'].includes(this._voice.phase);
    }

    // isled restarted (an update) or stopped while listening or thinking: it will never answer, so
    // the island says so rather than wait forever.
    _onAssistantLost() {
        // Its request is gone, so is a command card waiting for it.
        this._deciding?.done(false);
        // isled counts its answers and batches of actions from 0 again.
        this._voiceTurn = 0;
        this._voiceStep = 0;
        if (this._voiceInBackground) {
            this._voiceInBackground = false;
            this._syncAssistantBusy();
            this._post(Alerts.assistant({phase: 'error', error: 'Isle restarted', hint: this._askAgainHint},
                () => this._openVoice()));
            return;
        }
        if (!this._voiceOpen || !['listening', ...VOICE_WORKING].includes(this._voice.phase))
            return;
        this._voice.setState({phase: 'error', error: 'Isle restarted', hint: this._askAgainHint});
        this._setKeyboard(false);
        this._render();
        this._scheduleVoiceClose(VOICE_ERROR_MS);
    }

    /** Closes an answer after `ms`, unless the pointer is on it or the conversation is open. */
    _scheduleVoiceClose(ms) {
        this._voiceCloseMs = ms;
        // An action may have closed it already; an open conversation stays until put away.
        if (!this._voiceOpen || this._voice.chatOpen)
            return;
        if (this._voiceAnswered && !this._pointerOn)
            this._later('voice-close', ms, () => this.collapse());
    }

    /** What the assistant's actions act on; see `ACTIONS` in voice.js. */
    _voiceActions() {
        return {
            daemon: this._daemon,
            eventCalendar: () => this._settings.get_string('event-calendar'),
            audio: this._audio,
            notifications: this._notifications,
            target: this._voiceTarget,
            writer: this._writer,
            decide: action => this._decide(action),
            // The answer shows for a moment, then the page.
            showNotifications: () => this._later('voice-page', 1200, () => {
                // Left out in Settings meanwhile: the answer stays.
                if (this._expanded.pageNamed('notifications').hidden)
                    return;
                this.expand('notifications');
                if (!this._island.hovered && !this._keyboardGrab)
                    this._holdOpen();
            }),
            // Closed first, so the island is not in a screenshot or over the lock screen.
            // Every close-first action of an answer runs, in order, once the island has closed.
            closeThen: callback => {
                this._voiceAfter.push(callback);
                this.collapse();
                this._later('voice-after', 450, () => {
                    const callbacks = this._voiceAfter;
                    this._voiceAfter = [];
                    callbacks.forEach(run => run());
                });
            },
        };
    }

    /** Ends the conversation: the AI and the speech model quit until next time. */
    _closeVoice() {
        this._cancel('voice-close');
        this._cancel('voice-listen');
        this._cancel('chat-type');
        this._cancel('voice-page');
        this._voiceOpen = false;
        if (this._voice.typing)
            this._voice.stopTyping();
        this._voiceByHover = false;
        this._micReady();
        this._listenSent = false;
        // A command still waiting for Run or Deny is asked in an alert now.
        if (this._deciding)
            this._askInAlert(this._deciding.action);
        // Still at work, or typed and not yet taken up (its AI still starting): it carries on, and its answer
        // comes as an alert.
        const asked = this._voice.phase === 'thinking' && this._sentRequest === this._listenRequest;
        this._voiceInBackground = asked || VOICE_WORKING.includes(this._daemon.state.assistant?.phase);
        // Still listening as far as it knows: isled may be turning the last words into a request (see `_onAssistant`).
        this._closedListeningAt = !this._voiceInBackground && this._voice.phase === 'listening' ? Date.now() : 0;
        this._syncAssistantBusy();
        this._daemon.call('assistant', 'End');
    }

    /** Plays a theme sound, if chimes are on. */
    _chime(soundName) {
        if (this._settings.get_boolean('chimes'))
            global.display.get_sound_player().play_from_theme(soundName, 'Isle', null);
    }

    // Idle

    /** Marks the user away after a minute without input (sooner on battery), so animations rest. */
    _watchIdle() {
        const monitor = global.backend.get_core_idle_monitor();
        const rest = () => {
            this._setCompact('idle', true);
            if (this._expanded)
                this._expanded.idle = true;
            // Away: a reminder or a notification on screen waits for them.
            if (this._alert && waitsWhileAway(this._alert))
                this._cancel('alert');
            if (!this._activeWatch) {
                this._activeWatch = monitor.add_user_active_watch(() => {
                    this._activeWatch = 0;
                    this._setCompact('idle', false);
                    if (this._expanded)
                        this._expanded.idle = false;
                    // Back: one that waited is seen, and starts its time now.
                    this._timeAlert();
                });
            }
        };
        this._idleWatch = monitor.add_idle_watch(IDLE_MS, rest);
        this._batteryIdleWatch = monitor.add_idle_watch(IDLE_ON_BATTERY_MS, () => {
            const battery = this._daemon.state.system?.battery;
            if (battery && !battery.plugged)
                rest();
        });
    }

    // Timeouts

    /** Runs `callback` after `ms`, replacing a pending one of the same name; nothing once tearing down. */
    _later(name, ms, callback) {
        if (this._destroying)
            return;
        this._cancel(name);
        this._timeouts.set(name, GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
            this._timeouts.delete(name);
            callback();
            return GLib.SOURCE_REMOVE;
        }));
    }

    /** Drops the named timeout, if pending. */
    _cancel(name) {
        const id = this._timeouts.get(name);
        if (id) {
            GLib.source_remove(id);
            this._timeouts.delete(name);
        }
    }

    /** Change placement in place so a running activity keeps its view and the daemon stays connected. */
    _syncStandalone() {
        // GNOME's bar in the island comes first (see `_buildIsland`).
        const hide = this._settings.get_boolean('standalone-island');
        this._standalone = !this._host && hide;
        if (!this._standalone) {
            this._leaveStandalone();
            // With the bar in the island, "Hide the top bar" keeps its button: Quick Settings in one press.
            if (this._host && hide)
                this._quickSettings = new QuickSettingsLink(this);
            return;
        }
        if (this._restorePanel)
            return;
        this._quickSettings = new QuickSettingsLink(this);
        this._edgeReveal = new EdgeReveal(this);
        // Only release the work area once the replacement controls are ready.
        this._restorePanel = hidePanel();
        Main.overview.connectObject('showing', () => {
            this._cancel('expand');
            this._syncBarOverFullscreen();
            if (this._expandWanted || this._voiceOpen)
                this.collapse();
        }, 'hidden', () => this._syncBarOverFullscreen(), this._island);
        this._syncBarOverFullscreen();
    }

    _leaveStandalone() {
        if (this._restorePanel) {
            Main.overview.disconnectObject(this._island);
            this._restorePanel();
            this._restorePanel = null;
        }
        this._quickSettings?.destroy();
        this._edgeReveal?.destroy();
        this._quickSettings = this._edgeReveal = null;
    }

    /** Turns Isle off: agents' asks go back to their terminals, then all it built is torn down. */
    destroy() {
        // Failed to start: what it built went then.
        if (this._failed)
            return;
        // Turned off while still being built (locked at once): only what was built goes.
        if (this._building) {
            GLib.source_remove(this._building);
            this._building = 0;
            this._destroyPartial();
            return;
        }
        this._stopRevealWait();
        // Turned off (the screen locks too): agents waiting on an answer here ask in their terminals at once,
        // and so do those that ask until Isle is back.
        this._passAgentAsks();
        this._sayPresent(false);
        // Sharing with a phone never outlives Isle (the screen locking turns it off too): asked whatever the
        // state last said (a Start may be on its way), but never starting isled just for that.
        if (this._daemon.running)
            this._daemon.call('share', 'Stop');
        // What waits goes with Isle, never shown (a notification marked read, its sound played) as it goes.
        this._queue = [];
        this._alertSwipe.destroy();
        Alerts.stopWatching();
        global.display.get_selection().disconnect(this._primaryChanged);
        Main.layoutManager.uiGroup.disconnect(this._panelAdded);
        if (this._focusChanged)
            global.display.disconnect(this._focusChanged);
        this._focusChanged = 0;
        global.display.disconnect(this._focusMonitorChanged);
        global.display.disconnect(this._fullscreenChanged);
        global.window_group.disconnect(this._windowsShown);
        stopPending();
        if (this._voiceBound)
            Main.wm.removeKeybinding('voice-shortcut');
        this._unbindPageShortcuts();
        // A command waiting for Run or Deny ends with Isle; built again, it is asked again (see `_onAssistant`).
        this._deciding?.done(false);
        if (this._voiceOpen)
            this._closeVoice();
        // Releasing the keyboard may schedule a collapse; cancel it after. Tearing down schedules nothing.
        this._setKeyboard(false);
        for (const name of [...this._timeouts.keys()])
            this._cancel(name);
        this._destroying = true;
        Main.overview.disconnectObject(this);
        this._syncEscape(false);
        this._saving?.cancel();

        const monitor = global.backend.get_core_idle_monitor();
        if (this._idleWatch)
            monitor.remove_watch(this._idleWatch);
        if (this._batteryIdleWatch)
            monitor.remove_watch(this._batteryIdleWatch);
        if (this._activeWatch)
            monitor.remove_watch(this._activeWatch);

        if (this._captureDrawn)
            global.stage.disconnect(this._captureDrawn);
        this._captureDrawn = 0;
        this._settingsChanged.forEach(id => this._settings.disconnect(id));
        Main.layoutManager.disconnect(this._monitorsChanged);
        this._panelBoxesChanged.forEach(([box, id]) => box.disconnect(id));
        this._leaveStandalone();
        this._releaseScanout();
        this._osd.destroy();
        this._keyboard.destroy();
        this._shelfHelper.destroy();
        this._reminders.destroy();
        // Ending focus mode can turn Do Not Disturb off, which the views
        // still show.
        this._focusMode.destroy();

        // The views listen to the services below, so they go first: GNOME's bar out of them before any, as the island
        // takes what is in it along.
        // Isle's own items first: they listen to it.
        this._barItems.destroy();
        this._host?.destroy();
        this._destroyMirrors();
        this._island.destroy();
        this._writer.destroy();
        this._installedApps.destroy();
        this._appUsage.destroy();
        this._clipboard.destroy();
        this._call.destroy();
        this._privacy.destroy();
        this._audio.destroy();
        this._notifications.destroy();
        this._dock.destroy(this._leaving());
        this._overviewBlur.destroy();
        // The bar in the island went first (below).
        if (!this._host)
            this._topBar.destroy();
        this._otherBars.destroy();
        this._bmsFollow.destroy();
        Theme.setFollowed(null);
        this._daemon.destroy();
        this._settings = null;
        Format.release();
    }

    /** Lets GNOME send windows straight to the screen again, as it was before Isle (see `_syncScanout`). */
    // Hide Top Bar adds the bar again, over the island, which then never gets the pointer: put it back below. Dash
    // to Panel puts it in a panel of its own, added over the island, which hid it: that one goes below.
    _keepAbovePanel() {
        if (this._host)
            return;
        const group = Main.layoutManager.uiGroup;
        const children = group.get_children();
        let bar = Main.panel;
        while (bar && bar.get_parent() !== group)
            bar = bar.get_parent();
        if (!bar)
            return;
        // Below the lowest of the island and its copies (one of which may be in the bar), each with its blur under it.
        const lowest = [this._island, ...this._mirrors.map(mirror => mirror.island)].map(island => island.lowestActor)
            .reduce((low, island) => children.indexOf(island) < children.indexOf(low) ? island : low);
        if (children.indexOf(bar) > children.indexOf(lowest))
            group.set_child_below_sibling(bar, lowest);
    }

    _releaseScanout() {
        this._scanoutWatches?.forEach(([source, id]) => source.disconnect(id));
        this._scanoutWatches = null;
        if (this._scanoutInhibited)
            inhibitScanout(false);
        this._scanoutInhibited = false;
    }

    /** Frees what the steps of building (see the constructor) made before it was turned off: nothing
     * outside knows of it yet, but for what it built. */
    _destroyPartial() {
        this._destroying = true;
        for (const name of [...this._timeouts.keys()])
            this._cancel(name);
        // What the last step had connected before it failed (see `_connectAll`).
        Alerts.stopWatching();
        stopPending();
        if (this._primaryChanged)
            global.display.get_selection().disconnect(this._primaryChanged);
        if (this._panelAdded)
            Main.layoutManager.uiGroup.disconnect(this._panelAdded);
        for (const id of [this._focusChanged, this._focusMonitorChanged, this._fullscreenChanged].filter(Boolean))
            global.display.disconnect(id);
        if (this._windowsShown)
            global.window_group.disconnect(this._windowsShown);
        this._focusChanged = 0;
        if (this._voiceBound)
            Main.wm.removeKeybinding('voice-shortcut');
        this._unbindPageShortcuts();
        this._setKeyboard(false);
        const monitor = global.backend.get_core_idle_monitor();
        for (const watch of [this._idleWatch, this._batteryIdleWatch, this._activeWatch].filter(Boolean))
            monitor.remove_watch(watch);
        this._settingsChanged?.forEach(id => this._settings.disconnect(id));
        if (this._monitorsChanged)
            Main.layoutManager.disconnect(this._monitorsChanged);
        this._panelBoxesChanged?.forEach(([box, id]) => box.disconnect(id));
        this._leaveStandalone();
        this._releaseScanout();
        for (const part of [this._osd, this._keyboard, this._reminders, this._installedApps])
            part?.destroy();
        this._shelfHelper?.destroy();
        this._dock?.destroy(this._leaving());
        for (const part of [this._overviewBlur, this._bmsFollow])
            part?.destroy();
        // No island to answer agents' asks: they ask in their terminals.
        this._sayPresent(false);
        // GNOME's bar first of all: the island takes what is in it along.
        Main.overview.disconnectObject(this);
        this._barItems?.destroy();
        this._host?.destroy();
        // The views are the island's once it is on screen (see `_buildIsland`); before, each goes by itself.
        if (!this._island?.get_parent()) {
            for (const view of [this._compact, ...this._peeks ?? [], this._voice, this._expanded])
                view?.destroy();
            if (!this._expanded)
                this._pages.forEach(page => page.destroy());
        }
        this._destroyMirrors();
        this._island?.destroy();
        for (const service of [this._host ? null : this._topBar, this._writer, this._appUsage, this._clipboard, this._focusMode, this._call,
            this._privacy, this._audio, this._notifications, this._daemon])
            service?.destroy();
        this._settings = null;
        Format.release();
    }
}
