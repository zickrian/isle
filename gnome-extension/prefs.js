// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Adw from 'gi://Adw';
import Gdk from 'gi://Gdk';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Gtk from 'gi://Gtk';
import Pango from 'gi://Pango';
import PangoCairo from 'gi://PangoCairo';

import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';

import {DesktopAppInfo} from './src/appInfo.js';
import {Bot, COLORS, NATURAL, SHAPES, paletteFor} from './src/bot.js';
import {paintRim} from './src/glow.js';
import {CARD_PAGES} from './src/homeRules.js';
import {PROVIDER_ORDER, moveAmong, movePage, pageOrder, storedOrder} from './src/pageOrder.js';
import {readable} from './src/taskRules.js';
import {listenForSuperV} from './src/shortcutRecorder.js';
import * as WorldClocks from './src/worldClocks.js';

const DAEMON = 'io.github.zickrian.isle.Daemon';
const DAEMON_PATH = '/io/github/zickrian/isle/Daemon';
const POMODORO_INTERFACE = 'io.github.zickrian.isle.Pomodoro1';
const CLIPBOARD_INTERFACE = 'io.github.zickrian.isle.Clipboard1';
const AGENTS_INTERFACE = 'io.github.zickrian.isle.Agents1';
const TASKS_INTERFACE = 'io.github.zickrian.isle.Tasks1';
const ASSISTANT_INTERFACE = 'io.github.zickrian.isle.Assistant1';

// Runs in a process of its own when Settings opens, never inside GNOME Shell.
export default class IslePreferences extends ExtensionPreferences {
    // Island, Bar and Dock, Pages, Alerts, Assistant, AI Agents, AI Usage and About, in that order.
    fillPreferencesWindow(window) {
        const settings = this.getSettings();
        // Wide enough for every page's name in the switcher.
        window.set_default_size(680, 680);
        window.add(this._islandPage(settings, window));
        window.add(this._barPage(settings, window));
        window.add(this._pagesPage(settings, window));
        window.add(this._alertsPage(settings));
        window.add(this._voicePage(settings, window));
        window.add(this._agentsPage(settings));
        window.add(this._usagePage(settings, window));
        window.add(this._aboutPage(settings, window));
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

    // The coding agents: which are connected, what they may ask and tell, where they show, and whose accounts.
    _agentsPage(settings) {
        const page = new Adw.PreferencesPage({title: 'AI Agents', name: 'agents', icon_name: 'utilities-terminal-symbolic'});
        const found = agentsFound();
        const connected = new Adw.PreferencesGroup({
            title: 'Agents',
            description: found.length
                ? 'Answer your coding agents from the island when they ask, and see what they do. Off, Isle hears nothing of that agent.'
                : 'Install Claude Code, Codex or OpenCode and it shows up here.',
        });
        page.add(connected);
        if (!found.length)
            return page;
        for (const {provider, title, subtitle, hooked} of found) {
            const key = `agent-alerts-${provider}`;
            const row = switchRow(settings, key, title, subtitle);
            // On, yet isled could not put the hook in (the AI's settings file had a mistake, say): the switch
            // stays as the user set it, and the row says why nothing comes.
            if (settings.get_boolean(key) && !hooked)
                row.subtitle = `Not connected: Isle could not add itself to ${title}’s settings. It connects once they are fixed`;
            // Turned off or on here, it is tried again, and the island says how it went.
            const changed = settings.connect(`changed::${key}`, () => (row.subtitle = subtitle));
            row.connect('destroy', () => settings.disconnect(changed));
            connected.add(row);
        }
        const has = name => found.some(({provider}) => provider === name);

        // Only with several is there anything to choose.
        const accounts = found.flatMap(({provider, title, accounts: names}) => names.map(name =>
            ({id: name ? `${provider}:${name}` : provider, name, title: name ? `${title} · ${name}` : title,
                folder: name ? `~/.${provider}-${name}` : `~/.${provider}`})));
        if (accounts.length > 1) {
            const group = new Adw.PreferencesGroup({
                title: 'Accounts',
                description: 'Off, nothing of that account shows, its plan’s usage neither, and it asks in its terminal alone.',
            });
            for (const {id, title, folder} of accounts)
                group.add(listedRow(settings, 'agent-hidden-accounts', id, title, folder));
            page.add(group);
        }

        const alerts = new Adw.PreferencesGroup({title: 'Questions and alerts'});
        if (has('codex')) {
            const cards = switchRow(settings, 'agent-asks-codex', 'Codex permission cards',
                'Allow or deny from the island; off, Codex asks or approves by itself');
            settings.bind('agent-alerts-codex', cards, 'visible', Gio.SettingsBindFlags.GET);
            alerts.add(cards);
        }
        if (has('claude') || has('codex') || has('opencode')) {
            alerts.add(switchRow(settings, 'agent-questions', 'Questions and plans',
                'Answer what they ask, and approve Claude Code’s plans, from the island'));
        }
        alerts.add(switchRow(settings, 'agent-alert-waiting', 'When one waits for you', 'An alert, for what you answer in its terminal'));
        alerts.add(switchRow(settings, 'agent-alert-done', 'When one is done', 'An alert, with how its last message begins'));
        page.add(alerts);

        const live = new Adw.PreferencesGroup({title: 'Live sessions'});
        live.add(switchRow(settings, 'agent-sessions', 'Live sessions', 'What each session is doing, on an Agents page and the closed island'));
        const numbers = switchRow(settings, 'agent-numbers', 'Numbers on the page', 'A session’s tasks, and how much of its plan’s limits is used');
        live.add(numbers);
        const messages = switchRow(settings, 'agent-messages', 'Write to them', 'A field on the page, and Reply when one is done');
        live.add(messages);
        page.add(live);

        const closed = new Adw.PreferencesGroup({title: 'Closed island'});
        const marks = choiceRow(settings, 'agent-marks', 'Sessions', 'How the closed island shows them',
            [['quiet', 'Barely there'], ['state', 'A ring with their state'], ['dots', 'A dot each'], ['marks', 'A mark each'],
                ['numbers', 'How many'], ['none', 'Nothing']]);
        const ring = choiceRow(settings, 'agent-ring', 'Ring', 'What fills it, round the agent’s logo',
            [['usage', 'Plan used'], ['tasks', 'Tasks done'], ['none', 'No ring']]);
        const whose = choiceRow(settings, 'agent-ring-account', 'Plan in the ring', 'With several accounts', [
            ['own', 'The session’s own'],
            ...accounts.map(({id, name}) => [id, name || 'Usual account']),
            ['all', 'A ring for each'],
        ]);
        for (const row of [marks, ring, whose])
            closed.add(row);
        page.add(closed);
        // Only what has something to change now.
        const sync = () => {
            const on = settings.get_boolean('agent-sessions');
            // The others have no ring to fill.
            const shows = ['dots', 'marks', 'numbers'].includes(settings.get_string('agent-marks'));
            numbers.visible = messages.visible = closed.visible = on;
            ring.visible = shows;
            whose.visible = shows && accounts.length > 1 && settings.get_string('agent-ring') === 'usage';
        };
        const changed = ['agent-sessions', 'agent-marks', 'agent-ring'].map(key => settings.connect(`changed::${key}`, sync));
        page.connect('destroy', () => changed.forEach(id => settings.disconnect(id)));
        sync();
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
                : 'Sign in to Claude Code, Codex, Grok, Antigravity, OpenCode or Qwen Code and your plan shows up here.',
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
        layout.add(follow(choiceRow(settings, 'usage-resets', 'When a limit resets', 'On the Usage and Agents pages', [
            ['left', 'Time left'],
            ['time', 'Time of day'],
            ['both', 'Both'],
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

    // Each page's own settings: the tabs and their shortcuts, then the timer, the clipboard, app usage and the
    // world clocks.
    _pagesPage(settings, window) {
        const page = new Adw.PreferencesPage({title: 'Pages', icon_name: 'view-grid-symbolic'});
        page.add(pagesGroup(settings, window));
        page.add(homeCardsGroup(settings, window));
        page.add(shortcutsGroup(settings));
        this._addMusic(page, settings);
        this._addTimer(page, settings);
        remindersGroups(settings, window).forEach(group => page.add(group));
        this._addClipboard(page, settings, window);
        page.add(appUsageGroup(settings, window));
        page.add(systemMonitorGroup(settings));
        page.add(worldClocksGroup(settings, window));
        return page;
    }

    // What shows in the island on its own: notifications, the system's, music's, the calendar's and calls. The AI agents' are on their own page.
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
            'The Notifications page opens taller than the others, by up to three notifications'));
        const fit = switchRow(settings, 'tall-notifications-fit', 'Only as tall as needed',
            'The taller page grows with the notifications there are; off, it is always at its tallest');
        settings.bind('tall-notifications', fit, 'sensitive', Gio.SettingsBindFlags.GET);
        notes.add(fit);
        page.add(notes);

        const system = new Adw.PreferencesGroup({title: 'System'});
        system.add(switchRow(settings, 'replace-osd', 'Volume and brightness', 'Show them in the island instead of the centre of the screen'));
        const islandOnly = switchRow(settings, 'volume-island-only', 'Volume in the island only',
            'With several displays: not on the other displays as well');
        settings.bind('replace-osd', islandOnly, 'sensitive', Gio.SettingsBindFlags.GET);
        system.add(islandOnly);
        system.add(switchRow(settings, 'alert-power', 'Charging and battery', 'Plugged in, unplugged, full and low'));
        system.add(switchRow(settings, 'alert-network', 'Network', 'When the connection drops'));
        system.add(switchRow(settings, 'alert-bluetooth', 'Bluetooth', 'Devices connecting, with their battery'));
        system.add(switchRow(settings, 'alert-bluetooth-battery', 'Bluetooth battery',
            'A device’s battery low, at 20, 10 and 5%'));
        system.add(switchRow(settings, 'alert-caps-lock', 'Caps Lock', 'When it turns on or off'));
        page.add(system);

        const music = new Adw.PreferencesGroup({title: 'Music'});
        music.add(switchRow(settings, 'track-peek', 'New song', 'Briefly show the song when the track changes'));
        page.add(music);

        const calendar = new Adw.PreferencesGroup({title: 'Calendar and Timer'});
        calendar.add(switchRow(settings, 'event-alerts', 'Calendar events',
            'Before each event with a time, with Join for a Meet, Zoom or Teams link'));
        const eventMinutes = spinRow(settings, 'event-alert-minutes', 'Minutes before an event', '0 for an alert at the start only', 0, 60);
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
        const hiding = switchRow(settings, 'clipboard-hide-while-sharing', 'Hide clipboard history while sharing',
            'While you share or record your screen, nothing copied shows in the island. Off, it stays visible; anyone watching can see it.');
        history.add(hiding);
        // Its shortcut is set with the others' (Shortcuts, above), so a page never has two: said here.
        const describe = () => {
            const off = settings.get_strv('hidden-pages').includes('shelf');
            keep.sensitive = !off;
            hiding.sensitive = !off && settings.get_boolean('clipboard-history');
            const shortcut = superVPage(settings) === 'shelf' && !settings.get_strv('shortcut-shelf').length ? 'Super+V'
                : settings.get_strv('shortcut-shelf')[0] ? Gtk.accelerator_get_label(...parsedAccelerator(settings.get_strv('shortcut-shelf')[0]))
                    : null;
            history.description = off ? 'Off while the Shelf page is off (Tabs, above).'
                : `${shortcut ? `${shortcut} opens it` : 'No shortcut opens it'} (Shortcuts, above). Everything stays on this computer.`;
        };
        const described = ['hidden-pages', 'super-v', 'shortcut-shelf', 'clipboard-history'].map(key => settings.connect(`changed::${key}`, describe));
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

        const files = new Adw.PreferencesGroup({title: 'Files'});
        const distance = spinRow(settings, 'shelf-drag-distance', 'Open for a dragged file within',
            'How near the island a dragged file opens the shelf, in pixels. A smaller number opens it less easily.', 20, 300);
        files.add(distance);
        page.add(files);

        const devices = new Adw.PreferencesGroup({title: 'Devices'});
        const devicesLayout = choiceRow(settings, 'devices-layout', 'Layout',
            'Side by side, each device\'s icon sits in a ring as long as its battery\'s level', [
                ['list', 'A row each'],
                ['tiles', 'Side by side'],
            ]);
        settings.bind('devices-page', devicesLayout, 'sensitive', Gio.SettingsBindFlags.GET);
        devices.add(devicesLayout);
        page.add(devices);

        const ignored = new Adw.PreferencesGroup({
            title: 'Never Keep Copies From',
            description: 'Known password managers are on the list from the start.',
        });
        page.add(ignored);
        fillIgnoredApps(ignored, settings);
    }

    // How the island looks, its clock, the top bar round it, and how it behaves.
    _islandPage(settings, window) {
        const page = new Adw.PreferencesPage({title: 'Island', icon_name: 'preferences-desktop-appearance-symbolic'});

        const look = new Adw.PreferencesGroup({title: 'Look'});
        const clock = new Adw.PreferencesGroup({title: 'Clock'});
        const behaviour = new Adw.PreferencesGroup({title: 'Behaviour'});
        const follow = followRow(settings, window);
        look.add(follow);
        const theme = choiceRow(settings, 'island-theme', 'Theme', 'Black, or glass that shows what is behind it: smoked, clear, or rippled crystal', [
            ['black', 'Black'],
            ['glass', 'Glass'],
            ['clear', 'Clear Glass'],
            ['crystal', 'Crystal'],
        ]);
        look.add(theme);
        const glass = glassRow(settings, window);
        look.add(glass);
        controlledByBlur(settings, window, [theme, glass]);
        const blurLookup = new Gio.Cancellable();
        look.add(blurMyShellRow(settings, blurLookup));
        look.add(choiceRow(settings, 'island-shape', 'Shape', 'Joined to the top of the screen, or floating free', [
            ['notch', 'Notch'],
            ['pill', 'Pill'],
        ]));
        look.add(choiceRow(settings, 'open-size', 'Size', 'The island, closed and open: larger type and signs, a taller bar round it', [
            ['standard', 'Standard'],
            ['large', 'Large'],
        ]));
        const placement = switchRow(settings, 'island-in-top-bar', 'Island inside the top bar',
            'Like a notch: the closed island never covers windows');
        look.add(placement);
        // One of the two, as the notch sits: below the bar, or inside it. A pill sizes itself.
        const depth = spinRow(settings, 'notch-depth', 'Island height', 'How far the closed island hangs below the top bar, in pixels', 24, 40);
        look.add(depth);
        const gap = switchRow(settings, 'notch-gap', 'Space below the island',
            'A little room between the closed island and the windows below');
        look.add(gap);
        const split = switchRow(settings, 'split-pills', 'Split pills',
            'Show a second activity in its own pill');
        look.add(split);
        look.add(switchRow(settings, 'capture-button', 'Capture button',
            'A screenshot button in the open island, beside the AI sparkle'));
        look.add(switchRow(settings, 'icon-only-tabs', 'Icon-only tabs',
            'Tabs show their icons only, for a clean, simple island'));
        const byShape = () => {
            const notch = settings.get_string('island-shape') === 'notch';
            const standalone = settings.get_boolean('standalone-island');
            placement.sensitive = !standalone;
            const inBar = standalone || settings.get_boolean('island-in-top-bar');
            depth.visible = notch && !inBar;
            split.visible = !notch;
            gap.visible = notch && inBar && !standalone;
        };
        const shapeChanged = ['island-shape', 'island-in-top-bar', 'standalone-island'].map(key => settings.connect(`changed::${key}`, byShape));
        window.connect('close-request', () => {
            blurLookup.cancel();
            shapeChanged.forEach(id => settings.disconnect(id));
            return false;
        });
        byShape();
        // Every clock row together: the format, then the island's clock, then the top bar's.
        clock.add(choiceRow(settings, 'clock-format', 'Time format', '12- or 24-hour, wherever Isle shows the time', [
            ['system', 'As GNOME'],
            ['24h', '24-hour (20:40)'],
            ['12h', '12-hour (8:40 PM)'],
        ]));
        clock.add(choiceRow(settings, 'clock-seconds', 'Seconds', 'Whether the clock shows seconds', [
            ['system', 'As system'],
            ['show', 'Show'],
            ['hide', 'Hide'],
        ]));
        clock.add(meridiemRow(settings));
        clock.add(switchRow(settings, 'island-clock', 'Clock in the island',
            'Turn off for an empty island; the open island still shows the time'));
        const date = switchRow(settings, 'clock-date', 'Show the date', 'The day beside the time on the closed island, as “Fri 6”');
        settings.bind('island-clock', date, 'sensitive', Gio.SettingsBindFlags.GET);
        clock.add(date);
        clock.add(switchRow(settings, 'compact-song-title', 'Song title instead of the clock',
            'On the closed island, the title and artist take the clock’s place while music plays'));
        behaviour.add(choiceRow(settings, 'open-on', 'Open', 'How the closed island opens', [
            ['hover', 'On hover'],
            ['click', 'On click'],
        ]));
        const delay = Adw.SpinRow.new_with_range(60, 1000, 20);
        delay.title = 'Rest before opening';
        delay.subtitle = 'In milliseconds';
        settings.bind('hover-delay', delay, 'value', Gio.SettingsBindFlags.DEFAULT);
        const byHover = () => (delay.sensitive = settings.get_string('open-on') === 'hover');
        const openOnChanged = settings.connect('changed::open-on', byHover);
        delay.connect('destroy', () => settings.disconnect(openOnChanged));
        byHover();
        behaviour.add(delay);
        behaviour.add(motionRow(settings));
        behaviour.add(switchRow(settings, 'hover-tabs', 'Switch tabs on hover',
            'Rest the pointer on a tab to turn to its page'));
        behaviour.add(choiceRow(settings, 'auto-hide', 'Auto-hide', 'Hide the closed island; alerts still show, and pointing at its place brings it back', [
            ['off', 'Off'],
            ['always', 'Always'],
            ['top-bar', 'With the top bar'],
            ['windows', 'Beside windows'],
        ]));
        // The wait only counts where the island hides on its own: not with a bar that hides.
        const hideDelay = spinRow(settings, 'auto-hide-delay', 'Hide after', 'Seconds without the pointer on the island', 1, 60);
        const waits = () => (hideDelay.sensitive = ['always', 'windows'].includes(settings.get_string('auto-hide')));
        const waitsChanged = settings.connect('changed::auto-hide', waits);
        hideDelay.connect('destroy', () => settings.disconnect(waitsChanged));
        waits();
        behaviour.add(hideDelay);
        behaviour.add(switchRow(settings, 'reveal-in-fullscreen', 'Reveal in full screen',
            'Push the pointer up against the top of a full-screen app to show the island'));
        behaviour.add(switchRow(settings, 'privacy-indicators', 'Privacy indicators', 'Dots when the camera, microphone or screen sharing is in use'));
        behaviour.add(choiceRow(settings, 'island-monitor', 'Display', 'With more than one display, where the island is', [
            ['primary', 'Main display'],
            ['active', 'Display in use'],
            ['all', 'All displays'],
        ]));
        // How Auto-hide's hidden island rests; over a full-screen app it is always out of sight (no tab over the app).
        const rest = choiceRow(settings, 'auto-hide-rest', 'Rest as', 'Where the hidden island waits for the pointer', [
            ['hidden', 'Out of sight'],
            ['tab', 'A small tab'],
        ]);
        const rests = () => (rest.sensitive = settings.get_string('auto-hide') !== 'off');
        const restsChanged = settings.connect('changed::auto-hide', rests);
        rest.connect('destroy', () => settings.disconnect(restsChanged));
        rests();
        behaviour.add(rest);
        page.add(look);
        page.add(clock);
        page.add(behaviour);
        return page;
    }

    // GNOME's top bar round the island: its colour, Isle's items in it and its clock.
    _barPage(settings, window) {
        const page = new Adw.PreferencesPage({title: 'Bar and Dock', icon_name: 'view-dual-symbolic'});
        const hidden = new Adw.PreferencesGroup({
            description: 'The top bar is hidden, so nothing of it below shows until it is back.',
        });
        const colour = new Adw.PreferencesGroup({title: 'Top Bar Colour'});
        // All Isle puts in the bar at once: every item and its clock, and with them the look of the bar's menus.
        // Off (as it comes), the bar is GNOME's. The bar's colour is its own switch, which this leaves alone.
        const bar = new Adw.PreferencesGroup({title: 'Top Bar'});
        const whole = new Adw.SwitchRow({title: 'Isle’s top bar',
            subtitle: 'Turns on every item and the clock below, and gives the bar’s menus the island’s look. Off, the top bar stays as GNOME has it'});
        const PARTS = ['top-bar-menu', 'top-bar-app', 'top-bar-window', 'top-bar-workspaces', 'top-bar-assistant'];
        const wholeOn = () => settings.get_boolean('top-bar-items') || settings.get_string('top-bar-clock') !== 'off';
        let setting = false;
        const wholeSync = () => {
            if (!setting && whole.active !== wholeOn())
                whole.active = wholeOn();
        };
        whole.connect('notify::active', () => {
            const on = whole.active;
            if (setting || on === wholeOn())
                return;
            // They are set one after another: the switch is not read back from them until all are.
            setting = true;
            settings.set_boolean('top-bar-items', on);
            // On: the whole of it, whatever was turned off one by one before.
            if (on)
                PARTS.forEach(key => settings.set_boolean(key, true));
            settings.set_string('top-bar-clock', on ? 'right' : 'off');
            setting = false;
        });
        const wholeChanged = ['top-bar-items', 'top-bar-clock'].map(key => settings.connect(`changed::${key}`, wholeSync));
        window.connect('close-request', () => {
            wholeChanged.forEach(id => settings.disconnect(id));
            return false;
        });
        wholeSync();
        bar.add(switchRow(settings, 'standalone-island', 'Hide the top bar',
            'Let windows fill the screen and open Quick Settings from the island. Panel indicators will be hidden.'));
        bar.add(whole);
        colour.add(switchRow(settings, 'top-bar-color', 'Colour the top bar',
            'Turn off to let your theme or another extension style the bar'));
        const tone = choiceRow(settings, 'top-bar-tone', 'Colour', 'Black with white text, or white with dark text', [
            ['dark', 'Black'],
            ['light', 'White'],
        ]);
        settings.bind('top-bar-color', tone, 'sensitive', Gio.SettingsBindFlags.GET);
        colour.add(tone);
        colour.add(topBarRow(settings, window));
        colour.add(blackBesideWindowsRow(settings, window));
        colour.add(darkTextRow(settings, window));
        controlledByBlur(settings, window, [colour]);

        const items = new Adw.PreferencesGroup({
            title: 'Items',
            description: 'Isle’s own, left and right of the island. Other extensions’ items stay as they are; those with no room wait behind “+n”.',
        });
        items.add(switchRow(settings, 'top-bar-items', 'Show the items', 'The five below. Off, only the clock, or nothing, of Isle’s is in the bar'));
        for (const [key, title, subtitle] of [
            ['top-bar-menu', 'Isle menu', 'Isle Settings, Lock, Suspend, Restart and Power Off'],
            ['top-bar-app', 'App name', 'The app in use; click for its windows and Quit'],
            ['top-bar-window', 'Window menu', 'Minimize, Maximize, Tile, Move to Workspace and Close'],
            ['top-bar-workspaces', 'Workspaces', 'A dot each: click or scroll to switch. Takes the place of GNOME’s'],
            ['top-bar-assistant', 'Assistant', 'A sparkle beside the clock that opens Isle’s assistant'],
        ]) {
            const row = switchRow(settings, key, title, subtitle);
            settings.bind('top-bar-items', row, 'sensitive', Gio.SettingsBindFlags.GET);
            items.add(row);
        }

        const clock = new Adw.PreferencesGroup({title: 'Top Bar Clock'});
        clock.add(choiceRow(settings, 'top-bar-clock', 'Clock in the top bar',
            'At the left or right end of the bar. Click it to open the calendar', [
                ['off', 'Off'],
                ['left', 'Left'],
                ['right', 'Right'],
            ]));
        clock.add(barClockShowsRow(settings));
        const both = switchRow(settings, 'island-clock-with-bar', 'Keep the island’s clock too',
            'Turn off for the time only once, in the top bar, while it has a clock');
        clock.add(both);

        const dock = new Adw.PreferencesGroup({title: 'Dock'});
        const dockOn = switchRow(settings, 'dock', 'Isle’s dock', DOCK_ABOUT);
        const dockLook = choiceRow(settings, 'dock-look', 'Look', 'Black, glass that blurs what is behind it, or a colour of your own', [
            ['black', 'Black'],
            ['glass', 'Glass'],
            ['clear', 'Clear Glass'],
            ['crystal', 'Crystal'],
            ['color', 'Colour'],
        ]);
        const dockGlass = glassRow(settings, window, 'dock-tint', 'dock-look');
        const dockColor = dockColorRow(settings, window);
        const dockOpacity = Adw.SpinRow.new_with_range(0, 100, 5);
        dockOpacity.title = 'Opacity';
        dockOpacity.subtitle = 'Under 100% the dock blurs what is behind it';
        settings.bind('dock-opacity', dockOpacity, 'value', Gio.SettingsBindFlags.DEFAULT);
        const autoHide = choiceRow(settings, 'dock-auto-hide', 'Auto-hide',
            'Windows get its place; rest the pointer on the bottom edge to bring it up', [
                ['off', 'Off'],
                ['overlap', 'When a window covers it'],
                ['always', 'Always'],
            ]);
        const magnify = switchRow(settings, 'dock-magnify', 'Magnify under the pointer',
            'Icons grow from their foot as the pointer passes; the dock keeps its length');
        const trash = switchRow(settings, 'dock-trash', 'Trash', 'At the end of the dock: a click opens it');
        for (const row of [dockOn, dockLook, dockGlass, dockColor, dockOpacity, autoHide, magnify, trash])
            dock.add(row);
        controlledByBlur(settings, window, [dockLook, dockGlass, dockColor, dockOpacity], 'dock');
        // The colour and how solid it is: only with the look that uses them.
        const ownColour = () => {
            dockColor.visible = dockOpacity.visible = settings.get_string('dock-look') === 'color';
        };
        const lookChanged = settings.connect('changed::dock-look', ownColour);
        window.connect('close-request', () => {
            settings.disconnect(lookChanged);
            return false;
        });
        ownColour();

        const sync = () => {
            const standalone = settings.get_boolean('standalone-island');
            hidden.visible = standalone;
            whole.sensitive = !standalone;
            for (const group of [colour, items, clock])
                group.sensitive = !standalone;
            both.sensitive = settings.get_string('top-bar-clock') !== 'off' && settings.get_boolean('island-clock');
            // Off for another extension's panel, the dock still takes the switch: it shows once that is gone.
            dockOn.subtitle = settings.get_string('dock-blocked') ? DOCK_BLOCKED : DOCK_ABOUT;
            autoHide.sensitive = magnify.sensitive = settings.get_boolean('dock');
        };
        const changed = ['standalone-island', 'top-bar-clock', 'island-clock', 'dock', 'dock-blocked'].map(key => settings.connect(`changed::${key}`, sync));
        window.connect('close-request', () => {
            changed.forEach(id => settings.disconnect(id));
            return false;
        });
        sync();
        const overview = new Adw.PreferencesGroup({title: 'Overview'});
        overview.add(switchRow(settings, 'overview-blur', 'Blur the overview’s background',
            'Behind Activities, your wallpaper blurred in place of the plain grey. Blurred once, not every frame; left to Blur My Shell while that is on'));
        for (const group of [bar, hidden, items, clock, colour, dock, overview])
            page.add(group);
        return page;
    }

    // How the player and the closed island's bars show a song; the alert for a new song is with the other alerts.
    _addMusic(page, settings) {
        const music = new Adw.PreferencesGroup({title: 'Music'});
        music.add(switchRow(settings, 'album-covers', 'Album covers', 'Off, a music note in their place'));
        music.add(switchRow(settings, 'lyrics-online', 'Lyrics', 'Look up the playing song’s lyrics on LRCLIB'));
        const netease = switchRow(settings, 'lyrics-netease', 'Lyrics from NetEase too',
            'When LRCLIB has none; sends the song’s title and artist to music.163.com');
        settings.bind('lyrics-online', netease, 'sensitive', Gio.SettingsBindFlags.GET);
        music.add(netease);
        music.add(seekbarWaveRow(settings));
        music.add(cavaRow(settings, 'bars-follow-music', 'Bars move with the music',
            'The closed island’s bars rise with the song, from cava, only while they show'));
        page.add(music);
    }

    // What a focus session does besides counting. Its lengths, how many sessions make a round and what starts on
    // its own are set on the Timer page itself (More), so the timer is set in one place.
    _addTimer(page, settings) {
        const group = new Adw.PreferencesGroup({
            title: 'Timer',
            description: 'Its lengths, sessions and what starts on its own are set on the Timer page, under More.',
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

/** A switch that is off while `value` is in the list `key`, of what the user left out. */
function listedRow(settings, key, value, title, subtitle) {
    const row = new Adw.SwitchRow({title, subtitle});
    const sync = () => (row.active = !settings.get_strv(key).includes(value));
    sync();
    const changed = settings.connect(`changed::${key}`, sync);
    row.connect('destroy', () => settings.disconnect(changed));
    row.connect('notify::active', () => {
        const others = settings.get_strv(key).filter(other => other !== value);
        const list = row.active ? others : [...others, value];
        if (list.length !== settings.get_strv(key).length)
            settings.set_strv(key, list);
    });
    return row;
}

/** The AI agents isled found installed: `{provider, title, subtitle, hooked, accounts}` each. */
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
        {provider: 'opencode', title: 'OpenCode', subtitle: 'Allow or deny, and when it is done · from its next start'},
    ].filter(({provider}) => agents[provider]?.found).map(agent => ({...agent, hooked: Boolean(agents[agent.provider].hooked),
        accounts: agents[agent.provider].accounts ?? []}));
}

const BLUR_MY_SHELL = 'blur-my-shell@aunetx';
const CONTROLLED = 'Controlled by Blur My Shell';
const DOCK_ABOUT = 'GNOME’s dash at the bottom of the screen: same apps, order and menus';
const DOCK_BLOCKED = 'Off for now: another extension has replaced the top bar. It shows once that is turned off';
/** An extension's state as GNOME's Extensions service gives it: enabled and running. */
const EXTENSION_ACTIVE = 1;

/** "Follow Blur My Shell": the island, Isle's bar menus and its dock take Blur My Shell's blur and colour, and the bar
 * is left to it. Not shown while Blur My Shell is not installed; out of reach, and saying why, while it is turned off; kept current as
 * that changes with Settings open. */
function followRow(settings, window) {
    const about = 'Island, top bar and dock use its colour and blur';
    const row = new Adw.SwitchRow({title: 'Follow Blur My Shell', subtitle: about});
    let writing = false;
    const show = () => {
        writing = true;
        row.active = row.sensitive && settings.get_boolean('follow-blur-my-shell');
        writing = false;
    };
    row.connect('notify::active', () => {
        if (!writing && row.active !== settings.get_boolean('follow-blur-my-shell'))
            settings.set_boolean('follow-blur-my-shell', row.active);
    });
    const changed = settings.connect('changed::follow-blur-my-shell', show);
    const cancellable = new Gio.Cancellable();
    const service = 'org.gnome.Shell.Extensions';
    const path = '/org/gnome/Shell/Extensions';
    let bus = null, listening = 0;
    const apply = state => {
        // null: the service did not answer, and the switch is left to be tried.
        // Not installed: not shown at all.
        row.visible = state !== undefined;
        row.sensitive = state === null || state === EXTENSION_ACTIVE;
        row.subtitle = state === null || state === EXTENSION_ACTIVE ? about
            : state === undefined ? 'Blur My Shell is not installed' : 'Blur My Shell is turned off: turn it on in Extensions first';
        show();
    };
    const look = () => bus.call(service, path, service, 'GetExtensionInfo', new GLib.Variant('(s)', [BLUR_MY_SHELL]),
        new GLib.VariantType('(a{sv})'), Gio.DBusCallFlags.NONE, 2000, cancellable, (connection, result) => {
            try {
                const info = connection.call_finish(result).get_child_value(0).recursiveUnpack();
                apply(info.state);
            } catch {
                if (!cancellable.is_cancelled())
                    apply(null);
            }
        });
    try {
        bus = Gio.DBus.session;
        listening = bus.signal_subscribe(service, service, 'ExtensionStateChanged', path, null, Gio.DBusSignalFlags.NONE,
            (_bus, _sender, _path, _iface, _signal, parameters) => parameters.get_child_value(0).unpack() === BLUR_MY_SHELL && look());
        look();
    } catch {
        apply(null);
    }
    window.connect('close-request', () => {
        cancellable.cancel();
        settings.disconnect(changed);
        if (listening)
            bus.signal_unsubscribe(listening);
        return false;
    });
    show();
    return row;
}

/** `widgets` (rows, or a whole group) are out of reach and say "Controlled by Blur My Shell" while Isle follows it;
 * what they were set to is kept, and applies again once it does not. `usable`: a switch they also need on. */
function controlledByBlur(settings, window, widgets, usable = null) {
    const own = widgets.map(widget => ('subtitle' in widget ? widget.subtitle : widget.description) ?? '');
    const sync = () => {
        const followed = settings.get_boolean('follow-blur-my-shell');
        widgets.forEach((widget, index) => {
            widget.sensitive = !followed && (!usable || settings.get_boolean(usable));
            const text = followed ? CONTROLLED : own[index];
            if ('subtitle' in widget)
                widget.subtitle = text;
            else
                widget.description = text;
        });
    };
    const changed = ['follow-blur-my-shell', ...usable ? [usable] : []].map(key => settings.connect(`changed::${key}`, sync));
    window.connect('close-request', () => {
        changed.forEach(id => settings.disconnect(id));
        return false;
    });
    sync();
}

/** The dock's own colour (dock-color, #rrggbb), picked from a swatch on the row. */
function dockColorRow(settings, window) {
    const row = new Adw.ActionRow({title: 'Colour', subtitle: 'The dock’s own colour'});
    const button = new Gtk.ColorDialogButton({dialog: new Gtk.ColorDialog({title: 'Dock colour', with_alpha: false}),
        valign: Gtk.Align.CENTER});
    row.add_suffix(button);
    row.activatable_widget = button;
    const hex = ({red, green, blue}) => `#${[red, green, blue].map(v => Math.round(v * 255).toString(16).padStart(2, '0')).join('')}`;
    let syncing = false;
    const sync = () => {
        const rgba = new Gdk.RGBA();
        if (!rgba.parse(settings.get_string('dock-color')))
            rgba.parse('#000000');
        syncing = true;
        button.rgba = rgba;
        syncing = false;
    };
    button.connect('notify::rgba', () => {
        if (!syncing && hex(button.rgba) !== settings.get_string('dock-color'))
            settings.set_string('dock-color', hex(button.rgba));
    });
    const changed = settings.connect('changed::dock-color', sync);
    window.connect('close-request', () => {
        settings.disconnect(changed);
        return false;
    });
    sync();
    return row;
}

/** A switch bound to a boolean key. */
function switchRow(settings, key, title, subtitle) {
    const row = new Adw.SwitchRow({title, subtitle});
    settings.bind(key, row, 'active', Gio.SettingsBindFlags.DEFAULT);
    return row;
}

function blurMyShellRow(settings, cancellable) {
    const row = switchRow(settings, 'blur-my-shell', 'Blur pill with Blur My Shell',
        'Use Blur My Shell’s Popups pipeline for Glass and Clear Glass pills');
    let bus;
    try {
        bus = Gio.DBus.session;
    } catch {
        return row;
    }
    const extensions = 'org.gnome.Shell.Extensions';
    bus.call(extensions, '/org/gnome/Shell/Extensions', extensions, 'GetExtensionInfo',
        new GLib.Variant('(s)', ['blur-my-shell@aunetx']), new GLib.VariantType('(a{sv})'),
        Gio.DBusCallFlags.NONE, 2000, cancellable, (connection, result) => {
            let info;
            try {
                info = connection.call_finish(result).get_child_value(0);
            } catch {
                // A failed lookup leaves the switch editable.
                return;
            }
            if (!cancellable.is_cancelled() && info.n_children() === 0) {
                // Not shown; the saved choice is kept for when Blur My Shell is installed.
                row.visible = false;
                Gio.Settings.unbind(row, 'active');
                row.active = false;
                row.sensitive = false;
                row.subtitle = 'Requires Blur My Shell';
            }
        });
    return row;
}

/** How long the island takes to open and close, from snappy to slow, in steps of 50 ms. */
function motionRow(settings) {
    const key = 'island-motion-ms';
    const [, range] = settings.settings_schema.get_key(key).get_range().recursiveUnpack();
    const usual = settings.get_default_value(key).unpack();
    const row = new Adw.ActionRow({title: 'Open and close speed'});
    const scale = new Gtk.Scale({
        adjustment: new Gtk.Adjustment({lower: range[0], upper: range[1], step_increment: 50, page_increment: 150}),
        draw_value: false, width_request: 150, valign: Gtk.Align.CENTER,
    });
    scale.add_mark(usual, Gtk.PositionType.BOTTOM, null);
    const ends = new Gtk.Box({spacing: 6, valign: Gtk.Align.CENTER});
    ends.append(new Gtk.Label({label: 'Snappy', css_classes: ['dim-label', 'caption']}));
    ends.append(scale);
    ends.append(new Gtk.Label({label: 'Slow', css_classes: ['dim-label', 'caption']}));
    row.add_suffix(ends);
    row.activatable_widget = scale;
    const step = () => Math.round(scale.get_value() / 50) * 50;
    let syncing = false;
    const sync = () => {
        const value = settings.get_int(key);
        // The knob stays under the pointer: moved only for a change from elsewhere.
        if (step() !== value) {
            syncing = true;
            scale.set_value(value);
            syncing = false;
        }
        row.subtitle = `${(value / 1000).toFixed(2)} s${value === usual ? ', as Isle comes' : ''}`;
    };
    scale.connect('value-changed', () => {
        if (!syncing && settings.get_int(key) !== step())
            settings.set_int(key, step());
    });
    const changed = settings.connect(`changed::${key}`, sync);
    row.connect('destroy', () => settings.disconnect(changed));
    sync();
    return row;
}

/** How dark the Glass look is, Clear to Dark; shown only while the island is glass (or, with `key` and `look` the
 * dock's, while the dock is). */
function glassRow(settings, window, key = 'glass-tint', look = 'island-theme') {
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
        if (settings.get_int(key) !== value)
            settings.set_int(key, value);
    });
    const sync = () => {
        const value = settings.get_int(key);
        if (Math.round(scale.get_value() / 5) * 5 !== value) {
            syncing = true;
            scale.set_value(value);
            syncing = false;
        }
        describe(value);
        row.visible = settings.get_string(look) === 'glass';
    };
    const changed = [key, look].map(key => settings.connect(`changed::${key}`, sync));
    window.connect('close-request', () => {
        changed.forEach(id => settings.disconnect(id));
        return false;
    });
    sync();
    return row;
}

/** The top bar beside the island, from glass to black, on a slider. */
function topBarRow(settings, window) {
    const row = new Adw.ActionRow({title: 'Opacity'});
    const scale = new Gtk.Scale({
        adjustment: new Gtk.Adjustment({lower: 0, upper: 100, step_increment: 5, page_increment: 25}),
        draw_value: false, width_request: 150, valign: Gtk.Align.CENTER,
    });
    scale.add_mark(50, Gtk.PositionType.BOTTOM, null);
    const ends = new Gtk.Box({spacing: 6, valign: Gtk.Align.CENTER});
    ends.append(new Gtk.Label({label: 'Glass', css_classes: ['dim-label', 'caption']}));
    ends.append(scale);
    const full = new Gtk.Label({css_classes: ['dim-label', 'caption']});
    ends.append(full);
    row.add_suffix(ends);
    const light = () => settings.get_string('top-bar-tone') === 'light';
    row.activatable_widget = scale;
    // Unset, the older Glass or Black choice says (as TopBar.opacity in shell.js).
    const current = () => settings.get_user_value('top-bar-opacity') ? settings.get_int('top-bar-opacity')
        : settings.get_string('top-bar-style') === 'black' ? 100 : 0;
    const describe = value => {
        full.label = light() ? 'White' : 'Black';
        row.subtitle = value <= 0 ? 'See-through glass' : light() ? `${value}% white`
            : value >= 100 ? 'The island blends into the bar' : `${value}% black`;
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
    const changed = ['top-bar-opacity', 'top-bar-style', 'top-bar-color', 'top-bar-tone'].map(key => settings.connect(`changed::${key}`, sync));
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

/** Whether a see-through bar's text turns dark on a light wallpaper; only for a bar that shows the wallpaper. */
function darkTextRow(settings, window) {
    const row = switchRow(settings, 'top-bar-dark-text', 'Dark text on a light wallpaper',
        'A see-through top bar’s text and icons turn dark while the wallpaper behind them is light');
    // As TopBar.opacity and SHADOW_BELOW in shell.js.
    const sync = () => {
        const opacity = settings.get_user_value('top-bar-opacity') ? settings.get_int('top-bar-opacity')
            : settings.get_string('top-bar-style') === 'black' ? 100 : 0;
        row.sensitive = opacity < 50 && settings.get_boolean('top-bar-color');
    };
    const changed = ['top-bar-opacity', 'top-bar-style', 'top-bar-color'].map(key => settings.connect(`changed::${key}`, sync));
    window.connect('close-request', () => {
        changed.forEach(id => settings.disconnect(id));
        return false;
    });
    sync();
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
    ['home', 'Home', 'go-home-symbolic', 'The cards you pick under Home below; the island opens on it'],
    ['music', 'Music', 'audio-x-generic-symbolic', 'The player and lyrics, and the song in the closed island'],
    ['notifications', 'Notifications', 'preferences-system-notifications-symbolic', 'The list to look back at, and its unread dot; alerts show either way'],
    ['focus', 'Timer', 'alarm-symbolic', 'Pomodoro focus sessions and breaks'],
    ['reminders', 'Reminders', 'object-select-symbolic', 'Your to-do list'],
    ['shelf', 'Shelf', 'edit-paste-symbolic', 'Clipboard history (Super+V), the files tray and sharing with a phone'],
    ['calendar', 'Calendar', 'x-office-calendar-symbolic', 'The month, its events and world clocks'],
];

/** The pages a shortcut of their own may open from anywhere, as the controller's SHORTCUT_PAGES, with their names. */
const SHORTCUT_PAGES = [...PAGES.filter(([name]) => name !== 'home').map(([name, title, iconName]) => [name, title, iconName]),
    ['apps', 'Apps', 'view-app-grid-symbolic'], ['devices', 'Devices', 'bluetooth-active-symbolic'],
    ['agents', 'Agents', 'utilities-terminal-symbolic'],
    ['usage', 'AI Usage', 'power-profile-performance-symbolic'],
    ['system', 'System Monitor', 'computer-symbolic']];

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
 * that page lets Super+V go to the other one (Clipboard, or Calendar); given Super+V, it takes it from the other. */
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
    const group = new Adw.PreferencesGroup({title: 'Tabs',
        description: 'The open island’s tabs, top here is left there. Use the arrows to reorder them and the switches to hide the ones you don’t use.'});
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
    // The Agents, Apps, Devices and Usage pages' own switches, here too, so every tab is in one place.
    const apps = switchRow(settings, 'app-usage', 'Apps', 'Time spent in each app, kept on this computer for 30 days');
    apps.add_prefix(new Gtk.Image({icon_name: 'view-app-grid-symbolic'}));
    const devices = switchRow(settings, 'devices-page', 'Devices',
        'Connected Bluetooth devices and their battery; its tab shows while one is connected');
    devices.add_prefix(new Gtk.Image({icon_name: 'bluetooth-active-symbolic'}));
    const agents = switchRow(settings, 'agent-sessions', 'Agents', 'What your coding agents are doing; its tab shows while one is open');
    agents.add_prefix(new Gtk.Image({icon_name: 'utilities-terminal-symbolic'}));
    const usage = switchRow(settings, 'usage-enabled', 'AI Usage', 'Your AI plans’ limits, and warnings as one nears its end');
    usage.add_prefix(new Gtk.Image({icon_name: 'power-profile-performance-symbolic'}));
    // Only its switch goes grey: its tab can still be moved meanwhile.
    if (!usageProviders(settings).length) {
        lockSwitch(usage, true);
        usage.subtitle = 'Sign in to an AI app (Claude Code, Codex, Grok, OpenCode…) to see your plan';
    }
    const system = switchRow(settings, 'system-enabled', 'System Monitor', 'Live CPU, GPU, memory and network usage');
    system.add_prefix(new Gtk.Image({icon_name: 'computer-symbolic'}));
    // Not a page but the ✦ beside the tabs: turning it off is how to use Isle without any AI.
    const assistant = switchRow(settings, 'voice-assistant', 'AI Assistant', 'The ✦ in the open island and its shortcut');
    assistant.add_prefix(new Gtk.Image({icon_name: 'audio-input-microphone-symbolic'}));

    // Every page's row by name, each with arrows to move its tab; laid out in the tabs' order, the assistant last.
    const byName = new Map([...rows, ['agents', agents], ['apps', apps], ['devices', devices], ['usage', usage], ['system', system]]);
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

/** The pages whose tab has a switch of its own, by the key that turns it on (the others go by `hidden-pages`). */
const TAB_KEYS = {apps: 'app-usage', devices: 'devices-page', usage: 'usage-enabled', system: 'system-enabled'};

/** A switch per page that can have a card on Home (`home-cards`), grey while the page has no tab; then how the System
 * card looks. */
function homeCardsGroup(settings, window) {
    const group = new Adw.PreferencesGroup({title: 'Home', description: 'What Home shows. Pick fewer for a cleaner island.'});
    const rows = SHORTCUT_PAGES.filter(([name]) => CARD_PAGES.includes(name)).map(([name, title]) => {
        const row = new Adw.SwitchRow({title});
        row.connect('notify::active', () => {
            const cards = settings.get_strv('home-cards');
            if (cards.includes(name) !== row.active)
                settings.set_strv('home-cards', row.active ? [...cards, name] : cards.filter(key => key !== name));
        });
        group.add(row);
        return [name, row];
    });
    const systemLook = choiceRow(settings, 'system-card-look', 'System card',
        'CPU and memory as bars, or CPU, GPU, memory and disk as small rings', [['bars', 'Bars'], ['tiles', 'Tiles']]);
    group.add(systemLook);
    const sync = () => {
        const cards = settings.get_strv('home-cards');
        const hidden = settings.get_strv('hidden-pages');
        for (const [name, row] of rows) {
            row.active = cards.includes(name);
            row.sensitive = TAB_KEYS[name] ? settings.get_boolean(TAB_KEYS[name]) : !hidden.includes(name);
        }
        systemLook.sensitive = cards.includes('system') && settings.get_boolean(TAB_KEYS.system);
    };
    const changed = ['home-cards', 'hidden-pages', ...Object.values(TAB_KEYS)]
        .map(key => settings.connect(`changed::${key}`, sync));
    window.connect('close-request', () => {
        changed.forEach(id => settings.disconnect(id));
        return false;
    });
    sync();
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

/** Which numbers the System page shows, and how often it samples them; its switch is with the other pages. */
function systemMonitorGroup(settings) {
    const group = new Adw.PreferencesGroup({title: 'System Monitor'});
    const rows = [
        switchRow(settings, 'system-cpu', 'CPU', 'Combined use across all processors, and their temperature'),
        switchRow(settings, 'system-gpu', 'GPU', 'Use as AMD, Intel or NVIDIA graphics report it'),
        switchRow(settings, 'system-memory', 'Memory', 'Used and total RAM, and its share'),
        switchRow(settings, 'system-network', 'Network', 'Download and upload speeds'),
        switchRow(settings, 'system-network-graph', 'Graphs', 'Each card\'s last minute as a small graph'),
        spinRow(settings, 'system-interval', 'Refresh interval', 'Seconds between samples while the page is open', 1, 10),
    ];
    for (const row of rows) {
        settings.bind('system-enabled', row, 'sensitive', Gio.SettingsBindFlags.GET);
        group.add(row);
    }
    return group;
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

/** The accounts' tasks: one switch for all, one a list, and how they show. */
function remindersGroups(settings, window) {
    const main = new Adw.PreferencesGroup({title: 'Reminders'});
    main.add(switchRow(settings, 'online-tasks', 'Tasks from your accounts',
        'Google, Nextcloud and others in GNOME’s Online Accounts, beside your reminders'));
    main.add(switchRow(settings, 'super-productivity', 'Super Productivity',
        'Its projects beside your reminders, with its timer'));
    const lists = new Adw.PreferencesGroup({title: 'Task lists', visible: false});
    let rows = [];
    let sources = [];
    let all = false;
    let gone = false;
    const show = () => {
        rows.forEach(row => lists.remove(row));
        rows = [];
        const chosen = settings.get_strv('task-lists');
        // A calendar says nothing of whether it holds tasks: put away unless chosen, or asked for.
        const quiet = sources.filter(({id, calendar}) => calendar && !chosen.includes(id));
        for (const {id, name, account, color} of sources.filter(source => all || !quiet.includes(source))) {
            const row = new Adw.SwitchRow({title: name, subtitle: account, use_markup: false, active: chosen.includes(id)});
            const dot = new Gtk.Label({use_markup: true, label: `<span foreground="${readable(color)}">●</span>`,
                accessible_role: Gtk.AccessibleRole.PRESENTATION});
            row.add_prefix(dot);
            row.list = id;
            row.connect('notify::active', () => {
                const rest = settings.get_strv('task-lists').filter(each => each !== id);
                settings.set_strv('task-lists', row.active ? [...rest, id] : rest);
            });
            rows.push(row);
        }
        // Chosen once, its account removed since: a way to be rid of it.
        for (const id of chosen.filter(each => !sources.some(source => source.id === each))) {
            const row = new Adw.ActionRow({title: 'Removed list', subtitle: 'It is no longer in your accounts'});
            row.list = id;
            row.add_suffix(removeButton(() => settings.set_strv('task-lists', settings.get_strv('task-lists').filter(each => each !== id)), 'Remove the list'));
            rows.push(row);
        }
        if (quiet.length) {
            const more = new Adw.ActionRow({title: all ? 'Calendars' : quiet.length === 1 ? '1 calendar' : `${quiet.length} calendars`,
                subtitle: 'Their events are on the Calendar page; some hold tasks too'});
            const button = new Gtk.Button({label: all ? 'Hide' : 'Show', valign: Gtk.Align.CENTER});
            button.connect('clicked', () => {
                all = !all;
                show();
            });
            more.add_suffix(button);
            rows.push(more);
        }
        if (!sources.length)
            rows.push(new Adw.ActionRow({title: 'No task lists found', subtitle: 'Add an account in GNOME’s Settings, under Online Accounts'}));
        rows.forEach(row => lists.add(row));
    };
    const into = choiceRow(settings, 'task-list-default', 'New reminders go to', 'Unless you are looking into another list', []);
    /** The lists turned on, each a place for new reminders. */
    const offer = () => {
        const online = settings.get_boolean('online-tasks');
        const projects = settings.get_boolean('super-productivity');
        const chosen = settings.get_strv('task-lists');
        const on = online ? sources.filter(({id}) => chosen.includes(id)) : [];
        const choices = [['', 'Automatic'], ['local', 'This computer'],
            // Two accounts' lists of one name are told apart by whose they are.
            ...on.map(({id, name, account}) => [id, on.filter(each => each.name === name).length > 1 ? `${name} · ${account}` : name])];
        // Its projects are behind its token, not for Settings to ask for.
        if (projects)
            choices.push(['sp:INBOX_PROJECT', 'Super Productivity’s Inbox']);
        const now = settings.get_string('task-list-default');
        if (!choices.some(([id]) => id === now))
            choices.push([now, 'A list that is off']);
        into.offer(choices);
        into.visible = online || projects;
    };
    // Asked for once they are on, never before.
    const sync = () => {
        lists.visible = settings.get_boolean('online-tasks');
        offer();
        if (!lists.visible)
            return;
        Gio.DBus.session.call(DAEMON, DAEMON_PATH, TASKS_INTERFACE, 'Sources', null, new GLib.VariantType('(s)'),
            Gio.DBusCallFlags.NONE, -1, null, (conn, result) => {
                try {
                    sources = JSON.parse(conn.call_finish(result).deepUnpack()[0]);
                } catch (e) {
                    // Not known, so nothing is said of the lists there are.
                    console.warn(`Isle: could not ask for the task lists: ${e.message}`);
                    return;
                }
                if (!gone) {
                    show();
                    offer();
                }
            });
    };
    // Isle fills the lists in as the switch is turned on: they show then. A switch here changes them too, and its row
    // stays, or it would go from under the pointer.
    const handlers = [
        settings.connect('changed::online-tasks', sync),
        settings.connect('changed::super-productivity', offer),
        settings.connect('changed::task-lists', () => {
            const chosen = settings.get_strv('task-lists');
            const shown = rows.filter(row => row.list && (row.active ?? true)).map(row => row.list);
            if (chosen.length !== shown.length || chosen.some(id => !shown.includes(id)))
                show();
            offer();
        }),
    ];
    window.connect('close-request', () => {
        gone = true;
        handlers.splice(0).forEach(id => settings.disconnect(id));
        return false;
    });
    sync();
    const look = new Adw.PreferencesGroup();
    look.add(into);
    look.add(choiceRow(settings, 'tasks-layout', 'Layout', 'Automatic: one list, or lists beside the tasks with several accounts or projects',
        [['auto', 'Automatic'], ['list', 'One list'], ['split', 'Lists and tasks'], ['cards', 'Cards']]));
    look.add(choiceRow(settings, 'tasks-show', 'Tasks to show', 'Today includes what is overdue, and reminders without a day',
        [['today', 'Today'], ['all', 'All']]));
    const timer = choiceRow(settings, 'tasks-timer', 'Timer when closed', 'The task Super Productivity is timing, on the closed island',
        [['time', 'Time only'], ['title', 'Title and time'], ['off', 'Off']]);
    settings.bind('super-productivity', timer, 'visible', Gio.SettingsBindFlags.GET);
    look.add(timer);
    look.add(switchRow(settings, 'tasks-count', 'Count when closed', 'How many are left, beside the closed island’s clock'));
    return [main, superProductivityGroup(settings, window), lists, look];
}

/** Super Productivity's access token, kept in the keyring, where isled reads it (its `tasks/sp/token.rs`): never in Isle's
 * settings, which any app can read. */
function superProductivityGroup(settings, window) {
    const group = new Adw.PreferencesGroup({
        title: 'Super Productivity',
        description: 'In Super Productivity, open Settings → General and scroll down to Misc Settings. Turn on the local REST API there, copy its access token and paste it here.',
    });
    settings.bind('super-productivity', group, 'visible', Gio.SettingsBindFlags.GET);
    let gone = false;
    window.connect('close-request', () => {
        gone = true;
        return false;
    });
    // Asked for by itself: without libsecret's bindings the rest of Settings opens all the same.
    import('gi://Secret').then(({default: Secret}) => {
        if (gone)
            return;
        const item = {service: 'super-productivity'};
        const schema = Secret.Schema.new('io.github.zickrian.isle.Token', Secret.SchemaFlags.NONE,
            {service: Secret.SchemaAttributeType.STRING});
        const row = new Adw.PasswordEntryRow({title: 'Access token', show_apply_button: true});
        const say = title => window.add_toast(new Adw.Toast({title}));
        const saved = new Adw.ActionRow({title: 'Access token saved', subtitle: 'In your keyring', visible: false});
        // One or the other: another token is put in once the saved one is removed.
        const sync = there => {
            saved.visible = there;
            row.visible = !there;
        };
        row.connect('apply', () => {
            const token = row.text.trim();
            // As isled takes it (its `is_token`).
            if (!/^[!-~]{1,200}$/.test(token)) {
                say('That is not an access token');
                return;
            }
            Secret.password_store(schema, item, Secret.COLLECTION_DEFAULT, 'Isle: Super Productivity', token, null, (_source, result) => {
                try {
                    Secret.password_store_finish(result);
                } catch (e) {
                    console.warn(`Isle: could not save the access token: ${e.message}`);
                    if (!gone)
                        say('Your keyring did not save it');
                    return;
                }
                if (gone)
                    return;
                row.text = '';
                sync(true);
            });
        });
        // Whether there is one, not what it is: nothing is unlocked for it.
        const look = then => Secret.password_search(schema, item, Secret.SearchFlags.NONE, null, (_source, result) => {
            try {
                const there = Secret.password_search_finish(result).length > 0;
                if (!gone) {
                    sync(there);
                    then?.(there);
                }
            } catch (e) {
                console.warn(`Isle: could not ask the keyring for the access token: ${e.message}`);
            }
        });
        saved.add_suffix(removeButton(() => Secret.password_clear(schema, item, null, (_source, result) => {
            try {
                Secret.password_clear_finish(result);
            } catch (e) {
                console.warn(`Isle: could not remove the access token: ${e.message}`);
                if (!gone)
                    say('Your keyring did not remove it');
                return;
            }
            // One in a locked keyring stays, with no error.
            if (!gone)
                look(there => there && say('Unlock your keyring to remove it'));
        }), 'Remove the access token'));
        group.add(saved);
        group.add(row);
        look();
    }).catch(e => {
        console.warn(`Isle: no libsecret: ${e.message}`);
        if (!gone)
            group.add(new Adw.ActionRow({title: 'The access token can’t be saved', subtitle: 'Install libsecret’s GObject bindings, then open Settings again'}));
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
        // As isled counts them: API keys and OAuth sign-ins, never an empty file.
        try {
            const [, bytes] = GLib.file_get_contents(GLib.build_filenamev([GLib.get_user_data_dir(), 'opencode', 'auth.json']));
            const auth = JSON.parse(new TextDecoder().decode(bytes)) ?? {};
            return Object.values(auth).some(entry => ['api', 'oauth'].includes(entry?.type));
        } catch {
            return false;
        }
    }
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
    const signedIn = GLib.file_test(GLib.build_filenamev([codexHome(), 'auth.json']), GLib.FileTest.EXISTS);
    const sessions = [[codexHome(), 'sessions'], [GLib.get_user_data_dir(), 'isle', 'codex', 'sessions']];
    if (signedIn || sessions.some(dir => GLib.file_test(GLib.build_filenamev(dir), GLib.FileTest.IS_DIR)))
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
    // Found as isled looks (usage/opencode.rs, usage/qwen.rs); whether a plan with a quota is behind it, isled says.
    const found = (dir, files) => files.some(file => GLib.file_test(GLib.build_filenamev([dir, file]), GLib.FileTest.EXISTS));
    if (found(GLib.build_filenamev([GLib.get_user_data_dir(), 'opencode']), ['auth.json', 'opencode.db'])) {
        providers.push({key: 'usage-opencode', title: 'OpenCode',
            subtitle: 'Shows once opencode is signed in to an OpenCode Go plan: its 5-hour, weekly and monthly limits'});
    } else {
        signedOut('usage-opencode', 'OpenCode', 'OpenCode');
    }
    const qwenHome = GLib.getenv('QWEN_HOME') || GLib.build_filenamev([GLib.get_home_dir(), '.qwen']);
    if (found(qwenHome, ['settings.json', 'subscription_credentials.json'])) {
        providers.push({key: 'usage-qwen', title: 'Qwen Code',
            subtitle: 'Shows once Qwen Code uses an Alibaba Cloud Token or Coding Plan, read with the Bailian CLI (bl)'});
    } else {
        signedOut('usage-qwen', 'Qwen Code', 'Qwen Code');
    }
    return providers;
}

/** The seekbar's wave, from cava: greyed out, saying so, while cava isn't installed (looked for each time
 * Settings open). */
function seekbarWaveRow(settings) {
    return cavaRow(settings, 'seekbar-wave', 'Seekbar moves with the music',
        'The played part swells as loud as the song, from cava, only while the player is open');
}

/** A switch for something drawn from cava: greyed out, saying so, while cava isn't installed. */
function cavaRow(settings, key, title, subtitle) {
    const row = switchRow(settings, key, title, subtitle);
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
    /** Has other choices from here on. */
    row.offer = next => {
        choices = next;
        syncing = true;
        row.model = Gtk.StringList.new(choices.map(([, label]) => label));
        sync();
    };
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
function removeButton(onClick, words = 'Remove the shortcut') {
    const button = new Gtk.Button({icon_name: 'window-close-symbolic', valign: Gtk.Align.CENTER,
        css_classes: ['flat', 'circular'], tooltip_text: words});
    button.update_property([Gtk.AccessibleProperty.LABEL], [words]);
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
