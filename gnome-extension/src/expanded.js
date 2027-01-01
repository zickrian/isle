// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Meta from 'gi://Meta';
import St from 'gi://St';

import {Choices} from './choices.js';
import {LevelSign} from './barView.js';
import {timerColor} from './compact.js';
import {VERTICAL, displayScale, iconSize, onUiScale, px, uiScale} from './compat.js';
import * as Format from './format.js';
import {islandRoom} from './homeRules.js';
import {paced} from './motion.js';
import {tallPageHeight} from './notificationRules.js';
import * as Playback from './playback.js';
import {watchClock} from './wallClock.js';
import {Bars, PrivacyDots, RecordingDot, Ring, easeTo, fence, icon, iconButton, label, pressable, reveal,
    slideBy} from './widgets.js';

/** Sizes and distances in CSS pixels (see `px`). */
export const EXPANDED_WIDTH = 600;
/** The least room between the tabs and the status on the right. */
const HEADER_GAP = 16;
export const PAGE_HEIGHT = 150;
/** Settings → Appearance → Size: Large makes the open island wider and every page taller, each laying itself out for
 * the room (a larger cover, ring and month, more rows and cards). */
export const LARGE_WIDTH = 720;
export const LARGE_PAGE_HEIGHT = 210;
/** Room below the page, as at its sides (.isle-page): 20 px all round, cards' 12 px corners concentric with the 32. */
export const BOTTOM_PADDING = 20;

/** With Settings → Behaviour → Switch tabs on hover: the pointer rests this long on a tab before its page opens
 * (ms), so passing over the tabs opens none; and not this soon after the island opened under the pointer. */
const HOVER_TAB_MS = 150;
const HOVER_TAB_AFTER_OPEN_MS = 400;

/** Each page's tab: its icon, and the label shown while it is open (Home's cards are captioned the same). */
export const TABS = {
    call: {icon: 'isle-phone', label: 'Call'},
    home: {icon: 'isle-home', label: 'Home'},
    music: {icon: 'isle-music', label: 'Music'},
    notifications: {icon: 'isle-bell', label: 'Notifications'},
    focus: {icon: 'isle-timer', label: 'Timer'},
    reminders: {icon: 'isle-tasks', label: 'Reminders'},
    shelf: {icon: 'isle-shelf', label: 'Shelf'},
    calendar: {icon: 'isle-calendar', label: 'Calendar'},
    apps: {icon: 'isle-apps', label: 'Apps'},
    devices: {icon: 'isle-headphones', label: 'Devices'},
    usage: {icon: 'isle-gauge', label: 'Usage'},
    system: {icon: 'computer-symbolic', filled: 'computer-symbolic', label: 'System'},
};
/** How bright a tab's icon is: open, under the pointer, otherwise. */
const TAB_OPACITY = {open: 255, hover: 200, idle: 140};
/** The settings icon's, as bright as the sparkle's colour (0.6) beside it. */
const SETTINGS_OPACITY = 153;

/** The music bars' opacity while the song is paused, as on the closed island. */
const PAUSED_BARS_OPACITY = 110;
const SLIDE_DISTANCE = 48;
const SLIDE_DURATION = 260;
/** While open, a page that changed out of sight is built and laid out ahead this long after, at most this
 * often (a download's notification updates every second), each shown out of sight for this long. */
const OPEN_WARM_MS = 600;
const OPEN_WARM_GAP_MS = 10000;
const OPEN_WARM_STEP_MS = 60;
/** Touchpad travel (in wheel clicks) over the header that turns a page; one page a swipe. */
const SWIPE_STEP = 1.5;
/** Wheel travel over the header that turns a page; a long spin turns several. */
const WHEEL_STEP = 1;
/** Minimum time between pages turned by a spinning wheel. */
const WHEEL_REPEAT_MS = 200;
/** GNOME's bar and the header in each other's place, one fading out before the other comes. */
const HEADER_OUT_MS = 110;
const HEADER_IN_MS = 180;
/** The line at the top edge: its width filled and the room kept beside it (CSS px), and its time going away. */
const EDGE_WIDTH = 72;
const EDGE_CLEAR = 16;
const EDGE_AWAY_MS = 160;
/** A pause this long between scroll events starts a new gesture. */
const GESTURE_GAP_MS = 180;

// Header and pager of the open island; the island itself sizes and tints around it.
export const ExpandedView = GObject.registerClass({
    Signals: {
        'page-changed': {},
        // The page slide finished; the new page is in its final place.
        'page-settled': {},
        // The current page wants the island wider or narrower.
        'width-changed': {},
        // The open page is another height (see `pageHeight`).
        'height-changed': {},
        // The current page's tint colour changed; see `tint`.
        'tint-changed': {},
        // The current page's 'aura' tint moved: time (s), level (0..1).
        'tint-motion': {param_types: [GObject.TYPE_DOUBLE, GObject.TYPE_DOUBLE, GObject.TYPE_DOUBLE]},
        // The mic button: open the voice assistant.
        'voice-requested': {},
        // The gear by the clock: Isle's settings.
        'settings-requested': {},
        'quick-settings-requested': {},
        'capture-requested': {},
    },
}, class ExpandedView extends St.BoxLayout {
    /** `privacy` and `call` feed the header's status; `pages` are built by the island, in tab order. */
    _init(daemon, privacy, call, settings, pages) {
        super._init({...VERTICAL, style_class: 'isle-expanded', width: px(EXPANDED_WIDTH)});
        this._daemon = daemon;
        this._privacy = privacy;
        this._call = call;
        this._settings = settings;
        this._pages = pages;
        // Some pages (Call) have no tab until there is something on them.
        this._index = Math.max(0, pages.findIndex(page => page.available));
        this._active = false;
        this._idle = false;
        this._activeSince = 0;
        this._hoverTabId = 0;
        /** Where the pointer was as hovering last opened a page (see `_onTabHover`). */
        this._hoverTabAt = null;
        this._width = px(EXPANDED_WIDTH);
        /** The display the island opens on: its logical width, the island's shoulders there (CSS px) and the room
         * kept each side; see `room`. */
        this._room = {monitor: Infinity, shoulder: 0, side: 0};
        this._stripWidth = 0;
        /** Whether the tabs leave out the open one's name: with every name the header would pass the display. */
        this._tabsCompact = false;
        /** Settings → Icon-only tabs: no tab says its name, the open one today's pill round its icon alone. */
        this._iconOnly = settings.get_boolean('icon-only-tabs');
        /** With Settings → Alerts → Taller page, the room the Notifications page grows into (see `notificationsRoom`). */
        this._notificationsRoom = null;
        /** See `pageRoom`; until the controller says, no limit. */
        this._pageRoom = Infinity;
        this._notificationsFit = true;
        /** Set once smooth scrolling is seen; its click-style copies are then dropped. */
        this._smoothScrolling = false;
        this._lastFlip = 0;
        /** The scroll gesture over the header in progress: travel so far, and whether it turned a page. */
        this._gesture = {dx: 0, dy: 0, flipped: false, at: 0};
        // Before any page sees them (Usage steps through its providers by scrolls).
        this.connect('captured-event', (_actor, event) => this._dropScrollCopies(event));

        this._header = this._buildHeader();
        // The open tab's name is only measured right once on the stage. Measured as soon as it is on one,
        // even while the island is closed, so opening it already knows the width its tabs need.
        this.connect('notify::mapped', () => {
            if (this.mapped)
                this._syncTabs();
        });
        this.connect('notify::stage', () => {
            if (this.get_stage())
                this._syncTabs();
        });
        this.add_child(this._header);
        this.add_child(this._buildPager());
        // Anchor the native menu at the bottom of the island, clear of the open page.
        const bottom = this.menuAnchor = new St.Widget();
        this.add_child(bottom);
        onUiScale(bottom, scale => {
            bottom.height = BOTTOM_PADDING * scale;
            this._pagerArea.height = this.pageHeight * scale;
        });

        for (const page of pages) {
            page.connect('width-changed', () => {
                if (page === this.page)
                    this._syncWidth();
            });
            page.connect('tint-changed', () => {
                if (page === this.page)
                    this.emit('tint-changed');
            });
            page.connect('tint-motion', (_page, time, level, bloom) => {
                if (page === this.page)
                    this.emit('tint-motion', time, level, bloom);
            });
            page.connect('news-changed', () => {
                this._syncTabs();
                // Notifications came or went: the taller page is as tall as they need.
                if (page.name === 'notifications' && this._notificationsRoom !== null && this._notificationsFit) {
                    this._syncPageHeights();
                    this.syncHeight();
                }
            });
            page.connect('availability-changed', () => this._onAvailabilityChanged(page));
            page.connect('extra-height-changed', () => {
                this._syncPageHeights();
                if (page === this.page)
                    this.syncHeight();
            });
            page.connect('cold', () => this._scheduleOpenWarm());
        }
        // A card's body on Home opens its page.
        this.pageNamed('home')?.connect('open-page', (_home, name) => this.showPage(name));
        this._settings.connectObject('changed::home-cards', () => this._syncWidth(),
            'changed::icon-only-tabs', () => {
                this._iconOnly = this._settings.get_boolean('icon-only-tabs');
                this._syncWidth();
            },
            'changed::standalone-island', () => {
                this.quickSettingsButton.visible = this._settings.get_boolean('standalone-island');
                this._syncWidth();
            },
            'changed::capture-button', () => {
                this._syncCaptureButton();
                this._syncWidth();
            }, this);

        this._daemonChanged = daemon.connect('changed', (_daemon, key) => {
            if (key === 'nowPlaying' || key === 'pomodoro')
                this._updateHeader();
        });
        this._privacyChanged = privacy.connect('changed', () => this._updateHeader());
        this._callChanged = call.connect('changed', () => this._updateHeader());
        this._syncPage();
        this._syncWidth();
        // Another scale, font or theme: the tab names are measured again, and the width with them.
        onUiScale(this, () => {
            this._nameWidths.clear();
            this._syncTabs();
        }, {now: false});
        this._themeChanged = St.ThemeContext.get_for_stage(global.stage).connect('changed', () => this._nameWidths.clear());
        this.connect('destroy', () => this._onDestroy());
    }

    /** Tabs on the left, status and clock on the right. */
    _buildHeader() {
        // Reactive from the start (never toggled, no hover tracked): scrolls over it turn pages.
        const header = new St.Widget({layout_manager: new Clutter.BinLayout(), style_class: 'isle-header', reactive: true});
        header.connect('scroll-event', (_actor, event) => {
            if (this._onStatusScroll && this._status.contains(global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, ...event.get_coords())))
                return this._onStatusScroll(event);
            return this._flipFromScroll(event);
        });
        this._choices = this._buildTabs();
        this._tabsBox = this._choices.row;
        header.add_child(this._choices);

        // Right: a running recording (click to stop), privacy dots, music, the focus ring and the clock.
        // A call has its own green tab on the left.
        const status = this._status = new St.BoxLayout({style_class: 'isle-header-status', x_expand: true, x_align: Clutter.ActorAlign.END, y_align: Clutter.ActorAlign.CENTER});
        const recordingBox = new St.BoxLayout({style_class: 'isle-recording-pill-box'});
        recordingBox.add_child(new RecordingDot());
        this._recordingTime = label('', 'isle-recording-time');
        recordingBox.add_child(this._recordingTime);
        this._recordingButton = pressable(new St.Button({
            style_class: 'isle-recording-pill',
            child: recordingBox,
            accessible_name: 'Stop recording',
            visible: false,
            y_align: Clutter.ActorAlign.CENTER,
        }));
        this._recordingButton.connect('clicked', () => this._privacy.stopRecording());
        this._privacyDots = new PrivacyDots();
        this._headerBars = new Bars({height: 14});
        status.add_child(this._recordingButton);
        status.add_child(this._privacyDots);
        status.add_child(this._headerBars);
        // The assistant, as AI rather than a microphone: it listens, and it can be typed to.
        this._micButton = iconButton('isle-sparkle-symbolic', 'isle-button-flat isle-header-mic',
            () => this.emit('voice-requested'), {size: 15, accessibleName: 'AI assistant'});
        status.add_child(this._micButton);
        this._captureButton = null;
        this._syncCaptureButton();

        const clock = this._clock = new St.BoxLayout({y_align: Clutter.ActorAlign.CENTER, reactive: true});
        this._headerRing = new Ring({size: 15, lineWidth: 2.5, hand: true});
        this._date = label('', 'isle-header-date');
        this._time = label('', 'isle-header-time', {y_align: Clutter.ActorAlign.END});
        // With a 12-hour clock, AM or PM after it, smaller (a label of its own, as in the closed island).
        this._meridiem = label('', 'isle-header-meridiem', {y_align: Clutter.ActorAlign.END, visible: false});
        const time = this._timeBox = new St.BoxLayout({style_class: 'isle-header-time-box', y_align: Clutter.ActorAlign.CENTER});
        time.add_child(this._time);
        time.add_child(this._meridiem);
        // In a row of their own: a level in the clock's place (see LevelSign) puts the row away whole, and the timer's
        // ring comes and goes in it meanwhile.
        const row = new St.BoxLayout({style_class: 'isle-header-clock'});
        row.add_child(this._headerRing);
        row.add_child(this._date);
        row.add_child(time);
        clock.add_child(row);
        status.add_child(clock);
        this.quickSettingsButton = iconButton('open-menu-symbolic', 'isle-button-flat isle-header-settings',
            () => this.emit('quick-settings-requested'), {size: 15, accessibleName: _('Quick Settings')});
        this.quickSettingsButton.visible = this._settings.get_boolean('standalone-island');
        status.add_child(this.quickSettingsButton);
        const settings = iconButton('isle-settings', 'isle-button-flat isle-header-settings',
            () => this.emit('settings-requested'), {size: 15, accessibleName: 'Settings'});
        // Its icon is an image, which takes no CSS colour: dimmed as the sparkle beside it, lit under the pointer.
        settings.child.opacity = SETTINGS_OPACITY;
        settings.connect('notify::hover', () => settings.child.ease({opacity: settings.hover ? 255 : SETTINGS_OPACITY, duration: 120}));
        status.add_child(settings);
        header.add_child(status);
        return header;
    }

    /** The screenshot button before the sparkle while Settings → Look → Capture button is on; none built while off. */
    _syncCaptureButton() {
        const on = this._settings.get_boolean('capture-button');
        if (on === Boolean(this._captureButton))
            return;
        if (on) {
            const capture = this._captureButton = iconButton('isle-capture', 'isle-button-flat isle-header-settings',
                () => this.emit('capture-requested'), {size: 15, accessibleName: 'Take a screenshot'});
            // An image, as the gear's: dimmed alike, lit under the pointer.
            capture.child.opacity = SETTINGS_OPACITY;
            capture.connect('notify::hover', () => capture.child.ease({opacity: capture.hover ? 255 : SETTINGS_OPACITY, duration: 120}));
            this._status.insert_child_below(capture, this._micButton);
        } else {
            this._captureButton.destroy();
            this._captureButton = null;
        }
    }

    /** Whether the voice assistant is on, to show its mic button. */
    set voiceEnabled(enabled) {
        this._micButton.visible = enabled;
        // The header's width goes with it: an open island fits it now, as it would opened anew.
        this._syncWidth();
    }

    /** A tab per page; the open one is lit and says its name. */
    _buildTabs() {
        const tabs = new Choices({litClass: 'isle-tab-lit', rowClass: 'isle-tabs', x_expand: true, x_align: Clutter.ActorAlign.START, y_align: Clutter.ActorAlign.CENTER});
        /** The open name's width per page name, measured once (see `_syncTabs`); by name, as tabs may move. */
        this._nameWidths = new Map();
        this._remeasure = 0;
        this._tabs = this._pages.map(page => {
            const {icon: iconName, filled = `${iconName}-fill`, label: text} = TABS[page.name];
            const glyph = new St.Widget({layout_manager: new Clutter.BinLayout(), y_align: Clutter.ActorAlign.CENTER});
            const tabIcon = new St.Icon({gicon: icon(iconName), icon_size: iconSize(16)});
            glyph.add_child(tabIcon);
            // Something new waits on this page (unseen notifications).
            const badge = new St.Widget({
                style_class: 'isle-tab-badge',
                x_expand: true,
                y_expand: true,
                x_align: Clutter.ActorAlign.END,
                y_align: Clutter.ActorAlign.START,
                visible: false,
            });
            glyph.add_child(badge);
            const name = label(text, 'isle-tab-label', {y_align: Clutter.ActorAlign.CENTER});
            // The name opens and closes by width, so the tabs beside it slide over instead of jumping.
            const nameClip = new St.Widget({layout_manager: new Clutter.BinLayout(), clip_to_allocation: true, width: 0, y_align: Clutter.ActorAlign.CENTER});
            nameClip.add_child(name);
            // Closed, the name lies in no view and is laid out at 1x: on a display Mutter scales (St at 1) it is a
            // pixel wider or narrower once it shows there, so it is measured again then, before the next frame (its
            // new size is not known yet as the scale changes).
            name.connect('resource-scale-changed', () => {
                if (!this._nameWidths.has(page.name) || this._remeasure)
                    return;
                this._remeasure = global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
                    this._remeasure = 0;
                    this._nameWidths.clear();
                    this._syncTabs();
                    return false;
                });
            });
            const box = new St.BoxLayout({style_class: 'isle-tab-box'});
            box.add_child(glyph);
            box.add_child(nameClip);
            const tab = pressable(new St.Button({
                style_class: `isle-tab isle-tab-${page.name}`,
                child: box,
                can_focus: true,
                track_hover: true,
                accessible_name: text,
                y_align: Clutter.ActorAlign.CENTER,
            }));
            // Drawn in lines; filled while its page is open (`-fill`, see `_syncTabs`).
            const entry = {page, tab, icon: tabIcon, name, nameClip, badge, gicons: [icon(iconName), icon(filled)]};
            // Its page wherever it is now: the tabs may be put in another order (`order`).
            tab.connect('clicked', () => {
                this._cancelHoverTab();
                this.showPage(this._pages.indexOf(page));
            });
            // Hovering fades its icon only: nothing else of the tabs changes, unless hovering opens pages (Settings).
            tab.connect('notify::hover', () => {
                this._syncTabIcon(entry);
                this._onTabHover(entry);
            });
            tabs.add(tab);
            return entry;
        });
        return tabs;
    }

    /** With hovering set to open pages: the tab's page, once the pointer has rested on it. */
    _onTabHover({page, tab}) {
        this._cancelHoverTab();
        if (!tab.hover || !this._active || !this._settings.get_boolean('hover-tabs') || page === this.page ||
            GLib.get_monotonic_time() / 1000 - this._activeSince < paced(HOVER_TAB_AFTER_OPEN_MS))
            return;
        // The tabs slide as one opens: a tab that came under a pointer at rest was not pointed at.
        const [x, y] = global.get_pointer();
        if (this._hoverTabAt && Math.abs(x - this._hoverTabAt[0]) < 2 && Math.abs(y - this._hoverTabAt[1]) < 2)
            return;
        this._hoverTabId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, HOVER_TAB_MS, () => {
            this._hoverTabId = 0;
            if (tab.hover && this._active) {
                this._hoverTabAt = global.get_pointer();
                this.showPage(this._pages.indexOf(page));
            }
            return GLib.SOURCE_REMOVE;
        });
    }

    _cancelHoverTab() {
        if (this._hoverTabId)
            GLib.source_remove(this._hoverTabId);
        this._hoverTabId = 0;
    }

    /** The tab's icon as bright as its state (open, hovered or idle), fading with its background. */
    _syncTabIcon(entry) {
        if (!entry)
            return;
        const {tab, icon: tabIcon} = entry;
        // 150 ms, as the tab's background in the stylesheet.
        const open = this._tabs[this._index] === entry;
        const opacity = TAB_OPACITY[open ? 'open' : tab.hover ? 'hover' : 'idle'];
        if (tabIcon.opacity !== opacity)
            easeTo(tabIcon, {opacity}, 150);
    }

    /** `name`'s tab shows `iconName` (and its `-fill` while open) in place of its own; null gives its own back. */
    setTabIcon(name, iconName) {
        const entry = this._tabs.find(({page}) => page.name === name);
        const own = TABS[name];
        const [plain, filled] = iconName ? [iconName, `${iconName}-fill`] : [own.icon, own.filled ?? `${own.icon}-fill`];
        entry.gicons = [icon(plain), icon(filled)];
        entry.icon.gicon = entry.gicons[entry.open ? 1 : 0];
    }

    /** Lights the open page's tab and shows which pages have news. */
    _syncTabs() {
        const animate = this.mapped && St.Settings.get().enable_animations;
        this._tabs.forEach((entry, index) => {
            const {tab, icon: tabIcon, gicons, name, nameClip, badge} = entry;
            const open = index === this._index;
            const available = this._pages[index].available;
            if (tab.visible !== available)
                tab.visible = available;
            reveal(badge, !open && Boolean(this._pages[index].hasNews));
            // Measured once on the stage (styled), then kept: measuring right after the restyle below would
            // style and lay the name out in this frame. Until then the open name keeps its width.
            let width = 0;
            if (open && !this._tabsCompact) {
                const key = this._pages[index].name;
                if (!this._nameWidths.has(key) && this.get_stage()) {
                    // In the current style: just after a scale change its text would still be the old size.
                    name.ensure_style();
                    this._nameWidths.set(key, name.get_preferred_width(-1)[1]);
                }
                width = this._nameWidths.get(key) ?? nameClip.width;
            }
            // Only a tab that opened, closed or got its name's width changes: touching the others would restyle
            // or measure them in the frame the pages start to slide.
            if (entry.open === open && entry.width === width)
                return;
            entry.open = open;
            entry.width = width;
            if (open)
                this._choices.choose(tab);
            const gicon = gicons[open ? 1 : 0];
            if (tabIcon.gicon !== gicon)
                tabIcon.gicon = gicon;
            nameClip.remove_all_transitions();
            name.remove_all_transitions();
            if (animate) {
                easeTo(nameClip, {width}, paced(SLIDE_DURATION), Clutter.AnimationMode.EASE_OUT_CUBIC);
                easeTo(name, {opacity: width ? 255 : 0}, paced(SLIDE_DURATION));
            } else {
                nameClip.width = width;
                name.opacity = width ? 255 : 0;
            }
            this._syncTabIcon(entry);
        });
        // The open tab's name may need more room.
        this._syncWidth();
    }

    /** Every page stacked in one clipped area, only the open one shown. */
    _buildPager() {
        const area = this._pagerArea = new St.Widget({layout_manager: new Clutter.BinLayout()});

        this._pager = new St.Widget({
            layout_manager: new Clutter.BinLayout(),
            clip_to_allocation: true,
            x_expand: true,
            y_expand: true,
        });
        for (const page of this._pages) {
            page.x_expand = page.y_expand = true;
            // At its own height from the top, whatever the area's: while a taller page slides out (or in), the
            // area keeps its room, and the other page's content stays where it rests as the island grows or shrinks.
            page.y_align = Clutter.ActorAlign.START;
            page.hide();
            this._pager.add_child(page);
        }
        fence(this._pager);
        this.page.show();
        area.add_child(this._pager);
        return area;
    }

    /** The header sits in the top bar, so it is exactly as tall. */
    set topInset(height) {
        this._header.height = height;
    }

    /** The least width, in stage px, for GNOME's bar to fit in the header's place (see panelHost.js); 0 for none. */
    set stripWidth(width) {
        if (width === this._stripWidth)
            return;
        this._stripWidth = width;
        this._syncWidth();
    }

    /** With GNOME's bar in the island: a short line at the top edge shows the time left to it (see `holdEdge`), and `onScroll` hears the wheel over the status side. */
    hostBar({onScroll}) {
        this._edge = new St.Widget({style_class: 'isle-edge', x_expand: true, y_expand: true, x_align: Clutter.ActorAlign.START,
            y_align: Clutter.ActorAlign.START, opacity: 0});
        this._edge.set_pivot_point(0.5, 0);
        this._header.add_child(this._edge);
        this._onStatusScroll = onScroll;
        this._level = new LevelSign(this._clock);
    }

    /** The line at the edge grows from its middle over `ms`, the time left for the pointer to stay there; 0 puts it away.
     * It sits in the middle of the room between the tabs and the status, so never over either, however many tabs. */
    holdEdge(ms) {
        const line = this._edge;
        if (!line)
            return;
        line.remove_all_transitions();
        if (!ms) {
            line.ease({opacity: 0, duration: EDGE_AWAY_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
            return;
        }
        const [tabs, status] = [this._choices, this._status].map(actor => actor.get_allocation_box());
        const [from, to] = tabs.x1 < status.x1 ? [tabs.x2, status.x1] : [status.x2, tabs.x1];
        line.width = Math.round(Math.max(0, Math.min(px(EDGE_WIDTH), to - from - px(EDGE_CLEAR))));
        line.translation_x = Math.round((from + to - line.width) / 2 - line.get_allocation_box().x1);
        line.scale_x = 0;
        line.opacity = 255;
        line.ease({scale_x: 1, duration: ms, mode: Clutter.AnimationMode.EASE_IN_OUT_QUAD});
    }

    /** Whether GNOME's bar is in the header's place: the same row, so nothing below it moves. */
    set headerAway(away) {
        if (away === this._headerAway)
            return;
        this._headerAway = away;
        this._header.ease({opacity: away ? 0 : 255, duration: away ? HEADER_OUT_MS : HEADER_IN_MS, delay: away ? 0 : HEADER_OUT_MS,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD});
    }

    /** Shows a level in the clock's place for a moment (see LevelSign). */
    flashLevel(alert, gicon) {
        this._level?.flash(alert, gicon);
    }

    /** The open page. */
    get page() {
        return this._pages[this._index];
    }

    /** The open page's height, in CSS pixels. */
    get pageHeight() {
        return this.page.pageHeight ?? PAGE_HEIGHT;
    }

    /** Large (Settings → Size): wider, and every page taller, laid out for it (see `Page.onPageHeight`). */
    set large(large) {
        if (large === this._large)
            return;
        this._large = large;
        for (const page of this._pages) {
            // Its type larger too (the stylesheet's "Large type").
            if (large)
                page.add_style_class_name('isle-large');
            else
                page.remove_style_class_name('isle-large');
        }
        this._syncPageHeights();
        this._syncWidth();
        this.syncHeight();
    }

    get large() {
        return Boolean(this._large);
    }

    /** The room below the header Home's further rows of cards may take (CSS px; see `homeLayout`). */
    set pageRoom(room) {
        if (room === this._pageRoom)
            return;
        this._pageRoom = room;
        this._syncWidth();
    }

    /** Settings → Alerts → Taller page (#94): the room below the header down to the middle of the display (CSS px),
     * which the Notifications page grows into; null for it as tall as the others. */
    set notificationsRoom(room) {
        if (room === this._notificationsRoom)
            return;
        this._notificationsRoom = room;
        this._syncPageHeights();
        this.syncHeight();
    }

    /** Settings → Alerts → Only as tall as needed: the taller page grows by the cards it has; off, always all the way. */
    set notificationsFit(fit) {
        if (fit === this._notificationsFit)
            return;
        this._notificationsFit = fit;
        this._syncPageHeights();
        this.syncHeight();
    }

    /** Each page as tall as Size says, the Notifications page taller with Taller page on, by the cards it has; and
     * any page by what it holds open (`extraHeight`). */
    _syncPageHeights() {
        const height = this._large ? LARGE_PAGE_HEIGHT : PAGE_HEIGHT;
        for (const page of this._pages) {
            if (page.name === 'notifications')
                page.fitsRows = this._notificationsRoom !== null && this._notificationsFit;
            if (page.name === 'notifications' && this._notificationsRoom !== null) {
                // Never shorter than the other pages: ending on the last whole card only trims what the taller page grew.
                page.pageHeight = Math.max(height, page.extraHeight + tallPageHeight(height, this._notificationsRoom, this._large,
                    this._notificationsFit ? page.cards : Infinity));
            } else {
                page.pageHeight = page.extraHeight + height;
            }
        }
    }

    /** Sizes the pages' area to the open page, telling the island when that is another height: it grows or shrinks
     * at its bottom, the header where it is. */
    syncHeight() {
        const height = this.pageHeight;
        if (height === this._shownHeight)
            return;
        // Shorter: the page sliding out keeps its room until it is gone, as the island shrinks round it.
        const shrinking = this._shownHeight !== undefined && height < this._shownHeight && this._sliding;
        this._shownHeight = height;
        if (!shrinking)
            this._pagerArea.height = px(height);
        this.emit('height-changed');
    }

    /** The width the island should have (stage px, even): the current page's, and never less than the header needs;
     * never past the display (see `room`). Home's cards are fitted here, whichever page shows, so it is ready. */
    get preferredWidth() {
        const header = this._headerWidth();
        const least = Math.max(px(this._large ? LARGE_WIDTH : EXPANDED_WIDTH), header, this._stripWidth);
        const room = this._fittingRoom(least);
        this._fitHome(header, room);
        // A page asks for more than the usual width (lyrics, Home's cards, the Calendar's words), never less.
        const wanted = Math.max(this.page.preferredWidth ?? 0, least);
        return Math.min(Math.ceil(wanted / 2) * 2, this._roomWidth(room));
    }

    /** `room`, beside the top bar's items only where the island still fits there at its `least` (stage px): with a
     * side of the bar wider than that leaves (another extension's taskbar, many indicators), it opens over them, as
     * it always did, rather than shrink until its header overlaps (#130). */
    _fittingRoom(least) {
        if (this._room.side && this._roomWidth(this._room) < least)
            return {...this._room, side: 0};
        return this._room;
    }

    /** The display the island opens on: `monitor` its logical width, `shoulder` the open island's shoulders there
     * (CSS px; none for a pill), `side` the logical px kept clear each side (see `islandRoom`). */
    set room(room) {
        if (room.monitor === this._room.monitor && room.shoulder === this._room.shoulder && room.side === this._room.side)
            return;
        this._room = room;
        this._syncWidth();
    }

    /** The widest the island may be in `room` on its display, in stage px (even). */
    _roomWidth(room) {
        const zoom = uiScale() / displayScale();
        return Math.floor(px(islandRoom({...room, zoom})) / 2) * 2;
    }

    /** Has the Home page (if any) lay its cards out for the tabs shown now, beside a header `header` px wide, in
     * `room` (see `_fittingRoom`). */
    _fitHome(header, room) {
        const home = this.pageNamed('home');
        if (!home || home.hidden)
            return;
        home.fit({pages: this._pages.filter(page => page.available), header: header / uiScale(),
            monitor: room.monitor, large: this.large, zoom: uiScale() / displayScale(), shoulder: room.shoulder,
            side: room.side,
            height: this._pageRoom});
    }

    // The tabs and the status side by side with room between, so they never overlap, whatever is showing (a call, a
    // recording, a long date).
    _headerWidth() {
        if (!this._header?.get_stage())
            return 0;
        // As wide as with the longest tab name open, so switching tabs never resizes the island. Names
        // are measured in the open one's font: the others, never shown yet, may not be styled.
        const longest = this._longestName();
        // The tabs without their names, whose widths ease while switching, then room for the longest name.
        const shown = this._tabs.reduce((sum, {nameClip}) => sum + nameClip.width, 0);
        const [, tabs] = this._tabsBox.get_preferred_width(-1);
        const [, shownStatus] = this._status.get_preferred_width(-1);
        const status = shownStatus + this._reserved();
        const bare = Math.ceil(tabs - shown + status + this._header.get_theme_node().get_horizontal_padding() +
            px(HEADER_GAP));
        // Against the whole display: beside a wide bar's items the island opens over them instead (`_fittingRoom`).
        const compact = this._iconOnly || bare + longest > this._roomWidth({...this._room, side: 0});
        if (compact !== this._tabsCompact) {
            this._tabsCompact = compact;
            // The open name goes or comes back (its width eased), measured as it is then.
            this._syncTabs();
        }
        return compact ? bare : Math.ceil(bare + longest);
    }

    /** Room kept in the header for the signs that come and go with what the user starts (the timer's ring, a song's
     * bars) while they are not there, each with its gap: starting a timer or a song never resizes the island. None
     * for the bars with the Music page turned off: they never show. */
    _reserved() {
        let room = 0;
        for (const [sign, never] of [[this._headerRing, false], [this._headerBars, this.pageNamed('music')?.hidden ?? true]]) {
            if (sign.visible || never)
                continue;
            room += sign.get_preferred_width(-1)[1] + (sign.get_parent().layout_manager.spacing ?? 0);
        }
        return Math.ceil(room);
    }

    /** The widest tab name with its gap from the icon, measured once per font: names never change. */
    _longestName() {
        const openName = this._tabs[this._index]?.name;
        if (!openName)
            return 0;
        // The scale too: the same font is wider at 2x.
        const font = `${openName.get_theme_node().get_font().to_string()} ${uiScale()}`;
        if (this._names?.font !== font) {
            // The open name's own margin (its gap from the icon), the same for every name.
            const gap = openName.get_preferred_width(-1)[1] - openName.clutter_text.get_preferred_width(-1)[1];
            const widest = Math.max(...this._tabs.map(({name}) =>
                openName.clutter_text.create_pango_layout(name.text).get_pixel_size()[0]));
            this._names = {font, width: gap + widest};
        }
        return this._names.width;
    }

    /** RGB colour to wash the island with, or null. */
    get tint() {
        return this.page.tint ?? null;
    }

    /** How `tint` colours the island; see `Island.setTint`. */
    get tintStyle() {
        return this.page.tintStyle;
    }

    /** The pages, in order. */
    get pages() {
        return this._pages;
    }

    /** Puts the tabs in the order of `names` (Settings → Island → Pages), at once, the open page kept open; a page not
     * named keeps its place before those that are (the Call tab, first). */
    set order(names) {
        const rank = page => {
            const at = names.indexOf(page.name);
            return at < 0 ? -1 : at;
        };
        // Sorted stably: the pages not named keep their order among themselves.
        const pages = this._pages.map((page, at) => ({page, at}))
            .sort((a, b) => rank(a.page) - rank(b.page) || a.at - b.at)
            .map(({page}) => page);
        if (pages.every((page, at) => page === this._pages[at]))
            return;
        const open = this.page;
        this._tabs = pages.map(page => this._tabs.find(entry => entry.page === page));
        this._pages = pages;
        this._index = pages.indexOf(open);
        this._tabs.forEach(({tab}, at) => this._tabsBox.set_child_at_index(tab, at));
        this._syncTabs();
    }

    /** While the view is out of sight (see `Island.warmView`), shows `page` for a frame so it is styled
     * and laid out ahead; with `shown` false, hides it again. */
    warmPage(page, shown) {
        if (!shown) {
            page.coolDown();
            if (page !== this.page)
                page.hide();
            return;
        }
        if (!this.mapped)
            return;
        page.show();
        page.warmUp();
        page.cold = false;
    }

    /** Puts away the pages `warmPage` shows. */
    hideWarmPages() {
        for (const page of this._pages)
            this.warmPage(page, false);
    }

    /** Styles each tab open and hovered once, out of sight, for its first time to cost no frame. */
    warmTabs() {
        if (this._tabsWarmed || !this.mapped)
            return;
        this._tabsWarmed = true;
        for (const {tab} of this._tabs) {
            for (const pseudo of ['checked', 'hover']) {
                if (tab.has_style_pseudo_class(pseudo))
                    continue;
                tab.add_style_pseudo_class(pseudo);
                tab.remove_style_pseudo_class(pseudo);
            }
        }
    }

    /** Null if Isle has no such page. */
    pageNamed(name) {
        return this._pages.find(page => page.name === name) ?? null;
    }

    /** Shows the page at `index` (or with `name`), sliding in from its side. */
    showPage(target, {animate = true} = {}) {
        const index = typeof target === 'string'
            ? this._pages.findIndex(page => page.name === target)
            : target;
        if (index < 0 || index >= this._pages.length || index === this._index || !this._pages[index].available)
            return;

        const previous = this.page;
        const direction = index > this._index ? 1 : -1;
        this._index = index;
        const next = this.page;
        this._endOpenWarm();

        previous.setActive(false);
        previous.remove_all_transitions();
        next.remove_all_transitions();
        next.show();

        if (animate && St.Settings.get().enable_animations) {
            this._sliding = true;
            const distance = px(SLIDE_DISTANCE);
            // Whole pixels (see `slideBy`), the fades eased as before.
            slideBy(previous, 'x', previous.translation_x, -direction * distance, {duration: paced(SLIDE_DURATION)});
            previous.ease({
                opacity: 0,
                duration: paced(SLIDE_DURATION),
                mode: Clutter.AnimationMode.EASE_OUT_CUBIC,
                onStopped: () => {
                    if (previous !== this.page)
                        previous.hide();
                    slideBy(previous, 'x', 0, 0);
                    previous.opacity = 255;
                },
            });
            next.opacity = 0;
            slideBy(next, 'x', direction * distance, 0, {duration: paced(SLIDE_DURATION)});
            next.ease({
                opacity: 255,
                duration: paced(SLIDE_DURATION),
                mode: Clutter.AnimationMode.EASE_OUT_CUBIC,
                onStopped: () => {
                    this._sliding = false;
                    this._pagerArea.height = px(this._shownHeight ?? this.pageHeight);
                },
                onComplete: () => this.emit('page-settled'),
            });
        } else {
            previous.hide();
            slideBy(previous, 'x', 0, 0);
            slideBy(next, 'x', 0, 0);
            next.opacity = 255;
        }

        next.setActive(this._active);
        this._syncPage();
        this._syncWidth();
        this.syncHeight();
        this.emit('tint-changed');
        this.emit('page-changed');
    }

    /** Starts or stops everything that ticks while the island is open. */
    setActive(active) {
        if (active === this._active)
            return;
        this._active = active;
        this.page.setActive(active);
        this._cancelHoverTab();
        if (active) {
            this._activeSince = GLib.get_monotonic_time() / 1000;
            this._updateHeader();
            this._tickClock();
            // Pages that changed since the warm-up closed, once the island has opened.
            this._scheduleOpenWarm(paced(OPEN_WARM_MS * 2));
        } else {
            this._endOpenWarm();
            // Closing: only what moves stops. The header is laid out again as it next opens.
            this._headerBars.playing = false;
            this._stopClock();
            this._stopRecordingTick();
        }
    }

    /** Tabs and header after the open page changed. */
    _syncPage() {
        this._syncTabs();
        this._updateHeader();
    }

    /** A page lost its tab: leave it for the next page that has one. */
    _onAvailabilityChanged(page) {
        this._syncTabs();
        // The Music page left out takes the song's bars from the header too.
        this._updateHeader();
        if (page !== this.page || page.available)
            return;
        const index = this._nearestAvailable(this._index, 1) ?? this._nearestAvailable(this._index, -1);
        if (index === null)
            return;
        this._automatic = true;
        this.showPage(index, {animate: this._active});
        this._automatic = false;
    }

    /** Whether the page just shown was picked by the user, not left for another on its own. */
    get pickedByHand() {
        return !this._automatic;
    }

    /** The next page with a tab in `direction` (±1), round from the last to the first (Ctrl+Tab). */
    stepPage(direction) {
        const index = this._nearestAvailable(this._index, direction) ??
            this._nearestAvailable(direction > 0 ? -1 : this._pages.length, direction);
        if (index !== null)
            this.showPage(index);
    }

    /** The `n`th tab shown (from 1; Ctrl+1…9): the tabs that come and go (a call's) are counted as they show. */
    showTab(n) {
        const index = this._pages.map((page, i) => page.available ? i : -1).filter(i => i >= 0)[n - 1];
        if (index !== undefined)
            this.showPage(index);
    }

    /** The first page from `index` on in `direction` (±1) that has a tab, or null. */
    _nearestAvailable(index, direction) {
        for (let i = index + direction; i >= 0 && i < this._pages.length; i += direction) {
            if (this._pages[i].available)
                return i;
        }
        return null;
    }

    /** Tells the island when the width it should have changed. */
    _syncWidth() {
        // Compare with the width we set, not `this.width`: reading that makes
        // St style the actor, which fails before it is on the stage.
        const width = this.preferredWidth;
        if (width === this._width)
            return;
        this._width = width;
        // Before the width: the island asks as it hears of it.
        this._following = this.mapped && this.opacity !== 0;
        // Closed on its way there, it is not followed on: where it is laid out for when it next opens.
        this._followingId ??= this.connect('notify::mapped', () => this.syncRoom(0, false));
        this.width = width;
        this.emit('width-changed');
    }

    /** Whether it rides the island's edges to its new width (`syncRoom`) rather than being glided there. */
    get followsRoom() {
        return this._following ?? false;
    }

    /** The island is `roomWidth` px wide on its way to the view's new width (laid out at once): the view's left side
     * stays at the island's left edge and the header's right side at its right, wider or narrower. */
    syncRoom(roomWidth, moving) {
        if (!this._following)
            return;
        if (!moving || !this.mapped) {
            this._following = false;
            this.translation_x = 0;
            this._status.translation_x = 0;
            this.page.uncover(0);
            return;
        }
        const gap = Math.round(this._width - roomWidth);
        this.translation_x = -this.x;
        this._status.translation_x = -gap;
        this.page.uncover(Math.max(0, gap));
    }

    /** Focus ring, music bars, privacy dots and the recording pill. */
    /** Whether the user is away (the controller's idle watch); the header's bars rest meanwhile. */
    set idle(idle) {
        if (idle === this._idle)
            return;
        this._idle = idle;
        this._updateHeader();
    }

    /** The theme changed (the island asks, see its `refreshTheme`): the timer's ring takes that look's colour. */
    syncTheme() {
        this._updateHeader();
    }

    _updateHeader() {
        const {nowPlaying, pomodoro} = this._daemon.state;
        const timerActive = pomodoro && pomodoro.phase !== 'idle';
        this._headerRing.visible = Boolean(timerActive);
        if (timerActive) {
            const remaining = pomodoro.running ? Math.max(0, pomodoro.ends_at_ms - Format.nowMs()) : pomodoro.remaining_ms;
            this._headerRing.color = timerColor(pomodoro.phase);
            this._headerRing.progress = remaining / pomodoro.duration_ms;
        }
        const playing = Playback.isPlaying(nowPlaying);
        // There for as long as there is a song, dimmed while paused as on the closed island: play and
        // pause never change the header's width.
        this._headerBars.visible = Playback.showsClosed(nowPlaying) && !this.pageNamed('music')?.hidden;
        this._headerBars.opacity = playing ? 255 : PAUSED_BARS_OPACITY;
        // At rest with the user away (no input for a while), as the closed island's bars: nobody is watching.
        this._headerBars.playing = this._active && playing && !this._idle;

        const privacy = this._settings.get_boolean('privacy-indicators') ? this._privacy : {};
        // On a call the microphone is a given (the green Call tab says so), unless another app records too.
        const microphone = privacy.microphone && (!this._call.active || this._call.othersRecording);
        this._privacyDots.update({camera: privacy.camera, microphone, screenShare: privacy.screenShare});
        this._recordingButton.visible = this._privacy.recording;
        if (this._privacy.recording && this._active)
            this._tickRecording();
        else
            this._stopRecordingTick();
        this._syncWidth();
    }

    /** The recording's length, updated just after each whole second. */
    _tickRecording() {
        const elapsedMs = (GLib.get_monotonic_time() - this._privacy.recordingSince) / 1000;
        this._recordingTime.text = Format.duration(elapsedMs);
        this._stopRecordingTick();
        this._recordingTimeout = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1000 - (elapsedMs % 1000) + 10, () => {
            this._recordingTimeout = 0;
            this._tickRecording();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** No timer left behind once closed or the recording stops. */
    _stopRecordingTick() {
        if (this._recordingTimeout) {
            GLib.source_remove(this._recordingTimeout);
            this._recordingTimeout = 0;
        }
    }

    /** The header's date and time, kept current by GNOME's clock while the island is open. */
    _tickClock() {
        const now = GLib.DateTime.new_now_local();
        this._date.text = Format.longDate(now);
        const {time, meridiem} = Format.clockParts(now);
        this._time.text = time;
        this._meridiem.text = meridiem;
        this._meridiem.visible = Boolean(meridiem);
        this._updateHeader();
        this._unwatchClock ??= watchClock(() => this._tickClock());
    }

    /** Off GNOME's clock while the island is closed. */
    _stopClock() {
        this._unwatchClock?.();
        this._unwatchClock = null;
    }

    /** Pages change by the header alone (see `_flipFromScroll`): a scroll no list or lyrics took goes no further. */
    vfunc_scroll_event() {
        return Clutter.EVENT_STOP;
    }

    /** A scroll over the tabs or the status beside them: down or right is the next page, up or left the one before. */
    _flipFromScroll(event) {
        // Click-style copies of smooth scrolls were dropped already (`_dropScrollCopies`).
        this._trackGesture(event);
        const gesture = this._gesture;
        const now = GLib.get_monotonic_time() / 1000;
        let step = 0;
        switch (event.get_scroll_direction()) {
        case Clutter.ScrollDirection.DOWN:
        case Clutter.ScrollDirection.RIGHT:
            step = 1;
            break;
        case Clutter.ScrollDirection.UP:
        case Clutter.ScrollDirection.LEFT:
            step = -1;
            break;
        case Clutter.ScrollDirection.SMOOTH: {
            // The whole gesture picks the axis, so a wobble does not switch it.
            const travel = Math.abs(gesture.dx) > Math.abs(gesture.dy) ? gesture.dx : gesture.dy;
            const wheel = event.get_scroll_source() === Clutter.ScrollSource.WHEEL;
            if (gesture.flipped || Math.abs(travel) < (wheel ? WHEEL_STEP : SWIPE_STEP))
                return Clutter.EVENT_STOP;
            step = Math.sign(travel);
            if (wheel) {
                // Count afresh, so a long spin turns again.
                gesture.dx = gesture.dy = 0;
            } else {
                // One page a swipe, however far it goes.
                gesture.flipped = true;
            }
            break;
        }
        }
        if (!step)
            return Clutter.EVENT_STOP;
        // Clicks and spins are spaced out; a swipe turns once anyway.
        if (!gesture.flipped && now - this._lastFlip < WHEEL_REPEAT_MS)
            return Clutter.EVENT_STOP;
        this._lastFlip = now;
        // Pages without a tab are skipped; the first and last pages stop it.
        const index = this._nearestAvailable(this._index, step);
        if (index !== null)
            this.showPage(index);
        return Clutter.EVENT_STOP;
    }

    /** Adds `event` to the header's gesture in progress, or starts a new one. */
    _trackGesture(event) {
        const now = GLib.get_monotonic_time() / 1000;
        const gesture = this._gesture;
        if (now - gesture.at > GESTURE_GAP_MS)
            Object.assign(gesture, {dx: 0, dy: 0, flipped: false});
        gesture.at = now;
        let stopped = event.get_scroll_finish_flags() !== Clutter.ScrollFinishFlags.NONE;
        if (event.get_scroll_direction() === Clutter.ScrollDirection.SMOOTH) {
            const [dx, dy] = event.get_scroll_delta();
            gesture.dx += dx;
            gesture.dy += dy;
            // A touchpad ends each swipe with an event that does not move.
            stopped ||= dx === 0 && dy === 0;
        }
        // Fingers lifted: the next touch is a new swipe however soon it comes.
        if (stopped)
            gesture.at = 0;
    }

    /** Smooth scrolls also come as click-style copies (UP, DOWN...), not always marked as emulated: a page
     * counting both (Usage) moved two steps a swipe. Only a list, which steps on clicks alone, gets them. */
    _dropScrollCopies(event) {
        if (event.type() !== Clutter.EventType.SCROLL)
            return Clutter.EVENT_PROPAGATE;
        this._smoothScrolling ||= event.get_scroll_direction() === Clutter.ScrollDirection.SMOOTH;
        if (this._isCopy(event) && !this._overList(event))
            return Clutter.EVENT_STOP;
        return Clutter.EVENT_PROPAGATE;
    }

    /** Whether `event` is the click-style copy of a smooth scroll. */
    _isCopy(event) {
        return event.get_scroll_direction() !== Clutter.ScrollDirection.SMOOTH &&
            (this._smoothScrolling || Boolean(event.get_flags() & Clutter.EventFlags.POINTER_EMULATED));
    }

    // Whether a wheel click is over a vertical list. St.ScrollView steps only on
    // the click and ignores its smooth copy, so the click must reach it.
    _overList(event) {
        const direction = event.get_scroll_direction();
        if (direction !== Clutter.ScrollDirection.UP && direction !== Clutter.ScrollDirection.DOWN)
            return false;
        if (event.get_scroll_source() === Clutter.ScrollSource.FINGER)
            return false;
        let actor = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, ...event.get_coords());
        for (; actor && actor !== this; actor = actor.get_parent()) {
            if (actor instanceof St.ScrollView)
                return actor.vscrollbar_policy !== St.PolicyType.NEVER;
        }
        return false;
    }

    /** While open, a page changed out of sight: built and laid out ahead in a quiet moment, so its first
     * showing doesn't (see `Page.markCold`; closed, the controller's warm-up does it). */
    _scheduleOpenWarm(ms = paced(OPEN_WARM_MS)) {
        const pages = this._openCold();
        if (!this._active || this._openWarmId || !pages.length)
            return;
        // Each page at most once a gap: one changing all the time costs little.
        const now = GLib.get_monotonic_time() / 1000;
        const wait = Math.min(...pages.map(page => OPEN_WARM_GAP_MS - (now - (page._openWarmedAt ?? -Infinity))));
        this._openWarmId = GLib.timeout_add(GLib.PRIORITY_LOW, Math.max(ms, wait), () => {
            this._openWarmId = 0;
            this._openWarmStep();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** The pages built ahead while open that changed out of sight; the open one too, for what it doesn't show (see
     * `Page.warmsShown`). */
    _openCold() {
        return this._pages.filter(page => page === this.page && page.cold && !page.hidden && page.warmsShown);
    }

    /** Builds one cold page while hidden; `_openWarmShow` then lays it out unseen (see `Island.warmView`). */
    _openWarmStep() {
        const now = GLib.get_monotonic_time() / 1000;
        const page = this._openCold().find(each => now - (each._openWarmedAt ?? -Infinity) >= OPEN_WARM_GAP_MS);
        if (!this._active || !this.mapped)
            return;
        // Not while a page slides in, nor while the island grows or shrinks: a frame of laying out then is one it drops.
        if (!page || this.page.get_transition('opacity') || this.islandMoving?.()) {
            this._scheduleOpenWarm();
            return;
        }
        page._openWarmedAt = now;
        // The open page: its hidden parts, laid out unseen for two steps, then put away (see `_endOpenWarm`).
        if (page === this.page) {
            page.warmHidden();
            page.cold = false;
            this._openWarm = page;
            this._openWarmId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, OPEN_WARM_STEP_MS * 2, () => {
                this._openWarmId = 0;
                this._endOpenWarm();
                this._scheduleOpenWarm(OPEN_WARM_STEP_MS);
                return GLib.SOURCE_REMOVE;
            });
            return;
        }
        // Built while hidden, then styled and laid out a step later: two shorter waits, not one.
        page.warmUp();
        page.cold = false;
        this._openWarm = page;
        this._openWarmId = GLib.timeout_add(GLib.PRIORITY_LOW, OPEN_WARM_STEP_MS, () => {
            this._openWarmId = 0;
            this._openWarmShow(page);
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Shows it for a frame below the pager's clip, unseen and out of reach, then puts it away. */
    _openWarmShow(page) {
        if (this._openWarm !== page || !this._active || !this.mapped)
            return;
        const below = Math.ceil(this._pager.height) + 1;
        page.remove_all_transitions();
        page.opacity = 0;
        slideBy(page, 'y', below, below);
        page.show();
        this._openWarmId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, OPEN_WARM_STEP_MS, () => {
            this._openWarmId = 0;
            this._endOpenWarm();
            // The next cold page, if any, right after.
            this._scheduleOpenWarm(OPEN_WARM_STEP_MS);
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Puts away the page `_openWarmStep` shows, or leaves it in place if it is now the open one. */
    _endOpenWarm() {
        if (this._openWarmId)
            GLib.source_remove(this._openWarmId);
        this._openWarmId = 0;
        const page = this._openWarm;
        if (!page)
            return;
        this._openWarm = null;
        page.coolDown();
        slideBy(page, 'y', 0, 0);
        if (page !== this.page) {
            page.hide();
            page.opacity = 255;
        }
    }

    /** Lets go of the timers and the signals of objects that outlive the view. */
    _onDestroy() {
        this._endOpenWarm();
        this._cancelHoverTab();
        St.ThemeContext.get_for_stage(global.stage).disconnect(this._themeChanged);
        if (this._remeasure)
            global.compositor.get_laters().remove(this._remeasure);
        this._stopClock();
        this._stopRecordingTick();
        this._daemon.disconnect(this._daemonChanged);
        this._privacy.disconnect(this._privacyChanged);
        this._call.disconnect(this._callChanged);
    }
});
