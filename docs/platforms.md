# Isle on each system

How Isle is laid out for the systems it runs on, how a release is made for them, and how each finds its updates.
GNOME is the first; Windows is the second; KDE comes after, and takes its place here without anything above
it moving.

## The parts

| Folder | What it is | Runs on |
|---|---|---|
| `crates/isle-core` | The rules every system shares: timers, reminders, lyrics' timing, calendars, which release is newest. No D-Bus, no window, no network. | All |
| `crates/isle-daemon` | `isled`, the Linux service: music (MPRIS), AI usage, the assistant, the shelf, phone sharing, on D-Bus. | Linux (GNOME, later KDE) |
| `crates/isle-shelf`, `crates/isle-whisper` | The Shelf's drag-and-drop window (GTK), and speech recognition (whisper.cpp) for the assistant. | Linux |
| `crates/isle-assistant` | The assistant's rules both systems run: what the AIs answer and how it is read, who they are, Claude Code's arguments. | All |
| `gnome-extension/` | The island on GNOME Shell (GJS). Talks to `isled` on D-Bus. | GNOME 46 to 51 |
| `crates/isle-windows` | Isle for Windows: the island, drawn by Windows' own compositor, and its work, in one program. Its platform-free parts (the island's shape, springs, sizes, look, clock, settings) build and are tested on Linux too. | Windows 10 (2004+), 11 |
| `kde/` (later) | The island on KDE Plasma. It will talk to the same `isled` as GNOME. | KDE Plasma |

What a system shows is its own (GNOME's extension, Windows' program, KDE's later); what it knows comes from
`isle-core`, and on Linux from `isled`. A rule that more than one system needs moves into `isle-core`, tested there
once.

## Looking the same everywhere

The island is GNOME's, on every system: the same sizes and springs (`gnome-extension/src/controller.js`,
`spring.js`), the same look (`theme.js`) and icons (`gnome-extension/icons`). On Windows these are read from the
same files where they can be (icons) and copied, with the file and the name they come from, where they can't
(sizes, springs, colours: `crates/isle-windows/src/layout.rs`, `spring.rs`, `look.rs`). What is each system's own
follows that system, so Isle is at home on it and not a copy set down there:

- **Type.** GNOME's island is set in Inter (`data/fonts`), which Isle brings. Windows' is set in Windows 11's own
  Segoe UI Variable, as the taskbar's clock and Settings are (Segoe UI on Windows 10, which hasn't it); Isle for
  Windows carries no font.
- **Size.** On Windows the island follows Windows' scale for its display (Settings → Display → Scale), as every
  Windows program does: its type is as large as Windows' own, and both change the moment the scale does. Open,
  it takes two fifths of the screen's width at most (`layout::OPEN_SHARE`, about what a notch's panel takes of a
  laptop's screen): where Windows' scale alone would make it wider (1920 × 1080 at 150%), it and its type are
  smaller by as much as the screen falls short, never under 70% (`layout::fit`). Windows' Text size makes it
  larger again (`layout::zoom`).
- **An alert's corners.** Hung from the screen's edge (the notch), an alert's corners are a third of its height,
  as the closed island's and the assistant's are; GNOME's half-capsule (PEEK_RADIUS) is kept for the pill, which
  floats.
- **Its own space.** With Settings → Island → Its own space on, the top of the display kept for the notch is
  4 px taller than the notch (`layout::NOTCH_SPACE_GAP`), so a maximised window's top edge is a little under the
  island, as under GNOME's top bar, not against it. The pill already has its gap on both sides. Another app's
  top toolbar keeps its place above the strip, as Windows stacks them. Settings → Top Bar → Colour shades the strip
  from see-through glass (0, the default) to black in steps of 5, as GNOME's Top bar shades its bar; at black the
  notch blends into it. Nothing is blurred behind it, and clicks still reach the windows under it.
- **Top bar.** Settings → Top Bar → Show top bar (on in a new Isle, off in one updated from before it; the
  strip above comes and goes with it) draws in that strip
  what GNOME's top bar shows beside the island: the app in front at the left; at the right the microphone (orange,
  only while an app uses it), the volume (a speaker with a wave a third, slashed while muted), the network (Wi-Fi
  lit as far as its signal reaches, looked at every 20 s while on Wi-Fi; a cable; or Wi-Fi struck through), the
  battery as the Devices page draws it, its level inside, and the date and time. Each has its own switch. A click
  on a sign opens a card in the island's look that does the job in place, as GNOME's Quick Settings: the volume's
  slider (live, on the default output) and Mute, the wheel over the speaker changing it too; the apps using the
  microphone and a switch to mute it (the bar's microphone struck through while muted); Wi-Fi's name and signal, its
  radio's switch (Windows.Devices.Radios, left out where Windows refuses Isle) and the networks nearby (Windows'
  WLAN API: a saved or open one joined with a click, a secured new one opening Windows' page; where Windows shows
  them only to apps allowed the location, the card says so); the battery's time left or to full and whether
  Battery saver is on (no app may switch it). Windows' own Settings page is the card's last line. The card takes
  the keyboard (Tab, Up and Down move, Enter or Space uses, Left and Right move the slider, Escape closes) and closes
  as another window is used or a press lands elsewhere; it is never taller than the display below the bar, the
  networks nearby left out first (`quick.rs`). On the date and time, the Calendar. Short of room (a large Text
  size), the signs nearest the island are left out first, never drawn over it (`bar::place_right`). Windows has no Isle
  dock: the taskbar stays Windows' own.
- **Other apps' top bars.** A taskbar moved to the top, or a bar such as YASB, Zebar, Seelen UI or MyDockFinder's,
  keeps the top of the display as its own (Windows' work area). A closed pill sits in the middle of that bar, as
  much room above it as below, when the bar has room for it and 3 px each side (34 px at 100%); in a bar too short
  it hangs 3 px under it. The notch hangs from the bar's bottom edge as it hangs from the screen's. The island moves
  once when the bar comes, goes or changes height, stays above an always-on-top bar, and opens down from where it
  is (`layout::below_bars`). With something full screen, the bars hide and the island is at the top again. With Its
  own space on, the pill stays centred in Isle's own strip, which Windows keeps below the other bar.
- **Clock.** 24-hour by default. As Windows (Settings → Island → Time format), it follows Windows' short
  time format (Settings → Time & language → Language & region → Regional format), 12- or 24-hour and with AM/PM or
  not, as the taskbar's clock does; a 12-hour clock chosen in Isle has Show AM/PM.
- **One size, one height.** Windows has no Size and no Island height in Settings: the closed island is 30 px
  tall (a pill 28), Isle's own, at whatever scale Windows gives it.
- **Two looks.** Windows has Black and Glass; Clear Glass is GNOME's. Glass is one look on Windows, clear glass
  with what is behind it blurred, and a slider from dark to light. Its edge is a line of light about a pixel wide at any
  scale, brightest at the upper left, softer at the lower right and all but gone down the sides, with the colour behind
  the glass gathered inside it (`look.rs`, `rim.rs`, `win/glass.rs`). The edge does not bend what is behind it as
  GNOME's Crystal does: Windows refuses to move or scale a window's backdrop, and gives it already blurred, so a true
  bend would need a screen capture. A settings file that says Clear Glass (`"look": "clear"`) opens as Glass.
- **Settings.** GNOME's libadwaita window there, Windows 11's list of sections on the left and settings on the
  right there.

On Windows the closed island is the compact one GNOME's users see in their top bar (a 30 px notch, 140 wide, or a
28 px pill 3 px from the top), centred on the display to the pixel, and it moves with GNOME's springs, fades and
slides (`motion.rs`). Settings → Open and close speed
  (`motion_ms`, GNOME's `island-motion-ms`) plays all of it faster or slower: the springs' stiffness goes with the
  square of the pace and their damping with the pace, so it never overshoots, and what is timed to the island's growth
  goes through `motion::paced`. Auto-hide, hover delays, alerts' lengths and song fades keep their own time.

**What is touched answers.** The times are GNOME's (motion.js's `TOUCH`, here `motion.rs`'s `Touches`), the same at every
open and close speed; each motion starts from wherever the last left off, never goes past its end, and is skipped with
Windows' animation effects off. What a pressed button holds draws in by 4 px (an icon by a sixth at most) in 80 ms and
comes back in 200 ms, all the way down first however short the click; the button's ground, and where it is hit, stay as
they are. Cards, rows and files dim instead. An icon gives way to another in 70 + 170 ms, one at a time, so fast clicks
end on the right one. The lit ground of a choice slides to the next in 220 ms, and a slider glides over a change of 4 px
or more made elsewhere, never under the pointer. A page gets all of it from `Cx` (`button_icon`, `button_word`,
`pressed`, `dimmed`, `sign`, `ground`, `glide`): each thing is known by where it is drawn, or by a name where it moves,
and one first drawn is where it belongs already. The top bar, its menus and the Settings window draw with the same.

**Opened from the keyboard, the island has the keys.** A page's shortcut opens the island holding the keyboard, as
GNOME's does: Esc or a click elsewhere closes it and the keys go back to the window that had them; Ctrl+Tab, Ctrl+Page
Up/Down and Ctrl+1…9 turn its tabs. Opened by the pointer, it never takes the keyboard until a field is pressed.

**The island on every display.** As on GNOME (mirror.js), each other display has a copy of the island: its closed
island and alerts, kept in step after each message (`win/copies.rs`, `Island::follow`). A copy is an island window
of its own class, `IsleIslandCopy`, so the setup and a second start (which look for `IsleIsland`) never find one.
Pointing at a copy brings the island there; it goes back to the display in use once closed.

**Windows has one size.** Isle for Windows has no Size setting and no Large anywhere in its code: the island,
its pages and its type are GNOME's Standard sizes only. Large was asked for on GNOME only; on Windows Isle keeps to
one size, its own, rather than offer a larger one nobody asked for. Don't add a Size row, a tray item or `large`
sizes back to `crates/isle-windows`; a `size` or `large` kept in a settings file is simply left alone.

## Versions and releases

- One version number for Isle: its `major.minor` is its features, the same on every system; the last number is a
  fix, and may be a fix for one system only. Releases take the next number whichever system they are for, so no
  two releases share a number.
- A release carries the packages of the systems it is for, named by `isle-core`'s `Platform::package`:
  - Linux: `isle-<version>-<arch>-linux.tar.gz` (and its `.deb` and `.rpm`);
  - Windows: `isle-<version>-windows-x64-setup.exe`.
- The release workflow (`.github/workflows/release.yml`) makes the release as a draft and publishes it only once
  every system's files are on it, so neither Isle nor `get.sh` ever finds one half uploaded.
- A tag pushed builds every system, unless its version has a line in `packaging/one-system-releases`
  (`1.8.1 windows`, or `linux`): a fix for one system only is released for that system alone, so the other's
  Isle isn't told to update for nothing. The line goes in before the tag is pushed, and stays: the file is the
  list of the releases that were for one system. (Run by hand, `gh workflow run release.yml --ref v1.8.1 -f
  platforms=windows`, the workflow builds the systems asked for.)
- A release without Linux's package (Windows only) is never marked as the latest on GitHub: Isle 1.7.3 and older
  look for updates at GitHub's latest release and would find no package there. The workflow sees to it.
- A test version is a pre-release (`v1.9.0-beta.1`): the workflow publishes it as one, never as the latest, so it
  is never offered as an update. Versions are ordered as semantic versions (`isle-core`'s `release::is_newer`,
  and `prefs.js`'s `isNewer` the same): a test version comes before its own release, so one running
  1.9.0-beta.1 is offered 1.9.0.

## How each finds its updates

Each looks at GitHub's newest releases, at most once a day and only when Settings allows it, and takes the
newest that is out and has its own package (`isle-core`'s `release::newest`):

- **Linux**: `isled` (`crates/isle-daemon/src/updates.rs`), and the island says so; Update runs `get.sh` for that
  version. `get.sh` installing Isle takes the newest release with this computer's package by the same rule.
- **Windows**: Isle itself, with the same rule (`crates/isle-windows/src/win/updates.rs`), once a day while Settings
  → About → Look for new versions is on (an hour after a look that failed, or that found a release still being
  uploaded); it says so on the island once per version, as GNOME's. Update downloads that version's setup into
  `%LOCALAPPDATA%\Isle\updates`, checks it against its published `.sha256` and, once Isle is signed, that the same
  publisher signed it, and runs it quietly: the setup closes Isle, puts the new version in place and starts it.
- **The site** (`isle-site`): its build and its workflow take the newest release with the Linux package, by the
  same rule, so a release for Windows only doesn't move the site's version.

## Building and releasing for Windows

- `packaging/windows/isle.iss` is the setup (Inno Setup 6.6 or newer): Windows 10 (version 2004, build 19041) or newer and x64 only, for the user alone,
  no administrator, in `%LOCALAPPDATA%\Programs\Isle`, a Start menu entry and an uninstaller; Isle's settings are
  in `%APPDATA%\Isle`, what it keeps on this computer in `%LOCALAPPDATA%\Isle`. It closes a running Isle itself
  (its window asked to close, as Quit does) and starts it again afterwards. CI compiles it on each push.
- `isle.exe` carries its icon (`packaging/windows/isle.ico`, every size Windows asks for, drawn from Isle's logo by
  `packaging/windows/icons.py`, as are the setup's pictures), its version (Explorer's Properties → Details) and its
  manifest: per-monitor DPI awareness, Windows 10 and 11, no administrator, Windows' segment heap, and the link to
  Isle's identity package (below; the publisher is the build's `ISLE_PUBLISHER`). Nothing is packed or hidden in it.
  `crates/isle-windows/build.rs` writes them as a compiled resource file itself, so no resource compiler is needed;
  Microsoft's linker and LLVM's take it as it is.
- The release workflow's `windows` job builds `isle.exe` on Windows, packs the identity package (signed releases),
  makes the setup and its `.sha256`, and attaches them to the version's release; CI's `windows` job builds and lints
  it on each push. Both run only with the repository variable `ISLE_WINDOWS` set to `true`, so nothing changes for
  Linux until Windows ships.
- On Linux, `isle.exe` can be built for trying it out with Zig as the linker (`x86_64-pc-windows-gnullvm`); the
  release is built with Microsoft's toolchain on Windows.
- `isle.exe` carries the C runtime (`+crt-static` in `.cargo/config.toml`): Windows has no
  Visual C++ runtime of its own, and Isle 1.8.0, built to load it, did not start on a PC where no other program had
  installed it. The release workflow fails a build that asks for `VCRUNTIME140.dll` or `MSVCP140.dll`.
- **Signing** is ready in the release workflow and off until a provider's secrets are set (the workflow's `windows`
  job says which): Azure Trusted Signing, or SignPath, free for open source. Signed, `isle.exe`
  and the setup carry the publisher's name, SmartScreen stops warning once the certificate is known, Isle's identity
  package comes with them (so Isle can read notifications and Windows' calendars: set the variable `ISLE_PUBLISHER`
  to the certificate's subject as well), and Isle's updater then runs only setups from that same publisher.
  Unsigned, as today, the checksum is the check. So pick a provider for good: a signed Isle won't update itself to a
  setup signed under another name (SignPath's certificate is the SignPath Foundation's, Azure's yours), and that
  version would have to be downloaded by hand once.
- **winget** (`winget install zickrian.Isle`): `packaging/windows/winget/` holds Isle's manifest as a template.
  Nothing is submitted by itself; for each release, by hand: fill in `__VERSION__`, `__DATE__` and `__SHA256__`
  (the setup's `.sha256`), check them with `winget validate --manifest <folder>` and `winget install --manifest
  <folder>` on Windows 11, then open a pull request adding the three files to `microsoft/winget-pkgs` under
  `manifests/z/zickrian/Isle/<version>/`. Later releases can be sent with `wingetcreate update zickrian.Isle
  --version <version> --urls <setup's link> --submit`, which fills in the checksum itself.

## Installing, updating and removing Isle on Windows

- **Installing.** Isle runs on Windows (x64; Windows on Arm runs it as x64; version 2004 or newer). Download
  `isle-<version>-windows-x64-setup.exe` from the newest release on GitHub and open it. It installs for you alone,
  without asking for an administrator. It shows Isle's license (free software: there is nothing to accept), asks
  whether Isle should start when you sign in to Windows (on: Isle is part of your desktop, as it is on GNOME; you
  can change it any time from Isle's icon in the notification area), installs, and starts Isle. Isle is then in
  the Start menu and in Settings → Apps → Installed apps.
- **Updating.** Isle looks for a new version once a day while Settings → About → Look for new versions is on, and
  tells you once when one is out. Click Update (on the island, or from Isle's icon): Isle downloads the new setup,
  checks it, closes, and the new version takes its place and starts, with everything as you left it. Nothing to
  click in between. Opening a newer setup yourself does the same; opening an older one over a newer Isle asks first.
- **Removing.** Settings → Apps → Installed apps → Isle → Uninstall. Isle is closed and everything it added is taken
  away: its files, its Start menu entry, its start at sign-in, its identity package, its hooks in Claude Code's and
  Codex's settings, and the setups it downloaded. It asks whether to remove your settings and what Isle keeps
  (reminders, Isle's events, clipboard history, lyrics) too; No keeps them, so Isle is as it was if
  you install it again.
- **With winget**, once Isle is published there: `winget install zickrian.Isle`, `winget upgrade zickrian.Isle`,
  `winget uninstall zickrian.Isle` (which keeps your settings).
- **"Windows protected your PC".** Until Isle's releases are signed, SmartScreen may show this as you open the
  setup. It says that about any program it hasn't yet seen downloaded by many people, not because it found
  anything; click More info, then Run anyway. To be sure the setup is Isle's: its SHA-256 is published beside it
  (the `.sha256` file; in PowerShell, `Get-FileHash <setup>`), and GitHub records where it was built (`gh
  attestation verify <setup> --repo zickrian/isle`).
- **If your antivirus flags Isle**, it is mistaken: Isle reads no keys (no keyboard hooks), injects nothing into other
  programs, and downloads no program but its own updates, from github.com (songs' lyrics are words, never run). Some of what it does looks like what
  harmful programs do, so here is each, and why: it starts when you sign in (only if you said so, from Windows' own
  Run list); it runs a downloaded program (its own update, checked first); it reads the clipboard (only for the
  Shelf's clipboard history, while that's on, skipping what password managers mark private); it listens on your
  network (only while you share files with your phone); and it keeps its window out of screen captures (only with
  Settings → Island → Hide Isle from screen captures on). Please report it to Microsoft as a false positive at
  https://www.microsoft.com/wdsi/filesubmission (as a home customer, "Incorrectly detected as malware/malicious",
  with the file), and to your antivirus's maker, and tell us in an issue.

## Isle's identity on Windows

Windows lets an app read other apps' notifications (and the calendars) only when it has a package identity, as
apps from the Store do. Isle is not a Store app, so it has an identity package of its own, with nothing in it but
its manifest (`packaging/windows/identity/AppxManifest.xml`): Isle's name, the permissions it may ask for (reading
notifications, the calendars) and `isle.exe` as its app, whose files are Isle's own folder. `isle.exe`'s manifest
names the same package, so Windows gives it that identity whenever it starts from that folder.

- **Signed only.** Windows 11 registers such a package only when it is signed: an unsigned package may not start a
  program ("an unsigned package cannot include Executable activations"), and Windows won't even start a program
  whose manifest names an unsigned package's publisher. So the package's publisher is the subject of the
  certificate Isle's releases are signed with (the release workflow's variable `ISLE_PUBLISHER`, which the build
  writes into `isle.exe`'s manifest too), and only a signed release brings it. Until Isle's releases are signed,
  Isle runs without it: everything else works; the Calendar says that Windows shares its calendars only with a
  signed app, and the Notifications page offers to read Windows' own notification list instead (see What Windows
  doesn't allow, below); Isle's own events, alerts and every other page don't need it.
- **Made.** The release workflow writes the certificate's subject and the version into the manifest, packs it with
  `makeappx pack /nv` into `Isle-identity.msix` and signs it with `isle.exe`; the setup puts it beside `isle.exe`,
  with the pictures the manifest names in `Assets\` (Windows shows them in its privacy settings, beside "Isle").
- **Trying it unsigned.** With Developer Mode on (Settings → System → For developers), the manifest can be
  registered by hand for a build without a certificate, whose publisher is the manifest's own (`CN=zickrian`):
  `Add-AppxPackage -Register AppxManifest.xml -ExternalLocation <Isle's folder>`, with the manifest's pictures in
  `Assets\` beside `isle.exe`. That is for testing; Isle never asks you to turn Developer Mode on.
- **Registered.** As Isle starts without its identity and finds the package beside it, it registers it for you
  (Windows' package manager, the package's place on disk being Isle's folder), then starts itself again: a program
  gets its identity as it starts. This is tried once per version, never twice in a row (`%APPDATA%\Isle\identity`
  keeps the last try). Where Windows turns it down (a policy), Isle carries on without it, and its
  Notifications page says so.
- **Updated.** A new version's setup brings a new package; the new Isle, still with the old version's identity,
  registers its own, which Windows puts in place once that Isle closes.
- **Taken away.** The uninstaller runs `isle.exe --forget-identity`, which removes the package (and Isle's record
  of it) before Isle's folder goes.

## Notifications on Windows

With its identity, Isle asks Windows once whether it may read your notifications; the answer, and any change of
mind later, is in Windows' Settings → Privacy & security → Notifications. It reads the notifications in Windows'
own list (no more than the newest 50, and keeps nothing of them), as they come and go, and lists them on the
Notifications page as GNOME's: newest first, Clear takes them all out of Windows' list too, and a click on one
opens its app. A new one shows as an alert, unless Settings → Alerts leaves them to Windows' own banners. Windows
shows its own banner as well; to see them only in the island, turn off "Show notification banners" for the apps
in Windows' notification settings.

Do Not Disturb is Windows' own: Isle reads it (no alerts while it is on, as GNOME's), but no app may switch it,
so the bell opens Windows' notification settings, where it is (on Windows 10, where it is Focus assist, its own
page, and Isle names it so). The Alarms only Windows turns on by itself while
something is full screen holds Isle's alerts too, unless Settings → Alerts over full-screen apps is on: then they
show over it, while Do Not Disturb turned on by hand or on a schedule (Windows' priority only) still holds them.

## What Isle does on Windows

The same pages, alerts and settings as GNOME's, drawn to GNOME's sizes: Music (with synced lyrics, the pin and the
seekbar's wave), Notifications, Timer, Reminders, Shelf (files, clipboard history, sharing with
a phone), Calendar (Windows' own calendars and Isle's events — a title, its time from the time row, edited with the
pencil, and alerted of before and as they start), Apps, Devices, Usage (Claude, ChatGPT through
Codex, and Antigravity), System (processor, graphics, memory, disk and network), the Call tab during a call, the assistant (the bot, chat), answering Claude Code and Codex,
and the alerts for the volume and brightness, the battery, Bluetooth, the network and Caps Lock. Where Windows
allows less, Isle does the nearest honest thing and says so in Settings:

- The System page reads Windows' own counters every 2 seconds, only while the page or its card on Home is on screen, on
  a thread that ends when they are not (`src/win/system_monitor.rs`, the sums in `isle-core`'s `system.rs`). The
  graphics card is as busy as its busiest engine, as Task Manager has it, and a PC with only Windows' software
  graphics has no GPU card. The network is every hardware adapter that is up, so a VPN's traffic counts once. Windows
  tells an ordinary program no processor's own temperature; Isle shows the firmware's (the thermal zone counters)
  only where it moves and is the processor's or the only one, and otherwise none.
- Windows' own volume and brightness flyout can't be hidden by an app: Isle's shows beside it.
- Windows' Do not disturb can't be switched by an app: during focus Isle holds back its own alerts instead. The
  first focus session that starts with Windows' own off says once that other apps can still show banners, with a
  button to Windows' notification settings.
- Esc closes the open island however it was opened: Esc is a hot key Isle holds only while the island is open
  (and lets go while a field in it is typed in); no other key is taken from the app in front.
- Caps Lock is read as a state a few times a second, only while its alert is on and the island isn't hidden; no
  key is ever read (no hooks).
- Screen sharing can't be seen: the privacy dots are the camera's and the microphone's, and the call's preview
  does not hide while the screen is shared, as GNOME's does. Windows leaves only a whole window out of captures,
  so the island with a call's preview shows in a stream like anything else on screen (leaving it out made the
  island vanish from every stream as it opened during a call); Settings → Island → Hide Isle from screen
  captures leaves the whole island out, for who wants that.
- Shortcuts are Windows' hot keys, set by pressing them; the assistant's is Win+Alt+I, as Win+I is Windows' own.
- A colour of your own for the assistant and for its glow (Settings → Assistant → Look: Colour's last tile, Glow's
  "Your own colour") is picked in Windows' own colour dialog, as GNOME's is in GTK's.
- The assistant is typed to, not spoken to: it has no microphone and no speech recognition (to Isle 1.8.2 it had,
  with whisper.cpp's small model: heavy, and slow to start; an upgrade removes it and its model).
- Three AIs answer the assistant on Windows: Claude Code, Codex and Antigravity, each driven as isled drives it
  (`crates/isle-windows/src/ai/`, `src/win/assistant/`), found where its own Windows installer puts it and on
  the PATH as Windows has it now (never in a network folder), and offered in Settings only when installed.
  Antigravity keeps its sign-in in Windows' Credential Manager, which Isle does not read: it counts as signed in
  once it has answered or listed its models, until it says it is not. Until then Automatic takes it only when
  it is all there is; picked in Settings it answers at once. Signed in, the order is Claude Code, Codex,
  Antigravity. The other AIs isled asks are not part of Isle for Windows: one picked in an older Isle's
  settings.json is Automatic, and their settings in the file are kept as they are.
- The assistant is there only with an AI to ask: its ✦, its shortcut and its face show while Settings has it on
  and one of the three is installed (signed in or not: the island offers the sign-in), and come by themselves
  once one is installed. GNOME shows them from the setting alone. The AIs are looked for anew at every request,
  off the island's thread, so one installed or signed in to a moment ago answers at once.
- A brightness change is shown when it is the user's: any where Windows leaves the brightness alone; where
  Windows follows the light around, one made with the pointer or keyboard in use or in one step of four points
  or more (a laptop's brightness keys often never reach Windows' input, so input alone missed them). Only a
  built-in display's is Windows' to tell of; a desktop monitor's is not watched.
- Isle's icon in the notification area is its own logo, as its program's and Settings' window's.
- The assistant does what Windows lets an ordinary program do (`src/desk.rs`, `src/win/desk/`): it types into no
  other app (text goes to the clipboard), cannot move the windows of a program run as administrator, and opens
  the Settings page for what no app may switch (Do not disturb, Night light). Commands are a fixed few, behind
  Run and Deny.
- A winget command that needs an administrator makes Windows ask (User Account Control). winget has no window,
  so Windows keeps its question minimised on the taskbar, a shield blinking, and an ordinary program may not
  bring it up; Isle finds that window by Windows' own class for it (`$$$Secure UAP Dummy Window Class For
  Interim Dialog`, the same since Windows Vista) and says on the island that Windows asks, for as long as it
  waits (`src/win/assistant/act.rs`). Without that class the shield blinks as on any Windows. An uninstall
  that fails shown nothing (Windows Installer cannot ask for an administrator then) is run once more as
  Settings → Apps removes an app, its own uninstaller showing (`src/win/desk/command.rs`).
- Other apps' notifications come from the official listener once Isle is signed; until then, and only once
  turned on, from Windows' own notification list read-only (`src/win/toasts.rs`), which is not a documented
  way: a Windows that keeps the list differently shows "Isle can't read Windows' notification list here".
- The dark tray menu uses uxtheme's numbered calls, as other desktop programs do, only on the builds they were
  seen on (22000 to 26300); beyond those the menu is light until the range is checked again.
- The assistant cannot hold the keyboard as GNOME's does (its grab), so another window taken up closes it, as a
  click outside closes GNOME's; an answer that comes after that is an alert, and a click on it opens the
  assistant again.
- Settings that are GNOME's alone (GNOME's own top bar and dock, Super+V) are not there; Isle's top bar on
  Windows is drawn in its own strip (above).
