// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// "rrggbb" as [r, g, b] in 0..1.
const rgb = hex => [0, 2, 4].map(i => parseInt(hex.slice(i, i + 2), 16) / 255);

export const WHITE = [1, 1, 1];
export const GREEN = rgb('30d158');
export const RED = rgb('ff453a');
export const BLUE = rgb('0a84ff');
export const ORANGE = rgb('ff9f0a');
export const YELLOW = rgb('ffd60a');
export const INDIGO = rgb('5e5ce6');

// Each AI's own colour, as its mark has it (icons/isle-claude.svg, isle-agy.svg; OpenAI's green; Grok's white): its
// plan's bars on the Usage page and its alerts' ring and badge.
export const AI = {claude: rgb('d97757'), codex: rgb('10a37f'), grok: rgb('edf0f5'), agy: rgb('3186ff'),
    opencode: rgb('f1ecec'), qwen: rgb('6950ef')};
