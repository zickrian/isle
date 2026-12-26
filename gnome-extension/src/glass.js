// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Graphene from 'gi://Graphene';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {uiScale} from './compat.js';
import {blurShrink, overlaps, shrunkFrame} from './glassRules.js';
import {effectPoint, shaderEffect} from './shader.js';

// The texture is `width` × `height`; the shape in it reaches down to `bottom`.
const SHAPE = ['width', 'height', 'bottom', 'left', 'right', 'radius', 'shoulder', 'crown', 'reach', 'drop', 'split', 'separation', 'goo'];
// How the blur is toned, in the same pass: its lightness mapped into a band (bright backdrops held `deep`er), its
// colour scaled, a sheen and a glow inside the body's edge, `reach` deep (see theme.js).
const TONE = ['saturation', 'lo', 'span', 'gamma', 'deep', 'sheen', 'glow'];
// And: from how light (`knee`, 0..1) a backdrop is held deeper; near the edge, `band` px deep, what is behind bent in
// by up to `lens` px, its red and blue `spread` apart (a thin rainbow where it bends most); the edge lit by `rim`.
const LENS = ['knee', 'lens', 'band', 'spread', 'rim', 'rimWidth'];
// And: flowing glass (Crystal), what is behind drawn from where simplex noise sends it, more the further from the
// middle: `frost` its waves' strength and `ripple` how close they lie (Blur my Shell's wave amplitude and frequency,
// as 0..1), `unit` the size of a pixel at 100%, under a `grain` (how far each pixel goes towards a mid grey, at most).
// Its edge is a round bezel `lens` px thick, lit as glass is (see the shader): `band` and `spread` as above.
const FROST = ['frost', 'ripple', 'grain', 'unit'];

// How far `p` is inside the outline's sides, bottom and corners. Beside a shoulder the side is its arc, so the edge
// runs on from the screen's top into the body's side with no line between the two.
const FUNCTIONS = `
float isleSides(vec2 p) {
    float l = p.x - left, r = right - p.x;
    if (shoulder > 0.0 && p.y < shoulder) {
        l = length(p - vec2(left - shoulder, shoulder)) - shoulder;
        r = length(p - vec2(right + shoulder, shoulder)) - shoulder;
    }
    float d = min(min(l, r), bottom - p.y);
    if (p.y > bottom - radius) {
        vec2 c = vec2(clamp(p.x, left + radius, right - radius), bottom - radius);
        d = min(d, radius - length(p - c));
    }
    return d;
}
// And its top where that is free (a pill's).
float isleInner(vec2 p) {
    if (split > 0.0) {
        // The body, then up to three round capsules as wide as the pill is tall, separation apart, joined by goo px
        // while they part (island.js outlineBody).
        float r = bottom * 0.5;
        float step = 2.0 * r + separation;
        float n = clamp(floor((split + separation) / step + 0.5), 1.0, 3.0);
        float end = right - n * 2.0 * r - (n - 1.0) * separation;
        float inside = r - length(vec2(p.x - clamp(p.x, left + r, end - separation - r), p.y - r));
        for (int i = 0; i < 3; i++) {
            if (float(i) >= n)
                break;
            float other = r - length(vec2(p.x - (end + r + float(i) * step), p.y - r));
            float h = goo > 0.0 ? max(goo - abs(inside - other), 0.0) / goo : 0.0;
            inside = max(inside, other) + h * h * goo * 0.25;
        }
        return inside;
    }
    float d = isleSides(p);
    if (crown > 0.0) {
        d = min(d, p.y);
        if (p.y < crown) {
            vec2 c = vec2(clamp(p.x, left + crown, right - crown), crown);
            d = min(d, crown - length(p - c));
        }
    }
    return d;
}
// Simplex noise, from webgl-noise (https://github.com/ashima/webgl-noise, MIT licence):
// Copyright (C) 2011 Ashima Arts. Copyright (C) 2011-2016 Stefan Gustavson.
vec3 isleWrap(vec3 x) {
    return x - floor(x * (1.0 / 289.0)) * 289.0;
}
vec3 islePermute(vec3 x) {
    return isleWrap((x * 34.0 + 10.0) * x);
}
float isleNoise(vec2 v) {
    const vec4 C = vec4(0.211324865405187, 0.366025403784439, -0.577350269189626, 0.024390243902439);
    vec2 i = floor(v + dot(v, C.yy));
    vec2 x0 = v - i + dot(i, C.xx);
    vec2 i1 = x0.x > x0.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
    vec4 x12 = x0.xyxy + C.xxzz;
    x12.xy -= i1;
    i = i - floor(i * (1.0 / 289.0)) * 289.0;
    vec3 q = islePermute(islePermute(i.y + vec3(0.0, i1.y, 1.0)) + i.x + vec3(0.0, i1.x, 1.0));
    vec3 m = max(0.5 - vec3(dot(x0, x0), dot(x12.xy, x12.xy), dot(x12.zw, x12.zw)), 0.0);
    m = m * m;
    m = m * m;
    vec3 x = 2.0 * fract(q * C.www) - 1.0;
    vec3 h = abs(x) - 0.5;
    vec3 a0 = x - floor(x + 0.5);
    m *= 1.79284291400159 - 0.85373472095314 * (a0 * a0 + h * h);
    vec3 g;
    g.x = a0.x * x0.x + h.x * x0.y;
    g.yz = a0.yz * x12.xz + h.yz * x12.yw;
    return 130.0 * dot(m, g);
}
// Where Crystal draws the pixel at p from, as Blur my Shell's Vapor Wave does (its wave.glsl, GPL-3.0, Copyright (C)
// the Blur my Shell authors), holding still: two octaves of wide waves, four of fine ridged vapour, each scaling how
// far from the body's middle the pixel is read, so the middle is calm and the sides flow.
vec2 isleFlow(vec2 p) {
    vec2 span2 = vec2(right - left, bottom) * 0.5, middle = vec2(left, 0.0) + span2;
    // In pixels at 100%, so a scaled display shows the same glass.
    vec2 from = (p - middle) / unit;
    // The waves keep their shape on an island up to 300 px, then widen and calm with it.
    float fit = max(0.15, 300.0 * unit / max(2.0 * max(span2.x, span2.y), 1.0)), calm = min(1.0, fit);
    vec2 wave = vec2(0.0);
    float vapour = 0.0, a = 2.0 * frost * calm, f = 0.01 * ripple * calm;
    for (int i = 0; i < 2; i++) {
        wave += a * vec2(isleNoise((from * fit + vec2(150.0, 0.0)) * f), isleNoise((from * fit + vec2(-38.7, 220.5)) * f));
        a *= 0.5;
        f *= 2.0;
    }
    a = 3.0 * frost * calm;
    f = 0.03 * ripple * calm;
    for (int i = 0; i < 4; i++) {
        float n = isleNoise((from + vec2(90.0, 0.0)) * f);
        vapour += a * (sqrt(n * n + 2.25) - 1.5);
        a *= 0.5;
        f *= 2.0;
    }
    return middle + (p - middle) * (1.0 - vapour) * (1.0 - wave * 0.5 + isleNoise(p / unit) * 0.002);
}
// Which way is in, at p near the edge (a template literal: no backquotes in here).
vec2 isleNormal(vec2 p) {
    return normalize(vec2(isleInner(p + vec2(1.0, 0.0)) - isleInner(p - vec2(1.0, 0.0)),
        isleInner(p + vec2(0.0, 1.0)) - isleInner(p - vec2(0.0, 1.0))) + 1e-5);
}
`;

// Covered: the body (its bottom corners rounded, its top ones by `crown`) and the shoulders flaring out above it,
// each edge softened over a pixel, as Cairo draws the island's own outline (island.js `_outline`); toned within.
const CODE = `
vec2 p = ${effectPoint('vec2(width, height)')};
// The shape starts \`drop\` below the top (above, drawn up by auto-hide); what it cuts from stays where it is.
p.y -= drop;
float body = 0.0;
if (split > 0.0) {
    body = clamp(isleInner(p) + 0.5, 0.0, 1.0);
} else if (p.x >= left - 0.5 && p.x <= right + 0.5) {
    body = clamp(min(min(p.x - left, right - p.x), bottom - p.y) + 0.5, 0.0, 1.0);
    if (p.y > bottom - radius) {
        vec2 c = vec2(clamp(p.x, left + radius, right - radius), bottom - radius);
        body = min(body, clamp(0.5 - (length(p - c) - radius), 0.0, 1.0));
    }
    if (p.y < crown) {
        vec2 c = vec2(clamp(p.x, left + crown, right - crown), crown);
        body = min(body, clamp(0.5 - (length(p - c) - crown), 0.0, 1.0));
    }
}
float flare = 0.0;
if (shoulder > 0.0 && p.y < shoulder) {
    if (p.x < left && p.x > left - shoulder)
        flare = clamp(length(p - vec2(left - shoulder, shoulder)) - shoulder + 0.5, 0.0, 1.0);
    else if (p.x > right && p.x < right + shoulder)
        flare = clamp(length(p - vec2(right + shoulder, shoulder)) - shoulder + 0.5, 0.0, 1.0);
}
// Nothing to draw past the shape: a frame is larger than the island while it moves.
if (max(body, flare) <= 0.0) {
    cogl_color_out = vec4(0.0);
} else {
    // Where what is behind is read from: its own place, moved by Crystal's flow and bent in at the edge; red and blue
    // read a little apart (fringe, and the bend's spread). Read anew, so times the paint's own colour as Clutter's
    // was (its opacity: the island fading as it hides).
    vec2 size = vec2(width, height) + 3.0;
    vec2 uv = cogl_tex_coord_in[0].xy, shift = vec2(0.0), fringe = vec2(0.0);
    // Glass has nothing behind it past its own edge: Crystal holds to what is there.
    vec2 low = vec2(-1.0), high = vec2(2.0);
    bool moved = false, evened = false;
    if (frost > 0.0 && p.x > left && p.x < right && p.y > 0.0 && p.y < bottom) {
        low = 2.5 / size;
        high = 1.0 - low;
        uv = (isleFlow(p) + vec2(2.0, 2.0 + drop)) / size;
        fringe = 0.3 * unit * (p - vec2((left + right) * 0.5, bottom * 0.5)) / (vec2(right - left, bottom) * 0.5) / size;
        moved = true;
    }
    // How far in, and which way in is: near an edge only (the body's middle has neither).
    float edgeIn = -1.0, apart = spread;
    vec2 inward = vec2(0.0);
    // The way in is worked out once for the bend and the rim, and only where either reaches.
    float nearest = lens > 0.0 || rim > 0.0 ? isleInner(p) : 0.0;
    // The outline's own pixels (half covered) are lit and bent as the first ones inside: its line is not stepped.
    if (nearest > -1.0)
        nearest = max(nearest, 0.0);
    // Crystal's edge is as deep as its corner is round, band at most.
    float deepest = frost > 0.0 ? min(band, max(radius, 1.0)) : band;
    bool bends = lens > 0.0 && nearest >= 0.0 && nearest < deepest;
    bool shines = rim > 0.0 && nearest >= 0.0 && nearest < rimWidth * 8.0;
    if (bends || shines)
        inward = isleNormal(p);
    if (lens > 0.0) {
        edgeIn = nearest;
        if (bends) {
            if (frost > 0.0) {
                // A round bezel lens px thick: at the rim it shows what lies as far in as the edge is deep, and its
                // colours part there alone.
                float t = min(edgeIn / lens, 1.0);
                float bend = pow(max(1.0 - sqrt(t * (2.0 - t)), 0.0), 0.7);
                // Never past the middle of a shape thinner than its bezel (the closed island): beyond is not glass.
                shift = inward * min(bend * 1.4 * (deepest - edgeIn), 0.5 * min(right - left, bottom) - edgeIn) / size;
                apart = spread * bend;
            } else {
                // Inwards across the edge, most at the rim: there it shows what lies a little further in, as thick glass.
                shift = inward * lens * pow(1.0 - edgeIn / band, 2.0) / size;
                // Beside a shoulder that is up to the screen's top, where the blur thins out to nothing.
                if (shoulder > 0.0 && p.y < shoulder && nearest < bottom - p.y) {
                    low = 2.5 / size;
                    high = 1.0 - low;
                    evened = true;
                }
            }
            moved = true;
        }
    }
    if (moved) {
        vec4 bent = texture2D(cogl_sampler0, clamp(uv + shift, low, high));
        vec4 red = texture2D(cogl_sampler0, clamp(uv + shift * (1.0 + apart) - fringe, low, high));
        vec4 blue = texture2D(cogl_sampler0, clamp(uv + shift * (1.0 - apart) + fringe, low, high));
        // Each colour made up for as much as it thinned where it was read: red, read furthest out, came out dark.
        if (evened) {
            red *= bent.a / max(red.a, 0.0001);
            blue *= bent.a / max(blue.a, 0.0001);
        }
        cogl_color_out = vec4(red.r, bent.g, blue.b, bent.a) * cogl_color_in;
    }
    float alpha = max(cogl_color_out.a, 0.0001);
    vec3 rgb = cogl_color_out.rgb / alpha;
    float luma = dot(rgb, vec3(0.2126, 0.7152, 0.0722));
    rgb = lo + span * pow(max(luma, 0.0), gamma) * (1.0 - deep * smoothstep(knee, 1.0, luma)) + (rgb - luma) * span * saturation;
    rgb += sheen * (1.0 - clamp(p.y / max(bottom, 1.0), 0.0, 1.0));
    float inner = isleSides(p);
    if (inner >= 0.0)
        rgb += glow * exp(-inner / reach) * (0.3 + 0.7 * p.y / max(bottom, 1.0));
    if (shines) {
        // Thick glass's edge catching the light: brightest where it faces up and left, again (less) down and right.
        vec2 light = normalize(vec2(-1.0, -1.25));
        float lit = pow(max(dot(-inward, light), 0.0), 1.6) + 0.6 * pow(max(dot(inward, light), 0.0), 1.6);
        rgb += rim * (0.22 + lit) * (exp(-nearest / rimWidth) + 0.3 * exp(-nearest / (rimWidth * 3.5)));
    }
    if (frost > 0.0) {
        // Crystal's colours run deeper, their lightest part kept: as Blur my Shell's Vapor Glass shows them.
        rgb = max(vec3(max(rgb.r, max(rgb.g, rgb.b))) - (vec3(max(rgb.r, max(rgb.g, rgb.b))) - rgb) * 1.3, 0.0);
        // Its edge, lit as Blur my Shell's refraction lights a pill (its refraction.glsl, GPL-3.0, after Liquid
        // Glass by winaviation): the colour behind gathers at the rim, a line of light runs along the top and the bottom
        // and thins out round the corners, a fine dark line down the straight sides; the glass a shade deeper lower down.
        if (edgeIn >= 0.0 && edgeIn < deepest) {
            float within = max(1.5 * unit, deepest * 0.6);
            if (edgeIn < within) {
                vec3 gathered = vec3(0.0);
                for (int i = 1; i <= 3; i++)
                    gathered += texture2D(cogl_sampler0, clamp(cogl_tex_coord_in[0].xy + inward * deepest * float(i) * 0.6 / size, low, high)).rgb;
                gathered /= 3.0 * alpha;
                float most = max(gathered.r, max(gathered.g, gathered.b)), least = min(gathered.r, min(gathered.g, gathered.b));
                float chroma = most - least;
                if (chroma > 0.001) {
                    float near = 1.0 - smoothstep(0.0, within, edgeIn);
                    rgb = mix(rgb, clamp((gathered - least) / chroma * most * 1.15, 0.0, 1.0),
                        near * near * smoothstep(0.06, 0.4, chroma) * 0.425);
                }
            }
            float lit = abs(inward.y);
            float line = clamp(deepest * 0.12, unit, 3.75 * unit) * lit;
            float ring = line > 0.001
                ? clamp(edgeIn + 0.5, 0.0, 1.0) * clamp(line - edgeIn + 0.5, 0.0, 1.0) * (1.0 - clamp(edgeIn / line, 0.0, 1.0)) * sqrt(lit) : 0.0;
            // Down a straight side, from where the corners' light has thinned out.
            float along = min(p.y - max(crown, shoulder), bottom - radius - p.y);
            float side = step(0.5, abs(inward.x)) * smoothstep(-37.0 * unit, 16.0 * unit, along - radius);
            rgb *= 1.0 - 0.7 * side * (1.0 - smoothstep(side * unit - 0.5, side * unit + 0.5, edgeIn))
                * mix(0.5, 1.0, dot(rgb, vec3(0.2126, 0.7152, 0.0722)));
            float light = ring / (1.0 + (1.0 - ring) * 1.35);
            rgb = 1.0 - (1.0 - rgb) * (1.0 - min(light * mix(0.32, 1.0, dot(rgb, vec3(0.2126, 0.7152, 0.0722))), 0.35));
            // The light itself, mirrored: white whatever is behind, fuller on the edge that faces it.
            float glare = (ring + exp(-edgeIn / max(1.5 * unit, deepest * 0.25)) * 0.35 * lit * lit) * (inward.y > 0.0 ? 1.0 : 0.6) * 0.1;
            rgb = 1.0 - (1.0 - clamp(rgb, 0.0, 1.0)) * (1.0 - min(glare, 0.85));
        }
        rgb *= 1.0 - 0.06 * smoothstep(0.25, 1.0, p.y / max(bottom, 1.0));
    }
    // A grain that holds still, one value a pixel: each a little towards a mid grey, as Blur my Shell's noise.
    if (grain > 0.0)
        rgb = mix(rgb, vec3(0.4), grain * fract(sin(dot(floor(p), vec2(12.9898, 78.233))) * 43758.5453));
    cogl_color_out.rgb = clamp(rgb, 0.0, 1.0) * cogl_color_out.a;
    cogl_color_out *= max(body, flare);
}
`;

/** Cuts what it is on to the island's shape, and tones it. */
const ShapeMask = shaderEffect('ShapeMask', Object.fromEntries([...SHAPE, ...TONE, ...LENS, ...FROST].map(name => [name, 1])), CODE,
    FUNCTIONS);

/** `names` paired with `values`, as `setUniforms` takes them. */
const zip = (names, values) => Object.fromEntries(names.map((name, i) => [name, values[i]]));

/** Rounds every corner of `actor` by `radius` (in its pixels) in an offscreen pass, so what is round it shows
 * through the corners; null takes it off. For a small actor only (a call's preview). */
export function roundCorners(actor, radius) {
    let mask = actor._roundMask;
    if (radius === null) {
        if (mask) {
            actor.disconnect(mask._sizeId);
            actor.remove_effect(mask);
            actor._roundMask = null;
        }
        return;
    }
    if (!mask) {
        mask = actor._roundMask = new ShapeMask();
        mask.setUniforms(zip(TONE, [1, 0, 1, 1, 0, 0, 0]));
        mask.setUniforms(zip(LENS, [0.55, 0, 1, 0, 0, 1]));
        mask.setUniforms(zip(FROST, [0, 1, 0, 1]));
        mask._sizeId = actor.connect('notify::allocation', () => syncRound(actor));
        actor.add_effect(mask);
    }
    mask._radius = radius;
    syncRound(actor);
}

function syncRound(actor) {
    const mask = actor._roundMask;
    const [width, height] = actor.get_size();
    const radius = Math.min(mask._radius, width / 2, height / 2);
    mask.setUniforms(zip(SHAPE, [width, height, height, 0, width, radius, 0, radius, 1, 0, 0, 0, 0]));
}

// What a copy of a window follows of it: a clone draws its source without the source's own fade and motion.
const MIRRORED = ['opacity', 'scale-x', 'scale-y', 'pivot-point', 'translation-x', 'translation-y'];

/** What of a window is copied: its surfaces alone. Other extensions add to the window's actor (Blur my Shell's
 * blur behind it reads the screen, and drawn a second time here its real one flickers, #23). */
function surfaceOf(actor) {
    return actor.get_children().find(child => child.constructor.$gtype?.name?.startsWith('MetaSurface')) ?? actor;
}

/** A window's moves, resizes and fades: any can uncover a window under it (see `GlassBackdrop._prune`). Each is set
 * before the frame it shows in, where its new allocation is only known as that frame is laid out. */
const UNCOVERING = ['x', 'y', 'width', 'height', ...MIRRORED.filter(name => name !== 'pivot-point')]
    .map(name => `notify::${name}`);

/** The surfaces in `actor` for which GNOME keeps `is-obscured`: whether each lies wholly under windows that are opaque
 * there, worked out before every frame and whatever copies it. None where GNOME has no such property. */
function surfacesIn(actor) {
    const found = GObject.Object.find_property.call(actor.constructor, 'is-obscured') ? [actor] : [];
    for (const child of actor.get_children())
        found.push(...surfacesIn(child));
    return found;
}

/** Whether `surface` (see `surfacesIn`) is wholly under windows that are opaque there. */
function isObscured(surface) {
    // A property of a class GNOME doesn't describe, so read through a GValue.
    const value = new GObject.Value();
    value.init(GObject.TYPE_BOOLEAN);
    surface.get_property('is-obscured', value);
    return value.get_boolean();
}

/** A copy that tells Clutter it draws only within `paintArea` (its own pixels), so a change in its source redraws
 * just that part of the screen; with `mirror` (an actor), it fades, scales and moves as that does. */
const AreaClone = GObject.registerClass(
class AreaClone extends Clutter.Clone {
    _init(source, {mirror = null} = {}) {
        super._init({source});
        this._area = null;
        this._bindings = mirror
            ? MIRRORED.map(name => mirror.bind_property(name, this, name, GObject.BindingFlags.SYNC_CREATE)) : [];
        this.connect('destroy', () => this._bindings.forEach(binding => binding.unbind()));
    }

    set paintArea(area) {
        const old = this._area;
        if (old && ['x', 'y', 'width', 'height'].every(key => old[key] === area[key]))
            return;
        this._area = area;
        // Clutter keeps the last volume until told: the redraws would stay in the old area.
        this.invalidate_paint_volume();
    }

    vfunc_get_paint_volume(volume) {
        if (!this._area)
            return false;
        volume.set_origin(new Graphene.Point3D({x: this._area.x, y: this._area.y, z: 0}));
        volume.set_width(this._area.width);
        volume.set_height(this._area.height);
        return true;
    }
});

/** The blurred backdrop of a see-through theme, for the island or any rounded shape beside it. The blur is on a frame a
 * radius larger all round (its edges blur what is there), drawn small and blurred there (`blurShrink`); the cut on this
 * actor, so its shader's pixels are the shape's. */
export const GlassBackdrop = GObject.registerClass(
class GlassBackdrop extends St.Widget {
    _init() {
        super._init({visible: false, clip_to_allocation: true});
        this._pad = 0;
        /** How many times smaller than the screen the blur is worked out (see `blurShrink`). */
        this._shrink = 1;
        this._on = false;
        this._rect = null;
        this._frame = new St.Widget({clip_to_allocation: true});
        this.add_child(this._frame);
        // The copies, at their places on the screen: the wallpaper, the windows under the island, the top bar.
        this._layers = new Clutter.Actor();
        this._frame.add_child(this._layers);
        this._blur = new Shell.BlurEffect({mode: Shell.BlurMode.ACTOR});
        this._frame.add_effect(this._blur);
        // What changed under it is blurred again in the frame it changed in. Held back to 30 a second, the glass trailed
        // what is round it by up to 40 ms, and the redraws catching up cost more frames than they saved (measured).
        this._mask = new ShapeMask();
        this.add_effect(this._mask);
        this._wallpaper = null;
        this._bar = null;
        /** The overview, copied while it is up (see `_syncOverview`). */
        this._overview = null;
        this._windows = new Map();
        this._watched = new Set();
        this._places = null;
        /** Override-redirect windows (an X11 menu) where they are: not copied (see `_prune`). */
        this._overrides = [];
        this._later = 0;
        /** Whether a copy is hidden, under other windows (see `_prune`), and the look that hides those. */
        this._pruned = false;
        this._pruneLater = 0;
        // Going with the island (Isle off, the shell shutting down): its signals and copies go with it; only a
        // pending look is taken back, as the shell may already be gone.
        this.connect('destroy', () => {
            this._on = false;
            if (this._later)
                global.compositor?.get_laters().remove(this._later);
            if (this._pruneLater)
                global.compositor?.get_laters().remove(this._pruneLater);
            this._later = this._pruneLater = 0;
            this._watched.clear();
            this._windows.clear();
            this._places = null;
        });
    }

    /** Shows it blurred and toned as `blur` says ({radius, brightness, small, large, lo, span, gamma, sheen, glow}:
     * see theme.js), or takes it down for null. */
    set look(blur) {
        if (blur) {
            const shrink = blurShrink(blur.radius);
            this._blur.radius = Math.round(blur.radius / shrink);
            this._blur.brightness = blur.brightness;
            this._tone = blur;
            const padded = blur.radius !== this._pad;
            this._pad = blur.radius;
            this._shrink = shrink;
            this._start();
            // The frame reaches out by the blur's radius: a new radius (the tint, Glass to Clear) moves where the
            // copies must sit in it, though the island stays where it is (`place` re-places them only as it moves).
            if (padded) {
                this._placeFrame();
                this._placeCopies();
            }
        } else {
            this._stop();
        }
        this._syncVisible();
    }

    /** Copies and follows what is behind the island. */
    _start() {
        if (this._on)
            return;
        this._on = true;
        this._wallpaper = new AreaClone(Main.layoutManager._backgroundGroup);
        // The bar alone, not its box: Blur my Shell puts its blur there, and copied it flickers (#31, as #23).
        this._bar = new AreaClone(Main.panel);
        this._layers.add_child(this._wallpaper);
        this._layers.add_child(this._bar);
        // Each let go of when either side goes, so nothing is left behind as the shell shuts down.
        const later = () => this._queueSync();
        global.window_group.connectObject('child-added', later, 'child-removed', later, this);
        global.display.connectObject('restacked', later, this);
        // A bar that hides or slides away (another extension) shows here as it is.
        Main.layoutManager.panelBox.connectObject('notify::allocation', later, 'notify::mapped', later,
            'notify::translation-y', later, 'notify::opacity', later, this);
        Main.panel.connectObject('notify::allocation', later, this);
        // The overview hides the windows and shows itself in their place (#85).
        Main.overview.connectObject('showing', () => this._syncOverview(), 'hidden', () => this._syncOverview(), this);
        this._syncOverview();
        this._queueSync();
    }

    /** In the overview, what is behind the island is the overview itself (its search, its workspaces), the windows
     * hidden: copied whole in their place while it is up, also as it opens and closes. */
    _syncOverview() {
        const up = Main.overview.visible;
        if (up === Boolean(this._overview))
            return;
        if (up) {
            const overview = Main.layoutManager.overviewGroup;
            this._overview = new AreaClone(overview);
            this._layers.insert_child_above(this._overview, this._wallpaper);
            // Its copy takes the size it has (see `_placeCopies`): as it shows, it may not be laid out yet, and a
            // copy 0 × 0 lets the wallpaper show through the glass.
            overview.connectObject('notify::allocation', () => this._queueSync(), this._overview);
        } else {
            this._overview.destroy();
            this._overview = null;
        }
        this._syncWindows();
    }

    /** Lets go of every copy and signal: glass turned off. */
    _stop() {
        if (!this._on)
            return;
        this._on = false;
        if (this._later)
            global.compositor.get_laters().remove(this._later);
        if (this._pruneLater)
            global.compositor.get_laters().remove(this._pruneLater);
        this._later = this._pruneLater = 0;
        this._pruned = false;
        for (const object of [global.window_group, global.display, Main.layoutManager.panelBox, Main.panel, Main.overview])
            object.disconnectObject(this);
        this._watched.forEach(actor => actor.disconnectObject(this));
        this._watched.clear();
        this._places = null;
        this._windows.forEach(clone => clone.destroy());
        this._windows.clear();
        this._wallpaper?.destroy();
        this._bar?.destroy();
        this._overview?.destroy();
        this._wallpaper = this._bar = this._overview = null;
    }

    _syncVisible() {
        this.visible = this._on;
    }

    /** Looks again at the windows once before the next frame, however many changed. */
    _queueSync() {
        this._places = null;
        if (!this._on || this._later)
            return;
        this._later = global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
            this._later = 0;
            this._syncWindows();
            return false;
        });
    }

    /** The windows that may be copied, in their stacking order, with where each is: read again only after one changed
     * (see `_queueSync`), not on every frame of the island moving. */
    _windowPlaces() {
        if (this._places)
            return this._places;
        const actors = global.get_window_actors();
        // Every window is followed (a move can bring one under the island); only those under it are copied.
        for (const actor of actors) {
            if (this._watched.has(actor))
                continue;
            this._watched.add(actor);
            actor.connectObject(
                'notify::allocation', () => this._reaches(actor) ? this._queueSync() : this._places = null,
                'notify::visible', () => this._queueSync(),
                // Its surfaces can be replaced (an X11 window going full screen): copied anew.
                'child-added', () => this._queueSync(),
                'child-removed', () => this._queueSync(),
                // A closed window's actor goes with its handlers: only forgotten here.
                'destroy', () => {
                    this._watched.delete(actor);
                    this._queueSync();
                }, this);
            // At once, not before the next frame: the frame it moves in may already show what it uncovers.
            for (const signal of UNCOVERING)
                actor.connectObject(signal, () => this._reaches(actor) && this._unprune(), this);
        }
        const place = actor => ({actor, x: actor.x, y: actor.y, width: actor.width, height: actor.height});
        // A window by the part of it that is seen, not the clear margin its app draws the shadow in: with that alone
        // under the island, a window beside it had the glass blurred again on every frame it drew.
        const seen = actor => {
            const frame = actor.meta_window.get_frame_rect(), buffer = actor.meta_window.get_buffer_rect();
            return {actor, x: actor.x + frame.x - buffer.x, y: actor.y + frame.y - buffer.y, width: frame.width, height: frame.height};
        };
        const shown = actors.filter(actor => actor.visible);
        this._places = shown.filter(actor => actor.meta_window && !actor.meta_window.is_override_redirect()).map(seen);
        this._overrides = shown.filter(actor => actor.meta_window?.is_override_redirect()).map(place);
        return this._places;
    }

    /** Whether `actor` (a window) is copied here or would be where it now is: one that moves elsewhere changes nothing. */
    _reaches(actor) {
        if (this._overview)
            return false;
        const rect = this._frameRect();
        return this._windows.has(actor) || actor.meta_window?.is_override_redirect() || !rect || overlaps(actor, rect);
    }

    /** Hides the copies of windows wholly under others, as GNOME found them at the last frame (`is-obscured`), so
     * what changes in them blurs nothing again, and GNOME may let them rest. */
    _prune() {
        const rect = this._frameRect();
        if (!this._on || !rect || this._overrides.some(place => overlaps(place, rect)))
            return;
        for (const clone of this._windows.values()) {
            if (clone.visible && this._covered(clone)) {
                clone.hide();
                this._pruned = true;
            }
        }
    }

    /** Whether all of `clone`'s window is under other windows; follows each of its surfaces, to show it again the
     * moment that changes. */
    _covered(clone) {
        // Clutter clears a clone's source when the application surface is destroyed.
        // That can happen after pruning was queued for the previous frame.
        const source = clone.source;
        if (!source)
            return false;
        const surfaces = surfacesIn(source);
        clone._surfaces ??= new Set();
        for (const surface of surfaces) {
            if (clone._surfaces.has(surface))
                continue;
            clone._surfaces.add(surface);
            surface.connectObject('notify::is-obscured', () => {
                if (isObscured(surface))
                    this._queuePrune();
                else
                    this._unprune();
            }, 'destroy', () => clone._surfaces?.delete(surface), clone);
        }
        return surfaces.length > 0 && surfaces.every(isObscured);
    }

    /** Hides what is under other windows once this frame is drawn: GNOME then knows what it covers. */
    _queuePrune() {
        if (!this._on || this._pruneLater)
            return;
        this._pruneLater = global.compositor.get_laters().add(Meta.LaterType.IDLE, () => {
            this._pruneLater = 0;
            this._prune();
            return false;
        });
    }

    /** Shows every copy hidden by `_prune` again, then looks again after the frame: something moved, and may
     * have uncovered one. */
    _unprune() {
        if (this._pruned) {
            this._pruned = false;
            this._windows.forEach(clone => clone.show());
        }
        this._queuePrune();
    }

    /** Copies the windows that reach under the island, in their stacking order, and follows each window. */
    _syncWindows() {
        if (!this._on)
            return;
        const places = this._windowPlaces();
        const rect = this._frameRect();
        // None in the overview: it shows them itself, where it has them.
        const under = rect && !this._overview ? places.filter(place => overlaps(place, rect)).map(({actor}) => actor) : [];
        // Whatever changed may have uncovered one: all shown, and those still covered hidden after the frame.
        this._unprune();
        for (const [actor, clone] of this._windows) {
            if (!under.includes(actor)) {
                clone.destroy();
                this._windows.delete(actor);
            }
        }
        let below = this._overview ?? this._wallpaper;
        for (const actor of under) {
            let clone = this._windows.get(actor);
            const source = surfaceOf(actor);
            if (clone && clone.source !== source) {
                clone.destroy();
                clone = null;
            }
            if (!clone) {
                clone = new AreaClone(source, {mirror: actor});
                // A surface that comes or goes (a video's) may not be covered: looked at again.
                if (source !== actor)
                    source.connectObject('child-added', () => this._queueSync(), 'child-removed', () => this._queueSync(), clone);
                this._windows.set(actor, clone);
                this._layers.add_child(clone);
            }
            // Only when out of order: restacking always lays the copies out again.
            if (clone.get_previous_sibling() !== below)
                this._layers.set_child_above_sibling(clone, below);
            below = clone;
        }
        if (this._bar.get_previous_sibling() !== below)
            this._layers.set_child_above_sibling(this._bar, below);
        this._placeCopies();
    }

    /** Where the frame lies on the screen, or null before it is placed. */
    _frameRect() {
        if (!this._rect)
            return null;
        const {stageX, stageY, width, height} = this._rect, pad = this._pad;
        return shrunkFrame({x: stageX - pad, y: stageY - pad, width: width + 2 * pad, height: height + 2 * pad}, this._shrink);
    }

    /** The frame round the shape, laid out small and drawn at its full size. */
    _placeFrame() {
        const rect = this._frameRect();
        if (!rect)
            return;
        const shrink = this._shrink;
        this._frame.set_position(rect.x - this._rect.stageX, rect.y - this._rect.stageY);
        this._frame.set_size(rect.width / shrink, rect.height / shrink);
        this._frame.set_scale(shrink, shrink);
        this._layers.set_scale(1 / shrink, 1 / shrink);
        this._layers.set_position(-rect.x / shrink, -rect.y / shrink);
    }

    /** Each copy at its source's place, drawing only over the frame. */
    _placeCopies() {
        const rect = this._frameRect();
        if (!rect)
            return;
        const place = (clone, x, y) => {
            clone.set_position(x, y);
            clone.paintArea = {x: rect.x - x, y: rect.y - y, width: rect.width, height: rect.height};
        };
        place(this._wallpaper, 0, 0);
        if (this._overview) {
            // It asks for no size of its own (GNOME gives it the screen's): the copy takes the one it has.
            const overview = Main.layoutManager.overviewGroup;
            this._overview.set_size(overview.width, overview.height);
            place(this._overview, overview.x, overview.y);
        }
        // Where the bar is really drawn, through every holder: another extension may take it out of GNOME's box into
        // its own (a taskbar at the screen's bottom), and read from the box alone its copy lands under the island.
        const bar = Main.layoutManager.panelBox;
        let {x, y} = Main.panel.apply_relative_transform_to_point(Main.layoutManager.uiGroup, new Graphene.Point3D());
        if (!Number.isFinite(x) || !Number.isFinite(y))
            ({x, y} = {x: bar.x + bar.translation_x + Main.panel.x, y: bar.y + bar.translation_y + Main.panel.y});
        // Hide the top bar keeps it mapped, at no opacity (see `hidePanel`). Away from the frame its copy is hidden, as
        // whatever changes in the bar (its clock, a graph) would blur the frame again.
        this._bar.visible = Main.panel.mapped && bar.opacity > 0 &&
            overlaps({x, y, width: Main.panel.width, height: Main.panel.height}, rect);
        place(this._bar, x, y);
        // A window scales its surfaces up itself on a display scaled without scaled views (GNOME 46 at 200%).
        this._windows.forEach((clone, actor) => {
            // A window with no surfaces yet is copied whole, until they come (see `surfaceOf`).
            if (clone.source === actor) {
                place(clone, actor.x, actor.y);
                return;
            }
            const scale = actor.get_child_transform?.()?.get_x_scale?.() || 1;
            clone.set_size(clone.source.width * scale, clone.source.height * scale);
            place(clone, actor.x + clone.source.x * scale, actor.y + clone.source.y * scale);
        });
    }

    /** Over `width` × `height` at `stageX`, `stageY`: the body `left` to `right` and down to `bottom`, its bottom
     * corners `radius` round and its top ones `crown` (a pill, a bubble), shoulders `shoulder` wide. */
    place({stageX, stageY, width, height, bottom = height, left, right, radius, shoulder = 0, crown = 0,
        reach, open, drop = 0, split = 0, separation = 0, goo = 0}) {
        if (!this._on)
            return;
        const old = this._rect;
        this._rect = {stageX, stageY, width, height};
        this.set_size(width, height);
        this._placeFrame();
        this._mask.setUniforms(zip(SHAPE, [width, height, bottom, left, right, Math.min(radius, (right - left) / 2, bottom),
            shoulder, Math.min(crown, (right - left) / 2, bottom), reach, drop, split, separation, goo]));
        const tone = this._tone;
        this._mask.setUniforms(zip(TONE, [tone.small + (tone.large - tone.small) * open, tone.lo, tone.span, tone.gamma,
            tone.deep ?? 0, tone.sheen, tone.glow]));
        this._mask.setUniforms(zip(LENS, [tone.knee ?? 0.55, (tone.lens ?? 0) * uiScale(), (tone.band ?? 1) * uiScale(),
            tone.spread ?? 0, tone.rim ?? 0, (tone.rimWidth ?? 1) * uiScale()]));
        this._mask.setUniforms(zip(FROST, [tone.frost ?? 0, tone.ripple ?? 1, tone.grain ?? 0, uiScale()]));
        // A new size can bring other windows under it.
        if (!old || old.stageX !== stageX || old.stageY !== stageY || old.width !== width || old.height !== height)
            this._syncWindows();
    }
});
