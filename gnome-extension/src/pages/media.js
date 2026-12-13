// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Now playing: cover on the left; title, artist, scrubber and controls beside it.
// With lyrics on, a wider island with synced lyrics on the right. See docs/product-spec.md, section 5.

import Clutter from 'gi://Clutter';
import GdkPixbuf from 'gi://GdkPixbuf';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import {CavaSource, cavaInstalled} from '../cava.js';
import {vividColorOfFile} from '../colors.js';
import {VERTICAL, iconSize, onUiScale, px, uiScale} from '../compat.js';
import {EXPANDED_WIDTH, LARGE_WIDTH, PAGE_HEIGHT} from '../expanded.js';
import * as Format from '../format.js';
import {SIZES, cardWidths} from '../homeRules.js';
import * as Playback from '../playback.js';
import {Art, Bars, Slider, fence, icon, iconButton, label, memoByFile, ownIcon, restsAt, setButtonIcon, setEnabled, smallCover, coverKey, underGear} from '../widgets.js';
import {LyricsPane} from './lyrics.js';
import {Page} from './page.js';

/** The cover beside the player: as tall as its column. Sizes in CSS pixels (see `px`). */
const ART_SIZE = 104;
/** The island widens to this while lyrics are shown. */
export const LYRICS_WIDTH = 720;
/** The lyrics fade in over the last this many px the island widens to them (see `uncover`). */
const UNCOVER_FADE = 24;
/** How often the elapsed time and scrubber move while playing. */
const PROGRESS_REFRESH_MS = 250;
/** The music bars' opacity while the song is paused, as on the closed island. */
const PAUSED_BARS_OPACITY = 110;

/** Lays its child out as wide as with the lyrics shown, also while laid out ahead behind the narrower
 * player (see `warmUp`): the lines wrap there once, not again in the first frame they show. */
const LyricsWidthLayout = GObject.registerClass(
class LyricsWidthLayout extends Clutter.LayoutManager {
    vfunc_get_preferred_width(container, forHeight) {
        return container.get_first_child().get_preferred_width(forHeight);
    }

    vfunc_get_preferred_height(container, forWidth) {
        return container.get_first_child().get_preferred_height(forWidth);
    }

    vfunc_allocate(container, box) {
        // The page is allocated before its children: its width now is the one it has.
        const page = container.get_parent().get_allocation_box().get_width();
        const wide = box.copy();
        wide.x2 += Math.max(0, px(container.get_parent()?._lyricsWidth ?? LYRICS_WIDTH) - page);
        container.get_first_child().allocate(wide);
    }
});

/** How much a cover may be enlarged to fill Home's music card (its 256 px copy, see `smallCover`, on the display's
 * pixels): past it a banner looks soft. */
const BANNER_ZOOM = 2.25;
/** The open page's padding above its contents (`.isle-page`): a card is the page's height less it. */
const PAGE_TOP = 6;

/** A cover's size, read from its file's header: `[width, height]`, or null. */
const coverSize = memoByFile(path => {
    const [format, width, height] = GdkPixbuf.Pixbuf.get_file_info(path);
    return format && width && height ? [width, height] : null;
});

/** Whether the cover at `path` fills Home's music card (`large` on Settings' Large) cleanly: its copy enlarged at
 * most BANNER_ZOOM to cover the card (cropped to fill, as Art draws it). A tall or tiny cover would not. */
function fillsCard(path, large) {
    const size = path ? coverSize(path) : null;
    if (!size)
        return false;
    const [width, height] = size;
    // The copy keeps within 256 px a side, never larger than the cover.
    const fit = Math.min(1, 256 / Math.max(width, height));
    const {page} = large ? SIZES.large : SIZES.standard;
    const [, music] = cardWidths('music', large);
    const scale = uiScale();
    return Math.max(music * scale / (width * fit), (page - PAGE_TOP) * scale / (height * fit)) <= BANNER_ZOOM;
}

/** The music page: the player, with lyrics or volume and outputs as its other modes. */
export const MediaPage = GObject.registerClass({
    Signals: {
        // `holdsOpen` changed.
        'hold-changed': {},
    },
}, class MediaPage extends Page {
    /** Builds all three layouts up front; only the mode's is shown. */
    _init(daemon, audio, settings, {height}) {
        super._init(daemon, {
            style_class: 'isle-page isle-media',
            layout_manager: new Clutter.BinLayout(),
            height,
        });
        this.name = 'music';
        this._audio = audio;
        this._settings = settings;
        // The seekbar's wave (#78): cava's levels to every scrubber; null puts back the plain line.
        this._cava = new CavaSource(levels => this._scrubbers.forEach(scrubber => (scrubber.levels = levels)));
        this._waveSetting = settings.connect('changed::seekbar-wave', () => {
            this._syncWaveLook();
            this._syncWave();
        });
        /** 'player', 'lyrics' or 'audio' (volume and outputs). */
        this._mode = 'player';
        /** The lyrics' pin (#62): the island stays open on them with the pointer away; see `holdsOpen`. */
        this._pinned = false;
        this._holding = false;
        this._tint = null;
        this._tintPath = null;
        // Each layout has its own copy of these; they update together.
        this._arts = [];
        this._badges = [];
        this._titles = [];
        this._artists = [];
        this._elapsed = [];
        this._remaining = [];
        this._scrubbers = [];
        this._playButtons = [];
        this._transports = [];
        /** The Home page's music card, once asked for (see `homeCard`), and whether Home shows it now. */
        this._card = null;
        this._homeShown = false;

        this._player = this._buildPlayer();
        this._lyricsLayout = this._buildLyricsLayout();
        this._audioLayout = this._buildAudioLayout();
        this._empty = this._buildEmpty();
        for (const child of [this._player, this._lyricsLayout, this._audioLayout, this._empty])
            this.add_child(child);
        fence(this);
        this._syncWaveLook();

        this.watch(['nowPlaying', 'lyrics'], () => this._update());
        // Left out of the island, it follows the songs again once it is back.
        this.connect('availability-changed', () => !this.hidden && this._update());
        this.watch(['players'], () => this._syncPlayers());
        // isled forgets it when it restarts (and a shell restarted while open left it on): told again.
        this._daemonHandlers.push(daemon.connect('appeared', (_daemon, name) => {
            if (name === 'media')
                this._syncWatching({again: true});
        }));
        this._audioIds = [
            audio.connect('changed', () => this._updateVolume()),
            audio.connect('outputs-changed', () => this._updateOutputs()),
        ];
        this._update();
        this._updateVolume();
        this._updateOutputs();
        this.connect('destroy', () => this._onDestroy());
    }

    /** A track, playing or paused, unless it is a browser's that is over. */
    get relevant() {
        return Playback.showsClosed(this.daemon.state.nowPlaying);
    }

    /** Lyrics' width: as much wider as the island is (Settings → Size). */
    get _lyricsWidth() {
        return LYRICS_WIDTH + (this.pageHeight > PAGE_HEIGHT ? LARGE_WIDTH - EXPANDED_WIDTH : 0);
    }

    /** Settings → Size: the cover as much larger as the page is taller, the lyrics as much wider as the island. */
    onPageHeight(height) {
        this._playerArt?.resize(Math.round(ART_SIZE * height / PAGE_HEIGHT / 2) * 2, 16);
        this.emit('width-changed');
    }

    /** Wider only with the lyrics open. */
    get preferredWidth() {
        return this._shown('lyrics') ? px(this._lyricsWidth) : null;
    }

    /** The cover's colour, behind the lyrics only. */
    get tint() {
        return this._shown('lyrics') ? this._tint : null;
    }

    /** Whether `mode` is on screen (the special modes need a track). */
    _shown(mode) {
        return this._mode === mode && Playback.hasTrack(this.daemon.state.nowPlaying);
    }

    // Building blocks; each layout has its own copy.

    /** Cover art with the playing app's icon on its corner. */
    _art(size, radius) {
        const art = new Art({size, radius});
        art.connect('shown', () => this._syncBadges());
        art.reactive = true;
        art.connect('button-release-event', () => {
            this.daemon.call('media', 'Raise');
            return Clutter.EVENT_STOP;
        });
        this._arts.push(art);

        const badgeIcon = new St.Icon({icon_size: iconSize(Math.min(22, Math.round(size * 0.3)))});
        const badge = new St.Bin({
            style_class: 'isle-app-badge',
            child: badgeIcon,
            x_expand: true,
            y_expand: true,
            x_align: Clutter.ActorAlign.END,
            y_align: Clutter.ActorAlign.END,
            visible: false,
        });
        // Sits over the corner, half outside it.
        onUiScale(badge, scale => badge.set_translation(5 * scale, 5 * scale, 0));
        this._badges.push({badge, icon: badgeIcon});

        // The badge expands to reach the corner; kept from spreading to the box, which would then take a
        // share of the row and pull the art and badge apart.
        const box = new St.Widget({
            layout_manager: new Clutter.BinLayout(),
            x_expand: false,
            y_expand: false,
            y_align: Clutter.ActorAlign.CENTER,
        });
        box.add_child(art);
        box.add_child(badge);
        return box;
    }

    /** Title over artist, each cut short with an ellipsis. */
    _texts(titleClass, artistClass) {
        const box = new St.BoxLayout({...VERTICAL, x_expand: true, y_align: Clutter.ActorAlign.CENTER, style_class: 'isle-player-texts'});
        const title = label('', titleClass);
        const artist = label('', artistClass);
        for (const text of [title, artist]) {
            text.clutter_text.ellipsize = Pango.EllipsizeMode.END;
            box.add_child(text);
        }
        this._titles.push(title);
        this._artists.push(artist);
        return box;
    }

    /** Elapsed time, scrubber and time left; letting go of the scrubber seeks. */
    _progress() {
        const row = new St.BoxLayout({style_class: 'isle-player-progress'});
        const elapsed = label('0:00', 'isle-time');
        const remaining = label('\u22120:00', 'isle-time isle-time-end');
        const scrubber = new Slider();
        scrubber.connect('released', (_slider, fraction) => {
            const length = this.daemon.state.nowPlaying?.length_us ?? 0;
            if (length > 0)
                this.daemon.call('media', 'SetPosition', Math.round(fraction * length));
        });
        row.add_child(elapsed);
        row.add_child(scrubber);
        row.add_child(remaining);
        this._elapsed.push(elapsed);
        this._remaining.push(remaining);
        this._scrubbers.push(scrubber);
        return row;
    }

    /** Previous, play or pause, and next. */
    _transport() {
        const row = new St.BoxLayout({style_class: 'isle-transport', y_align: Clutter.ActorAlign.CENTER});
        const play = iconButton('isle-play-symbolic', 'isle-button-flat isle-play',
            () => this.daemon.call('media', 'PlayPause'), {size: 22, accessibleName: 'Play or pause'});
        const previous = iconButton('isle-backward-symbolic', 'isle-button-flat',
            () => this.daemon.call('media', 'Previous'), {size: 18, accessibleName: 'Previous'});
        const next = iconButton('isle-forward-symbolic', 'isle-button-flat',
            () => this.daemon.call('media', 'Next'), {size: 18, accessibleName: 'Next'});
        for (const button of [previous, play, next])
            row.add_child(button);
        this._playButtons.push(play);
        this._transports.push({previous, play, next});
        return row;
    }

    /** A button switching to `mode` and back; while its mode is shown it is lit and its icon fills in. */
    _modeButton(mode, iconName, accessibleName, on) {
        return iconButton(on ? `${iconName}-fill` : iconName, `isle-button-flat isle-mode-toggle${on ? ' on' : ''}`,
            () => this._toggleMode(mode), {size: 18, accessibleName});
    }

    // Layouts.

    /** The standard view: cover beside title, mode buttons, progress and controls. */
    _buildPlayer() {
        const player = new St.BoxLayout({style_class: 'isle-player', x_expand: true, y_expand: true});
        player.add_child(this._art(ART_SIZE, 16));
        // The cover itself (`_art` gives it with its badge round it), resized with the page (`onPageHeight`).
        this._playerArt = this._arts[this._arts.length - 1];

        const column = new St.BoxLayout({...VERTICAL, x_expand: true, y_align: Clutter.ActorAlign.CENTER, style_class: 'isle-player-column'});
        // Title and artist, with lyrics and output as small buttons at the right.
        const head = new St.BoxLayout({style_class: 'isle-player-head'});
        const texts = this._texts('isle-track-title', 'isle-track-subtitle');
        texts.y_align = Clutter.ActorAlign.START;
        head.add_child(texts);
        const modes = new St.BoxLayout({style_class: 'isle-player-modes', y_align: Clutter.ActorAlign.START});
        // With more than one player running: switch to the next, shown by its app's icon.
        this._playerIcon = new St.Icon({icon_size: iconSize(16)});
        this._playerSwitch = new St.Button({style_class: 'isle-button isle-button-flat isle-player-switch', child: this._playerIcon,
            can_focus: true, visible: false});
        this._playerSwitch.connect('clicked', () => {
            if (this._nextPlayer)
                this.daemon.call('media', 'Choose', this._nextPlayer.name);
        });
        modes.add_child(this._playerSwitch);
        modes.add_child(this._modeButton('lyrics', 'isle-lyrics', 'Show lyrics', false));
        modes.add_child(this._modeButton('audio', 'isle-output', 'Volume and output', false));
        // While paused: put this player away until it plays again (a tab's video that is over).
        this._dismiss = iconButton('isle-close-symbolic', 'isle-button-flat isle-player-dismiss',
            () => this.daemon.call('media', 'Dismiss'), {size: 14, accessibleName: 'Hide until it plays again'});
        this._dismiss.visible = false;
        modes.add_child(this._dismiss);
        // The last icon on the page's right edge: under the header's gear, its padding hanging past the edge.
        onUiScale(modes, scale => (modes.translation_x = 6 * scale));
        head.add_child(modes);
        column.add_child(head);
        column.add_child(this._progress());
        const transport = this._transport();
        transport.x_align = Clutter.ActorAlign.CENTER;
        column.add_child(transport);
        player.add_child(column);
        return player;
    }

    /** The player in a column beside the lyrics. */
    _buildLyricsLayout() {
        const layout = new St.BoxLayout({style_class: 'isle-lyrics-layout', x_expand: true, y_expand: true});

        const side = new St.BoxLayout({...VERTICAL, style_class: 'isle-lyrics-side', y_align: Clutter.ActorAlign.CENTER});
        const top = new St.BoxLayout({style_class: 'isle-player-top'});
        top.add_child(this._art(64, 12));
        const texts = this._texts('isle-side-title', 'isle-side-artist');
        this._lyricsBars = new Bars({height: 11});
        this._lyricsBars.x_align = Clutter.ActorAlign.START;
        this._lyricsBars.add_style_class_name('isle-side-bars');
        texts.add_child(this._lyricsBars);
        // The lyrics' pin, right of the title, small so the title keeps most of the line (it is cut short only just
        // before it). Off until pressed: the open island covers the top of the windows below it, so it never stays
        // by itself.
        this._pin = iconButton('isle-pin', 'isle-button-flat isle-mode-toggle isle-lyrics-pin', () => (this.pinned = !this._pinned),
            {size: 13, accessibleName: 'Keep the lyrics open'});
        this._pin.set({x_expand: false, y_align: Clutter.ActorAlign.CENTER});
        const title = this._titles[this._titles.length - 1];
        texts.remove_child(title);
        title.x_expand = true;
        const titleLine = new St.BoxLayout({style_class: 'isle-lyrics-title-line'});
        titleLine.add_child(title);
        titleLine.add_child(this._pin);
        texts.insert_child_at_index(titleLine, 0);
        top.add_child(texts);
        side.add_child(top);
        side.add_child(this._progress());

        const controls = new St.BoxLayout({style_class: 'isle-lyrics-controls'});
        controls.add_child(this._modeButton('lyrics', 'isle-lyrics', 'Hide lyrics', true));
        const transport = this._transport();
        transport.set({x_expand: true, x_align: Clutter.ActorAlign.CENTER});
        controls.add_child(transport);
        controls.add_child(this._modeButton('audio', 'isle-output', 'Volume and output', false));
        side.add_child(controls);

        this._lyricsPane = new LyricsPane(this);
        layout.add_child(side);
        layout.add_child(this._lyricsPane);
        const box = new St.Widget({layout_manager: new LyricsWidthLayout(), x_expand: true, y_expand: true, visible: false});
        box.add_child(layout);
        return box;
    }

    /** Volume, then the outputs to choose from. */
    _buildAudioLayout() {
        const layout = new St.BoxLayout({...VERTICAL, style_class: 'isle-audio-layout', x_expand: true, y_expand: true, visible: false});

        const volume = new St.BoxLayout({style_class: 'isle-volume-row'});
        this._muteButton = iconButton('audio-volume-high-symbolic', 'isle-button-flat',
            () => this._audio.toggleMuted(), {size: 18, accessibleName: 'Mute'});
        this._volumeSlider = new Slider({scrollStep: 0.05});
        this._volumeSlider.connect('value-changed', (_slider, value) => {
            // Over 100% (boosted in Settings) the slider stays full: its end leaves the boost be.
            if (value >= 1 && this._audio.volume > 1)
                return;
            this._audio.volume = value;
        });
        this._volumeText = label('', 'isle-volume-text');
        volume.add_child(this._muteButton);
        volume.add_child(this._volumeSlider);
        volume.add_child(this._volumeText);
        const back = this._modeButton('audio', 'isle-output', 'Back to the player', true);
        underGear(back);
        volume.add_child(back);
        layout.add_child(volume);

        this._outputList = new St.BoxLayout({...VERTICAL, style_class: 'isle-output-list'});
        const scroll = new St.ScrollView({
            hscrollbar_policy: St.PolicyType.NEVER,
            // Scrolls with the wheel or touchpad; no scrollbar over the rows.
            vscrollbar_policy: St.PolicyType.EXTERNAL,
            x_expand: true,
            y_expand: true,
        });
        scroll.set_child(this._outputList);
        layout.add_child(scroll);
        return layout;
    }

    /** Shown when no player has a track. */
    _buildEmpty() {
        const box = new St.BoxLayout({
            ...VERTICAL,
            style_class: 'isle-empty',
            x_align: Clutter.ActorAlign.CENTER,
            y_align: Clutter.ActorAlign.CENTER,
        });
        box.add_child(new St.Icon({gicon: icon('isle-music'), icon_size: iconSize(28), style_class: 'isle-empty-icon'}));
        box.add_child(label('Nothing playing', 'isle-empty-title', {x_align: Clutter.ActorAlign.CENTER}));
        box.add_child(label('Play something in Spotify or on YouTube', 'isle-empty-hint', {x_align: Clutter.ActorAlign.CENTER}));
        return box;
    }

    /** The lines show as the island makes room for them: never cut by its edge. */
    uncover(past) {
        const covered = past - this.get_theme_node().get_padding(St.Side.RIGHT);
        this._lyricsPane.opacity = Math.round(255 * Math.min(1, Math.max(0, 1 - covered / px(UNCOVER_FADE))));
    }

    /** Whether the lyrics are pinned open (the island's to keep so; it unpins them as it closes). */
    get pinned() {
        return this._pinned;
    }

    set pinned(pinned) {
        if (pinned === this._pinned)
            return;
        this._pinned = pinned;
        setButtonIcon(this._pin, pinned ? 'isle-pin-fill' : 'isle-pin');
        if (pinned)
            this._pin.add_style_class_name('on');
        else
            this._pin.remove_style_class_name('on');
        this._pin.accessible_name = pinned ? 'Let the lyrics close' : 'Keep the lyrics open';
        this._syncHold();
    }

    /** Whether the island stays open with the pointer away: the lyrics pinned, and showing. */
    get holdsOpen() {
        return this._pinned && this._shown('lyrics');
    }

    /** Pinned on the lyrics with no song just now (one ended, the next not yet told): the island waits for one. */
    get waitsForSong() {
        return this._pinned && this._mode === 'lyrics' && !Playback.hasTrack(this.daemon.state.nowPlaying);
    }

    /** Tells the island when `holdsOpen` changed: pinned, unpinned, or the lyrics gone (no song, another mode). */
    _syncHold() {
        const holding = this.holdsOpen;
        if (holding === this._holding)
            return;
        this._holding = holding;
        this.emit('hold-changed');
    }

    /** Opens `mode`, or goes back to the player if it is open already. */
    _toggleMode(mode) {
        this._mode = this._mode === mode ? 'player' : mode;
        // The pin is the lyrics': leaving them lets go of it.
        if (this._mode !== 'lyrics')
            this.pinned = false;
        this._syncWatching();
        // Only what a mode changes: the song's words, covers and buttons are the same in each layout, kept so by
        // `_update`; setting them all again cost the frame the island starts to widen in.
        if (!this.hidden && this._syncMode()) {
            this._lyricsPane.update();
            this._syncBars();
            this._tickProgress();
        }
        this.emit('width-changed');
        this.emit('tint-changed');
    }

    /** Shows the lyrics and the outputs too, out of sight, so opening them costs no frames (see `coolDown`). */
    warmUp() {
        if (!Playback.hasTrack(this.daemon.state.nowPlaying))
            return;
        this._lyricsLayout.show();
        this._audioLayout.show();
    }

    /** Hides again whatever the mode doesn't show. */
    coolDown() {
        this._syncMode();
    }

    /** Lyrics built while the player shows (the next song, the island open on it): laid out ahead too. */
    get warmsShown() {
        return true;
    }

    /** The lyrics and the outputs, if not shown, below the page (which clips them) and clear: unseen, out of reach,
     * and laid out, so opening them costs no frames. Any change of mode puts them back (see `_syncMode`). */
    warmHidden() {
        if (!Playback.hasTrack(this.daemon.state.nowPlaying))
            return;
        const below = Math.ceil(this.height) + 1;
        for (const layout of [this._lyricsLayout, this._audioLayout]) {
            if (layout.visible)
                continue;
            layout.set({opacity: 0, translation_y: below});
            layout.show();
        }
    }

    /** Shows the layout for the mode; returns whether there is a song. */
    _syncMode() {
        const hasTrack = Playback.hasTrack(this.daemon.state.nowPlaying);
        // Back from a warm-up below the page (see `warmHidden`), whatever it was.
        for (const layout of [this._lyricsLayout, this._audioLayout]) {
            if (layout.translation_y !== 0)
                layout.set({opacity: 255, translation_y: 0});
        }
        this._empty.visible = !hasTrack;
        this._player.visible = hasTrack && this._mode === 'player';
        this._lyricsLayout.visible = this._shown('lyrics');
        this._audioLayout.visible = this._shown('audio');
        this._syncHold();
        return hasTrack;
    }

    /** Fills every layout from `nowPlaying`. */
    _update() {
        // Left out in Settings: no covers loaded or tinted for a page that can't be shown.
        if (this.hidden)
            return;
        const {nowPlaying} = this.daemon.state;
        const hasTrack = this._syncMode();
        this._syncCard();
        if (!hasTrack)
            return;
        // A new song changes the layouts not shown too: they are laid out ahead (see `Page.markCold`).
        const track = [nowPlaying.title, nowPlaying.artist, nowPlaying.album, nowPlaying.identity, nowPlaying.art_path].join('\u001f');
        if (track !== this._track) {
            this._track = track;
            this.markCold({force: true});
        }

        const [playerTitle, sideTitle] = this._titles;
        const [playerArtist, sideArtist] = this._artists;
        playerTitle.text = sideTitle.text = nowPlaying.title;
        playerArtist.text = [nowPlaying.artist, nowPlaying.album].filter(Boolean).join(' — ') || nowPlaying.identity;
        sideArtist.text = nowPlaying.artist || nowPlaying.identity;
        for (const art of this._arts)
            art.setPath(nowPlaying.art_path, art !== this._card?.banner && art !== this._card?.small);
        this._updateTint(nowPlaying.art_path);

        const playIcon = nowPlaying.status === 'Playing' ? 'isle-pause-symbolic' : 'isle-play-symbolic';
        this._dismiss.visible = nowPlaying.status !== 'Playing';
        for (const button of this._playButtons)
            setButtonIcon(button, playIcon);
        // Dimmed where the player can't (no next song, a stream that can't pause).
        for (const {previous, play, next} of this._transports) {
            setEnabled(previous, nowPlaying.can_go_previous);
            setEnabled(play, nowPlaying.can_play_pause);
            setEnabled(next, nowPlaying.can_go_next);
        }

        this._syncBadges();

        for (const scrubber of this._scrubbers)
            scrubber.reactive = nowPlaying.can_seek && nowPlaying.length_us > 0;
        this._lyricsPane.update();
        this._syncBars();
        this._tickProgress();
    }

    /** The switch to the next running player, after the one shown; hidden with only one. */
    _syncPlayers() {
        const players = this.daemon.state.players ?? [];
        const index = players.findIndex(player => player.active);
        this._nextPlayer = players.length > 1 ? players[(index + 1) % players.length] : null;
        this._playerSwitch.visible = Boolean(this._nextPlayer);
        if (!this._nextPlayer)
            return;
        this._playerIcon.gicon = Playback.playerApp(this._nextPlayer)?.get_icon() ?? icon('isle-music');
        this._playerSwitch.accessible_name = `Switch to ${this._nextPlayer.identity}`;
    }

    /** Which app plays it, unless the cover already is that app's logo. */
    _syncBadges() {
        const nowPlaying = this.daemon.state.nowPlaying;
        const appIcon = nowPlaying ? Playback.playerApp(nowPlaying)?.get_icon() ?? null : null;
        for (const {badge, icon: badgeIcon} of this._badges) {
            badgeIcon.gicon = appIcon;
            badge.visible = Boolean(appIcon) && !this._arts[0].showsIcon;
        }
    }

    /** Mute icon, slider and percentage, from the default output. */
    _updateVolume() {
        const audio = this._audio;
        setButtonIcon(this._muteButton, audio.iconName);
        this._volumeSlider.value = audio.muted ? 0 : audio.volume;
        this._volumeText.text = audio.muted ? 'Muted' : `${Math.round(audio.volume * 100)}%`;
    }

    /** One row per output, the current one checked; a click switches to it. */
    _updateOutputs() {
        const audio = this._audio;
        const outputs = audio.outputs;
        // The mixer reports more than the rows show (its state); they are built again only when theirs differ.
        const key = JSON.stringify(outputs.map(({id, name, detail, active}) => [id, name, detail, active]));
        if (key === this._outputsKey)
            return;
        this._outputsKey = key;
        this._outputList.destroy_all_children();
        for (const output of outputs) {
            const row = new St.BoxLayout({style_class: 'isle-output-row', x_expand: true, x_align: Clutter.ActorAlign.FILL});
            row.add_child(new St.Icon({gicon: output.gicon ? ownIcon(output.gicon) : icon('audio-speakers-symbolic'), fallback_icon_name: 'audio-speakers-symbolic', icon_size: iconSize(18), y_align: Clutter.ActorAlign.CENTER}));
            const texts = new St.BoxLayout({...VERTICAL, x_expand: true, y_align: Clutter.ActorAlign.CENTER});
            texts.add_child(label(output.name, 'isle-output-name'));
            if (output.detail)
                texts.add_child(label(output.detail, 'isle-output-detail'));
            row.add_child(texts);
            // The current output is marked with a check.
            const check = new St.Icon({gicon: icon('isle-check-symbolic'), icon_size: iconSize(14), opacity: output.active ? 255 : 0, y_align: Clutter.ActorAlign.CENTER});
            row.add_child(check);

            const button = new St.Button({
                style_class: `isle-output-button${output.active ? ' active' : ''}`,
                child: row,
                x_expand: true,
                x_align: Clutter.ActorAlign.FILL,
                can_focus: true,
            });
            button.connect('clicked', () => audio.activate(output.id));
            this._outputList.add_child(button);
        }
        if (!this._outputList.mapped)
            this.markCold({force: true});
    }

    /** Takes the lyrics' tint from the cover at `path`, once per cover. */
    _updateTint(path) {
        // A player may write the next song's cover under the same name: its time tells them apart.
        const key = coverKey(path);
        if (key === this._tintPath)
            return;
        this._tintPath = key;
        // From the small copy the art shows: the cover itself may be big.
        smallCover(path).then(cover => {
            if (key !== this._tintPath || this._destroyed)
                return;
            this._tint = vividColorOfFile(cover);
            if (this._shown('lyrics'))
                this.emit('tint-changed');
        });
    }

    /** Moves the times and scrubbers, and again shortly while playing on an open page. */
    _tickProgress() {
        const {nowPlaying} = this.daemon.state;
        if (!Playback.hasTrack(nowPlaying))
            return;
        const position = Playback.positionMs(nowPlaying);
        const length = Playback.lengthMs(nowPlaying);
        const elapsed = Format.duration(position);
        // A minus sign, not a hyphen.
        const remaining = length > 0 ? `\u2212${Format.duration(length - position)}` : '';
        this._elapsed.forEach(text => (text.text = elapsed));
        this._remaining.forEach(text => (text.text = remaining));
        for (const scrubber of this._scrubbers)
            scrubber.value = length > 0 ? position / length : 0;

        if ((this.active || this._homeShown) && Playback.isPlaying(nowPlaying))
            this.later('progress', PROGRESS_REFRESH_MS, () => this._tickProgress());
    }

    // The Home page's card: the cover as a banner under a thin shade, the small cover with the artist and album, the title
    // over the seekbar, and the controls; its parts are this page's (`_progress`, `_transport`), kept with the rest.

    /** The music card (built the first time it is asked for); `setSize` gives it its room. */
    homeCard() {
        if (this._card)
            return this._card.frame;
        const frame = new St.Widget({layout_manager: new Clutter.BinLayout(), style_class: 'isle-home-music',
            x_expand: true, y_expand: true});
        // As large as the card, whatever its size asks: a banner cropped to fill it.
        const banner = new Art({size: 24, radius: 12});
        banner.set({x_expand: true, y_expand: true, x_align: Clutter.ActorAlign.FILL, y_align: Clutter.ActorAlign.FILL});
        banner.connect('shown', () => this._syncCard());
        this._arts.push(banner);

        // Even over the whole cover (see .isle-home-music-shade); Isle for Windows draws the same.
        const shade = new St.Widget({style_class: 'isle-home-music-shade', x_expand: true, y_expand: true});

        const player = new St.BoxLayout({...VERTICAL, style_class: 'isle-home-music-player', x_expand: true, y_expand: true});
        const head = new St.BoxLayout({style_class: 'isle-home-music-caption'});
        const small = new Art({size: 28, radius: 7});
        small.connect('shown', () => this._syncCard());
        small.y_align = Clutter.ActorAlign.START;
        this._arts.push(small);
        head.add_child(small);
        const fallback = new St.Icon({icon_size: iconSize(24), y_align: Clutter.ActorAlign.CENTER});
        head.add_child(fallback);
        const names = new St.BoxLayout({...VERTICAL, x_expand: true, style_class: 'isle-home-music-names'});
        const artist = label('', 'isle-home-music-artist');
        const album = label('', 'isle-home-music-album');
        for (const text of [artist, album]) {
            text.clutter_text.ellipsize = Pango.EllipsizeMode.END;
            names.add_child(text);
        }
        head.add_child(names);
        player.add_child(head);
        player.add_child(new St.Widget({y_expand: true}));
        const title = label('', 'isle-home-music-title');
        title.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        player.add_child(title);
        player.add_child(this._progress());
        player.add_child(new St.Widget({y_expand: true}));
        const transport = this._transport();
        transport.x_align = Clutter.ActorAlign.CENTER;
        transport.add_style_class_name('isle-home-music-transport');
        player.add_child(transport);

        for (const child of [banner, shade, player])
            frame.add_child(child);
        this._card = {frame, banner, small, fallback, shade, artist, album, title};
        // Home goes first as Isle stops: what the card held is no longer updated.
        frame.connect('destroy', () => {
            for (const list of [this._arts, this._elapsed, this._remaining, this._scrubbers, this._playButtons])
                list.splice(0, list.length, ...list.filter(actor => !frame.contains(actor)));
            this._transports = this._transports.filter(({play}) => !frame.contains(play));
            this._card = null;
        });
        this._syncWaveLook();
        this._update();
        this._syncCard();
        return frame;
    }

    /** Whether Home shows the card: the seekbar moves and isled reads the player's position meanwhile, as for this
     * page (see `_syncWatching`); never both at once, as only one page shows. */
    set homeShown(shown) {
        if (shown === this._homeShown)
            return;
        this._homeShown = shown;
        this._syncWatching();
        if (shown)
            this._update();
        else if (!this.active)
            this.cancel('progress');
    }

    /** Home leaves the entire card out when there is no song. */
    _syncCard() {
        const card = this._card;
        if (!card)
            return;
        const nowPlaying = this.daemon.state.nowPlaying;
        const hasTrack = Playback.hasTrack(nowPlaying);
        if (hasTrack) {
            card.title.text = nowPlaying.title;
            card.artist.text = nowPlaying.artist || nowPlaying.identity;
            card.album.text = nowPlaying.album || (nowPlaying.artist ? nowPlaying.identity : '');
            card.album.visible = card.album.text !== '';
            card.small.visible = card.small.showsCover || card.small.showsIcon;
            card.fallback.visible = !card.small.visible;
            if (card.fallback.visible)
                card.fallback.gicon = Playback.playerApp(nowPlaying)?.get_icon() ?? icon('isle-music');
        }
        // A cover fills the card, one large enough to fill it cleanly; a small one, a logo, the placeholder or none
        // leaves it plain, the cover in its corner.
        const cover = hasTrack && card.banner.showsCover && fillsCard(nowPlaying.art_path, this.pageHeight > PAGE_HEIGHT);
        card.banner.visible = card.shade.visible = cover;
        if (cover)
            card.frame.add_style_class_name('cover');
        else
            card.frame.remove_style_class_name('cover');
    }

    /** The bars by the title dance while the song plays and the page is open. */
    _syncBars() {
        const playing = Playback.isPlaying(this.daemon.state.nowPlaying);
        this._lyricsBars.playing = this.active && playing;
        const opacity = playing ? 255 : PAUSED_BARS_OPACITY;
        if (!restsAt(this._lyricsBars, 'opacity', opacity))
            this._lyricsBars.ease({opacity, duration: 200});
        this._syncWave();
    }

    /** With the wave on (and cava there to move it), the seekbar is white throughout, as the wave is: also before
     * cava's first frame and while paused, when it is the plain line, which otherwise takes the accent colour. */
    _syncWaveLook() {
        const white = this._settings.get_boolean('seekbar-wave') && cavaInstalled();
        for (const scrubber of this._scrubbers) {
            if (white)
                scrubber.add_style_class_name('isle-slider-white');
            else
                scrubber.remove_style_class_name('isle-slider-white');
        }
    }

    /** Cava runs for the seekbar's wave only while Settings want it, the page is open on the player or the lyrics,
     * and a song plays: paused, closed or on another page, it is stopped and the line is plain. */
    _syncWave() {
        const wanted = this._settings.get_boolean('seekbar-wave') && this.active && this._mode !== 'audio' &&
            !this._destroyed && Playback.isPlaying(this.daemon.state.nowPlaying);
        if (wanted)
            this._cava.start();
        else
            this._cava.stop();
    }

    /** Starts the bars, the clock and the lyrics' scrolling. */
    onActivate() {
        this._syncWatching();
        this._syncBars();
        this._tickProgress();
        this._lyricsPane.follow();
    }

    /** Stops the bars and leaves the audio view. */
    onDeactivate() {
        this._lyricsBars.playing = false;
        // Reopening the island starts on the player, not a sub-view.
        if (this._mode === 'audio')
            this._toggleMode('audio');
        this._syncWatching();
    }

    /** Has isled read the player every second while the position shows (see Media1.SetWatching); never
     * while closed, so a closed island costs nothing. `again` tells isled even if unchanged. */
    _syncWatching({again = false} = {}) {
        this._syncWave();
        const watching = ((this.active && this._mode !== 'audio') || this._homeShown) && !this._destroyed;
        if (watching === Boolean(this._watching) && !again)
            return;
        this._watching = watching;
        // An isled from before SetWatching only keeps the old timing.
        this.daemon.attemptQuietly('media', 'SetWatching', watching);
    }

    /** Stops listening to the audio outputs, and isled reading the player. */
    _onDestroy() {
        this._settings.disconnect(this._waveSetting);
        this._cava.destroy();
        this._audioIds.forEach(id => this._audio.disconnect(id));
        if (this._watching)
            this.daemon.attemptQuietly('media', 'SetWatching', false);
    }
});
