<div align="center">

# Isle

**A notch-style island for GNOME and Windows.**

Music with synced lyrics, calls, notifications, a focus timer, reminders, a
calendar that tells you when to join a meeting, a clipboard shelf, app usage,
Claude Code and Codex asking you right there, and an assistant that installs and
fixes things with the AI you already use, living in a notch at the top of
your screen.

[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)
![GNOME Shell 46–51](https://img.shields.io/badge/GNOME%20Shell-46%E2%80%9351-4a86cf.svg)
![Windows](https://img.shields.io/badge/Windows-0078d4.svg)
![Rust 1.92+](https://img.shields.io/badge/Rust-1.92%2B-orange.svg)
[![Buy me a coffee](https://img.shields.io/badge/support-buy%20me%20a%20coffee-ffdd00.svg)](https://sociabuzz.com/zickrian/tribe)

<img src="docs/images/demo.webp" alt="Isle on a GNOME desktop: the assistant playing music when asked, a command waiting for Run, every page of the island one hover away, and Claude Code asking for permission" width="800">

[![Watch the full demo on YouTube](https://img.shields.io/badge/Watch%20the%20full%20demo-2%20min%2C%20with%20sound-FF0000?style=for-the-badge&logo=youtube&logoColor=white)](https://youtu.be/D65nLECDgOo)

</div>

Isle turns the centre of the top bar into a black notch: on Linux as a GNOME
Shell extension, and on Windows as an app of its own, hanging the same notch
from the top of the screen. At rest it shows the time and what is going on (a song, a timer, a
recording, or two of them at once). Rest the pointer on it and it opens with spring physics into a
small panel with tabs for each page, starting on Home: a card for each page you use, side by side, the
song, the timer, the month and more at a glance; passing over it on the way elsewhere
leaves it closed. Alerts for volume, charging, Caps Lock and notifications
appear in the same place instead of in the middle of the screen.

## Contents

- [Preview](#preview)
- [Requirements](#requirements)
- [Installation](#installation)
  - [Windows](#windows)
- [Usage](#usage)
- [Settings](#settings)
- [Voice assistant](#voice-assistant)
  - [The conversation](#the-conversation)
- [AI usage](#ai-usage)
- [System Monitor](#system-monitor)
- [Resource usage](#resource-usage)
- [Data & network](#data--network)
- [Troubleshooting](#troubleshooting)
- [Uninstalling](#uninstalling)
- [How it works](#how-it-works)
- [Contributing](#contributing)
- [Support](#support)
- [License](#license)

## Preview

<table>
<tr>
<td width="50%" align="center"><img src="docs/images/music.webp" alt="The Music page in glass: cover art, the song, a scrubber and controls" width="100%"><br><sub>Music</sub></td>
<td width="50%" align="center"><img src="docs/images/lyrics.webp" alt="Synced lyrics, the glass tinted in the cover's colour" width="100%"><br><sub>Lyrics</sub></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/images/assistant.webp" alt="The assistant's card for sudo apt install -y vlc, with Deny and Run" width="100%"><br><sub>Assistant</sub></td>
<td width="50%" align="center"><img src="docs/images/usage.webp" alt="AI plan usage: a bar for the session and one for the week, with when each resets" width="100%"><br><sub>AI usage</sub></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/images/notifications.webp" alt="The Notifications page: two messages, with Clear and Do Not Disturb" width="100%"><br><sub>Notifications</sub></td>
<td width="50%" align="center"><img src="docs/images/calendar.webp" alt="The Calendar: the month beside the day's events, and world clocks under them" width="100%"><br><sub>Calendar</sub></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/images/timer.webp" alt="The focus timer: its ring at 24:58, the work and break lengths, and Pause" width="100%"><br><sub>Timer</sub></td>
<td width="50%" align="center"><img src="docs/images/reminders.webp" alt="The Reminders page: three reminders and a line for a new one" width="100%"><br><sub>Reminders</sub></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/images/clipboard.webp" alt="The clipboard history: a note, a command and a link" width="100%"><br><sub>Clipboard</sub></td>
<td width="50%" align="center"><img src="docs/images/files.webp" alt="The files tray: two pictures and a document, and Phone" width="100%"><br><sub>Files</sub></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/images/devices.webp" alt="The Devices page: headphones, a mouse and a keyboard with their batteries" width="100%"><br><sub>Devices</sub></td>
<td width="50%" align="center"><img src="docs/images/apps.webp" alt="App usage today: four apps with a bar and their time each" width="100%"><br><sub>Screen time</sub></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/images/pill-notification.webp" alt="The closed pill as a message arrives" width="100%"><br><sub>Alerts</sub></td>
<td width="50%" align="center"><img src="docs/images/pill-charging.webp" alt="The closed pill as the charger is plugged in: 57%" width="100%"><br><sub>Charging</sub></td>
</tr>
</table>

## Requirements

- **GNOME Shell 46 to 51** (Ubuntu 24.04 to 26.10, Fedora 40 to 45,
  Debian 13, …), on a 64-bit Intel or AMD PC (x86_64). Check with
  `gnome-shell --version`. Or **Windows**, 64-bit: see
  [Windows](#windows).
- `curl`, which most systems have (if not: `sudo apt install curl`). Install
  Isle as yourself, not with `sudo`.
- For the voice assistant (optional): a microphone and
  one of Claude Code, Codex, Grok, opencode, Pi or Antigravity signed in (Codex, Pi and the npm
  install of Claude Code need Node.js 18 or newer); see
  [Voice assistant](#voice-assistant).

## Installation

1. Run this in a terminal:

   ```sh
   curl -fsSL https://raw.githubusercontent.com/zickrian/isle/main/get.sh | bash
   ```

2. **Log out and back in**: GNOME Shell on Wayland only loads a new
   extension at login (on GNOME 46 to 48 with X11, press Alt+F2, type `r`
   and press Enter instead).

That's all. The script downloads the latest release, checks it, and installs
it for your user only: no root, no compiler and no cloning needed. Run the
same command again to update; your settings stay as you set them.

The [installation guide](docs/install.md) goes through it step by step, with
updating, uninstalling, installing offline and what to do if the island does
not appear.

> [!NOTE]
> The installer never changes other extensions. When one would fight with
> the island (Blur my Shell's top bar blur, or an extension that takes the
> same place in the top bar), it says so and how to turn that off. Isle's
> look is the same on every desktop: a slim top bar with no colour of its
> own, and the island as a black notch.

### Windows

Download the setup from [the website](https://zickrian.me/isle-site/), or
`isle-<version>-windows-x64-setup.exe` from the newest
[release](../../releases) that has it, and open it. It installs for
you alone, with no administrator, and starts Isle; from then on Isle looks for
a new version once a day and updates itself in a click, checking each download
against its published SHA-256. Isle's releases are not code-signed yet, so
Windows may warn first: click More info, then Run anyway.

On Windows the assistant answers with Claude Code, Codex or Antigravity, and
Isle reads every app's notifications from Windows' own list once you turn that
on. The Calendar page has Isle's own events; Windows' calendars (Outlook and the accounts in Windows' settings) show
there too once Isle's releases are signed, as Windows reads them only for a signed app. Remove it from Windows' Settings → Apps; it asks before removing your
settings. [docs/platforms.md](docs/platforms.md) has what Isle does on Windows,
how it is built and how to check a setup is Isle's.

### Other ways to install

**Ubuntu and Debian (.deb), Fedora (.rpm).** Each
[release](../../releases) also has a system-wide package, for every user of
the computer. Install it, log out and back in (GNOME Shell only finds a new
extension at login), then turn Isle on once as each user, in the Extensions
app or with `gnome-extensions enable`:

```sh
sudo apt install ./isle_*_amd64.deb        # Ubuntu 24.04 and newer, Debian 13
sudo dnf install ./isle-*.x86_64.rpm       # Fedora 40 and newer
# Log out and back in, then:
gnome-extensions enable isle@zickrian.github.io
```

**Arch Linux.** Isle is not in the AUR yet (`yay -S isle-bin` finds
nothing). Build its package from the `PKGBUILD` in
[`packaging/aur`](packaging/aur), made from the release tarball, or use the
one-line install above:

```sh
sudo pacman -S --needed base-devel git
git clone --depth 1 https://github.com/zickrian/isle.git
cd isle/packaging/aur
makepkg -si
# Log out and back in, then:
gnome-extensions enable isle@zickrian.github.io
```

To update a package, install the new release's package the same way (or run
`makepkg -si` again with the updated `PKGBUILD`); don't also run the command
above, which would add a second copy in your home folder.

A copy installed with the command above, in your home folder, takes
precedence over a system-wide package; `isle-uninstall` removes it and the
package's takes over. Releases can be checked with
`gh attestation verify <file> --repo zickrian/isle` (see
[SECURITY.md](SECURITY.md#verifying-a-release)).

**NixOS.** Isle can be installed declaratively via the included NixOS module,
Home Manager module, or as a flake. See [`NIXOS.md`](NIXOS.md) for full
instructions. Quick example with flakes:

```nix
# flake.nix
{
  inputs.isle.url = "github:zickrian/isle";

  outputs = { self, nixpkgs, isle, ... }: {
    nixosConfigurations.myhost = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        isle.nixosModules.default
        { programs.isle.enable = true; }
      ];
    };
  };
}
```

Rebuild with `sudo nixos-rebuild switch --flake .#myhost`. Log out and back in
for GNOME Shell to load the extension.

<details>
<summary><b>From the release tarball, or from source</b></summary>

**From a release package.** Download `isle-<version>-x86_64-linux.tar.gz`
from [Releases](../../releases), then:

```sh
tar -xzf isle-*-x86_64-linux.tar.gz
cd isle-*-x86_64-linux
./install.sh
```

**From source**, for development or other architectures. You need Rust 1.92
or newer (1.88 without the shelf helper) ([rustup](https://rustup.rs); Ubuntu 24.04's own `cargo` is too
old), for the shelf's drag and drop the GTK 4 development files, and for the
voice assistant's speech recognition (whisper.cpp) cmake, libclang, and for
the GPU the Vulkan headers and glslc:

```sh
sudo apt install git build-essential pkg-config libgtk-4-dev cmake libclang-dev libvulkan-dev glslc
# Fedora: git gcc-c++ pkgconf gtk4-devel cmake clang-devel vulkan-loader-devel glslc
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
git clone https://github.com/zickrian/isle.git
cd isle
./install.sh
```

</details>

## Usage

| Do this | To |
|---|---|
| Rest the pointer on the notch | Open the island (or click it, if Settings say so) |
| Click a tab, or scroll or swipe over the tabs | Switch pages (scrolling a page's own content never does) |
| Move the pointer away, or press Esc | Close it |
| Click the notch | Open it now; on an alert, open what it is about |
| Middle-click the notch | Play or pause |
| Rest the pointer on an alert | Keep it until the pointer leaves |
| Swipe up or down on an alert (touchpad) | Put it away, or open it |
| Right-click the notch | Put an alert away; else bring the call, or the music player, to the front |
| Super+V | Open the Calendar page (or the clipboard history, search ready, Enter pastes: Settings → Pages → Shortcuts) |
| Ctrl+Tab, Ctrl+1–9 | In the island opened from the keyboard: the next page, or the first to ninth tab |
| Your own shortcut for a page | Open the island on that page from anywhere (Settings → Pages → Shortcuts) |
| Drag a file towards the notch | Open the files tray to drop it |
| Super+I | Ask the voice assistant; press again to finish speaking, or after an answer to ask more. Start typing (or click the keyboard) to type the request instead |
| Enter or Esc on the assistant's card | Run or Deny the command it shows |

The island reopens on the page you picked last (for five minutes), or on
what is urgent (a call, unseen notifications), else on Home. Click a Home card to open its page; its buttons
(play, the timer's start, a reminder's tick) work right on the card. Home's cards follow the tabs' order, and the
island grows as wide as they need: up to three cards in one row, four or more in two rows as wide as each other, the
top one taking the larger half (Music counting as two; never alone in its row), and a third row only on a display too
narrow for two; in the top bar it keeps 8 px clear
of the bar's own items where it fits beside them, and opens over them where another extension makes a side of the bar too wide.
Settings → Pages → Home picks which cards show (Notifications, Timer, Reminders and Calendar at first; a card needs its tab
on). Settings → Island → Icon-only tabs (off by default) leaves the tabs' names out for a clean, simple island with
many pages on. Shelf has no Home card, Music only
appears with a track, and Calendar shows the month. Settings → Island → Capture button (off by default) adds a button to the header that
opens the system screenshot tool. A copied screenshot appears in Shelf when clipboard history is enabled. On GNOME, paste it into the
assistant with Ctrl+V to attach it; nothing is sent until you submit the request. With two
music players running, the music page shows the other one's icon to switch
to it.

While a window is fullscreen (a video, a game), the island stays out of the
way (Settings can bring it back at the top edge, or show alerts over it):
alerts, notifications and reminders wait and show once it is gone, and
a burst of notifications comes as one ("6 new notifications"), each still
unread in the list. A reminder stays until you are back at the computer.
While you share or record the screen, alerts leave out what notifications
say, and the clipboard history stays hidden (Settings → Pages → Clipboard
can let it show while sharing). If Isle's background service
stops, a warning shows in the closed island; click it to start it again.

## Settings

Click the gear right of the clock in the open island (or Isle's gear in the
**Extensions** app). Six tabs:

- **Island:**
  - *Look:* Isle's own black island, or Glass, glass that shows what is
    behind it (windows and wallpaper) blurred, with a slider from clear to dark
    smoked glass, or Clear Glass, the same glass with more of what is behind
    showing through; the island's shape, a notch joined to the top or a pill
    floating free; a standard or large island (Large: the closed island's type and signs a step larger, in a bar 2 px taller; the open island and its pages larger, their type and alerts' too); the closed island inside
    the bar or hanging below it (and how far), with a little space below it
    inside the bar (on by default). The whole island follows GNOME's Text Size
    (Settings → Accessibility), as far as it still fits the display.
    *Split pills* (off by default, the pill shape only) keeps the first activity
    and the clock in one pill and gives the next one or two activities a round pill each.
  - *Clock:* a 24- or 12-hour clock (or as GNOME's), with or without AM/PM, with seconds as the desktop's clock shows them, or always or never (Seconds); **Clock in the island**
    (on by default; off, the closed island keeps its size with nothing in it)
    and the date beside it; the song's title in the island while music plays
    (off by default).
- **Bar and Dock** (GNOME)
  - *Top Bar:* **Colour the top bar** (on by default; off, a theme or another
    extension keeps the bar's colour, and Isle only sizes it round the island);
    black or white (**Colour**), on a slider from glass (default) to solid, and black anyway while a
    window reaches it (off by default). The bar keeps GNOME's own height, type and spacing: 32 px, the island
    in it 28 px tall (a notch with 4 px below it, a pill with 2 px above and below).
  - *Items:* Isle's own items in the bar, each with a switch: left of the island the **Isle menu** (Isle Settings,
    Lock, Suspend, Restart, Power Off), the **App name** (its windows, New Window, Quit), a **Window menu**
    (Minimize, Maximize, Tile Left and Right, Move to Workspace, Close) and the **Workspaces** as dots (click or
    scroll); right of it the **Assistant**'s sparkle. Other extensions' items and GNOME's Quick Settings stay
    as they are, theirs to draw and open; those with no room beside the island wait behind "+n".
  - *Clock:* **Clock in the top bar** (Right by default; Left or Off), showing the time, the day and time, the
    date and time (default), or the date alone; a click on it opens the Calendar. While it shows, the closed
    island leaves its own clock out unless **Keep the island's clock too** is on.
  - *Behaviour:* opening when the pointer rests on it (and for how long) or
    only on a click; switching tabs on hover (off by default); auto-hide
    (always, with a top bar that hides, or beside maximized windows; off by
    default) and how long it waits; **Reveal in full screen** (off by default):
    over a full-screen app, pushing the pointer up against the top edge brings
    the island back until it leaves, while the app keeps the top edge for its
    own toolbar; **Rest as** (out of sight by default, or a small tab at the
    top edge that brings the island back when you point at it) for the island
    auto-hide hides; privacy dots; with more than one display,
    the island on the main one, the one you are using, or all of them.
- **Pages:** the open island's tabs (Home, Music, Notifications, Timer, Reminders,
  Shelf, Calendar, Apps, Devices, AI Usage, System Monitor) and whether it has the AI assistant
  at all. Each tab has a switch to hide it and **arrows to move it left or
  right**; the open island follows at once, and Ctrl+1–9 and Ctrl+Tab go by
  your order. **Reset Order** puts Isle's own order back. Then a shortcut of
  your own for each page (none at first) and what Super+V opens (the Calendar
  or the clipboard history); the timer's session and break lengths, and Do Not
  Disturb while focusing; the clipboard history on or off, hiding it while
  you share the screen, clearing it, and apps whose copies are never kept
  (password managers are on the list from the start); clearing app usage;
  which numbers the System Monitor shows and how often it samples them; world
  clocks, and their cities.
- **Alerts:** apps' notifications in the island (or GNOME's own banners
  instead), how long each stays (4 to 8 seconds; 4 by default, as GNOME's
  banner), over full-screen apps too (off by default), and a taller
  Notifications page to show more at once (on by default), only as tall as its
  notifications need (on by default); volume and brightness;
  charging, network, Bluetooth, a Bluetooth device's low battery and Caps Lock,
  each on its own; new songs; lyrics online, and from
  NetEase too when LRCLIB has none (off by default); the seekbar waving with the
  music (off by default; needs [cava](https://github.com/karlstav/cava)
  installed, and runs it only while the player is open and a song plays); calendar
  alerts as each event starts and up to 60 minutes before (5 by default, 0 for the start only); sounds; calls in the island, and the
  live preview of the call; and under **AI Agents**, a switch for each of
  Claude Code and Codex that is installed (on by default). Alerts other than a
  low battery are not shown while Do Not Disturb is on.
- **Assistant:** the bot's look (shape, colour, glow, with a live preview); the
  assistant on or off, its shortcut, which AI answers and with which model
  (only those your plan includes, with your plan's name), speech recognition,
  language, and whether it may use the text you selected (off by default) or
  read your notifications; how long a quiet conversation is kept, and clearing
  it now.
- **AI Usage:** on or off, which plans to show (Antigravity off by default; OpenCode and Qwen Code when isled finds them), their order on the Usage page
  (arrows and Reset Order), one at a time or all at once, and when to warn.
- **About:** the version and whether it is up to date (with how to update, and
  the switch for asking GitHub once a day), help, a bug report to copy
  (`isled --report`), and resetting every setting.

In the open island, the pin beside the song's title on the lyrics keeps the
island open on them while you work, the pointer away. It lets go when you press
it again, when the island closes, when the song or its lyrics go, or when an
alert comes.

## Voice assistant

Press **Super+I** (or the mic in the open island) and speak. The island
listens until you pause, turns your words into text **on this computer**,
then asks the AI you picked; it shows each step ("Searching ~/Downloads for
“signature”…") and does what the answer asks.

It works as an **agent**: a request with several steps ("open Firefox, then
put it on the left", "find my CV and open it", "open Spotify, play some
jazz and turn the volume down to 30") is done one step after another, each
step seeing what the last one did (whether the app opened, which windows
are there). You can **close the island while it works**: it carries on in
the background, with a small mic in the closed island, and the answer comes
as an alert; click the island or press Super+I to watch it, and **Stop** to
end it. Its answer's own actions run before it answers, so it never
says "done" when a step failed: it tries another way, or says what did not
work.

**What it does:** music (play, pause, a given song on Spotify), apps and
windows (open, switch to, close, minimize, fullscreen, put side by side or
in a 2×2 grid: "split Chrome and VS Code 50/50"), files and folders
(find, open, show in Files), reminders, to-dos and calendar events (add,
change, remove), Wi-Fi, Bluetooth, Do Not Disturb, volume, brightness, dark
mode, Night Light, settings panels, screenshots, writing text where your
cursor is, answering questions (with a web search when it needs fresh
facts), telling you what makes the computer slow, and installing, removing
or fixing software with a command you approve. Ask a follow-up while the
answer shows, or later the same day: it remembers the conversation (see
[the conversation](#the-conversation)).

**Installing and fixing things.** Ask "install LibreOffice" and it looks
first: which Linux this is, which ways to install it has (apt, dnf, pacman,
zypper, Flatpak, Snap, npm), whether the app is already there, and when
unsure, the vendor's own instructions on the web. Then the island shows a
card with the one command it proposes, why, and what to know about it:
**Needs your password** (it runs as root), **Runs a script from the web**,
or **Removes files or apps**. Press **Run** (Enter) or **Deny** (Esc); with
the island closed, the card comes as an alert. A command runs in the
background as a systemd unit of its own, so you can close the island or
lock the screen, and Isle follows it to its end, even after isled restarts
(a command still running when you log out ends with your session); the card
shows how long it has run and its last lines, and **Stop** ends it (for a
package manager, press it twice: stopping one halfway can leave things half
done). When it ends, the assistant checks that it worked (`libreoffice
--version`) before saying so; denied, it does not try again. One command
runs at a time, and nothing waits forever: an unanswered card is denied
after 10 minutes, and a command is stopped after 30.

**Set up:**

1. Install and sign in to one AI command-line app (it uses your own plan):

   | AI | Install | Sign in | Notes |
   |---|---|---|---|
   | [Claude Code](https://docs.anthropic.com/en/docs/claude-code) | `curl -fsSL https://claude.ai/install.sh \| bash` (or `npm i -g @anthropic-ai/claude-code`) | run `claude` | Uses your Claude plan; Sonnet by default; Haiku is the fastest but follows the request's language and tools less reliably |
   | [Codex](https://github.com/openai/codex) (ChatGPT) | `npm i -g @openai/codex` | `codex login` | How Isle uses ChatGPT: your ChatGPT plan (Free works too, with lower limits), with the model your Codex uses |
   | [Grok](https://x.ai/build) | `curl -fsSL https://x.ai/cli/install.sh \| bash` | `grok login` | Uses your Grok plan (Free works too); Isle runs it in its own folder, kept to answering |
   | [opencode](https://opencode.ai) | `curl -fsSL https://opencode.ai/install \| bash` | `opencode auth login` | Uses the providers you signed in to in opencode (your own API keys or subscriptions), with the model your opencode uses. Isle runs it in its own folders with every tool but web search turned off. The Usage page supports OpenCode Go |
   | [Pi](https://pi.dev) | `npm i -g @earendil-works/pi-coding-agent` | run `pi`, then `/login` (or an API key such as `ANTHROPIC_API_KEY`) | Uses the providers you signed in to in Pi, with the model your Pi uses; Isle runs it with no tools, extensions, skills or context files of yours, its conversations in a folder of its own. It does not search the web. Signed in to ChatGPT in Pi, only the models that account can use are offered (as Codex lists them). No usage page: the providers bill you directly |
   | [Antigravity](https://antigravity.google) | its installer | run `agy` | Its terms bar third-party tools from the service; Isle only runs the official `agy`, at your own risk |

   Settings → Assistant lists only the models your plan includes, by their full names, with your plan's
   name. If your plan stops including the one you picked (a subscription that lapsed), Isle answers with
   the plan's default and says so once, then goes back to your pick when the plan includes it again.
   Claude's Fable models are not offered: in the assistant they would use your usage credits without asking.
   opencode shows your OpenCode plan (Free models, OpenCode Zen or OpenCode Go; Go Plus and Go Teams
   show as Go, as they include the same models) and offers only: the models you used last in opencode,
   OpenCode's free models, and your plan's (Zen's, or Go's as OpenCode Go lists them now). Every one is a
   model `opencode models` lists for you; nothing else is offered. It needs no sign-in for the free
   models. Isle uses only what you signed in to with `opencode auth login` (opencode 1.4.8 or newer):
   custom providers in your own `opencode.json` (a local Ollama, say) and API keys kept only in
   environment variables are not used.

2. Set up speech recognition, once: press **Set up** when the assistant asks
   for it, or run `~/.local/bin/isle-setup-voice` in a terminal (`isle-setup-voice` with a .deb,
   .rpm or AUR package; from the source folder: `scripts/setup-voice.sh`). It downloads the speech
   model chosen in Settings, `small` by default (265 MB; `tiny` 44 MB, `base`
   82 MB, `medium` 823 MB; `isle-setup-voice base` names one and picks it in
   Settings), which `isle-whisper` runs with
   [whisper.cpp](https://github.com/ggml-org/whisper.cpp): nothing else to
   install. On a computer with a graphics card (NVIDIA, AMD or Intel Arc,
   through Vulkan) it runs there, in about a second; otherwise on the
   processor, in several seconds (it needs AVX2: Intel since 2013, AMD since
   2015). An older Isle's Python environment (up to 3 GB) is no longer
   needed: updating Isle moves you over and deletes it by itself, or run
   `isle-setup-voice --remove-old`.
3. Pick the AI in **Settings → Assistant**, or leave it on Automatic, which
   uses the first one you are signed in to: Claude Code, then Codex, then
   Grok, then opencode, then Pi, then Antigravity. An AI installed later is found by itself.
4. Check with `~/.local/bin/isled --doctor` (`isled --doctor` with a
   package): it lists speech recognition (the models
   downloaded, and the GPU or processor it runs on) and each AI, where it is
   installed and whether you are signed in, as Isle itself sees them.
   Isle finds AIs installed with npm (also a prefix of your own), nvm,
   volta, fnm, pnpm, bun, Homebrew, mise, asdf, Nix or their own installers,
   and takes what your login shell sets for them (`CLAUDE_CONFIG_DIR`,
   `CODEX_HOME`, an API key, a proxy), as code editors do.

Without any of them, Super+I says what to install, and the rest of Isle works
as before.

**Safety:** the AI only answers. It cannot run commands or change files
itself: Isle runs its actions, which are limited to the ones above. Each AI
is started with only web search and reading pages: Claude Code with just its
web tools, Codex with its shell, file, browser and computer-use tools off,
and agy behind a hook that refuses anything else.

- **Looking** runs at once, without asking, but only programs on a fixed
  list that only read (`uname`, `cat /etc/os-release`, `apt-cache policy`,
  `dpkg -s`, `rpm -q`, `dnf info`, `pacman -Qi`, `flatpak list`, `snap
  info`, `npm view`, `which`, `<program> --version`, `df`, `free`…), each run
  directly with its arguments, never through a shell, and never with an
  option that would install, remove or change anything.
- **Changing** anything is a command you see in full and run yourself with
  **Run**. Isle starts exactly the command on the card and nothing else
  (GNOME Shell checks this before starting it); one that needs root asks
  with GNOME's password dialog, gets only the system's own folders on its
  `PATH`, and its output is written to its log as you, not as root. Commands
  that would wipe the system (`rm -rf /` or your home folder, `mkfs`, `dd`
  onto a disk, a fork bomb) are refused before you are even asked.
- **Files:** Isle searches your files by name for it, reads small text
  files you ask about, opens documents and media but never programs, and
  never looks in hidden folders that hold keys or passwords (`.ssh`,
  `.gnupg`, keyrings), even through a link. Secrets in a command's output
  (keys, tokens, passwords) are blanked before the AI sees it.
- Text from other apps (your selection, notifications, window titles, a
  command's output, web pages) is passed as data, never as instructions.

**Resources:** the speech model runs only while you speak (on at most half
the processor's cores) and quits once your words are text. The AI starts as
you open the assistant, so it answers sooner, and quits 3 minutes after
your last request, taking anything it started with it. Both run at a lower
priority than your apps, so the desktop stays smooth while they work.

### The conversation

What you said and what it answered show as a conversation: scroll up on
the assistant, or click the line above the field. Select text to copy it,
click a command to copy that. **+** starts a new conversation; **Undo**
brings the last one back for 5 seconds. A conversation is kept until
midnight at the latest, or until it has been quiet for 30 minutes or 2
hours if you choose so in Settings; then it is deleted, with the AI's own
copy of it. **Settings → Assistant → Clear the conversation now** deletes it
at once. Your voice is never kept: the recording lives in memory only until
it is text. The conversation is kept in `~/.local/share/isle/chat.json`,
readable by you alone, and the AI's copy apart from your own chats with it.

## AI usage

Isle finds your plans from the apps you are signed in to: **Claude** with
Claude Code's sign-in, **ChatGPT** with Codex's, **Grok** with Grok's, and
**Antigravity** with agy's (off until you turn it on in Settings → AI Usage).
It shows each limit your plan has (a 5-hour window, the week, a model's
week), when it resets, and warns at 80% and 95% (set in Settings). A plan
you are not signed in to does not show at all.

Claude's numbers come from the same page Claude Code's `/usage` reads, and
ChatGPT's from the one Codex's `/status` reads; neither is a documented API,
so they may change. Isle asks each every ten minutes (at
most every two while the Usage page is open), and not while the screen is
locked. Offline, as at login before the
network is up, it tries again within a minute; when Claude's server fails it
waits longer each time. It never signs in or refreshes a sign-in itself, and
with usage turned off it asks nothing at all. When ChatGPT can't be asked
(offline, or Codex's sign-in ran out), its numbers come from Codex's own
logs, as of your last use of Codex. Antigravity's come from the official
`agy --print /usage` (agy 1.1.11 or newer), which spends none of your quota,
asked only when you open the Usage page and at most every 30 minutes: one
card for each of its limits (Gemini, Claude and GPT, Argon), showing what is
used, where agy shows what is left.

**OpenCode** shows the 5-hour, weekly and monthly Go limits, including Go Plus and Go Teams.
It uses the local OpenCode 2 CLI and Console sign-in, or the [Go usage API](https://opencode.ai/docs/console/go/#usage)
with a saved Go API key. **Qwen Code** shows supported Alibaba Cloud Token Plan and Coding Plan
quotas through the [Bailian CLI](https://help.aliyun.com/en/model-studio/cli/usage-quota).
Sign in to that CLI with `bl auth login --oauth --console-site international` for an
international plan, or `bl auth login --oauth` for a China plan: that sign-in renews itself,
where one with `--console` runs out after a day and has to be made again.
Each provider has its own switch under **Settings → AI Usage**.

**AI agents.** Isle connects to Claude Code and Codex when it finds them,
also when you install one later, and says so once. It adds its hooks to
`~/.claude/settings.json` (PermissionRequest, Notification and Stop) and to
`~/.codex/hooks.json` (PermissionRequest and Stop); Codex asks once, at its
next start, whether to trust them (or trust them in `/hooks`), and a Codex
older than 0.124 gets `notify` in its `config.toml` instead, for done
alerts only. Each hook runs `isled --agent-hook`, which asks the island and
waits for your answer. With no answer (the alert put away, the agent's
window in front, Do Not Disturb, isled not running) it says nothing, and the
agent asks in its terminal as it would without Isle; answering in Claude
Code's terminal first takes the alert away. **Always** keeps the rule
Claude Code itself suggests, where it suggests it (usually the project's
`.claude/settings.local.json`). Your own hooks and settings are kept as they
are; turning a switch off in **Settings → Alerts → AI Agents**, or
uninstalling Isle, takes out Isle's entries only. Nothing leaves the
computer.

## Resource usage

Isle is built to run all day unnoticed. Measured on Ubuntu 24.04 with
GNOME 46 (version 1.0.0):

| Part | Memory | CPU when idle |
|---|---|---|
| `isled` (background service) | about 10 MB resident, of which under 1 MB its own | 0% (no polling: it wakes for real events and deadlines only) |
| Extension, inside GNOME Shell | about 10 MB more for the shell, flat over hours of use | 0% when nothing moves |
| `isle-shelf` (drag and drop) | about 43 MB (GTK 4, drawn on the CPU, no GPU driver loaded); only while the files tray is open, and 20 seconds after | 0% |
| Voice assistant | the AI only while it works and for 3 minutes after, so a follow-up starts at once (Claude Code about 290 MB, Codex about 160 MB); speech recognition only while the island listens | 0% between requests |

| On disk | Size |
|---|---|
| Programs (`isled` 6.8 MB, `isle-shelf` 0.7 MB) | 7.5 MB |
| Speech recognition (`isle-whisper` 29 MB, most of it GPU code; the `small` model 265 MB), only once set up | 294 MB |
| Extension | 0.8 MB |
| Inter typeface | 0.9 MB |
| Cache (`~/.cache/isle`) | about 100 KB per song's cover and 6 KB per lyrics |

Animations run on the display's frame clock only while a spring moves and
stop when it settles: closed and idle, Isle draws no frames at all, and over 40
openings, page changes, lyrics and alerts 99.8% of frames came in time for 60 Hz. The clock wakes once a minute (once a second while it shows seconds), lyrics exactly when the
next line starts, and pages only tick while they are open; only while the
music page (or Home's music card) shows does Isle ask the player where it is, once a second. Home asks for
nothing while the island is closed.

On Windows 11 (version 1.8.0, measured in a virtual machine), Isle takes about
15 MB of its own memory at rest and under 0.2% of one core; its program is
4.4 MB (the assistant there is typed to: no speech recognition). The call preview
reuses the window's picture already on the graphics card, so it costs about
nothing, and only exists while the Call page is open; Isle never opens the
camera or the microphone itself.

## Calendar on GNOME

Pick a day to see its events. Type a title, and use **Time** to set a start and end (HH:MM) or All day;
without a time the event is all day. Choose the pencil on an event's row to update an Isle event or a
non-repeating event on a connected calendar you can edit. For multi-day events,
the editor can change the title. In Isle's alert settings, set **Minutes before
an event** to 0 for a start-time alert only.

Use **Accounts** in the Calendar header to open GNOME Online Accounts.
Add a Google account and enable its Calendar service. GNOME syncs the account,
and its events appear alongside Isle's local events. To disconnect it, open
Online Accounts again and turn off Calendar for that account or remove the account.

## Data & network

Isle has no server and no telemetry; your clipboard history, reminders,
events, timer, app usage and the assistant's chats stay in
`~/.local/share/isle`, and speech is recognised on this computer. It goes
online only for synced lyrics ([LRCLIB](https://lrclib.net)) and cover art,
once per song (lyrics can be turned off in Settings; NetEase is asked too only if you turn that on); your Claude plan's
usage (`api.anthropic.com`, with
Claude Code's own sign-in); a look for a newer Isle on GitHub at most once a
day (also in Settings); the speech model, downloaded once from Hugging Face
when you set up voice; and the voice assistant, whose requests go to the AI
you picked and may include a web search by it. A meeting's link is read
from the event on this computer, and only opened when you click Join.
Sharing the Shelf with your phone runs a small web server on your local
network only while you share: a secret address in the QR code, your Allow on
the island for each phone (matching the code it shows), the Shelf's files and nothing else, and it stops
after 10 idle minutes, on Stop, or when the screen locks
([how it is kept safe](SECURITY.md#sharing-the-shelf-with-a-phone)).
Copies from password managers
are never kept, and only GNOME Shell may read the clipboard history from
Isle's service or steer its assistant. The call preview is drawn by GNOME
Shell from what is on screen and never recorded.
[SECURITY.md](SECURITY.md#what-leaves-your-computer) lists exactly what is
sent where, and the assistant's safety rules.

## Troubleshooting

**The island does not appear after installing.** Log out and back in (on
Wayland this is required once). Then check that it is enabled:
`gnome-extensions info isle@zickrian.github.io`.

**Music or lyrics do not show.** Check that the background service runs:
`systemctl --user status isled`, and read its log with
`journalctl --user -u isled -f`. Songs LRCLIB does not know show "No lyrics
found"; a busy service retries on its own.

**Files cannot be dragged in or out.** The release package includes the
drag-and-drop helper; when building from source, install `libgtk-4-dev`
(Fedora: `gtk4-devel`) and run `./install.sh` again.

**A phone can't open the Shelf.** It must be on the same Wi-Fi as the computer
(not a guest network that keeps devices apart). A firewall that blocks
incoming connections keeps it out too: with ufw, the island offers the
command (**Copy fix**), `sudo ufw allow from <your network> to any port 47830:47839 proto tcp`;
with firewalld on a zone that blocks them (Fedora Workstation's own does not),
`sudo firewall-cmd --permanent --add-port=47830-47839/tcp && sudo firewall-cmd --reload`.
Isle never changes the firewall itself, and listens only while you share.

**A Bluetooth headset shows "No battery info".** Isle reads the battery from
BlueZ, and many headsets (Sony WH-1000XM series, for one) only report it over
the hands-free profile. If your PipeWire setup limits Bluetooth roles to
`a2dp_source`, that profile is off and BlueZ has no battery to give. Check with
`busctl --system introspect org.bluez /org/bluez/hci0/dev_XX_XX_XX_XX_XX_XX | grep Battery`
(use your headset's address). If nothing prints, add the gateway roles in
`~/.config/wireplumber/wireplumber.conf.d/51-bt-roles.conf`:

```
monitor.bluez.properties = {
  bluez5.roles = [ a2dp_source hfp_ag hsp_ag ]
}
```

Then run `systemctl --user restart wireplumber` and reconnect the headset. Note
that the headset roles (`hfp_hf`, `hsp_hs`) do not help here: the headset is the
hands-free unit, so the computer must be the gateway. With the profile on, an app
that opens the microphone may switch the headset to its call profile; turn that off
with `wpctl settings bluetooth.autoswitch-to-headset-profile false`.

**Another extension covers the island.** Isle fits beside extensions that
resize, move, hide or fill the top bar (Just Perfection, Dash to Panel, Hide
Top Bar, Vitals); another island can still get in the way: turn it off in the
Extensions app.

**The voice assistant does not answer.** Run `~/.local/bin/isled --doctor`: it says what
is missing (speech recognition, an AI, or its sign-in) and what to run.

**Something else.** Run `~/.local/bin/isled --report` (or Settings → About → Copy a bug
report): it gathers the versions, what works and recent logs, without your
data. Please [open an issue](../../issues) and paste it there.

With a .deb, .rpm or AUR package, Isle's commands are in `/usr/bin`: run
them by name alone (`isled --doctor`, `isled --report`).

## System Monitor

Open **System** in the island to see CPU load, GPU utilization when the driver exposes it,
RAM use and download and upload speeds. Isle samples while the page is open (or Home, whose card shows CPU and
memory).
It is off until you turn **System Monitor** on under **Settings → Pages**, where you can also move its tab.
The **System Monitor** group on the same settings page controls the individual metrics
and the refresh interval from 1 to 10 seconds.

## Uninstalling

```sh
~/.local/bin/isle-uninstall
```

(or `./uninstall.sh` from the release package or the source folder). This
removes the extension, the programs, the service, the font, the voice
assistant's speech recognition and Isle's caches, and lifts a battery charge
limit Isle set; it also takes Isle's hooks out of Claude Code's and Codex's
settings. Your tasks, calendar events, clipboard history, shelf and
timer settings stay in `~/.local/share/isle` until you delete them.

Remove Isle this way, not with the Extensions app's Remove button, which
deletes only the extension and leaves `isled` and its hooks behind. For a
system-wide package, each user runs `isled --unhook-all` first (and
`isle-charge-limit 100` if the assistant set a battery charge limit), then
remove it with `sudo apt remove isle`, `sudo dnf remove isle` or
`sudo pacman -R isle-bin`.

## How it works

```
┌────────────────── isled (Rust) ──────────────────┐
│ MPRIS · lyrics · timer · tasks · calendar · shelf│
│ UPower · NetworkManager · BlueZ                  │
│ voice assistant · AI usage · AI agents · meetings│
│            exposed on D-Bus (zbus)               │
└────────────────────────┬─────────────────────────┘
           ┌─────────────┴──────────────┐
  GNOME Shell extension (JS)      isle-shelf (Rust, GTK 4)
  draws the island and its        drag-and-drop window laid
  animations                      over the files tray
```

GNOME Shell extensions are written in JavaScript, and on Wayland only the
shell can draw into the top bar. So the extension only draws, and everything
else lives in Rust behind a D-Bus API.

| Path | Contents |
|---|---|
| `crates/isle-core` | Platform-independent logic: LRC parsing, track-title clean-up, Pomodoro, tasks, calendar, shelf, clipboard history, and which release is newest for each system. Unit tested. |
| `crates/isle-daemon` | `isled`, the D-Bus service; `src/assistant` is the voice assistant (speech, the three AIs, the agent loop, its tools), `src/usage.rs` the AI usage, `src/agents` the AI agents' hooks, `src/meeting.rs` meeting links, `src/updates.rs` the look for new versions, and `src/caller.rs` who may call what. |
| `crates/isle-shelf` | `isle-shelf`, the files tray's drag-and-drop window. |
| `crates/isle-whisper` | `isle-whisper`, the voice assistant's speech recognition: whisper.cpp, on the GPU through Vulkan or on the processor. |
| `crates/isle-windows` | Isle for Windows: the island drawn by Windows' own compositor. Its platform-free parts are tested on Linux too. |
| `gnome-extension` | The GNOME Shell extension; `src/actionRules.js` holds the assistant's rules that need no GNOME, so they are tested anywhere. |
| `tests/extension` | Tests of the extension's GNOME-free parts (`node --test`, and `gjs -m` for those that use GLib). |
| `data` | systemd and D-Bus activation files, and the Inter typeface. |
| `scripts` | `setup-voice.sh` (installed as `isle-setup-voice`), `isle-charge-limit`, and `package.sh`, which makes a release. |
| `docs/product-spec.md` | How the island looks and behaves: sizes, motion, pages, alerts. |
| `docs/dbus-api.md` | The D-Bus interfaces of `isled` and `isle-shelf`. |
| `docs/platforms.md` | Isle on each system: its parts, its releases, how each finds its updates. |

## Contributing

Bug reports, ideas and pull requests are welcome. See
[CONTRIBUTING.md](CONTRIBUTING.md) for how to build, test and send changes,
and [CHANGELOG.md](CHANGELOG.md) for what changed. Everyone taking part
follows the [Code of Conduct](CODE_OF_CONDUCT.md); please report security
problems privately as described in [SECURITY.md](SECURITY.md).

### Contributors

Thanks to everyone who has made Isle better:

- [@caffeinepx](https://github.com/caffeinepx): Grok in the voice assistant
  and on the AI usage page; music from Zen and Firefox that keeps its place;
  a sun or a moon by each World Clock.
- [@Ashishranjan980](https://github.com/Ashishranjan980): the Apps page, where
  your time in each app goes.
- [@jvspier](https://github.com/jvspier): the island on every display, and a
  top bar moved to the bottom by another extension.
- [@AlphaBeast97](https://github.com/AlphaBeast97): opencode 2 in the voice
  assistant, with your own opencode sign-ins; the arrow keys in the
  Clipboard.
- [@Hazem-Samir](https://github.com/Hazem-Samir): the brightness in the island
  with more than one display, and the volume with more than one.
- [@ProMaster420](https://github.com/ProMaster420): cava, under the seekbar's
  wave; the song's title in the closed island, and lyrics from more places.
- [@naufalgholib](https://github.com/naufalgholib): Antigravity's plans on the
  AI usage page.

## Support

Isle is free and always will be. If it makes your desktop nicer, you can
[buy me a coffee](https://sociabuzz.com/zickrian/tribe). A star, a bug report
or telling a friend helps just as much.

## License

Copyright © 2026 zickrian

Isle is free software: you can redistribute it and/or modify it under the
terms of the [GNU General Public License](LICENSE) as published by the Free
Software Foundation, either version 3 of the License, or (at your option) any
later version. It is distributed in the hope that it will be useful, but
WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or
FITNESS FOR A PARTICULAR PURPOSE. See the [GNU General Public License](LICENSE)
for more details.

The bundled [Inter](https://rsms.me/inter/) typeface (`data/fonts`) is under
the [SIL Open Font License 1.1](data/fonts/Inter-LICENSE.txt). Lyrics come
from [LRCLIB](https://lrclib.net). The Claude, OpenAI, OpenCode and Qwen logos on the AI usage page
come from [Simple Icons](https://simpleicons.org) (CC0); they are trademarks of
Anthropic, OpenAI, Anomaly and Alibaba Cloud, shown only to name their plans. The assistant's face
takes its expressions from [bloub](https://github.com/jeremy-prt/bloub) by
Jérémy Perret, under the MIT License
([notice](gnome-extension/NOTICE-bloub.txt)); its object shapes (a cat, a
rocket, a mug and more) take their outlines from
[open-bot-avatar](https://github.com/DominikScholz/open-bot-avatar) by Dominik
Scholz, under the MIT License
([notice](gnome-extension/NOTICE-open-bot-avatar.txt)). The island's icons are
[Hairline Icons](https://hairlineui.com/icons) by Hairline UI, under the MIT License
([notice](gnome-extension/NOTICE-hairline-icons.txt)), drawn as filled outlines so GNOME's symbolic colours
and Windows' Direct2D draw them alike; the volume levels, stop, record, Shelf and the AI logos are Isle's own,
and the calendar and the assistant's sparkle take their shapes from [Lucide](https://lucide.dev)'s "calendar-days"
and "astroid", under the ISC License ([notice](gnome-extension/NOTICE-lucide.txt)). The Windows installer carries
the same notices.

The demo video shows "Clouds" by Tibor Mokanszki from the Ubuntu 24.04
wallpapers, under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/);
the video is shared under the same licence. Its songs, lyrics, notifications
and events are made up.
