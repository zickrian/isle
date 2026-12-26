// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** The default open page's height (expanded.js PAGE_HEIGHT). Large is taller. */
export const STANDARD_PAGE_HEIGHT = 150;

/** Large pages sit the usage block in the vertical centre; the default page keeps it under the header. */
export function usageCentered(pageHeight, standard = STANDARD_PAGE_HEIGHT) {
    return pageHeight > standard;
}
