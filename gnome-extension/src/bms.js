// SPDX-License-Identifier: GPL-3.0-or-later

import St from 'gi://St';

import {displayScale} from './compat.js';

const ACKNOWLEDGED = 'bms-popup-blurred';
export const TRANSPARENT_FILL = [0, 0, 0, 0];

/** Build a leaf opt-in target for Blur My Shell's Popups pipeline. Callers mount it beside the
 * island rather than inside it and only while eligible, because BMS rescans the subtree of any
 * parent containing a bms-popup-blur-target on allocation and checks every descendant's
 * transitions on each update. */
export function popupBlurTarget(owner, onAcknowledgementChanged) {
    const target = new St.Widget({
        reactive: false,
        visible: false,
        style_class: 'bms-popup-blur-target bms-redraw-blur-instant',
    });
    let acknowledged = false;
    target.connectObject('notify::style-class', () => {
        const next = target.has_style_class_name(ACKNOWLEDGED);
        if (next === acknowledged)
            return;
        acknowledged = next;
        onAcknowledgementChanged();
    }, owner);
    return target;
}

/** BMS owns the acknowledgement class. Visibility is Isle's permission to use the blur. */
export function popupBlurActive(target) {
    return Boolean(target?.visible && target.has_style_class_name(ACKNOWLEDGED));
}

/** A radius in stage pixels, in the CSS units that St and BMS use for the target. */
export function setPopupBlurRadius(target, radius) {
    const style = `border-radius: ${(radius / displayScale()).toFixed(2)}px;`;
    if (target.get_style() !== style)
        target.set_style(style);
}

/** BMS renders a rounded rectangle. Isle supplies the pill body below its gap and the shader's
 * subpixel offset, translated into the target's parent coordinates (`x`, `y`). */
export function placePillBlur(target, box, height, fraction, x = 0, y = 0) {
    const width = box.right - box.left;
    const bodyHeight = height - box.gap;
    if (width <= 0 || bodyHeight <= 0 || box.crown !== box.radius || box.shoulder) {
        if (target.visible)
            target.hide();
        return;
    }

    target.set_position(x + box.left + fraction, y + box.gap);
    target.set_size(width, bodyHeight);
    setPopupBlurRadius(target, Math.min(box.radius, width / 2, bodyHeight / 2));
    if (!target.visible)
        target.show();
}
