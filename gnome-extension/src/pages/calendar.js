// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {EVENTS_AT_ONCE, REMINDER_LATE_MS, agendaMarks, alarmKey, alarmsDone, durationText, hiddenRows, hiddenText,
    nextEventAlarm, nextWholeHour, parseReminderId, spanOf, standsInFor, untilText,
    suggestedTimes} from '../calendarRules.js';
import {VERTICAL, cssLength, iconSize, onUiScale, px, uiScale} from '../compat.js';
import * as Format from '../format.js';
import {MonthGrid, addDays, busyDays, dayKey, startOfDay} from '../monthGrid.js';
import {icon, iconButton, label, pressable, setEnabled, wrapLines} from '../widgets.js';
import * as WorldClocks from '../worldClocks.js';
import {Page} from './page.js';

/** The month grid's height, shared by its rows: what the page has under the title and weekdays (39 of its 144
 * inside); sizes in CSS pixels (see `px`). Five weeks fill it, six take smaller days (`isle-cal-six-weeks`). */
const GRID_HEIGHT = 105;
const MAX_ROW_HEIGHT = 21;
const STANDARD_PAGE_HEIGHT = 150;
const TALL_ROW_HEIGHT = 32;
/** Events of a desktop calendar with no colour of its own (blue), and Isle's own (orange), as RGB. */
const SYSTEM_COLOR = [10, 132, 255];
const OWN_COLOR = [255, 159, 10];
/** An event just added shows at once, faint, until its calendar lists it, or this long (ms) at most. */
const PENDING_MS = 30000;
const PENDING_OPACITY = 140;
/** An empty day's picture, as dim as its words. */
const EMPTY_ICON_OPACITY = 150;
/** The day's list's padding under its last row, CSS px (`.isle-cal-events`). */
const LIST_PADDING = 2;
/** An event's title in the day's list wraps on up to this many lines, the last ending in "…". */
/** The lines of a title the field shows at once: past them it scrolls with the caret, nothing cut. */
const TITLE_LINES = 4;

/** A row of the day's list, its least height its natural one: the scrolled list gives its rows their least, which a
 * box counts with its title on one line. */
const EventRow = GObject.registerClass(
class EventRow extends St.BoxLayout {
    vfunc_get_preferred_height(forWidth) {
        const [, natural] = super.vfunc_get_preferred_height(forWidth);
        return [natural, natural];
    }
});

const wallTime = date => [date.getHours(), date.getMinutes()].map(n => String(n).padStart(2, '0')).join(':');

/** Minutes since midnight for an HH:MM field, or null while its value is incomplete. */
function timeMinutes(value) {
    const match = /^(\d{1,2}):([0-5]\d)$/.exec(value.trim());
    return match && Number(match[1]) < 24 ? Number(match[1]) * 60 + Number(match[2]) : null;
}

function timeField(minutes) {
    return [Math.floor(minutes / 60), minutes % 60].map(value => String(value).padStart(2, '0')).join(':');
}

const DAY_MS = 24 * 60 * 60 * 1000;
/** An event's ×: a 10 px icon and 3 px around it. */
const ROW_ACTION_SIZE = 16;
/** Cities the strip under the events names; the rest are counted ("+2"). */
const STRIP_CITIES = 3;
/** How long the field says an event was kept on this computer instead (ms). */
const SAVED_HERE_MS = 4000;

/** An [r, g, b] colour, each 0 to 255, as CSS. */
const cssColor = ([r, g, b]) => `rgb(${r}, ${g}, ${b})`;

/** "#9fe1e7" as [r, g, b], or null. */
function rgbOf(hex) {
    const match = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex ?? '');
    return match ? match.slice(1).map(part => parseInt(part, 16)) : null;
}

/** `day` at "HH:MM". */
function atTime(day, time) {
    const [hours, minutes] = time.split(':').map(Number);
    return new Date(day.getFullYear(), day.getMonth(), day.getDate(), hours, minutes);
}

/** Whether two of a day's events are one: the same title at the same time, or both all day. */
function sameEvent(a, b) {
    return a.title === b.title && a.allDay === b.allDay && (a.allDay || Math.abs(a.start - b.start) < 60000);
}

/** A calendar's or account's name for the chip: an address without its domain ("someone@gmail.com" → "someone"). */
function shortName(name) {
    return /^[^@\s]+@[^@\s]+$/.test(name) ? name.split('@')[0] : name;
}

/** Whether the list offers to edit `event`: one of Isle's own not waiting to be sent, or a desktop one isled can
 * change. */
function editable(event) {
    return (event.ownId !== null && !event.waiting) || Boolean(event.desktop);
}

/** "09:30", or "9:30 AM" with a 12-hour clock. */
function timeText(date) {
    return Format.timeOfDay(Format.localDateTime(date));
}

/** "09:00 – 10:00", or "9:00 – 10:00 AM" with a 12-hour clock: AM or PM once when both have it. */
function rangeText(start, end) {
    const [from, to] = [timeText(start), timeText(end)];
    const mark = text => text.replace(/^[\d:.\s]+/, '');
    return mark(from) && mark(from) === mark(to) ? `${from.slice(0, -mark(from).length).trim()} – ${to}` : `${from} – ${to}`;
}

/** A city's sky at `hour`, as its World Clock row shows it: day, evening (16:00 to 18:59) or night (19:00 to 5:59). */
function skyIcon(hour) {
    if (hour >= 19 || hour < 6)
        return 'isle-moon';
    return hour >= 16 ? 'isle-sunset-symbolic' : 'isle-sun-symbolic';
}

/** An alarm's wait is cut into naps this long at most: a sleeping computer stops the time-outs' clock. */
const ALARM_NAP_MS = 30 * 1000;
/** Longer than GNOME's month grid ever asks for (six weeks): a span Isle itself asked for before. */
const GRID_SPAN_MS = 50 * 24 * 3600 * 1000;
/** The alarms done (each occurrence's 'advance' and 'start', see `alarmKey`) and those whose alert was on screen;
 * kept as the screen locks and Isle starts again. */
const alarmed = new Set();
const shown = new Set();

// Signals: `event-soon` (json): an alarm due for an event with a time, {id, ownId, title, phase, start_ms, end_ms}:
// `phase` 'advance' `alarmLead` minutes before it, 'start' as it starts; `id` is GNOME's.
export const CalendarPage = GObject.registerClass({
    Signals: {'event-soon': {param_types: [GObject.TYPE_STRING]}},
}, class CalendarPage extends Page {
    /** Month on the left, the day's events on the right; follows isled's own events. */
    _init(daemon, settings, {height}) {
        super._init(daemon, {
            style_class: 'isle-page isle-calendar',
            layout_manager: new Clutter.BoxLayout(),
            height,
        });
        this.name = 'calendar';
        this._gridHeight = GRID_HEIGHT + Math.max(0, (height ?? STANDARD_PAGE_HEIGHT) - STANDARD_PAGE_HEIGHT);
        onUiScale(this, scale => (this.layout_manager.spacing = 24 * scale));
        this._today = startOfDay(new Date());
        /** The day whose events are listed. */
        this._selected = this._today;
        /** The first of the month shown. */
        this._month = new Date(this._today.getFullYear(), this._today.getMonth(), 1);
        this._source = null;
        this._sourceChanged = 0;
        /** The [begin, end) of the desktop's events GNOME's month grid wants, and Isle's (see `_askRange`). */
        this._gnomeRange = null;
        this._isleRange = null;
        /** The day the list shows, to start another day's at the top. */
        this._listedDay = null;

        this._settings = settings;
        /** The desktop's calendars a new event can go to ({uid, name, account, color}), from isled. */
        this._calendars = [];
        /** Every desktop calendar's colour as [r, g, b], by uid, read only ones too. */
        this._colors = new Map();
        /** Events just added, shown until their calendar lists them (see `_showPending`). */
        this._pending = [];
        /** Whether the list shows where new events go, in place of the events. */
        this._picking = false;
        this._quickTime = null;
        this._editingTime = false;
        this._formKind = null;

        /** CSS px the page asks for past its size's height for the time picker and the title's further lines (see
         * `_syncExtraHeight`). */
        this._timeExtra = 0;
        this._titleFocused = false;
        /** Stage px past the day's last row, so the list can start on a row when scrolled (see `_scrollTo`). */
        this._listRoom = 0;
        /** The width the title's lines were counted at. */
        this._titleWidth = 0;
        /** The title's width with no time being set, stage px: its narrowest, where its lines are counted. */
        this._narrowTitle = 0;
        /** The title's height while it takes more than one line, stage px; -1 on one line (see `_syncTitleHeight`). */
        this._titleHeight = -1;
        /** Whether the width was last measured with a time being set, and the title's room then (stage px). */
        this._wide = false;
        this._wideField = 0;
        /** The width the page needs, stage px (see `_syncNeededWidth`); null till measured. */
        this._neededWidth = null;
        this.add_child(this._monthColumn = this._buildMonth());
        this.add_child(this._agenda = this._buildAgenda());
        this._targetChanged = settings.connect('changed::event-calendar', () => this._syncTarget());
        this.connect('destroy', () => settings.disconnect(this._targetChanged));
        this._loadCalendars();
        /** GNOME's World Clocks: a strip under the events, and in full in their place while the globe is on. */
        this._worldEnabled = false;
        this._showingWorld = false;
        this._cities = [];
        /** Each city's labels whose text changes with the time (see `_buildWorld`). */
        this._worldClocks = [];
        this._worldSettings = WorldClocks.shellSettings();
        this._worldChanged = this._worldSettings?.connect('changed::locations', () => this._syncWorld()) ?? 0;
        this.connect('destroy', () => this._worldChanged && this._worldSettings.disconnect(this._worldChanged));

        this.watch(['events'], () => {
            this._refresh();
            this._scheduleAlarm();
        });
        this.connect('destroy', () => this._unbindSource());
        /** How long before an event its alarm goes, in ms; 0: none. */
        this._alarmLeadMs = null;
        this._refresh();
        // Another scale: the month and the day's list are made again at its size.
        onUiScale(this, () => {
            this._shownMonth = this._shownAgenda = null;
            this._refresh();
        }, {now: false});
    }

    /** Whether the page shows GNOME's World Clocks (only while it has cities). */
    set worldClocks(enabled) {
        this._worldEnabled = enabled;
        this._syncWorld();
    }

    /** Advance reminder minutes. Zero means start only, and null disables alerts. */
    set alarmLead(minutes) {
        this._alarmLeadMs = minutes === null ? null : Math.max(0, minutes) * 60000;
        // The desktop's events of today and tomorrow, to know what comes even if the page never opens.
        this._bindSource();
        this._requestRange();
        this._scheduleAlarm();
        // Each new day (and month) asked for, opened or not.
        this._scheduleMidnight();
    }

    /** Asks the desktop's calendars for the month shown, the day picked, and today and tomorrow for the alarms,
     * along with what GNOME's own month grid asks for (see `_askRange`). They answer with `changed`. */
    _requestRange() {
        const today = startOfDay(new Date());
        const monthEnd = new Date(this._month.getFullYear(), this._month.getMonth() + 1, 1);
        this._isleRange = [new Date(Math.min(this._month, this._selected, addDays(today, -1))),
            new Date(Math.max(monthEnd, addDays(this._selected, 1), addDays(today, 2)))];
        this._turnGnomeGrid();
        this._askRange();
    }

    /** GNOME's calendar server keeps one range for everyone, and asking for another drops the events outside
     * it: so GNOME's grid's weeks and Isle's days are asked as one span, again only when it changes. */
    _askRange() {
        const span = spanOf([this._gnomeRange, this._isleRange]);
        if (!this._source || !span)
            return;
        try {
            this._sourceRequest.call(this._source, ...span);
        } catch (e) {
            console.warn(`Isle: could not ask for calendar events: ${e.message}`);
        }
    }

    /** GNOME's grid, out of sight, stays on the month the shell started in: turned to today, as its menu does
     * on opening, so the span asked for stays short. Left alone while its menu is open. */
    _turnGnomeGrid() {
        const dateMenu = Main.panel.statusArea.dateMenu;
        if (!dateMenu?.menu?.isOpen && typeof dateMenu?._calendar?.setDate === 'function')
            dateMenu._calendar.setDate(new Date());
    }

    /** Whether Isle's own alert stands in for the desktop's reminder with GNotification id `id`:
     * see `standsInFor`. All-day events, earlier heads-ups and tasks are left to the desktop. */
    remindsOf(id) {
        const today = startOfDay(new Date());
        const events = [...this._eventsOn(today), ...this._eventsOn(addDays(today, 1))];
        return standsInFor(parseReminderId(id), events, {leadMs: this._alarmLeadMs, now: Date.now(), alarmed, shown});
    }

    /** Records which of the two alerts was visible for desktop notification deduplication. */
    alertShown(event) {
        const {id, ownId, title, phase, start_ms} = event;
        shown.add(alarmKey({id, ownId, title, start: new Date(start_ms)}, phase));
    }

    /** Waits for the next alarm (see `nextEventAlarm`): `event-soon` `alarmLead` before an event with a time
     * (yesterday's to tomorrow's), unless the lead is 0, and again at its start. */
    _scheduleAlarm() {
        this.cancel('alarm');
        if (this._alarmLeadMs === null)
            return;

        const now = Date.now();
        for (const keys of [alarmed, shown]) {
            for (const key of keys) {
                if (Number(key.slice(key.lastIndexOf('@') + 1)) + REMINDER_LATE_MS < now)
                    keys.delete(key);
            }
        }
        const today = startOfDay(new Date(now));
        const events = [-1, 0, 1].flatMap(offset => this._eventsOn(addDays(today, offset)));
        const next = nextEventAlarm(events, this._alarmLeadMs, now, alarmed);
        if (!next)
            return;
        // Kept while the page is closed: the alarms are for the desktop, not the page.
        if (next.at > now) {
            // Checked against the wall clock again after a nap, so a suspend can't carry it past its time.
            this.later('alarm', Math.min(next.at - now, ALARM_NAP_MS), () => this._scheduleAlarm(), {keep: true});
            return;
        }
        const {event, phase} = next;
        alarmsDone(event, phase, now).forEach(key => alarmed.add(key));
        this.emit('event-soon', JSON.stringify({id: event.id, ownId: event.ownId, title: event.title, phase,
            start_ms: event.start.getTime(), end_ms: event.end?.getTime() ?? null}));
        this.later('alarm', 0, () => this._scheduleAlarm(), {keep: true});
    }

    // Building

    /** Header with month, year and arrows, the weekday letters, and the empty grid. */
    _buildMonth() {
        const column = new St.BoxLayout({...VERTICAL, style_class: 'isle-cal-month', y_align: Clutter.ActorAlign.START});
        // Another look, size or Text Size: the page's width measured again.
        column.connect('style-changed', () => this._syncNeededWidth());

        // "OCTOBER 2026" in red; click it for today.
        const header = new St.BoxLayout({style_class: 'isle-cal-month-header'});
        const title = new St.BoxLayout({style_class: 'isle-cal-month-title-box'});
        this._monthName = label('', 'isle-cal-month-name');
        this._year = label('', 'isle-cal-year');
        title.add_child(this._monthName);
        title.add_child(this._year);
        const titleButton = pressable(new St.Button({style_class: 'isle-cal-month-title', child: title, can_focus: true, accessible_name: 'Go to today', x_expand: true, x_align: Clutter.ActorAlign.START}));
        titleButton.connect('clicked', () => this._goToToday());
        header.add_child(titleButton);
        const arrows = [
            iconButton('isle-chevron-left-symbolic', 'isle-button-flat isle-cal-arrow',
                () => this._moveMonth(-1), {size: 11, accessibleName: 'Previous month'}),
            iconButton('isle-chevron-right-symbolic', 'isle-button-flat isle-cal-arrow',
                () => this._moveMonth(1), {size: 11, accessibleName: 'Next month'}),
        ];
        arrows.forEach(arrow => header.add_child(arrow));
        column.add_child(header);
        // The title's text starts where a two-digit date in the first column starts (the last week's first day
        // always is one), and the arrows end where one in the last column ends: moved by what the column's width
        // leaves either side of the date, less their own padding (4). Moved, not laid out again.
        column.connect('notify::allocation', () => {
            const date = this._grid?.get_last_child()?.get_first_child()?.get_first_child()?._number;
            if (!date)
                return;
            const inset = Math.max(0, (this._grid.width / 7 - date.get_preferred_width(-1)[1]) / 2);
            const move = Math.round(inset - px(4));
            titleButton.translation_x = move;
            arrows.forEach(arrow => (arrow.translation_x = -move));
        });

        this._monthGrid = new MonthGrid({pick: day => this._select(day)});
        column.add_child(this._monthGrid.weekdays);
        this._grid = this._monthGrid.grid;
        onUiScale(this._grid, scale => (this._grid.height = this._gridHeight * scale));
        column.add_child(this._grid);
        return column;
    }

    /** Day header, the add field, the event list with its empty state, and the world clocks. */
    _buildAgenda() {
        const column = new St.BoxLayout({...VERTICAL, style_class: 'isle-cal-agenda', x_expand: true, y_expand: true});

        const header = this._dayHeader = new St.BoxLayout({style_class: 'isle-cal-day-header'});
        this._dayName = label('', 'isle-cal-day-name', {x_expand: true});
        this._dayName.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        header.add_child(this._dayName);
        this._todayButton = pressable(new St.Button({style_class: 'isle-cal-today', label: 'Today', can_focus: true, y_align: Clutter.ActorAlign.CENTER}));
        this._todayButton.connect('clicked', () => this._goToToday());
        header.add_child(this._todayButton);
        // While picking where new events go: back to the day, the field with them.
        this._doneButton = pressable(new St.Button({style_class: 'isle-cal-today', label: 'Done', can_focus: true,
            y_align: Clutter.ActorAlign.CENTER, visible: false}));
        this._doneButton.connect('clicked', () => this._setPicking(false));
        header.add_child(this._doneButton);
        this._worldButton = iconButton('isle-globe', 'isle-button-flat isle-cal-world-toggle',
            () => this._setShowingWorld(!this._showingWorld), {size: 13, accessibleName: 'World clocks'});
        this._worldButton.y_align = Clutter.ActorAlign.CENTER;
        this._worldButton.visible = false;
        // Drawn white: dimmed while off, as the tabs' icons.
        this._worldButton.child.opacity = 150;
        header.add_child(this._worldButton);
        const accounts = this._formButton('Accounts', () => this._openAccounts(), {
            glyph: 'isle-calendar', name: 'Calendar accounts, including Google Calendar',
        });
        header.add_child(accounts);
        column.add_child(header);

        this._entry = new St.Entry({style_class: 'isle-entry isle-cal-add', can_focus: true, x_expand: true});
        this._entry.set_primary_icon(new St.Icon({gicon: icon('isle-plus-symbolic'), icon_size: iconSize(13), style_class: 'isle-task-add-icon'}));
        const text = this._entry.clutter_text;
        // A text area as tall as its lines, 4 at most, of a title as long as is typed (see `_syncTitleHeight`); Enter still
        // adds, as `activatable` stays on.
        text.single_line_mode = false;
        text.line_wrap = true;
        text.line_wrap_mode = Pango.WrapMode.WORD_CHAR;
        text.connect('activate', () => this._add());
        text.connect('notify::allocation', () => {
            if (!this._settingTime)
                this._narrowTitle = text.allocation.get_width();
            if (text.allocation.get_width() !== this._titleWidth)
                this.later('title-height', 0, () => this._syncTitleHeight());
        });
        text.connect('text-changed', () => {
            if (!this._fitTitle())
                return;
            // Nothing to add yet without a title: Add and All day wait for one.
            const titled = Boolean(this._titleText.trim());
            if (this._addButton)
                setEnabled(this._addButton, titled);
            if (this._allDay)
                setEnabled(this._allDay, titled);
        });
        // Told while the field is laid out at times: the view moved and clipped after it.
        text.connect('cursor-changed', () => this.later('caret', 0, () => this._followCaret(), {keep: true}));
        // As the signal says: the stage may still name the field as it is left.
        text.connect('key-focus-in', () => this._focusTitle(true));
        text.connect('key-focus-out', () => this._focusTitle(false));
        text.connect('key-press-event', (_text, event) => {
            if (event.get_key_symbol() !== Clutter.KEY_Escape)
                return Clutter.EVENT_PROPAGATE;
            this._stopAdding();
            return Clutter.EVENT_STOP;
        });
        // Where the event goes, in the field: an account's calendar or Isle's own, once there is a choice.
        // Shown once isled lists a calendar to pick (see `_syncTarget`).
        this._target = new St.BoxLayout({style_class: 'isle-cal-target', reactive: true, track_hover: true,
            y_align: Clutter.ActorAlign.CENTER, accessible_name: 'Calendar for new events', visible: false});
        this._targetDot = new St.Widget({style_class: 'isle-cal-target-dot', y_align: Clutter.ActorAlign.CENTER});
        this._targetName = label('', 'isle-cal-target-name');
        this._targetName.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        this._target.add_child(this._targetDot);
        this._target.add_child(this._targetName);
        this._target.add_child(new St.Icon({gicon: icon('isle-chevron-down-symbolic'), icon_size: iconSize(10),
            style_class: 'isle-cal-target-arrow', y_align: Clutter.ActorAlign.CENTER}));
        // The end of the field: the chip (once there is a choice).
        const end = new St.BoxLayout({style_class: 'isle-cal-field-end', y_align: Clutter.ActorAlign.CENTER});
        end.add_child(this._target);
        this._entry.set_secondary_icon(end);
        this._entry.connect('secondary-icon-clicked', () => {
            if (this._target.visible && this._target.hover)
                this._setPicking(!this._picking);
        });
        this._addRow = new St.BoxLayout({style_class: 'isle-cal-controls'});
        this._addRow.add_child(this._entry);
        this._clockButton = this._formButton('Time', () => this._pickTime(), {
            glyph: 'isle-clock-symbolic', name: 'Pick event time',
        });
        this._addRow.add_child(this._clockButton);
        // There from the start, dimmed until there is a title: what saves the line is never a guess.
        this._addButton = this._formButton('Add', () => this._add(), {name: 'Add event', primary: true});
        setEnabled(this._addButton, false);
        this._addRow.add_child(this._addButton);
        column.add_child(this._addRow);
        column.add_child(this._buildTimeEditor());

        const listArea = new St.Widget({layout_manager: new Clutter.BinLayout(), x_expand: true, y_expand: true});
        this._list = new St.BoxLayout({...VERTICAL, style_class: 'isle-cal-events'});
        this._scroll = new St.ScrollView({
            style_class: 'isle-cal-scroll',
            hscrollbar_policy: St.PolicyType.NEVER,
            // Scrolls with the wheel or touchpad; no scrollbar over the rows.
            vscrollbar_policy: St.PolicyType.EXTERNAL,
            x_expand: true,
            y_expand: true,
        });
        this._scroll.set_child(this._list);
        listArea.add_child(this._scroll);
        this._noEvents = new St.BoxLayout({...VERTICAL, style_class: 'isle-empty', x_align: Clutter.ActorAlign.CENTER,
            y_align: Clutter.ActorAlign.CENTER, x_expand: true, y_expand: true});
        // A white picture takes no colour: as dim as the words by its opacity.
        const picture = new St.Icon({gicon: icon('isle-calendar-check'), icon_size: iconSize(24), opacity: EMPTY_ICON_OPACITY,
            x_align: Clutter.ActorAlign.CENTER});
        this._noEvents.add_child(picture);
        this._noEventsTitle = label('', 'isle-cal-empty', {x_align: Clutter.ActorAlign.CENTER});
        this._noEvents.add_child(this._noEventsTitle);
        this._noAccounts = pressable(new St.Button({style_class: 'isle-cal-accounts', label: 'Connect Google Calendar',
            can_focus: true, x_align: Clutter.ActorAlign.CENTER, visible: false}));
        this._noAccounts.connect('clicked', () => this._openAccounts());
        this._noEvents.add_child(this._noAccounts);
        listArea.add_child(this._noEvents);
        this._worldList = new St.BoxLayout({...VERTICAL, style_class: 'isle-cal-events isle-cal-world', x_expand: true});
        this._worldScroll = new St.ScrollView({style_class: 'isle-cal-scroll', hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.EXTERNAL, x_expand: true, y_expand: true, visible: false});
        this._worldScroll.set_child(this._worldList);
        listArea.add_child(this._worldScroll);
        this._targetList = new St.BoxLayout({...VERTICAL, style_class: 'isle-cal-events isle-cal-targets', x_expand: true});
        this._targetScroll = new St.ScrollView({style_class: 'isle-cal-scroll', hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.EXTERNAL, x_expand: true, y_expand: true, visible: false});
        this._targetScroll.set_child(this._targetList);
        listArea.add_child(this._targetScroll);
        // Right under the header at every page height; a bin aligns only a child that expands.
        this._form = new St.BoxLayout({...VERTICAL, style_class: 'isle-cal-form', visible: false,
            x_expand: true, y_expand: true, y_align: Clutter.ActorAlign.START});
        listArea.add_child(this._form);
        column.add_child(listArea);
        // How many events lie out of sight (see `_syncHidden`); it holds its line while the list scrolls.
        this._moreHint = label('', 'isle-cal-hidden', {x_align: Clutter.ActorAlign.CENTER, visible: false});
        column.add_child(this._moreHint);
        const adjustment = this._scroll.vadjustment;
        // Laid out (a title on several lines at this width) or scrolled: the room 4 of them take and what is out of sight,
        // once the layout is done, never in it (it would be laid out again from inside itself).
        const settle = () => this.later('list-cap', 0, () => this._syncListCap(), {keep: true});
        adjustment.connect('notify::value', settle);
        adjustment.connect('changed', settle);
        this._list.connect('notify::allocation', settle);

        // The cities at a glance, as GNOME's calendar menu lists them; a click shows them in full.
        this._worldStrip = pressable(new St.Button({style_class: 'isle-cal-world-strip', can_focus: true, x_expand: true,
            visible: false, accessible_name: 'World clocks'}), {dims: true});
        this._worldStrip.set_child(new St.BoxLayout({style_class: 'isle-cal-world-strip-box'}));
        this._worldStrip.connect('clicked', () => this._setShowingWorld(true));
        column.add_child(this._worldStrip);
        // The strip and the link to an account leave an empty day no room for its picture.
        const roomy = () => (picture.visible = !(this._worldStrip.visible && this._noAccounts.visible));
        for (const actor of [this._worldStrip, this._noAccounts])
            actor.connect('notify::visible', roomy);
        return column;
    }

    // World clocks

    /** The globe and the strip while there are cities; with none left, back to the events. */
    _syncWorld() {
        this._cities = this._worldEnabled ? WorldClocks.readCities(this._worldSettings) : [];
        this._worldButton.visible = this._cities.length > 0;
        if (!this._cities.length && this._showingWorld)
            this._setShowingWorld(false);
        this._worldStrip.visible = this._cities.length > 0 && !this._showingWorld;
        this._buildWorld();
        this.markCold();
    }

    /** Swaps the events for the world clocks, or back; the globe button follows. */
    _setShowingWorld(showing) {
        if (showing)
            this._setPicking(false);
        this._showingWorld = showing;
        this._worldButton.checked = showing;
        this._worldButton.child.opacity = showing ? 255 : 150;
        if (showing) {
            this._stopAdding();
            this._closeForm();
        }
        this._worldScroll.visible = showing;
        this._worldStrip.visible = !showing && this._cities.length > 0;
        this._tickWorld();
        this._renderDayHeader();
        this._refresh();
    }

    /** The strip, and in full a row per city: its name, its day when not today's, how far ahead and its time.
     * Made when the cities change; opening the page and each minute only set their text (`_tickWorld`). */
    _buildWorld() {
        this._worldStrip.child.destroy_all_children();
        this._worldList.destroy_all_children();
        this._worldClocks = [];
        for (const [i, {name, timezone}] of this._cities.entries()) {
            const clock = {timezone};
            if (i < STRIP_CITIES) {
                const chip = new St.BoxLayout({style_class: 'isle-cal-world-chip'});
                chip.add_child(label(name, 'isle-cal-world-chip-city'));
                clock.chipTime = label('', 'isle-cal-world-chip-time');
                chip.add_child(clock.chipTime);
                this._worldStrip.child.add_child(chip);
            }
            const row = new St.BoxLayout({style_class: 'isle-cal-world-row'});
            clock.icon = new St.Icon({style_class: 'isle-cal-world-icon', y_align: Clutter.ActorAlign.CENTER});
            row.add_child(clock.icon);
            const city = label(name, 'isle-cal-world-city', {x_expand: true});
            city.clutter_text.ellipsize = Pango.EllipsizeMode.END;
            row.add_child(city);
            clock.meta = label('', 'isle-cal-world-meta');
            row.add_child(clock.meta);
            clock.time = label('', 'isle-cal-world-time');
            row.add_child(clock.time);
            this._worldList.add_child(row);
            this._worldClocks.push(clock);
        }
        if (this._cities.length > STRIP_CITIES)
            this._worldStrip.child.add_child(label(`+${this._cities.length - STRIP_CITIES}`, 'isle-cal-world-chip-city'));
        this._tickWorld();
        this._syncNeededWidth();
    }

    /** The clocks' times now; again each minute while the page is open. */
    _tickWorld() {
        if (!this._worldClocks.length) {
            this.cancel('world');
            return;
        }
        const now = GLib.DateTime.new_now_local();
        // Only what changed: the same text again would still lay the label out anew.
        const set = (text, value) => {
            if (text && text.text !== value)
                text.text = value;
        };
        for (const clock of this._worldClocks) {
            const {timezone, chipTime, meta, time} = clock;
            const there = now.to_timezone(timezone);
            const shown = Format.timeOfDay(there);
            set(chipTime, shown);
            set(time, shown);
            set(meta, [WorldClocks.dayText(timezone, now), WorldClocks.offsetText(timezone, now)].filter(Boolean).join(' · '));
            const sky = skyIcon(there.get_hour());
            if (clock.icon && clock.sky !== sky) {
                clock.sky = sky;
                clock.icon.gicon = icon(sky);
            }
        }
        if (this.active)
            this.later('world', (60 - now.get_seconds()) * 1000 + 50, () => this._tickWorld());
    }

    // The desktop's calendars

    /** GNOME Shell's event source; looked up afresh, as it is replaced at the lock screen. While bound, the
     * range its month grid asks for (again on each `changed`) is asked together with Isle's (see `_askRange`). */
    _bindSource() {
        const source = Main.panel.statusArea.dateMenu?._eventSource ?? null;
        if (source === this._source)
            return;
        this._unbindSource();
        if (typeof source?.requestRange !== 'function')
            return;
        this._source = source;
        this._sourceChanged = source.connect('changed', () => {
            this._refresh();
            this.markCold();
            this._scheduleAlarm();
        });
        // What the grid asked for before Isle came (its six weeks, not a span Isle asked for before).
        const [lastBegin, lastEnd] = [source._lastRequestBegin, source._lastRequestEnd];
        if (lastBegin && lastEnd && lastEnd - lastBegin <= GRID_SPAN_MS)
            this._gnomeRange = [lastBegin, lastEnd];
        // Another extension's own `requestRange` is kept under Isle's.
        this._priorRequest = Object.hasOwn(source, 'requestRange') ? source.requestRange : null;
        const request = this._sourceRequest = source.requestRange;
        this._sharedRequest = (begin, end) => {
            // Unbound, but still called (another extension's put on top of Isle's): straight through.
            if (this._source !== source)
                return request.call(source, begin, end);
            this._gnomeRange = [begin, end];
            return this._askRange();
        };
        source.requestRange = this._sharedRequest;
    }

    /** Stops listening to the event source, and gives its `requestRange` back. */
    _unbindSource() {
        const source = this._source;
        if (source && source.requestRange === this._sharedRequest) {
            if (this._priorRequest)
                source.requestRange = this._priorRequest;
            else
                delete source.requestRange;
        }
        if (this._sourceChanged)
            source.disconnect(this._sourceChanged);
        this._sourceChanged = 0;
        this._source = this._sharedRequest = this._gnomeRange = null;
    }

    /** The desktop's events overlapping [begin, end). */
    _systemEvents(begin, end) {
        try {
            return this._source?.getEvents(begin, end) ?? [];
        } catch (e) {
            console.warn(`Isle: could not read calendar events: ${e.message}`);
            return [];
        }
    }

    // Events of a day, from both places

    /** `{title, start, end, allDay, color, ownId}` for each event on `day`, by time. */
    _eventsOn(day) {
        const begin = startOfDay(day);
        const end = addDays(begin, 1);
        const events = this._systemEvents(begin, end).map(event => {
            // GNOME's id contains the calendar UID, event UID and recurrence ID.
            const [source, uid, recurrence] = event.id?.split('\n') ?? [];
            const calendar = this._calendars.find(item => item.uid === source);
            return {
                id: event.id ?? null,
                title: event.summary || 'Untitled',
                start: event.date,
                end: event.end,
                allDay: +event.date === +startOfDay(event.date) && +event.end > +event.date &&
                    +event.end === +startOfDay(event.end),
                color: this._colors.get(source) ?? SYSTEM_COLOR,
                ownId: null,
                desktop: calendar && uid && !recurrence ? {source, uid, name: calendar.name} : null,
            };
        });
        const key = dayKey(day);
        for (const event of this.daemon.state.events ?? []) {
            if (event.date !== key)
                continue;
            // One waiting to go to a calendar out of reach: in that one's colour, as a ring until sent.
            const waiting = Boolean(event.send);
            events.push({
                id: null,
                title: event.title,
                start: event.start ? atTime(begin, event.start) : begin,
                end: event.end ? atTime(begin, event.end) : null,
                allDay: !event.start,
                color: waiting ? this._colors.get(event.send.calendar) ?? SYSTEM_COLOR : OWN_COLOR,
                waiting,
                ownId: event.id,
            });
        }
        // Just added: shown until its calendar lists it, then that one is.
        const now = Date.now();
        this._pending = this._pending.filter(pending => pending.until > now &&
            (pending.date !== key || !events.some(event => sameEvent(event, pending))));
        for (const pending of this._pending) {
            if (pending.date === key)
                events.push({...pending, id: null, ownId: null, pending});
        }
        // All-day events first, then by start time.
        return events.sort((a, b) => (b.allDay - a.allDay) || (a.start - b.start));
    }

    /** The days of the month shown that have events, as day numbers. */
    busyDays(month) {
        return busyDays(month, (begin, end) => this._systemEvents(begin, end), this.daemon.state.events);
    }

    // Showing

    /** Draws the month ahead, so the first time the page opens costs no frames. */
    warmUp() {
        this._bindSource();
        this._followToday();
        this._requestRange();
        this._refresh(true);
        this._tickWorld();
    }

    /** A new day since it was drawn: today is picked, unless another day was. */
    _followToday() {
        const today = startOfDay(new Date());
        if (+today === +this._today)
            return false;
        const following = +this._selected === +this._today;
        this._today = today;
        if (!following)
            return false;
        // Keep the World Clocks visible when the calendar rolls over at midnight.
        this._select(today, {keepWorld: true});
        return true;
    }

    /** Taller or back (Settings → Size): the month drawn again for its new room; not for the room asked for past it
     * (`extraHeight`). */
    onPageHeight(height) {
        this._gridHeight = GRID_HEIGHT + Math.max(0, height - this.extraHeight - STANDARD_PAGE_HEIGHT);
        this._grid.height = px(this._gridHeight);
        this._shownMonth = null;
        this._refresh();
        this.markCold();
    }

    /** Isle's 12/24-hour setting changed: the times on show, and the field's example, as it says now. */
    clockChanged() {
        this._syncQuickTime();
        this._tickWorld();
        this._refresh();
    }

    /** Brings month and list up to date; `force` draws while closed (see `warmUp`). */
    _refresh(force = false) {
        if (!this.active && !force)
            return; // drawn when the page opens
        // Redrawn only when what it shows changed: opening the page, or the desktop's calendars
        // answering again with the same events, must not rebuild it while it slides in.
        const busy = this.busyDays(this._month);
        const month = JSON.stringify([this._today.getTime(), this._month.getTime(), [...busy]]);
        if (month !== this._shownMonth) {
            this._shownMonth = month;
            this._renderMonth(busy);
        } else {
            // Another day picked in the same month: only two days change.
            this._monthGrid.restyle(this._today, this._selected);
        }
        this._renderDayHeader();
        const now = new Date();
        const events = this._eventsOn(this._selected);
        // Today's against the time it is: what is over, on now and next, and where the line at now goes.
        const marks = +this._selected === +this._today ? agendaMarks(events, now) : null;
        const agenda = JSON.stringify([
            this._selected.getTime(),
            Format.uses12Hour(),
            marks,
            events.map(e => [e.title, +e.start, +e.end, e.allDay, e.ownId, !e.allDay && (e.end ?? e.start) < now,
                cssColor(e.color), Boolean(e.pending), Boolean(e.waiting), e.id, e.desktop?.name]),
        ]);
        if (agenda !== this._shownAgenda) {
            this._shownAgenda = agenda;
            this._renderAgenda(events, marks);
        }
        this._tellTime(now);
        this._syncNoAccounts();
        this._syncListShown();
    }

    /** Rebuilds the grid, with a dot under each day in `busy`. */
    _renderMonth(busy) {
        const month = this._month;
        const now = GLib.DateTime.new_local(month.getFullYear(), month.getMonth() + 1, 1, 0, 0, 0);
        // The month's name standing alone, as some languages write it apart from a date.
        this._monthName.text = now.format('%OB').toUpperCase();
        this._year.text = String(month.getFullYear());

        const rows = this._monthGrid.rows(month);
        const tall = this._gridHeight > GRID_HEIGHT;
        const rowHeight = px(Math.min(tall ? TALL_ROW_HEIGHT : MAX_ROW_HEIGHT, Math.floor(this._gridHeight / rows)));
        this._monthGrid.render(month, {today: this._today, selected: this._selected, busy, rowHeight, tall});
    }

    /** "Today, 21 October", and the Today button when another day or month is shown. */
    _renderDayHeader() {
        const day = this._selected;
        const offset = Math.round((day - this._today) / DAY_MS);
        const name = {'-1': 'Yesterday', 0: 'Today', 1: 'Tomorrow'}[offset] ?? Format.localDateTime(day).format('%A');
        this._dayName.text = this._picking ? 'New events go to'
            : this._showingWorld ? 'World Clocks' : `${name}, ${Format.localDateTime(day).format('%-d %B')}`;
        this._todayButton.visible = !this._showingWorld && !this._picking && (offset !== 0 || this._month.getMonth() !== this._today.getMonth() ||
            this._month.getFullYear() !== this._today.getFullYear());
        // An offline calendar's draft stays in Isle until its calendar can take it.
        const waiting = (this.daemon.state.events ?? []).some(event => event.send && event.title === this._savedHereTitle &&
            event.date === dayKey(day));
        // Times only from the Time row: the field takes the title alone.
        const hint = Date.now() >= (this._savedHereUntil ?? 0)
            ? 'New event'
            : waiting ? 'Offline · syncs once online' : 'Saved in Isle instead';
        // Set only when it changes: St makes the hint's label anew each time.
        if (this._entry.hint_text !== hint)
            this._entry.hint_text = hint;
    }

    /** Rebuilds the list for the picked day. */
    _renderAgenda(events, marks) {
        const day = this._selected;
        this._list.destroy_all_children();
        this._nowTime = null;
        this._nextRow = null;
        if (Format.uses12Hour())
            this._list.add_style_class_name('isle-cal-12h');
        else
            this._list.remove_style_class_name('isle-cal-12h');
        this._noEventsTitle.text = +day === +this._today ? 'Nothing for today' : 'Nothing for this day';
        // Another day's list starts at its top.
        if (day.getTime() !== this._listedDay?.getTime()) {
            this._scroll.vadjustment.value = 0;
            this._listRoom = 0;
            this._list.style = null;
        }
        this._listedDay = day;
        const now = new Date();
        // Keep the same action slots in each row so their times line up.
        const hasActions = events.some(event => event.ownId !== null || event.desktop);
        const hasEdits = events.some(editable);
        // The one just added, scrolled to once laid out: as added, or as its calendar lists it already.
        const reveal = this._reveal && (events.find(event => event.pending === this._reveal) ??
            events.find(event => !event.pending && sameEvent(event, this._reveal)));
        // Not on the list (it could not be added): none to show.
        if (!reveal)
            this._reveal = null;
        for (const [index, event] of events.entries()) {
            if (index === marks?.line)
                this._list.add_child(this._nowLine());
            const row = this._eventRow(event, now, hasActions, hasEdits, marks?.states[index] ?? '');
            this._list.add_child(row);
            if (event === reveal) {
                // Drawn again meanwhile (its calendar answered at once), the row is gone: the new list scrolls to it.
                // Not laid out yet (the island still moving): a while later, not to its place at 0.
                let gone = false;
                row.connect('destroy', () => (gone = true));
                const scroll = tries => this.later('reveal', 40, () => {
                    if (gone)
                        return;
                    if (!row.has_allocation() && tries > 0) {
                        scroll(tries - 1);
                        return;
                    }
                    this._reveal = null;
                    this._scrollTo(row);
                });
                scroll(10);
            }
        }
        if (marks?.line === events.length)
            this._list.add_child(this._nowLine());
        this._syncListCap();
        this._syncListShown(events.length);
    }

    /** The time it is now among today's events: in the times' column, a line from there on. */
    _nowLine() {
        const row = new St.BoxLayout({style_class: 'isle-cal-now'});
        this._nowTime = label('', 'isle-cal-event-at isle-cal-now-time', {y_align: Clutter.ActorAlign.CENTER});
        row.add_child(this._nowTime);
        row.add_child(new St.Widget({style_class: 'isle-cal-now-dot', y_align: Clutter.ActorAlign.CENTER}));
        row.add_child(new St.Widget({style_class: 'isle-cal-now-rule', x_expand: true, y_align: Clutter.ActorAlign.CENTER}));
        return row;
    }

    /** What only says the time (the line's, how soon the next event starts), without drawing the list again. */
    _tellTime(now) {
        if (this._nowTime)
            this._nowTime.text = timeText(now);
        const next = this._nextRow;
        if (next)
            next.meta.text = [next.lasts, untilText(next.start, now)].filter(Boolean).join(' · ');
    }

    /** The day's events (not the line at now), as the list holds them. */
    get _eventRows() {
        return this._list.get_children().filter(child => child instanceof EventRow);
    }

    /** The list is as tall as `EVENTS_AT_ONCE` events at most, with what lies between them; more scroll. */
    _syncListCap() {
        const rows = this._eventRows;
        let cap = null;
        if (rows.length > EVENTS_AT_ONCE) {
            const last = rows[EVENTS_AT_ONCE - 1];
            // Laid out, where the last one to show ends; before, as many rows of one line.
            const bottom = last.has_allocation() ? last.y + last.height
                : this._list.get_children().slice(0, this._list.get_children().indexOf(last) + 1)
                    .reduce((sum, child) => sum + child.get_preferred_height(-1)[1], 0);
            cap = cssLength(Math.ceil(bottom) / uiScale() + LIST_PADDING);
        }
        if (cap !== this._listCap) {
            this._listCap = cap;
            this._scroll.style = cap ? `max-height: ${cap};` : null;
        }
        // Also with the cap as it was: a row laid out is as tall as its title's lines.
        this._syncExtraHeight();
        this._syncHidden();
    }

    /** Under a list with events out of sight: how many, below it or (at its end) above. */
    _syncHidden() {
        const rows = this._scroll.visible && this._listCap ? this._eventRows.filter(row => row.has_allocation()) : [];
        const {value, page_size: size} = this._scroll.vadjustment;
        const text = hiddenText(hiddenRows(rows.map(row => row.y), rows.map(row => row.y + row.height), value, value + size));
        // Its line is held while there is more than shows, so the page keeps its height as the list scrolls.
        const held = Boolean(this._scroll.visible && this._listCap);
        if (text)
            this._moreHint.text = text;
        this._moreHint.opacity = text ? 255 : 0;
        if (held !== this._moreHint.visible) {
            this._moreHint.visible = held;
            this._syncExtraHeight();
        }
    }

    /** Scrolls the list just enough to show `row` whole, starting on a row: no sliver of one above under the add row
     * or the Time row. */
    _scrollTo(row) {
        if (row.get_parent() !== this._list)
            return;
        const adjustment = this._scroll.vadjustment;
        const top = row.y, bottom = row.y + row.height;
        let value = Math.min(Math.max(adjustment.value, bottom - adjustment.page_size), top);
        if (value > adjustment.value) {
            value = Math.min(top, this._list.get_children().find(child => child.y >= value - 0.5)?.y ?? value);
            // Room past the last row to start there, as the list's padding; kept for the day, as its list is drawn
            // again.
            const room = Math.max(0, value + adjustment.page_size - (adjustment.upper - this._listRoom));
            if (room !== this._listRoom) {
                this._listRoom = room;
                this._list.style = `padding-bottom: ${cssLength(LIST_PADDING + room / uiScale())};`;
            }
        }
        if (value !== adjustment.value)
            adjustment.ease(value, {duration: 200, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
    }

    /** Either the day's events (or that there are none), the world clocks, or where new events go. */
    _syncListShown(count = this._list.get_n_children()) {
        const agenda = !this._showingWorld && !this._picking;
        this._addRow.visible = agenda && !this._formKind;
        this._timeEditor.visible = this._addRow.visible && this._editingTime;
        this._form.visible = agenda && this._formKind !== null;
        const events = agenda && !this._form.visible;
        this._noEvents.visible = events && count === 0;
        this._scroll.visible = events && count > 0;
        this._syncHidden();
        this._syncExtraHeight();
        this._syncNeededWidth();
    }

    /** As wide as its month, the day's header, the add row (the field's example whole, the time and Add) and the
     * time picker take side by side, at the least the usual open island: the island widens to it. While a time is
     * set, room for the Time button's widest caption too (see `_settingTime`). */
    get preferredWidth() {
        return this._neededWidth;
    }

    /** Measures `preferredWidth` again when what decides it may have changed; no more than that. */
    _syncNeededWidth() {
        if (!this.get_stage())
            return;
        // Measured again only when what it measures may be another width: its words, what shows, the type's size and
        // the scale. Opening the page or picking a day (each restyles it) changes none of them.
        // Not the Time button's caption: while a time is set the page has room for its widest, never moving per key.
        const wide = this._settingTime;
        if (wide !== this._wide) {
            this._wide = wide;
            // The title's room as the Time row opens, kept while a time is set: a title keeps its lines.
            this._wideField = wide && this._entry.text ? this._entry.clutter_text.allocation.get_width() : 0;
        }
        const key = [this._dayName.text, this._todayButton.visible, this._doneButton.visible, this._worldButton.visible,
            this._entry.hint_text, this._target.visible, this._targetName.text, this._worldStrip.visible, this._cities.map(city => city.name).join(),
            this._dayName.get_theme_node().get_font().to_string(), uiScale(), wide, Format.uses12Hour()].join('\u001f');
        if (key === this._widthKey)
            return;
        this._widthKey = key;
        const natural = actor => actor.get_preferred_width(-1)[1];
        // The add row with the field holding its example (or its room as the Time row opened), whatever is typed in it
        // (no hint yet before the day's line is first set), and the Time button saying "Time" or its widest.
        const hint = this._entry.hint_actor;
        const typed = hint ? Math.max(natural(this._entry.clutter_text), natural(hint)) -
            Math.max(natural(hint), wide ? this._wideField : 0) : 0;
        // Measured with the caption's own layout (its type and features), at the display's scale.
        const caption = this._clockButton.caption.clutter_text;
        const layout = caption.get_layout().copy();
        layout.set_width(-1);
        layout.set_ellipsize(Pango.EllipsizeMode.NONE);
        const captionWidth = shown => {
            layout.set_text(shown, -1);
            return layout.get_pixel_size()[0] / caption.get_resource_scale();
        };
        const past = typed + captionWidth(caption.text) - (wide ? this._widestCaption(captionWidth) : captionWidth('Time'));
        // The Time row only while a time is set: hidden, it must not set the usual width (it differed after one opening).
        const parts = [natural(this._dayHeader), natural(this._addRow) - past];
        if (wide)
            parts.push(natural(this._timeEditor));
        if (this._worldStrip.visible)
            parts.push(natural(this._worldStrip));
        const width = this.get_theme_node().get_horizontal_padding() + natural(this._monthColumn) +
            this.layout_manager.spacing + Math.max(...parts);
        const even = Math.ceil(width / 2) * 2;
        if (even === this._neededWidth)
            return;
        this._neededWidth = even;
        this.emit('width-changed');
    }

    /** Whether a time is being set: from the Time row opening until the event is added, or the row closes with no
     * time in it. */
    get _settingTime() {
        return this._editingTime || this._quickTime !== null;
    }

    /** The Time button's widest caption as `width` measures it: "Check time", "All day", or the widest time or
     * range the clock writes (each hour at the widest minute). Measured again only for another type or clock. */
    _widestCaption(width) {
        const key = [this._clockButton.caption.get_theme_node().get_font().to_string(), uiScale(), Format.uses12Hour()].join();
        if (key === this._widestCaptionKey)
            return this._widestCaptionWidth;
        const day = startOfDay(new Date());
        const minute = Array.from({length: 60}, (_, n) => String(n).padStart(2, '0'))
            .reduce((widest, next) => (width(next) > width(widest) ? next : widest));
        const times = Array.from({length: 24}, (_, hour) => atTime(day, `${hour}:${minute}`));
        let widest = Math.max(width('Check time'), width('All day'), ...times.map(time => width(timeText(time))));
        for (const [i, start] of times.entries()) {
            for (const end of times.slice(i))
                widest = Math.max(widest, width(rangeText(start, end)));
        }
        this._widestCaptionKey = key;
        this._widestCaptionWidth = widest;
        return widest;
    }

    /** What is typed stays as it is, however long; only newlines (pasted) become spaces. False while it puts the
     * title right (a change of its own). */
    _fitTitle() {
        if (this._fittingTitle)
            return false;
        const text = this._entry.clutter_text;
        const value = text.text.replace(/\r\n?|\n/g, ' ');
        if (value !== text.text) {
            const at = text.cursor_position;
            this._setTitleShown(value);
            text.set_cursor_position(at);
            text.set_selection_bound(at);
        }
        this._syncTitleHeight();
        return true;
    }

    /** The event's title: all that was typed. */
    get _titleText() {
        return this._entry.text;
    }

    /** Puts `shown` in the field without it counting as typed. */
    _setTitleShown(shown) {
        this._fittingTitle = true;
        this._entry.text = shown;
        this._fittingTitle = false;
    }

    /** Left (the Time row, a button), a title past the field's lines shows from its start; typed in again, the lines
     * by the caret (see `_followCaret`). */
    _focusTitle(focused) {
        this._titleFocused = focused;
        this._followCaret();
    }

    /** A title past the field's lines shows those by the caret, as a text area scrolls. */
    _followCaret() {
        const text = this._entry.clutter_text;
        const lines = this._titleLines ?? 1;
        let top = 0;
        if (lines > TITLE_LINES && this._titleFocused) {
            // Laid out as its lines were counted: the field's own layout may not have the new text yet.
            const layout = this._titleLayout(text.text);
            const shown = Array.from(text.text);
            const at = text.cursor_position < 0 ? shown.length : text.cursor_position;
            const [line] = layout.index_to_line_x(new TextEncoder().encode(shown.slice(0, at).join('')).length, false);
            // The caret's line in sight; where it was, if the caret is still in sight.
            const was = this._titleTop ?? 0;
            top = Math.min(lines - TITLE_LINES, line < was ? line : line > was + TITLE_LINES - 1 ? line - TITLE_LINES + 1 : was);
        }
        this._titleTop = top;
        if (lines > TITLE_LINES) {
            const offset = top * this._titleLine;
            text.translation_y = -offset;
            text.set_clip(0, offset, text.width, this._titleLine * TITLE_LINES);
        } else {
            text.translation_y = 0;
            text.remove_clip();
        }
    }

    /** `shown` laid out as the title field lays it out: its own layout (its type, wrapped at `width`, its own by
     * default, at the display's scale `text.get_resource_scale()`). */
    _titleLayout(shown, width = this._titleWidth) {
        const text = this._entry.clutter_text;
        const layout = text.get_layout().copy();
        layout.set_text(shown, -1);
        layout.set_width(width > 0 ? Math.floor(width * text.get_resource_scale() * Pango.SCALE) : -1);
        return layout;
    }

    /** The title field as tall as its lines (4 at most), its text and caret centred in it; the page grows with it. */
    _syncTitleHeight() {
        const text = this._entry.clutter_text;
        this._titleWidth = text.allocation.get_width();
        const layout = this._titleLayout(this._entry.text);
        const lines = this._titleWidth > 0 ? layout.get_line_count() : 1;
        const two = lines > 1;
        const scale = text.get_resource_scale();
        // Each line's height, and the field's: 4 of them at most, the rest out of sight (see `_followCaret`).
        this._titleLines = lines;
        this._titleLine = layout.get_pixel_size()[1] / scale / lines;
        const height = two ? Math.ceil(this._titleLine * Math.min(lines, TITLE_LINES)) : -1;
        this._followCaret();
        if (height === this._titleHeight)
            return;
        this._titleHeight = height;
        text.height = height;
        const one = this._titleLayout('').get_pixel_size()[1] / scale;
        this._entry.height = two ? Math.round(this._entry.get_theme_node().get_height() + height - one) : -1;
        if (two)
            this._entry.add_style_class_name('isle-cal-add-tall');
        else
            this._entry.remove_style_class_name('isle-cal-add-tall');
        this._syncExtraHeight();
    }

    get extraHeight() {
        return this._timeExtra;
    }

    /** The time picker open, or the title's further lines, take no room from the day's events: the page grows by as much
     * of their height as the list would lose (none on a page that has room to spare), and back once they go. */
    _syncExtraHeight() {
        let extra = 0;
        const editor = this._timeEditor.visible
            ? this._timeEditor.get_preferred_height(-1)[1] + this._agenda.get_theme_node().get_length('spacing') : 0;
        const title = this._addRow.visible && this._titleHeight !== -1
            ? this._entry.height - this._entry.get_theme_node().get_height() : 0;
        // The day's events too, up to as many as show at once (see `_syncListCap`): past the page's usual height the
        // island grows for them, and no further.
        const list = this._scroll.visible;
        if ((editor || title || list) && this.get_stage()) {
            const scale = uiScale();
            const room = (this.pageHeight - this._timeExtra) * scale - this.get_theme_node().get_vertical_padding();
            // At its width: with none, a title on several lines would count as one.
            const needed = this._agenda.get_preferred_height(this._agenda.allocation.get_width() || -1)[1];
            const most = list ? Infinity : editor + title;
            extra = Math.ceil(Math.min(most, Math.max(0, needed - room)) / scale / 2) * 2;
        }
        if (extra === this._timeExtra)
            return;
        this._timeExtra = extra;
        this.emit('extra-height-changed');
    }

    // Where new events go

    /** The desktop's calendars a new event can go to, asked of isled (it reads Evolution Data Server). */
    async _loadCalendars() {
        // The colours at once; the list once isled knows which calendars only read, which can take seconds.
        // Quiet: without Evolution Data Server yet, there is no word, which is no failure.
        const calendars = this.daemon.attemptQuietly('calendar', 'Calendars').then(({result}) => result);
        const colors = await this.daemon.call('calendar', 'Colors');
        if (this._destroyed)
            return;
        this._loadColors(colors?.[0]);
        const result = await calendars;
        // No word (isled or Evolution Data Server not there yet): what was known stays.
        if (this._destroyed || !result)
            return;
        // isled answered: an empty list is no account at all, not one still on its way.
        this._calendarsKnown = true;
        if (result[0] === this._calendarsJson)
            return;
        this._calendarsJson = result[0];
        try {
            this._calendars = JSON.parse(result[0]);
        } catch {
            this._calendars = [];
        }
        this._syncTarget();
        this._refresh();
    }

    /** The calendars' colours from isled's JSON; the list is drawn again if they changed. */
    _loadColors(json) {
        if (!json)
            return;
        let colors = {};
        try {
            colors = JSON.parse(json);
        } catch {}
        // By content, keys sorted: isled may give the same colours in another order each time, which would draw the
        // day's list again on every opening.
        const key = JSON.stringify(Object.entries(colors).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)));
        if (key === this._colorsJson)
            return;
        this._colorsJson = key;
        this._colors = new Map(Object.entries(colors).map(([uid, hex]) => [uid, rgbOf(hex)]).filter(([, rgb]) => rgb));
        this._shownAgenda = null;
        this._refresh();
    }

    /** Where the next event goes: one of `_calendars`, or null for Isle's own. A calendar picked but gone
     * (its account removed) counts as no pick: the first account's calendar. */
    get _targetCalendar() {
        const picked = this._settings.get_string('event-calendar');
        if (picked === 'isle')
            return null;
        return this._calendars.find(calendar => calendar.uid === picked) ?? this._calendars[0] ?? null;
    }

    /** Where to add a calendar account, under an empty day's words while there is none at all. */
    _syncNoAccounts() {
        this._noAccounts.visible = this._source?.hasCalendars === false && !this._calendars.length;
    }

    /** The chip in the field, shown once there is a calendar to pick besides Isle's own. */
    _syncTarget() {
        const target = this._targetCalendar;
        this._target.visible = this._calendars.length > 0;
        this._renderDayHeader();
        this._syncNoAccounts();
        this._targetName.text = target ? shortName(target.name) : 'Isle';
        this._targetDot.style = `background-color: ${target?.color || cssColor(target ? SYSTEM_COLOR : OWN_COLOR)};`;
        this._syncNeededWidth();
        if (!this._calendars.length && this._picking)
            this._setPicking(false);
        else if (this._picking)
            this._buildTargets();
    }

    /** Swaps the events for the calendars to add to, or back. */
    _setPicking(picking) {
        if (picking === this._picking)
            return;
        this._picking = picking;
        if (picking) {
            // The field goes: what was typed, and the keyboard, with it.
            this._stopAdding();
            this._closeForm();
            this._setShowingWorld(false);
            this._buildTargets();
            // The list as isled sees it now: an account added or removed meanwhile.
            this._loadCalendars();
        }
        if (picking)
            this._target.add_style_pseudo_class('checked');
        else
            this._target.remove_style_pseudo_class('checked');
        this._targetScroll.visible = picking;
        // The list takes the field's room too, so more calendars show at once.
        this._doneButton.visible = picking;
        this._worldStrip.visible = !picking && this._cities.length > 0;
        this._renderDayHeader();
        this._syncListShown();
    }

    /** A row per calendar, by account, then Isle's own on this computer; a tick on the one in use. */
    _buildTargets() {
        this._targetList.destroy_all_children();
        const chosen = this._targetCalendar?.uid ?? 'isle';
        const own = {uid: 'isle', name: 'Isle', account: 'On this computer', color: cssColor(OWN_COLOR)};
        for (const calendar of [...this._calendars, own])
            this._targetList.add_child(this._targetRow(calendar, calendar.uid === chosen));
    }

    /** A calendar to pick: its colour, its name, its account (unless that is its name), and a tick when new
     * events go there. */
    _targetRow(calendar, chosen) {
        const box = new St.BoxLayout({style_class: 'isle-cal-target-row-box', x_expand: true});
        box.add_child(new St.Widget({style_class: 'isle-cal-target-dot', y_align: Clutter.ActorAlign.CENTER,
            style: `background-color: ${calendar.color || cssColor(SYSTEM_COLOR)};`}));
        const name = label(calendar.name, 'isle-cal-target-row-name', {x_expand: true});
        name.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        box.add_child(name);
        if (calendar.account && calendar.account !== calendar.name) {
            const account = label(calendar.account, 'isle-cal-target-row-account');
            account.clutter_text.ellipsize = Pango.EllipsizeMode.END;
            box.add_child(account);
        }
        const tick = new St.Icon({gicon: icon('isle-check-symbolic'), icon_size: iconSize(12), style_class: 'isle-cal-target-tick',
            y_align: Clutter.ActorAlign.CENTER, opacity: chosen ? 255 : 0});
        box.add_child(tick);
        const row = pressable(new St.Button({style_class: 'isle-cal-target-row', child: box, x_expand: true, can_focus: true}), {dims: true});
        row.connect('clicked', () => {
            this._settings.set_string('event-calendar', calendar.uid);
            this._setPicking(false);
        });
        return row;
    }

    /** A row with its calendar colour, title, time and any actions its calendar allows. */
    _eventRow(event, now, hasActions, hasEdits, state) {
        const row = new EventRow({style_class: 'isle-cal-event', reactive: event.ownId !== null});
        // Finished ones recede; one just added is faint until its calendar has it.
        const over = !event.allDay && (event.end ?? event.start) < now;
        if (event.pending)
            row.opacity = PENDING_OPACITY;
        else if (over)
            row.opacity = 130;

        // When it starts, in a column of its own; one that began on an earlier day shows when it ends instead.
        const startsToday = event.allDay || event.start >= startOfDay(this._selected);
        row.add_child(label(event.allDay ? 'All day' : startsToday ? timeText(event.start) : '',
            'isle-cal-event-at', {y_align: Clutter.ActorAlign.CENTER}));
        row.add_child(new St.Widget({style_class: `isle-cal-event-bar${event.waiting ? ' waiting' : ''}`,
            style: `${event.waiting ? 'border-color' : 'background-color'}: ${cssColor(event.color)};`,
            y_align: Clutter.ActorAlign.FILL}));
        // Whole, over as many lines as it takes: the row is as tall as they are.
        const title = label(event.title, 'isle-cal-event-title', {x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        wrapLines(title);
        row.add_child(title);

        // How long it lasts; on now, so in green; the next one, how soon it starts too (see `_tellTime`).
        const lasts = event.allDay ? '' : startsToday ? durationText(event.start, event.end) : `until ${timeText(event.end)}`;
        row.meta = label(state === 'now' ? 'now' : lasts, `isle-cal-event-time${state === 'now' ? ' isle-cal-event-now' : ''}`);
        row.add_child(row.meta);
        if (state === 'next')
            this._nextRow = {meta: row.meta, lasts, start: event.start};

        if (editable(event)) {
            row.add_child(iconButton('isle-edit-symbolic', 'isle-button-flat isle-task-remove',
                () => this._editEvent(event), {size: ROW_ACTION_SIZE - 6, accessibleName: `Edit ${event.title}`}));
        } else if (hasEdits) {
            // The times stay in one column, a row that can't be edited or not.
            row.add_child(new St.Widget({width: px(ROW_ACTION_SIZE)}));
        }
        if (event.ownId !== null) {
            let removing = false;
            row.add_child(iconButton('isle-close-symbolic', 'isle-button-flat isle-task-remove', async () => {
                if (removing)
                    return;
                removing = true;
                await this.daemon.call('calendar', 'Remove', event.ownId);
                removing = false;
            }, {size: ROW_ACTION_SIZE - 6, accessibleName: `Remove ${event.title}`}));
        } else if (event.desktop) {
            row.add_child(iconButton('isle-trash', 'isle-button-flat isle-task-remove',
                () => this._confirmDesktopRemoval(event), {size: ROW_ACTION_SIZE - 6, accessibleName: `Delete ${event.title}`}));
        } else if (hasActions) {
            row.add_child(new St.Widget({width: px(ROW_ACTION_SIZE)}));
        }
        return row;
    }

    _confirmDesktopRemoval(event) {
        const form = this._openForm('delete');
        const title = label(`Delete “${event.title}”?`, 'isle-cal-event-title');
        title.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        form.add_child(title);

        const {source, uid, name} = event.desktop;
        const status = label(`Remove from ${name}`, 'isle-cal-field-label');
        status.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        form.add_child(status);

        const actions = new St.BoxLayout({style_class: 'isle-cal-controls', x_align: Clutter.ActorAlign.END});
        const cancel = this._formButton('Cancel', () => this._closeForm());
        const remove = this._formButton('Delete event', async () => {
            setEnabled(remove, false);
            status.text = 'Deleting…';
            const {result, error} = await this.daemon.attemptQuietly('calendar', 'RemoveDesktop', source, uid);
            if (this._destroyed || this._form.get_first_child() !== form)
                return;
            if (!result) {
                status.text = error ? error[0].toUpperCase() + error.slice(1) : 'Could not delete event';
                setEnabled(remove, true);
                return;
            }
            this._closeForm();
        });
        actions.add_child(cancel);
        actions.add_child(remove);
        form.add_child(actions);
        cancel.grab_key_focus();
    }

    _openAccounts() {
        try {
            const panel = Gio.DesktopAppInfo.new('gnome-online-accounts-panel.desktop');
            if (panel)
                panel.launch([], global.create_app_launch_context(0, -1));
            else
                Gio.Subprocess.new(['gnome-control-center', 'online-accounts'], Gio.SubprocessFlags.NONE);
            this.emit('request-close');
        } catch (error) {
            Main.notify('Google Calendar', 'Open Online Accounts in GNOME Settings to manage your calendars.');
            console.warn(`Isle: could not open Online Accounts: ${error.message}`);
        }
    }

    _openForm(kind) {
        this._closeForm();
        this._setEditingTime(false);
        this._formKind = kind;
        this._syncListShown();
        const form = new St.BoxLayout({...VERTICAL, style_class: 'isle-cal-form'});
        this._form.add_child(form);
        return form;
    }

    _closeForm() {
        if (!this._formKind)
            return;
        this._formKind = null;
        this._form.destroy_all_children();
        this._syncListShown();
    }

    _formEntry(value, field, hint, {onEscape, ...options} = {}) {
        const entry = new St.Entry({text: value, style_class: 'isle-entry isle-cal-form-entry',
            can_focus: true, accessible_name: field, hint_text: hint, ...options});
        entry.clutter_text.connect('key-press-event', (_text, event) => {
            if (event.get_key_symbol() !== Clutter.KEY_Escape)
                return Clutter.EVENT_PROPAGATE;
            if (onEscape) {
                onEscape();
            } else {
                this._closeForm();
                this.emit('request-keyboard', false);
            }
            return Clutter.EVENT_STOP;
        });
        return entry;
    }

    _formButton(text, clicked, {glyph, name, primary = false} = {}) {
        const caption = label(text, '');
        const contents = new St.BoxLayout({style_class: 'isle-cal-action-content'});
        if (glyph)
            contents.add_child(new St.Icon({gicon: icon(glyph), icon_size: iconSize(13)}));
        contents.add_child(caption);
        const button = pressable(new St.Button({style_class: primary ? 'isle-cal-action isle-cal-primary' : 'isle-cal-action',
            child: contents, accessible_name: name ?? text, can_focus: true, y_align: Clutter.ActorAlign.CENTER}));
        button.caption = caption;
        button.connect('clicked', clicked);
        return button;
    }

    _labelField(container, caption, field, {expand = false} = {}) {
        const group = new St.BoxLayout({...VERTICAL, style_class: 'isle-cal-field', x_expand: expand});
        group.add_child(label(caption, 'isle-cal-field-label'));
        group.add_child(field);
        container.add_child(group);
    }

    _editEvent(event) {
        const form = this._openForm('edit');
        const title = this._formEntry(event.title, 'Event title', 'Title', {x_expand: true});
        form.add_child(title);
        const dayBefore = dayKey(event.start);
        const startBefore = event.allDay ? '' : wallTime(event.start);
        const endBefore = !event.allDay && event.end > event.start ? wallTime(event.end) : '';
        const multiDay = event.desktop && event.end && dayKey(event.end) !== dayBefore &&
            !(event.allDay && +event.end === +addDays(startOfDay(event.start), 1));
        let date, start, end;
        if (!multiDay) {
            const fields = new St.BoxLayout({style_class: 'isle-cal-controls'});
            date = this._formEntry(dayBefore, 'Date, YYYY-MM-DD', 'YYYY-MM-DD', {x_expand: true});
            const time = {style_class: 'isle-entry isle-cal-form-entry isle-cal-form-time'};
            start = this._formEntry(startBefore, 'Start time, HH:MM', 'All day', time);
            end = this._formEntry(endBefore, 'End time, HH:MM', 'Optional', time);
            this._labelField(fields, 'Date', date, {expand: true});
            this._labelField(fields, 'Starts', start);
            this._labelField(fields, 'Ends', end);
            form.add_child(fields);
        } else {
            form.add_child(label('Multi-day event · Edit title', 'isle-cal-field-label'));
        }

        const actions = new St.BoxLayout({style_class: 'isle-cal-controls'});
        const status = label(event.desktop ? event.desktop.name : 'Isle Calendar', 'isle-cal-field-label', {x_expand: true});
        status.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        actions.add_child(status);
        let saving = false;
        const save = async () => {
            if (saving)
                return;
            const day = multiDay ? dayBefore : date.text.trim();
            const begin = multiDay ? '' : start.text.trim();
            const finish = multiDay ? '' : end.text.trim();
            const name = title.text.trim();
            const timingChanged = !multiDay && (day !== dayBefore || begin !== startBefore || finish !== endBefore);
            saving = true;
            status.text = 'Saving…';
            const {result, error} = event.desktop
                ? await this.daemon.attemptQuietly('calendar', 'EditDesktop', event.desktop.source, event.desktop.uid,
                    name, timingChanged ? day : '', timingChanged ? begin : '', timingChanged ? finish : '')
                : await this.daemon.attemptQuietly('calendar', 'Update', event.ownId, day, name, begin, finish);
            if (this._destroyed || this._form.get_first_child() !== form)
                return;
            saving = false;
            if (!result) {
                // isled's words start lower case, as its errors do.
                status.text = error ? error[0].toUpperCase() + error.slice(1) : 'Could not save event';
                return;
            }
            this._closeForm();
            this.emit('request-keyboard', false);
            if (event.desktop && !timingChanged)
                return;
            const [year, month, number] = day.split('-').map(Number);
            const selected = new Date(this._selected);
            selected.setFullYear(year, month - 1, number);
            this._select(startOfDay(selected));
        };
        actions.add_child(this._formButton('Cancel', () => {
            this._closeForm();
            this.emit('request-keyboard', false);
        }));
        actions.add_child(this._formButton('Save changes', save, {primary: true}));
        form.add_child(actions);
        for (const field of multiDay ? [title] : [title, date, start, end])
            field.clutter_text.connect('activate', save);
    }

    _buildTimeEditor() {
        // One line: Start, End, then All day at its end (the page as wide as it needs, see `_syncNeededWidth`).
        this._timeEditor = new St.BoxLayout({...VERTICAL, style_class: 'isle-cal-time-editor', visible: false});
        const row = new St.BoxLayout({style_class: 'isle-cal-controls'});
        const fields = new St.BoxLayout({style_class: 'isle-cal-controls', x_expand: true});
        this._timeFields = fields;
        const options = {style_class: 'isle-entry isle-cal-time-entry', onEscape: () => this._setEditingTime(false)};
        this._startTime = this._formEntry('', 'Start time, HH:MM', 'HH:MM', options);
        this._endTime = this._formEntry('', 'End time, HH:MM', 'Optional', options);
        for (const [caption, entry] of [['Start', this._startTime], ['End', this._endTime]]) {
            const field = new St.BoxLayout({style_class: 'isle-cal-controls', y_align: Clutter.ActorAlign.CENTER});
            field.add_child(label(caption, 'isle-cal-field-label', {y_align: Clutter.ActorAlign.CENTER}));
            field.add_child(entry);
            fields.add_child(field);
        }
        row.add_child(fields);
        // A toggle: its tick lit and its fill lit while on.
        this._allDay = this._formButton('All day', () => {
            this._setQuickTime({...this._quickTime, allDay: !this._quickTime.allDay});
        }, {glyph: 'isle-check-symbolic'});
        this._allDayTick = this._allDay.child.get_first_child();
        setEnabled(this._allDay, false);
        row.add_child(this._allDay);
        this._timeEditor.add_child(row);
        this._timeError = label('', 'isle-cal-time-error', {visible: false});
        this._timeEditor.add_child(this._timeError);
        for (const entry of [this._startTime, this._endTime]) {
            entry.clutter_text.connect('text-changed', () => {
                if (this._syncingTime)
                    return;
                // A valid start with no end after it (none, or one not later): the next whole hour, never an end typed
                // after the start.
                const start = timeMinutes(this._startTime.text);
                const end = timeMinutes(this._endTime.text);
                const next = start === null ? null : nextWholeHour(start);
                if (entry === this._startTime && next !== null && (!this._endTime.text.trim() || (end !== null && end <= start))) {
                    this._syncingTime = true;
                    this._endTime.text = timeField(next);
                    this._syncingTime = false;
                }
                this._quickTime = {allDay: false, start: this._startTime.text, end: this._endTime.text};
                this._syncQuickTime();
            });
            entry.clutter_text.connect('activate', () => this._add());
        }
        return this._timeEditor;
    }

    _setEditingTime(editing) {
        const focus = global.stage.get_key_focus();
        if (!editing && focus && this._timeEditor.contains(focus))
            this._clockButton.grab_key_focus();
        this._editingTime = editing;
        this._clockButton.checked = editing;
        // Closed with no time in it: none kept, the button says "Time" again and the page is its usual width.
        const time = this._quickTime;
        if (!editing && time && !time.allDay && !time.start.trim() && !time.end.trim())
            this._setQuickTime(null);
        this._syncListShown();
    }

    _setQuickTime(time) {
        this._quickTime = time;
        this._syncingTime = true;
        this._startTime.text = time?.start ?? '';
        this._endTime.text = time?.end ?? '';
        this._syncingTime = false;
        this._syncQuickTime();
    }

    _syncQuickTime() {
        const time = this._quickTime;
        const start = timeMinutes(time?.start ?? '');
        const end = timeMinutes(time?.end ?? '');
        const allDay = Boolean(time?.allDay);
        this._timeFields.visible = !allDay;
        this._allDay.checked = allDay;
        // Faint while off, so it reads as a switch either way, and as wide.
        this._allDayTick.opacity = allDay ? 255 : 90;
        this._allDay.accessible_name = `All day, ${allDay ? 'on' : 'off'}`;
        let caption = 'Time';
        if (allDay) {
            caption = 'All day';
        } else if (time) {
            const at = minutes => atTime(this._selected, timeField(minutes));
            if (start === null || (time.end.trim() && (end === null || end <= start)))
                caption = 'Check time';
            else
                caption = end === null ? timeText(at(start)) : rangeText(at(start), at(end));
        }
        this._clockButton.caption.text = caption;
        this._clockButton.accessible_name = `Event time: ${caption}`;
        this._syncNeededWidth();
        // Any change of time takes back the error Add gave, and the room its line took.
        if (this._timeError.visible) {
            this._timeError.hide();
            this._syncExtraHeight();
        }
    }

    _pickTime() {
        this._setEditingTime(!this._editingTime);
        if (!this._editingTime || this._quickTime)
            return;
        this._setQuickTime({...suggestedTimes(new Date()), allDay: false});
    }

    // Doing

    /** Picks `day`, turning to its month if needed. */
    _select(day, {keepWorld = false} = {}) {
        // Picking a day is about its events.
        if (this._showingWorld && !keepWorld)
            this._setShowingWorld(false);
        this._setPicking(false);
        this._closeForm();
        this._setEditingTime(false);
        this._today = startOfDay(new Date());
        this._selected = day;
        if (day.getMonth() !== this._month.getMonth() || day.getFullYear() !== this._month.getFullYear())
            this._month = new Date(day.getFullYear(), day.getMonth(), 1);
        this._requestRange();
        this._refresh();
    }

    /** The month before (-1) or after (1). */
    _moveMonth(step) {
        const month = new Date(this._month.getFullYear(), this._month.getMonth() + step, 1);
        const lastDay = new Date(month.getFullYear(), month.getMonth() + 1, 0).getDate();
        this._select(addDays(month, Math.min(this._selected.getDate(), lastDay) - 1));
    }

    /** Today, in its month. */
    _goToToday() {
        this._select(startOfDay(new Date()));
    }

    /** Sends the event for the picked day and calendar, with an explicit time if one was selected. */
    async _add() {
        const text = this._titleText.trim();
        if (!text || this._formKind)
            return;
        const time = this._quickTime;
        let start = '', end = '';
        if (time && !time.allDay) {
            const from = timeMinutes(time.start);
            const to = timeMinutes(time.end);
            let error = '';
            if (from === null || (time.end.trim() && to === null))
                error = 'Use HH:MM in 24-hour time';
            else if (to !== null && to <= from)
                error = 'End time must be after start time';
            if (error) {
                // Shown before the Time row is measured: the page grows by its line too (see `_syncExtraHeight`).
                this._timeError.text = error;
                this._timeError.show();
                this._setEditingTime(true);
                return;
            }
            start = timeField(from);
            end = to === null ? '' : timeField(to);
        }
        const day = this._selected;
        const target = this._targetCalendar;
        // No account at all: Isle's own at once, not asked of Evolution again. The list not in yet (isled
        // starting, EDS slow): the setting as it is, as the assistant sends it.
        const calendar = this._calendars.length ? target?.uid ?? 'isle'
            : this._calendarsKnown ? 'isle' : this._settings.get_string('event-calendar');
        // Cleared and shown at once, while the calendar's server takes its time: Enter again adds nothing twice.
        this._entry.text = '';
        this._setEditingTime(false);
        this._setQuickTime(null);
        const adding = this.daemon.call('calendar', 'AddDetails', calendar, dayKey(day), text, start, end);
        // To an account's calendar (in its colour), unless to Isle's own: picked, or no account at all.
        const desktop = calendar !== 'isle' && (this._calendars.length > 0 || this._colors.has(calendar));
        const color = desktop ? rgbOf(target?.color) ?? this._colors.get(calendar) ?? SYSTEM_COLOR : OWN_COLOR;
        const event = {title: text, start, end};
        const pending = this._showPending(event, day, {desktop, color});
        const result = await adding;
        if (this._destroyed)
            return;
        if (!result) {
            this._dropPending(pending);
            // Refused (say, a time alone): back in the field to fix, unless something else is typed there.
            if (this.active && +day === +this._selected && !this._titleText && this._quickTime === null) {
                this._entry.text = text;
                this._setQuickTime(time);
                this._entry.hint_text = 'Could not save event';
            }
            return;
        }
        // Its calendar couldn't take it (offline, signed out): kept on this computer, and said so a moment.
        if (target && !result[0]) {
            this._savedHereUntil = Date.now() + SAVED_HERE_MS;
            this._savedHereTitle = pending?.title ?? null;
            this._renderDayHeader();
            this.later('saved-here', SAVED_HERE_MS, () => this._renderDayHeader());
        }
    }

    /** Shows the event while its calendar is saving it. */
    _showPending(event, day, {desktop, color}) {
        if (!event?.title || this._destroyed)
            return null;
        const begin = startOfDay(day);
        const start = event.start ? atTime(begin, event.start) : begin;
        // A desktop calendar gets an hour without an end (see isled's `ical_event`); Isle's own, none.
        const end = event.end ? atTime(begin, event.end)
            : event.start && desktop ? new Date(start.getTime() + 3600000) : null;
        const pending = {date: dayKey(day), title: event.title, start, end, allDay: !event.start, color,
            until: Date.now() + PENDING_MS};
        this._pending.push(pending);
        this._reveal = pending;
        this._refresh();
        // Gone by then if its calendar never listed it.
        this.later(`pending-${pending.until}`, PENDING_MS + 100, () => this._refresh(), {keep: true});
        return pending;
    }

    /** Takes back an event shown as just added. */
    _dropPending(pending) {
        if (!pending)
            return;
        this._pending = this._pending.filter(other => other !== pending);
        this._refresh();
    }

    /** Clears the field, and how it reads, and hands the keyboard back. */
    _stopAdding() {
        const focus = global.stage.get_key_focus();
        const hasFocus = focus && (focus === this._entry.clutter_text || this._timeEditor.contains(focus));
        this._entry.text = '';
        this._setEditingTime(false);
        this._setQuickTime(null);
        if (hasFocus)
            this.emit('request-keyboard', false);
    }

    /** Redraws at midnight, so "today" moves on. */
    _scheduleMidnight() {
        const now = new Date();
        this.later('midnight', addDays(startOfDay(now), 1) - now + 1000, () => {
            if (!this._followToday())
                this._refresh();
            // A new day: its events, for the alarms; the same range answers nothing, so plan anew too.
            this._requestRange();
            this._scheduleAlarm();
            this._scheduleMidnight();
        }, {keep: true});
    }

    /** Catches up on a new day and starts the clocks. */
    onActivate() {
        this._bindSource();
        this._loadCalendars();
        this._tickWorld();
        if (!this._followToday()) {
            this._requestRange();
            this._refresh();
        }
        this._scheduleMidnight();
        this._tickMinute();
    }

    /** Each minute while open: the line at now moves on, events begin and end. */
    _tickMinute() {
        this.later('minute', 60000 - Date.now() % 60000 + 50, () => {
            this._refresh();
            this._tickMinute();
        });
    }

    /** Drops what was typed and stops the clocks' minute tick. */
    onDeactivate() {
        this._stopAdding();
        this._closeForm();
        this._setPicking(false);
        this.cancel('world');
        this.cancel('minute');
        // Keep the days around now for alerts and release the month the user was browsing.
        const today = startOfDay(new Date());
        this._isleRange = [addDays(today, -1), addDays(today, 2)];
        this._askRange();
    }
});
