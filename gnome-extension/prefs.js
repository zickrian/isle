// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Isle's Settings window: GSettings for the island and the assistant, plus what isled keeps itself
// (clipboard history, AI models, and the timer's lengths when every setting is reset), over D-Bus.

import Adw from 'gi://Adw';
import Gdk from 'gi://Gdk';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Gtk from 'gi://Gtk';
import Pango from 'gi://Pango';
import PangoCairo from 'gi://PangoCairo';

import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';

import {DesktopAppInfo} from './src/appInfo.js';
import {decodeItem, hasTrayExtension} from './src/barItemRules.js';
import {hasVitals} from './src/vitalsRules.js';
import {CONTAINERS, DEFAULT_LAYOUT, arrowEnabled, assignSide, decodeLayout, encodeLayout, moveToContainer, moveWithin,
    resolveLayout, resolveSides} from './src/barContainerRules.js';
import {Bot, COLORS, NATURAL, SHAPES, paletteFor} from './src/bot.js';
import {paintRim} from './src/glow.js';
import {HEADER_ORDER, PROVIDER_ORDER, moveAmong, movePage, orderedFirst, pageOrder, storedOrder} from './src/pageOrder.js';
import {FOOTER_ROLES} from './src/quickSettingsRules.js';
import {listenForSuperV} from './src/shortcutRecorder.js';
import * as WorldClocks from './src/worldClocks.js';

const DAEMON = 'io.github.zickrian.isle.Daemon';
const DAEMON_PATH = '/io/github/zickrian/isle/Daemon';
const POMODORO_INTERFACE = 'io.github.zickrian.isle.Pomodoro1';
const CLIPBOARD_INTERFACE = 'io.github.zickrian.isle.Clipboard1';
const AGENTS_INTERFACE = 'io.github.zickrian.isle.Agents1';
const ASSISTANT_INTERFACE = 'io.github.zickrian.isle.Assistant1';

// Runs in a process of its own when Settings opens, never inside GNOME Shell.
export default class IslePreferences extends ExtensionPreferences {
    // Islands first (what each corner holds), then how they look and act, the top bar, the centre island's tabs, and
    // the features, About last.
    fillPreferencesWindow(window) {
        const settings = this.getSettings();
        window.set_default_size(560, 680);
        window.add(this._islandsPage(settings, window));
        window.add(this._lookPage(settings, window));
        window.add(this._topBarPage(settings, window));
        window.add(this._tabsPage(settings, window));
        window.add(this._calendarPage(settings, window));
        window.add(this._alertsPage(settings));
        window.add(this._voicePage(settings, window));
        window.add(this._usagePage(settings, window));
        window.add(this._otherFeaturesPage(settings, window));
        window.add(this._aboutPage(settings, window));
        window.visible_page_name = 'islands';
        // A page asked for by the island (its Update button: About), once, also while open.
        const showAsked = () => {
            const asked = settings.get_string('prefs-page');
            if (!asked)
                return false;
            settings.reset('prefs-page');
            window.visible_page_name = asked;
            return true;
        };
        // Asked while open (perhaps behind other windows): brought forward too.
        const asked = settings.connect('changed::prefs-page', () => showAsked() && window.present());
        window.connect('close-request', () => {
            settings.disconnect(asked);
            return false;
        });
        showAsked();
    }

    // The version, where to get help, a bug report to paste, and a way back to the defaults.
    _aboutPage(settings, window) {
        const page = new Adw.PreferencesPage({title: 'About', name: 'about', icon_name: 'help-about-symbolic'});
        // Isle's logo, and its name with the version under it, beside it (isle-logo.png: packaging/windows/icons.py).
        const header = new Gtk.Box({spacing: 14, margin_bottom: 4});
        const logo = Gio.File.new_for_path(GLib.build_filenamev([this.path, 'isle-logo.png']));
        header.append(new Gtk.Image({gicon: new Gio.FileIcon({file: logo}), pixel_size: 56,
            accessible_role: Gtk.AccessibleRole.PRESENTATION}));
        const names = new Gtk.Box({orientation: Gtk.Orientation.VERTICAL, spacing: 2, valign: Gtk.Align.CENTER});
        names.append(new Gtk.Label({label: 'Isle', css_classes: ['title-2'], xalign: 0}));
        names.append(new Gtk.Label({label: this.metadata['version-name'] ?? '', css_classes: ['dim-label'], xalign: 0}));
        header.append(names);
        const top = new Adw.PreferencesGroup();
        top.add(header);
        page.add(top);
        const about = new Adw.PreferencesGroup();
        const link = (title, subtitle, url) => {
            const row = new Adw.ActionRow({title, subtitle, activatable: true});
            row.add_suffix(new Gtk.Image({icon_name: 'adw-external-link-symbolic'}));
            row.connect('activated', () => new Gtk.UriLauncher({uri: url}).launch(window, null, null));
            return row;
        };
        // Whether a newer Isle is out, as isled last found, and the switch for asking.
        for (const row of updateRows(settings, window, this.metadata['version-name'] ?? '', this.path))
            about.add(row);
        about.add(link('Website', 'Features, installing and updating', 'https://github.com/zickrian/isle'));
        about.add(link('Report a problem', 'On GitHub; paste the report below in it', 'https://github.com/zickrian/isle/issues/new/choose'));
        const report = new Adw.ActionRow({title: 'Copy a bug report', subtitle: 'What’s installed, what works, and recent activity, ready to paste into a report',
            activatable: true});
        report.add_suffix(new Gtk.Image({icon_name: 'edit-copy-symbolic'}));
        report.connect('activated', () => copyReport(window, report));
        about.add(report);
        page.add(about);

        const reset = new Adw.PreferencesGroup({title: 'Settings'});
        const resetRow = new Adw.ActionRow({title: 'Reset all settings', subtitle: 'Back to how Isle came; your data stays',
            activatable: true});
        resetRow.connect('activated', () => confirm(window, {
            heading: 'Reset all of Isle’s settings?',
            body: 'Every option goes back to its default. Your tasks, events, clipboard history and files stay.',
            action: 'Reset',
        }, () => {
            // Not Isle's state: which update was announced, the page asked for, and a focus session's Do Not Disturb.
            const state = ['update-shown', 'prefs-page', 'focus-dnd-owned', 'focus-dnd-declined'];
            for (const key of settings.settings_schema.list_keys().filter(key => !state.includes(key)))
                settings.reset(key);
            // The timer's lengths, kept by isled: an empty config is its defaults.
            Gio.DBus.session.call(DAEMON, DAEMON_PATH, POMODORO_INTERFACE, 'SetConfig', new GLib.Variant('(s)', ['{}']),
                null, Gio.DBusCallFlags.NONE, -1, null, null);
        }));
        reset.add(resetRow);
        page.add(reset);

        // Who made it and under what licence, last and in full, wrapping rather than cut.
        const credits = new Adw.PreferencesGroup();
        credits.add(new Gtk.Label({label: 'A notch-style island for GNOME. © 2026 zickrian, free software under the GPL.',
            css_classes: ['dim-label', 'caption'], wrap: true, justify: Gtk.Justification.CENTER}));
        page.add(credits);
        return page;
    }

    // AI plan usage: only the providers signed in on this computer are listed.
    _usagePage(settings, window) {
        const page = new Adw.PreferencesPage({title: 'AI Usage', icon_name: 'power-profile-performance-symbolic'});
        const found = usageProviders(settings);
        const group = new Adw.PreferencesGroup({
            title: 'Show',
            description: found.length
                ? 'How much of your plans\' limits is used, on a Usage page in the open island, with a warning ' +
                  'as one nears its end. Found from the apps you are signed in to; nothing else to set up.'
                : 'Sign in to a supported AI app or install its CLI and its usage can show up here.',
        });
        const enabled = switchRow(settings, 'usage-enabled', 'Show AI usage', 'The Usage page and its warnings');
        group.add(enabled);
        enabled.sensitive = found.length > 0;
        page.add(group);
        if (!found.length)
            return page;
        const follow = row => {
            settings.bind('usage-enabled', row, 'sensitive', Gio.SettingsBindFlags.GET);
            return row;
        };
        for (const {key, title, subtitle} of found)
            group.add(follow(switchRow(settings, key, title, subtitle)));

        const layout = new Adw.PreferencesGroup({title: 'Layout'});
        layout.add(follow(choiceRow(settings, 'usage-layout', 'Show', 'With more than one plan', [
            ['single', 'One at a time'],
            ['rows', 'All, in rows'],
            ['columns', 'All, side by side'],
        ])));
        page.add(layout);
        // With one plan there is nothing to put in order.
        if (found.length > 1)
            page.add(follow(usageOrderGroup(settings, window, found)));

        const warnings = new Adw.PreferencesGroup({title: 'Warnings'});
        const warn = spinRow(settings, 'usage-warn', 'Warn at', 'Share of a limit, in %', 50, 99);
        const critical = spinRow(settings, 'usage-critical', 'Warn again at', 'Share of a limit, in %', 50, 100);
        // The second warning never comes before the first.
        const ordered = [
            settings.connect('changed::usage-warn', () => {
                if (settings.get_int('usage-critical') < settings.get_int('usage-warn'))
                    settings.set_int('usage-critical', settings.get_int('usage-warn'));
            }),
            settings.connect('changed::usage-critical', () => {
                if (settings.get_int('usage-critical') < settings.get_int('usage-warn'))
                    settings.set_int('usage-warn', settings.get_int('usage-critical'));
            }),
        ];
        window.connect('close-request', () => {
            ordered.forEach(id => settings.disconnect(id));
            return false;
        });
        warnings.add(follow(warn));
        warnings.add(follow(critical));
        page.add(warnings);
        return page;
    }

    // The assistant: which AI and model, speech, the conversation, and its look.
    _voicePage(settings, window) {
        const page = new Adw.PreferencesPage({title: 'Assistant', icon_name: 'audio-input-microphone-symbolic'});
        const installed = AI_PROVIDERS.filter(provider => findProgram(provider.command));
        const group = new Adw.PreferencesGroup({
            title: 'Voice Assistant',
            description: 'Press the shortcut (or the ✦ in the open island) and speak. Speech is recognised on this ' +
                'computer (Set up downloads it, once); the request goes to the AI you pick, with your ' +
                'own sign-in and plan.',
        });
        group.add(switchRow(settings, 'voice-assistant', 'AI Assistant',
            'The shortcut and the ✦ in the open island. Off: Isle never asks an AI'));
        const shortcut = shortcutRow(settings, 'voice-shortcut', 'Shortcut', 'Opens the assistant and listens');
        settings.bind('voice-assistant', shortcut, 'sensitive', Gio.SettingsBindFlags.GET);
        group.add(shortcut);

        // Automatic is the first signed in, else the first installed: as isled picks (brain.rs `pick`).
        const automatic = installed.find(p => signedIn(p.id)) ?? installed[0];
        // Only the AIs installed here are offered; with none, the assistant says how to get one.
        const provider = choiceRow(settings, 'voice-provider', 'AI', installed.length
            ? 'Answers with your own sign-in; Isle runs its actions'
            : 'Install Claude Code, Codex, Grok, opencode, Pi or Antigravity (agy), and sign in', [
            ['auto', automatic ? `Automatic (${automatic.name})` : 'None installed'],
            ...installed.map(({id, name}) => [id, name]),
        ]);
        // A long list (opencode's, every provider's models) can be searched by name; a long name wraps.
        const model = new Adw.ComboRow({title: 'Model', factory: valueItem(), list_factory: wrappingItems(),
            expression: new Gtk.PropertyExpression(Gtk.StringObject, null, 'string')});
        let modelChoices = [];
        let modelKey = null;
        // Swapping the list moves the selection; that must not write a model of its own.
        let syncing = false;
        const syncModel = () => {
            syncing = true;
            try {
                fillModel();
            } finally {
                syncing = false;
            }
        };
        // Each AI's plan and the models it allows, as isled last found them (`Assistant1.Models`).
        const catalog = new ModelCatalog(settings);
        const fillModel = () => {
            const wanted = settings.get_string('voice-provider');
            const current = installed.find(p => p.id === wanted) ?? automatic;
            model.visible = Boolean(current);
            if (!current)
                return;
            modelKey = current.modelKey;
            const entry = catalog.of(current.id);
            let value = settings.get_string(modelKey);
            // Only what the plan allows; until isled has asked, just the AI's own default.
            const def = entry?.default_name ? `Default (${entry.default_name})` : `${current.name}’s default`;
            modelChoices = [['', def], ...(entry?.models ?? []).map(({id, name}) => [id, name])];
            // agy's efforts are models of their own, and Isle offers each at medium only: a pick from before
            // at another effort shows as its medium, which isled already answers with. Only a pick writes it.
            const medium = current.id === 'agy' ? value.replace(/-(none|minimal|low|high|xhigh|max)$/, '-medium') : value;
            if (medium !== value && modelChoices.some(([id]) => id === medium))
                value = medium;
            // A pick the plan no longer allows stays (it comes back once allowed), marked as not used now.
            if (!modelChoices.some(([id]) => id === value)) {
                const known = entry?.models?.length > 0;
                // opencode's ids are "provider/model", as opencode spells them.
                const shown = current.noPlan ? value : value[0].toUpperCase() + value.slice(1);
                // opencode has no plan: a model its providers no longer list is just not there now.
                const missing = current.noPlan ? 'not available now' : 'not on your plan';
                modelChoices.push([value, known ? `${shown} · ${missing}` : shown]);
            }
            // "Claude Max", "ChatGPT Plus"; a plan that names its AI already as it is ("SuperGrok").
            const named = current.planName && entry?.plan?.toLowerCase().includes(current.planName.toLowerCase());
            const plan = named ? entry.plan : [current.planName, entry?.plan].filter(Boolean).join(' ');
            const about = entry?.plan ? `${plan} · ${current.about}` : current.about[0].toUpperCase() + current.about.slice(1);
            const checking = current.noPlan ? 'Finding your providers’ models…' : 'Checking which models your plan includes…';
            model.subtitle = entry || catalog.loaded ? about : checking;
            model.enable_search = modelChoices.length > 12;
            model.model = Gtk.StringList.new(modelChoices.map(([, label]) => label));
            model.selected = Math.max(0, modelChoices.findIndex(([id]) => id === value));
        };
        model.connect('notify::selected', () => {
            if (syncing)
                return;
            const value = modelChoices[model.selected]?.[0];
            if (modelKey && value !== undefined && value !== settings.get_string(modelKey))
                settings.set_string(modelKey, value);
        });
        // The AI, or its model set elsewhere (the assistant itself, Reset all settings): the row follows.
        const followModel = key => {
            if (key === modelKey && modelChoices[model.selected]?.[0] !== settings.get_string(key))
                syncModel();
        };
        const changed = [settings.connect('changed::voice-provider', syncModel),
            ...AI_PROVIDERS.map(p => settings.connect(`changed::${p.modelKey}`, (_settings, key) => followModel(key)))];
        catalog.connect(syncModel);
        // Closed, not just destroyed: the settings' handler would keep the row (and this) alive.
        window.connect('close-request', () => {
            changed.forEach(id => settings.disconnect(id));
            catalog.destroy();
            return false;
        });
        syncModel();

        const options = [provider, model];
        options.push(choiceRow(settings, 'voice-speech-model', 'Speech recognition', 'Bigger is more accurate, and slower; downloaded once', [
            ['tiny', 'Tiny (44 MB)'],
            ['base', 'Base (82 MB)'],
            ['small', 'Small (265 MB)'],
            ['medium', 'Medium (823 MB)'],
        ]));
        options.push(choiceRow(settings, 'voice-language', 'Language', 'The language you speak', [
            ['', 'Any (detected)'],
            ['id,en', 'Indonesian or English'],
            ['id', 'Indonesian'],
            ['en', 'English'],
        ]));
        options.push(choiceRow(settings, 'voice-keep-chat', 'Keep the conversation', 'Never more than a day; then it is deleted, with the AI\'s copy', [
            ['day', 'Until midnight'],
            ['idle-2h', '2 hours without a word'],
            ['idle-30m', '30 minutes without a word'],
        ]));
        const clearChat = new Adw.ActionRow({title: 'Clear the conversation now', subtitle: 'Deletes it here and the AI\'s copy of it',
            activatable: true});
        clearChat.add_suffix(new Gtk.Image({icon_name: 'user-trash-symbolic'}));
        clearChat.connect('activated', () => confirm(clearChat.get_root(), {
            heading: 'Clear the conversation?',
            body: 'The assistant starts afresh; what was said is deleted here and from the AI\'s own history on this computer.',
            action: 'Clear',
        }, () => Gio.DBus.session.call(DAEMON, DAEMON_PATH, ASSISTANT_INTERFACE, 'ClearChat', null, null,
            Gio.DBusCallFlags.NONE, -1, null, null)));
        options.push(clearChat);
        options.push(switchRow(settings, 'voice-use-selection', 'Use selected text',
            'Send the text you have selected, so the AI can work on it; never from terminals or password managers'));
        options.push(switchRow(settings, 'voice-read-notifications', 'Read notifications',
            'Let the AI read your recent notifications when you ask about them'));
        for (const row of options) {
            settings.bind('voice-assistant', row, 'sensitive', Gio.SettingsBindFlags.GET);
            group.add(row);
        }
        page.add(group);
        const look = lookGroup(settings);
        settings.bind('voice-assistant', look, 'sensitive', Gio.SettingsBindFlags.GET);
        page.add(look);

        const notes = new Adw.PreferencesGroup({
            title: 'About the AIs',
            description: 'Claude Code and Codex answer within your Claude or ChatGPT plan\'s limits; opencode and Pi ' +
                'with the providers you signed in to in them (Pi searches no web). Antigravity\'s terms bar third-party tools from its ' +
                'service; Isle only runs the official agy app, but use it at your own risk. Each is kept to ' +
                'answering: commands and file changes go through Isle, which asks you first.',
        });
        page.add(notes);
        return page;
    }

    // The centre island's open tabs: which show and in what order, their shortcuts, the header, and Quick Settings.
    _tabsPage(settings, window) {
        const page = new Adw.PreferencesPage({title: 'Tabs', name: 'tabs', icon_name: 'view-grid-symbolic'});
        page.add(pagesGroup(settings, window));
        page.add(shortcutsGroup(settings));
        page.add(itemOrderGroup(settings, window, {
            key: 'header-order',
            defaults: HEADER_ORDER,
            title: 'Header items',
            description: 'Order of the items in the open island’s header. Recording and privacy indicators stay first.',
            items: [
                ['bars', 'Music bars', 'audio-x-generic-symbolic'],
                ['assistant', 'AI assistant', 'audio-input-microphone-symbolic'],
                ['clock', 'Clock', 'preferences-system-time-symbolic'],
                ['settings', 'Settings gear', 'emblem-system-symbolic'],
                ['system', 'System status', 'preferences-system-symbolic'],
            ],
        }));
        page.add(tilesGroup(settings, window));
        page.add(itemOrderGroup(settings, window, {
            key: 'quick-footer-order',
            defaults: FOOTER_ROLES,
            title: 'Quick Settings header buttons',
            description: 'Order of the buttons at the top of Quick Settings, beside the battery.',
            items: [
                ['screenshot', 'Screenshot', 'applets-screenshooter-symbolic'],
                ['settings', 'Settings', 'preferences-system-symbolic'],
                ['lock', 'Lock', 'system-lock-screen-symbolic'],
                ['power', 'Power', 'system-shutdown-symbolic'],
            ],
        }));
        return page;
    }

    // The Calendar page's weather and world clocks.
    _calendarPage(settings, window) {
        const page = new Adw.PreferencesPage({title: 'Calendar and Weather', name: 'calendar', icon_name: 'x-office-calendar-symbolic'});
        const weather = new Adw.PreferencesGroup({title: 'Weather'});
        weather.add(switchRow(settings, 'weather-in-calendar', 'Weather on the Calendar page',
            'For the place GNOME Weather lists first. Asks the public weather services (Met.no, NWS) over the internet every 30 minutes while on'));
        const weatherUnit = choiceRow(settings, 'weather-unit', 'Temperature unit', 'Automatic follows GNOME’s setting', [
            ['auto', 'Automatic'],
            ['metric', 'Celsius'],
            ['imperial', 'Fahrenheit'],
        ]);
        settings.bind('weather-in-calendar', weatherUnit, 'sensitive', Gio.SettingsBindFlags.GET);
        weather.add(weatherUnit);
        page.add(weather);
        page.add(worldClocksGroup(settings, window));
        return page;
    }

    // The timer, clipboard history and app usage.
    _otherFeaturesPage(settings, window) {
        const page = new Adw.PreferencesPage({title: 'Other Features', name: 'other', icon_name: 'applications-utilities-symbolic'});
        this._addTimer(page, settings);
        this._addClipboard(page, settings, window);
        page.add(appUsageGroup(settings, window));
        return page;
    }

    // What shows in the island on its own: notifications, the system's, music's, the calendar's, calls and agents.
    _alertsPage(settings) {
        const page = new Adw.PreferencesPage({title: 'Alerts', icon_name: 'preferences-system-notifications-symbolic'});

        const notes = new Adw.PreferencesGroup({title: 'Notifications'});
        // On: in the island; off: left to GNOME's own banners (`gnome-banners`).
        const notifications = new Adw.SwitchRow({title: 'Notifications',
            subtitle: 'Apps’ notifications in the island, with their buttons, as GNOME shows them'});
        settings.bind('gnome-banners', notifications, 'active', Gio.SettingsBindFlags.INVERT_BOOLEAN);
        notes.add(notifications);
        const showFor = choiceRow(settings, 'notification-seconds', 'Show for',
            'How long an app’s notification stays in the island; the pointer on it holds it',
            [4, 5, 6, 7, 8].map(seconds => [seconds, `${seconds} seconds`]));
        settings.bind('gnome-banners', showFor, 'sensitive',
            Gio.SettingsBindFlags.GET | Gio.SettingsBindFlags.INVERT_BOOLEAN);
        notes.add(showFor);
        notes.add(switchRow(settings, 'alerts-over-fullscreen', 'Over full-screen apps',
            'Alerts show over a video or game, then hide again; off, they wait until it leaves full screen'));
        notes.add(switchRow(settings, 'tall-notifications', 'Taller page',
            'The Notifications page opens taller than the others, to show more at once'));
        page.add(notes);

        const system = new Adw.PreferencesGroup({title: 'System'});
        system.add(switchRow(settings, 'replace-osd', 'Volume and brightness', 'Show them in the island instead of the centre of the screen'));
        system.add(switchRow(settings, 'alert-power', 'Charging and battery', 'Plugged in, unplugged, full and low'));
        system.add(switchRow(settings, 'alert-network', 'Network', 'When the connection drops'));
        system.add(switchRow(settings, 'alert-bluetooth', 'Bluetooth', 'Devices connecting, with their battery'));
        system.add(switchRow(settings, 'alert-bluetooth-battery', 'Bluetooth battery',
            'A device’s battery low, at 20, 10 and 5%'));
        system.add(switchRow(settings, 'alert-caps-lock', 'Caps Lock', 'When it turns on or off'));
        page.add(system);

        const music = new Adw.PreferencesGroup({title: 'Music'});
        music.add(switchRow(settings, 'track-peek', 'New song', 'Briefly show the song when the track changes'));
        music.add(switchRow(settings, 'lyrics-online', 'Lyrics', 'Look up the playing song’s lyrics on LRCLIB'));
        const netease = switchRow(settings, 'lyrics-netease', 'Lyrics from NetEase too',
            'When LRCLIB has none; sends the song’s title and artist to music.163.com');
        settings.bind('lyrics-online', netease, 'sensitive', Gio.SettingsBindFlags.GET);
        music.add(netease);
        music.add(seekbarWaveRow(settings));
        page.add(music);

        const calendar = new Adw.PreferencesGroup({title: 'Calendar events and Timer'});
        calendar.add(switchRow(settings, 'event-alerts', 'Calendar events',
            'Before each event with a time, with Join for a Meet, Zoom or Teams link'));
        const eventMinutes = spinRow(settings, 'event-alert-minutes', 'Minutes before an event', 'How long ahead the alert shows', 1, 60);
        settings.bind('event-alerts', eventMinutes, 'sensitive', Gio.SettingsBindFlags.GET);
        calendar.add(eventMinutes);
        calendar.add(switchRow(settings, 'chimes', 'Sounds', 'Chime when a focus session or break ends, and for reminders'));
        page.add(calendar);

        const calls = new Adw.PreferencesGroup({
            title: 'Calls',
            description: 'WhatsApp, Telegram, Meet and other calls, in any app or browser.',
        });
        calls.add(switchRow(settings, 'call-activity', 'Calls in the island', 'The call’s length, mute and a way back to it'));
        const preview = switchRow(settings, 'call-preview', 'Live preview',
            'See yourself and whoever you call, live in the open island');
        settings.bind('call-activity', preview, 'sensitive', Gio.SettingsBindFlags.GET);
        calls.add(preview);
        page.add(calls);

        // Only the AIs found on this computer; none, and the group is not there at all.
        const agents = agentsFound();
        if (agents.length) {
            const agentGroup = new Adw.PreferencesGroup({
                title: 'AI Agents',
                description: 'Answer your coding agents from the island when they ask, and know when they are done. ' +
                    'On by default; off, Isle stops getting that agent\'s alerts.',
            });
            for (const {provider, title, subtitle, hooked} of agents) {
                const key = `agent-alerts-${provider}`;
                const row = switchRow(settings, key, title, subtitle);
                // On, yet isled could not put the hook in (the AI's settings file had a mistake, say): the switch
                // stays as the user set it, and the row says why nothing comes.
                if (settings.get_boolean(key) && !hooked)
                    row.subtitle = `Not connected: Isle could not add itself to ${title}’s settings. It connects once they are fixed`;
                // Turned off or on here, it is tried again, and the island says how it went.
                const changed = settings.connect(`changed::${key}`, () => (row.subtitle = subtitle));
                row.connect('destroy', () => settings.disconnect(changed));
                agentGroup.add(row);
            }
            page.add(agentGroup);
        }
        return page;
    }

    // History on or off, clearing it, and the apps whose copies are never kept.
    _addClipboard(page, settings, window) {
        const history = new Adw.PreferencesGroup({
            title: 'Clipboard',
            description: 'Everything stays on this computer.',
        });
        const keep = switchRow(settings, 'clipboard-history', 'Keep clipboard history',
            'Text, links, images and files you copy. Passwords from password managers are never kept.');
        history.add(keep);
        // Its shortcut is set with the others' (Tabs page, Shortcuts), so a page never has two: said here.
        const describe = () => {
            const off = settings.get_strv('hidden-pages').includes('shelf');
            keep.sensitive = !off;
            const [binding] = settings.get_strv('shortcut-shelf');
            const shortcut = superVPage(settings) === 'shelf' && !binding ? 'Super+V'
                : binding ? Gtk.accelerator_get_label(...parsedAccelerator(binding)) : null;
            history.description = off ? 'Off while the Shelf tab is off (Tabs page).'
                : `${shortcut ? `${shortcut} opens it` : 'No shortcut opens it'} (Tabs page, Shortcuts). Everything stays on this computer.`;
        };
        const described = ['hidden-pages', 'super-v', 'shortcut-shelf'].map(key => settings.connect(`changed::${key}`, describe));
        window.connect('close-request', () => {
            described.forEach(id => settings.disconnect(id));
            return false;
        });
        describe();
        const clear = new Adw.ActionRow({title: 'Clear history', subtitle: 'Pinned items are kept'});
        const clearButton = new Gtk.Button({label: 'Clear…', valign: Gtk.Align.CENTER});
        clearButton.connect('clicked', () => confirmClear(window));
        clear.add_suffix(clearButton);
        history.add(clear);
        page.add(history);

        const ignored = new Adw.PreferencesGroup({
            title: 'Never Keep Copies From',
            description: 'Known password managers are on the list from the start.',
        });
        page.add(ignored);
        fillIgnoredApps(ignored, settings);
    }

    // What each closed island holds, in screen order, then the clock and Vitals those items use.
    _islandsPage(settings, window) {
        const page = new Adw.PreferencesPage({title: 'Islands', name: 'islands', icon_name: 'preferences-desktop-appearance-symbolic'});
        barContainersGroups(settings, window).forEach(group => page.add(group));

        const clock = new Adw.PreferencesGroup({title: 'Clock',
            description: 'The clock item of an island above. Turn it on or off there.'});
        clock.add(choiceRow(settings, 'clock-format', 'Time format', '12- or 24-hour, wherever Isle shows the time', [
            ['system', 'As GNOME'],
            ['24h', '24-hour (20:40)'],
            ['12h', '12-hour (8:40 PM)'],
        ]));
        clock.add(meridiemRow(settings));
        const more = new Adw.ExpanderRow({title: 'More clock options', subtitle: 'The date and the song title'});
        const date = switchRow(settings, 'clock-date', 'Show the date', 'The day beside the time on the closed island, as “Fri 6”');
        settings.bind('island-clock', date, 'sensitive', Gio.SettingsBindFlags.GET);
        more.add_row(date);
        more.add_row(switchRow(settings, 'compact-song-title', 'Song title in the island',
            'The title and artist take the clock’s place while music plays'));
        clock.add(more);
        page.add(clock);
        page.add(vitalsGroup(settings, window));
        return page;
    }

    // How the islands look and when they open or hide.
    _lookPage(settings, window) {
        const page = new Adw.PreferencesPage({title: 'Look and Behaviour', name: 'look', icon_name: 'applications-graphics-symbolic'});
        const look = new Adw.PreferencesGroup({title: 'Look'});
        look.add(choiceRow(settings, 'island-theme', 'Island colour', 'Black, glass, or clear glass that shows what is behind it, blurred', [
            ['black', 'Black'],
            ['glass', 'Glass'],
            ['clear', 'Clear Glass'],
        ]));
        look.add(glassRow(settings, window));
        look.add(choiceRow(settings, 'island-shape', 'Island shape', 'Joined to the top of the screen, or floating free', [
            ['notch', 'Notch'],
            ['pill', 'Pill'],
        ]));
        look.add(choiceRow(settings, 'open-size', 'Island size', 'The island, closed and open: larger type and signs, a taller bar round it', [
            ['standard', 'Standard'],
            ['large', 'Large'],
        ]));
        page.add(look);

        const behaviour = new Adw.PreferencesGroup({title: 'Behaviour'});
        behaviour.add(choiceRow(settings, 'open-on', 'Open the island', 'How the closed island opens', [
            ['hover', 'On hover'],
            ['click', 'On click'],
        ]));
        behaviour.add(choiceRow(settings, 'auto-hide', 'Auto-hide', 'Hide the closed island; alerts still show, and pointing at its place brings it back', [
            ['off', 'Off'],
            ['always', 'Always'],
            ['top-bar', 'With the top bar'],
            ['windows', 'Beside windows'],
        ]));
        const hideContainers = new Adw.ExpanderRow({title: 'Islands that auto-hide',
            subtitle: 'Choose which closed islands hide when auto-hide is active'});
        const autoHideContainersEnabled = () => (hideContainers.sensitive = settings.get_string('auto-hide') !== 'off');
        const autoHideContainersMode = settings.connect('changed::auto-hide', autoHideContainersEnabled);
        hideContainers.connect('destroy', () => settings.disconnect(autoHideContainersMode));
        autoHideContainersEnabled();
        for (const [name, title] of [['left', 'Left'], ['centre', 'Centre'], ['right', 'Right']]) {
            const row = new Adw.SwitchRow({title});
            const sync = () => (row.active = settings.get_strv('auto-hide-containers').includes(name));
            const changed = settings.connect('changed::auto-hide-containers', sync);
            row.connect('destroy', () => settings.disconnect(changed));
            row.connect('notify::active', () => {
                const selected = new Set(settings.get_strv('auto-hide-containers'));
                row.active ? selected.add(name) : selected.delete(name);
                settings.set_strv('auto-hide-containers', ['left', 'centre', 'right'].filter(part => selected.has(part)));
            });
            hideContainers.add_row(row);
        }
        behaviour.add(hideContainers);
        const hoverContainers = new Adw.ExpanderRow({title: 'Show with the hovered island',
            subtitle: 'Choose which other parts of the closed island come back on hover'});
        const autoHideEnabled = () => (hoverContainers.sensitive = settings.get_string('auto-hide') !== 'off');
        const autoHideSettingChanged = settings.connect('changed::auto-hide', autoHideEnabled);
        hoverContainers.connect('destroy', () => settings.disconnect(autoHideSettingChanged));
        autoHideEnabled();
        for (const [name, title] of [['left', 'Left'], ['centre', 'Centre'], ['right', 'Right']]) {
            const row = new Adw.SwitchRow({title});
            const sync = () => (row.active = settings.get_strv('auto-hide-hover-containers').includes(name));
            const changed = settings.connect('changed::auto-hide-hover-containers', sync);
            row.connect('destroy', () => settings.disconnect(changed));
            row.connect('notify::active', () => {
                const selected = new Set(settings.get_strv('auto-hide-hover-containers'));
                row.active ? selected.add(name) : selected.delete(name);
                settings.set_strv('auto-hide-hover-containers', ['left', 'centre', 'right'].filter(part => selected.has(part)));
            });
            hoverContainers.add_row(row);
        }
        behaviour.add(hoverContainers);
        behaviour.add(choiceRow(settings, 'island-monitor', 'Display', 'With more than one display, where the island is', [
            ['primary', 'Main display'],
            ['active', 'Display in use'],
            ['all', 'All displays'],
        ]));
        const timing = new Adw.ExpanderRow({title: 'Timing and extras',
            subtitle: 'Delays, tab switching on hover and full-screen reveal'});
        const delay = Adw.SpinRow.new_with_range(60, 1000, 20);
        delay.title = 'Rest before opening';
        delay.subtitle = 'In milliseconds, for opening on hover';
        settings.bind('hover-delay', delay, 'value', Gio.SettingsBindFlags.DEFAULT);
        const byHover = () => (delay.sensitive = settings.get_string('open-on') === 'hover');
        const openOnChanged = settings.connect('changed::open-on', byHover);
        delay.connect('destroy', () => settings.disconnect(openOnChanged));
        byHover();
        timing.add_row(delay);
        timing.add_row(switchRow(settings, 'hover-tabs', 'Switch tabs on hover',
            'Rest the pointer on a tab to turn to its page'));
        // The wait only counts where the island hides on its own: not with a bar that hides.
        const hideDelay = spinRow(settings, 'auto-hide-delay', 'Hide after', 'Seconds without the pointer on the island', 1, 60);
        const waits = () => (hideDelay.sensitive = ['always', 'windows'].includes(settings.get_string('auto-hide')));
        const waitsChanged = settings.connect('changed::auto-hide', waits);
        hideDelay.connect('destroy', () => settings.disconnect(waitsChanged));
        waits();
        timing.add_row(hideDelay);
        timing.add_row(switchRow(settings, 'reveal-in-fullscreen', 'Reveal in full screen',
            'Show the island when the pointer reaches the top edge of a full-screen app'));
        behaviour.add(timing);
        page.add(behaviour);
        return page;
    }

    // The top bar's colour, how the island sits in it, its clock, and the bar's items held in the island.
    _topBarPage(settings, window) {
        const page = new Adw.PreferencesPage({title: 'Top Bar', name: 'topbar', icon_name: 'preferences-desktop-display-symbolic'});

        const colour = new Adw.PreferencesGroup({title: 'Top bar colour'});
        colour.add(switchRow(settings, 'top-bar-color', 'Colour the top bar',
            'Turn off to let your theme or another extension style the bar'));
        colour.add(topBarRow(settings, window));
        colour.add(blackBesideWindowsRow(settings, window));
        page.add(colour);

        const inside = new Adw.PreferencesGroup({title: 'Island inside the top bar'});
        inside.add(switchRow(settings, 'island-in-top-bar', 'Island inside the top bar',
            'Like a notch: the closed island never covers windows'));
        // One of the two, as the notch sits: below the bar, or inside it. A pill sizes itself.
        const depth = spinRow(settings, 'notch-depth', 'Island height', 'How far the closed island hangs below the top bar, in pixels', 24, 40);
        inside.add(depth);
        const gap = switchRow(settings, 'notch-gap', 'Space below the island',
            'A little room between the closed island and the windows below');
        inside.add(gap);
        const byShape = () => {
            const notch = settings.get_string('island-shape') === 'notch';
            const inBar = settings.get_boolean('island-in-top-bar');
            depth.visible = notch && !inBar;
            gap.visible = notch && inBar;
        };
        const shapeChanged = ['island-shape', 'island-in-top-bar'].map(key => settings.connect(`changed::${key}`, byShape));
        window.connect('close-request', () => {
            shapeChanged.forEach(id => settings.disconnect(id));
            return false;
        });
        byShape();
        page.add(inside);

        const clock = new Adw.PreferencesGroup({title: 'Clock in the top bar'});
        clock.add(choiceRow(settings, 'top-bar-clock', 'Clock in the top bar',
            'An extra clock at the left or right end of the bar. Click it to open the calendar', [
                ['off', 'Off'],
                ['left', 'Left'],
                ['right', 'Right'],
            ]));
        clock.add(barClockShowsRow(settings));
        page.add(clock);

        page.add(barGroup(settings, window));
        return page;
    }

    // What a focus session does besides counting. Its lengths, how many sessions make a round and what starts on
    // its own are set on the Timer tab itself (More), so the timer is set in one place.
    _addTimer(page, settings) {
        const group = new Adw.PreferencesGroup({
            title: 'Timer',
            description: 'Its lengths, sessions and what starts on its own are set on the Timer tab, under More.',
        });
        group.add(switchRow(settings, 'focus-dnd', 'Do Not Disturb while focusing',
            'Silence notifications during focus sessions, and restore them afterwards'));
        page.add(group);
    }
}

/** The assistant's shape and colours as Settings has them (see bot.js). */
function lookOf(settings, shape = settings.get_string('bot-shape')) {
    return {shape, palette: paletteFor(settings.get_string('bot-color'), settings.get_string('bot-glow'), shape)};
}

/** A Gdk.RGBA as "#rrggbb", as the colour keys store it. */
const hexOf = rgba => `#${[rgba.red, rgba.green, rgba.blue].map(v => Math.round(v * 255).toString(16).padStart(2, '0')).join('')}`;

/** A still copy of the assistant `size` px big, redrawn by `update(look)`. */
function botTile(size, look) {
    const area = new Gtk.DrawingArea({content_width: size, content_height: size});
    let bot = null;
    const update = next => {
        bot = new Bot(next);
        bot.holdEyes();
        for (let t = 1 / 30; t <= 0.7; t += 1 / 30)
            bot.step(t, {x: 0.12, y: 0.06});
        area.queue_draw();
    };
    area.set_draw_func((_area, cr) => bot.paint(cr, size));
    update(look);
    return {area, update};
}

// A row of picks (`choices`: [[value, child]…]) as toggles in a flowing grid, `key`'s value pressed.
function pickerRow(settings, key, title, choices, {custom = null, perLine = 8, least = 4} = {}) {
    const row = new Adw.PreferencesRow({activatable: false});
    const box = new Gtk.Box({orientation: Gtk.Orientation.VERTICAL, spacing: 8, margin_top: 12, margin_bottom: 12,
        margin_start: 12, margin_end: 12});
    box.append(new Gtk.Label({label: title, xalign: 0, css_classes: ['heading']}));
    // Up to `perLine` on a line, fewer in a narrow window: never wider than the window.
    const flow = new Gtk.FlowBox({selection_mode: Gtk.SelectionMode.NONE, homogeneous: true, max_children_per_line: perLine,
        min_children_per_line: least, column_spacing: 2, row_spacing: 2});
    const buttons = [];
    let syncing = false;
    for (const [value, child, tooltip] of choices) {
        const button = new Gtk.ToggleButton({child, css_classes: ['flat'], tooltip_text: tooltip, halign: Gtk.Align.CENTER,
            group: buttons[0] ?? null});
        button.connect('toggled', () => {
            if (!syncing && button.active && settings.get_string(key) !== value)
                settings.set_string(key, value);
        });
        buttons.push(button);
        flow.append(button);
    }
    if (custom)
        flow.append(custom);
    const sync = () => {
        syncing = true;
        const index = choices.findIndex(([value]) => value === settings.get_string(key));
        if (index >= 0)
            buttons[index].active = true;
        else
            buttons.forEach(button => (button.active = false));
        syncing = false;
    };
    const changed = settings.connect(`changed::${key}`, sync);
    row.connect('destroy', () => settings.disconnect(changed));
    sync();
    box.append(flow);
    row.set_child(box);
    return row;
}

// The assistant's look: a live preview of it in the island's pill (listening, thinking, glad), its shape,
// its colour and the light it brings to the island.
function lookGroup(settings) {
    const group = new Adw.PreferencesGroup({title: 'Look', description: 'How the assistant looks, and the light it brings to the island.'});
    const bot = new Bot(lookOf(settings));
    const cache = {};
    const motion = {time: 0, level: 0};
    const preview = new Gtk.DrawingArea({content_height: 128, hexpand: true});
    preview.set_draw_func((area, cr, width, height) => {
        const w = Math.min(380, width - 32), h = 72, x = Math.round((width - w) / 2), y = Math.round((height - h) / 2);
        cr.translate(x, y);
        const r = 26;
        cr.moveTo(0, 0);
        cr.lineTo(w, 0);
        cr.arc(w - r, h - r, r, 0, Math.PI / 2);
        cr.arc(r, h - r, r, Math.PI / 2, Math.PI);
        cr.closePath();
        cr.setSourceRGBA(0, 0, 0, 1);
        cr.fillPreserve();
        cr.save();
        cr.clip();
        paintRim(cr, {left: 0, right: w, top: 0, radius: r}, h, bot.palette.glow, motion, 1, cache);
        cr.restore();
        cr.save();
        cr.translate(16, (h - 40) / 2 - 3);
        bot.paint(cr, 40);
        cr.restore();
        const layout = PangoCairo.create_layout(cr);
        layout.set_font_description(Pango.FontDescription.from_string('Sans 600 11'));
        layout.set_text(motion.caption, -1);
        const [, extents] = layout.get_pixel_extents();
        cr.moveTo(68, (h - extents.height) / 2 - 3);
        cr.setSourceRGBA(1, 1, 1, motion.dim ? 0.6 : 0.95);
        PangoCairo.show_layout(cr, layout);
    });
    // A little play, over and over: it listens to you speak, thinks, then is glad it got it done.
    let start = null;
    let form = null;
    preview.add_tick_callback((area, clock) => {
        const now = clock.get_frame_time() / 1e6;
        start ??= now;
        const t = now - start, at = t % 10;
        const [next, caption, dim] = at < 4.5 ? ['listening', 'Listening…', true] : at < 7 ? ['thinking', 'Searching the web…', true]
            : ['success', 'LibreOffice is installed.', false];
        if (next !== form) {
            form = next;
            bot.setForm(form);
        }
        const speaking = at > 0.8 && at < 3.6 ? Math.max(0, Math.sin(at * 9) * 0.5 + Math.sin(at * 3.7) * 0.4) : 0;
        motion.level = form === 'listening' ? speaking : form === 'thinking' ? 0.34 + 0.08 * Math.sin(t * 1.8) : 0.15;
        motion.time = t * (form === 'thinking' ? 1.6 : 1);
        motion.caption = caption;
        motion.dim = dim;
        bot.step(t, null, form === 'listening' ? speaking : 0);
        area.queue_draw();
        return GLib.SOURCE_CONTINUE;
    });
    group.add(new Adw.PreferencesRow({child: preview, activatable: false}));

    const tiles = [];
    const shapes = pickerRow(settings, 'bot-shape', 'Shape', Object.entries(SHAPES).map(([shape, {label}]) => {
        const tile = botTile(34, lookOf(settings, shape));
        tiles.push([shape, tile]);
        return [shape, tile.area, label];
    }), {perLine: 8, least: 4});
    group.add(shapes);

    // A colour of your own: the picker's own button, showing the colour once there is one.
    const customTile = botTile(26, {shape: 'circle', palette: paletteFor(settings.get_string('bot-color'))});
    const customIcon = new Gtk.Image({icon_name: 'color-select-symbolic', pixel_size: 18});
    const customColor = new Gtk.ToggleButton({css_classes: ['flat'], tooltip_text: 'A colour of your own', halign: Gtk.Align.CENTER});
    const syncCustom = () => {
        const color = settings.get_string('bot-color');
        const own = color.startsWith('#');
        if (own)
            customTile.update({shape: 'circle', palette: paletteFor(color)});
        customColor.child = own ? customTile.area : customIcon;
        customColor.active = own;
    };
    customColor.connect('clicked', () => {
        syncCustom();
        const initial = new Gdk.RGBA();
        initial.parse(settings.get_string('bot-color').startsWith('#') ? settings.get_string('bot-color') : '#8e7dff');
        new Gtk.ColorDialog({title: 'Assistant colour', with_alpha: false}).choose_rgba(customColor.get_root(), initial, null,
            (dialog, result) => {
                try {
                    settings.set_string('bot-color', hexOf(dialog.choose_rgba_finish(result)));
                } catch {
                    // Cancelled: as it was.
                }
            });
    });
    // Each shape's own colours: shown on the shape picked, or on one that has some while a round one is picked.
    const naturalLook = () => {
        const shape = SHAPES[settings.get_string('bot-shape')]?.natural ? settings.get_string('bot-shape') : 'sprout';
        return {shape, palette: paletteFor(NATURAL, 'match', shape)};
    };
    const naturalTile = botTile(26, naturalLook());
    const colors = pickerRow(settings, 'bot-color', 'Colour', [
        [NATURAL, naturalTile.area, 'Natural: each object’s own colours'],
        ...Object.entries(COLORS).map(([color, {label}]) => [color, botTile(26, {shape: 'circle', palette: paletteFor(color)}).area, label]),
    ], {custom: customColor, perLine: 6, least: 4});
    syncCustom();
    group.add(colors);

    const glow = new Adw.ComboRow({title: 'Glow', subtitle: 'The light along the island\'s edge',
        model: Gtk.StringList.new(['Match', 'Classic', 'Custom'])});
    const glowColor = new Gtk.ColorDialogButton({dialog: new Gtk.ColorDialog({title: 'Glow colour', with_alpha: false}),
        valign: Gtk.Align.CENTER});
    glow.add_suffix(glowColor);
    let syncingGlow = false;
    const syncGlow = () => {
        syncingGlow = true;
        const value = settings.get_string('bot-glow');
        glow.selected = value === 'match' ? 0 : value === 'classic' ? 1 : 2;
        glowColor.visible = glow.selected === 2;
        if (value.startsWith('#')) {
            const rgba = new Gdk.RGBA();
            rgba.parse(value);
            glowColor.rgba = rgba;
        }
        syncingGlow = false;
    };
    glow.connect('notify::selected', () => {
        if (syncingGlow)
            return;
        settings.set_string('bot-glow', ['match', 'classic', hexOf(glowColor.rgba)][glow.selected]);
    });
    glowColor.connect('notify::rgba', () => {
        if (!syncingGlow && glow.selected === 2)
            settings.set_string('bot-glow', hexOf(glowColor.rgba));
    });
    group.add(glow);

    // Each change shows at once: the preview morphs, the tiles take the new colour.
    const changed = ['bot-shape', 'bot-color', 'bot-glow'].map(key => settings.connect(`changed::${key}`, () => {
        const look = lookOf(settings);
        bot.palette = look.palette;
        bot.setShape(look.shape);
        for (const [shape, tile] of tiles)
            tile.update(lookOf(settings, shape));
        naturalTile.update(naturalLook());
        syncCustom();
        syncGlow();
    }));
    group.connect('destroy', () => changed.forEach(id => settings.disconnect(id)));
    syncGlow();
    return group;
}

/** The AI agents isled found installed: `{provider, title, subtitle, hooked}` each. */
function agentsFound() {
    let agents = {};
    try {
        const proxy = Gio.DBusProxy.new_for_bus_sync(Gio.BusType.SESSION, Gio.DBusProxyFlags.NONE,
            null, DAEMON, DAEMON_PATH, AGENTS_INTERFACE, null);
        agents = JSON.parse(proxy.get_cached_property('Agents')?.unpack() ?? '{}');
    } catch (e) {
        console.warn(`Isle: could not ask which AI agents are installed: ${e.message}`);
    }
    return [
        {provider: 'claude', title: 'Claude Code', subtitle: 'Allow, deny or always allow, and when it is done'},
        {provider: 'codex', title: 'Codex', subtitle: 'Allow or deny, and when it is done · in Codex, type /hooks once and allow Isle'},
    ].filter(({provider}) => agents[provider]?.found).map(agent => ({...agent, hooked: Boolean(agents[agent.provider].hooked)}));
}

/** A switch bound to a boolean key. */
function switchRow(settings, key, title, subtitle) {
    const row = new Adw.SwitchRow({title, subtitle});
    settings.bind(key, row, 'active', Gio.SettingsBindFlags.DEFAULT);
    return row;
}

/** How dark the Glass look is, Clear to Dark; shown only while the island is glass. */
function glassRow(settings, window) {
    const row = new Adw.ActionRow({title: 'Glass'});
    const scale = new Gtk.Scale({
        adjustment: new Gtk.Adjustment({lower: 0, upper: 100, step_increment: 5, page_increment: 25}),
        draw_value: false, width_request: 150, valign: Gtk.Align.CENTER,
    });
    const ends = new Gtk.Box({spacing: 6, valign: Gtk.Align.CENTER});
    ends.append(new Gtk.Label({label: 'Clear', css_classes: ['dim-label', 'caption']}));
    ends.append(scale);
    ends.append(new Gtk.Label({label: 'Dark', css_classes: ['dim-label', 'caption']}));
    row.add_suffix(ends);
    row.activatable_widget = scale;
    const describe = value => {
        row.subtitle = value <= 0 ? 'Clear glass: what is behind shows through'
            : value >= 100 ? 'Dark frosted glass' : `${value}% darker`;
    };
    let syncing = false;
    scale.connect('value-changed', () => {
        if (syncing)
            return;
        // Stored in steps of 5; the knob stays under the pointer meanwhile.
        const value = Math.round(scale.get_value() / 5) * 5;
        describe(value);
        if (settings.get_int('glass-tint') !== value)
            settings.set_int('glass-tint', value);
    });
    const sync = () => {
        const value = settings.get_int('glass-tint');
        if (Math.round(scale.get_value() / 5) * 5 !== value) {
            syncing = true;
            scale.set_value(value);
            syncing = false;
        }
        describe(value);
        row.visible = settings.get_string('island-theme') === 'glass';
    };
    const changed = ['glass-tint', 'island-theme'].map(key => settings.connect(`changed::${key}`, sync));
    window.connect('close-request', () => {
        changed.forEach(id => settings.disconnect(id));
        return false;
    });
    sync();
    return row;
}

/** The top bar beside the island, from glass to black, on a slider. */
function topBarRow(settings, window) {
    const row = new Adw.ActionRow({title: 'Top bar'});
    const scale = new Gtk.Scale({
        adjustment: new Gtk.Adjustment({lower: 0, upper: 100, step_increment: 5, page_increment: 25}),
        draw_value: false, width_request: 150, valign: Gtk.Align.CENTER,
    });
    scale.add_mark(50, Gtk.PositionType.BOTTOM, null);
    const ends = new Gtk.Box({spacing: 6, valign: Gtk.Align.CENTER});
    ends.append(new Gtk.Label({label: 'Glass', css_classes: ['dim-label', 'caption']}));
    ends.append(scale);
    ends.append(new Gtk.Label({label: 'Black', css_classes: ['dim-label', 'caption']}));
    row.add_suffix(ends);
    row.activatable_widget = scale;
    // Unset, the older Glass or Black choice says (as TopBar.opacity in shell.js).
    const current = () => settings.get_user_value('top-bar-opacity') ? settings.get_int('top-bar-opacity')
        : settings.get_string('top-bar-style') === 'black' ? 100 : 0;
    const describe = value => {
        row.subtitle = value <= 0 ? 'See-through glass' : value >= 100 ? 'The island blends into the bar'
            : `${value}% black`;
    };
    let syncing = false;
    scale.connect('value-changed', () => {
        if (syncing)
            return;
        // Stored in steps of 5; the knob stays under the pointer meanwhile.
        const value = Math.round(scale.get_value() / 5) * 5;
        describe(value);
        settings.set_int('top-bar-opacity', value);
        // Kept in step, for anything that still reads the older choice.
        const style = value >= 100 ? 'black' : 'glass';
        if (settings.get_string('top-bar-style') !== style)
            settings.set_string('top-bar-style', style);
    });
    const sync = () => {
        // Moved only for a change from elsewhere: the step the knob is in already is this one.
        if (Math.round(scale.get_value() / 5) * 5 !== current()) {
            syncing = true;
            scale.set_value(current());
            syncing = false;
        }
        describe(current());
        // Isle's colour only: left to others, the slider has nothing to set.
        row.sensitive = settings.get_boolean('top-bar-color');
    };
    const changed = ['top-bar-opacity', 'top-bar-style', 'top-bar-color'].map(key => settings.connect(`changed::${key}`, sync));
    window.connect('close-request', () => {
        changed.forEach(id => settings.disconnect(id));
        return false;
    });
    sync();
    return row;
}

/** What Isle's clock in the top bar shows, each choice with an example of now in the chosen time format; shown only
 * while that clock is on. */
function barClockShowsRow(settings) {
    const examples = () => {
        const now = GLib.DateTime.new_now_local();
        const twelve = useTwelveHour(settings);
        const time = now.format(!twelve ? '%H:%M' : settings.get_boolean('clock-meridiem') ? '%l:%M %p' : '%l:%M').trim();
        return [['time', 'Time', time], ['day', 'Day and time', `${now.format('%a')} ${time}`],
            ['date', 'Date and time', `${now.format('%a %-d %b')} ${time}`],
            ['date-only', 'Date only', now.format('%a %-d %b')]];
    };
    const row = choiceRow(settings, 'top-bar-clock-shows', 'Top bar clock shows',
        'It hides by itself while the bar is too full',
        examples().map(([value, name, example]) => [value, `${name} · ${example}`]));
    // The examples follow the time format; the choice stays.
    const relabel = () => {
        const selected = row.selected;
        row.model = Gtk.StringList.new(examples().map(([, name, example]) => `${name} · ${example}`));
        row.selected = selected;
    };
    const byClock = () => (row.visible = settings.get_string('top-bar-clock') !== 'off');
    const changed = [settings.connect('changed::top-bar-clock', byClock), settings.connect('changed::clock-format', relabel),
        settings.connect('changed::clock-meridiem', relabel)];
    row.connect('destroy', () => changed.forEach(id => settings.disconnect(id)));
    byClock();
    return row;
}

/** Whether the bar turns black beside a window that reaches it; only for a bar that is not black already. */
function blackBesideWindowsRow(settings, window) {
    const row = switchRow(settings, 'top-bar-black-with-windows', 'Black top bar beside windows',
        'While a window reaches the top bar, maximized or tiled, the bar turns black');
    // Unset, the older Glass or Black choice says (as TopBar.opacity in shell.js).
    const sync = () => {
        const opacity = settings.get_user_value('top-bar-opacity') ? settings.get_int('top-bar-opacity')
            : settings.get_string('top-bar-style') === 'black' ? 100 : 0;
        row.sensitive = opacity < 100 && settings.get_boolean('top-bar-color');
    };
    const changed = ['top-bar-opacity', 'top-bar-style', 'top-bar-color'].map(key => settings.connect(`changed::${key}`, sync));
    window.connect('close-request', () => {
        changed.forEach(id => settings.disconnect(id));
        return false;
    });
    sync();
    return row;
}

/** The open island's pages that can be left out, in tab order, with what goes with each. */
const PAGES = [
    ['music', 'Music', 'audio-x-generic-symbolic', 'The player and lyrics, and the song in the closed island'],
    ['notifications', 'Notifications', 'preferences-system-notifications-symbolic', 'The list to look back at, and its unread dot; alerts show either way'],
    ['focus', 'Timer', 'alarm-symbolic', 'Pomodoro focus sessions and breaks'],
    ['reminders', 'Reminders', 'object-select-symbolic', 'Your to-do list'],
    ['shelf', 'Shelf', 'edit-paste-symbolic', 'Clipboard history (Super+V), the files tray and sharing with a phone'],
    ['calendar', 'Calendar', 'x-office-calendar-symbolic', 'The month, its events and world clocks'],
];

/** The pages a shortcut of their own may open from anywhere, as the controller's SHORTCUT_PAGES, with their names. */
const SHORTCUT_PAGES = [...PAGES.map(([name, title, iconName]) => [name, title, iconName]),
    ['apps', 'Apps', 'view-app-grid-symbolic'], ['devices', 'Devices', 'bluetooth-active-symbolic'],
    ['usage', 'AI Usage', 'power-profile-performance-symbolic']];

/** A shortcut per page, none at first: GNOME's own shortcuts keep their keys (see `shortcutRow`). */
function shortcutsGroup(settings) {
    const group = new Adw.PreferencesGroup({
        title: 'Shortcuts',
        description: 'Open a page from anywhere; the same shortcut closes it. Super+V opens the Shelf’s clipboard or the Calendar: press it on either. In the open island, Ctrl+Tab and Ctrl+1–9 change pages.',
    });
    for (const [name, title, iconName] of SHORTCUT_PAGES) {
        const row = SUPER_V_PAGES[name] ? superVPageRow(settings, name, title) : shortcutRow(settings, `shortcut-${name}`, title, null);
        row.add_prefix(new Gtk.Image({icon_name: iconName}));
        group.add(row);
    }
    return group;
}

/** The pages GNOME's calendar shortcut (Super+V, Super+M) may open, as the `super-v` setting names them. */
const SUPER_V_PAGES = {shelf: 'isle', calendar: 'calendar'};

/** Which of SUPER_V_PAGES Super+V opens now ('gnome', from before, is the calendar), or null when it opens none. */
function superVPage(settings) {
    const setting = settings.get_string('super-v');
    return setting === 'none' ? null : setting === 'isle' ? 'shelf' : 'calendar';
}

/** Whether `accelerator` is GNOME's calendar shortcut, which Isle takes (Super+V, Super+M). */
function isSuperV(accelerator) {
    const gnome = new Gio.Settings({schema_id: 'org.gnome.shell.keybindings'}).get_strv('toggle-message-tray');
    const [keyval, modifiers] = parsedAccelerator(accelerator);
    return gnome.some(other => {
        const [otherKey, otherModifiers] = parsedAccelerator(other);
        return otherKey === keyval && otherModifiers === modifiers;
    });
}

/** Gives `page` (one of SUPER_V_PAGES) `accelerator` ('' for none), one shortcut a page: Super+V taken from the other
 * page, or, given another, Super+V taken off it. Why it wasn't, or null. */
function setPageShortcut(settings, page, accelerator) {
    const key = `shortcut-${page}`;
    if (accelerator && isSuperV(accelerator)) {
        settings.set_strv(key, []);
        settings.set_string('super-v', SUPER_V_PAGES[page]);
        return null;
    }
    const taken = accelerator && shortcutTakenBy(accelerator, settings, key);
    if (taken)
        return `${Gtk.accelerator_get_label(...parsedAccelerator(accelerator))} is already ${taken}`;
    settings.set_strv(key, accelerator ? [accelerator] : []);
    // Another shortcut takes Super+V's place on this page: Super+V opens nothing until given again. Taking its own
    // off leaves Super+V where it is.
    if (accelerator && superVPage(settings) === page)
        settings.set_string('super-v', 'none');
    return null;
}

/** The Shelf's or the Calendar's shortcut, one shortcut a page: Super+V shows on the page it opens. Given another,
 * that page lets Super+V go to the other one (Clipboard, or Calendar); given Super+V, it takes it from the other. The
 * Clipboard page's Super+V choice is the same setting. */
function superVPageRow(settings, name, title) {
    const key = `shortcut-${name}`;
    const row = new Adw.ActionRow({title, activatable: true});
    const shown = new Gtk.ShortcutLabel({disabled_text: 'Off', valign: Gtk.Align.CENTER});
    // Takes off what it shows: its own shortcut, or else Super+V (which then opens nothing, until given again).
    const remove = removeButton(() => {
        if (settings.get_strv(key).length)
            setPageShortcut(settings, name, '');
        else
            settings.set_string('super-v', 'none');
    });
    const sync = () => {
        const own = settings.get_strv(key)[0] ?? '';
        const superV = superVPage(settings) === name;
        shown.accelerator = own || (superV ? '<Super>v' : '');
        remove.visible = Boolean(own) || superV;
        // Both set (each page given its own): Super+V still opens one of them, said here.
        row.subtitle = own && superV ? 'Super+V opens it too' : '';
    };
    const changed = ['super-v', key].map(changedKey => settings.connect(`changed::${changedKey}`, sync));
    row.connect('destroy', () => changed.forEach(id => settings.disconnect(id)));
    sync();
    row.add_suffix(shown);
    row.add_suffix(remove);
    row.connect('activated', () => recordShortcut(row.get_root(), accelerator => {
        const problem = setPageShortcut(settings, name, accelerator);
        if (problem)
            row.get_root()?.add_toast?.(new Adw.Toast({title: problem}));
    }, {superV: true}));
    return row;
}

/** A switch per page, in tab order, with arrows to move each tab; the last one on can't be turned off, so the island
 * always has a page. */
function pagesGroup(settings, window) {
    const group = new Adw.PreferencesGroup({title: 'Open island tabs',
        description: 'Hover over an icon to see its name; click to open it. Scroll or swipe over the header to switch pages. Use the arrows to reorder tabs and the switches to hide ones you don’t use.'});
    const rows = PAGES.map(([name, title, iconName, subtitle]) => {
        const row = new Adw.SwitchRow({title, subtitle});
        row.add_prefix(new Gtk.Image({icon_name: iconName}));
        row.connect('notify::active', () => {
            const hidden = settings.get_strv('hidden-pages').filter(other => other !== name);
            if (!row.active)
                hidden.push(name);
            if (hidden.join() !== settings.get_strv('hidden-pages').join())
                settings.set_strv('hidden-pages', hidden);
        });
        return [name, row];
    });
    // The Apps, Devices, Top bar and Usage pages' own switches, here too, so every tab is in one place.
    const apps = switchRow(settings, 'app-usage', 'Apps', 'Time spent in each app, kept on this computer for 30 days');
    apps.add_prefix(new Gtk.Image({icon_name: 'view-app-grid-symbolic'}));
    const devices = switchRow(settings, 'devices-page', 'Devices',
        'Connected Bluetooth devices and their battery; its tab shows while one is connected');
    devices.add_prefix(new Gtk.Image({icon_name: 'bluetooth-active-symbolic'}));
    const bar = switchRow(settings, 'bar-in-island', 'Top bar',
        'The top bar’s items, held in the island; its tab shows while there is one');
    bar.add_prefix(new Gtk.Image({icon_name: 'preferences-desktop-display-symbolic'}));
    // No switch of its own: Quick Settings moves in with the Top bar's, unless it is one of the items kept in the bar.
    const quick = new Adw.ActionRow({title: 'Quick Settings',
        subtitle: 'GNOME’s own Quick Settings, held in the island; follows the Top bar switch'});
    quick.add_prefix(new Gtk.Image({icon_name: 'preferences-system-symbolic'}));
    const usage = switchRow(settings, 'usage-enabled', 'AI Usage', 'Your AI plans’ limits, and warnings as one nears its end');
    usage.add_prefix(new Gtk.Image({icon_name: 'power-profile-performance-symbolic'}));
    // Only its switch goes grey: its tab can still be moved meanwhile.
    if (!usageProviders(settings).length) {
        lockSwitch(usage, true);
        usage.subtitle = 'Sign in to Claude Code, Codex or Grok to see your plan';
    }
    // Not a page but the ✦ beside the tabs: turning it off is how to use Isle without any AI.
    const assistant = switchRow(settings, 'voice-assistant', 'AI Assistant', 'The ✦ in the open island and its shortcut');
    assistant.add_prefix(new Gtk.Image({icon_name: 'audio-input-microphone-symbolic'}));

    // Every page's row by name, each with arrows to move its tab; laid out in the tabs' order, the assistant last.
    const byName = new Map([...rows, ['apps', apps], ['devices', devices], ['quick', quick], ['usage', usage]]);
    const order = () => pageOrder(settings.get_strv('page-order'));
    const arrows = new Map();
    for (const [name, row] of byName) {
        const move = (step, iconName, tooltip) => {
            const button = new Gtk.Button({icon_name: iconName, css_classes: ['flat', 'circular'], tooltip_text: tooltip,
                valign: Gtk.Align.CENTER});
            button.connect('clicked', () => settings.set_strv('page-order', storedOrder(movePage(order(), name, step))));
            row.add_suffix(button);
            return button;
        };
        const earlier = move(-1, 'go-up-symbolic', 'Move up: the tab goes left');
        const later = move(1, 'go-down-symbolic', 'Move down: the tab goes right');
        // The arrows before its switch, which stays last, as in every other row.
        const toggle = row.activatable_widget;
        const box = toggle?.get_parent();
        if (box && box.get_last_child() !== toggle)
            toggle.insert_after(box, box.get_last_child());
        arrows.set(name, {earlier, later});
    }
    const reset = new Gtk.Button({label: 'Reset Order', css_classes: ['flat'], valign: Gtk.Align.CENTER,
        tooltip_text: 'Put the tabs back in Isle’s own order'});
    reset.connect('clicked', () => settings.reset('page-order'));
    group.header_suffix = reset;
    const laidOut = [];
    const layOut = () => {
        const wanted = [...order().map(name => byName.get(name)), assistant];
        if (wanted.every((row, at) => laidOut[at] === row))
            return;
        laidOut.forEach(row => group.remove(row));
        wanted.forEach(row => group.add(row));
        laidOut.splice(0, laidOut.length, ...wanted);
    };
    const syncOrder = () => {
        const current = order();
        current.forEach((name, at) => {
            const {earlier, later} = arrows.get(name);
            earlier.sensitive = at > 0;
            later.sensitive = at < current.length - 1;
        });
        reset.visible = settings.get_strv('page-order').length > 0;
        layOut();
    };
    syncOrder();
    const orderChanged = settings.connect('changed::page-order', syncOrder);
    const sync = () => {
        const hidden = settings.get_strv('hidden-pages');
        const shown = rows.filter(([name]) => !hidden.includes(name));
        for (const [name, row] of rows) {
            row.active = !hidden.includes(name);
            const last = shown.length === 1 && row.active;
            lockSwitch(row, last);
            row.subtitle = last ? 'The island keeps at least one page' : PAGES.find(([page]) => page === name)[3];
        }
    };
    const changed = settings.connect('changed::hidden-pages', sync);
    window.connect('close-request', () => {
        settings.disconnect(changed);
        settings.disconnect(orderChanged);
        return false;
    });
    sync();
    return group;
}

/** A row per item of `items` (`[name, title, icon]`), with arrows to move it and Reset Order, for the list kept in
 * `key` (names, empty for the order of `defaults`). Top here is left in the island. */
function itemOrderGroup(settings, window, {key, defaults, title, description, items}) {
    const group = new Adw.PreferencesGroup({title, description});
    const order = () => pageOrder(settings.get_strv(key), defaults);
    const rows = new Map();
    for (const [name, rowTitle, iconName] of items) {
        const row = new Adw.ActionRow({title: rowTitle});
        row.add_prefix(new Gtk.Image({icon_name: iconName}));
        const move = (step, arrow, tooltip) => {
            const button = new Gtk.Button({icon_name: arrow, css_classes: ['flat', 'circular'], tooltip_text: tooltip,
                valign: Gtk.Align.CENTER});
            button.connect('clicked', () => settings.set_strv(key, storedOrder(movePage(order(), name, step), defaults)));
            row.add_suffix(button);
            return button;
        };
        rows.set(name, {row, earlier: move(-1, 'go-up-symbolic', 'Move up: it goes left'),
            later: move(1, 'go-down-symbolic', 'Move down: it goes right')});
    }
    const reset = new Gtk.Button({label: 'Reset Order', css_classes: ['flat'], valign: Gtk.Align.CENTER,
        tooltip_text: 'Put the items back in Isle’s own order'});
    reset.connect('clicked', () => settings.reset(key));
    group.header_suffix = reset;
    const laidOut = [];
    const sync = () => {
        const current = order();
        current.forEach((name, at) => {
            rows.get(name).earlier.sensitive = at > 0;
            rows.get(name).later.sensitive = at < current.length - 1;
        });
        reset.visible = settings.get_strv(key).length > 0;
        const wanted = current.map(name => rows.get(name).row);
        if (wanted.every((row, at) => laidOut[at] === row))
            return;
        laidOut.forEach(row => group.remove(row));
        wanted.forEach(row => group.add(row));
        laidOut.splice(0, laidOut.length, ...wanted);
    };
    sync();
    const changed = settings.connect(`changed::${key}`, sync);
    window.connect('close-request', () => {
        settings.disconnect(changed);
        return false;
    });
    return group;
}

/** Up and down arrow buttons added to `row`, which call `move(step)`; returns them to be made insensitive at the ends. */
function arrowButtons(row, move) {
    const arrow = (icon, step, tooltip) => {
        const button = new Gtk.Button({icon_name: icon, css_classes: ['flat', 'circular'], tooltip_text: tooltip,
            valign: Gtk.Align.CENTER});
        button.connect('clicked', () => move(step));
        row.add_suffix(button);
        return button;
    };
    return {earlier: arrow('go-up-symbolic', -1, 'Move up: it goes earlier'),
        later: arrow('go-down-symbolic', 1, 'Move down: it goes later')};
}

/** The Quick Settings tiles, a row each with arrows, in the order of `quick-tile-order`. The shell is out of reach
 * here: the extension lists the tiles in `quick-tiles`, in GNOME's order, while the island's Quick Settings tab is
 * on. Top here is first there; across the grid left to right, then down. */
function tilesGroup(settings, window) {
    const group = new Adw.PreferencesGroup({title: 'Quick Settings tiles',
        description: 'The tiles of the Quick Settings page, first to last. The sliders keep their order.'});
    const reset = new Gtk.Button({label: 'Reset Order', css_classes: ['flat'], valign: Gtk.Align.CENTER,
        tooltip_text: 'Put the tiles back in GNOME’s order'});
    reset.connect('clicked', () => settings.reset('quick-tile-order'));
    group.header_suffix = reset;
    const empty = new Adw.ActionRow({title: 'Open the island’s Quick Settings tab once to list the tiles'});
    empty.sensitive = false;

    let rows = [];
    const list = () => {
        rows.forEach(row => group.remove(row));
        const found = settings.get_strv('quick-tiles').map(decodeItem);
        const order = orderedFirst(found.map(({id}) => id), settings.get_strv('quick-tile-order'));
        reset.visible = settings.get_strv('quick-tile-order').length > 0;
        rows = order.map((id, at) => {
            const row = new Adw.ActionRow({title: found.find(tile => tile.id === id).name});
            const {earlier, later} = arrowButtons(row, step => settings.set_strv('quick-tile-order',
                storedOrder(movePage(order, id, step), found.map(tile => tile.id))));
            earlier.sensitive = at > 0;
            later.sensitive = at < order.length - 1;
            group.add(row);
            return row;
        });
        if (!rows.length) {
            group.add(empty);
            rows = [empty];
        }
    };
    list();
    const ids = ['quick-tiles', 'quick-tile-order'].map(key => settings.connect(`changed::${key}`, list));
    window.connect('close-request', () => {
        ids.forEach(id => settings.disconnect(id));
        return false;
    });
    return group;
}

/** The plans found, in the Usage page's order, with arrows to move each; top here shows first there. */
function usageOrderGroup(settings, window, found) {
    const group = new Adw.PreferencesGroup({title: 'Order',
        description: 'Which plan comes first on the Usage page.'});
    const ids = found.map(({key}) => key.replace('usage-', ''));
    const order = () => pageOrder(settings.get_strv('usage-order'), PROVIDER_ORDER);
    const rows = new Map();
    for (const {key, title} of found) {
        const id = key.replace('usage-', '');
        const row = new Adw.ActionRow({title});
        const move = (step, iconName, tooltip) => {
            const button = new Gtk.Button({icon_name: iconName, css_classes: ['flat', 'circular'], tooltip_text: tooltip,
                valign: Gtk.Align.CENTER});
            button.connect('clicked', () => {
                // Among the plans listed here; one not signed in now keeps its place.
                settings.set_strv('usage-order', storedOrder(moveAmong(order(), ids, id, step), PROVIDER_ORDER));
            });
            row.add_suffix(button);
            return button;
        };
        rows.set(id, {row, earlier: move(-1, 'go-up-symbolic', 'Move up'), later: move(1, 'go-down-symbolic', 'Move down')});
    }
    const reset = new Gtk.Button({label: 'Reset Order', css_classes: ['flat'], valign: Gtk.Align.CENTER,
        tooltip_text: 'Put the plans back in Isle’s own order'});
    reset.connect('clicked', () => settings.reset('usage-order'));
    group.header_suffix = reset;
    const laidOut = [];
    const sync = () => {
        const shown = order().filter(id => rows.has(id));
        shown.forEach((id, at) => {
            rows.get(id).earlier.sensitive = at > 0;
            rows.get(id).later.sensitive = at < shown.length - 1;
        });
        reset.visible = settings.get_strv('usage-order').length > 0;
        const wanted = shown.map(id => rows.get(id).row);
        if (wanted.every((row, at) => laidOut[at] === row))
            return;
        laidOut.forEach(row => group.remove(row));
        wanted.forEach(row => group.add(row));
        laidOut.splice(0, laidOut.length, ...wanted);
    };
    sync();
    const changed = settings.connect('changed::usage-order', sync);
    window.connect('close-request', () => {
        settings.disconnect(changed);
        return false;
    });
    return group;
}

/** Greys out `row`'s switch alone (`locked`), so it can't be turned, its arrows still working. */
function lockSwitch(row, locked) {
    row.activatable_widget.sensitive = !locked;
    row.activatable = !locked;
}

/** What the Apps page keeps, and a way to forget it; its switch is with the other pages. */
function appUsageGroup(settings, window) {
    const group = new Adw.PreferencesGroup({
        title: 'Apps',
        description: 'With the Apps page on, the app in front is timed. Five minutes without input pause it, unless a video keeps the screen awake.',
    });
    const clear = new Adw.ActionRow({title: 'Clear app usage', subtitle: 'Forget every day recorded so far'});
    const button = new Gtk.Button({label: 'Clear…', valign: Gtk.Align.CENTER});
    button.connect('clicked', () => confirm(window, {
        heading: 'Clear app usage?',
        body: 'Every app’s time recorded so far is removed. This cannot be undone.',
        action: 'Clear',
    }, () => settings.set_boolean('app-usage-clear', true)));
    clear.add_suffix(button);
    group.add(clear);
    return group;
}

/** The top bar's items in the island: the switch, and a row per item the bar has, to keep it in the bar. The shell's
 * status area is out of reach here: the extension lists the items in `bar-in-island-items` as they come and go. */
function barGroup(settings, window) {
    const group = new Adw.PreferencesGroup({title: 'Top bar in the island',
        description: 'Hold the bar’s items in the island, and pick the ones that stay in the bar.'});
    const master = switchRow(settings, 'bar-in-island', 'Move the top bar into the island',
        'The items on the bar’s right and centre (extensions’ indicators, tray icons, Quick Settings) go to the Tray item of a corner island, and back where they were when this is off');
    group.add(master);

    // Tray icons are another extension's: with none enabled the tray has no icons to hold, which would look like a fault.
    const source = Gio.SettingsSchemaSource.get_default();
    const shell = source?.lookup('org.gnome.shell', true) ? new Gio.Settings({schema_id: 'org.gnome.shell'}) : null;
    const enabled = shell?.get_strv('enabled-extensions') ?? [];
    group.description = hasTrayExtension(enabled) ? group.description :
        'Tray icons need an AppIndicator or StatusNotifier extension, such as AppIndicator and KStatusNotifierItem Support; none is enabled.';

    const reset = new Gtk.Button({label: 'Reset Order', css_classes: ['flat'], valign: Gtk.Align.CENTER,
        tooltip_text: 'Put the items back in the bar’s own order'});
    reset.connect('clicked', () => settings.reset('bar-item-order'));
    group.header_suffix = reset;

    let rows = [];
    const list = () => {
        rows.forEach(row => group.remove(row));
        const found = settings.get_strv('bar-in-island-items').map(decodeItem);
        const order = orderedFirst(found.map(({id}) => id), settings.get_strv('bar-item-order'));
        reset.visible = settings.get_strv('bar-item-order').length > 0;
        rows = order.map((id, at) => {
            const {name} = found.find(item => item.id === id);
            const row = new Adw.SwitchRow({title: name, subtitle: 'Keep in the top bar'});
            const {earlier, later} = arrowButtons(row, step => settings.set_strv('bar-item-order',
                storedOrder(movePage(order, id, step), found.map(item => item.id))));
            earlier.sensitive = at > 0;
            later.sensitive = at < order.length - 1;
            row.active = settings.get_strv('bar-in-island-keep').includes(id);
            row.connect('notify::active', () => {
                const keep = settings.get_strv('bar-in-island-keep').filter(other => other !== id);
                if (row.active)
                    keep.push(id);
                if (keep.join() !== settings.get_strv('bar-in-island-keep').join())
                    settings.set_strv('bar-in-island-keep', keep);
            });
            group.add(row);
            return row;
        });
    };
    const sensitive = () => rows.forEach(row => (row.sensitive = settings.get_boolean('bar-in-island')));
    list();
    sensitive();
    const ids = [
        settings.connect('changed::bar-in-island-items', () => {
            list();
            sensitive();
        }),
        settings.connect('changed::bar-item-order', () => {
            list();
            sensitive();
        }),
        settings.connect('changed::bar-in-island', sensitive),
    ];
    window.connect('close-request', () => {
        ids.forEach(id => settings.disconnect(id));
        return false;
    });
    return group;
}

const CONTAINER_TITLES = {left: 'Left corner', centre: 'Centre', right: 'Right corner'};
const ITEM_TITLES = {vitals: 'Vitals', clock: 'Clock', privacy: 'Privacy dots', tray: 'Tray'};
const ITEM_SUBTITLES = {
    vitals: 'Processor, memory and the like, from the Vitals extension',
    clock: 'The time on the closed island',
    privacy: 'Dots when the camera, microphone or screen sharing is in use',
    tray: 'The top bar’s indicators and tray icons, when the top bar is moved into the island',
};

/** The switch of each closed-island item, with the setting keys it reads and writes. */
const ITEM_SWITCHES = {
    vitals: {keys: ['vitals-in-pill'], get: s => s.get_string('vitals-in-pill') !== 'off',
        set: (s, on) => s.set_string('vitals-in-pill', on ? 'limit' : 'off')},
    clock: {keys: ['island-clock'], get: s => s.get_boolean('island-clock'), set: (s, on) => s.set_boolean('island-clock', on)},
    privacy: {keys: ['privacy-indicators'], get: s => s.get_boolean('privacy-indicators'),
        set: (s, on) => s.set_boolean('privacy-indicators', on)},
};

/** One group per container of the closed island (left, centre, right), a row per item with its switch, arrows and the
 * container it is in; the side containers also pick their side. Reset Order puts the layout and the sides back. */
function barContainersGroups(settings, window) {
    const readLayout = () => resolveLayout(decodeLayout(settings.get_strv('container-item-layout')));
    const readSides = () => resolveSides(settings.get_string('container-sides'));
    const groups = new Map(CONTAINERS.map(name => [name, new Adw.PreferencesGroup({title: CONTAINER_TITLES[name],
        description: name === 'centre' ? 'The main island, at the middle of the top of the screen. Items here sit beside it.'
            : `The closed island at the top ${name} of the screen. Pick what it holds, its order and its side.`})]));

    // Not an item of the layout: where GNOME's Quick Settings is held, a tab of the island or an item of a corner island.
    groups.get('centre').add(choiceRow(settings, 'quick-settings-placement', 'Quick Settings placement',
        'Where Quick Settings opens: a tab of the centre island, or a corner island that opens like GNOME’s own panel', [
            ['centre', 'Centre island tab'],
            ['left', 'Left corner'],
            ['right', 'Right corner'],
        ]));

    const reset = new Gtk.Button({label: 'Reset Order', css_classes: ['flat'], valign: Gtk.Align.CENTER,
        tooltip_text: 'Put the items and the sides back where Isle has them'});
    reset.connect('clicked', () => {
        settings.reset('container-item-layout');
        settings.reset('container-sides');
    });
    groups.get('left').header_suffix = reset;

    const targets = [['left', 'Left corner'], ['centre', 'Centre'], ['right', 'Right corner']];
    let rows = [];
    const list = () => {
        rows.forEach(([name, row]) => groups.get(name).remove(row));
        rows = [];
        const layout = readLayout();
        const sides = readSides();
        reset.visible = encodeLayout(layout).join() !== encodeLayout(DEFAULT_LAYOUT).join()
            || sides.left !== 'left' || sides.right !== 'right';
        const add = (name, row) => {
            groups.get(name).add(row);
            rows.push([name, row]);
        };
        for (const name of ['left', 'right']) {
            const row = new Adw.ComboRow({title: 'Side of the screen', subtitle: 'Which side of the main island this corner island sits on',
                model: Gtk.StringList.new(['Left', 'Right'])});
            row.selected = sides[name] === 'right' ? 1 : 0;
            row.connect('notify::selected', () => {
                const next = assignSide(readSides(), name, row.selected === 1 ? 'right' : 'left');
                const text = `left:${next.left},right:${next.right}`;
                if (text !== settings.get_string('container-sides'))
                    settings.set_string('container-sides', text);
            });
            add(name, row);
        }
        for (const name of CONTAINERS) {
            layout[name].forEach((id, at) => {
                const control = ITEM_SWITCHES[id];
                const row = control ? new Adw.SwitchRow({title: ITEM_TITLES[id] ?? id, subtitle: ITEM_SUBTITLES[id] ?? ''})
                    : new Adw.ActionRow({title: ITEM_TITLES[id] ?? id, subtitle: ITEM_SUBTITLES[id] ?? ''});
                if (control) {
                    row.active = control.get(settings);
                    row.connect('notify::active', () => {
                        if (row.active !== control.get(settings))
                            control.set(settings, row.active);
                    });
                }
                const picker = new Gtk.DropDown({model: Gtk.StringList.new(targets.map(([, label]) => label)),
                    selected: CONTAINERS.indexOf(name), valign: Gtk.Align.CENTER, tooltip_text: 'Move to another island'});
                picker.connect('notify::selected', () => {
                    const target = CONTAINERS[picker.selected];
                    if (target === name)
                        return;
                    settings.set_strv('container-item-layout', encodeLayout(moveToContainer(readLayout(), id, target)));
                });
                row.add_suffix(picker);
                const {earlier, later} = arrowButtons(row, step => {
                    const current = readLayout();
                    settings.set_strv('container-item-layout',
                        encodeLayout({...current, [name]: moveWithin(current[name], id, step)}));
                });
                const enabled = arrowEnabled(at, layout[name].length);
                earlier.sensitive = enabled.earlier;
                later.sensitive = enabled.later;
                add(name, row);
            });
        }
    };
    list();
    const ids = ['container-item-layout', 'container-sides', ...Object.values(ITEM_SWITCHES).flatMap(({keys}) => keys)]
        .map(key => settings.connect(`changed::${key}`, list));
    window.connect('close-request', () => {
        ids.forEach(id => settings.disconnect(id));
        return false;
    });
    return [...groups.values()];
}

/** Vitals' values on the closed island: shown only while the Vitals extension is in the bar (its item is among the
 * bar's items the extension lists, or it is enabled). The shell's status area is out of reach here. */
function vitalsGroup(settings, window) {
    const group = new Adw.PreferencesGroup({
        title: 'Vitals',
        description: 'When the Vitals item shows its readings on a closed island. Click them to open the readings.',
    });
    group.add(choiceRow(settings, 'vitals-in-pill', 'Show on the closed island',
        '“Over a limit” shows a value only while it is high, in red', [
            ['limit', 'Over a limit'],
            ['always', 'Always'],
            ['off', 'Never'],
        ]));
    const limits = new Adw.ExpanderRow({title: 'Limits', subtitle: 'When a reading counts as high'});
    limits.add_row(spinRow(settings, 'vitals-limit-percent', 'Limit for percentages (%)',
        'Processor, memory, storage and the like; clears 5 points under it', 1, 100));
    limits.add_row(spinRow(settings, 'vitals-limit-temp', 'Limit for temperatures (°C)',
        'Also used when Vitals shows Fahrenheit; clears 3 degrees under it', 30, 120));
    group.add(limits);
    const source = Gio.SettingsSchemaSource.get_default();
    const shell = source?.lookup('org.gnome.shell', true) ? new Gio.Settings({schema_id: 'org.gnome.shell'}) : null;
    const show = () => {
        const ids = settings.get_strv('bar-in-island-items').map(item => decodeItem(item).id);
        group.visible = hasVitals(ids, shell?.get_strv('enabled-extensions') ?? []);
    };
    show();
    const id = settings.connect('changed::bar-in-island-items', show);
    window.connect('close-request', () => {
        settings.disconnect(id);
        return false;
    });
    return group;
}

/** GNOME's World Clocks: the cities, each with its time and a remove button, and a search to add one. */
function worldClocksGroup(settings, window) {
    const shell = WorldClocks.shellSettings();
    const group = new Adw.PreferencesGroup({
        title: 'World Clocks',
        description: 'The time in other cities on the Calendar page. The same list as GNOME’s calendar menu and Clocks app.',
    });
    const show = switchRow(settings, 'world-clocks', 'Show world clocks', 'Under the day’s events; click them for more');
    group.add(show);
    if (!shell) {
        show.sensitive = false;
        show.subtitle = 'GNOME’s world clocks are not available here';
        return group;
    }
    // ButtonRow since libadwaita 1.6 (GNOME 47).
    const add = Adw.ButtonRow ? new Adw.ButtonRow({title: 'Add a City…', start_icon_name: 'list-add-symbolic'})
        : new Adw.ActionRow({title: 'Add a City…', activatable: true});
    if (!Adw.ButtonRow)
        add.add_prefix(new Gtk.Image({icon_name: 'list-add-symbolic'}));
    add.connect('activated', () => chooseCity(group.get_root(), location => {
        const cities = WorldClocks.readCities(shell).map(city => city.location);
        if (!cities.some(other => other.equal(location)))
            WorldClocks.writeCities(shell, [...cities, location]);
    }));
    let rows = [];
    /** Each row's time and day, written again each minute while Settings is open. */
    let ticks = [];
    const refresh = () => {
        rows.forEach(row => group.remove(row));
        const cities = WorldClocks.readCities(shell);
        ticks = [];
        rows = cities.map(({location, name, timezone}) => {
            const country = location.get_country_name?.() ?? '';
            const row = new Adw.ActionRow({title: name});
            const time = new Gtk.Label({css_classes: ['numeric', 'dim-label'], valign: Gtk.Align.CENTER});
            row.add_suffix(time);
            const tick = () => {
                const now = GLib.DateTime.new_now_local();
                const when = [WorldClocks.dayText(timezone, now), WorldClocks.offsetText(timezone, now) || 'Same time as here']
                    .filter(Boolean).join(' · ');
                row.subtitle = [country, when].filter(Boolean).join(' · ');
                time.label = now.to_timezone(timezone).format(useTwelveHour(settings) ? '%l:%M %p' : '%H:%M').trim();
            };
            tick();
            ticks.push(tick);
            const remove = new Gtk.Button({icon_name: 'list-remove-symbolic', valign: Gtk.Align.CENTER, css_classes: ['flat'],
                tooltip_text: 'Remove this city'});
            remove.connect('clicked', () => WorldClocks.writeCities(shell,
                WorldClocks.readCities(shell).map(city => city.location).filter(other => !other.equal(location))));
            row.add_suffix(remove);
            settings.bind('world-clocks', row, 'sensitive', Gio.SettingsBindFlags.GET);
            return row;
        });
        group.remove(add);
        rows.forEach(row => group.add(row));
        group.add(add);
    };
    group.add(add);
    settings.bind('world-clocks', add, 'sensitive', Gio.SettingsBindFlags.GET);
    const changed = shell.connect('changed::locations', refresh);
    // Isle's 12/24-hour setting changed: the times again now, not at the next minute.
    const clockChanged = settings.connect('changed::clock-format', () => ticks.forEach(tick => tick()));
    // At each minute's turn by the clock, so a suspend or a changed clock is caught up at the next.
    let timer = 0;
    const next = () => {
        timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, (60 - GLib.DateTime.new_now_local().get_second()) * 1000 + 50, () => {
            ticks.forEach(tick => tick());
            next();
            return GLib.SOURCE_REMOVE;
        });
    };
    next();
    window.connect('close-request', () => {
        shell.disconnect(changed);
        settings.disconnect(clockChanged);
        GLib.Source.remove(timer);
        return false;
    });
    refresh();
    return group;
}

/** Show AM/PM, there only while the clock is 12-hour: Isle's choice, or GNOME's with As GNOME. */
function meridiemRow(settings) {
    const row = switchRow(settings, 'clock-meridiem', 'Show AM/PM', 'Beside the 12-hour clock in the island and the top bar');
    const gnome = new Gio.Settings({schema_id: 'org.gnome.desktop.interface'});
    const sync = () => (row.visible = useTwelveHour(settings, gnome));
    const changed = [[settings, settings.connect('changed::clock-format', sync)], [gnome, gnome.connect('changed::clock-format', sync)]];
    row.connect('destroy', () => changed.forEach(([source, id]) => source.disconnect(id)));
    sync();
    return row;
}

/** Whether times show with a 12-hour clock: as Isle's Clock setting says, else as GNOME's clock. */
function useTwelveHour(settings, gnome = null) {
    const format = settings.get_string('clock-format');
    if (format !== 'system')
        return format === '12h';
    return (gnome ?? new Gio.Settings({schema_id: 'org.gnome.desktop.interface'})).get_string('clock-format') === '12h';
}

/** A dialog to search GNOME's list of cities; `onPick` gets the one chosen. */
function chooseCity(window, onPick) {
    const cities = WorldClocks.allCities();
    const dialog = new Adw.Dialog({title: 'Add a City', content_width: 420, content_height: 480});
    const view = new Adw.ToolbarView();
    view.add_top_bar(new Adw.HeaderBar());
    const box = new Gtk.Box({orientation: Gtk.Orientation.VERTICAL, spacing: 12, margin_start: 12, margin_end: 12, margin_bottom: 12});
    const search = new Gtk.SearchEntry({placeholder_text: 'Search for a city'});
    box.append(search);
    const list = new Gtk.ListBox({css_classes: ['boxed-list'], selection_mode: Gtk.SelectionMode.NONE, valign: Gtk.Align.START});
    const scroller = new Gtk.ScrolledWindow({child: list, vexpand: true, hscrollbar_policy: Gtk.PolicyType.NEVER});
    box.append(scroller);
    const empty = new Adw.StatusPage({icon_name: 'find-location-symbolic', title: 'Search for a City',
        description: 'Type a city’s name, like Tokyo or New York', vexpand: true});
    box.append(empty);
    view.set_content(box);
    dialog.set_child(view);
    const fill = () => {
        list.remove_all();
        const query = search.text.trim().toLowerCase();
        // Names starting with what was typed first: "par" finds Paris before Parramatta's suburbs.
        const starts = city => city.name.toLowerCase().startsWith(query);
        const found = query ? cities.filter(city => city.search.includes(query))
            .sort((a, b) => starts(b) - starts(a)).slice(0, 40) : [];
        for (const city of found) {
            const row = new Adw.ActionRow({title: city.name, subtitle: city.place, activatable: true});
            row.connect('activated', () => {
                onPick(city.location);
                dialog.close();
            });
            list.append(row);
        }
        scroller.visible = found.length > 0;
        empty.visible = found.length === 0;
        empty.title = query ? 'No City Found' : 'Search for a City';
        empty.description = query ? 'Try another spelling, or a bigger city nearby' : 'Type a city’s name, like Tokyo or New York';
    };
    search.connect('search-changed', fill);
    fill();
    dialog.present(window);
}

/** The AI CLIs the voice assistant can ask, in the order "Automatic" tries them, signed-in ones first (as isled does). */
const AI_PROVIDERS = [
    {id: 'claude', name: 'Claude Code', planName: 'Claude', command: 'claude', modelKey: 'voice-claude-model',
        about: 'what Claude answers with'},
    {id: 'codex', name: 'Codex (ChatGPT)', planName: 'ChatGPT', command: 'codex', modelKey: 'voice-codex-model',
        about: 'what ChatGPT answers with, quickly'},
    {id: 'grok', name: 'Grok', planName: 'Grok', command: 'grok', modelKey: 'voice-grok-model',
        about: 'what Grok answers with, quickly'},
    // Its plan is named whole ("OpenCode Go", "Free models"); its list: recent, free and plan models.
    {id: 'opencode', name: 'opencode', planName: '', command: 'opencode', modelKey: 'voice-opencode-model',
        about: 'your recent opencode models, your providers’, the free ones and your plan’s', noPlan: true},
    // Pi (#64) has no plan of its own: the models of the providers signed in to in Pi, or with an API key.
    {id: 'pi', name: 'Pi', planName: '', command: 'pi', modelKey: 'voice-pi-model',
        about: 'the models of the providers you signed in to in Pi', noPlan: true},
    {id: 'agy', name: 'Antigravity', planName: 'Antigravity', command: 'agy', modelKey: 'voice-agy-model',
        about: 'what Antigravity answers with'},
];

/** isled's `Models`: per AI `{plan, default, default_name, models: [{id, name}]}`, followed while Settings is open. */
class ModelCatalog {
    /** Reads the property now and follows its changes. */
    constructor(settings) {
        this._settings = settings;
        this._models = {};
        this._callbacks = [];
        this._subscription = Gio.DBus.session.signal_subscribe(DAEMON, 'org.freedesktop.DBus.Properties',
            'PropertiesChanged', DAEMON_PATH, ASSISTANT_INTERFACE, Gio.DBusSignalFlags.NONE,
            (_conn, _sender, _path, _iface, _signal, params) => {
                const models = params.deepUnpack()[1].Models?.deepUnpack();
                if (models !== undefined)
                    this._set(models);
            });
        Gio.DBus.session.call(DAEMON, DAEMON_PATH, 'org.freedesktop.DBus.Properties', 'Get',
            new GLib.Variant('(ss)', [ASSISTANT_INTERFACE, 'Models']), null, Gio.DBusCallFlags.NONE, -1, null,
            (conn, result) => {
                try {
                    this._set(conn.call_finish(result).deepUnpack()[0].deepUnpack());
                } catch {
                    // An isled from before 1.4 (or none): Settings offers only each AI's own default.
                    this._set('{}');
                }
            });
        // The plan may have changed since: isled asks again, and the list follows. With the assistant
        // off Isle asks no AI, so only once it is turned on.
        this._assistantChanged = settings.connect('changed::voice-assistant', () => this._refresh());
        this._refresh();
    }

    /** Has isled ask each AI again, only with the assistant on. */
    _refresh() {
        if (this._settings.get_boolean('voice-assistant')) {
            Gio.DBus.session.call(DAEMON, DAEMON_PATH, ASSISTANT_INTERFACE, 'RefreshModels', null, null,
                Gio.DBusCallFlags.NONE, -1, null, null);
        }
    }

    /** Whether isled answered (or isn't there to): no more waiting for it. */
    get loaded() {
        return this._loaded ?? false;
    }

    /** Bad JSON counts as nothing known. */
    _set(json) {
        this._loaded = true;
        try {
            this._models = JSON.parse(json) ?? {};
        } catch {
            this._models = {};
        }
        this._callbacks.forEach(callback => callback());
    }

    /** AI `id`'s entry, or null. */
    of(id) {
        return this._models[id] ?? null;
    }

    /** Called on every change; no disconnect, `destroy` drops them all. */
    connect(callback) {
        this._callbacks.push(callback);
    }

    /** Must run when the window closes, or the D-Bus handler keeps it alive. */
    destroy() {
        Gio.DBus.session.signal_unsubscribe(this._subscription);
        this._settings.disconnect(this._assistantChanged);
        this._callbacks = [];
    }
}

/** Where Claude Code keeps its settings and sign-in: `$CLAUDE_CONFIG_DIR`, else ~/.claude. */
function claudeConfigDir() {
    return GLib.getenv('CLAUDE_CONFIG_DIR') || GLib.build_filenamev([GLib.get_home_dir(), '.claude']);
}

/** The user's own Codex home: `$CODEX_HOME`, else ~/.codex. */
function codexHome() {
    return GLib.getenv('CODEX_HOME') || GLib.build_filenamev([GLib.get_home_dir(), '.codex']);
}

/** The user's own Grok home: `$GROK_HOME`, else ~/.grok. */
function grokHome() {
    return GLib.getenv('GROK_HOME') || GLib.build_filenamev([GLib.get_home_dir(), '.grok']);
}

/** Whether AI `id` has a sign-in, checked as isled does (brain.rs `signed_in`). */
/** Whether the user signed in to agy, as isled tells (assistant/agy.rs, keyring.rs): a file before agy 1.5 (before
 * 1.4, and since), the desktop's keyring from 1.5 on. Only whether its item is there is asked, never its secret. */
function agySignedIn() {
    const home = GLib.get_home_dir();
    if (['.gemini/antigravity-cli/antigravity-oauth-token', '.gemini/jetski-standalone-oauth-token']
        .some(login => GLib.file_test(GLib.build_filenamev([home, login]), GLib.FileTest.EXISTS)))
        return true;
    try {
        const [unlocked, locked] = Gio.DBus.session.call_sync('org.freedesktop.secrets', '/org/freedesktop/secrets',
            'org.freedesktop.Secret.Service', 'SearchItems',
            new GLib.Variant('(a{ss})', [{service: 'gemini', username: 'antigravity'}]),
            new GLib.VariantType('(aoao)'), Gio.DBusCallFlags.NONE, 2000, null).deepUnpack();
        return unlocked.length + locked.length > 0;
    } catch {
        // No keyring on this desktop.
        return false;
    }
}

function signedIn(id) {
    const exists = (...parts) => GLib.file_test(GLib.build_filenamev(parts), GLib.FileTest.EXISTS);
    const env = name => Boolean(GLib.getenv(name));
    switch (id) {
    case 'claude': {
        if (exists(claudeConfigDir(), '.credentials.json') ||
            ['ANTHROPIC_API_KEY', 'ANTHROPIC_AUTH_TOKEN', 'CLAUDE_CODE_USE_BEDROCK', 'CLAUDE_CODE_USE_VERTEX'].some(env))
            return true;
        // An API key or a cloud set in its settings.json.
        try {
            const [, bytes] = GLib.file_get_contents(GLib.build_filenamev([claudeConfigDir(), 'settings.json']));
            const json = JSON.parse(new TextDecoder().decode(bytes));
            const kept = JSON.stringify(['env', 'apiKeyHelper', 'awsAuthRefresh', 'awsCredentialExport', 'forceLoginMethod']
                .filter(key => key in json).map(key => [key, json[key]]));
            return ['apiKeyHelper', 'ANTHROPIC_API_KEY', 'ANTHROPIC_AUTH_TOKEN', 'CLAUDE_CODE_USE_'].some(key => kept.includes(key));
        } catch {
            return false;
        }
    }
    case 'codex':
        return exists(codexHome(), 'auth.json') || env('OPENAI_API_KEY');
    case 'grok': {
        if (env('XAI_API_KEY'))
            return true;
        // As isled reads it (grok.rs `sign_in_from`): an entry with a token and a user id.
        try {
            const [, bytes] = GLib.file_get_contents(GLib.build_filenamev([grokHome(), 'auth.json']));
            const auth = JSON.parse(new TextDecoder().decode(bytes)) ?? {};
            return Object.values(auth).some(entry => entry?.key && entry?.user_id);
        } catch {
            return false;
        }
    }
    case 'opencode': {
        // Usage is available only for OpenCode Go's own key, not arbitrary provider billing.
        try {
            const [, bytes] = GLib.file_get_contents(GLib.build_filenamev([GLib.get_user_data_dir(), 'opencode', 'auth.json']));
            const auth = JSON.parse(new TextDecoder().decode(bytes)) ?? {};
            return auth['opencode-go']?.type === 'api' && Boolean(auth['opencode-go']?.key);
        } catch {
            return false;
        }
    }
    case 'kiro':
        return findProgram('kiro-cli') !== null;
    case 'pi': {
        // As isled counts it (pi.rs `signed_in`): a sign-in or key it keeps, a provider of your own, an API key.
        const dir = GLib.getenv('PI_CODING_AGENT_DIR') || GLib.build_filenamev([GLib.get_home_dir(), '.pi', 'agent']);
        if (exists(dir, 'models.json') || ['ANTHROPIC_API_KEY', 'OPENAI_API_KEY', 'GEMINI_API_KEY', 'OPENROUTER_API_KEY',
            'XAI_API_KEY', 'GROQ_API_KEY', 'DEEPSEEK_API_KEY', 'MISTRAL_API_KEY', 'CEREBRAS_API_KEY', 'OPENCODE_API_KEY'].some(env))
            return true;
        try {
            const [, bytes] = GLib.file_get_contents(GLib.build_filenamev([dir, 'auth.json']));
            return Object.keys(JSON.parse(new TextDecoder().decode(bytes)) ?? {}).length > 0;
        } catch {
            return false;
        }
    }
    case 'agy':
        return agySignedIn();
    default:
        return false;
    }
}

/** `command` on the PATH or where installers and Node version managers put it, as isled looks; else null. */
// The same places isled looks in (brain.rs `install_dirs`), for an AI installed with npm, nvm, Homebrew…
function findProgram(command) {
    const home = GLib.get_home_dir();
    const env = (name, fallback) => GLib.getenv(name) || fallback;
    const dirs = [
        GLib.build_filenamev([home, '.local/bin']), GLib.build_filenamev([home, '.npm-global/bin']),
        GLib.build_filenamev([env('BUN_INSTALL', `${home}/.bun`), 'bin']),
        GLib.build_filenamev([env('VOLTA_HOME', `${home}/.volta`), 'bin']),
        env('PNPM_HOME', `${home}/.local/share/pnpm`),
        ...['.local/share/fnm/aliases/default/bin', '.fnm/aliases/default/bin', '.claude/local', '.grok/bin',
            '.opencode/bin', '.local/share/mise/shims', '.asdf/shims', '.yarn/bin', '.linuxbrew/bin', '.nix-profile/bin']
            .map(dir => GLib.build_filenamev([home, dir])),
        '/home/linuxbrew/.linuxbrew/bin', '/run/current-system/sw/bin',
    ];
    return GLib.find_program_in_path(command) ?? [...dirs, ...nvmBins(home), '/usr/local/bin']
        .map(dir => GLib.build_filenamev([dir, command]))
        .find(path => GLib.file_test(path, GLib.FileTest.IS_EXECUTABLE)) ?? null;
}

/** nvm's Nodes' bin folders, newest first. */
function nvmBins(home) {
    const xdg = GLib.build_filenamev([GLib.get_user_config_dir(), 'nvm']);
    const dir = GLib.getenv('NVM_DIR') ||
        (GLib.file_test(xdg, GLib.FileTest.IS_DIR) ? xdg : GLib.build_filenamev([home, '.nvm']));
    const root = GLib.build_filenamev([dir, 'versions', 'node']);
    const versions = [];
    try {
        const children = Gio.File.new_for_path(root).enumerate_children('standard::name', Gio.FileQueryInfoFlags.NONE, null);
        for (let info = children.next_file(null); info; info = children.next_file(null))
            versions.push(info.get_name());
    } catch {
        return [];
    }
    const parts = name => name.replace(/^v/, '').split('.').map(Number);
    versions.sort((a, b) => {
        const [x, y] = [parts(a), parts(b)];
        const differ = x.findIndex((n, i) => n !== y[i]);
        return differ < 0 ? 0 : (y[differ] ?? 0) - (x[differ] ?? 0);
    });
    return versions.map(name => GLib.build_filenamev([root, name, 'bin']));
}

/** The AI providers signed in here, as rows to switch: Claude Code's sign-in, Codex's (or its logs), Grok's and
 * Antigravity's; and one turned on that is signed out now, saying so, so the user's choice never looks undone. */
// Where isled reads them (usage.rs): Claude Code's config dir, the user's Codex home and Isle's own.
function usageProviders(settings) {
    const providers = [];
    // Only a switch the user turned on themselves: Claude's, Codex's and Grok's are on by default.
    const signedOut = (key, title, app) => {
        if (settings.get_user_value(key)?.unpack() === true)
            providers.push({key, title, subtitle: `Not signed in now: sign in with ${app} and its limits show again`});
    };
    // The plan's name is isled's (Settings → Assistant, the Usage page), as the apps name it.
    if (GLib.file_test(GLib.build_filenamev([claudeConfigDir(), '.credentials.json']), GLib.FileTest.EXISTS))
        providers.push({key: 'usage-claude', title: 'Claude', subtitle: 'Signed in with Claude Code'});
    else
        signedOut('usage-claude', 'Claude', 'Claude Code');
    const codexAuth = GLib.file_test(GLib.build_filenamev([codexHome(), 'auth.json']), GLib.FileTest.EXISTS);
    const sessions = [[codexHome(), 'sessions'], [GLib.get_user_data_dir(), 'isle', 'codex', 'sessions']];
    if (codexAuth || sessions.some(dir => GLib.file_test(GLib.build_filenamev(dir), GLib.FileTest.IS_DIR)))
        providers.push({key: 'usage-codex', title: 'ChatGPT', subtitle: 'Signed in with Codex'});
    else
        signedOut('usage-codex', 'ChatGPT', 'Codex');
    if (GLib.file_test(GLib.build_filenamev([grokHome(), 'auth.json']), GLib.FileTest.EXISTS))
        providers.push({key: 'usage-grok', title: 'Grok', subtitle: 'Signed in with Grok'});
    else
        signedOut('usage-grok', 'Grok', 'Grok');
    if (agySignedIn()) {
        providers.push({key: 'usage-agy', title: 'Antigravity',
            subtitle: 'Its Gemini, Claude and GPT, and Argon limits, read with agy when the Usage page opens, at most every 30 minutes'});
    } else {
        signedOut('usage-agy', 'Antigravity', 'Antigravity (agy)');
    }
    if (signedIn('opencode'))
        providers.push({key: 'usage-opencode', title: 'OpenCode Go', subtitle: 'Usage from OpenCode Go'});
    else
        signedOut('usage-opencode', 'OpenCode Go', 'OpenCode Go');
    if (findProgram('kiro-cli'))
        providers.push({key: 'usage-kiro', title: 'Kiro', subtitle: 'Usage from Kiro CLI'});
    else
        signedOut('usage-kiro', 'Kiro', 'Kiro CLI');
    return providers;
}

/** The seekbar's wave, from cava: greyed out, saying so, while cava isn't installed (looked for each time
 * Settings open). */
function seekbarWaveRow(settings) {
    const row = switchRow(settings, 'seekbar-wave', 'Seekbar moves with the music',
        'The played part swells as loud as the song, from cava, only while the player is open');
    if (GLib.find_program_in_path('cava') === null) {
        lockSwitch(row, true);
        row.subtitle = 'Needs cava: install it from your distribution’s packages (for example, sudo apt install cava)';
    }
    return row;
}

/** Items of a drop-down's list that wrap a long name rather than cutting it. */
function wrappingItems() {
    const factory = new Gtk.SignalListItemFactory();
    factory.connect('setup', (_factory, item) => item.set_child(new Gtk.Label({
        xalign: 0, wrap: true, wrap_mode: Pango.WrapMode.WORD_CHAR, max_width_chars: 36,
    })));
    factory.connect('bind', (_factory, item) => {
        item.get_child().label = item.get_item().get_string();
    });
    return factory;
}

/** A drop-down's chosen item beside its title, whole: never cut (the row's title wraps instead), as the
 * row doesn't grow taller for a value on more lines. */
function valueItem() {
    const factory = new Gtk.SignalListItemFactory();
    factory.connect('setup', (_factory, item) => item.set_child(new Gtk.Label({xalign: 1})));
    factory.connect('bind', (_factory, item) => {
        item.get_child().label = item.get_item().get_string();
    });
    return factory;
}

/** A drop-down for a string or int key with `choices`: [[value, label], …]. */
function choiceRow(settings, key, title, subtitle, choices) {
    const current = () => settings.get_value(key).unpack();
    const row = new Adw.ComboRow({
        title,
        subtitle,
        model: Gtk.StringList.new(choices.map(([, label]) => label)),
        factory: valueItem(),
        list_factory: wrappingItems(),
    });
    // A value not in the list (from an older Isle, say) shows as the first choice, and stays until one is picked.
    let syncing = false;
    const sync = () => {
        const index = choices.findIndex(([value]) => value === current());
        syncing = true;
        row.selected = Math.max(0, index);
        syncing = false;
    };
    sync();
    const changed = settings.connect(`changed::${key}`, sync);
    row.connect('notify::selected', () => {
        const value = choices[row.selected]?.[0];
        if (!syncing && value !== undefined && value !== current())
            settings.set_value(key, new GLib.Variant(settings.get_value(key).get_type_string(), value));
    });
    row.connect('destroy', () => settings.disconnect(changed));
    return row;
}

/** Whole numbers from `min` to `max`, bound to an int key. */
function spinRow(settings, key, title, subtitle, min, max) {
    const row = Adw.SpinRow.new_with_range(min, max, 1);
    row.title = title;
    row.subtitle = subtitle;
    settings.bind(key, row, 'value', Gio.SettingsBindFlags.DEFAULT);
    return row;
}

/** A small × beside a shortcut that takes it off; `onClick` does. */
function removeButton(onClick) {
    const button = new Gtk.Button({icon_name: 'window-close-symbolic', valign: Gtk.Align.CENTER,
        css_classes: ['flat', 'circular'], tooltip_text: 'Remove the shortcut'});
    button.update_property([Gtk.AccessibleProperty.LABEL], ['Remove the shortcut']);
    button.connect('clicked', onClick);
    return button;
}

/** A row showing `key`'s shortcut; clicking it records a new one. */
function shortcutRow(settings, key, title, subtitle) {
    const row = new Adw.ActionRow({title, subtitle, activatable: true});
    const shown = new Gtk.ShortcutLabel({disabled_text: 'Off', valign: Gtk.Align.CENTER});
    const remove = removeButton(() => settings.set_strv(key, []));
    const sync = () => {
        shown.accelerator = settings.get_strv(key)[0] ?? '';
        remove.visible = Boolean(shown.accelerator);
    };
    const changed = settings.connect(`changed::${key}`, sync);
    row.connect('destroy', () => settings.disconnect(changed));
    sync();
    row.add_suffix(shown);
    row.add_suffix(remove);
    row.connect('activated', () => recordShortcut(row.get_root(), accelerator => {
        // One GNOME or Isle already uses would take it from there: kept as it was, and said why.
        const taken = accelerator && shortcutTakenBy(accelerator, settings, key);
        if (taken) {
            row.get_root()?.add_toast?.(new Adw.Toast({title: `${Gtk.accelerator_get_label(...parsedAccelerator(accelerator))} is already ${taken}`}));
            return;
        }
        settings.set_strv(key, accelerator ? [accelerator] : []);
    }));
    return row;
}

/** `accelerator` as [keyval, modifiers], the key lower case, for comparing. */
function parsedAccelerator(accelerator) {
    const [, keyval, modifiers] = Gtk.accelerator_parse(accelerator);
    return [Gdk.keyval_to_lower(keyval), modifiers];
}

/** GNOME's shortcut settings, and what they are for (said in the warning). */
const GNOME_SHORTCUTS = [
    ['org.gnome.desktop.wm.keybindings', 'a GNOME window shortcut'],
    ['org.gnome.shell.keybindings', 'a GNOME Shell shortcut'],
    ['org.gnome.mutter.keybindings', 'a GNOME window shortcut'],
    ['org.gnome.mutter.wayland.keybindings', 'a GNOME shortcut'],
    ['org.gnome.settings-daemon.plugins.media-keys', 'a GNOME system shortcut'],
];

/** What already uses `accelerator` ("a GNOME Shell shortcut", "Isle's Calendar shortcut"), or null; `ownKey` is the
 * key being set, which may keep its own. */
function shortcutTakenBy(accelerator, settings, ownKey) {
    const [keyval, modifiers] = parsedAccelerator(accelerator);
    const same = list => list.some(other => {
        const [otherKey, otherModifiers] = parsedAccelerator(other);
        return otherKey === keyval && otherModifiers === modifiers;
    });
    const source = Gio.SettingsSchemaSource.get_default();
    for (const [id, what] of GNOME_SHORTCUTS) {
        const schema = source.lookup(id, true);
        if (!schema)
            continue;
        const gnome = new Gio.Settings({settings_schema: schema});
        const used = schema.list_keys().some(name =>
            schema.get_key(name).get_value_type().dup_string() === 'as' && same(gnome.get_strv(name)));
        if (used)
            return `used by ${what}`;
    }
    // The user's own shortcuts (Settings → Keyboard → Custom Shortcuts), each at a path of its own.
    const media = source.lookup('org.gnome.settings-daemon.plugins.media-keys', true);
    const custom = source.lookup('org.gnome.settings-daemon.plugins.media-keys.custom-keybinding', true);
    if (media && custom) {
        for (const path of new Gio.Settings({settings_schema: media}).get_strv('custom-keybindings')) {
            const own = new Gio.Settings({settings_schema: custom, path});
            const binding = own.get_string('binding');
            if (binding && same([binding]))
                return `your shortcut “${own.get_string('name')}”`;
        }
    }
    const isle = [['voice-shortcut', 'Assistant'], ...SHORTCUT_PAGES.map(([name, title]) => [`shortcut-${name}`, title])];
    for (const [other, title] of isle) {
        if (other !== ownKey && same(settings.get_strv(other)))
            return `Isle’s ${title} shortcut`;
    }
    return null;
}

/** Waits for a key combination with a modifier, then hands it to `done`; Esc cancels, Backspace clears it. With
 * `superV`, Super+V too: GNOME takes it before any window sees it, so Isle hands it over (shortcutRecorder.js). */
function recordShortcut(window, done, {superV = false} = {}) {
    // A small sheet, as tall as what it says (no scrolling): the keyboard on a tile, what to do, and the two keys
    // that do something else.
    const dialog = new Adw.Window({transient_for: window, modal: true, resizable: false, title: 'Shortcut', default_width: 340});
    const box = new Gtk.Box({orientation: Gtk.Orientation.VERTICAL, spacing: 6, margin_start: 28, margin_end: 28,
        margin_top: 4, margin_bottom: 24, halign: Gtk.Align.CENTER});
    const tile = new Gtk.Image({icon_name: 'input-keyboard-symbolic', pixel_size: 32,
        css_classes: ['card'], width_request: 64, height_request: 64, halign: Gtk.Align.CENTER, margin_bottom: 10});
    box.append(tile);
    box.append(new Gtk.Label({label: 'Press the new shortcut', css_classes: ['title-3']}));
    box.append(new Gtk.Label({label: 'With Super, Ctrl or Alt', css_classes: ['dim-label'], margin_bottom: 14}));
    const keys = new Gtk.Box({spacing: 18, halign: Gtk.Align.CENTER});
    for (const [key, what] of [['Esc', 'Cancel'], ['Backspace', 'Remove']]) {
        const pair = new Gtk.Box({spacing: 8});
        // A key as a shortcut's are drawn, named as on the key: its name on a small raised card.
        const cap = new Gtk.Box({css_classes: ['card'], valign: Gtk.Align.CENTER});
        cap.append(new Gtk.Label({label: key, css_classes: ['caption-heading'], margin_start: 8, margin_end: 8,
            margin_top: 3, margin_bottom: 3}));
        pair.append(cap);
        pair.append(new Gtk.Label({label: what, css_classes: ['dim-label'], valign: Gtk.Align.CENTER}));
        keys.append(pair);
    }
    box.append(keys);
    const view = new Adw.ToolbarView({content: box});
    view.add_top_bar(new Adw.HeaderBar({show_title: false}));
    dialog.set_content(view);
    const presses = new Gtk.EventControllerKey();
    presses.connect('key-pressed', (_presses, keyval, keycode, state) => {
        const modifiers = state & Gtk.accelerator_get_default_mod_mask();
        if (!modifiers && keyval === Gdk.KEY_Escape) {
            dialog.close();
        } else if (!modifiers && keyval === Gdk.KEY_BackSpace) {
            done('');
            dialog.close();
        } else if (modifiers & (Gdk.ModifierType.SUPER_MASK | Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.ALT_MASK) &&
            Gtk.accelerator_valid(keyval, modifiers)) {
            // Shift alone would take a capital letter from every app.
            done(Gtk.accelerator_name_with_keycode(null, keyval, keycode, modifiers));
            dialog.close();
        }
        return Gdk.EVENT_STOP;
    });
    dialog.add_controller(presses);
    if (superV) {
        const stop = listenForSuperV(() => {
            done('<Super>v');
            dialog.close();
        });
        dialog.connect('destroy', stop);
    }
    dialog.present();
}

/** Asks, then clears everything but pinned items from the clipboard history. */
function confirmClear(window) {
    confirm(window, {
        heading: 'Clear clipboard history?',
        body: 'Everything you copied is removed. Pinned items stay.',
        action: 'Clear',
    }, () => Gio.DBus.session.call(DAEMON, DAEMON_PATH, CLIPBOARD_INTERFACE, 'Clear', null, null,
        Gio.DBusCallFlags.NONE, -1, null, null));
}

/** Asks `heading` (with `body`) and runs `onYes` if the user picks `action`, a destructive one. */
function confirm(window, {heading, body, action}, onYes) {
    // AlertDialog since libadwaita 1.5 (GNOME 46); MessageDialog is its deprecated forerunner.
    const dialog = Adw.AlertDialog ? new Adw.AlertDialog({heading, body})
        : new Adw.MessageDialog({transient_for: window, heading, body});
    dialog.add_response('cancel', 'Cancel');
    dialog.add_response('yes', action);
    dialog.set_response_appearance('yes', Adw.ResponseAppearance.DESTRUCTIVE);
    dialog.connect('response', (_dialog, response) => {
        if (response === 'yes')
            onYes();
    });
    if (Adw.AlertDialog)
        dialog.present(window);
    else
        dialog.present();
}

/** Where updating is explained, and the command that updates a one-line install. */
const UPDATE_HELP = 'https://github.com/zickrian/isle/blob/main/docs/install.md#updating';
const INSTALL_COMMAND = 'curl -fsSL https://raw.githubusercontent.com/zickrian/isle/main/get.sh | bash';
/** Isle's releases; one's own page is `${RELEASES}/tag/v<version>` (the latest may be another system's alone). */
const RELEASES = 'https://github.com/zickrian/isle/releases';
/** Installs version `$1` with that release's own get.sh (no sudo), appending to the log `$2`: first who runs
 * it ("isle-update-pid <pid> <boot id>"), last "isle-update-done <exit status>". */
const UPDATE_SCRIPT = 'exec >>"$2" 2>&1 </dev/null; ' +
    'echo "isle-update-pid $$ $(cat /proc/sys/kernel/random/boot_id 2>/dev/null)"; set -o pipefail; ' +
    'curl -fsSL --retry 2 "https://raw.githubusercontent.com/zickrian/isle/v$1/get.sh" | ISLE_VERSION="$1" bash; ' +
    'echo "isle-update-done $?"';
/** The update's log; its first line names the version ("isle-update 1.5.0"). */
const UPDATE_LOG = GLib.build_filenamev([GLib.get_user_cache_dir(), 'isle', 'update.log']);
/** Longest a started update may take to say who runs it before it counts as never started. */
const UPDATE_START_US = 60 * 1000000;
/** What the installer's output may say about its session; the rest of Settings' own environment is not passed. */
const UPDATE_ENV = ['PATH', 'HOME', 'LANG', 'DBUS_SESSION_BUS_ADDRESS', 'XDG_RUNTIME_DIR', 'XDG_DATA_DIRS',
    'XDG_SESSION_TYPE', 'XDG_CURRENT_DESKTOP'];

/** Whether version `a` ("1.3.0") is newer than `b`, as isle-core's release.rs orders them: number by number, and a
 * test version below its own release ("1.9.0-beta.1" before "1.9.0"). */
function isNewer(a, b) {
    if (!a)
        return false;
    const split = v => {
        const [core, ...test] = v.split('+')[0].split('-');
        return [core.split('.').map(part => parseInt(part, 10) || 0), test.length ? test.join('-').split('.') : null];
    };
    const [[x, xTest], [y, yTest]] = [split(a), split(b)];
    for (let i = 0; i < Math.max(x.length, y.length); i++) {
        if ((x[i] ?? 0) !== (y[i] ?? 0))
            return (x[i] ?? 0) > (y[i] ?? 0);
    }
    if (!xTest || !yTest)
        return !xTest && Boolean(yTest);
    for (let i = 0; i < Math.min(xTest.length, yTest.length); i++) {
        const [p, q] = [xTest[i], yTest[i]];
        if (p === q)
            continue;
        const [pn, qn] = [/^\d+$/.test(p), /^\d+$/.test(q)];
        if (pn && qn)
            return Number(p) > Number(q);
        if (pn !== qn)
            return qn;
        return p > q;
    }
    return xTest.length > yTest.length;
}

/** "today", "yesterday" or the date, for when isled last asked GitHub. */
function checkedWhen(ms) {
    const then = GLib.DateTime.new_from_unix_local(Math.floor(ms / 1000));
    const now = GLib.DateTime.new_now_local();
    const days = now.get_day_of_year() - then.get_day_of_year() + 365 * (now.get_year() - then.get_year());
    return days <= 0 ? 'today' : days === 1 ? 'yesterday' : then.format('%e %b').trim();
}

/** The version in `dir`'s metadata.json, and when it was put there (µs): after an update, the new one,
 * while the old still runs. */
function versionIn(dir) {
    try {
        const file = Gio.File.new_for_path(GLib.build_filenamev([dir, 'metadata.json']));
        const version = JSON.parse(new TextDecoder().decode(file.load_contents(null)[1]))['version-name'] ?? '';
        const at = file.query_info('time::modified', Gio.FileQueryInfoFlags.NONE, null).get_modification_date_time().to_unix_usec();
        return {version, at};
    } catch {
        return {version: '', at: 0};
    }
}

/** Why the installer stopped, in plain words: from its own "Isle: …" line or a program's error, a known
 * reason; anything else is said as a try again (the details stay in the installer's log). */
function updateFailure(output) {
    const escapes = new RegExp(`${String.fromCharCode(27)}\\[[0-9;]*m`, 'g');
    // Not Isle's markers, nor the steps ("==> Downloading").
    const lines = output.split('\n').map(line => line.replace(escapes, '').trim())
        .filter(line => line && !/^isle-update(-pid|-done)? /.test(line) && !line.startsWith('==>'));
    const all = lines.join('\n');
    const reasons = [
        // curl: no such host, refused, timed out, TLS or the connection dropped.
        [/could not reach GitHub|^curl: \((6|7|28|35|56)\)/m, 'Isle couldn’t reach GitHub; check the internet connection'],
        [/GitHub limits how often/, 'GitHub limits how often it is asked; try again in an hour'],
        [/GitHub answered|^curl: \(22\)/m, 'GitHub had a problem just now; try again in a while'],
        [/no release .*was found/, 'That version isn’t on GitHub yet; try again later'],
        [/damaged|checksum|unexpected layout|download failed/, 'The download didn’t come through whole; try again'],
        [/made for GNOME Shell (\d+ to \d+)/, 'This version of Isle doesn’t support this GNOME yet; nothing was changed'],
        [/No space left on device|Disk quota exceeded/, 'The disk is full; free some space and try again'],
        [/Permission denied|Read-only file system/, 'Isle couldn’t write its files; try again'],
        [/please install (\S+) first/, null],
        // Failures another try won't fix as it is: no build for this kind of computer, or one install at a time.
        [/no ready-built Isle for/, 'There’s no ready-made Isle for this computer; build it from source instead'],
        [/another install of Isle is running/, 'Another install of Isle is running; wait for it, then try again'],
        // Settings' own line when the installer couldn't be started at all.
        [/the update didn.t start/, 'The update didn’t start; try again'],
    ];
    for (const [pattern, words] of reasons) {
        const found = pattern.exec(all);
        if (found)
            return words ?? `Install ${found[1]}, then try again`;
    }
    return lines.length ? 'The update didn’t finish; try again' : 'the installer stopped';
}

/** The last update per its log, {version, text, done: exit status or null, running}, or null. Running: its
 * installer is alive in this boot, or it just started and hasn't named its pid yet. */
function readUpdateLog() {
    try {
        const file = Gio.File.new_for_path(UPDATE_LOG);
        const text = new TextDecoder().decode(file.load_contents(null)[1]);
        const version = /^isle-update (\S+)/.exec(text)?.[1];
        if (!version)
            return null;
        const done = /^isle-update-done (\d+)$/m.exec(text);
        const [, pid, boot] = /^isle-update-pid (\d+) ?(\S*)$/m.exec(text) ?? [];
        const at = file.query_info('time::modified', Gio.FileQueryInfoFlags.NONE, null).get_modification_date_time().to_unix_usec();
        let running = false;
        if (!done && pid) {
            const [, thisBoot] = GLib.file_get_contents('/proc/sys/kernel/random/boot_id');
            const cmdline = `/proc/${pid}/cmdline`;
            running = boot === new TextDecoder().decode(thisBoot).trim() && GLib.file_test(cmdline, GLib.FileTest.EXISTS) &&
                new TextDecoder().decode(GLib.file_get_contents(cmdline)[1]).includes('isle-installer');
        } else if (!done) {
            running = GLib.get_real_time() - at < UPDATE_START_US;
        }
        return {version, text, done: done ? Number(done[1]) : null, running, at};
    } catch {
        return null;
    }
}

/** Runs the installer for `version` on its own, as a unit of the user's systemd (else a process of its own),
 * so closing Settings doesn't stop it half way; its output goes to UPDATE_LOG. */
function startUpdate(version) {
    GLib.mkdir_with_parents(GLib.path_get_dirname(UPDATE_LOG), 0o700);
    GLib.file_set_contents(UPDATE_LOG, `isle-update ${version}\n`);
    const script = ['bash', '-c', UPDATE_SCRIPT, 'isle-installer', version, UPDATE_LOG];
    const run = argv => Gio.Subprocess.new(argv, Gio.SubprocessFlags.STDOUT_SILENCE | Gio.SubprocessFlags.STDERR_SILENCE);
    if (GLib.find_program_in_path('systemd-run')) {
        const env = UPDATE_ENV.filter(name => GLib.getenv(name)).map(name => `--setenv=${name}=${GLib.getenv(name)}`);
        // systemd reads "$$" in a command as a "$": written twice, the shell gets its own pid.
        const escaped = script.map(arg => arg.split('$$').join('$$$$'));
        const unit = run(['systemd-run', '--user', '--collect', '--quiet', `--unit=isle-update-${GLib.get_real_time()}`,
            ...env, ...escaped]);
        // No user systemd (some containers, other inits): run it directly.
        unit.wait_check_async(null, (proc, result) => {
            try {
                proc.wait_check_finish(result);
            } catch {
                run(script);
            }
        });
    } else {
        run(script);
    }
}

/** Logs out as GNOME's own menu does, asking first; GNOME Shell loads the new Isle at the next login. */
function logOut() {
    Gio.DBus.session.call('org.gnome.SessionManager', '/org/gnome/SessionManager', 'org.gnome.SessionManager',
        'Logout', new GLib.Variant('(u)', [0]), null, Gio.DBusCallFlags.NONE, -1, null, (bus, result) => {
            try {
                bus.call_finish(result);
            } catch {
                GLib.spawn_async(null, ['gnome-session-quit', '--logout'], null, GLib.SpawnFlags.SEARCH_PATH, null);
            }
        });
}

/** The About page's update status and the switch to ask GitHub, following what isled last found (its
 * updates.json). A one-line install updates in a click; a package says how its kind updates. */
function updateRows(settings, window, version, dir) {
    const packaged = dir.startsWith('/usr/');
    // Its words come from the installer's output and GitHub too: shown as they are, never as markup.
    const status = new Adw.ActionRow({use_markup: false});
    const icon = new Gtk.Image({valign: Gtk.Align.CENTER});
    const spinner = new Gtk.Spinner({valign: Gtk.Align.CENTER, spinning: true, visible: false});
    status.add_prefix(icon);
    status.add_prefix(spinner);
    const button = (label, css) => new Gtk.Button({label, valign: Gtk.Align.CENTER, css_classes: css, visible: false});
    const how = button('How', ['flat']);
    how.connect('clicked', () => new Gtk.UriLauncher({uri: UPDATE_HELP}).launch(window, null, null));
    const copy = button('Copy command', []);
    copy.tooltip_text = INSTALL_COMMAND;
    copy.connect('clicked', () => {
        window.get_display().get_clipboard().set(INSTALL_COMMAND);
        copy.label = 'Copied';
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1500, () => {
            copy.label = 'Copy command';
            return GLib.SOURCE_REMOVE;
        });
    });
    const download = button('Download', []);
    // The new version's own release, where its .deb and .rpm are.
    download.connect('clicked', () => {
        const latest = readChecked()?.latest;
        new Gtk.UriLauncher({uri: latest ? `${RELEASES}/tag/v${latest}` : RELEASES}).launch(window, null, null);
    });
    const update = button('Update', ['suggested-action']);
    const logOutButton = button('Log Out', ['suggested-action']);
    logOutButton.connect('clicked', () => logOut());
    for (const suffix of [how, copy, download, update, logOutButton])
        status.add_suffix(suffix);
    const check = switchRow(settings, 'check-updates', 'Check for new versions', 'Asks GitHub once a day; nothing else is sent');

    const file = Gio.File.new_for_path(GLib.build_filenamev([GLib.get_user_data_dir(), 'isle', 'updates.json']));
    let updating = false;
    /** The timer looking at a running update again (see `sync`). */
    let watching = 0;
    const show = (iconName, css, title, subtitle, buttons = []) => {
        icon.icon_name = iconName;
        icon.css_classes = css;
        icon.visible = !updating;
        spinner.visible = updating;
        status.title = title;
        status.subtitle = subtitle;
        for (const suffix of [how, copy, download, update, logOutButton])
            suffix.visible = buttons.includes(suffix);
    };
    const readChecked = () => {
        try {
            return JSON.parse(new TextDecoder().decode(file.load_contents(null)[1]));
        } catch {
            return null;
        }
    };
    const sync = () => {
        const checked = readChecked();
        const on = settings.get_boolean('check-updates');
        const {version: installed, at: installedAt} = versionIn(dir);
        const newer = on && Boolean(checked?.latest) && isNewer(checked.latest, version);
        // The last update, also one started before Settings was closed and opened again.
        const last = readUpdateLog();
        updating = Boolean(last?.running);
        // Failed or cut off (a logout or restart ended it). Not when its version is in place (the extension
        // goes in whole, after the programs: what stopped came after) or any install came since (a terminal).
        const failed = last && !last.running && last.done !== 0 && !packaged && last.version === checked?.latest &&
            installed !== last.version && !(installedAt > last.at);
        // While it runs, looked at again now and then: an installer ended by a logout says nothing more.
        if (updating && !watching) {
            watching = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 3, () => {
                sync();
                if (updating)
                    return GLib.SOURCE_CONTINUE;
                watching = 0;
                return GLib.SOURCE_REMOVE;
            });
        }
        if (updating) {
            show(null, [], `Updating to Isle ${last.version}…`, 'Downloading and installing; Settings can be closed');
        } else if (failed) {
            // Before "installed": one that stopped half way may have put part of it in place.
            update.label = 'Try Again';
            const why = (last.done === null ? 'it was cut off before it finished' : updateFailure(last.text)).replace(/\.+$/, '');
            show('dialog-warning-symbolic', ['warning'], 'Couldn’t update',
                `${why[0].toUpperCase()}${why.slice(1)}. Or paste the command in a terminal`, [copy, update]);
        } else if (installed && isNewer(installed, version)) {
            // Installed, here or from a terminal: the shell runs the old one until the next login.
            show('object-select-symbolic', ['success'], `Isle ${installed} is installed`,
                'Log out and back in to finish', [logOutButton]);
        } else if (!on) {
            show('software-update-available-symbolic', ['dim-label'], 'Not checking for new versions',
                'Turn it on below to hear when one is out');
        } else if (newer && packaged) {
            const arch = GLib.file_test('/etc/arch-release', GLib.FileTest.EXISTS);
            show('software-update-available-symbolic', ['accent'], `Isle ${checked.latest} is out`, arch
                ? 'Update it the way you installed it from the AUR, then log out and back in'
                : `Download its .${GLib.file_test('/etc/debian_version', GLib.FileTest.EXISTS) ? 'deb' : 'rpm'} and open it to install, then log out and back in`,
            arch ? [how] : [how, download]);
        } else if (newer) {
            update.label = 'Update';
            show('software-update-available-symbolic', ['accent'], `Isle ${checked.latest} is out`,
                'Your tasks, events and settings stay', [update]);
        } else if (checked?.at_ms && checked.latest) {
            // Only once GitHub answered: a look that failed stamps the time too, with no version.
            show('object-select-symbolic', ['success'], 'You’re up to date', `Checked ${checkedWhen(checked.at_ms)}`);
        } else {
            show('software-update-available-symbolic', ['dim-label'], 'Not checked yet', 'Isle asks GitHub once a day');
        }
    };
    update.connect('clicked', () => {
        const latest = readChecked()?.latest;
        // Never two at once: one may still run from before Settings was opened again.
        if (!latest || updating || readUpdateLog()?.running)
            return;
        try {
            startUpdate(latest);
        } catch (e) {
            console.warn(`Isle: could not start the update: ${e.message}`);
            GLib.file_set_contents(UPDATE_LOG, `isle-update ${latest}\nIsle: the update didn’t start\nisle-update-done 1\n`);
        }
        sync();
    });
    // isled writes updates.json after each look (switched on, or once a day), the installer its log as it
    // goes: the row follows while open.
    const monitors = [file, Gio.File.new_for_path(UPDATE_LOG)].map(watched => {
        const monitor = watched.monitor_file(Gio.FileMonitorFlags.NONE, null);
        monitor.connect('changed', () => sync());
        return monitor;
    });
    const changed = settings.connect('changed::check-updates', () => sync());
    window.connect('close-request', () => {
        monitors.forEach(monitor => monitor.cancel());
        settings.disconnect(changed);
        if (watching)
            GLib.Source.remove(watching);
        watching = 0;
        return false;
    });
    sync();
    return [status, check];
}

/** Runs `isled --report` and puts what it says on the clipboard, saying so on `row`. */
function copyReport(window, row) {
    const isled = findProgram('isled');
    if (!isled) {
        row.subtitle = 'Isle isn’t fully installed; install it again, then try this';
        return;
    }
    const process = Gio.Subprocess.new([isled, '--report'], Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_MERGE);
    process.communicate_utf8_async(null, null, (_process, result) => {
        try {
            const [, output] = process.communicate_utf8_finish(result);
            window.get_display().get_clipboard().set(output);
            row.subtitle = 'Copied: paste it into the report on GitHub';
        } catch (e) {
            console.warn(`Isle: could not make the report: ${e.message}`);
            row.subtitle = 'Couldn’t make the report; try again';
        }
    });
}

/** Lists the ignored apps, each with a remove button, and a search to add one. */
function fillIgnoredApps(group, settings) {
    const key = 'clipboard-ignored-apps';
    const apps = Gio.AppInfo.get_all()
        .filter(app => app.should_show() && app.get_id())
        .sort((a, b) => a.get_display_name().localeCompare(b.get_display_name()));
    let rows = [];

    const add = new Adw.ComboRow({
        title: 'Add an app',
        model: Gtk.StringList.new(['Choose…', ...apps.map(app => app.get_display_name())]),
        // Search needs to know what text to match.
        expression: new Gtk.PropertyExpression(Gtk.StringObject, null, 'string'),
        enable_search: true,
    });
    add.connect('notify::selected', () => {
        const app = apps[add.selected - 1];
        if (!app)
            return;
        const ids = settings.get_strv(key);
        if (!ids.includes(app.get_id()))
            settings.set_strv(key, [...ids, app.get_id()]);
        add.selected = 0;
    });

    const refresh = () => {
        rows.forEach(row => group.remove(row));
        // Only apps on this computer; the built-in list names others too.
        rows = settings.get_strv(key).map(id => [id, DesktopAppInfo.new(id)]).filter(([, app]) => app).map(([id, app]) => {
            const row = new Adw.ActionRow({title: app.get_display_name()});
            if (app.get_icon())
                row.add_prefix(new Gtk.Image({gicon: app.get_icon(), pixel_size: 24}));
            const remove = new Gtk.Button({icon_name: 'list-remove-symbolic', valign: Gtk.Align.CENTER, css_classes: ['flat']});
            remove.set_tooltip_text('Keep copies from this app again');
            remove.connect('clicked', () => settings.set_strv(key, settings.get_strv(key).filter(other => other !== id)));
            row.add_suffix(remove);
            return row;
        });
        // Keep "Add an app" last.
        group.remove(add);
        rows.forEach(row => group.add(row));
        group.add(add);
    };
    group.add(add);
    const changed = settings.connect(`changed::${key}`, refresh);
    group.connect('destroy', () => settings.disconnect(changed));
    refresh();
}
