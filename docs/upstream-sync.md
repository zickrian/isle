# Keeping this fork in step with upstream Isle

This repo (`oreocapybara/isle-oreo`) is a fork of [`zickrian/isle`](https://github.com/zickrian/isle). Upstream
releases often (1.8.2 → 1.8.3 took four days), and most of our work touches the same GNOME extension files, so plan
on a merge for every release. Merging 1.8.3 conflicted in 15 files.

## One-time setup

```sh
git remote add upstream https://github.com/zickrian/isle.git
git config rerere.enabled true      # git replays how a conflict was resolved the next time it comes up
git config merge.conflictStyle zdiff3   # conflict markers also show the common ancestor
```

## Each upstream release

1. **Start clean.** Commit or stash your work in progress. Nothing should show in `git status`.

2. **See what's new.**

   ```sh
   git fetch upstream --tags
   git log --oneline main..upstream/main          # their commits
   git show upstream/main:CHANGELOG.md | sed -n '/^## \[/,/^## \[/p' | head -80   # their release notes
   ```

3. **Dry-run the merge.** This writes nothing to your files and lists what will conflict:

   ```sh
   git merge-tree --write-tree --name-only main upstream/main
   ```

4. **Merge on a task branch** (AGENTS.md: never on `main`). Merge the release tag, not a moving branch:

   ```sh
   git switch main && git pull
   git switch -c merge/upstream-X.Y.Z
   git merge --no-ff vX.Y.Z
   ```

5. **Resolve the conflicts** using the hotspots below, then look for breakage that merges cleanly but isn't
   right. Check for duplicate settings keys and run every check before you commit.

6. **Commit** with the message `Merge upstream Isle X.Y.Z` and a body that says which side won each overlap.
   Push the branch and open a PR to `main`.

7. **Try it in GNOME Shell** before merging the PR: run `./install.sh`, log out and back in (Wayland), then open
   every page.

Don't rebase our commits onto upstream. The branches are already shared, and a merge keeps one resolution per
release instead of one per commit.

## Conflict hotspots

These are the places where our changes and upstream's keep landing on each other, and how we resolve them.

### AI usage providers

Upstream adds providers (OpenCode and Qwen in 1.8.3). We add our own (Kiro). A provider is listed in **every** one
of these places, so a new one from either side has to reach all of them:

| File | What lists providers |
|---|---|
| `gnome-extension/src/pageOrder.js` | `PROVIDER_ORDER` |
| `gnome-extension/src/palette.js` | `AI` colours |
| `gnome-extension/src/pages/usage.js` | `LOGOS` |
| `gnome-extension/icons/isle-<id>.svg` | the logo |
| `gnome-extension/src/controller.js` | the `usage-*` keys it watches, and the config it sends isled |
| `gnome-extension/schemas/…gschema.xml` | `usage-<id>` keys, and the `usage-order` description |
| `gnome-extension/prefs.js` | the AI Usage rows, and the "Sign in to …" text |
| `crates/isle-daemon/src/usage.rs` | `Config` fields, `Default`, and the reading loop |
| `tests/extension/pageOrder.test.js` | the expected orders |
| `README.md`, `docs/product-spec.md` | the descriptions |

Rule: upstream's providers go first, in upstream's order, and ours go after. If upstream adds a provider we already
have (OpenCode in 1.8.3), take upstream's version, delete ours, and drop our duplicate settings key.

### Closed-island sign sizes (`gnome-extension/src/compact.js`, `_sizes`)

We shrink the signs to fit the island's height in every shape. Upstream added `fitSigns` (`barRules.js`), which
only works in the bar. We keep ours and remove upstream's `SIGN_CLEAR`/`fitSigns` import from `compact.js`. Leave
`barRules.js` itself alone, because its tests still use it. Our `SIZES`/`LARGE_SIZES` values win.

### Page heights (`gnome-extension/src/expanded.js`, `controller.js`)

We have `pageRoom`/`heightFor`, so the Calendar sizes itself to its content. Upstream has `notificationsFit`, so the
taller Notifications page only grows as far as it needs. Keep both setters, and in `_syncPageHeights` handle
`heightFor` pages first, then Notifications with the `cards` argument.

### Notification stacks (`gnome-extension/src/pages/notifications.js`)

We group notifications into stacks by app. Upstream sizes the page by its `cards` getter. Ours counts a folded
stack as one card, and `_setExpanded` emits `height-wanted`. If upstream changes how cards are counted, keep
counting what is actually shown.

### Text that scrolls when cut off (`Marquee` in `widgets.js`)

We replaced `ellipsize = END` on one-line labels with `new Marquee(label, {hover: …})`. When upstream adds
`ellipsize` to a label we've wrapped, keep the `Marquee` and drop the `ellipsize` line.

### Calendar, weather, world clocks, power-mode alert

These are ours alone. They show up as conflicts only around neighbouring code (for example, the "Calendar and
Weather" page in `prefs.js` sits next to upstream's Pages page). Keep both sides.

### `CHANGELOG.md`

Our changes stay under `## [Unreleased]`, and upstream's release section goes under it. Never edit upstream's
released sections.

### `stylesheet.css`

Usually a property on both sides of one rule. Take upstream's properties and add our extra rules after.

### `metadata.json`, `Cargo.toml` versions

Take upstream's version numbers, so the installed extension reports the release it's based on.

## Checks to run after resolving

These are what CI runs (`.github/workflows/ci.yml`), minus the Windows build:

```sh
git grep -n '^<<<<<<< \|^>>>>>>> '                       # no markers left
grep -o '<key name="[^"]*"' gnome-extension/schemas/*.xml | sort | uniq -d   # no duplicate keys
glib-compile-schemas --strict --dry-run gnome-extension/schemas
for f in gnome-extension/*.js gnome-extension/src/*.js gnome-extension/src/pages/*.js; do
    node --experimental-default-type=module --check "$f"; done
npx eslint
node --experimental-default-type=module --test tests/extension/*.test.js
for t in tests/extension/*.gjs.js; do gjs -m "$t"; done
cargo fmt --all --check
cargo clippy -p isle-daemon -p isle-core -p isle-assistant --all-targets -- -D warnings
cargo test --workspace --exclude isle-windows --exclude isle-whisper
```

`isle-windows` and `isle-whisper` don't build on Linux without extra toolchains (Windows target, cmake/Vulkan).
CI checks them on the PR.

## Making the next merge smaller

- Put new fork-only features in new files (as `Marquee` lives in `widgets.js` and the calendar's weather in
  `weather.js`) rather than spreading them through shared ones.
- Keep provider lists one entry per line. A change from each side then touches different lines, so they merge
  on their own.
- Send generic fixes upstream as PRs. Once upstream takes them, we don't have to carry them.
- Merge each upstream release soon after it ships. Two releases of drift conflict far more than one.
