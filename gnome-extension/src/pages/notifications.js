// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Notifications: a heading with Do Not Disturb and Clear (and, while it is on, what still gets through),
// over a list of cards, newest first. Click one to open it. See docs/product-spec.md.

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import {VERTICAL, iconSize, px} from '../compat.js';
import * as Format from '../format.js';
import {ROWS_AT_ONCE, listChanges, shownText} from '../notificationRules.js';
import {notificationIcon, plainBody} from '../notifications.js';
import {Lines, WrapLayout, icon, iconButton, isSymbolic, label, ownIcon, pillButton, setButtonIcon, wrapLines, underGear} from '../widgets.js';
import {Page} from './page.js';

/** A card offers at most this many of its notification's buttons ("Mark as read", "Accept"). */
const MAX_ACTIONS = 3;
/** A notification's text shows on up to this many lines, the last ending in "…" when there is more. */
const BODY_LINES = 3;

/** The app's icon, small beside its row: a colour one as is, a symbolic one on a grey rounded square. */
function notificationBadge(gicon) {
    gicon = gicon ? ownIcon(gicon) : icon('dialog-information-symbolic');
    if (!isSymbolic(gicon))
        return new St.Icon({gicon, icon_size: iconSize(20), y_align: Clutter.ActorAlign.CENTER});
    return new St.Bin({
        style_class: 'isle-notification-glyph',
        child: new St.Icon({gicon, icon_size: iconSize(12)}),
        y_align: Clutter.ActorAlign.CENTER,
    });
}

/** The page over `center`, which keeps the notifications and Do Not Disturb. */
export const NotificationsPage = GObject.registerClass(
class NotificationsPage extends Page {
    /** The list itself is built late, on the first warm-up or showing. */
    _init(daemon, center, {height}) {
        super._init(daemon, {
            style_class: 'isle-page isle-notifications',
            layout_manager: new Clutter.BoxLayout({orientation: Clutter.Orientation.VERTICAL}),
            height,
        });
        this.name = 'notifications';
        this._center = center;

        this.add_child(this._buildBar());
        this.add_child(this._buildDndNote());
        this.add_child(this._buildList());

        this._centerHandlers = [
            // Closed, the list is only rebuilt when next shown (see `onActivate`).
            center.connect('changed', () => this._onListChanged()),
            // Shown anew but not marked seen: its banner does that once shown (see `acknowledge`).
            center.connect('updated', () => this._onListChanged({seen: false})),
            // Seen or not shows only in the tab's dot: the cards stay.
            center.connect('seen-changed', () => this.emit('news-changed')),
            center.connect('dnd-changed', () => this._updateDnd()),
        ];
        // Built when first warmed up or shown (see `warmUp`): notifications grouped by app.
        this._rows = new Map();
        this._groups = new Map();
        this._rowsWanted = ROWS_AT_ONCE;
        this._seenOnUpdate = true;
        this._stale = true;
        this._updateDnd();
        this.connect('destroy', () => this._onDestroy());
    }

    /** Unseen notifications make it the page to open on. */
    get relevant() {
        return this._center.hasUnseen;
    }

    /** Unseen ones put a dot on the tab. */
    get hasNews() {
        return this._center.hasUnseen;
    }

    /** How many there are, then Do Not Disturb and Clear All as small round buttons. */
    _buildBar() {
        const bar = new St.BoxLayout({style_class: 'isle-notifications-bar'});
        bar.add_child(label('Notifications', 'isle-notifications-heading', {x_expand: true, y_align: Clutter.ActorAlign.CENTER}));
        this._dndButton = iconButton('isle-bell', 'isle-button-round isle-button-small isle-dnd-toggle', () => {
            this._center.dnd = !this._center.dnd;
        }, {size: 13, accessibleName: 'Do Not Disturb'});
        this._dndButton.y_align = Clutter.ActorAlign.CENTER;
        this._clearButton = pillButton('Clear', 'isle-pill-small isle-notifications-clear', () => this._center.clearAll());
        this._clearButton.y_align = Clutter.ActorAlign.CENTER;
        bar.add_child(this._dndButton);
        bar.add_child(this._clearButton);
        // With nothing to clear, the bell is the last on the page's edge.
        this._hangBell = underGear(this._dndButton, () => !this._clearButton.visible);
        return bar;
    }

    /** While Do Not Disturb is on, what it does: a moon and a line under the heading. */
    _buildDndNote() {
        this._dndNote = new St.BoxLayout({style_class: 'isle-notifications-dnd-note', visible: false});
        // Dimmed as the line beside it: the moon is drawn white, so its colour can't be set.
        this._dndNote.add_child(new St.Icon({gicon: icon('isle-moon'), icon_size: iconSize(10), opacity: 130, y_align: Clutter.ActorAlign.CENTER}));
        const text = label('Do Not Disturb: new ones wait here; urgent ones still show', 'isle-notifications-dnd-text',
            {x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        text.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        this._dndNote.add_child(text);
        return this._dndNote;
    }

    /** The scrolling list of rows, with "No notifications" in its place when empty. */
    _buildList() {
        this._list = new St.BoxLayout({...VERTICAL, style_class: 'isle-notification-list'});
        this._scroll = new St.ScrollView({
            style_class: 'isle-task-scroll',
            hscrollbar_policy: St.PolicyType.NEVER,
            // Scrolls with the wheel or touchpad; no scrollbar over the cards.
            vscrollbar_policy: St.PolicyType.EXTERNAL,
            x_expand: true,
            y_expand: true,
        });
        this._scroll.set_child(this._list);
        // Scrolled near the end of the cards built: the next ones are built.
        this._scroll.vadjustment.connect('notify::value', () => this._buildMoreIfNear());
        this._scroll.vadjustment.connect('notify::upper', () => this._keepAtEnd());

        this._empty = new St.BoxLayout({...VERTICAL, style_class: 'isle-empty', x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER, x_expand: true});
        this._empty.add_child(new St.Icon({gicon: icon('isle-bell'), icon_size: iconSize(24), style_class: 'isle-empty-icon', x_align: Clutter.ActorAlign.CENTER}));
        this._empty.add_child(label('No notifications', 'isle-empty-title', {x_align: Clutter.ActorAlign.CENTER}));
        this._empty.add_child(label('You’re all caught up', 'isle-empty-hint', {x_align: Clutter.ActorAlign.CENTER}));

        const column = new St.Widget({layout_manager: new Clutter.BinLayout(), x_expand: true, y_expand: true});
        column.add_child(this._scroll);
        column.add_child(this._empty);
        return column;
    }

    /** Updates the cards once the burst of changes it is part of is told (before the next frame) if shown, or marks
     * them stale for the next showing. */
    _onListChanged({seen = true} = {}) {
        this._stale = true;
        this._seenOnUpdate &&= seen;
        // Kept as the page goes off screen: cards of notifications cleared as the island closed go too.
        if (this.active) {
            this.later('update', 0, () => {
                if (this._stale)
                    this._update({seen: this._seenOnUpdate});
            }, {keep: true});
        }
        this.markCold();
        this.emit('news-changed');
    }

    /** Brings the cards up to date, one made or removed for each notification that came or went (or changed); `seen`
     * false leaves them unread even while shown. */
    _update({seen = true} = {}) {
        this._stale = false;
        this._seenOnUpdate = true;
        const notifications = this._center.notifications;
        this._clearButton.visible = notifications.length > 0;
        this._hangBell();

        // Show a stacked, expandable card for each app, newest app activity first.
        if (notifications.length <= ROWS_AT_ONCE)
            this._rowsWanted = ROWS_AT_ONCE;
        const wanted = notifications.slice(0, this._rowsWanted);
        for (const [notification, row] of this._rows) {
            if (!this._shows(row, notification))
                this._dropRow(notification);
        }
        const {remove, add} = listChanges([...this._rows.keys()], wanted);
        remove.forEach(notification => this._dropRow(notification));
        add.forEach(notification => this._rows.set(notification, this._row(notification)));
        const grouped = new Map();
        for (const notification of wanted) {
            const key = notification.source ?? 'Notifications';
            const name = notification.source?.title || 'Notifications';
            if (!grouped.has(key)) grouped.set(key, {name, notifications: []});
            grouped.get(key).notifications.push(notification);
        }
        const ordered = [...grouped.entries()];
        const activeKeys = new Set(ordered.map(([key]) => key));
        for (const [key, group] of this._groups) {
            if (!activeKeys.has(key)) { group.actor.destroy(); this._groups.delete(key); }
        }
        ordered.forEach(([key, data], index) => {
            let group = this._groups.get(key);
            if (!group) {
                group = this._group(key, data.name);
                this._groups.set(key, group);
                this._list.insert_child_at_index(group.actor, index);
            } else if (this._list.get_child_at_index(index) !== group.actor) {
                this._list.set_child_at_index(group.actor, index);
            }
            group.heading.set_text(`${data.name} · ${data.notifications.length}`);
            group.rows.remove_all_children();
            data.notifications.forEach(notification => group.rows.add_child(this._rows.get(notification).actor));
        });
        this._rows.forEach(({time, datetime}, notification) => {
            if (!wanted.includes(notification)) return;
            time.text = Format.ago(datetime);
        });
        this._empty.visible = notifications.length === 0;
        this._scroll.visible = notifications.length > 0;

        // Seen while open: no unread dot for something already on screen.
        if (this.active && seen)
            this._center.acknowledgeAll();
    }

    /** Removes `notification`'s card. */
    _dropRow(notification) {
        this._rows.get(notification).actor.destroy();
        this._rows.delete(notification);
    }

    _group(key, name) {
        const rows = new St.BoxLayout({...VERTICAL, style_class: 'isle-notification-group-rows', visible: false});
        const heading = label(name, 'isle-notification-group-title', {x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        const toggle = new St.Button({style_class: 'isle-notification-group-header', x_expand: true, can_focus: true});
        const header = new St.BoxLayout({style_class: 'isle-notification-group-heading'});
        const notification = this._center.notifications.find(n => (n.source ?? 'Notifications') === key);
        header.add_child(notificationBadge(notificationIcon(notification)));
        header.add_child(heading);
        const chevron = label('⌄', 'isle-notification-group-chevron', {y_align: Clutter.ActorAlign.CENTER});
        header.add_child(chevron);
        toggle.set_child(header);
        toggle.connect('clicked', () => {
            const opening = !rows.visible;
            rows.remove_transition('opacity');
            rows.remove_transition('translation-y');
            rows.visible = true;
            if (opening) {
                toggle.add_style_pseudo_class('checked');
                chevron.text = '⌃';
                rows.opacity = 0;
                rows.translation_y = -3;
                rows.ease({opacity: 255, translation_y: 0, duration: 170, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
            } else {
                toggle.remove_style_pseudo_class('checked');
                chevron.text = '⌄';
                rows.ease({opacity: 0, translation_y: -2, duration: 130, mode: Clutter.AnimationMode.EASE_OUT_QUAD,
                    onComplete: () => { rows.visible = false; rows.translation_y = 0; }});
            }
        });
        const card = new St.BoxLayout({...VERTICAL, style_class: 'isle-notification-group', x_expand: true});
        card.add_child(toggle);
        card.add_child(rows);
        return {actor: card, rows, heading};
    }

    /** Within a page of the end of the cards built, while more notifications wait for theirs: builds the next ones. */
    _buildMoreIfNear() {
        const adjustment = this._scroll.vadjustment;
        if (this._rows.size < this._rowsWanted || adjustment.page_size <= 0 ||
            adjustment.value + 2 * adjustment.page_size < adjustment.upper ||
            this._center.notifications.length <= this._rowsWanted)
            return;
        // Jumped to the very end (End, the scrollbar dragged down): it stays there as the cards come.
        this._followEnd = adjustment.value + adjustment.page_size >= adjustment.upper - 1;
        this._rowsWanted += ROWS_AT_ONCE;
        this._update({seen: false});
    }

    /** Once the cards built for a jump to the end are laid out, the view goes to their end, building on while more
     * wait (see `_buildMoreIfNear`). */
    _keepAtEnd() {
        if (!this._followEnd)
            return;
        this._followEnd = false;
        const adjustment = this._scroll.vadjustment;
        adjustment.value = adjustment.upper - adjustment.page_size;
    }

    /** What a card shows of `notification`, as `_row` makes it, to tell whether an update changed it. */
    _shown(notification) {
        return [
            notification.title, notification.source?.title, this._bodyText(notification),
            (notification.actions ?? []).map(action => action.label).join('\n'), notificationIcon(notification),
            notification.datetime, this._sharing,
        ];
    }

    /** Whether `row` still shows `notification` as it is now. */
    _shows(row, notification) {
        const now = this._shown(notification);
        return row.shown.every((value, index) => value === now[index]);
    }

    /** The text a card shows: none while the screen is shared, never more than its lines can hold. */
    _bodyText(notification) {
        return this._sharing ? '' : shownText(plainBody(notification).replace(/\s+/g, ' ').trim());
    }

    /** The bell turns into a checked moon, and the note shows, while Do Not Disturb is on. */
    _updateDnd() {
        const on = this._center.dnd;
        if (on)
            this._dndButton.add_style_pseudo_class('checked');
        else
            this._dndButton.remove_style_pseudo_class('checked');
        setButtonIcon(this._dndButton, on ? 'isle-moon' : 'isle-bell');
        this._dndNote.visible = on;
    }

    /** A row: the app's icon, who, what under it on up to three lines, its buttons, and when; × under the pointer.
     * Returns `{actor, time, datetime, shown}`. */
    _row(notification) {
        const content = new St.BoxLayout({style_class: 'isle-notification', x_expand: true});
        const badge = notificationBadge(notificationIcon(notification));
        content.add_child(badge);

        // On one line: a title may hold line breaks too.
        const title = label(shownText((notification.title || notification.source?.title || '').replace(/\s+/g, ' ').trim()),
            'isle-notification-title');
        title.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        const texts = new St.BoxLayout({...VERTICAL, style_class: 'isle-notification-texts', x_expand: true,
            y_align: Clutter.ActorAlign.CENTER});
        texts.add_child(title);
        // While the screen is shared, only who wrote, not what.
        const text = this._bodyText(notification);
        if (text) {
            // Filling its lines' height: given only its own (one line), it would show one.
            const body = label(text, 'isle-notification-body', {y_align: Clutter.ActorAlign.FILL});
            wrapLines(body, Pango.EllipsizeMode.END);
            texts.add_child(new Lines(body, BODY_LINES));
        }
        content.add_child(texts);
        // Its buttons, as GNOME's banner had them, on a line of their own; not while the screen is shared.
        const actions = this._sharing ? [] : (notification.actions ?? []).slice(0, MAX_ACTIONS);
        if (actions.length) {
            // Whole, never cut: those that don't fit go on to a line below.
            const buttons = new St.Widget({style_class: 'isle-notification-actions', x_expand: true,
                layout_manager: new WrapLayout(px(6))});
            for (const action of actions) {
                buttons.add_child(pillButton(action.label, 'isle-pill-small isle-notification-action', () => {
                    action.activate();
                    this.emit('request-close');
                }));
            }
            texts.add_child(buttons);
        }
        // More than a line: from the top, the icon and the time level with the title.
        const tall = texts.get_n_children() > 1;
        if (tall)
            badge.y_align = texts.y_align = Clutter.ActorAlign.START;

        // The time, and in its place under the pointer the ×.
        const corner = new St.Widget({layout_manager: new Clutter.BinLayout(),
            y_align: tall ? Clutter.ActorAlign.START : Clutter.ActorAlign.CENTER});
        const time = label(Format.ago(notification.datetime), 'isle-notification-time', {x_align: Clutter.ActorAlign.END});
        corner.add_child(time);
        // Every one can be put away, a resident one too, as in GNOME's list.
        const tools = new St.BoxLayout({style_class: 'isle-notification-tools', x_align: Clutter.ActorAlign.END, opacity: 0, visible: false});
        const dismiss = iconButton('isle-close-symbolic', 'isle-button-flat isle-notification-dismiss',
            () => notification.destroy(), {size: 10, accessibleName: 'Dismiss'});
        dismiss.y_align = Clutter.ActorAlign.CENTER;
        tools.add_child(dismiss);
        corner.add_child(tools);
        content.add_child(corner);

        const row = new St.Button({style_class: 'isle-notification-row', child: content, x_expand: true, can_focus: true});
        row.connect('clicked', () => {
            notification.activate();
            this.emit('request-close');
        });
        row.connect('notify::hover', () => {
            tools.show();
            tools.ease({opacity: row.hover ? 255 : 0, duration: 120,
                onComplete: () => (tools.visible = row.hover)});
            time.ease({opacity: row.hover ? 0 : 255, duration: 120});
        });
        return {actor: row, time, datetime: notification.datetime, shown: this._shown(notification)};
    }

    /** New cards are built ahead while another page is open too. */
    get warmsOpen() {
        return true;
    }

    /** Builds the list ahead, if it is out of date. */
    warmUp() {
        if (this._stale)
            this._update();
    }

    /** While the screen is shared or recorded, the cards leave out what the notifications say. */
    set sharing(sharing) {
        if (sharing === Boolean(this._sharing))
            return;
        this._sharing = sharing;
        if (this.active)
            this._update();
        else
            this._stale = true;
        this.markCold();
    }

    /** Opening the page counts as seeing them all. */
    onActivate() {
        this._center.acknowledgeAll();
        // Rebuilt only if something came or went while it was closed; else just the times move on.
        if (this._stale)
            this._update();
        else
            this._rows.forEach(({time, datetime}) => (time.text = Format.ago(datetime)));
    }

    /** Lets go of the notification center's signals. */
    _onDestroy() {
        this._centerHandlers.forEach(id => this._center.disconnect(id));
    }
});
