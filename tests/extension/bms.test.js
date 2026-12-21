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
        assert.equal(signal, 'notify::style-class');
        this.styleChanged = callback;
        owner.onDestroy = () => (this.styleChanged = null);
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
    hide() { this.visible = false; }
    show() { this.visible = true; }
}

const bms = runInNewContext(read('src/bms.js').replace(/^import .*;$/gm, '').replaceAll('export ', '') +
    '\n({popupBlurTarget, popupBlurActive, placePillBlur})', {St: {Widget}, displayScale: () => 2});
const pill = {left: 0, right: 100, top: 0, gap: 10, radius: 15, crown: 15, shoulder: 0};

test('the opted-in target follows the pill body and reacts only to BMS acknowledgement', () => {
    let changes = 0;
    const owner = {};
    const target = bms.popupBlurTarget(owner, () => changes++);
    assert.equal(target.reactive, false);
    assert.equal(target.visible, false);
    assert.ok(target.has_style_class_name('bms-popup-blur-target'));
    assert.ok(target.has_style_class_name('bms-redraw-blur-instant'));

    bms.placePillBlur(target, pill, 40, 0.25);
    assert.equal(target.visible, true);
    assert.deepEqual(target.position, [0.25, 10]);
    assert.deepEqual(target.size, [100, 30]);
    assert.equal(target.style, 'border-radius: 7.50px;');
    assert.equal(bms.popupBlurActive(target), false);
    target.add_style_class_name('unrelated');
    assert.equal(changes, 0);

    target.add_style_class_name('bms-popup-blurred');
    assert.equal(bms.popupBlurActive(target), true);
    assert.equal(changes, 1);
    for (const [outline, height] of [[{...pill, crown: 7}, 40], [{...pill, shoulder: 1}, 40], [pill, 10]]) {
        bms.placePillBlur(target, outline, height, 0.25);
        assert.equal(bms.popupBlurActive(target), false);
        assert.ok(target.has_style_class_name('bms-popup-blur-target'));
        bms.placePillBlur(target, pill, 40, 0.25);
        assert.equal(bms.popupBlurActive(target), true);
    }

    target.remove_style_class_name('bms-popup-blurred');
    assert.equal(bms.popupBlurActive(target), false);
    assert.equal(changes, 2);
    owner.onDestroy();
    target.add_style_class_name('bms-popup-blurred');
    assert.equal(changes, 2);
});

test('the island uses its upstream backdrop until acknowledged and on unsupported shapes', () => {
    const source = read('src/island.js');
    const start = source.indexOf('    _placeBackdrop() {');
    assert.ok(start >= 0);
    const end = source.indexOf('\n    }', start);
    assert.ok(end > start);
    const method = source.slice(start, end + '\n    }'.length);
    const glassConstants = source.match(/^const GLASS_.*;$/gm).join('\n');
    const native = {};
    let look = native;
    let nativePlacements = 0;
    let switches = 0;
    const place = runInNewContext(`${glassConstants}\n({${method}})._placeBackdrop`, {
        ...bms, Theme: {blur: () => look}, px: n => n, uiScale: () => 1, backdropFrame,
    });
    const spring = (value, target = value) => ({value, target, settled: true, velocity: 0});
    const island = {
        _monitor: {x: 0, y: 0, width: 100}, _islandX: 0, _islandFraction: 0,
        _lift: 0, _restGap: 10, _gap: spring(10), _width: spring(100), _height: spring(40),
        _shoulder: spring(0), _backdropShape: {height: 40, outerWidth: 100, margin: 0, width: 100},
        _box: () => pill, _allowPopupBlur: true, _popupBlurred: false, _backdropLook: null,
        _backdrop: {set_position() {}, remove_clip() {}, place() { nativePlacements++; }},
        _syncShape() { switches++; },
    };
    island._springs = [island._width, island._height, island._shoulder, island._gap];
    island._popupBlur = bms.popupBlurTarget(island, () => place.call(island));
    place.call(island);
    assert.equal(island._backdrop.look, native);
    assert.equal(nativePlacements, 1);
    island._popupBlur.add_style_class_name('bms-popup-blurred');
    assert.equal(island._backdrop.look, null);
    assert.equal(nativePlacements, 1);
    assert.equal(switches, 1);
    island._popupBlur.remove_style_class_name('bms-popup-blurred');
    assert.equal(island._backdrop.look, native);
    assert.equal(nativePlacements, 2);
    assert.equal(switches, 2);
    island._popupBlur.add_style_class_name('bms-popup-blurred');

    for (const [key, disabled, enabled] of [['_restGap', null, 10], ['_splitEnd', 40, 0],
        ['_tabbed', true, false], ['_lift', -4, 0], ['_allowPopupBlur', false, true]]) {
        island[key] = disabled;
        place.call(island);
        assert.equal(island._popupBlur.visible, false, key);
        assert.equal(island._backdrop.look, native, key);
        island[key] = enabled;
        place.call(island);
        assert.equal(island._backdrop.look, null, key);
    }
    look = null;
    place.call(island);
    assert.equal(island._popupBlur.visible, false);
    assert.equal(island._popupBlurred, false);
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
