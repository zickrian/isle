// SPDX-License-Identifier: GPL-3.0-or-later

import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';
import {runInNewContext} from 'node:vm';

import {backdropFrame} from '../../gnome-extension/src/glassRules.js';

const extension = new URL('../../gnome-extension/', import.meta.url);
const read = path => readFileSync(new URL(path, extension), 'utf8');

class Widget {
    constructor({style_class, ...props}) {
        Object.assign(this, props);
        this.classes = new Set(style_class.split(' '));
    }

    connectObject(signal, callback, owner) {
        this.handlers ??= new Map();
        if (signal === 'notify::style-class')
            this.styleChanged = callback;
        this.handlers.set(owner, [...(this.handlers.get(owner) ?? []), [signal, callback]]);
        owner.onDestroy = () => this.disconnectObject(owner);
    }

    disconnectObject(owner) {
        const list = this.handlers?.get(owner);
        if (!list)
            return;
        for (const [signal] of list) {
            if (signal === 'notify::style-class')
                this.styleChanged = null;
        }
        this.handlers.delete(owner);
    }

    get_parent() { return this.parent ?? null; }
    get_next_sibling() {
        if (!this.parent)
            return null;
        const idx = this.parent.children.indexOf(this);
        return idx >= 0 ? (this.parent.children[idx + 1] ?? null) : null;
    }

    destroy() {
        this.destroyed = true;
        const handlers = [...(this.handlers?.values() ?? [])].flat();
        for (const [signal, callback] of handlers) {
            if (signal === 'destroy')
                callback();
        }
        this.parent?.remove_child(this);
    }

    add_style_class_name(name) {
        this.classes.add(name);
        this.styleChanged?.();
    }

    remove_style_class_name(name) {
        this.classes.delete(name);
        this.styleChanged?.();
    }

    has_style_class_name(name) { return this.classes.has(name); }
    set_position(x, y) { this.position = [x, y]; }
    set_size(width, height) { this.size = [width, height]; }
    get_style() { return this.style; }
    set_style(style) { this.style = style; }
    hide() { this.hideCalls = (this.hideCalls ?? 0) + 1; this.visible = false; }
    show() { this.showCalls = (this.showCalls ?? 0) + 1; this.visible = true; }
}

class Container {
    constructor(onInsert = null) {
        this.children = [];
        this.onInsert = onInsert;
    }

    insert_child_below(child, sibling) {
        if (child.parent)
            child.parent.remove_child(child);
        const idx = sibling ? this.children.indexOf(sibling) : -1;
        if (idx >= 0)
            this.children.splice(idx, 0, child);
        else
            this.children.unshift(child);
        child.parent = this;
        this.onInsert?.(child);
    }

    set_child_below_sibling(child, sibling) {
        this.insert_child_below(child, sibling);
    }

    remove_child(child) {
        const idx = this.children.indexOf(child);
        if (idx >= 0)
            this.children.splice(idx, 1);
        if (child.parent === this)
            child.parent = null;
    }
}

const bms = runInNewContext(read('src/bms.js').replace(/^import .*;$/gm, '').replaceAll('export ', '') +
    '\n({popupBlurTarget, popupBlurActive, placePillBlur})', {St: {Widget}, displayScale: () => 2});
const pill = {left: 0, right: 100, top: 0, gap: 10, radius: 15, crown: 15, shoulder: 0};

function islandHarness({allowPopupBlur = true, restGap = 10, visible = true, withParent = true,
    onInsert = null, monitor = {x: 20, y: 5, width: 100}} = {}) {
    const source = read('src/island.js');
    const extract = name => {
        const start = source.indexOf(`    ${name}() {`);
        assert.ok(start >= 0, `missing ${name}`);
        const end = source.indexOf('\n    }', start);
        assert.ok(end > start, `unterminated ${name}`);
        return source.slice(start, end + '\n    }'.length);
    };
    const glassConstants = source.match(/^const GLASS_.*;$/gm).join('\n');
    const methods = [extract('_ensurePopupBlur'), extract('_dropPopupBlur'), extract('_placeBackdrop')].join(',\n');
    const native = {};
    const state = {look: native, nativePlacements: 0, switches: 0};
    const api = runInNewContext(`${glassConstants}\n({${methods}})`, {
        ...bms,
        GObject: {BindingFlags: {SYNC_CREATE: 1}},
        Theme: {blur: () => state.look},
        px: n => n,
        uiScale: () => 1,
        backdropFrame,
    });
    const spring = (value, target = value) => ({value, target, settled: true, velocity: 0});
    const parent = withParent ? new Container(onInsert) : null;
    const island = {
        _monitor: monitor, _islandX: monitor.x, _islandFraction: 0,
        translation_x: 0, opacity: 255, visible, _destroying: false,
        _lift: 0, _restGap: restGap, _gap: spring(restGap ?? 0), _width: spring(100), _height: spring(40),
        _shoulder: spring(0), _backdropShape: {height: 40, outerWidth: 100, margin: 0, width: 100},
        _box: () => pill, _allowPopupBlur: allowPopupBlur, _popupBlurred: false, _backdropLook: null,
        _popupBlur: null, _popupBlurBinding: null,
        _backdrop: {look: null, set_position() {}, remove_clip() {}, place() { state.nativePlacements++; }},
        _syncShape() { state.switches++; },
        get_parent() { return this._parent; },
        _parent: parent,
        bind_property(from, to, targetProp) {
            to[targetProp] = this[from];
            return {unbound: false, unbind() { this.unbound = true; }};
        },
        ...api,
    };
    if (parent)
        parent.children.push(island);
    island._springs = [island._width, island._height, island._shoulder, island._gap];
    return {island, parent, state, native};
}

test('the opted-in target follows the pill body and reacts only to BMS acknowledgement', () => {
    let changes = 0;
    const owner = {};
    const target = bms.popupBlurTarget(owner, () => changes++);
    assert.equal(target.reactive, false);
    assert.equal(target.visible, false);
    assert.ok(target.has_style_class_name('bms-popup-blur-target'));
    assert.ok(target.has_style_class_name('bms-redraw-blur-instant'));

    bms.placePillBlur(target, pill, 40, 0.25, 20, 5);
    assert.equal(target.visible, true);
    assert.deepEqual(target.position, [20.25, 15]);
    assert.deepEqual(target.size, [100, 30]);
    assert.equal(target.style, 'border-radius: 7.50px;');
    assert.equal(bms.popupBlurActive(null), false);
    assert.equal(bms.popupBlurActive(target), false);
    target.add_style_class_name('unrelated');
    assert.equal(changes, 0);

    // Repeated show/hide calls stay quiet once visibility already matches.
    const showCalls = target.showCalls;
    bms.placePillBlur(target, pill, 40, 0.25, 20, 5);
    assert.equal(target.showCalls, showCalls);

    target.add_style_class_name('bms-popup-blurred');
    assert.equal(bms.popupBlurActive(target), true);
    assert.equal(changes, 1);
    for (const [outline, height] of [[{...pill, crown: 7}, 40], [{...pill, shoulder: 1}, 40], [pill, 10]]) {
        bms.placePillBlur(target, outline, height, 0.25, 20, 5);
        assert.equal(bms.popupBlurActive(target), false);
        assert.ok(target.has_style_class_name('bms-popup-blur-target'));
        const hideCalls = target.hideCalls;
        bms.placePillBlur(target, outline, height, 0.25, 20, 5);
        assert.equal(target.hideCalls, hideCalls);
        bms.placePillBlur(target, pill, 40, 0.25, 20, 5);
        assert.equal(bms.popupBlurActive(target), true);
    }

    target.remove_style_class_name('bms-popup-blurred');
    assert.equal(bms.popupBlurActive(target), false);
    assert.equal(changes, 2);
    owner.onDestroy();
    target.add_style_class_name('bms-popup-blurred');
    assert.equal(changes, 2);
});

test('the island mounts no BMS target when delegation is off, non-pill or non-glass', () => {
    const {island, parent, state, native} = islandHarness({allowPopupBlur: false, restGap: 10});
    island._placeBackdrop();
    assert.equal(island._popupBlur, null);
    assert.deepEqual(parent.children, [island]);
    assert.equal(island._backdrop.look, native);
    assert.equal(state.nativePlacements, 1);

    // Turning delegation on mounts a leaf target right below the island at stage coordinates.
    island._allowPopupBlur = true;
    island._placeBackdrop();
    const target = island._popupBlur;
    assert.ok(target);
    assert.equal(target.get_parent(), parent);
    assert.equal(target.get_next_sibling(), island);
    assert.deepEqual(target.position, [20, 15]);
    assert.deepEqual(target.size, [100, 30]);
    assert.equal(target.opacity, 255);
    assert.equal(target.visible, true);

    // Dragging the island horizontally carries the sibling target with it.
    island.translation_x = 12.4;
    island._placeBackdrop();
    assert.deepEqual(target.position, [32, 15]);

    // Switching to notch or turning delegation off removes and destroys the target cleanly.
    for (const [key, disabled, enabled] of [['_restGap', null, 10], ['_allowPopupBlur', false, true]]) {
        const current = island._popupBlur;
        const binding = island._popupBlurBinding;
        island[key] = disabled;
        island._placeBackdrop();
        assert.equal(island._popupBlur, null, key);
        assert.equal(current.destroyed, true, key);
        assert.equal(binding.unbound, true, key);
        assert.deepEqual(parent.children, [island], key);
        assert.equal(island._backdrop.look, native, key);
        island[key] = enabled;
        island._placeBackdrop();
        assert.ok(island._popupBlur && island._popupBlur !== current, key);
        assert.equal(island._popupBlur.get_next_sibling(), island, key);
    }

    // Switching to Black (no blur look) destroys the target as well.
    const beforeBlack = island._popupBlur;
    state.look = null;
    island._placeBackdrop();
    assert.equal(island._popupBlur, null);
    assert.equal(beforeBlack.destroyed, true);
    assert.deepEqual(parent.children, [island]);
});

test('the island uses its upstream backdrop until acknowledged and on transient unsupported states', () => {
    const {island, parent, state, native} = islandHarness({allowPopupBlur: true, restGap: 10});
    island._placeBackdrop();
    const target = island._popupBlur;
    assert.equal(island._backdrop.look, native);
    assert.equal(state.nativePlacements, 1);

    // Duplicate acknowledgement notifications do not trigger extra switches.
    target.add_style_class_name('bms-popup-blurred');
    assert.equal(island._backdrop.look, null);
    assert.equal(state.nativePlacements, 1);
    assert.equal(state.switches, 1);
    target.add_style_class_name('bms-popup-blurred');
    assert.equal(state.switches, 1);

    target.remove_style_class_name('bms-popup-blurred');
    assert.equal(island._backdrop.look, native);
    assert.equal(state.nativePlacements, 2);
    assert.equal(state.switches, 2);
    target.add_style_class_name('bms-popup-blurred');

    // Transient states keep the leaf target mounted while hiding it and restoring native blur.
    for (const [key, disabled, enabled] of [['_splitEnd', 40, 0], ['_tabbed', true, false],
        ['_lift', -4, 0], ['visible', false, true]]) {
        island[key] = disabled;
        island._placeBackdrop();
        assert.equal(island._popupBlur, target, key);
        assert.equal(target.visible, false, key);
        assert.equal(island._backdrop.look, native, key);
        island[key] = enabled;
        island._placeBackdrop();
        assert.equal(target.visible, true, key);
        assert.equal(island._backdrop.look, null, key);
    }

    // If another extension puts an actor between the target and island, it is moved back below.
    const intruder = new Widget({style_class: 'panel'});
    parent.insert_child_below(intruder, island);
    assert.equal(target.get_next_sibling(), intruder);
    island._placeBackdrop();
    assert.equal(target.get_next_sibling(), island);

    // Destroying the target externally clears the reference without errors.
    target.destroy();
    assert.equal(island._popupBlur, null);
    assert.equal(island._popupBlurBinding, null);

    // Without a parent yet (before addChrome), no target is created.
    const unparented = islandHarness({allowPopupBlur: true, restGap: 10, withParent: false});
    unparented.island._placeBackdrop();
    assert.equal(unparented.island._popupBlur, null);

    // Reparenting cleanly replaces the target in the new parent.
    const nextParent = new Container();
    island._placeBackdrop();
    const first = island._popupBlur;
    assert.equal(first.get_parent(), parent);
    parent.remove_child(island);
    nextParent.children.push(island);
    island._parent = nextParent;
    island._placeBackdrop();
    assert.equal(first.destroyed, true);
    assert.equal(island._popupBlur.get_parent(), nextParent);
    assert.equal(island._popupBlur.get_next_sibling(), island);

    // Removing the target via _dropPopupBlur cleans up signals and never re-enters _placeBackdrop.
    const active = island._popupBlur;
    const switchesBefore = state.switches;
    island._dropPopupBlur();
    assert.equal(island._popupBlur, null);
    assert.equal(active.destroyed, true);
    active.remove_style_class_name('bms-popup-blurred');
    assert.equal(state.switches, switchesBefore);
});

test('synchronous acknowledgement during insertion does not create duplicate targets', () => {
    let inserts = 0;
    const {island, parent, state} = islandHarness({
        allowPopupBlur: true,
        restGap: 10,
        onInsert(child) {
            if (++inserts === 1)
                child.add_style_class_name('bms-popup-blurred');
        },
    });
    island._placeBackdrop();
    assert.equal(inserts, 1);
    assert.equal(parent.children.length, 2);
    assert.equal(parent.children[0], island._popupBlur);
    assert.equal(parent.children[1], island);
    assert.equal(island._popupBlurred, true);
    assert.equal(island._backdrop.look, null);
    assert.equal(state.nativePlacements, 0);
    assert.equal(state.switches, 1);
});

test('negative monitor coordinates and teardown guards behave cleanly', () => {
    const {island, parent} = islandHarness({
        allowPopupBlur: true,
        restGap: 10,
        monitor: {x: -1920, y: -1080, width: 100},
    });
    island._islandFraction = 0.5;
    island.translation_x = -7.6;
    island._placeBackdrop();
    assert.deepEqual(island._popupBlur.position, [-1927.5, -1070]);

    // Once destruction begins, no new sibling target may be mounted.
    island._destroying = true;
    island._dropPopupBlur();
    island._placeBackdrop();
    assert.equal(island._popupBlur, null);
    assert.deepEqual(parent.children, [island]);
});

test('the island no longer registers an opt-in target inside its own widget tree', () => {
    const source = read('src/island.js');
    assert.doesNotMatch(source, /this\.add_child\(this\._popupBlur\)/);
    assert.match(source, /this\._dropPopupBlur\(\)/);
    assert.match(source, /this\._destroying = true;/);
});

test('BMS delegation is opt-in and follows the island theme settings', () => {
    // Only Glass and Clear Glass are handed over: Crystal is Isle's own, and a followed look is drawn by Isle.
    assert.match(read('src/controller.js'),
        /island\.refreshTheme\(this\._settings\.get_boolean\('blur-my-shell'\) &&\s*\['glass', 'clear'\]\.includes\(look\)\)/);
    // Not installed: shown off and out of reach, the saved choice untouched.
    assert.match(read('prefs.js'), /Gio\.Settings\.unbind\(row, 'active'\);\s*row\.active = false;\s*row\.sensitive = false;/);
    assert.match(read('prefs.js'), /switchRow\(settings, 'blur-my-shell'/);
    assert.match(read('schemas/org.gnome.shell.extensions.isle.gschema.xml'),
        /<key name="blur-my-shell" type="b">\s*<default>false<\/default>/);
});
