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

<img src="docs/images/demo.webp" alt="Isle on a GNOME desktop: the assistant playing music when asked, a command waiting for Run, Home and the other pages one hover away, and Claude Code asking for permission" width="800">

[![Watch the full demo on YouTube](https://img.shields.io/badge/Watch%20the%20full%20demo-2%20min%2C%20with%20sound-FF0000?style=for-the-badge&logo=youtube&logoColor=white)](https://youtu.be/D65nLECDgOo)

</div>

Isle turns the middle of the top of your screen into a small black notch. It is a GNOME Shell extension on Linux and an
app of its own on Windows. Closed, it shows the time and what is going on: a song, a timer, a call. Rest the pointer on
it and it opens into a panel with a tab for each page. Volume, charging, notifications and other alerts show there too,
instead of in the middle of the screen.

[Preview](#preview) · [Features](#features) · [Requirements](#requirements) · [Installation](#installation) ·
[First steps](#first-steps) · [Settings](#settings) · [Voice assistant](#voice-assistant) · [AI usage](#ai-usage) ·
[Privacy & network](#privacy--network) · [Resource usage](#resource-usage) · [Troubleshooting](#troubleshooting) ·
[Uninstalling](#uninstalling) · [How it works](#how-it-works) · [Contributing](#contributing) · [License](#license)

## Preview

Isle on GNOME in its Crystal look; it starts out black (Settings → Island → Theme).

<table>
<tr>
<td width="50%" align="center"><img src="docs/images/home.webp" alt="The Home page: cards for the song playing, notifications, the focus timer, reminders, the month, and CPU, GPU, memory and disk" width="100%"><br><sub>Home</sub></td>
<td width="50%" align="center"><img src="docs/images/system.webp" alt="The System page: CPU, memory, GPU and network, each a card with its reading and a graph of the last minute" width="100%"><br><sub>System</sub></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/images/music.webp" alt="The Music page: cover art, the song, a scrubber and controls, the wallpaper bent along the glass edge" width="100%"><br><sub>Music</sub></td>
<td width="50%" align="center"><img src="docs/images/lyrics.webp" alt="Synced lyrics beside the song, the line being sung brightest, the glass tinted in the cover's colour" width="100%"><br><sub>Lyrics</sub></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/images/assistant.webp" alt="The assistant's card for sudo apt install -y vlc: what it is, that it needs your password, Deny and Run" width="100%"><br><sub>Assistant</sub></td>
<td width="50%" align="center"><img src="docs/images/usage.webp" alt="AI plan usage: a bar for the last 5 hours and one for the week, with when each resets" width="100%"><br><sub>AI usage</sub></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/images/notifications.webp" alt="The Notifications page: two messages and a finished download, with Do Not Disturb and Clear" width="100%"><br><sub>Notifications</sub></td>
<td width="50%" align="center"><img src="docs/images/calendar.webp" alt="The Calendar: the month beside the day's two events, a line at the time now, and world clocks under them" width="100%"><br><sub>Calendar</sub></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/images/timer.webp" alt="The focus timer: the time left in its ring, round 1 of 4, with Reset, Pause and More" width="100%"><br><sub>Timer</sub></td>
<td width="50%" align="center"><img src="docs/images/reminders.webp" alt="The Reminders page: three reminders and a line for a new one" width="100%"><br><sub>Reminders</sub></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/images/clipboard.webp" alt="The clipboard history: a picture, a message, a link and a command, each with the app it came from" width="100%"><br><sub>Clipboard</sub></td>
<td width="50%" align="center"><img src="docs/images/files.webp" alt="The files tray: a document and two pictures, and Phone" width="100%"><br><sub>Files</sub></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/images/devices.webp" alt="The Devices page: headphones, a mouse and a keyboard with their batteries" width="100%"><br><sub>Devices</sub></td>
<td width="50%" align="center"><img src="docs/images/apps.webp" alt="App usage today: four apps with a bar and their time each" width="100%"><br><sub>Screen time</sub></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/images/pill-notification.webp" alt="The closed island as a message arrives" width="100%"><br><sub>Alerts</sub></td>
<td width="50%" align="center"><img src="docs/images/pill-charging.webp" alt="The closed island as the charger is plugged in: 57%" width="100%"><br><sub>Charging</sub></td>
</tr>
</table>

## Features

- **Music:** the cover, controls and synced lyrics. The bars and the seekbar can move with the music.
- **Timer, reminders and calendar:** focus sessions and breaks, to-dos, events, world clocks, and Join for a meeting.
- **Eye breaks:** a reminder to look away from the screen, once you let go of the keyboard and mouse. On GNOME; off until you turn it on.
- **Shelf:** clipboard history, a tray to drop files on, and sharing with your phone.
- **Notifications and calls:** urgent ones first; a call's length, mute and live preview.
- **Alerts:** volume, brightness, charging, network, Bluetooth, Caps Lock and new songs, each with its own switch. On
  GNOME, volume and brightness show on the lock screen too.
- **AI:** an [assistant](docs/assistant.md) that does what you ask, [how much of your plans is left](docs/ai-usage.md),
  and Claude Code's and Codex's questions answered on the island.
- **Optional pages:** time in each app, Bluetooth batteries, and CPU, GPU, memory and network.
- **Your look:** a notch or a floating pill, black or glass, on one display or all, opening as fast as you like.
- **Optional on GNOME:** items and a clock in the top bar, a black or white bar, a dock, a blurred overview, Hide the
  top bar, and a look that follows Blur My Shell.

| | GNOME | Windows |
|---|---|---|
| Looks | Black, Glass, Clear Glass, Crystal | Black, Glass |
| Size | Standard or Large, and GNOME's Text Size | Follows Windows' display scale |
| Top bar | GNOME's own, see-through; Isle's menu, app name, window menu, workspaces and clock can be added | Isle's own: the app in front, microphone, volume, network, battery and date. A click on one opens a card to change it |
| Dock | Isle's dock, off at first | The taskbar stays as it is |
| Assistant | Spoken or typed to; Claude Code, Codex, Grok, opencode, Pi or Antigravity | Typed to; Claude Code, Codex or Antigravity |
| AI usage | Claude, ChatGPT, Grok, Antigravity, OpenCode Go, Qwen Code | Claude, ChatGPT, Antigravity |
| System Monitor | CPU, GPU, memory, network | CPU, GPU, memory, disk, network |
| Notifications | In place of GNOME's banners | Once turned on, beside Windows' own banners |
| Volume and brightness | In place of GNOME's | Beside Windows' own, which no app can hide |
| Calendar | Isle's events and GNOME Online Accounts | Isle's own events; Windows' calendars once releases are signed |

## Requirements

- **GNOME Shell 46 to 51** (Ubuntu 24.04 to 26.10, Fedora 40 to 45, Debian 13, …) on a 64-bit Intel or AMD PC. Check
  with `gnome-shell --version`.
- Or **Windows 10** (version 2004 or newer) or **Windows 11**, 64-bit.
- For the voice assistant, which is optional: a microphone (GNOME) and one of the AIs above, signed in.

## Installation

### GNOME

1. Run this in a terminal, as yourself and not with `sudo` (it needs `curl`):

   ```sh
   curl -fsSL https://raw.githubusercontent.com/zickrian/isle/main/get.sh | bash
   ```

2. **Log out and back in.** GNOME Shell on Wayland only loads a new extension at login. On GNOME 46 to 48 with X11,
   press Alt+F2, type `r` and press Enter instead.

The script downloads the latest release, checks it, and installs it for your user only: no root, no compiler. Run it
again to update, or click **Update** in Settings → About; your settings stay. The
[installation guide](docs/install.md) goes through it step by step.

> [!NOTE]
> The installer never changes other extensions. When one would fight with the island (Blur My Shell's top bar blur, or
> an extension that takes the same place in the top bar), it says so and how to turn that off.

### Windows

Download the setup from [the website](https://getisle.tech/), or `isle-<version>-windows-x64-setup.exe` from
the newest [release](../../releases) that has it, and open it. It installs for you alone, with no administrator, and
starts Isle. From then on Isle looks for a new version once a day and updates itself in a click, checking each download
against its published SHA-256.

Isle's releases are not code-signed yet, so Windows may warn first: click **More info**, then **Run anyway**.
[docs/platforms.md](docs/platforms.md) has how to check a setup is Isle's, and what Isle does on Windows.

### Other ways to install on Linux

<details>
<summary><b>Packages: Ubuntu, Debian, Fedora, Arch, NixOS</b></summary>

Each [release](../../releases) has a `.deb` and an `.rpm`, for every user of the computer. Isle is not in the AUR yet
(`yay -S isle-bin` finds nothing); on Arch, build the package from [`packaging/aur`](packaging/aur).

```sh
sudo apt install ./isle_*_amd64.deb        # Ubuntu 24.04 and newer, Debian 13
sudo dnf install ./isle-*.x86_64.rpm       # Fedora 40 and newer

# Arch:
sudo pacman -S --needed base-devel git
git clone --depth 1 https://github.com/zickrian/isle.git
cd isle/packaging/aur && makepkg -si

# Log out and back in, then, once as each user:
gnome-extensions enable isle@zickrian.github.io
```

To update, install the new release's package the same way (on Arch, `git pull` and `makepkg -si`). Don't also run the
one-line install: its copy in your home folder takes precedence over the package, until `isle-uninstall` removes it.

**NixOS:** the repository is a flake with a package, a NixOS module and a Home Manager module. Add
`github:zickrian/isle` as an input, `isle.nixosModules.default` to your modules, and set `programs.isle.enable = true`.
[NIXOS.md](NIXOS.md) has full examples.

Check any download with `gh attestation verify <file> --repo zickrian/isle`
(see [SECURITY.md](SECURITY.md#verifying-a-release)).

</details>

<details>
<summary><b>From the release tarball, or from source</b></summary>

Download `isle-<version>-x86_64-linux.tar.gz` from [Releases](../../releases), then:

```sh
tar -xzf isle-*-x86_64-linux.tar.gz
cd isle-*-x86_64-linux
./install.sh
```

From source you need [Rust](https://rustup.rs) 1.92 or newer (1.88 without the shelf helper; Ubuntu 24.04's own `cargo`
is too old), GTK 4 for the Shelf's drag and drop, and for speech recognition cmake, libclang and, to run on the graphics
card, the Vulkan headers and glslc:

```sh
sudo apt install git build-essential pkg-config libgtk-4-dev cmake libclang-dev libvulkan-dev glslc
# Fedora: git gcc-c++ pkgconf gtk4-devel cmake clang-devel vulkan-loader-devel glslc
git clone https://github.com/zickrian/isle.git
cd isle
./install.sh
```

</details>

## First steps

On GNOME, a fresh Isle is a black notch on a see-through top bar, and the rest of the desktop is as it was. On Windows
it is the notch with Isle's top bar beside it; Settings → Top Bar turns that off.

Rest the pointer on the notch to open it, move away or press Esc to close it. On GNOME:

| Do this | To |
|---|---|
| Click a tab, or scroll or swipe over the tabs | Switch pages |
| Click the notch | Open it now; on a sign or an alert, open what it is about |
| Middle-click the notch | Play or pause |
| Right-click the notch | Put an alert away; else bring the call or the music player to the front |
| Rest the pointer on an alert | Keep it until the pointer leaves |
| Swipe up or down on an alert (touchpad) | Put it away, or open it |
| Slide an alert left or right | Put it away |
| Drag a file towards the notch | Open the files tray to drop it |
| Super+V | Open the Calendar (or the clipboard history: Settings → Pages → Shortcuts) |
| Super+I | Ask the assistant |
| Enter or Esc on the assistant's card | Run or deny the command it shows |
| Ctrl+Tab, Ctrl+1–9 | In the island opened from the keyboard: the next page, or the first to ninth tab |

On Windows the assistant's shortcut is Win+Alt+I, a right-click opens Isle's menu, and there is no middle-click or
Super+V. On both, each page can have a shortcut of its own.

If Isle's background service stops on GNOME, a warning shows in the closed island; click it to start it again.

## Settings

Click the gear in the open island. **Island** has its look, clock and behaviour; **Bar and Dock** (Top Bar on Windows)
what is beside it; **Pages** the tabs, Home's cards and shortcuts; **Alerts**, **Assistant** and **AI Usage** the rest;
**About** updates, a bug report to copy, and resetting everything.

[docs/settings.md](docs/settings.md) lists every setting with its default.

## Voice assistant

Press **Super+I** and say what you want: "open Firefox and put it on the left", "find my CV", "install LibreOffice". Your
words become text on this computer, and the AI you picked answers under your own plan. It can control music, windows,
files, reminders, events and system settings, and search the web.

The AI cannot run commands itself. To install or change something, it shows you the one command, and nothing runs until
you press **Run**.

To set it up, install and sign in to one of Claude Code, Codex, Grok, opencode, Pi or Antigravity, then press **Set up**
in the assistant to download the speech model (265 MB). [docs/assistant.md](docs/assistant.md) has each AI's install
command, the speech models, and the safety rules in full.

## AI usage

Isle reads your plans' limits with the sign-ins of the apps you already use, and warns at 80% and 95%. Claude Code and
Codex can also ask for permission on the island and say when they are done; Isle adds its hooks to their settings and
takes them out when you turn that off. [docs/ai-usage.md](docs/ai-usage.md) says where each number comes from and what
is added.

## Privacy & network

Isle has no server, no account and no telemetry. Your clipboard history, reminders, events, timer, app usage and the
assistant's chats stay on this computer (`~/.local/share/isle` on Linux), and speech is recognised here. It goes online
only for:

- **Lyrics** ([LRCLIB](https://lrclib.net)) and **cover art**, once per song. Lyrics can be turned off; NetEase is asked
  too only if you turn that on.
- **Your AI plans' usage**, asked of each plan's own service with the sign-in its app already has. AI usage can be
  turned off, whole or plan by plan.
- **A look for a newer Isle** on GitHub, at most once a day. It can be turned off.
- **The assistant**, when you use it: requests go to the AI you picked, and may include a web search by it. A Spotify
  link it suggests is checked with Spotify first.
- **OpenCode Go's model list**, only with an OpenCode Go sign-in.
- **The speech model**, downloaded once from Hugging Face when you set up voice.
- **Events you add to an account's calendar**, sent to that account's server.

Also:

- **Sharing the Shelf with your phone** runs a small web server on your local network, only while you share. It needs a
  secret address from the QR code and your Allow on the island for each phone, gives the Shelf's files and nothing else,
  and stops after 10 idle minutes, on Stop, or when the screen locks
  ([how it is kept safe](SECURITY.md#sharing-the-shelf-with-a-phone)).
- A meeting's link is read from the event on this computer, and opened only when you click Join.
- Copies from password managers are never kept. On GNOME, only GNOME Shell may read the clipboard history from Isle's
  service or steer its assistant.
- The call preview is drawn from what is on screen and never recorded. Isle never opens the camera itself, and the
  microphone only while the assistant listens.

[SECURITY.md](SECURITY.md#what-leaves-your-computer) lists exactly what is sent where.

## Resource usage

| Part | Memory | CPU when idle |
|---|---|---|
| `isled`, the background service (GNOME) | 8 MB | 0% |
| The extension, inside GNOME Shell | 21 to 26 MB | None measurable beside GNOME's own |
| Isle for Windows | Under 20 MB | Under 0.5% of one core |

Measured with Isle 1.9.2 on GNOME 50 (the extension's memory with 1.9.1), and on Windows 11 in a virtual machine without a graphics card, a timer running.
The first start after installing takes more on GNOME, as the graphics driver prepares the island's shaders.

Closed and idle, Isle draws nothing: the clock wakes it once a minute, or once a second while it shows seconds. Animations
run only while something moves, and pages read data only while they are open. On GNOME, the drag-and-drop helper runs
while the files tray is open and for 20 seconds after, speech recognition only while the island listens, and the AI until
3 minutes after your last request.

| On disk | Size |
|---|---|
| `isled` and `isle-shelf` | 8.8 MB |
| `isle-whisper`, speech recognition (most of it graphics card code) | 29 MB |
| The extension | 2.2 MB |
| The Inter typeface | 0.9 MB |
| The `small` speech model, only once set up | 265 MB |
| Cache (`~/.cache/isle`) | About 100 KB for each song's cover |
| The setup for Windows, to download | 4.4 MB |

## Troubleshooting

With a .deb, .rpm or AUR package, run Isle's commands by name alone (`isled --doctor`).

**The island does not appear after installing.** Log out and back in; on Wayland this is required once. Then check that
it is enabled: `gnome-extensions info isle@zickrian.github.io`.

**Music or lyrics do not show.** Check that the background service runs with `systemctl --user status isled`, and read
its log with `journalctl --user -u isled -f`. Songs LRCLIB does not know show "No lyrics found"; a busy service is asked
again by itself.

**Files cannot be dragged in or out.** The release has the drag-and-drop helper. When building from source, install
`libgtk-4-dev` (Fedora: `gtk4-devel`) and run `./install.sh` again.

**Another extension covers the island.** Isle fits beside extensions that resize, move, hide or fill the top bar (Just
Perfection, Dash to Panel, Hide Top Bar, Vitals). Another island can still get in the way: turn it off in the Extensions
app.

**The voice assistant does not answer.** Run `~/.local/bin/isled --doctor`. It says what is missing (speech recognition,
an AI, or its sign-in) and what to run.

<details>
<summary><b>A phone can't open the Shelf</b></summary>

It must be on the same Wi-Fi as the computer, not a guest network that keeps devices apart. A firewall that blocks
incoming connections keeps it out too:

- **ufw:** the island offers the command (**Copy fix**):
  `sudo ufw allow from <your network> to any port 47830:47839 proto tcp`
- **firewalld**, on a zone that blocks them (Fedora Workstation's own does not):
  `sudo firewall-cmd --permanent --add-port=47830-47839/tcp && sudo firewall-cmd --reload`

Isle never changes the firewall itself, and listens only while you share.

</details>

<details>
<summary><b>A Bluetooth headset shows "No battery info"</b></summary>

Isle reads the battery from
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

</details>

**Something else.** Run `~/.local/bin/isled --report`, or Settings → About → **Copy a bug report** (also on Windows). It
gathers the versions, what works and recent logs, without your data. Please [open an issue](../../issues) and paste it
there.

## Uninstalling

**GNOME:**

```sh
~/.local/bin/isle-uninstall
```

(or `./uninstall.sh` from the release package or the source folder). It removes the extension, the programs, the service,
the font, the speech models and Isle's caches, takes Isle's hooks out of Claude Code's and Codex's settings, and lifts a
battery charge limit Isle set. Your reminders, events, clipboard history, shelf and timer settings stay in
`~/.local/share/isle` until you delete them.

Don't use the Extensions app's Remove button: it deletes only the extension and leaves `isled` and its hooks behind.

**A system-wide package:** each user first runs `isled --unhook-all` (and `isle-charge-limit 100` if the assistant set a
battery charge limit). Then `sudo apt remove isle`, `sudo dnf remove isle` or `sudo pacman -R isle-bin`.

**Windows:** Settings → Apps → Installed apps → Isle → Uninstall. It asks before removing your settings.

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

GNOME Shell extensions are written in JavaScript, and on Wayland only the shell can draw into the top bar. So the
extension only draws, and the rest lives in Rust behind a D-Bus API. On Windows, one Rust program does both.

| Path | Contents |
|---|---|
| `crates/isle-core` | Platform-independent logic: lyrics, titles, timer, eye breaks, reminders, calendar, shelf, clipboard history, releases |
| `crates/isle-assistant` | The assistant's rules both systems share |
| `crates/isle-daemon` | `isled`, the D-Bus service: music, the assistant, AI usage, AI agents, meetings, updates |
| `crates/isle-shelf` | The files tray's drag-and-drop window |
| `crates/isle-whisper` | Speech recognition: whisper.cpp, through Vulkan or on the processor |
| `crates/isle-windows` | Isle for Windows, drawn by Windows' own compositor |
| `gnome-extension` | The GNOME Shell extension |
| `tests/extension` | Tests of the extension's GNOME-free parts |
| `data` | systemd and D-Bus activation files, and the Inter typeface |
| `packaging`, `nix` | The AUR package, the Windows setup, and the Nix package and modules |
| `scripts` | Voice set-up, the battery charge limit, and making a release |
| [`docs/product-spec.md`](docs/product-spec.md) | How the island looks and behaves |
| [`docs/dbus-api.md`](docs/dbus-api.md) | The D-Bus interfaces of `isled` and `isle-shelf` |
| [`docs/platforms.md`](docs/platforms.md) | Isle on each system, its releases and updates |

## Contributing

Bug reports, ideas and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) says how to build, test and send
changes, and [CHANGELOG.md](CHANGELOG.md) what changed. Everyone taking part follows the
[Code of Conduct](CODE_OF_CONDUCT.md). Please report security problems privately, as [SECURITY.md](SECURITY.md) says.

### Contributors

Thanks to everyone whose work is in Isle:

- [@0xREISUB](https://github.com/0xREISUB): glass that copies the top bar where it is really drawn.
- [@a-yd](https://github.com/a-yd): Blur My Shell's blur on glass pills.
- [@AlphaBeast97](https://github.com/AlphaBeast97): opencode 2, Clear Glass, Reveal in full screen, pictures pasted into
  the assistant, and the System page's network graph.
- [@alvaroauth](https://github.com/alvaroauth): the island's place and height while the top bar is away, and its shoulders
  under GNOME's own black bar.
- [@Ashishranjan980](https://github.com/Ashishranjan980): the Apps page, auto-hide, typed timer lengths, and swiping
  notifications away.
- [@caffeinepx](https://github.com/caffeinepx): Grok, music from Zen and Firefox that keeps its place, and a sun or moon
  by each world clock.
- [@Carlos-Jr](https://github.com/Carlos-Jr): OpenCode and Qwen Code usage, and the first System page.
- [@cschavezv03-ops](https://github.com/cschavezv03-ops): Hide the top bar, with Quick Settings in the island.
- [@deveduardo103-bit](https://github.com/deveduardo103-bit): the Bluetooth battery troubleshooting.
- [@hamzaabika](https://github.com/hamzaabika): editing and deleting calendar events, and event reminders.
- [@jvspier](https://github.com/jvspier): the island on every display, and with a top bar at the bottom.
- [@naufalgholib](https://github.com/naufalgholib): Antigravity's plans in AI usage.
- [@Oguzhankokulu](https://github.com/Oguzhankokulu): glass that is left alone by windows beside the island.
- [@ProMaster420](https://github.com/ProMaster420): cava, the song's title in the closed island, and more lyrics
  sources.
- [@rohanhalaj18](https://github.com/rohanhalaj18): no more stutter with Blur My Shell's Popups.
- [@stefan-hacks](https://github.com/stefan-hacks): the Nix flake, NixOS and Home Manager modules.
- [@vishalnawal](https://github.com/vishalnawal): the dock's auto-hide, clearer alerts, and OpenCode's window kept away.

And for reports and ideas that led to changes: [@Alcatraz2033](https://github.com/Alcatraz2033),
[@AshishBevinakatti](https://github.com/AshishBevinakatti), [@balupton](https://github.com/balupton),
[@chahalarsh](https://github.com/chahalarsh), [@danielopensource](https://github.com/danielopensource),
[@Eisiem](https://github.com/Eisiem), [@Hazem-Samir](https://github.com/Hazem-Samir),
[@KYawCharles](https://github.com/KYawCharles), [@manuel-rtsch](https://github.com/manuel-rtsch),
[@nitro122](https://github.com/nitro122) and [@umbrellapeace](https://github.com/umbrellapeace).

## Support

Isle is free and always will be. If it makes your desktop nicer, you can
[buy me a coffee](https://sociabuzz.com/zickrian/tribe). A star, a bug report or telling a friend helps just as much.

## License

Copyright © 2026 zickrian. Isle is free software under the [GNU General Public License](LICENSE), version 3 or (at your
option) any later version, WITHOUT ANY WARRANTY.

Isle includes or takes from:

- [Inter](https://rsms.me/inter/) (`data/fonts`), under the [SIL Open Font License 1.1](data/fonts/Inter-LICENSE.txt).
- [Hairline Icons](https://hairlineui.com/icons) by Hairline UI, MIT ([notice](gnome-extension/NOTICE-hairline-icons.txt)),
  drawn as filled outlines. The volume levels, stop, record, Shelf and AI logos are Isle's own.
- How the edge of the glass is lit on Windows from [rust-glass](https://github.com/MasterKPG/rust-glass), MIT,
  Copyright © 2026 Mohammad Amara.
- The calendar's and the assistant's sparkle's shapes from [Lucide](https://lucide.dev), ISC
  ([notice](gnome-extension/NOTICE-lucide.txt)).
- The assistant's expressions from [bloub](https://github.com/jeremy-prt/bloub) by Jérémy Perret, MIT
  ([notice](gnome-extension/NOTICE-bloub.txt)), and its object shapes from
  [open-bot-avatar](https://github.com/DominikScholz/open-bot-avatar) by Dominik Scholz, MIT
  ([notice](gnome-extension/NOTICE-open-bot-avatar.txt)).
- The Claude, OpenAI, OpenCode and Qwen logos from [Simple Icons](https://simpleicons.org) (CC0). They are trademarks of
  Anthropic, OpenAI, Anomaly and Alibaba Cloud, shown only to name their plans.

The Windows installer carries the same notices. Lyrics come from [LRCLIB](https://lrclib.net).

The demo video shows "Clouds" by Tibor Mokanszki from the Ubuntu 24.04
wallpapers, under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/);
the video is shared under the same licence. Its songs, lyrics, notifications
and events are made up.