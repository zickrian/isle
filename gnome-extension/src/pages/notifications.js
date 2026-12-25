// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import {VERTICAL, eventActor, iconSize, px, uiScale} from '../compat.js';
import * as Format from '../format.js';
import {ROWS_AT_ONCE, groupCaptions, listOrder, shownText, urgencyClass, urgencyRank} from '../notificationRules.js';
import {notificationIcon, plainBody} from '../notifications.js';
import * as Theme from '../theme.js';
import {WrapLayout, icon, iconButton, isSymbolic, label, ownIcon, pillButton, pressable, setButtonIcon,
    underGear} from '../widgets.js';
import {Page} from './page.js';

/** A card offers at most this many of its notification's buttons ("Mark as read", "Accept"). */
const MAX_ACTIONS = 3;
/** A cleared card fades and folds away over this long (ms). */
const LEAVE_MS = 240;
/** Clear All starts each next card down this long after the one above it, waiting at most `STAGGER_MAX_MS`. */
const STAGGER_MS = 24;
const STAGGER_MAX_MS = 144;
/** The empty state fades in over this long once the last card has gone (ms). */
const EMPTY_FADE_MS = 180;
/** A card starts following a rightward drag after this far (CSS px), and clears once let go past this share of its
 * width; a two-finger swipe, whose travel is the touchpad's, past this far (CSS px). */
const SWIPE_START_PX = 10;
const SWIPE_DISMISS_SHARE = 0.5;
const SWIPE_DISMISS_PX = 72;
/** "Delete", behind a card dragged aside, is whole once the card is this far (CSS px). */
const DELETE_HINT_PX = 56;
/** A card let go short of the dismiss distance glides back over this long (ms). */
const SWIPE_BACK_MS = 180;
/** How much a card fades as it is dragged all the way right (0..1); it fades the rest away when cleared. */
const SWIPE_FADE = 0.65;
/** A drag's release still clicks its way through the card's buttons for this long at most (µs). */
const SWIPE_CLICK_BLOCK_US = 50000;
/** Two-finger swipe: CSS px a card moves per smooth-scroll unit, and when the swipe has rested this long (ms). */
const SWIPE_SCROLL_PX = 48;
const SWIPE_GAP_MS = 180;
/** Smooth-scroll travel before a two-finger swipe picks an axis (units, ~12 CSS px). */
const SWIPE_SCROLL_LOCK = 0.25;

/** One card with its gap below it as a single slot: folding the slot clips the card and gap together, so the
 * cards below rise smoothly instead of jumping when it is removed. */
const NotificationSlot = GObject.registerClass(
class NotificationSlot extends St.BoxLayout {
    _init(card) {
        // Reactive so its captured-event handler sees presses and drags on the card inside it.
        super._init({...VERTICAL, style_class: 'isle-notification-slot', x_expand: true, reactive: true});
        this._card = card;
        this._gap = new St.Widget({style_class: 'isle-notification-gap'});
        // The word over the first card of its kind ("Now", "Earlier"), when the list holds more than one.
        this._caption = label('', 'isle-notification-caption', {visible: false});
        this.add_child(this._caption);
        this.add_child(card);
        this.add_child(this._gap);
        // The slot is slid aside with its card (a drag, a glide back, a swipe out): the word stays where it is.
        this.connect('notify::translation-x', () => (this._caption.translation_x = -this.translation_x));
    }

    /** The word over the card, or null for none. */
    set caption(text) {
        if (text)
            this._caption.text = text.toUpperCase();
        this._caption.visible = Boolean(text);
    }

    /** The card's preferred height with the word over it, without its trailing gap, for the page's whole-card fit
     * (`_snapToRows`). */
    cardHeight(forWidth) {
        const caption = this._caption.visible ? this._caption.get_preferred_height(forWidth)[1] : 0;
        return caption + this._card.get_preferred_height(forWidth)[1];
    }

    /** How far down the slot the card starts (the word over it), in stage pixels. */
    get cardTop() {
        return this._caption.visible ? this._caption.height : 0;
    }

    /** The card's own height, in stage pixels. */
    get cardBottom() {
        return this.cardTop + this._card.height;
    }

    /** The gap under the card, as the stylesheet lays it out, for the page's whole-card fit (`_snapToRows`). */
    gapHeight(forWidth) {
        return this._gap.get_preferred_height(forWidth)[1];
    }

    vfunc_allocate(box) {
        const [, natural] = super.vfunc_get_preferred_height(box.get_width());
        if (box.get_height() >= natural) {
            super.vfunc_allocate(box);
            return;
        }
        const full = box.copy();
        full.y2 = box.y1 + natural;
        super.vfunc_allocate(full);
        this.set_allocation(box);
    }
});

/** The app's icon, small beside its row: a colour one as is, a symbolic one on a grey rounded square. */
export function notificationBadge(gicon) {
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
        /** CSS px the page is shorter than its height for whole cards (≤ 0), and whether it may be (see `fitsRows`). */
        this._extra = 0;
        this._fitsRows = false;
        this._snapLater = 0;
        this._updateLater = 0;
        // Built when first warmed up or shown (see `warmUp`): a card per notification, newest first.
        this._rows = new Map();
        /** Cards folding away, kept until their ease ends so each takes its gap with it. */
        this._leaving = new Set();
        /** The card being swiped right, if any (see `_onCardEvent`). */
        this._swipe = null;
        /** The two-finger touchpad swipe over the list in progress (see `_onListEvent`). */
        this._touchSwipe = null;
        /** The list's pan gesture, held still while a card is dragged sideways. */
        this._pan = null;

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

    /** How many cards the page has or is clearing: the taller page grows by them (see `tallPageHeight`). */
    get cards() {
        return Math.max(this._center.notifications.length, this._rows.size + this._leaving.size);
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

    /** While Do Not Disturb is on, what it does: a crossed-out bell and a line under the heading. */
    _buildDndNote() {
        this._dndNote = new St.BoxLayout({style_class: 'isle-notifications-dnd-note', visible: false});
        // Dimmed as the line beside it: the bell is drawn white, so its colour can't be set.
        this._dndNote.add_child(new St.Icon({gicon: icon('isle-bell-off'), icon_size: iconSize(10), opacity: 130, y_align: Clutter.ActorAlign.CENTER}));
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
        // A horizontal two-finger swipe over a card clears it; vertical scrolling passes through (see `_onListEvent`).
        this._scroll.connect('captured-event', (_actor, event) => this._onListEvent(event));
        // Touch dragging scrolls the list vertically; sideways drags clear a card (see `_onCardEvent`).
        for (const action of this._scroll.get_actions?.() ?? []) {
            if (Clutter.PanGesture && Clutter.PanAxis && action instanceof Clutter.PanGesture) {
                action.pan_axis = Clutter.PanAxis.Y;
                this._pan = action;
            }
        }
        // Scrolled near the end of the cards built: the next ones are built. Both are told while the list is laid
        // out, where adding or taking away cards is what #158 crashed on: after the layout, as `_snapWhenLaidOut`.
        this._scroll.vadjustment.connect('notify::value', () => this._scrolledLater());
        this._scroll.vadjustment.connect('notify::upper', () => this._scrolledLater());

        this._empty = new St.BoxLayout({...VERTICAL, style_class: 'isle-empty', x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER, x_expand: true});
        this._empty.add_child(new St.Icon({gicon: icon('isle-bell'), icon_size: iconSize(24), style_class: 'isle-empty-icon', x_align: Clutter.ActorAlign.CENTER}));
        this._empty.add_child(label('No notifications', 'isle-empty-title', {x_align: Clutter.ActorAlign.CENTER}));
        this._empty.add_child(label('You’re all caught up', 'isle-empty-hint', {x_align: Clutter.ActorAlign.CENTER}));

        const column = this._listArea = new St.Widget({layout_manager: new Clutter.BinLayout(), x_expand: true, y_expand: true});
        // "Delete", behind the card being dragged aside: one for the list, placed at that card (`_showDeleteHint`).
        this._deleteHint = new St.BoxLayout({style_class: 'isle-notification-delete', visible: false});
        this._deleteHint.add_child(new St.Icon({gicon: icon('isle-trash-red'), icon_size: iconSize(12),
            y_align: Clutter.ActorAlign.CENTER}));
        this._deleteHint.add_child(label('Delete', 'isle-notification-delete-label', {y_align: Clutter.ActorAlign.CENTER}));
        column.add_child(this._deleteHint);
        column.add_child(this._scroll);
        column.add_child(this._empty);
        // Another height (Size, Taller page): as many whole cards as fit it now. Told while the island is being laid
        // out, where a list resized (and its fade put on or taken off) is left without a layout for the frame's
        // paint, which GNOME Shell 51 can die on (#158): after it.
        column.connect('notify::height', () => this._snapWhenLaidOut());
        // Another width (the cards wrap to more lines, or fewer).
        column.connect('notify::width', () => this._snapWhenLaidOut());
        // Shown again: cards that came or went while it was hidden were never measured.
        column.connect('notify::mapped', () => column.mapped && this._snapWhenLaidOut());
        return column;
    }

    /** With more cards than fit, the list only as tall as the whole cards that fit: the last one shown is never cut,
     * and the fade at its end (as tall as the room after it) lies over empty space. All fitting, as tall as the room. */
    _snapToRows() {
        const scale = uiScale();
        // The room as the page's height gives it, before any shrinking for whole cards (see `extraHeight`).
        const room = this._listArea.height - this._extra * scale;
        const rows = this._list.get_children().filter(row => row.visible);
        if (!room || !rows.length || !this._scroll.get_stage()) {
            this._fillRoom(-1);
            this._setExtra(0);
            return;
        }
        // Not laid out since it changed (shown again, a card just added): its `width` is only what it wants, and a
        // long card measured at a wider width than it gets wraps to a line more and is cut. Snapped once laid out;
        // out of sight, as it is next shown.
        if (!this._listArea.has_allocation()) {
            if (this._listArea.mapped)
                this._snapWhenLaidOut();
            return;
        }
        const scroll = this._scroll.get_theme_node();
        // As the stylesheet has it, the same above and below, also while the bottom one is dropped (below): the
        // whole cards that fit must not change with it.
        const top = scroll.get_padding(St.Side.TOP);
        const padding = 2 * top;
        const width = this._listArea.allocation.get_width() - scroll.get_horizontal_padding();
        let used = 0, whole = 0, after = 0;
        for (const row of rows) {
            const next = used + (whole ? after : 0) + row.cardHeight(width);
            if (next + padding > room)
                break;
            used = next;
            after = row.gapHeight(width);
            whole++;
        }
        const snapped = whole && whole < rows.length;
        // Taller page, only as tall as needed: the page itself ends after the last whole card, the island's usual inset
        // below it.
        const shrink = snapped && this._fitsRows;
        const height = !snapped ? -1
            : Math.floor(used + (shrink ? top : padding + after));
        this._scroll.style = shrink ? 'padding-bottom: 0; -st-vfade-offset: 0px;' : null;
        this._fillRoom(height);
        this._setExtra(shrink ? -Math.floor((room - height) / scale) : 0);
    }

    /** `_snapToRows` once this frame is laid out: before that (mid-layout, or a layout pending) the sizes read are
     * those wanted, not those given. */
    _snapWhenLaidOut() {
        this._snapLater ||= GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._snapLater = 0;
            this._snapToRows();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** `_keepAtEnd` then `_buildMoreIfNear`, once this frame is laid out. */
    _scrolledLater() {
        this._scrolled ||= GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._scrolled = 0;
            this._keepAtEnd();
            this._buildMoreIfNear();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Settings → Alerts → Taller page with Only as tall as needed: a list that snaps to whole cards takes the page
     * up with it (see `_snapToRows`). */
    set fitsRows(fits) {
        if (fits === this._fitsRows)
            return;
        this._fitsRows = fits;
        if (!fits)
            this._setExtra(0);
    }

    get extraHeight() {
        return this._extra;
    }

    _setExtra(extra) {
        if (extra === this._extra)
            return;
        this._extra = extra;
        this.emit('extra-height-changed');
    }

    /** The list `height` stage px tall from the top, or with -1 the whole room. */
    _fillRoom(height) {
        const set = this._scroll.natural_height_set;
        if (height < 0 ? !set : set && this._scroll.natural_height === height)
            return;
        this._scroll.y_align = height < 0 ? Clutter.ActorAlign.FILL : Clutter.ActorAlign.START;
        this._scroll.height = height;
    }

    /** Updates the cards once the burst of changes it is part of is told (before the next frame) if shown, or marks
     * them stale for the next showing. */
    _onListChanged({seen = true} = {}) {
        this._stale = true;
        this._seenOnUpdate &&= seen;
        // Kept as the page goes off screen: cards of notifications cleared as the island closed go too.
        if (this.active) {
            if (this._updateLater) {
                GLib.source_remove(this._updateLater);
                this._updateLater = 0;
            }
            this._updateLater = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
                this._updateLater = 0;
                if (this._stale && !this._destroyed)
                    this._update({seen: this._seenOnUpdate});
                return GLib.SOURCE_REMOVE;
            });
        }
        this.markCold();
        this.emit('news-changed');
    }

    /** Brings the cards up to date, one made or removed for each notification that came or went (or changed); `seen`
     * false leaves them unread even while shown. */
    _update({seen = true} = {}) {
        this._stale = false;
        this._seenOnUpdate = true;
        // Critical ones first, low ones last; newest first within each.
        const notifications = listOrder(this._center.notifications);
        this._clearButton.visible = notifications.length > 0;
        this._hangBell();

        // Newest first, a card each, as a list to scroll; a card whose notification changed is made again.
        if (notifications.length <= ROWS_AT_ONCE)
            this._rowsWanted = ROWS_AT_ONCE;
        const wanted = notifications.slice(0, this._rowsWanted);
        const wantedAt = new Map(wanted.map((notification, index) => [notification, index]));
        const listed = new Set(notifications);

        // Cards of notifications gone from the list fold away; one whose notification changed is made again; one
        // past the cards built is dropped at once.
        const toLeave = [];
        const toDrop = [];
        for (const [notification, entry] of [...this._rows]) {
            if (!wantedAt.has(notification)) {
                if (listed.has(notification))
                    toDrop.push([notification, entry]);
                else
                    toLeave.push([notification, entry]);
            } else if (!this._shows(entry, notification)) {
                toDrop.push([notification, entry]);
            }
        }
        if (this._swipe && [...toLeave, ...toDrop].some(([, entry]) => entry === this._swipe.entry))
            this._cancelSwipe();
        if (this._touchSwipe && [...toLeave, ...toDrop].some(([, entry]) => entry === this._touchSwipe.entry))
            this._cancelTouchSwipe();
        for (const [notification, entry] of toLeave) {
            this._rows.delete(notification);
            entry.leaving = true;
            // The word over it goes to the card that is now the first of its kind (below).
            entry.actor.caption = null;
        }
        const incoming = new Set(toLeave.map(([, entry]) => entry));

        // Where each leaving card sits between the cards that stay: before `next` (its wanted index), after `prev`.
        const anchors = new Map();
        const leaving = [];
        let last = null;
        for (const actor of this._list.get_children()) {
            const entry = actor._entry;
            if (!entry)
                continue;
            if (entry.leaving) {
                anchors.set(entry, {prev: last, next: null});
                leaving.push(entry);
            } else {
                const index = wantedAt.get(entry.notification);
                if (index !== undefined)
                    last = index;
            }
        }
        let next = null;
        for (const actor of [...this._list.get_children()].reverse()) {
            const entry = actor._entry;
            if (!entry)
                continue;
            if (entry.leaving) {
                anchors.get(entry).next = next;
            } else {
                const index = wantedAt.get(entry.notification);
                if (index !== undefined)
                    next = index;
            }
        }

        for (const [notification, entry] of toDrop) {
            this._rows.delete(notification);
            entry.actor.destroy();
        }
        // A card made where one changed takes its place in the list.
        const made = new Set();
        for (const notification of wanted) {
            if (!this._rows.has(notification)) {
                const entry = this._row(notification);
                this._rows.set(notification, entry);
                made.add(notification);
            }
        }
        this._rows.forEach(({time, datetime}, notification) => {
            if (!made.has(notification))
                time.text = Format.ago(datetime);
        });

        // Put the leaving cards back among the wanted ones, each in the gap it held.
        const gaps = Array.from({length: wanted.length + 1}, () => []);
        for (const entry of leaving) {
            const {prev, next: after} = anchors.get(entry);
            let gap;
            if (prev !== null)
                gap = after !== null && after > prev ? Math.min(after, prev + 1) : prev + 1;
            else
                gap = after ?? wanted.length;
            gaps[gap].push(entry);
        }
        const order = [];
        wanted.forEach((notification, index) => {
            order.push(...gaps[index], this._rows.get(notification));
        });
        order.push(...gaps[wanted.length]);
        order.forEach((entry, index) => {
            const actor = entry.actor;
            if (actor.get_parent() !== this._list)
                this._list.insert_child_at_index(actor, index);
            else if (this._list.get_child_at_index(index) !== actor)
                this._list.set_child_at_index(actor, index);
        });

        // The word over the first card of each kind, among those that stay.
        const captions = groupCaptions(wanted.map(notification => urgencyRank(notification.urgency)));
        wanted.forEach((notification, index) => (this._rows.get(notification).actor.caption = captions[index]));

        // Cards cleared together ripple down from the top; a lone dismiss starts at once.
        const going = leaving.filter(entry => incoming.has(entry));
        const animating = this._leave(going);
        this._syncListVisibility();
        this._snapWhenLaidOut();
        // Removed at once instead of folding: the page's height follows them now.
        if (going.length && !animating)
            this.emit('news-changed');

        // Seen while open: no unread dot for something already on screen.
        if (this.active && seen)
            this._center.acknowledgeAll();
    }

    /** Starts the fold-away of `entries` (top to bottom), rippling down when several go together; with reduced
     * motion or away from the screen they simply go. Returns whether they are folding away. */
    _leave(entries) {
        if (!entries.length)
            return false;
        if (!St.Settings.get().enable_animations || !this.mapped) {
            entries.forEach(entry => entry.actor.destroy());
            return false;
        }
        const width = this._list.width || -1;
        entries.forEach((entry, index) => {
            const slot = entry.actor;
            this._cancelSwipeBack(entry);
            const [, natural] = slot.get_preferred_height(width);
            entry.button.can_focus = false;
            slot.clip_to_allocation = true;
            slot.height = natural;
            this._leaving.add(entry);
            const easing = {
                opacity: 0,
                height: 0,
                delay: entry.swipeOut ? 0 : Math.min(index * STAGGER_MS, STAGGER_MAX_MS),
                duration: LEAVE_MS,
                mode: Clutter.AnimationMode.EASE_OUT_QUAD,
                onStopped: () => this._finishLeave(entry),
            };
            // A swiped card keeps going in its direction while its gap folds away, instead of just fading in place.
            if (entry.swipeOut) {
                const out = width > 0 ? width : slot.width || 0;
                easing.translation_x = out * (entry.swipeOutDir < 0 ? -1 : 1);
            }
            slot.ease(easing);
        });
        return true;
    }

    /** One folded-away card is done: once all of them are, the list is fitted and the page's height told. */
    _finishLeave(entry) {
        if (this._destroyed || !this._leaving.has(entry) || entry.leavingDone)
            return;
        entry.leavingDone = true;
        entry.actor.destroy();
        if ([...this._leaving].some(each => !each.leavingDone))
            return;
        this._leaving.clear();
        this._syncListVisibility({animate: true});
        this._snapToRows();
        this.emit('news-changed');
    }

    /** Lets the list pan again or holds it still, so it never claims a sideways card drag. */
    _setPanEnabled(enabled) {
        if (this._destroyed || !this._pan || this._pan.enabled === enabled)
            return;
        this._pan.enabled = enabled;
    }

    /** The card under the pointer `(x, y)` in stage coordinates, if any. */
    _entryAt(x, y) {
        for (const entry of this._rows.values()) {
            const slot = entry.actor;
            if (!slot.mapped || entry.leaving || entry.swipeOut)
                continue;
            const [sx, sy] = slot.get_transformed_position();
            const [sw, sh] = slot.get_transformed_size();
            if (x >= sx && x < sx + sw && y >= sy && y < sy + sh)
                return entry;
        }
        return null;
    }

    /** Two-finger swipe over the list: sideways to the right, a card follows the fingers and clears past the
     * dismiss distance; vertical scrolling and leftward swipes pass through to the list. */
    _onListEvent(event) {
        if (event.type() !== Clutter.EventType.SCROLL || this._swipe?.active)
            return Clutter.EVENT_PROPAGATE;
        if (event.get_scroll_direction() !== Clutter.ScrollDirection.SMOOTH ||
            event.get_scroll_source() !== Clutter.ScrollSource.FINGER)
            return Clutter.EVENT_PROPAGATE;
        const now = GLib.get_monotonic_time() / 1000;
        let swipe = this._touchSwipe;
        if (swipe && now - swipe.at > SWIPE_GAP_MS) {
            this._finishTouchSwipe(swipe);
            swipe = null;
        }
        const [dx, dy] = event.get_scroll_delta();
        const finish = event.get_scroll_finish_flags() !== Clutter.ScrollFinishFlags.NONE;
        if (!swipe) {
            // A lone finish event, or a gesture that has not moved yet.
            if (finish || (dx === 0 && dy === 0))
                return Clutter.EVENT_PROPAGATE;
            const [x, y] = event.get_coords();
            swipe = this._touchSwipe = {entry: this._entryAt(x, y), axis: null, dx: 0, dy: 0,
                active: false, at: now, baseX: 0, width: 0, timer: 0};
        }
        swipe.at = now;
        swipe.dx += dx;
        swipe.dy += dy;
        if (swipe.axis === null) {
            const travel = Math.abs(swipe.dx) >= Math.abs(swipe.dy) ? swipe.dx : swipe.dy;
            if (Math.abs(travel) >= SWIPE_SCROLL_LOCK) {
                // The whole gesture keeps its axis once picked, so a wobble doesn't start a card swipe.
                if (Math.abs(swipe.dx) <= Math.abs(swipe.dy)) {
                    swipe.axis = 'y';
                } else if (!swipe.entry || swipe.dx >= 0) {
                    // Only rightward (smooth dx negative: content follows the fingers right) clears a card.
                    swipe.axis = 'none';
                } else {
                    swipe.axis = 'x';
                    this._startTouchSwipe(swipe);
                }
            }
        }
        if (swipe.axis === 'x') {
            this._moveTouchSwipe(swipe);
            if (finish)
                this._finishTouchSwipe(swipe);
            else
                this._scheduleTouchFinish(swipe);
            return Clutter.EVENT_STOP;
        }
        if (finish)
            this._dropTouchSwipe(swipe);
        return Clutter.EVENT_PROPAGATE;
    }

    /** Starts following a two-finger swipe with `swipe.entry`: the list pan holds. */
    _startTouchSwipe(swipe) {
        const {entry} = swipe;
        const slot = entry.actor;
        if (entry.swipeBack)
            this._cancelSwipeBack(entry);
        swipe.baseX = slot.translation_x || 0;
        swipe.width = Math.max(1, slot.width || this._list.width || 1);
        swipe.active = true;
        entry.swiping = true;
        this._setPanEnabled(false);
    }

    /** Moves the swiped card with the fingers, fading it as it nears the right edge. */
    _moveTouchSwipe(swipe) {
        const slot = swipe.entry.actor;
        let x = swipe.baseX - swipe.dx * px(SWIPE_SCROLL_PX);
        if (x < 0)
            x = 0;
        else if (x > swipe.width)
            x = swipe.width;
        slot.translation_x = x;
        slot.opacity = Math.round(255 * (1 - SWIPE_FADE * x / swipe.width));
        this._showDeleteHint(swipe.entry, x);
    }

    /** Ends a resting two-finger swipe if the touchpad never sends its finish event. */
    _scheduleTouchFinish(swipe) {
        if (swipe.timer)
            GLib.source_remove(swipe.timer);
        swipe.timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, SWIPE_GAP_MS, () => {
            swipe.timer = 0;
            if (this._touchSwipe === swipe)
                this._finishTouchSwipe(swipe);
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Forgets the two-finger swipe state and its timer. */
    _dropTouchSwipe(swipe = this._touchSwipe) {
        if (!swipe)
            return;
        if (swipe.timer) {
            GLib.source_remove(swipe.timer);
            swipe.timer = 0;
        }
        if (this._touchSwipe === swipe)
            this._touchSwipe = null;
    }

    /** Fingers lifted: a card past the dismiss distance goes out, else it glides back. */
    _finishTouchSwipe(swipe) {
        if (!swipe)
            return;
        this._dropTouchSwipe(swipe);
        if (!swipe.active)
            return;
        const {entry} = swipe;
        entry.swiping = false;
        if (!entry.leaving && !entry.swipeOut) {
            const x = entry.actor.translation_x || 0;
            if (x >= px(SWIPE_DISMISS_PX)) {
                entry.swipeOut = true;
                this._hideDeleteHint({animate: true});
                entry.notification.destroy();
            } else {
                this._snapBack(entry);
            }
        }
        this._setPanEnabled(true);
    }

    /** Stops a two-finger swipe in progress (another page shows or the card went away). */
    _cancelTouchSwipe() {
        const swipe = this._touchSwipe;
        if (!swipe)
            return;
        this._dropTouchSwipe(swipe);
        if (!swipe.active)
            return;
        const {entry} = swipe;
        entry.swiping = false;
        if (!entry.leaving && !entry.swipeOut)
            this._resetSwipe(entry);
        this._setPanEnabled(true);
    }

    /** Handles presses and drags on a card before its own buttons: holding and sliding right clears it. */
    _onCardEvent(entry, event) {
        const T = Clutter.EventType;
        const type = event.type();
        const touch = type === T.TOUCH_BEGIN || type === T.TOUCH_UPDATE || type === T.TOUCH_END || type === T.TOUCH_CANCEL;
        if (type === T.BUTTON_PRESS || type === T.TOUCH_BEGIN) {
            if (type === T.BUTTON_PRESS && event.get_button() !== Clutter.BUTTON_PRIMARY)
                return Clutter.EVENT_PROPAGATE;
            // An unreleased non-drag (the list took its pointer to pan) gives way to this press; a drag under way
            // keeps its pointer.
            if (this._swipe) {
                if (this._swipe.active)
                    return Clutter.EVENT_STOP;
                this._swipe = null;
            }
            if (entry.leaving || entry.swipeOut)
                return Clutter.EVENT_PROPAGATE;
            // A card's action or × keeps its ordinary press and click.
            for (let actor = eventActor(event); actor && actor !== entry.button; actor = actor.get_parent()) {
                if (actor instanceof St.Button)
                    return Clutter.EVENT_PROPAGATE;
            }
            const [x, y] = event.get_coords();
            const baseX = Math.max(0, entry.actor.translation_x || 0);
            const sequence = touch ? (event.get_event_sequence?.()?.get_slot?.() ?? null) : null;
            this._swipe = {entry, touch, sequence, startX: x, startY: y, baseX, x: baseX, width: 0,
                active: false, moved: false, grab: null};
            return Clutter.EVENT_PROPAGATE;
        }

        const drag = this._swipe;
        if (!drag)
            return Clutter.EVENT_PROPAGATE;
        if (drag.touch !== touch || drag.entry !== entry)
            return drag.active ? Clutter.EVENT_STOP : Clutter.EVENT_PROPAGATE;
        if (touch && (event.get_event_sequence?.()?.get_slot?.() ?? null) !== drag.sequence)
            return drag.active ? Clutter.EVENT_STOP : Clutter.EVENT_PROPAGATE;
        if (touch ? type === T.TOUCH_UPDATE : type === T.MOTION) {
            const [x, y] = event.get_coords();
            if (!drag.active && !drag.moved) {
                const dx = x - drag.startX, dy = y - drag.startY;
                if (Math.hypot(dx, dy) < px(SWIPE_START_PX))
                    return Clutter.EVENT_PROPAGATE;
                drag.moved = true;
                if (dx <= 0 || dx < Math.abs(dy))
                    return Clutter.EVENT_PROPAGATE;
                this._startSwipe(drag, x);
            }
            if (!drag.active)
                return Clutter.EVENT_PROPAGATE;
            this._moveSwipe(drag, x);
            return Clutter.EVENT_STOP;
        }
        const release = touch
            ? type === T.TOUCH_END || type === T.TOUCH_CANCEL
            : type === T.BUTTON_RELEASE && event.get_button() === Clutter.BUTTON_PRIMARY;
        if (!release)
            return drag.active ? Clutter.EVENT_STOP : Clutter.EVENT_PROPAGATE;
        if (drag.active && type !== T.TOUCH_CANCEL) {
            const [x] = event.get_coords();
            this._moveSwipe(drag, x);
        }
        const dismiss = drag.active && type !== T.TOUCH_CANCEL && drag.x >= drag.width * SWIPE_DISMISS_SHARE;
        if (drag.active || drag.moved)
            this._blockClick(entry);
        this._swipe = null;
        drag.grab?.dismiss();
        drag.grab = null;
        if (drag.active) {
            this._setPanEnabled(true);
            entry.swiping = false;
            if (dismiss) {
                entry.swipeOut = true;
                this._hideDeleteHint({animate: true});
                entry.notification.destroy();
            } else {
                this._snapBack(entry);
            }
        }
        // Letting the release through clears a pressed button; the guards above ignore its click.
        return Clutter.EVENT_PROPAGATE;
    }

    /** Starts following the pointer with `drag`: the card takes the pointer until released. */
    _startSwipe(drag, pointerX) {
        const {entry} = drag;
        const slot = entry.actor;
        if (entry.swipeBack) {
            entry.swipeEpoch = (entry.swipeEpoch ?? 0) + 1;
            entry.swipeBack = false;
            slot.remove_all_transitions();
            drag.baseX = Math.max(0, slot.translation_x || 0);
            drag.startX = pointerX;
        }
        drag.active = true;
        drag.width = Math.max(1, slot.width || this._list.width || 1);
        entry.swiping = true;
        this._setPanEnabled(false);
        // Grab the slot, not the row inside it: a grab only lets events reach actors it contains, and the slot
        // listens to the drag through its captured-event signal.
        drag.grab = global.stage.grab(slot);
        // Taken by the shell mid-drag (Super, a screenshot, a dialog): the release never comes here; the card goes back.
        drag.grab.connect('notify::revoked', () => this._swipe === drag && this._cancelSwipe());
    }

    /** Places the dragged card under the pointer, fading it as it nears the right edge. */
    _moveSwipe(drag, pointerX) {
        const slot = drag.entry.actor;
        let x = drag.baseX + (pointerX - drag.startX);
        if (x < 0)
            x = 0;
        else if (x > drag.width)
            x = drag.width;
        drag.x = x;
        slot.translation_x = x;
        slot.opacity = Math.round(255 * (1 - SWIPE_FADE * x / drag.width));
        this._showDeleteHint(drag.entry, x);
    }

    /** "Delete" where `entry`'s card was, showing as the card is `x` stage px aside: only placed and faded, nothing
     * laid out again while the card is dragged. */
    _showDeleteHint(entry, x) {
        const hint = this._deleteHint;
        if (this._hintFor !== entry) {
            this._hintFor = entry;
            const slot = entry.actor;
            const [, top] = slot.get_transformed_position();
            const [, areaTop] = this._listArea.get_transformed_position();
            hint.remove_all_transitions();
            hint.height = slot.cardBottom - slot.cardTop;
            hint.set_position(0, Math.round(top - areaTop + slot.cardTop));
            hint.show();
        }
        hint.opacity = Math.round(255 * Math.min(1, x / px(DELETE_HINT_PX)));
    }

    /** Puts "Delete" away: faded with the card gliding back, or at once. */
    _hideDeleteHint({animate = false} = {}) {
        const hint = this._deleteHint;
        if (!this._hintFor)
            return;
        this._hintFor = null;
        hint.remove_all_transitions();
        if (animate && this.mapped && St.Settings.get().enable_animations)
            hint.ease({opacity: 0, duration: SWIPE_BACK_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD, onStopped: () => hint.hide()});
        else
            hint.hide();
    }

    /** Lets go short of the dismiss distance: the card glides back into its place. */
    _snapBack(entry) {
        const slot = entry.actor;
        if (!St.Settings.get().enable_animations || !this.mapped) {
            this._resetSwipe(entry);
            return;
        }
        const epoch = entry.swipeEpoch = (entry.swipeEpoch ?? 0) + 1;
        entry.swipeBack = true;
        this._hideDeleteHint({animate: true});
        slot.ease({
            translation_x: 0,
            opacity: 255,
            duration: SWIPE_BACK_MS,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
            onStopped: () => {
                if (this._destroyed || entry.swipeEpoch !== epoch || entry.leaving || entry.swipeOut || entry.swiping)
                    return;
                entry.swipeBack = false;
                slot.translation_x = 0;
                slot.opacity = 255;
                slot.clip_to_allocation = false;
            },
        });
    }

    /** Puts a card back where it was after an interrupted drag or a snap-back. */
    _resetSwipe(entry) {
        entry.swipeEpoch = (entry.swipeEpoch ?? 0) + 1;
        entry.swipeBack = false;
        entry.swiping = false;
        this._hideDeleteHint();
        const slot = entry.actor;
        slot.remove_all_transitions();
        slot.translation_x = 0;
        slot.opacity = 255;
        slot.clip_to_allocation = false;
    }

    /** Stops a swipe in progress (the pointer was let go by the compositor, or the card is going away). */
    _cancelSwipe() {
        const drag = this._swipe;
        if (!drag)
            return;
        this._swipe = null;
        drag.grab?.dismiss();
        drag.grab = null;
        this._setPanEnabled(true);
        drag.entry.swiping = false;
        if (!drag.entry.leaving && !drag.entry.swipeOut)
            this._resetSwipe(drag.entry);
    }

    /** Stops a snap-back so a fold-away can take over from the card's current place. */
    _cancelSwipeBack(entry) {
        if (!entry.swipeBack)
            return;
        entry.swipeEpoch = (entry.swipeEpoch ?? 0) + 1;
        entry.swipeBack = false;
        entry.actor.remove_all_transitions();
        entry.actor.translation_x = 0;
        entry.actor.opacity = 255;
        entry.actor.clip_to_allocation = false;
    }

    /** Ignores the click a let-go drag might still emit on its way through the card's buttons. */
    _blockClick(entry) {
        entry.swipeBlock = GLib.get_monotonic_time() + SWIPE_CLICK_BLOCK_US;
    }

    /** Ends any fold-away at once: the page is going off screen, where no card waits on an undrawn ease. */
    _endLeaving() {
        if (!this._leaving.size)
            return;
        const entries = [...this._leaving];
        this._leaving.clear();
        for (const entry of entries) {
            // The ones that finished before the rest already let go of their actor.
            if (entry.leavingDone)
                continue;
            entry.actor.remove_all_transitions();
            entry.actor.destroy();
        }
    }

    /** Shows the list while there are cards (or cards still folding away), else the empty state, fading it in
     * when a clear has just emptied the page. */
    _syncListVisibility({animate = false} = {}) {
        const hasRows = this._rows.size > 0 || this._leaving.size > 0;
        this._scroll.visible = hasRows;
        const empty = !hasRows;
        if (empty === this._empty.visible) {
            if (!empty) {
                this._empty.remove_all_transitions();
                this._empty.opacity = 255;
            }
            return;
        }
        this._empty.remove_all_transitions();
        this._empty.opacity = 255;
        this._empty.visible = empty;
        if (empty && animate && this.mapped && St.Settings.get().enable_animations) {
            this._empty.opacity = 0;
            this._empty.ease({opacity: 255, duration: EMPTY_FADE_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
        }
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
            notification.datetime, notification.urgency, this._sharing,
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

    /** The theme changed (the island asks, see its `refreshTheme`): the lit bell takes that look's colour. */
    syncTheme() {
        this._updateDnd();
    }

    /** The bell is crossed out on a lit button, and the note shows, while Do Not Disturb is on. */
    _updateDnd() {
        const on = this._center.dnd;
        if (on)
            this._dndButton.add_style_pseudo_class('checked');
        else
            this._dndButton.remove_style_pseudo_class('checked');
        // Lit, the button is white on Black (a dark bell) and the accent on glass (a white one).
        setButtonIcon(this._dndButton, !on ? 'isle-bell' : Theme.translucent() ? 'isle-bell-off' : 'isle-bell-off-dark');
        this._dndNote.visible = on;
    }

    /** A row: the app's icon, who and what on one line (the rest of a long text cut with "…"), its buttons under
     * them, and when; × under the pointer. Returns the card's entry (`actor` is its slot, with the gap under it). */
    _row(notification) {
        const entry = {leaving: false, leavingDone: false, swiping: false, swipeOut: false,
            swipeBack: false, swipeOutDir: 1, swipeBlock: 0, swipeEpoch: 0};
        const content = new St.BoxLayout({style_class: 'isle-notification', x_expand: true});
        const badge = notificationBadge(notificationIcon(notification));
        content.add_child(badge);

        // On one line: a title may hold line breaks too.
        const title = label(shownText((notification.title || notification.source?.title || '').replace(/\s+/g, ' ').trim()),
            'isle-notification-title', {y_align: Clutter.ActorAlign.CENTER});
        title.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        const line = new St.BoxLayout({style_class: 'isle-notification-line', x_expand: true});
        line.add_child(title);
        // While the screen is shared, only who wrote, not what.
        const text = this._bodyText(notification);
        if (text) {
            const body = label(text, 'isle-notification-body', {x_expand: true, y_align: Clutter.ActorAlign.CENTER});
            body.clutter_text.ellipsize = Pango.EllipsizeMode.END;
            line.add_child(body);
        }
        const texts = new St.BoxLayout({...VERTICAL, style_class: 'isle-notification-texts', x_expand: true,
            y_align: Clutter.ActorAlign.CENTER});
        texts.add_child(line);
        content.add_child(texts);
        // Its buttons, as GNOME's banner had them, on a line of their own; not while the screen is shared.
        const actions = this._sharing ? [] : (notification.actions ?? []).slice(0, MAX_ACTIONS);
        if (actions.length) {
            // Whole, never cut: those that don't fit go on to a line below.
            const buttons = new St.Widget({style_class: 'isle-notification-actions', x_expand: true,
                layout_manager: new WrapLayout(px(6))});
            for (const action of actions) {
                buttons.add_child(pillButton(action.label, 'isle-pill-small isle-notification-action', () => {
                    if (this._clickBlocked(entry))
                        return;
                    action.activate();
                    this.emit('request-close');
                }));
            }
            texts.add_child(buttons);
        }
        // Buttons under the line: from the top, the icon and the time level with the title.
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
        const dismiss = iconButton('isle-close-symbolic', 'isle-button-flat isle-notification-dismiss', () => {
            if (!this._clickBlocked(entry))
                notification.destroy();
        }, {size: 10, accessibleName: 'Dismiss'});
        dismiss.y_align = Clutter.ActorAlign.CENTER;
        tools.add_child(dismiss);
        corner.add_child(tools);
        content.add_child(corner);

        const row = pressable(new St.Button({style_class: `isle-notification-row ${urgencyClass(notification.urgency)}`.trim(),
            child: content, x_expand: true, can_focus: true}), {dims: true});
        row.connect('clicked', () => {
            if (this._clickBlocked(entry))
                return;
            notification.activate();
            this.emit('request-close');
        });
        row.connect('notify::hover', () => {
            tools.show();
            tools.ease({opacity: row.hover ? 255 : 0, duration: 120,
                onComplete: () => (tools.visible = row.hover)});
            time.ease({opacity: row.hover ? 0 : 255, duration: 120});
        });
        const slot = new NotificationSlot(row);
        Object.assign(entry, {actor: slot, button: row, notification, time, datetime: notification.datetime,
            shown: this._shown(notification)});
        slot._entry = entry;
        slot.connect('captured-event', (_slot, event) => this._onCardEvent(entry, event));
        slot.connect('destroy', () => {
            if (this._swipe?.entry !== entry)
                return;
            this._swipe.grab?.dismiss();
            this._swipe = null;
            this._setPanEnabled(true);
            entry.swiping = false;
        });
        return entry;
    }

    /** Whether a card is going, being dragged, snapping back, or still letting go of its press. */
    _clickBlocked(entry) {
        return entry.leaving || entry.swipeOut || entry.swiping || entry.swipeBack ||
            (entry.swipeBlock > 0 && GLib.get_monotonic_time() < entry.swipeBlock);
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

    /** Leaves no swipe or fold-away running off screen. */
    onDeactivate() {
        this._cancelSwipe();
        this._cancelTouchSwipe();
        this._rows.forEach(entry => entry.swipeBack && this._resetSwipe(entry));
        if (!this._leaving.size)
            return;
        this._endLeaving();
        this._syncListVisibility();
        this._snapToRows();
        this.emit('news-changed');
    }

    /** Opening the page counts as seeing them all. */
    onActivate() {
        if (this._leaving.size) {
            this._endLeaving();
            this._stale = true;
        }
        this._center.acknowledgeAll();
        // Rebuilt only if something came or went while it was closed; else just the times move on.
        if (this._stale) {
            GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
                if (this._stale && !this._destroyed)
                    this._update();
                return GLib.SOURCE_REMOVE;
            });
        } else {
            this._rows.forEach(({time, datetime}) => (time.text = Format.ago(datetime)));
        }
    }

    /** Lets go of the notification center's signals. */
    _onDestroy() {
        if (this._snapLater)
            GLib.source_remove(this._snapLater);
        if (this._scrolled)
            GLib.source_remove(this._scrolled);
        if (this._updateLater)
            GLib.source_remove(this._updateLater);
        this._cancelSwipe();
        this._dropTouchSwipe();
        this._centerHandlers.forEach(id => this._center.disconnect(id));
        this._leaving.clear();
    }
});
