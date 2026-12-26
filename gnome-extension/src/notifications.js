// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Gio from 'gi://Gio';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as MessageTray from 'resource:///org/gnome/shell/ui/messageTray.js';
import * as Signals from 'resource:///org/gnome/shell/misc/signals.js';

/** GNOME's calendar reminders, whose window Isle's own event alerts stand in for: Evolution's, and since
 * GNOME 51 the shell's calendar server's own, with the same ids. */
const CALENDAR_REMINDERS = ['org.gnome.Evolution-alarm-notify', 'org.gnome.Shell.CalendarServer'];

/** Signals: `changed` (the list), `seen-changed` (only what is seen), `updated` (one changed in place; with it, when
 * its text changed while unread),
 * `banner` (notification: show it, then acknowledge it) and `dnd-changed`. */
export class NotificationCenter extends Signals.EventEmitter {
    /** `isleSettings` says whether GNOME keeps its own banners (`gnome-banners`). */
    constructor(isleSettings) {
        super();
        this._tray = Main.messageTray;
        this._sources = new Map();

        this._settings = new Gio.Settings({schema_id: 'org.gnome.desktop.notifications'});
        this._settingsChanged = this._settings.connect('changed::show-banners', () => this.emit('dnd-changed'));

        this._isleSettings = isleSettings;
        /** Whether Isle's own event alert stands in for the calendar reminder with this id, as (id) => boolean. */
        this.remindsOf = null;
        block.centres++;
        this._bannersChanged = isleSettings.connect('changed::gnome-banners', () => this._syncBanners());
        this._syncBanners();
        // Held for it through the lock screen: the block is this centre's from here.
        block.held = false;
        this._eventAlertsChanged = isleSettings.connect('changed::event-alerts', () => this.dropReminders());

        for (const source of this._tray.getSources())
            this._watch(source);
        this._sourceAdded = this._tray.connect('source-added', (_tray, source) => this._watch(source));
        this._sourceRemoved = this._tray.connect('source-removed', (_tray, source) => this._unwatch(source));
    }

    /** All notifications, newest first. */
    get notifications() {
        const all = [...this._sources.keys()].flatMap(source => source.notifications);
        return all.sort((a, b) => b.datetime.compare(a.datetime));
    }

    /** How many are not seen yet. */
    get unseenCount() {
        let count = 0;
        for (const source of this._sources.keys())
            count += source.notifications.filter(notification => !notification.acknowledged).length;
        return count;
    }

    /** Whether the unread dot shows. */
    get hasUnseen() {
        return [...this._sources.keys()].some(source => source.notifications.some(n => !n.acknowledged));
    }

    /** Do Not Disturb: GNOME's "show banners" turned off. */
    get dnd() {
        return !this._settings.get_boolean('show-banners');
    }

    /** Writes GNOME's own setting, so the top bar's switch agrees. */
    set dnd(on) {
        this._settings.set_boolean('show-banners', !on);
    }

    /** Takes away the calendar reminders listed that Isle's event alerts stand in for: event alerts turned on, or
     * Isle's alert on screen now (a reminder that came in the moment before it is its own). */
    dropReminders() {
        for (const source of this._sources.keys())
            this._dropReminders(source);
    }

    /** Marks every notification as seen, clearing the unread dot. */
    acknowledgeAll() {
        const unseen = [...this._sources.keys()].flatMap(source => source.notifications)
            .filter(notification => !notification.acknowledged);
        unseen.forEach(notification => (notification.acknowledged = true));
        if (unseen.length)
            this.emit('seen-changed');
    }

    /** Dismisses every notification, a resident one (an app's "recording saved") too, as GNOME's Clear does. */
    clearAll() {
        for (const notification of this.notifications)
            notification.destroy(MessageTray.NotificationDestroyedReason.DISMISSED);
    }

    /** Whether GNOME shows its own banners (as the user chose); else the island does. */
    get _gnomeBanners() {
        return this._isleSettings.get_boolean('gnome-banners');
    }

    /** Blocks or unblocks GNOME's banners to match the setting. */
    _syncBanners() {
        if (this._gnomeBanners && block.on)
            unblockBanners(this._tray);
        else if (!this._gnomeBanners && !block.on)
            blockBanners(this._tray);
    }

    /** Follows a source's notifications coming, going and asking for banners. */
    _watch(source) {
        if (this._sources.has(source))
            return;
        const ids = [
            source.connect('notification-added', (_source, notification) => {
                if (this._standsInFor(source, notification)) {
                    // Once GNOME queued its banner, which this takes back too.
                    Promise.resolve().then(() => notification.destroy(MessageTray.NotificationDestroyedReason.EXPIRED));
                    return;
                }
                this._added = notification;
                this._follow(notification);
                this.emit('changed');
            }),
            source.connect('notification-removed', () => this.emit('changed')),
            source.connect('notification-request-banner', (_source, notification) => {
                if (!this._standsInFor(source, notification))
                    this._onBannerRequest(notification);
            }),
        ];
        this._sources.set(source, ids);
        source.notifications.forEach(notification => this._follow(notification));
        this._dropReminders(source);
        this.emit('changed');
    }

    /** An app replacing a notification still unread changes its text in place, with no banner asked for (GNOME asks
     * only for one that was read): told as `updated` once the change is complete. */
    _follow(notification) {
        const changed = () => {
            if (this._changing?.has(notification))
                return;
            this._changing ??= new Set();
            this._changing.add(notification);
            Promise.resolve().then(() => {
                this._changing?.delete(notification);
                if (this._listed(notification))
                    this.emit('updated', notification);
            });
        };
        notification.connectObject('notify::title', changed, 'notify::body', changed, 'notify::urgency', changed, this);
    }

    /** Whether `notification` is a calendar reminder Isle's own event alert stands in for: clicked, they opened a
     * window of their own, and came on top of Isle's, which has the meeting's Join. */
    _standsInFor(source, notification) {
        const app = appOf(source);
        if (!CALENDAR_REMINDERS.includes(app) || !this._isleSettings.get_boolean('event-alerts') || this.dnd)
            return false;
        // Their id: the calendar, the event, its recurrence (if any) and the alarm's time, a line each.
        return Boolean(this.remindsOf?.(String(notification.id ?? '')));
    }

    /** Takes away the calendar reminders already there that Isle's event alerts stand in for. */
    _dropReminders(source) {
        for (const notification of [...source.notifications]) {
            if (this._standsInFor(source, notification))
                notification.destroy(MessageTray.NotificationDestroyedReason.EXPIRED);
        }
    }

    /** Stops following a source that went away. */
    _unwatch(source) {
        const ids = this._sources.get(source);
        if (!ids)
            return;
        ids.forEach(id => source.disconnect(id));
        source.notifications.forEach(notification => notification.disconnectObject(this));
        this._sources.delete(source);
        this.emit('changed');
    }

    /** A banner asked for one already listed means it was updated in place: `updated` once complete. */
    _onBannerRequest(notification) {
        const updated = notification !== this._added;
        this._added = null;
        this._onBanner(notification);
        if (updated) {
            Promise.resolve().then(() => {
                if (this._listed(notification))
                    this.emit('updated');
            });
        }
    }

    /** Whose each notification there is, by its app's id, and when it came (ms). */
    get senders() {
        return [...this._sources.keys()].flatMap(source => source.notifications.map(({datetime}) =>
            ({app: appOf(source), at: (datetime?.to_unix() ?? 0) * 1000})));
    }

    /** Whether it is still in the list, not dismissed meanwhile. */
    _listed(notification) {
        const source = notification.source;
        return this._sources.has(source) && source.notifications.includes(notification);
    }

    /** The same rules GNOME applies before showing a banner. */
    _onBanner(notification) {
        if (this._gnomeBanners || notification.acknowledged || notification.urgency === MessageTray.Urgency.LOW)
            return;
        const critical = notification.urgency === MessageTray.Urgency.CRITICAL;
        if (!critical && !notification.source.policy.showBanners)
            return;
        // An app updating one sets its text before its buttons: shown once the update is complete.
        Promise.resolve().then(() => {
            if (this._listed(notification) && !notification.acknowledged)
                this.emit('banner', notification);
        });
    }

    /** Marks `notification` seen once it was shown with someone there to see it (see `banner`), as GNOME does. */
    acknowledge(notification) {
        if (notification.acknowledged)
            return;
        notification.acknowledged = true;
        this.emit('seen-changed');
    }

    /** Disconnects everything and gives GNOME its banners back. */
    destroy() {
        // Tell no one about changes made while tearing down.
        this.disconnectAll();
        this._tray.disconnect(this._sourceAdded);
        this._tray.disconnect(this._sourceRemoved);
        for (const source of [...this._sources.keys()])
            this._unwatch(source);
        this._settings.disconnect(this._settingsChanged);
        this._isleSettings.disconnect(this._bannersChanged);
        this._isleSettings.disconnect(this._eventAlertsChanged);
        block.centres--;
        if (block.on && !block.held)
            unblockBanners(this._tray);
    }
}

// GNOME's banners are hidden by keeping the tray's `bannerBlocked` set. The calendar and overview set it too, so their
// requests are remembered and applied again when the extension stops.
const block = {on: false, requested: false, held: false, centres: 0};

function blockBanners(tray) {
    block.on = true;
    // The tray only has a setter, so read the field behind it.
    block.requested = tray._bannerBlocked;
    Object.defineProperty(tray, 'bannerBlocked', {
        configurable: true,
        get() {
            return block.requested;
        },
        set(blocked) {
            block.requested = blocked;
        },
    });
    tray._bannerBlocked = true;
    tray._updateState();
}

// Drops the override and hands the tray back the block others asked for.
function unblockBanners(tray) {
    block.on = false;
    delete tray.bannerBlocked;
    tray._bannerBlocked = !block.requested;
    tray.bannerBlocked = block.requested;
}

/** While held (the screen is locked, the island taken down until it unlocks), GNOME's banners stay blocked with no
 * centre there: unlocked, GNOME would else show what waited as its own banners before the island is back (#106). */
export function holdBanners(held, blocking = false) {
    block.held = held;
    if (held && blocking && !block.on)
        blockBanners(Main.messageTray);
    else if (!held && block.on && block.centres === 0)
        unblockBanners(Main.messageTray);
}

/** The id of the app `source` is of. */
function appOf(source) {
    return source.policy?.id ?? source.app?.get_id?.()?.replace(/\.desktop$/, '');
}

/** Plain text of a notification body that may contain Pango markup. */
export function plainBody(notification) {
    const body = notification.body ?? '';
    if (!notification.useBodyMarkup)
        return body;
    // Only <b>, <i> and <u> are tags, as GNOME reads them: "Ann <ann@example.com>" keeps its address.
    return body
        .replace(/<\/?[biu]>/g, '')
        .replace(/&lt;/g, '<')
        .replace(/&gt;/g, '>')
        .replace(/&quot;/g, '"')
        .replace(/&apos;/g, "'")
        .replace(/&amp;/g, '&');
}

/** The notification's icon, falling back to its app's. */
export function notificationIcon(notification) {
    return notification.gicon ?? notification.source?.icon ?? null;
}
