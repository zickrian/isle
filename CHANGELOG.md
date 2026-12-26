# Changelog

All notable changes to Isle are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- **Your agents at work** (GNOME, Settings → AI Agents → Live sessions): what each Claude Code and Codex session is
  doing, beside the closed island's clock and on an Agents page: its steps, subagents and tasks, and whether it waits
  for you, with an amber "?" and, for Codex, the question and its choices. Each goes by its title and says its model, and its tasks and your
  plan's limits show in numbers. On the closed island the agent's logo breathes while it works and has a sign once it needs you or is done; in Settings, a ring with
  its state, or a dot for each session and your plan in the ring.
  With music, a call, a recording or the timer on the island they stay beside it, two agents a side each.
- **Answer your agent's questions and plans** (GNOME, Settings → AI Agents → Questions and plans): Claude Code's
  questions come to the island with their choices and a field for your own words, and its plans to read and approve or
  send back. Its terminal asks as well; the first answer counts.
- **Answer Codex's questions** (GNOME): with their choices, as Claude Code's; **In terminal** gives one back, and it can
  still be answered from the Agents page while Codex asks it.
- **Go to a session** (GNOME): its terminal, or that very session in Claude Desktop or Codex's app, from the Agents page and the alert when it is done.
- **Write to your agents** (GNOME, Settings → AI Agents → Write to them): a field under each session on the Agents page, and **Reply** when one is
  done. Claude Code, Codex and OpenCode read it as if typed in their terminal, also when they are waiting for you.
- **Answer a permission later** (GNOME): **Later** puts its card away, and it waits on the Agents page, with the whole command, **Deny**, **Always** and
  **Allow**. With the keyboard on it, A allows, D denies and Esc is Later. **Always** says in words what it allows.
- **What a connector asks** (GNOME): a form an MCP server has Claude Code show (choices, words, numbers) comes on a card, to fill in or decline.
- **Claude Desktop from the Agents page** (GNOME): **New** session, the **Last** one, and those **Waiting** for you; sessions open before Isle are listed too.
- Claude Code's notifications are told as what they are: a plan's limit that is back says so, and what is only over no longer says "waiting for you".
  A call that auto mode stops no longer shows as running.
- **What Claude Desktop asks by itself** (GNOME): a session that waits for your OK to use the app's browser or the computer says so,
  with **Open Claude** to answer it there.
- **What each agent said last** (GNOME), on the Agents page, and when a plan's limit that stopped one resets.
- **See an edit before you allow it** (GNOME): the lines that go and those that come, on the island.
- **OpenCode on the island** (GNOME): its permissions, questions, edits and sessions, as Claude Code's.
- **Several Claude accounts** (GNOME): each folder Claude Code is signed in with (`CLAUDE_CONFIG_DIR=~/.claude-work`) has its
  own limits on the Usage page, and its sessions, questions and alerts say whose they are. Leave any out in Settings → AI Agents → Accounts, and pick whose plan the
  ring shows, or a ring for each.
- **A Settings page for AI agents** (GNOME): which are connected, whose accounts show, which alerts come, and what the closed
  island shows of them, nothing too.
- **When a limit resets** (GNOME, Settings → AI Usage): the time left, the time of day, or both; with three plans side by side too.
- **Tasks from your online accounts** (GNOME, Settings → Pages → Reminders, #120): Google, Nextcloud and the other
  accounts in GNOME's Online Accounts, beside your reminders on the Reminders page and Home. Tick, add, rename and
  delete them there, give them another day, choose the list and the day of a new one, and drag the lists into the
  order you like. Off until you turn it on; Isle never sees a password or a token.
- **Super Productivity** (GNOME, the same place, off by default): its projects beside your reminders, to tick, add,
  rename and delete tasks, give them another day, and start and stop its timer. The task being timed shows beside the closed island's clock, with its
  project's colour, or a ring filling toward its estimate: time only, title and time, or not at all. Through its local REST API, on this computer only.
- **Count when closed** (GNOME, the same place, off by default): how many tasks are left, beside the closed
  island's clock, or beside the cover of the song playing.

### Changed

- **Building from source needs Rust 1.95** (it was 1.92, or 1.88 without the shelf helper): one version for every part.
- **What an agent asks goes to GNOME Shell alone** (GNOME): the command or its last words went to every program listening on
  the session bus.
- **An agent's permission is asked on the island only when all of it can be shown there** (GNOME): a command that asks to run
  outside the sandbox, and a path whose link leads elsewhere, are asked in its terminal alone.

## [1.9.2] - 2026-12-25

Every small part of the island now moves when you touch it, on GNOME and Windows. Windows gets a System Monitor and a
finer glass edge, GNOME's dock can hide itself, Home's System card shows four readings instead of two, and an empty
calendar day says so quietly.

### Added

- **System Monitor** (Windows, Settings → Pages): a page with the processor, the graphics card, memory, the disk and the
  network, each with its last minute, and a card for Home. Off until turned on, and read only while it is on screen.
- **The System card as tiles** (GNOME and Windows, #180): CPU with its temperature, GPU, memory and disk, two by two in
  the same card, each its icon in a ring with its percentage. One the computer can't read is left out and the others
  close up. The card opens this way now; the two bars are in Settings → Pages → Home → System card.
- **Auto-hide for Isle's dock** (GNOME, Settings → Bar and Dock → Dock, #164): the dock slides off the screen when a
  window covers it, or always, and windows get its place. Rest the pointer on the bottom edge and it comes up over them;
  passing along the edge, selecting text there or a full-screen app never brings it. It goes a moment after the pointer
  left, and shows in the overview. Off by default. Thanks to Vishal Maheshwari (#173).

### Changed

- **Every touch is answered** (GNOME and Windows): a pressed button gives a little and comes back, a card or a row
  dims; an icon that changes (play and pause, mute, the bell) gives way to the new one; the lit ground of a tab, a
  segment and a timer preset slides to the one chosen. A deleted reminder folds away, clips and files slide to make
  room, a slider glides when something else moves it. On Windows the top bar, its menus and Settings answer the same
  way. Short, without a bounce, the same at every open and close speed, and none of it with the system's animations off.
- **A finer edge on Glass** (Windows): the thick white line round the island and the top bar's cards, two pixels wide
  at 150% and with a band inside it, is now a line a pixel wide that follows the light: brightest at the upper left,
  softer at the lower right, all but gone down the sides. The colours behind the glass gather along its edge.
- **Home's System card reads only what it shows** (GNOME): set to bars, it no longer asks for the GPU's use, nor
  the processor's temperature, so `nvidia-smi` doesn't run for them while Home is open.
- **The clock is 24-hour by default** (Windows), wherever Isle shows the time, instead of as Windows'. An Isle whose
  settings you have changed keeps the format it has; Settings → Island → Time format has 12-hour and As Windows.
- **A day with nothing on it says so quietly** (GNOME and Windows, Calendar): a ticked calendar over "Nothing for today",
  in place of "No events today" and how to add one.
- **The Shelf's sign is a plain tray** (GNOME and Windows), without its arrow.
- **An alert's second line is easier to read** (GNOME and Windows, #170): 13 px instead of 12 (14.5 on Large) and
  brighter, on every look and over light and dark wallpapers alike. Thanks to Vishal Maheshwari (#172).

### Performance

One run each on GNOME 50 (Intel UHD 630, 1920×1080), the same steps on both. The new motion costs nothing more:

| | 1.9.1 | 1.9.2 |
|---|---|---|
| A window moving behind the open island, GPU time for 121 frames: Glass, Crystal | 164, 336 ms | 161, 337 ms |
| Six openings and closings, GPU time: Glass, Crystal | 523, 862 ms | 518, 850 ms |
| 24 page switches: the longest Isle took over a frame, frames lost to Isle | 7.0 ms, 0 | 7.6 ms, 0 |
| Closed and idle: frames Isle draws | 0 | 0 |
| Glass beside a window that draws without pause: blurs a second | 60 | 0 |

### Fixed

- **Hover lights keep still with Windows' animation effects off** (Windows): they still faded in and out. What is on
  already as a page opens no longer fades in each time.
- **The island comes to the display you point at** (GNOME, Display: All displays): the first time the pointer went to
  the island on another display, it vanished from there instead of opening.
- **No clock under the island on other displays** (GNOME, #168): an extension that puts a top bar on them has its clock
  where the island hangs, and it showed through. It is away while the island is there, as GNOME's own clock is.
- **OpenCode's window no longer opens by itself** (GNOME, #167, #171 by @vishalnawal): OpenCode's desktop app now
  installs under its CLI's name, and Isle ran it as the CLI. Isle tells them apart, uses the CLI where there is one, and
  keeps whatever it starts of OpenCode off the screen.
- **The gear brings Settings to the front** (GNOME) when they are open already behind another window; it did nothing.
- **Glass looks no longer blur again for windows beside the island** (GNOME): a window's invisible shadow margin reached
  under the island, so every frame it drew (a video, a spinner) had the glass blurred again: 60 times a second beside a
  spinner, now none. The glass goes by the part of a window that is seen. Thanks to Ahmet Oğuzhan Kökülü (#169).
- **A long notification on Large is no longer cut through** (GNOME): its lines were measured at the Standard size, so the
  second one was cut off and the rest was missing without a "…".
- **"Still working" waits for 8 seconds of quiet** (GNOME and Windows, the assistant): a new request could show it at
  once.
- **Short file names on the Shelf stay on one line** (GNOME, displays at 200%): "Lake.png" broke after its dot. A name
  with a space breaks there rather than at the dot, on Windows too.
- **Reminders' rings and the counts on Home's cards are level with their words** (GNOME); they sat up to 3 px low.

## [1.9.1] - 2026-12-22

A release for stability: the island no longer stutters beside Blur My Shell, shows the volume and brightness on GNOME's
lock screen, and opens and closes as fast as you like, on both systems. Glass looks cost the graphics card less, and a
fresh Isle starts simpler: a black notch, with GNOME's own bar and dock, or with Isle's top bar on Windows.

### Added

- **Open and close speed** (GNOME and Windows, Settings → Island): how long the island takes to open and close, from
  0.25 s to 1 s; 0.55 s, as it always was, until changed. It is the same motion played faster or slower, never past
  its size, and what fades and slides along keeps in step.
- **Codex permission cards** (GNOME, Settings → AI Agents; Windows, Settings → Alerts, #151): turned off, what Codex asks to
  do goes straight back to it, so its own "Approve for me" is not kept waiting; its alert when it is done stays.
- **Volume and brightness on the lock screen** (GNOME, #150): Isle's own level shows there too, and while the screen
  unlocks, in place of GNOME's. Nothing else of Isle's is on the lock screen.

### Changed

- **A fresh Isle is a black notch on a see-through top bar** (GNOME): Colour the top bar is on again as Isle comes, at
  glass, so the wallpaper shows behind the bar. An updated Isle where it was never touched does the same; turn it off
  for GNOME's own bar. Isle's items in the bar, its dock and the overview's background stay off, all of it GNOME's own
  until turned on.
- **A fresh Isle for Windows comes with its top bar** (Settings → Top Bar turns it off, its space at the top of the
  screen with it). An Isle updated from before stays as it was set.

### Performance

One run each on GNOME 50 (Intel UHD 630, 1920×1080), the same files but for the glass; Windows 11 in a virtual machine
without a graphics card.

| | 1.9.0 | 1.9.1 |
|---|---|---|
| A window moving behind the open island, GPU time for 121 frames: Glass, Crystal | 321, 463 ms | 168, 336 ms |
| Six openings and closings, GPU time: Glass, Crystal | 571, 937 ms | 504, 864 ms |
| 48 openings, closings and page switches: frames lost to Isle | 0 | 0 |
| Ten openings and closings beside Blur My Shell's Popups: CPU time, frames missed | 14.6 s, 452 | 2.8 s, 3 |
| Memory Isle for Windows takes, closed | 20 MB | 20 MB |

- **Glass, Clear Glass and Crystal cost the graphics card less on GNOME**, with the same look: what is behind the island
  and the dock is blurred at a half or a quarter of its size. A window moving behind the open island takes about half
  the GPU time on Glass and Clear Glass, and about a quarter less on Crystal; behind the dock, about 20 to 30% less.
- **Glass is left alone by what it doesn't show**: windows moving elsewhere no longer make it look for what is behind it,
  and the dock's is no longer blurred again as the top bar's clock changes.
- **Isle's texts are lighter in GNOME Shell** (GNOME 50 and later): they no longer carry the gestures GNOME gives every
  text for selecting in it, and the months have fewer widgets; 2.3 MB less live memory (28.4 to 26.0 MB).

### Fixed

- **The island no longer stutters with Blur My Shell's Popups on** (GNOME, #159): Blur My Shell looked through all of
  the island again in every frame as it opened and closed. Thanks to Rohan Halaj (#160).
- **The island shows the volume as GNOME's slider moves it** (GNOME), and as Sound settings, another app or a
  headset's own buttons change it, as it already did for the brightness slider.
- **A running app's dot stays at the dock's foot** (GNOME, Isle's dock): GNOME put it back over the icon's foot at times,
  as an icon was pointed at or its app came to the front.
- **The island no longer seems to move as screenshot mode is left** (GNOME, the capture button): the mode's picture of
  the screen was taken with the island still on its way closed, a few pixels beside its place.
- **Windows: the island comes back closed and whole after a screenshot or a full-screen app**: a close still under way
  when it was hidden froze there and finished late.
- **Turning off an AI's alerts on Windows, or Codex's cards, while a card waits** hands that request back at once.
- **The open island's shoulders show under GNOME's own black top bar** (GNOME, with Colour the top bar off): they were
  hidden in the bar, and a square corner showed where the two met. Thanks to alvaroauth (#161).
- **The dock's corners are round on GNOME 46**, where it could come up as a black square.
- **Isle leaves GNOME 51's top bar alone as the session ends**, where its items left warnings in the log.

## [1.9.0] - 2026-12-21

GNOME gets Isle's own dock and top bar items (both off until turned on), Crystal as a fourth look, a cleaner Timer,
Calendar, System and Notifications, and bars that can move with the music. On Windows the island gains a top bar
whose signs open cards that do the job in place (volume, microphone, Wi-Fi, battery), and Home's cards go in two
rows from four on both. Music is found sooner and notifications agree with their alerts on both systems, the timer
goes on after a break, and #158's crash on GNOME 51 is fixed.

### Added

- **Isle's dock** (GNOME, Settings → Bar and Dock → Dock, off by default): GNOME's own dash at the bottom of the
  desktop in a rounded bar, Black, Glass (with its own Clear to Dark slider), Clear Glass, Crystal or a colour of your own at
  any opacity, with the same apps, order and menus, and the Trash at its end (can be turned off). Icons are 40 px, 6 px
  off the screen's edge. Under the pointer an icon grows from its foot to 1.3 times, the ones beside it half as
  much, on a smooth curve (can be turned off), while the dock keeps its length. In the overview Isle's dock stays, in
  place of GNOME's larger dash. With Dash to Dock or Ubuntu Dock running, Isle
  asks before hiding it, and brings it back when Isle's dock goes.
- **Follow Blur My Shell** (GNOME, Settings → Island → Look): the island, Isle's bar menus, its dock and the bar take
  Blur My Shell's blur and colour, changing together when it changes. Isle's own look choices go grey
  ("Controlled by Blur My Shell") and are kept; turning Blur My Shell off brings them back at once.
- **Isle's items in the top bar** (GNOME, Settings → Bar and Dock): left of the island an Isle menu (Settings,
  Lock, Suspend, Restart, Power Off), the app in use, a Window menu (Minimize, Maximize, Tile, Move to Workspace,
  Close) and the workspaces as dots; right of it the assistant's sparkle and the date and time. Each has a switch.
  Other extensions' items and GNOME's Quick Settings stay theirs; those with no room beside the island wait behind
  "+n". The bar can be black or white at any opacity. While the bar's clock shows, the closed island keeps its own
  too ("Keep the island's clock too", on by default; off, the time is there once).

- **Calendar's day at a glance** (GNOME): each event starts with its time in one column, then a bar in its
  calendar's colour as tall as the title's lines, its title and how long it lasts. Today, an event on now says "now" in green, the next one how
  soon it starts, and a red line marks the time it is now. Four events show at once; more scroll, with a line saying
  how many are out of sight. A new event's title can be as long as you type: it is never cut, the field and
  the island growing with it (the field up to four lines, then it scrolls), and its row in the list shows it whole.
- **Apps and the Clipboard show the apps** (GNOME): on the Apps page each bar takes its app's colour, from its
  icon (white on the glass looks, the most used the brightest), longer than before. A Clipboard card names the app it was copied from beside its icon, its age at the end.
- **System as four cards** (GNOME): CPU, memory, GPU and network each in a card with its figure large, a line of
  detail (cores and temperature, memory used of the total, upload) and its last minute as a small graph, coloured on
  Black and white on the glass looks; a GPU that cannot be read is dimmed. "Network graph" in Settings is now
  "Graphs", for all four, and on by default.
- **A smaller closed island** (GNOME): with only the clock in it the island is as wide as the time needs, about 94 px
  as a pill (it was 116) and 130 as a notch (it was 154), the time still centred.
- **Three activities in the closed island** (GNOME): a call shows how long it has lasted, the music's bars stay
  beside the timer's ring, and a third activity (a call, music and the timer at once) keeps its sign on the right
  rather than showing only in the open island. The island is as wide as these need, no wider.
- **Devices side by side** (GNOME): a Layout choice for the Devices page puts the devices in a row, each one's
  icon in a ring as long as its battery's level (green, red at 20% and under), the percentage under its name, "No
  info" without one; more than five scroll sideways. The page also has a title and a Bluetooth button that opens
  GNOME's Bluetooth settings. The rows stay the default.
- **Dark top bar text on a light wallpaper** (GNOME, #125): with Settings → Bar and Dock → Dark text on a light
  wallpaper, a see-through top bar's text and one-colour icons turn dark while the wallpaper behind them is
  light. Off by default.
- **Web apps from GNOME Web** (#145): music playing in GNOME Web or a web app it installed shows that app's icon
  and opens that app, not whichever app matches its name. Their songs and controls already worked.
- **Battery drawn on Home** (GNOME, #135): Home's Devices card shows each device's level inside a small battery,
  as the Devices page does, instead of a bare percentage.
- **Bars that move with the music** (GNOME, #121): with Settings → Pages → Music → Bars move with the music, the closed
  island's bars rise with the song (low notes on the left) rather than dancing by themselves. It needs
  [cava](https://github.com/karlstav/cava), which runs only while the bars show. Off by default.
- **Crystal, a fourth look on GNOME**: rippled clear glass as Blur My Shell draws a pill, built into Isle
  with nothing to install. Black, Glass and Clear Glass are as they were.
- **GNOME Glass:** supported Glass and Clear Glass pills can opt into Blur My Shell's Popups blur. The switch shows only while Blur My Shell is installed. Thanks to @YazdanianAmir (#155).

- **Glass copies the top bar where it is really drawn** (GNOME), so the glass under a moved or resized bar shows
  what is behind it. Thanks to Yusuf Enes (#137).
- **Troubleshooting a Bluetooth headset that shows "No battery info"** in the README. Thanks to
  @deveduardo103-bit (#157).
- **Hide the top bar** on GNOME (Settings → Bar and Dock, #142) lets windows use the full display and puts Quick Settings in
  the island. Thanks to Sebastian Chavez (#143).
- **NixOS:** a flake with a package, a NixOS module and a Home Manager module (`NIXOS.md`, #79). Thanks to
  @stefan-hacks (#138).
- **Notifications fold away as they are cleared**, and a card slid right (or swiped with two fingers) clears it.
  Thanks to Ashish Ranjan (#146).
- **How near a dragged file opens the shelf** (Settings → Pages → Files, #148): 20 to 300 px, 120 as before.
- **Album covers** (Settings → Pages → Music, #140): off, a music note stands where a song's cover would be.
- **Volume in the island only** (Settings → Alerts → System, #87): with several displays, a volume change shows in
  the island and not on the other displays as well. Off by default, as before.
- **Notifications say how urgent they are** on GNOME (#156): a low-urgency card is quieter, a critical one is on
  red with its time in red; a normal one looks as before.
- **Windows: the Glass slider shows at once, and the idle glass pill has no dark shadow round it**: dragging Dark to Light changes the island as you drag (it waited for another change of look or shape).
- **Windows: the top bar's signs open cards that do the job in place**, as GNOME's Quick Settings, in the
  island's look: the volume's slider and Mute (the wheel over the speaker changes it too); the apps using the
  microphone and a switch to mute it (the bar's microphone struck through while muted); the network's name and
  signal, Wi-Fi's switch and the networks nearby, a saved or open one joined with a click; the battery's time
  left or to full and Battery saver's state. Windows' own Settings page is the last line. Tab, the arrows, Enter
  and Escape work in them; another window used or a press elsewhere closes them.
- **Windows: no assistant ✦ in the open island's header.** The assistant still opens by its shortcut (Settings →
  Assistant).
- **Windows: a top bar beside the island** (Settings → Top Bar, off until you turn it on). In the space kept at the
  top of the screen: the icon and name of the app in front at the left; at the right the microphone while an app
  uses it, the volume (slashed while muted), the network (Wi-Fi lit as far as its signal reaches), the battery
  with its level inside (on a PC that has one), the date and the time. Each has its own switch, and the bar its
  colour, from see-through glass to black. A click on a sign opens its card (above), on the date and time the
  island's Calendar. The island's own clock stays its own switch (Settings → Island).
- **Windows: Glass from dark to light** (Settings → Island): a slider under Glass.
  Light is Glass as it is and as it comes; towards Dark a black veil comes over what shows through.
- **Windows: a click on a closed island's sign opens its page**: the ring or the time left the Timer, the cover or
  the bars the Music, a call's signs the Call, the unseen dot the Notifications. Anywhere else, as before.
- **Windows: Album covers** (Settings → Alerts → Music, #140): off, a music note stands where a song's cover would
  be: on the closed island, as a song starts, on Home and on the Music page. On by default.
- **Windows: an urgent notification's card is on red** (#156), its time in red, on the Notifications page.
- **Windows: battery drawn on Home** (#135): Home's Devices card shows each device's level inside a small battery,
  as the Devices page does, instead of a bare percentage; none for a device that reports no battery.

### Changed

- **The timer goes on after a break** (GNOME and Windows): Auto-start focus is on as Isle comes, and on once for a
  timer kept from an older Isle, so a break ends in the next focus session (with its alert, "Break is over · 25
  minutes of focus") rather than the timer stopping. It can be turned off in Timer → More.
- **The date shows beside music, a call or the timer too** (GNOME, Show the date): the closed island widens for it;
  it showed only with the clock alone, so with a song playing the switch seemed to do nothing.
- **Home's cards in two rows from four** (GNOME and Windows): up to three cards stay in one row; from four, two
  rows, the top one the larger half (Music counting as two), both as wide as the island. Home's rows may reach three
  quarters of the display's height, so a 1080p display at 150% gets its second row. Home's default four are now two
  and two.
- **The top bar is GNOME's unless you turn Isle's on** (GNOME): Settings → Bar and Dock → Isle's top bar, off by
  default, turns on every one of Isle's items and its clock in the bar at once, and off again. Colour the top bar is a
  switch of its own that it leaves alone; both used to be on by default.
- **The glass themes' lit edge is one smooth line round the corners.** Its light began a pixel inside the outline,
  so it stepped where a side turned into a corner.
- **An app's name over the dock wears the dock's look**: black over a black dock, the same glass over Glass, Clear
  Glass and Crystal, the dock's colour over a coloured one. It was black whatever the dock's look.
- **The × on an alert's icon is clear on the glass themes.** It was a faint white disc with a white × over the icon,
  nearly lost on a light icon; it is now a dark disc with a white ×, as are the buttons over a clipboard picture.
- **The overview's background can be the wallpaper, blurred** (GNOME, Settings → Bar and Dock → Overview, off by
  default), in place of the plain grey behind Activities. It is drawn once and kept, not blurred again each frame,
  and needs no other extension; while Blur My Shell is on, the overview is left to it.
- **Settings are where one looks for them** (GNOME): Hide the top bar is on Bar and Dock with the rest of the top
  bar, no longer on Island; album covers, lyrics and the bars' and seekbar's movement are on Pages under Music,
  leaving Alerts with the new-song alert alone; the island's look is named Theme, the top bar's clock group Top
  Bar Clock, and "Song title instead of the clock" says what it does.
- **Quick Settings takes the island's look** (GNOME) when opened from the bar while Isle's items are in it: black,
  or the island's glass behind it. Only what is behind it changes; its buttons and sliders are GNOME's.
- **The open island keeps its width when a timer or a song starts** (GNOME): room for the timer's ring and the
  song's bars in its top row is kept while they are not there. It used to widen by 24 px as the timer started.
- **The two Blur My Shell rows in Settings** (GNOME) are not shown while Blur My Shell is not installed.
- **Isle's items in the top bar and Isle's dock are off by default** (GNOME): both are turned on in Settings → Bar
  and Dock. The clock in the island stays on by default, and now also while the top bar shows Isle's clock
  ("Keep the island's clock too" is on by default; turn it off for the time only once).
- **Do Not Disturb's bell is not shown with the island's clock away** (GNOME: the clock turned off, or shown in
  the bar instead): it stood alone in the middle of the island.
- **The dock keeps its length under the pointer** (GNOME): icons rise and grow a little in their own room, and
  none moves sideways. The dock used to widen to both sides.
- **Apps:** the thin strip of the most used apps' shares under the title is gone; the list starts straight under
  it (GNOME).
- **System:** "Open system monitor" under the cards is gone; the cards fill the page (GNOME).
- **The dock's running dot** (GNOME) is 4 px, white (dark on a pale dock), and Isle sets its place itself: under its
  icon, midway between the icon's foot and the dock's, whatever the shell's theme, and there it stays while the icon
  rises.
- **Home's calendar card:** the month's name starts where a two-digit date in the first column starts, whatever the card's width
  (GNOME); it used to start at the card's edge, left of the days.
- **Calendar page:** the month's name and the arrows line up with the dates of the first and last columns the
  same way (GNOME).
- **System:** the line under the cards saying how often they are sampled is gone (GNOME).
- **The island never goes past its size and back** (GNOME): it grows and shrinks straight to its size, as its
  corners do. The Bounce switch (#154) is gone, since this is now how it always moves.
- **No shadows behind text or icons** (GNOME): Crystal, the see-through top bar and Home's music card show plain
  text and icons; the glass of every look is as it was.
- **A click on a sign in the closed island opens its page** (GNOME): the timer's ring or countdown opens Timer, the
  cover or bars Music, the phone Call, the bell Notifications; anywhere else opens the island as before.
- **Timer:** while a session runs, the chosen preset in More stays readable; only the others dim.
- **The top bar keeps GNOME's height** (GNOME): 32 px with the island in it (it was 34), the island 28 px tall: a
  notch with 4 px below it, a pill with 2 px above and below. On Large, 34 px and 30.

- **The closed island's timer is a dial and the time left** on GNOME: a ring lit for the time left, a hand
  at its end, and the countdown to the second ("17:32") in the same colour at the right end, in place of the
  minutes ("25m"). While focusing orange on Black and white on Glass, Clear Glass and Crystal; green on a break;
  the rings on the open island run down the same way.
- **Notifications are one line each, the urgent ones first** (GNOME): each row shows the app's own icon, the
  title and the start of the text; critical ones stay on top on red, low ones end the list dimmed under
  "Earlier". Dragging a row right shows a red Delete behind it and removes it from half its width on.
- **A notification's alert fits its text and can be swiped away** (GNOME): 290 px wide at least, growing with the
  text to 400 px and then to a second line. Dragged left or right it follows the pointer and fades; let go past
  40% of its width it slides out, short of that it springs back.
- **The Timer page is cleaner** (GNOME): beside the ring, the round ("Round 2 of 4" with a dot a session), a
  line on what it holds or when it ends, and Reset, Start and More as wide as each other; Start takes the timer's
  colour. The lengths moved into More, which now takes the whole page and has one-tap presets (25 / 5, 50 / 10,
  90 / 15, Custom) over Work, Break, Long break, Sessions and the two auto-start switches.
- **Charging, battery and AI limit alerts are plain cards** (GNOME): the icon in its colour and the percentage,
  without the ring that swept round the icon, the pulse, or the number counting up. A low level's number is red.
- **Do Not Disturb is a crossed-out bell** (GNOME) in place of the moon: on the Notifications page's button (white
  while on), on the Notifications tab from any page, and beside the closed island's clock.
- **The Call page reads at a glance** (GNOME): the call's name and its length share one line at the same size,
  with "Voice call · Chrome" below; Mute and a green Open call are labelled pill buttons; without a live preview
  the left shows the call's window as a frame around the app's icon.
- **Reminders on glass** (GNOME): the Reminders title, the count of open ones and a ticked reminder's ring and dot
  are white on Glass, Clear Glass and Crystal; orange on Black, as before.
- **Windows: the island never grows past its size and back** (#154): it goes straight to its size as it opens,
  closes and changes page. There is no setting for it.
- **Windows: a Calendar event's colour bar is as tall as its title**, from its first line to its last.
- **Windows: the month's name starts where the first column's days do**, on the Calendar page and on Home's
  card, however wide the card.
- **Windows: Timer, More**: while a session runs the chosen preset stays as readable as before; only the others dim.
- **Windows: Glass is one clear glass.** Glass has no dark veil of its own any more: what is behind it shows through
  blurred, bright things held deeper so white words read over a white window, colours a little stronger, a line of
  light along its edge. A settings file that still names an older Isle's tint opens as this Glass.
- **Windows: the closed island is as wide as what it shows.** With the time alone it is small; a call, a song or a
  timer widens it only by what they need, both sides as wide so the clock stays in the middle. Its signs are one
  size on the clock's line: the timer's ring, the song's cover and the bars' box 18 px, 14 px from the clock, 6 px
  between two that share an end. A song and a timer show the bars beside the ring; a call leads with its length
  beside the phone, and the song's cover or the muted microphone sits before the timer's ring. The closed Glass
  pill has a firmer edge and a soft shadow under it, so it stands off a bright window.
- **Windows: the Notifications page is a line a notification.** Each has its app's icon, its title and its text on
  one line (cut with an ellipsis), its own buttons under it. Urgent ones come first, on red; the others follow
  under "NOW" when both kinds are there. Dragged to the right past half its width a notification is deleted, a
  red bin and "Delete" showing behind it; short of that it glides back. Dragged any other way it is not opened
  when let go. One that glided back can be clicked and dragged again.
- **Windows: a notification's alert is as wide as its words**, from 290 px to 400 px, then its text goes on two
  lines. Dragged aside past two fifths of its width, left or right, it leaves; short of that it comes back. One
  that asks for an answer stays put.
- **Windows: Do not disturb is a crossed-out bell**: on the Notifications page's button, on its tab, and before the
  closed island's time, where the moon was.
- **Windows: the Timer page says where the round is.** Its ring is a plain arc; beside it "Round 2 of 4" with a dot
  a session (lit when done, a ring for the one under way), and a line for what comes next and when it ends. Reset,
  Start and More are three buttons as wide as each other. More takes the whole page: four presets (25 / 5, 50 / 10,
  90 / 15, Custom), the lengths and the two auto-start switches; from Start until Reset the lengths and presets
  hold still.
- **Windows: the Calendar's day reads as a timetable.** Each event has its start in a column of its own, its
  calendar's colour as a bar, its title whole on as many lines as it takes, and how long it lasts at the right.
  Today, those over are dimmed, the one under way says "now" in green, the next says how soon it starts, and a red
  line marks the time it is now. Four events show at once; more scroll, with a line saying how many. A long title
  is never cut: the field grows to four lines, then scrolls with the caret, and takes no more than a title keeps.
- **Windows: the Call page has the name and the length on one line**, the length in green, "Voice call · Chrome"
  under them, and two labelled buttons: Mute ("Muted", lit, while it is) and a green Open call. With no live
  preview the call's window is drawn as a frame, three dots on its bar over the app's icon.
- **Windows: a copy names where it came from.** A Clipboard card has the app's icon and name along its top and its
  age at the end, which makes way for the buttons under the pointer.
- **Windows: App Usage bars take their app's colour** on Black (what its icon is mostly; white for a grey one) and
  four whites on Glass, the most used the brightest. They are longer, and the list starts straight under the title.
- **Windows: Settings' pictures of the island show it as it is**: over a desktop of more than one colour, with a
  song's cover, the time and a timer's ring in it, so Black and Glass, Notch and Pill tell apart at a glance. The
  layout of Settings is as it was.
- **Windows: alerts have no ring.** Charging, low battery, a device's level and an AI plan's limit show their icon
  on the badge and the figure at the right, as every other alert does, with nothing sweeping or counting up; a
  ring is the running timer's alone.
- **Windows: the timer is amber, with a hand in its ring and the time left beside it.** The closed island's ring
  drains as the time runs out, with a clock's hand pointing where it has got to, and the time left ("17:32") counts
  down at the other end in place of the whole minutes ("25m"). On Black the timer is amber while focusing; on Glass it
  is white. It is green on a break on both. Reminders' title, count and ticked rings are white on Glass
  too, orange on Black.

### Fixed

- **Music shows at once and with its app's icon** (Linux): a player that answers slowly or hangs no longer holds up
  another's song for up to 10 s, and a player that is on the bus before it answers for its name gets its name and
  icon once it does (it showed none for the session).
- **The closed island's bars never lie flat while cava hears nothing yet** (GNOME, Bars move with the music): after a
  pause, the island closing again, or cava listening elsewhere than the player sounds, they dance until it hears the
  music; a rest in the music still shows as it is.
- **A song's cover written a moment after the song comes shows** (GNOME); it stayed a blank tile.
- **A notification replaced while unread shows its new text** on the Notifications page and in its alert (GNOME),
  also under Do not disturb.
- **A transient notification leaves the list once its alert has shown** (GNOME), as GNOME's own banner does.
- **Windows minimize into their icon in Isle's dock** and come back out of it (GNOME); they flew to the screen's
  top-left corner.
- **Hide the top bar on X11:** the hidden bar no longer takes clicks at the top of maximized windows, and the glass no
  longer blurs it (GNOME).
- **Isle no longer stops with an error at the next lock** after Dark text was turned on and off (GNOME).
- **Dash to Dock and Ubuntu Dock come back when Isle is removed**, and the overview's dash and Activities are left
  hidden when another extension hid them (GNOME).
- **Follow Blur My Shell works with a Blur My Shell installed by the distribution** (GNOME).
- **Lyrics take no colour from a cover that is not shown** (#140).
- **Notifications:** a card whose urgency changes is restyled, and a swipe cut off by the shell (Super, a screenshot)
  goes back (#146, #156); the list builds more cards after its layout, not within it (#158).
- **NixOS:** the flake's modules install the flake's own Isle (they fetched 1.8.6), its input is
  `github:zickrian/isle`, and the NixOS module turns the extension and its settings on through the system's dconf
  database (writing them at activation reached no user's session).
- **Windows: notifications on the page and in alerts agree.** One that came up from under a full list (one cleared
  in Windows' list) no longer alerts; one put away or cleared does not come back for a moment; one an app replaces
  alerts again; and one whose alert never showed (the island opened, or many came at once) stays unread.
- **Windows: music is found as it starts.** Every player is heard, not only the one shown, so a player Windows does
  not pick shows when it starts; it is read once more a second after it changes (a cover or "playing" said late),
  and Isle started at sign-in before Windows' media service finds music without a restart.
- **Windows: the closed island's bars move again after a full-screen app** when the song started or changed while
  the island was hidden; the Music page's wave hears again after it failed, rather than staying a flat line.
- **Windows: the Music page shows the icon of a player Windows names by its program** (Spotify and others).
- **Windows 10: the Notifications bell says Focus assist and opens it**, as Windows 10 names it (Do not disturb
  is Windows 11's); the focus hint and the assistant say and open the same.
- **Windows: notifications that come while Isle starts behind the lock screen wait for the unlock**, as those
  that come after it locked do; App Usage no longer counts that time either.
- **Windows: Settings says what Glass is on each Windows**: blurred see-through on Windows 11 with a graphics
  card, tinted otherwise.
- **Windows: the top bar names the app in front at once**: Settings opened from a card, an app clicked in the
  taskbar or File Explorer brought to the front show there straight away. A Store app is waited for until it is
  in its frame, the taskbar and its previews no longer empty the bar, and Isle's own windows leave the app before.
- **Windows: the top bar stays after Show desktop** (Win+D): it is laid back over the desktop, never over a
  full-screen app.
- **Windows: no alert for a Calendar event already deleted or moved**: one waiting while the island was open goes
  with its event.
- **Windows: the island stays while the taskbar shows an app's windows**: the previews are no longer taken for a
  full-screen app.
- **A song's cover that could not be downloaded is tried again by itself** (Linux): after 5 s, then 10 s, 20 s and
  so on up to 5 minutes, while that song is the one shown. It used to wait 5 minutes and for the player to say
  something new, so a song started before the network was up (just after login) kept the note in place of its cover.
- **The closed island's bars no longer lie flat while a song plays** (GNOME, with Bars move with the music): when
  cava hears nothing for 1.5 s (it listens elsewhere than the player sounds) they dance by themselves until it does;
  a cava that ended is started again after 5 s, and a line it wrote last no longer holds the bars still.

- **GNOME Shell no longer crashes on the Notifications tab** (#158, GNOME 51): the list was resized, and its fade
  put on or taken off, while the island was being laid out, up to hundreds of times in a moment with many
  notifications. It now waits for the layout to end. Thanks to @stefan-hacks (#147) for the first half of this.
- **Shelf files keep their size with a larger Text Size** (#149): the previews and × shrank a moment after the
  Files tab opened, as the drag-and-drop window drew them at the usual size over the island's larger ones.
- **Text no longer shrinks for a display the island is not on** (#153): with the island on the primary display
  only, a narrow or upright second display made the island's type a step smaller.
- **Windows: room left at the top of the screen after Isle was ended.** Ended by Task Manager, a crash or an update
  while it kept space at the top, Isle left that space kept, windows staying below it, even started again with the
  option off. It is let go the next time Isle starts.
- **Windows: notifications that come while the screen is locked are no longer lost.** Their alerts used to play
  behind the lock screen and count as read. They now wait unread, and the island says how many came once the screen
  unlocks.
- **Windows: the Notifications bell follows Windows' Do not disturb.** The bell is lit only while Windows' own Do
  not disturb is on, and clicking it opens Windows' notification settings, where it is switched. It no longer
  holds Isle's alerts by itself while Windows' setting says otherwise.

## [1.8.6] - 2026-12-15

Windows 10 joins Windows 11, hover opens the island every time on Windows, and the small tab opens in one move. On
GNOME, events on connected calendars (Google and others) can be deleted from Isle, and editing them saves again; the
island no longer keeps the bar's black band while the bar is away, and GNOME Shell carries lighter shaders.

### Added

- **Windows 10:** Isle installs and runs on Windows 10 (version 2004 or newer) as well as Windows 11.
- **Home:** ticking a reminder on the Home card draws a line through it before it leaves, as on the Reminders page
  (GNOME and Windows).
- **GNOME: delete events from connected calendars.** Events on a calendar you can write to (Google and others in
  Online Accounts) get a trash button; a confirmation names the event and its calendar, and the event is removed
  from that calendar. Repeating events and calendars that only read keep theirs. Thanks to @hamzaabika. (#134)
- **Calendar:** the Time row first suggests now to the next whole hour (00:26 – 01:00, the end kept within the day)
  instead of 9:00 to 10:00, so a new event isn't set in the past by mistake; a Start typed with no End after it gets
  the next whole hour as its End. Times come only from the Time row: the field is the event's title
  as typed ("New event"), no longer read for a time, and wraps to two lines at most. While a time is being set the page
  widens once so the Time button, Start and End and the title show whole, holds that width while times are typed,
  and returns after Add (GNOME and Windows).
- **Devices page:** each Bluetooth device's battery shows as a small battery with its percentage inside, red at 20% or
  less (GNOME and Windows). (#135)
- **Windows:** Settings > Assistant explains the three AIs that work with Isle (Claude Code, Codex, Antigravity), how
  to install each, and that answers use your own plan with that AI.

### Fixed

- **Windows:** hovering the island opens it every time. A pointer that came in beside the island while it was
  closing, then moved onto it, was never counted as arriving (also when the island shrank away from a pointer at
  rest), so only a click opened it until the pointer went well away and came back.
- **Windows:** the Music page's seek bar and the volume slider follow the pointer while dragged.
- **Windows: the island follows the player Windows is playing** (#136). Isle never recognised Windows' own choice of
  player, so it could stay on a paused one (Media Player, a browser tab) while another (Sonora, say) played. Every
  player in Windows' media controls shows: apps, browser tabs, third-party players.
- **Calendar:** the Start and End fields show "HH:MM" and "Optional" whole; a long event title in the day's list
  takes up to two lines, "…" only at the end of the second, its time whole on the right; the Time row is compact; after
  Add the list shows the new event starting on a whole row; a Time error clears as soon as the times are fixed; a
  full title takes nothing more until it is shortened (GNOME and Windows).
- **Music:** the song's elapsed and remaining times show the player's own second: whole seconds gone and to go, never
  "−0:00" while the song still plays, never past its length, and turning with the player's second (GNOME and
  Windows).
- **Windows:** changing Black or Glass, or the glass slider, in Settings tones the glass at once, as a fresh start
  does.
- **Windows:** winget installs Isle on Windows 10 version 2004 and newer, as the setup does.
- **Small tab:** resting the pointer on the small tab opens the island in one move, without stopping at its closed
  shape, after a tenth of a second, so a pointer only passing along the top edge doesn't open it (GNOME and Windows).
- **GNOME: editing an event on a connected calendar saves.** On Google's and other CalDAV calendars the calendar
  service handed the event back wrapped in its calendar, and refused it so wrapped: every edit from the pencil failed
  with "couldn't save". Isle now sends the event alone. A calendar that doesn't answer (its account needing a sign-in)
  says so, and the form's errors show whole.
- **GNOME:** with Taller page and Only as tall as needed, the Notifications page is never shorter than the other pages,
  so a single notification is never cut at the island's bottom; cards that came or went while it was hidden are
  measured again as it shows.
- **GNOME: no black block above the island while the top bar is away.** With a black top bar, the island kept the
  bar's black band above it with no bar there: over a full-screen app (an alert, the open island, a push at the top
  edge) and while another extension hides the bar (Hide Top Bar). It now hangs from the screen's top edge, as on a
  display without the bar, until the bar is back. Thanks to @alvaroauth. (#131)

### Changed

- **GNOME:** the glow and the mask over a moving page no longer carry the split pill's outline, which only the
  island's own shape draws: the same pixels from smaller shaders, and less memory in GNOME Shell.
- **Windows:** Glass over bright windows is toned as GNOME's glass is, so white text stays readable; on Windows 10,
  where Windows blurs nothing behind a shaped window, Glass is smoked, see-through glass.
- **Windows:** the AI Assistant switch is off until Isle finds Claude Code, Codex or Antigravity, and on once it
  does. Its page and settings stay.

## [1.8.5] - 2026-12-14

A fix release. On GNOME the open island no longer squeezes beside a top bar that another extension makes wide, and
every page was checked on every display size, scale and Text Size, with Icon-only tabs on and off: what didn't fit is
fixed. On Windows the Calendar page is never cut at its bottom.

### Windows

#### Fixed

- **The Calendar page is never cut at its bottom.** With the assistant and the Taller Notifications page off, opening an
  event's time row or edit form grew the island past its window and cut its bottom flat. The window now leaves room
  for the Calendar at its tallest.
- The island's window is never wider than the display when Home fills it at some scales and Text sizes.

### GNOME

#### Fixed

- **The open island no longer squeezes beside a wide top bar.** With another extension filling one side of the bar (a
  taskbar, many indicators), the island opened as narrow as the room left between them, its tabs over the clock and
  Home's cards stacked. Where it doesn't fit beside the bar's items, it opens over them again. (#130)
- **The open island doesn't grow again as it opens beside a wide bar**, and doesn't push the bar's items aside.
- **On a 200% display** the open tab's name, the song title in the closed island and a ticked reminder's strike-through
  are measured at the display's own scale: no "Calend…", no empty room after a song, no strike past the text.
- **Notifications: no half card at the bottom.** The list snaps to whole cards again after the island gets narrower
  (Icon-only tabs, a wide top bar), at 200%, and when a long notification came while the island was closed.
- The assistant's chat header buttons are 8 px apart, as other button rows are.
- **No alert over a full-screen app on another display.** With the island on every display, an alert on one display
  also showed on the copy over a full-screen app on another, over the app's top edge, though alerts over full-screen
  apps were off. The copy there now waits, as the island does.

## [1.8.4] - 2026-12-13

Isle opens on Home: a row of compact cards for the pages you pick, the same on GNOME and Windows. Calendar events can
be edited and alert before they start, the clock can show seconds, the tabs can show their icons alone, and a
full-screen app keeps the top of the screen for its own toolbar. On GNOME the island no longer stalls a frame as the
assistant opens or a field takes the keyboard, and the System page glides; on Windows your own Calendar events can be
edited, and the Notifications page grows taller.

### Both platforms

#### Added

- **Home.** The island opens on Home, its first tab: the cards you pick in Settings → Pages → Home (Notifications,
  Timer, Reminders and Calendar at first), in one row edge to edge, wrapping into balanced rows only on a display too
  narrow for them. A card shows while its tab is on; its buttons (play, the timer's start, a reminder's tick) work
  right on the card. Music shows only with a track, Shelf has no card, Calendar shows the month (a date opens the
  Calendar page) and the Timer its ring with Pause and Stop under it. Pick fewer for a cleaner island. The cards are
  compact (a regular card 152–168 px, Calendar 164–176, Music 224–256): with its own four cards the island is 744 px
  wide, and all nine fit one row on a 1920 px display.
- **Seconds in the clock**: Settings → Clock → Seconds: As system (the default, as the desktop's own clock), Show or
  Hide. (#114)
- **Icon-only tabs** (off by default; Settings → Island → Look on GNOME, Settings → Look on Windows): no tab shows its
  name (the open tab keeps its pill, around its icon alone), so the island stays slimmer with many pages on.
- **Split pills** (off by default, the pill shape only): the first activity and the clock keep one pill, and the next
  one or two activities (a call, the music, the timer) each get a round pill of their own, parting from the first as
  the island settles.
- **Capture button** (off by default): a button in the open island's header that opens the system screenshot tool.
- **Calendar events alert before and as they start.** Settings → Alerts → Minutes before an event, 0 to 60 (5 by
  default, 0 for the start only). (#113)
- **Esc closes the open island**, however it was opened. Pointing at the top edge above a pill opens it.

#### Fixed

- **A full-screen app keeps the top of the screen.** With Reveal in full screen on, Isle took the top edge, so an app's
  own toolbar there (a virtual machine's, a remote desktop's) never showed and the island came up instead. Now the
  app gets the edge, and pushing the pointer up against it over the island's place brings the island. (#128, #129)

#### Changed

- **New icons.** The island's icons are now [Hairline Icons](https://hairlineui.com/icons) (MIT), the same on GNOME
  and Windows; Shelf, Calendar, the assistant's sparkle and the AI logos keep Isle's own.
- **The closed island counts down.** A timer running on its own shows the minutes left beside its ring.
- **Taller page is on by default** (new on Windows, with its Only as tall as needed switch): the Notifications page
  shows up to three more rows; a longer list ends on a whole notification, the island 20 px below it.
- **A new song's alert shows that song's cover.** It waits a moment for the cover, fades it in if it comes later,
  never shows the last song's, and keeps at least 300 px of width for a short title.
- **Home's Music card shows its cover clean** under a thin, even shade; its words and buttons carry a soft shadow.
- **Sliders are white on Glass too**, as on Black: the seekbar and the volume no longer take the system's accent, which
  stays on answers (Allow, Join) and toggles that are on.
- **Tidier spacing everywhere.** Text in fields sits 10 px in, labels line up with their fields, controls keep 8 px
  apart and texts in a row 12 px; in the closed island no text or thin sign comes within 6 px of an end. Long text
  ends after a whole word. The Usage page starts at the top.
- **Clearer Calendar adding.** The field says what to type ("New event · “Lunch 12:30”"), the Time row has Start and
  End and an All day toggle with a tick, All day and Add stay dimmed until there is a title, and an empty day,
  Reminders and Apps say what to do next. The Calendar is as wide as the other pages unless its words need more.

### Windows

#### Added

- **Calendar events of your own can be edited and timed.** Add an event with the Time row (start, end or All day) or
  as a line, edit it with the pencil on its row, and open Windows' Email & accounts with **Accounts**. The page grows
  while the Time row or the edit form is open, so no event is cut off. (#111, #112)
- **Small tab** (Settings → Behaviour): with Auto-hide, the island can rest as a small tab at the top.

#### Changed

- Window actions check their result, update checks explain GitHub's rate limits, and the first focus session says once
  that Windows' own banners can still show.
- The island's window is only as wide as Home can grow, not the whole display.
- The installer carries the licence notices of the icons and avatars `isle.exe` is drawn with.

### GNOME

#### Added

- **Edit calendar events.** The pencil on an event's row edits an Isle event or a non-repeating event on a calendar
  you can write to; **Time** sets a start and end (HH:MM) or All day; **Accounts** opens Online Accounts. Events Isle
  adds to an account carry a reminder, at the start when the lead is 0, so a phone reminds too. The page grows while
  the time editor is open, so no event is cut off. Thanks to @hamzaabika. (#127, #111, #112, #113)
- **Paste images into the assistant** (Ctrl+V) for Claude, Codex and opencode, with thumbnails; nothing is sent until
  you send. Thanks to @AlphaBeast97. (#110, #109)
- **Clipboard while you share the screen.** Settings → Pages → Clipboard → Hide clipboard history while sharing (on by
  default); off, the history stays in the island while the screen is shared or recorded. Thanks to @AlphaBeast97.
  (#122, #119)
- **The island stays in a top bar shown over a full-screen app.** (#83, #116)
- **Rest as a small tab** (Settings → Island → Behaviour → Rest as) for Auto-hide.

#### Fixed

- **The island's height after logging in.** In a session that starts on the desktop instead of in the overview (an
  option of Dash to Dock, Just Perfection and Simple Taskbar), the closed island could come up about 100 px tall and
  stay so. Thanks to @alvaroauth. (#126)
- The Calendar header follows the local date, and an event's alert comes again as it starts. (#113)
- Notifications fade at the bottom of the list as at the top, and unlocking no longer announces the song that was
  already playing. (#94)
- Home's Reminders and Notifications cards no longer list one row where two fit after a Size change.
- **No stall as the assistant opens or a field takes the keyboard.** Taking the keyboard restyled the whole island,
  every page in it: up to 300 ms in one frame with Home open, and the next page switch paid again. Now under 1 ms.

#### Changed

- **The System page settles instead of jumping.** Its bars glide to each reading and take their colour as they cross
  into it, each value leads with its figure (the temperature amber from 80°C, red from 95°C), and Settings → Pages →
  System → Network graph (off by default) draws download and upload as a stepped graph with a 64 KiB/s floor beside
  the speeds. Thanks to @AlphaBeast97. (#124)
- ureq 3.6.0. (#118)

### Performance

As light as 1.8.3 at rest on both systems, with no leak; Home costs a little while it is open. GNOME: the same headless
GNOME 50 session, 1.8.3 and this version in turn (three 1.8.3 runs, two of this version, the last on the finished
build). Windows: Windows 11 in a
virtual machine without a GPU, one run each.

| GNOME | 1.8.3 | This version |
|---|---|---|
| At rest: GNOME Shell CPU a minute; isled wakeups and CPU a minute | 97–123 ms; 0, 0 ms | 93–106 ms; 0, 0 ms |
| Opening the island (on Music in 1.8.3, on Home now): CPU, slowest frame | 83–120 ms, 1.9–3.6 ms | 110–115 ms, 2.8–3.2 ms |
| Closing the island: CPU, slowest frame | 77–80 ms, 1.7–2.0 ms | 82 ms, 2.1 ms |
| First lyrics after a new song: CPU, slowest update | 177–200 ms, 15–18 ms | 145 ms, 13 ms |
| Frames missed in 66 openings, closings and page switches; lost to a slow frame | 17–18; 0 | 12; 0 |
| 50 more openings and closings: actors left behind | 0 | 0 |
| isled memory, and after 100 openings | 9.8–9.9 MB, 9.4–9.5 MB | 10.4–10.5 MB, 10.0–10.1 MB |
| Home open and idle for 10 s: frames | – | 0–2 |

isled's extra half megabyte is the code of the new calendar editing and assistant images; it does not grow. Switching
to the Calendar page cost 90 ms against 53–58 ms in that run, before its width was measured only when its words
change and its events were rebuilt only when they change (a switch's own work went from 2.7 ms to 0.35 ms for the
width alone).

| Windows | 1.8.3 | This version |
|---|---|---|
| `isle.exe` | 3.77 MB | 3.91 MB |
| At rest, closed, after a minute: private memory, working set, CPU | 15.4 MB, 10.8 MB, 0.10% | 15.4 MB, 10.8 MB, 0.08% |
| Frames drawn in a minute at rest | 1 | 1 |
| Opening the island (on Music in 1.8.3, on Home now): frames, median and slowest drawing | 30, 1.2 ms, 8.1 ms | 33, 1.5 ms, 12.1 ms |
| Private memory while open; after 20 openings and closings | 33.5 MB; 19.5 MB | 37.3 MB; 20.1 MB |

## [1.8.3] - 2026-12-09

Isle is lighter on both systems. On GNOME it gets a System page and OpenCode and Qwen Code quotas, stays on through
the lock screen so GNOME's banners don't come back after unlocking, and a page opened for the first time no longer
stutters. On Windows it gives back most of its memory once the island closes, `isle.exe` and the setup are smaller,
and the assistant is typed to and stays for your reply. On both, a dropped file lights the island in its own colour,
the assistant's panel and answer glow as they come, the open island's header moves with its edges, and the AM or PM
sits on the clock's baseline.

### GNOME

#### Added

- **A System page.** CPU, memory, GPU and network at a glance. Off until turned on in Settings → Pages → System
  Monitor; off, nothing is read. Like the other pages it can have its own shortcut (Settings → Pages →
  Shortcuts), none at first.
- **OpenCode and Qwen Code quotas** beside the other providers in AI Usage, each with its own logo and a bar in its
  colour (cream for OpenCode, purple for Qwen). A row shows only for a plan that is signed in, and Settings says
  what each needs. (#102, #94)
- **Only as tall as needed.** Settings → Alerts, under Taller page, on by default: the taller Notifications page
  is as tall as its notifications need; off, it is always at its full height. (#94)
- **A dropped file lights the island in its colour**: red for a PDF, green for a spreadsheet, blue for a
  document, orange for a presentation, brown for an archive, a picture's or video's own colour, and the light
  swells past full as the file lands before it settles.
- **The assistant glows as it comes**: light rises along the panel's edge as it opens, and an answer's newest
  words are written in the glow's colour before they fade to white.

#### Changed

- **Lighter.** isled wakes about a third as often at rest, 50 openings and closings leave nothing behind, the
  shell relayouts less, and the expanded island leaves other top-bar indicators clickable. Every page is laid out
  out of sight once the closed island rests, so the first opening of the Shelf (Super+V or a dragged file), the
  Calendar or the Timer no longer stutters. The System page takes its first reading after the page has slid in,
  keeps its last values while the next comes, and reads nothing while it is hidden.
- **The header rides the island's edges.** As the open island widens or narrows (to and from Music's lyrics, or a
  wider page), its tabs, clock and icons stay with its edges at the spring's pace instead of jumping or gliding on
  their own.
- **Crisp corners on a tall alert.** An alert hung from the top keeps 18 px corners however tall it is (a command
  to confirm, a long answer), as Isle for Windows' does, and its glow follows the same outline. A pill's alert
  stays a capsule.

#### Fixed

- **GNOME's banners after unlocking.** GNOME turned Isle off on the lock screen, and notifications that waited
  showed as GNOME's own banners before the island was back. Isle now stays on through the lock screen (showing
  nothing there) and keeps them until the island returns, also when GNOME turns it off and on again there (as it
  does for an extension turned on before Isle). (#106)
- **The cover in a short top bar** keeps its room. (#94)
- **AM or PM aligned** with the clock, in the closed island and the open one's header.
- **A plan Isle could not read says so** on the Usage page laid out in rows or columns ("Could not read the
  OpenCode quota"), where it said "No limits reported yet".
- **Settings → AI Usage lists only the plans found**, OpenCode and Qwen Code included: with none, it says what to
  sign in to and the AI Usage switch waits for one, as before.
- **Grok's usage with another app's sign-in beside it.** Grok's `auth.json` can also hold another app's session
  (Cursor's, say), which Grok's billing refuses; only x.ai's own sign-in is read now. (#108)

### Windows 11

#### Added

- **A dropped file lights the island in its colour**, as on GNOME: red for a PDF, green for a spreadsheet, blue for
  a document, orange for a presentation, brown for an archive, a picture's or video's own colour.
- **The assistant glows as it comes**: light bursts up the island as it opens and as a file lands, and an answer's
  newest words are written in the glow's colour before they fade to white.

#### Changed

- **The assistant is typed to.** The microphone and speech recognition (`isle-whisper.exe` and its 265 MB model)
  are gone: they were heavy and slow to start. The field always ends in Send, and upgrading removes the old
  program and model.
- **The typed assistant stays for your reply.** An answer, a question back included, opens the conversation with
  the field ready, where the island closed after a few seconds; after an error, typing brings the field back.
- **Claude Code, Codex and Antigravity only.** The assistant and AI Usage on Windows know these three and no
  other; an AI picked by hand in an older Isle's settings reads as Automatic, and the file keeps what it saved.
- **Less memory.** Closed and idle, Isle trims its working set and drops per-page text layouts and bitmaps, and a
  frame allocates less.
- **Smaller installer and `isle.exe`.** Stronger compression and leaner release builds.
- **The header rides the island's edges** as the open island widens or narrows, at the spring's pace.

#### Fixed

- **Updating from 1.8.2 waits for it to end.** Once its assistant had been opened, 1.8.2 could take up to half a
  minute to quit, and the setup gave up with "Isle is still running", leaving no Isle running.
- **Shelf** keeps text copied before Isle opened.
- **Isle starts without Wireless Networking** installed, and Wi-Fi's library is loaded only from Windows' own
  folder (System32), never from Isle's.
- **AM or PM aligned** with the clock in the header.

### Security

- `serde_json` 1.0.157, for RUSTSEC-2026-0649, -0650 and -0659 (JSON Isle reads is from its own files and
  services, but the fixed version is taken all the same).

### Performance

At 1.8.2's weight on GNOME, lighter on Windows. GNOME: the same headless GNOME 50 session, 1.8.2 and 1.8.3 in turn,
two runs each (medians). Windows: Windows 11 in a virtual machine without a GPU, one run each.

| GNOME | 1.8.2 | 1.8.3 |
|---|---|---|
| At rest: GNOME Shell CPU a minute, isled wakeups a minute | 141 ms, 13 | 131 ms, 5 |
| Opening the island: CPU, slowest frame | 107 ms, 2.49 ms | 115 ms, 2.59 ms |
| Closing the island: CPU, slowest frame | 91 ms, 1.69 ms | 105 ms, 1.53 ms |
| Switching pages: CPU | 54 ms | 56 ms |
| Lyrics playing, 10 seconds: CPU | 1030 ms | 948 ms |
| Frames lost to a slow frame, in 66 openings, closings and page switches | 0 | 0 |
| 50 more openings and closings: actors left behind | 8 | 0 |
| isled memory | 10.8 MB | 10.7 MB |
| GNOME Shell memory, the island rested closed (RSS, PSS) | 275 MB, 177 MB | 273 MB, 175 MB |
| First opening of the Shelf by Super+V: frames missed, longest gap | 25, 368 ms | 1, 31 ms |

Opening and closing differ by run more than between versions (the second runs: 107 and 102 ms opening, 88 and 87
ms closing).

| Windows | 1.8.2 | 1.8.3 |
|---|---|---|
| `isle.exe` (same toolchain) | 4.41 MB | 3.79 MB |
| Setup (1.8.2 as published, with `isle-whisper.exe`; 1.8.3 built as the row above) | 5.07 MB | 4.18 MB |
| Memory just started, closed (working set, private) | 63.8 MB, 13.8 MB | 1.5 MB, 13.8 MB |
| Memory open on Music | 74.5 MB, 21.8 MB | 29.5 MB, 21.7 MB |
| Memory 2 minutes after closing | 75.4 MB, 20.0 MB | 11.6 MB, 19.1 MB |

The working set is what Windows keeps in RAM for Isle; private memory, what Isle holds, is unchanged: closed, Isle
gives its pages back to Windows, which reads them in again as it opens.

## [1.8.2] - 2026-12-05

On GNOME, Isle follows Text Size, a notification's alert can stay longer and the Notifications page can be taller,
the closed island has room between its cover and its clock again, a 12-hour clock can drop AM or PM, and the island
fits beside Dash to Panel, Just Perfection, Vitals and other extensions that change the top bar. On Windows, the
island fits other apps' top bars, Isle's own space can have a top bar from glass to black, and Alerts over
full-screen apps, Use selected text and the assistant's ✦ work as they say. Antigravity signed in with agy 1.5 is
seen again.

To update on GNOME: click Update on the new-version alert (or Settings → About → Update), then log out and back
in. On Windows: Update on the alert or in Settings → About, or open `isle-1.8.2-windows-x64-setup.exe` from this
release.

### Added

- **A taller Notifications page.** Settings → Alerts → Taller page, off by default, on GNOME: the island open
  on Notifications is three cards taller than on the other pages, so three more notifications show at once,
  and it is back to their height as you turn to another page. It never reaches past the middle of the display:
  on a small one it grows by fewer cards. (#94)
- **A notification's alert stays longer, if you like.** Settings → Alerts → Show for, on GNOME: an app's
  notification stays on the island 4 seconds, as GNOME's banner does, or up to 8, so a message that comes while
  you type isn't gone before you look. A critical one still stays 20 seconds and a passing one 2.5; the pointer
  on an alert still holds it, and away from the computer it still waits for you.
- **A 12-hour clock without AM or PM.** Settings → Island → Show AM/PM, shown while the clock is 12-hour, on
  by default: off, the island, its header and the top bar's clock show "8:40" alone, as before 1.5.3. Times in
  lists, as an event's, keep AM or PM. On Windows, Isle's clock follows Windows' own time format, AM/PM or not,
  and the switch is there for a 12-hour clock chosen in Isle. (#101)

### Changed

- **Crisper alerts on the notch.** On GNOME an alert hung from the top had corners as round as half a capsule;
  they are now a third of its height, as the closed notch's and Isle for Windows' are, so it reads as the notch
  grown. A pill's alert floats and stays a capsule.
- **More room between the closed island's cover and its clock**, as before 1.8.0: on GNOME 28 px in the top bar
  and 30 hanging below it (30 and 34 on Large), on Windows 28. (#101)
- **Clipboard cards fill the Shelf on Large.** On GNOME, with Settings → Size on Large, the cards grow to the
  page's height, as Standard's do, with no empty band below them: more lines of text and code, a longer link, a
  larger picture, and a file's larger icon with its name at the card's foot. isled makes a second thumbnail of
  each image for the taller card, sharp at 100% and 200% (#24); images copied with an earlier version get it by
  themselves shortly after Isle starts. Standard is unchanged.

### Fixed

- **GNOME's Text Size makes the whole island larger.** Settings → Accessibility → Text Size left Isle's type
  as it was, smaller than the top bar's beside it. Now the island follows it, its type, boxes, icons and gaps
  together, so nothing is cut short, as far as the open island still fits the display (on a display 1280 wide,
  up to 173%). Changed while Isle runs, it takes the new size at once; at the usual size nothing changes. (#92)
- **The open island keeps to half of a narrow display.** At 175% or 200% on a 1920 × 1080 display GNOME lays out
  only about 1000 pixels across, and the open island took two thirds of it; it now keeps to half, a little smaller
  (never under 80%). Every display 1280 wide and more, at its scale, is as before.
- **The island beside other top-bar extensions.** With Dash to Panel at the top, the island shows in its panel,
  centred, the pill 3 px clear above and below, the panel's margins included; before, the panel hid it, laid out
  for a 34 px bar. With Dash to Panel or Just Perfection putting the bar at the bottom, or Just Perfection hiding
  it, the island hangs from the top edge as on a display without a bar, and Isle leaves that bar's height and
  colour alone. Items another extension puts in the bar's centre (Vitals, Top Bar Organizer) line up beside the
  island instead of under it. A bar made taller or shorter while Isle runs (Just Perfection's panel size, an
  extension turned off or on) moves the island at once.
- **Antigravity signed in with agy 1.5 or newer is seen.** agy now keeps its sign-in in the desktop's keyring
  rather than a file, so on GNOME Isle took it for signed out: AI Usage asked you to sign in, the assistant would
  not use it, and `isled --doctor` said so. Isle now looks in the keyring too (only whether agy's item is there,
  never the secret), and sees signing in or out at once.
- **Opening a file from the Shelf on GNOME 51.** A second click on a file there, which opens it, failed on GNOME
  51 (it asked GNOME for the double-click time in a way 51 no longer allows); it opens the file again.
- **System alerts turned off before 0.7 stay off.** Carried over to the alerts' own switches, the old switch now
  keeps a Bluetooth device's low-battery alert off too.

### Windows 11

- **The island fits other apps' top bars.** A taskbar moved to the top, or a bar such as YASB, Zebar, Seelen UI
  or MyDockFinder's, no longer covers the island: the pill sits in the middle of the bar, as much room above it as
  below, or just under a bar too short for it; the notch hangs from the bar's bottom edge. It follows the bar as it
  comes, goes or changes height, and stays above it. With something full screen it is at the top.
- **As Windows, the clock follows Windows' short time format**, as the taskbar's does, AM/PM included.
- **A Top bar for Its own space.** With Settings → Island → Its own space on, Top bar shades the strip Isle keeps
  at the top from see-through glass (the default, as before) to black, so the black notch can blend into a bar as
  on GNOME.
- **Use selected text sends the selection.** The island took the keyboard before the selection was read, so
  Windows reported the island's own nothing; the selection is now read first.
- **Clear the conversation now clears it for every AI.** Right after New chat, Codex's and Antigravity's
  conversation set aside was kept for good; now it goes as Claude's does.
- **The assistant's ✦ shows as soon as Isle starts.** After signing in or an update, the open island could go
  without it for up to five minutes.
- **Alerts over full-screen apps does what it says.** Windows turns on Alarms only by itself while something is
  full screen, and Isle followed it, so ordinary notifications stayed held with the setting on. Now the setting
  wins over that automatic rule; Do Not Disturb you turn on yourself, or schedule, still holds them.
- **Clicking Settings while typing to the assistant opens Settings.** The keys went to the desktop instead, and
  the first click on a button there was lost.

## [1.8.1] - 2026-12-03

Fixes for 1.8.0. On Windows, Isle starts on a PC that has no Visual C++ runtime, the assistant hears you in
seconds instead of minutes, with one speech model and nothing to choose, and its colour can be one of your own.
On GNOME, the island comes back when GNOME's clock was opened just after unlocking.

To update on GNOME: click Update on the new-version alert (or Settings → About → Update), then log out and back
in. On Windows: Update on the alert or in Settings → About; if Isle 1.8.0 never started on your PC, open
`isle-1.8.1-windows-x64-setup.exe` from this release.

### Windows 11

- **Isle starts on a PC without the Visual C++ runtime.** Isle 1.8.0 needed `VCRUNTIME140.dll`, which Windows
  does not have until another program installs it: without it, Windows said "VCRUNTIME140.dll was not found"
  and Isle did not start, nor could its speech recognition. Isle now carries what it needs.
- **The assistant hears you in seconds again.** Isle 1.8.0's speech recognition was built without the compiler's
  optimization, so a short request took minutes and the island showed "Still working" all along. It is built
  optimized now, about seven times faster, and if it ever takes longer than two minutes it stops and says so,
  with what to do, instead of waiting without end.
- **One speech model, nothing to choose.** Settings → Assistant no longer asks which of four speech models to
  use: Isle hears with Small (265 MB, downloaded once), the smallest that writes down more than English well. If
  you picked another in 1.8.0, the assistant asks to set up once more.
- **A colour of your own for the assistant.** Settings → Assistant → Look → Colour now ends with a tile that
  opens Windows' colour dialog, as GNOME's has, and Glow offers "Your own colour" too. Before, Windows offered
  only Natural and Isle's eleven colours, and kept a colour of your own only if it was already in settings.json.

### Fixed

- **The island comes back after the screen locks.** Opening GNOME's clock in the moment after unlocking, before
  the island was back, left GNOME's top bar in its place, Isle still on, and often every unlock after that did
  the same. The island now closes that clock and comes back as usual.

## [1.8.0] - 2026-12-03

Isle now runs on Windows 11 too. On GNOME: your AI plans in your order and all on one page, Antigravity among
them; a seekbar that moves with the music; the song's title in the closed island; tabs that switch on hover;
lyrics from NetEase too; Clear Glass, a third look for the island; the island back at the top edge of a
full-screen app, if you like; Settings in clearer groups; and a top bar that keeps GNOME's type and spacing.
Glass stays glass in the overview, the volume pop-up no longer flickers with more than one display, and the
assistant opens more smoothly.

To update on GNOME: click Update on the new-version alert (or Settings → About → Update), then log out and back
in. On Windows, see Installing and updating below. Windows 11 has its own section; everything after it is about
GNOME unless it says Windows.

### Windows 11

- **Isle on Windows 11.** The same island, pages, alerts and settings as on GNOME, drawn to GNOME's sizes by
  Windows' own compositor: Music (with synced lyrics, the pin and the seekbar's wave), Notifications, Timer,
  Reminders, Shelf (files, clipboard history, sharing with a phone), Calendar, Apps, Devices, Usage, the Call
  tab, the assistant (the bot, chat, voice), answering Claude Code and Codex, and the alerts for the volume and
  brightness, the battery, Bluetooth, the network and Caps Lock. Settings is a window of its own, light or dark
  as Windows is. Windows 11 only, x64 (Windows 11 on Arm runs it as x64).
- **Moves as it does on GNOME.** The same springs, fades and slides: what the island shows fades and slides as it
  opens and closes, the closed island's signs and songs fade in and out, buttons and tabs light softly under the
  pointer, an alert's icon makes its little motion and a ring alert sweeps in, and auto-hide lifts the island into
  the screen's edge. The small ones too: the bars beside the lyrics dance, a removed clipboard card shrinks away,
  privacy dots pop in, the calendar glides to a new event, a phone's row folds away, and the assistant hops or
  shakes as an ask is answered. With Windows' Animation effects off, it moves at once.
- **Settings with pictures.** The island's look and shape, its display, auto-hide, and the assistant's shape and
  colour are chosen from pictures of each; the tabs can be put in any order (Settings → Pages); a shortcut is set
  by pressing it (Esc keeps the old one, Backspace clears it, one Isle or another app has already is refused),
  and the island it opens has the keyboard: Esc closes it, Ctrl+Tab turns its tabs;
  Clock in the island off leaves the closed island dark and empty, the taskbar having the time; and About has
  Reset all settings. Windows has one size, the Standard one: Settings there has no Size.
- **Music as on GNOME, and Volume and output.** With more than one player, the next one's icon switches to it; a
  paused player's × puts it away until it plays again; the cover carries its app's icon and brings the app to the
  front when clicked; and "Volume and output" sets the volume, mutes, and makes another speaker or headset the
  default, as Windows' own Sound settings do.
- **At home on Windows.** The island is set in Windows 11's own type (Segoe UI Variable, as the taskbar's clock
  and Settings are) and follows Windows' scale for its display: its words are as large as Windows' own, and
  they change the moment you change the scale. Open, it takes two fifths of the screen's width at most: on a
  small laptop at a high scale (1920 × 1080 at 150%) it and its words are a little smaller, so it keeps its
  proportion to the screen. One size and one height, Isle's own: Settings has no Size and no Island height
  there. An alert hangs from the top with the notch's own corners, and Isle's icon by the clock is its logo:
  a new one, the notch in black glass set in a polished bezel, on a deep blue lit from its edges (also the setup's
  and the site's).
- **Opens as the pointer arrives.** Pointing at the island opens it after Settings' hover delay from when the
  pointer reached it, as on GNOME, also while the hand still moves: it doesn't wait for the pointer to stand
  still.
- **The clipboard history is searched.** The Shelf's search finds a copy by its whole text, its files' names or its
  app; Enter copies the first.
- **The assistant answers with Claude Code, Codex or Antigravity.** The three are found where each one's own
  installer puts it and on the PATH as it is now, looked for anew at every request, so one installed or signed
  in to after Isle started answers at once. With none installed the assistant's ✦ and shortcut stay away, and
  come by themselves once one is. While it works with the island closed, the assistant shows at the island's
  right; a click there opens it.
  Settings → Assistant offers only those installed, and Automatic names the one it will use: the first signed
  in, of Claude Code, Codex and Antigravity (Antigravity once it has answered you). Each answers in a
  home of Isle's own that shares only your sign-in; Antigravity may only search and read the web while it answers
  for Isle. The Model setting offers your own plan's models by name: one your plan lacks, or that the AI refuses,
  gives way to the plan's default at once, and the island says so.
- **The assistant works step by step, as on GNOME.** It knows this PC and your day (Windows' version, battery,
  disk, memory, what is playing, the timer, the windows open, your to-dos, events and reminders), looks before it
  answers (your files by name, a folder, recent files, a small text file; installed apps; what loads the PC; disk,
  battery, startup apps, the network, recent errors) and checks that what it did worked. It keeps your to-dos,
  calendar and reminders ("remind me in 10 minutes to stretch" rings on time), sets the volume, the sound output
  and the microphone, opens files, folders and apps, closes, moves and arranges windows (halves, thirds, quarters),
  and switches dark mode, Wi-Fi, Bluetooth, the brightness and the power plan. Windows lets no app switch Do not
  disturb or Night light: Isle opens their page and says so. Text it writes for you goes to the clipboard, to
  paste with Ctrl+V; it types into no other app. An answer that comes while the island is closed shows as an alert.
- **Commands only after you press Run.** Installing, updating or removing an app with winget, restarting, shutting
  down and sleep are shown whole on a card with Run and Deny, and the conversation keeps how each went. Nothing
  else is ever offered, and nothing runs through a shell. A terminal can be opened with a command typed in for
  you: you press Enter. Where an installer needs an administrator, Windows asks as it always does, and the
  island says so for as long as Windows' question waits on the taskbar; an app that can only be removed by an
  administrator is removed as Settings removes one, its own uninstaller showing.
- **Esc and a click elsewhere close the assistant.** Taking up another window closes it, as a click outside
  does on GNOME; what it was working on carries on, and its answer comes as an alert that opens the assistant
  again when clicked.
- **Calls from Windows' own apps too.** Phone Link, Messenger, LINE, RingCentral and GoTo Meeting join Teams, Zoom,
  Discord, WhatsApp, Telegram, Slack, Webex and the calls in a browser's tab (Meet, Teams, Zoom).
- **The island on every display.** Settings → Island → Display → All displays, as on GNOME: each display shows
  the closed island and its alerts; pointing at one brings the island there, and a full-screen app on a display
  hides only that display's.
- **The top of the screen for the island, if you like.** Settings → Island → Windows and the island → Its own
  space keeps a strip as tall as the closed island along the top of its display, as the taskbar keeps its edge,
  so maximised and snapped windows start below the island rather than under it. Off by default. Full-screen apps
  still cover it, and it goes with Isle.
- **The Notifications bell mutes.** Windows lets no app switch its own Do Not Disturb, so the bell is Isle's:
  while it is on, new notifications, the network, Caps Lock and new songs wait rather than show on the island.
  While Windows' own is on, Isle keeps quiet too, and the line under the bell says so and opens its settings.
- **Installing and updating.** Open `isle-1.8.0-windows-x64-setup.exe` from this release: it installs for you
  alone, with no administrator and nothing to accept, and starts Isle. Isle then looks for new versions once a day
  and updates itself in a click, checking each download against its published SHA-256 first. Uninstalling takes
  away everything it added, and asks before removing your settings. docs/platforms.md has the details.
- **Notifications from every app.** Turn it on once on the Notifications page (Settings → Alerts turns it off
  again): Isle then reads Windows' own notification list on this PC, read-only, and a new notification shows on
  the island with its app's logo within a second. Nothing leaves the PC, and Windows' own banners stay as they
  are. A notification's own links and Dismiss show as buttons on its card and alert; alarms, reminders, calls and
  urgent ones stay longer and come through Do not disturb; clearing in Windows clears in Isle. A phone asking to
  connect gets Deny and Allow on its alert, the wheel over an alert puts it away or opens it, and the closed island
  shows a moon under Do not disturb. Windows' calendars still need a signed Isle (Windows shares them only with
  an app that has a package identity); Isle's own events and reminders work. Until Isle's releases are signed,
  SmartScreen may warn as you open the setup: More info, then Run anyway (docs/platforms.md says how to check the
  setup is Isle's).
- **The Timer is set on its page.** Type the minutes or use − and +; More sets the long break, the sessions before
  it and what starts on its own.
- **More in Settings.** Pages → Clipboard has Clear history and a list of apps whose copies are never kept; About
  shows where updating stands (a new version with Update, up to date with Check now, or why it failed) and copies a
  bug report with nothing personal in it; Assistant has Clear the conversation now; and Settings asks in the row
  itself before clearing or resetting, Cancel being the default. Its window opens whole within the screen, also
  when it was last left larger than the display. A clipboard card can be added to Reminders, and in the
  clipboard's search the arrow keys choose a card.
- **Windows' own colours and settings.** The island takes your Windows accent colour and follows it as it
  changes; the tray menu is dark when Windows' apps are; Windows' Text size and contrast themes are followed;
  the island has two looks, Black and Glass, and Glass stays readable where Windows does not blur (no graphics
  card, transparency effects off, energy saver, Remote Desktop).
- **Reveal in full screen.** Settings → Island, off by default: over a full-screen app, pushing the pointer
  against the top of the screen brings the island out, and it goes again as the pointer leaves.
- **Hide Isle from screen captures.** Settings → Island, off by default: the island is left out of screenshots,
  recordings and shared screens.
- **AI Usage for the three.** Claude Code, ChatGPT (Codex) and Antigravity, each only when installed. Its tab
  comes by itself once a plan is signed in to. A signed-out Antigravity is no longer started (it would open a
  sign-in page): its card says how to sign in. Turned on but not installed now, it stays listed in Settings →
  AI Usage and on the page, saying how to bring it back, and its numbers return by themselves.
- **Your choices stay yours.** Isle never changes a choice on its own. A settings file it can't read is kept
  aside and never saved over, and a value it can't read costs only itself: a list keeps its good items, a number
  comes within its range. An AI's switch stays on when its hook can't go in: its row in Settings and the island
  say why, and Isle connects by itself once that AI's settings file is fixed. A Shelf, clipboard or timer file
  that can't be read no longer costs the files, pictures or lengths it held, and the bug report says so. Moving
  a plan in AI Usage keeps the place of one not signed in now, and a menu saves what was clicked even if the
  list changed while it was open.
- **Holds up under a pile.** A long answer streamed by an AI, a long or damaged settings file, very long
  notification text, song titles or copied links, and a copy of thousands of files no longer slow Isle down or
  hang it at start. A player that reports an odd playback speed no longer keeps the island redrawing. Answers
  from the internet are read up to 8 MB and no further. A part of Isle that stops on an error can start again
  (the clipboard's reader, the Shelf's previews, the assistant, six more) and is noted in the bug report,
  which now names where it stopped. To-dos and reminders hold 200 characters and the list 500 to-dos (full, it
  says so under the field), and one answer of the assistant does at most 20 things, saying so when it was
  asked for more.
- **The assistant's light fades smoothly from the island's edge,** as on GNOME, where it came in three or six
  bands; and the island grows evenly as an answer arrives on 120 and 144 Hz displays too.
- **Nothing in the way.** At rest Isle draws nothing and wakes only to look at Caps Lock while its alert is on
  (not on the lock screen, and a quarter as often while nothing is typed or moved): about 0.1% of one CPU core
  and 15 MB of its own memory, measured in a virtual machine with notifications on. Its program is 4.3 MB.
  Ten seconds after it comes to rest it gives back what drawing kept for itself. With the player open, each tick
  of a song's time draws only the seekbar and its times again, and a long conversation in the assistant draws
  only the messages in sight; at a song's end the player stops drawing. It hides under a full-screen game or video and comes back after; it
  holds no keyboard hook, puts nothing into other programs, and Microsoft Defender finds nothing in it.

### Added

- **Your AI plans in your order, and all at once.** Settings → AI Usage → Order has arrows to say which plan
  comes first on the Usage page. Layout shows them one at a time as before, or all on the page: a line each
  with its limits side by side, or side by side with each one's limits below. Each lays itself out for the
  limits a plan has, one or three.
- **The song's title in the closed island.** Settings → Island → Song title in the island, off by default:
  while a song plays, its title and artist take the clock's place, cut short past 200 px, never moving.
  Paused, the clock is back. From an idea of @ProMaster420's (#69).
- **Switch tabs on hover.** Settings → Island → Switch tabs on hover, off by default: resting the pointer on
  a tab opens its page. (#73) Thanks to @umbrellapeace.
- **Lyrics from NetEase too.** Settings → Alerts → Lyrics from NetEase too, off by default: a song LRCLIB has
  no lyrics for is looked up on NetEase Cloud Music as well, by isled, once per song. Listed in SECURITY.md.
  From an idea of @ProMaster420's (#68).
- **A seekbar that moves with the music.** Settings → Alerts → Seekbar moves with the music, off by default:
  the upper edge of the seekbar's played part rises and falls with the song, its lower edge still, in the player
  and beside the lyrics. It needs [cava](https://github.com/karlstav/cava) installed (the switch says so until
  it is), and runs it only while the open island shows the music and a song plays. (#78) Thanks to
  @umbrellapeace for the idea, and to @ProMaster420, whose cava code (#70) it is built on. With it on, the
  seekbar is white on every look.
- **Seventeen more shapes for the assistant.** Settings → Assistant → Look → Shape: a cat, a bunny, a bull, a
  star, a shield, a rocket, a speech bubble, a light bulb, a brain, a book, a mug, a magnifier, a controller,
  a witch hat, a paint brush, a sprout and a watering can, drawn, lit and animated as the round ones. Colour
  → Natural gives each its own colours (a clay pot with green leaves, a white rocket with red fins, a cat with
  pink ears); any other colour paints it whole, as before. Their outlines are open-bot-avatar's (MIT), by
  Dominik Scholz.
- **Antigravity on the Usage page.** Settings → AI Usage → Antigravity, off by default: a card for each of
  its limits (Gemini, Claude and GPT, Argon), read with the official agy (`agy --print /usage`, agy 1.1.11 or
  newer, which spends none of your quota) only when you open the Usage page, at most every 30 minutes. Listed in
  SECURITY.md. With every plan on the page it is one plan, a limit for each of the three. (#32) Thanks to
  @naufalgholib.
- **The top bar's clock can show the date alone.** Settings → Island → Top bar clock shows → Date only: "Sun 22
  Nov" with no time after it, for when the island's own clock already has the time.
- **Clear Glass.** Settings → Island → Island has a third look: the same glass as Glass, clearer. More of what is
  behind the island shows through, its colours brighter, still blurred; a white page behind it is held dark enough
  for white text to read. (#81) Thanks to @AlphaBeast97, who made it (#82).
- **The island over a full-screen app, at the top edge.** Settings → Island → Reveal in full screen, off by
  default: over a full-screen video or game, the pointer at the top edge of the screen brings the island back,
  and it goes again once the pointer leaves it. Alerts still wait until the app leaves full screen (Settings →
  Alerts → Over full-screen apps shows them over it). (#80, #83) Thanks to @Hazem-Samir and @nitro122 for asking,
  and to @AlphaBeast97, who made it (#84).

### Changed

- **The Timer page sets the whole timer.** More, under Work and Break, turns the page: Work, Break, Long break
  and Sessions, each with − and + or a typed number, and switches for starting breaks and focus sessions on
  their own; ✓ turns it back. − and + dim at their limits, and the sessions before a long break can change
  during a session. Settings keeps only Do Not Disturb while focusing. The same page on Windows.
- **An answer keeps its type as it comes.** An answer written out as you watch is set in the answer's paragraph
  style from its first word: its words no longer shrink, nor the island step, as it grows past a line and a
  half. A short result that comes whole ("Done") keeps the larger type. On GNOME and Windows.
- **A running timer is a ring beside the clock.** The closed island shows the timer as its ring, filling as the
  phase runs (white while focusing, green on a break, dimmed while paused), and no longer counts the time down
  beside the clock: the island is narrower, and is redrawn every few seconds, not every second. On GNOME and
  Windows.
- **More alerts on from the start.** A new song (Settings → Alerts → Music) and a Bluetooth device's battery
  running low are on by default, on GNOME and Windows; turn either off as before. Settings you changed stay.
- **Updates for the right system, in the right order.** Isle's update check and the installer take the newest
  release that has Isle's package for this system, so a fix for Windows alone never asks GNOME to update, nor one
  for GNOME Windows. A release is published only once every system's files are on it; a test version
  (1.9.0-beta.1) is a pre-release, never offered as an update, and one running it is offered the release it led
  to. Settings → About → Download opens the new version's own release.
- **A pill that sits lighter in the bar.** The top bar is 34 px round a pill, as round the notch (it was 36
  px); the pill is 28 px tall in it, its outline fainter.
  Open, it sits 8 px from the screen's top rather than 3, and goes back up as it closes.
- **Large is all of Isle.** Settings → Island → Size → Large made only the open island's frame larger. Now the
  closed island's clock, signs and sides are larger too, in a top bar 36 px tall round it; every page's type is
  12% larger, each page laid out for it; and alerts' type with them.
- **The top bar keeps GNOME's type and spacing.** Isle no longer sets the bar's type or spacing, so other
  extensions' items in it keep their own look. If you had Compact top bar on (the default), the bar's text goes
  back to your theme's, and a bar with the island hanging below it is GNOME's 32 px rather than 26.
- **A closed island that reads at a glance.** With the island inside it the top bar is 34 px rather than 32
  (windows start 2 px lower), the notch 30 px tall in it and a pill 28: the clock is 16 px rather than 15, and
  the cover and signs a step larger, as clear of the island's edge as before.
- **A slimmer island at rest.** The clock alone takes 140 px rather than 144 (152 hanging below the bar, 116
  in a pill), and the cover, the bars, the timer and the assistant sit 24 px from the clock rather than 28. Do
  Not Disturb's moon no longer widens it while there is room. Alerts are 50 px tall rather than 56, their large
  figures a size smaller.
- **Page titles in one size.** Notifications' and Reminders' titles are as large as the Calendar's, and
  Notifications' title and its buttons sit on the page's edges, the last button under the gear.
- **Glass with one edge.** The light along the glass's edge follows the shoulders up to the screen's top; it
  used to run straight up the body's side, a line between the body and each shoulder.
- **A new song comes in softly.** In the closed island the cover and title fade out, the island takes its
  new width, and they fade in; new lyrics on show fade in too. From an idea of @ProMaster420's (#69).
- **Isle's logo in Settings → About**, with its name and version beside it: the new logo, the notch in black glass
  set in a polished bezel, on a deep blue lit from its edges.
- **Settings in clearer groups.** Still six tabs: Island (Look, Clock, Top Bar, Behaviour), Pages (the tabs
  and shortcuts, then the Timer's, Clipboard's, Apps' and World Clocks' own), Alerts (Notifications, System,
  Music, Calendar and Timer, Calls, AI Agents), Assistant, AI Usage and About. Every setting is where it
  was in name and keeps what you chose.

### Removed

- **Compact top bar** (Settings → Island). Isle no longer sets the top bar's type or spacing (see Changed), so
  the switch had nothing left to turn on or off.

### Fixed

- **Glass keeps up with what is behind it.** With Glass and Clear Glass, the glass changed once more a moment
  after the island had opened or closed, as if still matching its background: it is now blurred at the size the
  island opens or closes to, so nothing is made again as the island comes to rest. And what moves behind it (a
  video, a page scrolling) shows through in the same frame, where it came up to 40 ms later at 30 frames a
  second; under the closed island this takes no more work than before.
- **The Notifications page no longer freezes the desktop.** With the page open, a hundred notifications
  arriving held GNOME Shell for 9 seconds and five hundred for four minutes, its memory growing past 2 GB: every
  card was made again for each one. Now a card is added or removed on its own, the newest 50 are built first
  (the next as the list nears its end), and a very long text is cut before it is laid out: a hundred take a
  third of a second. Jumping to the end of a long list goes all the way to the last one.
- **Covers no longer pile up in GNOME Shell's memory.** Every song's cover stayed there until you logged out,
  about half a megabyte each (400 songs: 210 MB), and so did the clipboard's pictures and the Shelf's previews;
  turning Isle off did not give them back. They are drawn by Isle itself now and let go as they change. A cover
  of more than 40 million pixels is not decoded (a small file can claim to be huge), and a broken one is not
  loaded again each time it shows.
- **A switch you turned on stays on.** An AI's alerts were switched off by Isle when its settings file could
  not be read at login; the switch now stays, its row in Settings says why, and Isle connects by itself once
  the file is fixed. Antigravity's card on the Usage page says why it can't be read (signed out, agy not
  installed, the assistant off) where it vanished, and a plan you turned on stays listed in Settings → AI Usage
  while signed out. Moving a plan keeps the place of one not signed in now. Opening Settings never changes a
  setting, and reinstalling after an uninstall keeps your top bar's look.
- **Glass shows the top bar under a pill, not the wallpaper.** With Glass or Clear Glass, the island now and
  then showed the wallpaper's colours where the bar should be: after a change of the glass's tint or between
  Glass and Clear, what it showed sat a few pixels off, and when the overview's layout came late its copy stayed
  empty. Both are placed again as they change.
- **A click beside the closed island reaches the window under it.** Below its shoulders and past its rounded
  corners, about 10 px each side, a click went to Isle. And the island no longer stays open after a press on
  it is dragged off and let go over a window.
- **A long conversation opens at once.** Fifty long messages held GNOME Shell for 2 to 3 seconds as the
  assistant opened and kept about 180 MB after it closed: only the messages in sight are laid out now, an
  answer joining them adds one row, and closing the assistant lets the rest go (under a tenth of a second,
  under 10 MB). A message of more than 8,000 characters shows cut, and copies whole.
- **isled keeps to limits, and cleans up after the AIs.** A to-do's title and a reminder's text hold 200
  characters, the list 500 to-dos and a copy 1,000 files (longer ones kept from before show cut; the Reminders
  field keeps what you typed and says why under it); a clipboard
  picture of more than 40 million pixels is refused before it is decoded. opencode's, Grok's and Codex's helper
  commands that hang are stopped with everything they started when their time runs out, and isled stopping
  ends every AI program it started. Downloaded covers and lyrics are trimmed to the newest 500 songs as they
  are saved, not only when isled starts. One answer does at most 20 things, saying so when asked for more.
- **An answer's lines.** An AI now and then escaped its line breaks twice, and the assistant showed `\n` in the
  middle of its answer; they are line breaks again, on GNOME and Windows, and a path such as `C:\new` is left
  alone.
- The open island no longer logs warnings at startup for the buttons under the gear, nor one about laying out an
  alert's view; a malformed state from isled no longer breaks the conversation.
- **Each AI in its own colour.** On Glass an AI's usage ring and alerts were lifted towards white, so Claude's
  orange showed as a pale salmon; and a logo in its own colour sat on a badge of that same colour. Claude is
  #D97757, ChatGPT #10A37F and Antigravity #3186FF on every look now, and such a logo stands on a grey badge.
- **Glass stays glass in the overview.** With the Glass look, the island lost its blur while the overview was
  up: the search field, the workspaces and their windows showed sharp through it, under what the open island
  said. The overview is blurred behind the island now, as windows are. (#85) Thanks to @nitro122.
- **The volume pop-up no longer flickers with more than one display.** With the pointer on another display,
  Isle left the volume to GNOME, whose pop-up on the island's display went and came back each time another
  pop-up (an external monitor's brightness, say) came between the volume's changes. The volume now shows in
  the island wherever the pointer is, like the brightness since #51, and GNOME's pop-up shows on the other
  displays only, where you may be looking. (#66) Thanks to @Hazem-Samir.
- **The assistant's "Default" model is the one each AI really uses.** Settings → Assistant → Model named the
  model each AI's own list puts first, though Isle answers with the one you picked in that AI itself: your
  `model` in Codex's config.toml, Grok's `[models] default`, and now Antigravity's own pick in its settings
  (before, Antigravity always started on its first model). A model your account can't use is still left out,
  as before: Pi and opencode list some ChatGPT models that Codex no longer offers your account.
- **Every page's last button sits under the gear.** The Calendar's globe, Reminders' +, the Shelf's bin, the
  bell on an empty Notifications page and the output button beside the volume share the gear's middle, down the
  island; they stood a few pixels left of it.
- **The assistant opens more smoothly.** Opening it from the ✦ on a conversation laid the island out three
  times and built every message again before its first frame; now once, the conversation kept as it is.
- **Usage numbers come back sooner after a hiccup.** One failed answer from Claude's or Grok's server left its
  card stale for 20 minutes; it is asked again after a minute, then five, and only then ever later. A plan turned
  off and on in Settings is read at once.
- **A newer Grok's model list is read too**, whichever bullet it puts before each model.
- **The assistant's eyes stay on its body.** As a drop, a ghost, a cloud, a pebble or a capsule, its eyes
  could run past its edge when it looked far to a side or up while hearing a loud voice. They sit a little
  lower or smaller on those shapes now, and stay on it wherever it looks. And as it hops (an answer done, a
  request allowed), the top of its head is no longer cut off.
- **Pinned lyrics stay pinned into the next song.** With "A new song peeks in" on, the next song's alert
  closed the lyrics you had pinned open, and so did the moment between two songs. The alert is left out over
  pinned lyrics (they show the song already), and the pin waits 5 s for the next song.
- **The phone's page no longer says "Can't reach your computer" after one hiccup.** One answer lost on the
  Wi-Fi (as while a large file comes down) was followed by a try that could not succeed in its time, so the
  page gave up with sharing still on. The second try is now answered at once.

### Security

- isled reads dates and times with [jiff](https://github.com/BurntSushi/jiff) instead of chrono, which is no
  longer maintained (RUSTSEC-2026-0543): the clock, the calendar, app usage and the assistant's day all keep
  to your time zone as before, daylight saving changes included.
- Rust crates updated to their latest compatible versions (77 of them: glib and gio 0.22.11, icu 2.4, image
  0.25.10, zbus 5.19 and more), and the build's GitHub Actions to their latest major versions.

### Performance

New features at 1.7.3's weight, and lighter wherever lyrics show. Measured against 1.7.3 in the same GNOME 50
session, the two run in turn, six runs each (each dot below is one run; left of 100% is lighter).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/performance-1.8.0-dark.svg">
  <img alt="Every benchmark run of 1.8.0 as a share of 1.7.3's median, one row per measure" src="docs/images/performance-1.8.0-light.svg">
</picture>

| | 1.7.3 | 1.8.0 |
|---|---|---|
| At rest: GNOME Shell CPU a minute, isled wakeups a minute | 81 ms, 2 | 82 ms, 3 |
| Opening the island: CPU, slowest frame | 82 ms, 1.90 ms | 82 ms, 2.10 ms |
| Closing the island: CPU, slowest frame | 58 ms, 1.65 ms | 60 ms, 1.73 ms |
| Switching pages: CPU | 46 ms | 44 ms |
| Widening to the lyrics and back: CPU | 102 ms, 84 ms | 104 ms, 66 ms |
| Lyrics playing, 10 seconds: CPU | 630 ms | 509 ms |
| Frames lost to a slow frame, in 66 openings, closings and page switches | 0 | 0 |
| 50 openings and closings: actors left behind | 0 | 0 |
| isled memory | 11.3 MB | 11.3 MB |

- The seekbar's wave runs cava only while the open island shows the player and a song plays; its frames, about
  60 a second, are drawn only then, its loudest band worked out once a frame. With the wave off (the default),
  nothing of it runs.
- The open island's bars rest while you're away, as the closed island's do.
- Glass is blurred once as the island opens, where it was blurred again for each pixel of its bounce (8 to 11
  sizes an opening, now 2): opening on Glass takes about 18% less CPU.
- The assistant's answer grows the island without bouncing past each line, and streaming one takes about 30%
  less GNOME Shell CPU on Glass; frames late because of a slow one, over three answers: 6 before, none now.
- isled reads a streamed answer only as far as the island shows it: a 40,000-letter answer costs it 0.3 s of
  CPU where it cost 3.7 s, and it tells the island of a 1,500-character answer 93 times, not 378.
- Every animation still runs at 60 fps, with no frame lost to Isle.
- Windows, its first release, so with no version before it to measure against. In a virtual machine with no
  graphics card (so Windows draws on the processor, which a real PC's graphics card does instead): at rest under
  0.2% of one core and 15 MB of Isle's own memory (13 MB until it is first opened); a song playing, the island
  closed, 0.05%; a drawing takes 1.6 ms (3.8 ms for one in 20), well inside a 144 Hz display's 6.9 ms.
- Windows, in the same virtual machine: with the Music page open and a song playing, 4% of a core where it
  took 11%, and 23.5 MB where it took 36 (each tick drew the whole island four times a second; it draws the
  seekbar's strip now). With a long conversation open, a frame of the assistant takes 3 ms to draw where it took
  10 to 25. A hundred openings and closings leave memory where it was (17.2 MB), and no handle or thread more.
- Windows: while the island opens, closes or grows, each frame hands the compositor only the part of the island
  that changed, and the window's shape is set once per motion rather than each frame (each set makes Windows take
  the window anew). In the virtual machine the compositor still dropped 21–27% of the frames while the island
  moved, drawing on the processor as it does there.

## [1.7.3] - 2026-11-18

Put the tabs in your own order, Pi in the voice assistant, the clock where you want it, lyrics you can pin
open, and a top bar whose colour you can leave to another extension. The lyrics no longer stutter the first
time they show. To update: click Update on the new-version alert (or Settings → About → Update), then log out
and back in.

### Added

- **Put the tabs in your own order.** Settings → Island → Pages has arrows on each page to move its tab left
  or right; the open island follows at once, and Ctrl+1–9 and Ctrl+Tab go by the new order. Reset Order puts
  Isle's own order back, which stays the order until you move one. The Call tab still comes first.
- **Pi in the voice assistant.** [Pi](https://pi.dev) answers with the providers you signed in to in Pi (or
  an API key), with the model your Pi uses or one picked in Settings → Assistant. Isle runs it with no tools,
  extensions, skills or context files of yours, and keeps its conversations apart from yours. It has no web
  search. Signed in to ChatGPT in Pi, it offers only the models that account can use, as Codex lists them. (#64)
  Thanks to @manuel-rtsch.
- **The clock where you want it.** Settings → Appearance → Clock in the island, on as before: off, the closed
  island keeps its size with nothing in it. Clock in the top bar (off by default) adds Isle's own clock at the
  left or right end of the bar, showing the time, the day and time, or the date and time; a click opens the
  Calendar. It never moves another extension's items, and gives way while that side of the bar has no room
  for it. (#62) Thanks to @KYawCharles.
- **Pin the lyrics open.** A pin beside the song's title in the lyrics keeps the island open on them while
  you work, the pointer away. Off until you press it; it lets go when the island closes, when you press it
  again, when the song or the lyrics go, and when an alert comes, so nothing waits behind it. (#62)
- **Leave the top bar's colour to another extension.** Settings → Appearance → Colour the top bar, on by
  default. Off, Isle no longer sets the bar's colour, transparency or text colour, so a theme or another
  extension (Simple Taskbar, say) keeps its own; Isle still sizes the bar round the island. (#63) Thanks to
  @nitro122.

### Fixed

- **A clock moved by another extension shows again.** With an extension that moves GNOME's clock to the left
  or right of the top bar, Isle still hid it there and kept it as wide as the island, leaving a wide empty
  gap. Isle now leaves that clock as the other extension has it, and keeps the island's room itself.
- **A command's card no longer shows "Running" long after it finished.** Closing the island while the
  assistant ran a command, then opening it again by typing, kept the card as it was when the island closed
  ("Running · 0:01"), though the command had ended and the assistant had answered. The card now shows the
  command as it is.
- **The assistant hears how a command went in its last step.** When the AI's final answer also ran a
  command, it was always told "Not all of that worked" afterwards, even when the command succeeded.

### Performance

New features, and no heavier: the lyrics no longer stall the first time they show, and the rest is as light as
1.7.2 or a little lighter. Measured against 1.7.2 in the same GNOME 50 session, medians of six runs each (each dot
below is one run; left of 100% is lighter):

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/performance-1.7.3-dark.svg">
  <img alt="Every benchmark run of 1.7.3 as a share of 1.7.2's median, one row per measure" src="docs/images/performance-1.7.3-light.svg">
</picture>

| | 1.7.2 | 1.7.3 |
|---|---|---|
| At rest: GNOME Shell CPU a minute, isled wakeups a minute | 237 ms, 6 | 180 ms, 4.5 |
| Opening the island: CPU, slowest frame's work | 268 ms, 5.6 ms | 250 ms, 5.2 ms |
| Closing the island: CPU | 185 ms | 186 ms |
| Switching pages: CPU | 137 ms | 133 ms |
| Widening to the lyrics and back: CPU | 312 ms, 257 ms | 302 ms, 256 ms |
| Lyrics playing, 10 seconds: CPU | 2127 ms | 2121 ms |
| The first lyrics after a song changes: slowest frame\* | 140 ms | 42 ms |
| Frames lost to a slow frame, in 66 openings, closings and page switches\* | 7 | 2 |
| 50 openings and closings: actors left behind | 0 | 0 |
| isled memory | 11.8 MB | 11.8 MB |

\* Three runs each: measured from this release on.

- The lyrics no longer stutter the first time they show for a song. The island lays them out ahead, unseen, in a
  quiet moment while it is open on the player, never while it grows or shrinks; before, the widening to the
  lyrics did it in the frames it animated.
- The music bars in the player and beside the lyrics move on one shared timer, not one each, so they ask for
  one redraw a tick between them.
- Switching between the player and the lyrics no longer refreshes the whole player, only the parts that change.
- Every animation still runs at 60 fps. All other differences above are within run-to-run noise.

## [1.7.2] - 2026-11-13

The voice assistant hears you again on newer PipeWire, the arrow keys choose in the clipboard, opencode 2 shows
your own models, GNOME's calendar no longer gets stuck open, and the assistant's glow is smoother. To update:
click Update on the new-version alert (or Settings → About → Update), then log out and back in.

### Changed

- **Every AI thinks at medium.** Claude Code, Codex, Grok, opencode and Antigravity all answer at medium effort,
  the same for each and not a setting (Codex and Grok thought at low before; Claude and opencode as their own
  settings had it). Where a model has no medium, it thinks as that model does by default. Antigravity lists each
  effort as a model of its own: Settings now offers each of its models once, at medium, and a pick at another
  effort moves to its medium.
- **A smoother glow round the assistant.** The light round the island while the assistant listens or waits for
  an answer looked rough at its edge: the round corners stepped in blocks of two pixels, the fine line of light
  along the edge was blurred, and the light fell inwards in visible steps. The edge, the fine line and where the
  light is cut to the island's shape are now worked out for each pixel, as sharp as the island's own edge; the
  light falls inwards in one smooth gradient, and a touch of noise keeps its shades from banding. Its colours,
  brightness and motion are as before. (#60) Thanks to @danielopensource.

### Fixed

- The one-line install stopped at the first time GitHub timed out ("curl: (22) The requested URL returned error:
  504", then "the download failed"). It now asks again a few times when GitHub times out or is busy for a moment,
  and still gives up at once when GitHub says to come back much later. An update from Settings runs the new
  version's own installer, so updates get this from the next version on.
- The voice assistant heard no speech on some systems (Fedora 44 among them): every recording came out as loud
  noise, "heard no speech: loudest -4 dB, the room -5 dB" in isled's log. Since PipeWire 1.4, pw-record writes a
  sound file unless asked for bare samples, and Isle read that file as samples. Isle now asks for bare samples
  where pw-record can (`--raw`, PipeWire 1.4 and newer); older PipeWire, as on Ubuntu 24.04, gives them anyway.
  (#59) Thanks to @KYawCharles for finding the cause.
- The Clipboard opened from its shortcut (Super+V) did not let ← → choose a card: the search field took them for
  its cursor. ← → ↑ ↓ and the keypad's arrows now choose a card, also among those a search shows, and Enter
  pastes it. (#56, #57) Thanks to @AlphaBeast97.
- With opencode 2, the model list showed only opencode's free models: opencode 2 keeps sign-ins in its own
  database, which Isle's separate opencode never saw. Isle now shares your API key and OAuth sign-ins with it
  through opencode's own `auth export` and `auth import`, removes from it one you removed, and hands back a
  sign-in opencode renewed during a request; see SECURITY.md. With opencode 1.x nothing changes. (#52, #54)
  Thanks to @AlphaBeast97.
- Settings → Assistant → Model listed opencode models that no longer existed and missed new ones: Isle's
  opencode 1.x kept a copy of opencode's model catalog it never fetched again. A copy a day old is now
  refreshed (from your own opencode's when that is newer, else fetched as opencode does).
- Signed in to OpenAI in opencode with a ChatGPT account, Settings offered OpenAI models that account cannot use
  ("The 'gpt-5.5' model is not supported when using Codex with a ChatGPT account"). It now offers only those
  Codex lists for the account, when Codex is signed in too. Any model an AI refuses is left out of the list for
  a week, then offered again.
- With opencode 2, the model list missed free models whose id does not end in "-free" (Big Pickle) and named the
  rest by their ids. It now takes opencode's own names and prices.
- GNOME's own calendar could open while Isle hid the clock, and then never close: with a top bar menu open,
  ← → (Ctrl+Alt+arrows too) or the pointer moving along the bar went on to the hidden clock's menu. On GNOME 51
  the calendar then stayed on screen until Isle was turned off and on. The hidden clock's menu is now left out of
  the bar's menus, so they pass it by, and anything else opening it has it closed before it shows; with Isle off,
  or the island on another display, the clock and its calendar work as GNOME has them. (#61) Thanks to @Eisiem.
- Logging out with Isle on left a warning in GNOME Shell's log ("Object Gjs_src_island_Island … has been already
  disposed"): windows closing as the shell shut down still asked about the island it had just taken. Isle no
  longer follows them once the island is gone.

## [1.7.1] - 2026-11-07

With more than one display, the brightness shows in the island instead of a flickering popup. To update:
click Update on the new-version alert (or Settings → About → Update), then log out and back in.

### Fixed

- With more than one display, changing the brightness while the pointer was on another display showed GNOME's own
  brightness popup on the island's display, flickering as GNOME showed and took it back display after display. The
  brightness of the island's own display (a laptop's screen) shows in the island, wherever the pointer is;
  another display's brightness shows in GNOME's popup on that display. The volume is as before: with
  the pointer on another display, GNOME's popup shows on every display. (#51) Thanks to @Hazem-Samir.

## [1.7.0] - 2026-11-06

A new glass look, a pill-shaped island, a Large size, the date beside the clock, a shortcut for every page,
Bluetooth battery alerts with a Devices page, and the island on every display. Super+V opens Isle's calendar
again, and the island does less work while it moves than in 1.6.0. Tested on GNOME 46 to 51 (Ubuntu 24.04 to
26.10, Debian 13, Fedora 41 to 45, Arch). To update: click Update on the new-version alert (or Settings → About →
Update), then log out and back in.

### Added

- **A pill-shaped island (#42).** Settings → Island → Appearance → Shape → Pill: the island floats free of the
  top of the screen, round all over: 30 px tall and centred in the top bar (which grows to 36 px round it), just
  below the bar, or 8 px from the top of a display without one. Alerts and the open island grow down from it,
  with the same spring. The notch stays the default.
- **A large island (#39).** Settings → Island → Appearance → Size → Large: the open island 720 px wide instead of
  600, and every page 210 px tall instead of 150, each laid out for the room: more notifications and reminders
  at once, a larger month, cover and timer ring. The text keeps its size.
- **The date beside the clock (#38).** Settings → Island → Appearance → Show the date: "Fri 6" before the time on
  the closed island. It makes way for music, a call or the timer. Off by default.
- **The island on every display.** Settings → Island → Appearance → Display → All displays: every display shows
  the closed island and each alert as it comes; pointing at one brings the island there, to hold the alert or open
  as usual, and it goes back to the display in use once closed. With a window full screen on one display, alerts
  keep showing on the others (and over it too, with Over full-screen apps on). Auto-hide works on each display on
  its own. Thanks to @jvspier.
- **Low battery on Bluetooth devices (#49).** Settings → Island → Alerts → Bluetooth battery: when earbuds, a mouse,
  a keyboard or a controller gets down to 20%, 10% and 5%, the island says so as it does for the laptop, a red
  ring round the device's icon with "Low battery". Once per level, each device on its own, and again after it has
  charged more than 5 points above that level. It shows during Do Not Disturb, like the laptop's. Off by default.
- **Devices page (#49).** Settings → Island → Pages → Devices: a card for each connected Bluetooth device, with its
  icon, its name and "Connected" (or "Low battery"), its battery and level, green, or red when low. Up to three, a
  row each from the top of the page; from four, two side by side. The tab shows only while a device is connected.
  It uses the levels your devices already report: nothing is checked over and over. Off by default.
- **A shortcut for every page.** Settings → Island → Shortcuts gives any page a shortcut of its own (none at first)
  and lists Super+V on the row of the page it opens. A shortcut already used by GNOME, by your own custom
  shortcuts or by Isle is refused, saying by what. A × beside a shortcut takes it off, Super+V too; pressing
  Super+V in the shortcut sheet of the Shelf's or the Calendar's row gives it back. In the island opened from the
  keyboard, Ctrl+Tab and Ctrl+Shift+Tab change page and Ctrl+1 to 9 pick a tab.

### Changed

- **Super+V opens the Calendar page by default** (it opened the clipboard history). To keep the clipboard
  history on Super+V: Settings → Island → Shortcuts, click the Shelf's row and press Super+V. A choice you made
  before is kept.
- **New glass.** The clear end of the Glass slider (Settings → Island → Appearance) is clear glass with a thick
  edge, no longer a flat dark smoke: what is behind the island keeps its shapes and colours, lightly blurred and a
  little darkened; near the edge the glass bends what is behind it, with a thin rainbow, and the edge catches the
  light, brightest at the top left. White text stays clear on it: about 15:1 over a dark wallpaper and 9:1 over a
  white page. Along the slider it settles smoothly into the dark end, which is exactly as it was.
- Auto-hide slides the closed island up into the top edge and back down, instead of fading it.
- The Shelf's file window looks the same whatever GTK theme is installed: a theme in `~/.config/gtk-4.0` could
  draw a coloured square frame around the island while a file was dragged in, and turn each file's × into a wide
  square.

### Fixed

- **Super+V did nothing** when set to "GNOME's calendar and notifications": GNOME skips its own calendar menu while
  Isle hides the clock. That choice is gone; Super+V always opens Isle (the Calendar page, or the clipboard history
  if you prefer), those who had picked it get the Calendar page, and with the page it opens turned off it opens the
  other one instead of nothing. It stays GNOME's own shortcut (Super+M too): Isle adds none of its own. (#50)
- The closed island coming back from auto-hide is centred again and shows all of itself: what it showed was left
  where it was before it hid, off-centre once its width had changed meanwhile (the time, a song), and a fade cut
  short could leave it half there. (#40)
- **opencode 2** works: its models are listed and requests answer (#44), and Isle deletes its own conversations
  without starting opencode's background service on a port you may be using. Thanks to @AlphaBeast97.
- The Shelf's Files tab no longer flickers as it opens: the files no longer pop in again (only a file just dropped
  does), their names, × and icons no longer change or move a pixel a moment after opening, and the names break
  before the extension ("MuriSugi12." over "txt").
- The Shelf's file window can no longer freeze while a shelved file sits on a network mount that went away.
- The Shelf's bar keeps its height when Super+V opens it with the search field: the tabs and filters grew taller
  with the field and the cards shorter.
- With the top bar moved to the bottom of the screen by another extension, the closed island on the main display no
  longer shows as a square black block at the top. It hangs from the screen's top edge with rounded corners, as on
  a display without the bar, and Isle leaves that bar's colour and height alone, so it matches the extension's bars
  on the other displays. Thanks to @jvspier.

### Performance

More features, and no heavier: lighter while the island moves, and still nothing at all at rest. Measured against
1.6.0 in the same GNOME 50 session, medians of three runs:

| | 1.6.0 | 1.7.0 |
|---|---|---|
| At rest: redraws, Isle's CPU and wakeups, isled's CPU and D-Bus traffic | none | none |
| An alert waiting under a pointer that isn't moving | about 4 wakeups/s | none |
| Opening the island: CPU, slowest frame's work | 245 ms, 14.2 ms | 222 ms, 9.3 ms |
| Closing the island: CPU | 190 ms | 164 ms |
| Switching pages: CPU | 100 ms | 96 ms |
| 50 openings and closings: actors left behind | 0 | 0 |
| isled memory | 10.1 MB | 10.3 MB |

- With the Glass look, opening and closing take 11 to 18% less work than before this release's changes, and the
  auto-hide slide about a third less: the blur behind the glass is no longer made again every frame as the island
  moves, only the shape cut from it.
- Every animation runs at 60 fps. The new auto-hide slide is longer than 1.6.0's fade, so it costs a little more
  (26 ms against 18 ms of CPU per slide), still well under a frame's work at a time.
- The glass edge and its rainbow are worked out in the same pass as the blur: the new glass costs no more than the
  old one.

## [1.6.0] - 2026-11-03

Send files between the Shelf and your phone, auto-hide, alerts over full-screen apps, a black top bar beside
your windows, and opencode in the assistant. Calls, music and notifications behave better too. To update:
click Update on the new-version alert (or Settings → About → Update), then log out and back in.

### Added

- **Send files to and from your phone (#28).** In the Shelf, open Files → Phone and scan the QR code with
  your phone's camera. A page opens in the phone's browser (any phone, nothing to install) where you can save
  the Shelf's files and send photos and files to the Shelf. The island asks before each phone gets in, with a
  4-digit code the phone shows too. Sharing works only on your own network, behind a secret link, and stops
  by itself after 10 idle minutes, when you press Stop, lock the screen, or the network changes. A violet dot
  on the closed island shows while you share. If a firewall (ufw) blocks phones, the island shows the one
  command that lets them in. See SECURITY.md.
- **Save to Downloads.** Files the Shelf keeps itself (from your phone, or a copied picture) have a ↓ button
  that saves a copy in your Downloads folder. It never overwrites a file you have.
- **Auto-hide (#19, #22).** Settings → Appearance → Auto-hide: Always (after the pointer leaves it for a few
  seconds), With the top bar (when another extension hides the top bar), or Beside windows (while a window is
  maximized or reaches the top). Alerts, the open island and the assistant still show. Point at its place in
  the top bar to bring it back. Off by default. Based on Ashish Ranjan's pull request #20, thank you!
- **Alerts over full-screen apps (#22).** Settings → Alerts → Over full-screen apps: notifications, calls and
  timers show over a video or game, then the island hides again. Off by default.
- **Black top bar beside windows (#26).** Settings → Appearance: with a see-through or grey top bar, the bar
  turns black while a window touches it (maximized or tiled to the top), so a bright wallpaper doesn't
  distract you while you work. Off by default.
- **opencode in the assistant (#4).** The fifth AI, found by itself once opencode is installed; pick it in
  Settings → Assistant. The Model list only offers what your opencode can use: the models you used last (the
  last one is the default), those of each provider you signed in to with `opencode auth login` (for example
  GPT with your ChatGPT account), OpenCode's free models, and your Zen or Go plan's. opencode runs in Isle's
  own folders and can't run commands, change files or read your files: like the other AIs it only answers,
  and anything that changes your computer waits for you to press Run. Needs opencode 1.4.8 or newer. There is
  no usage card for it, as OpenCode has no way for apps to read a plan's usage.

### Changed

- **Notifications show more of their text (#29).** Up to three lines under the title, instead of one line cut
  short. Click one to read it all.

### Fixed

- **Calls (#35).** Only a real call shows as a call: a call app (WhatsApp, Telegram, Discord, Zoom, Slack,
  Teams…) or a browser on a call page (Meet, Zoom, Teams…). Dictation, voice assistants, and apps that record
  their own sound (Swiftify's equaliser, visualizers) no longer show a green phone. The call preview shows the
  right window.
- **Music (#36).** A video or voice note in a browser tab (WhatsApp Web, X, YouTube) no longer stays in the
  closed island after it ends. Once it's over, or paused for a minute, the island goes back to the clock, or
  to the song paused in your music app. Songs paused in a music app stay as before. The Music page also has a
  × to hide something paused until it plays again.
- **Notifications.** Every notification can be removed with × or Clear, as in GNOME. One an app keeps (a
  recorder's "Finish Recording") couldn't be before. Turning Notifications off in Settings also removes the
  ones already in the island.
- **Glass (#31).** With the Glass look and a see-through top bar, the bar no longer flickers with Blur my
  Shell's panel blur.
- **Shelf.** Opening the Shelf with files in it no longer shows their names doubled, as if bold, for a moment.
- **Assistant.**
  - Antigravity (agy 1.4 and later) shows as signed in again, with all its models in Settings.
  - When the assistant doesn't catch what you said, the log now says why (#37), without your words. See it
    with `journalctl --user -u isled`.
  - An AI agent's switch in Settings no longer turns itself off at login.
  - Turning the assistant off or on with the island open resizes it at once.
- **Settings.**
  - Changing the clock format updates the Calendar and Usage pages at once.
  - Drop-down choices show in full, nothing is cut in a narrow window, and Settings updates when something
    is changed elsewhere.
  - Rows that don't apply (clipboard history with the Shelf page off, the shortcut with the assistant off)
    are greyed out.
  - "You're up to date" only shows once GitHub has actually answered.
  - Reset all settings resets the timer's lengths too.
- **Uninstall** also removes Isle's folders for Grok and opencode and its other leftovers.

### Performance

As light as 1.5.3. Measured on GNOME 51 with an Intel GPU, the same 22 actions (opening and closing the
island, tabs, lyrics, the assistant, alerts, the Shelf), and each closed island at rest:

| | 1.5.3 | 1.6.0 |
|---|---|---|
| Drawing work per frame (p95), Black | 4.23 ms | 4.58 ms |
| Drawing work per frame (p95), Glass | 4.29 ms | 3.43 ms |
| GNOME Shell CPU while the island works, Black | 17.7 % | 16.2 % |
| GNOME Shell CPU while the island works, Glass | 17.6 % | 14.7 % |
| Closed island with the clock | 4–6 frames a minute | 4–6 frames a minute |
| Closed island with a timer | 62–64 frames a minute | 62 frames a minute |
| isled at rest | 0 wake-ups a minute, 4–8 MB | 0 wake-ups a minute, 4–9 MB |
| isled sharing with a phone connected | – | 16 wake-ups a minute, 0 % CPU, about 9 MB |
| Memory after 100 opens and closes | no leak | no leak |

A few tenths of a millisecond or a point or two of CPU either way is within what one run differs from the
next. What keeps 1.6.0 light:

- Phone sharing runs only while you share: no server, port or timer otherwise, and it stops by itself after 10
  idle minutes. The phone's page asks for news once every 25 seconds and does nothing else in between.
- Auto-hide listens to the window signals Isle already had, with no timer while it is off; the black bar
  beside windows watches windows only while it is turned on.
- Call detection asks PulseAudio once per new stream, shared with the privacy dots, never on a timer.
- opencode runs only while it answers, like the other AIs.

## [1.5.3] - 2026-11-01

A quick fix for 1.5.2's clock. To update: click Update on the new-version alert (or Settings → About →
Update), then log out and back in.

### Fixed

- The island's time no longer shows with the wrong sizes after the clock's format changes while it shows (Settings
  → Appearance → Clock, or GNOME's own 12/24-hour setting): "01:57" could come with its last digit small, or
  "1:57 AM" with a full-size AM, until the next minute. The time and its AM or PM are now two labels, each
  with its own size, in the closed island and the open island's header (#25).

## [1.5.2] - 2026-11-01

Sharp clipboard pictures, AM/PM and a 24/12-hour choice for the island's clock, and Glass no longer makes
apps flicker beside Blur my Shell. To update: click Update on the new-version alert (or Settings → About →
Update), then log out and back in.

### Added

- With a 12-hour clock, the island's time shows AM or PM beside it, a little smaller, in the closed
  island and the open island's header (#25). A Clock choice in Settings → Appearance picks 24-hour
  (20:40) or 12-hour (8:40 PM) for every time Isle shows, or follows GNOME's clock as before.

### Fixed

- Clipboard images are sharp on their cards, also on a 200% display (#24). Thumbnails are made for
  the card's shape at twice its pixels, and a screenshot too small or thin to fill the card (a 1913×56
  strip, a small icon) shows at its own pixels in the middle instead of blown up into a blur. Images
  copied with an earlier version get the new thumbnails by themselves shortly after Isle starts.
- With space below the island (Settings → Appearance), the top bar keeps its height and the closed
  island is a little shorter instead, so the bar's other buttons and icons stay centred (#14).
- A right or middle click on an empty part of the top bar no longer leaves a maximized window following the
  pointer (#27). GNOME 50 and later start that drag with any button; while Isle is on, only the left button
  drags a window down from the bar again, as before GNOME 50.
- The assistant's command card shows whole, with its Run and Deny buttons: after a long run of steps it
  could slip below the island's edge. Beside a card the oldest steps give way (all of them stay in the
  conversation), and each step reads as one plain line, without bold or code marks.
- With the Glass look, apps under the island no longer flicker when Blur my Shell blurs them (its
  "liquid glass" and other pipelines) (#23). Glass copies only an app's own picture to blur behind the
  island, not what other extensions add to its window.

### Performance

As light as 1.5.1 or lighter. Measured on GNOME 51 with an Intel GPU, the same 60 actions three times each
(opening and closing the island, tabs, lyrics, the assistant, alerts, the Shelf), and a minute of each closed
island at rest:

| | 1.5.1 | 1.5.2 |
|---|---|---|
| Drawing work per frame, Black | 3.16 ms | 2.49 ms |
| Drawing work per frame, Glass | 3.42 ms | 3.25 ms |
| GNOME Shell CPU while the island works, Black | 24.2 % | 19.7 % |
| GNOME Shell CPU while the island works, Glass | 25.2 % | 24.4 % |
| Missed frames at 60 Hz, all actions | 9–10 | 9–10 |
| GNOME Shell CPU, closed island with the clock | about 1 % | about 1 % |
| isled at rest | 0 wake-ups a minute, 4–8 MB | 0 wake-ups a minute, 4–8 MB |
| Memory after 100 opens and closes | no leak | no leak |

A point or two of CPU either way is within what one run differs from the next. What keeps 1.5.2 light:

- Glass copies only the picture of the apps that are under the island, not the rest of their windows, so it draws
  less and never sets off another extension's effects a second time.
- Clipboard thumbnails are made by isled on a thread of their own, never in GNOME Shell. They are made once for
  the card's size, so GNOME Shell holds no bigger picture than the card shows; those from an earlier version are
  made again only once, one at a time, 15 seconds after Isle starts.
- AM/PM is part of the clock's own text, redrawn only when the minute changes; the clock choice adds no timer.
- The assistant's card and steps are measured once per change; the steps that give way are only hidden.
- As in 1.5.1, isled sleeps while nothing needs it, and the music bars rest while you are away from the computer.

## [1.5.1] - 2026-10-31

A tidier closed island that fits what it shows, Glass made new with a slider from clear to dark,
lyrics that stay in time for the whole song, a smoother and lighter island, typed timer lengths (thanks
to @Ashishranjan980), and many fixes. To update from 1.5: click Update on the new-version alert (or
Settings → About → Update), then log out and back in.

### Added

- With the island inside the top bar, a little space now stays below it, so it no longer touches
  maximised windows (#14). It is on by default; Settings → Appearance → Space below the island
  turns it off for the earlier look.
- Scrolling or swiping over the open island's tabs changes the page again: one page a swipe or wheel
  click, stopping at the first and last page. Scrolling over a page's own content (lists, lyrics,
  calendar) still never changes the page (#13).
- The timer's Work and Break lengths can be typed: click the minutes, type a number, and Enter or a
  click elsewhere keeps it (Esc restores the old length). Thanks to @Ashishranjan980.
- With the timer as the closed island's only activity, it shows its time left beside the clock:
  dimmed while paused, green on a break (#17).
- With two activities at once, the closed island shows each as one small sign, one on each side of
  the clock (a song's cover, a call's phone, the timer's ring), with the privacy dots beside them, all
  in the one island; anything more is in the open island.

### Changed

- The closed island is as wide as what it shows: its signs sit evenly at both ends, as far in as from
  its top, the clock stays exactly centred (the Do Not Disturb moon sits before it), and it grows or
  shrinks with its content instead of stretching to a fixed width.
- During a call the closed island shows the green phone and the time; the call's length is on the
  Call page.
- The Focus page is called Timer, in its tab, in Settings and in the Pages list; the phase inside it
  still reads Focus (#17). Its lengths hold still from Start until Reset, so a session can't change
  part way.
- Glass is new: clearer and calmer, an even frosted look over light pages, gentle colour over bright
  wallpapers, a clean dark closed island, a soft lit edge, and every button, row, field and alert made
  of the same glass. Toggles that are on take your accent colour; grey text reads better over bright
  windows. Glows follow the island's shape on Black and Glass alike. Your Glass setting from 1.5
  carries over.
- A Glass slider in Settings → Appearance runs from clear glass to dark smoked glass, as GNOME's own
  blurred menus: what is behind dimmed, its colour kept, never a flat grey. Its buttons, rows and
  fields follow it. Rows, cards and fields are plain fills, never outlined boxes, on Black and Glass
  alike.
- The open island's pages have the same room on every side, rows and columns line up across each
  page, and buttons and switches come in one size each. Super+V moved to Clipboard History and the
  privacy dots to Appearance in Settings.

### Performance

Smoother and lighter. The island's shape and the assistant's light are drawn on the graphics card
rather than redrawn each frame, the island widens in whole pixels so text stays sharp, lyrics draw
only the lines in view, the Shelf and Notifications are ready before you switch to them, and isled
sleeps while nothing needs it. Measured on GNOME 51 with an Intel GPU, before and after:

| | 1.5.0 | 1.5.1 |
|---|---|---|
| Opening lyrics, slowest first frame | 47–50 ms | 14–16 ms |
| GNOME Shell CPU while a song plays | 15–17 % | 13–14 % |
| Opening the Shelf or Notifications the first time | 40–54 ms | 7–20 ms |
| Missed frames at 144 Hz (Glass, one set of actions) | 45–55 | 20–35 |
| Drawing work per frame while the island animates | 0.5–0.75 ms | 0.18–0.29 ms |
| Music bars, drawing per frame | 1.35 ms | 0.9 ms |
| GNOME Shell CPU with the assistant open | 24–32 % | 15–20 % |
| Frames that shimmer while the island widens | 21–36 | 0 |
| isled wake-ups a minute while idle | 6–16 | 0 |
| Memory after 200 opens and closes | no leak | no leak |

### Fixed

- Lyrics stay in time for the whole song: while the island shows the music, Isle checks with the
  player every second, so buffering, ads, seeks made inside the player and speed changes no longer
  leave them ahead or behind, also when a player changes speed without saying so. With the island
  closed, Isle checks nothing (#15).
- The top bar no longer flickers beside the island when Blur my Shell 76 or later is on, and Isle's
  top bar colour works beside it again: Isle now keeps its colour alongside other extensions that
  style the top bar.
- Typing in the island's fields works on GNOME 50 and 51: a click into a field gets the keyboard.
  On GNOME 46, a click outside the island ends typing without opening it again.
- The timer's Resume button is no longer cut to "Resu…", and a typed "180" shows in full.
- The calendar's six-week months fit their page.
- The open tab's name is no longer cut after changing the display's scale while Isle runs.
- A player that stops answering no longer holds up the music in the island, and Isle stops asking a
  player for its position if GNOME Shell goes away.
- The island announces a new version again (since 0.7.0 only Settings → About did).
- Uninstalling stops Isle's background service even where no user service manager runs.

## [1.5.0] - 2026-10-29

A glass look for the island, an Apps page for your screen time (thanks to @Ashishranjan980), events
that go to your real calendar, smoother page switches, and many fixes, among them Zen and Firefox
music keeping its place and a sun or moon on each world clock (thanks to @caffeinepx). To update from
1.4: click Update on the new-version alert (or Settings → About → Update), then log out and back in.

### Added

- Events you add on the Calendar page, or ask the assistant for, go to your real calendar: Google or any
  account in Settings → Online Accounts. A chip in the add field shows which calendar; click it to pick
  another (each account's calendars, or Isle on this computer). Offline or signed out, the event stays in
  Isle instead of being lost.
- World Clocks show by each city whether it is day, evening or night there: a sun, a setting sun or a
  moon, in Isle's own icons. Thanks to @caffeinepx.
- Glass: Settings → Appearance → Island can make the island dark glass instead of black, showing what is
  behind it (windows and wallpaper) blurred, as GNOME's menus look with Blur my Shell, cut cleanly to the
  island's shape. On glass its buttons are see-through, an answer (Allow, Run) takes GNOME's accent colour,
  and the assistant's and the alerts' light keeps to the edge without burning to white. Black stays the
  default, and as it was.
- App usage: an Apps page shows how long each application was in front today, over the last seven days
  or the last 30, most used first. Off until its switch in Settings → Pages is turned on; only then is
  the app in front timed, and its tab shown. Five minutes without input pause it, unless a video keeps
  the screen awake, and locking the screen stops it. Kept only on this computer, for 30 days; Settings
  can clear it. With every page on, the open island grows evenly on both sides to fit its tabs. Thanks
  to @Ashishranjan980.

### Fixed

- Switching pages in the open island no longer stutters the first time after changing the island's
  look, accent colour or text size: the pages are laid out again ahead, out of sight, as after a login.
  A switch now only touches the two tabs that change.
- With Codex as the AI, a request no longer fails with "failed to initialize sqlite state runtime" when
  Isle started two Codexes at once (an answer and the model list) on a new day. And a short command
  ("kunci layar") no longer sometimes waits two minutes to fail: Codex could get stuck writing only
  blank space after the action; Isle now stops it there and runs the answer it wrote.
- The Shelf's Files tab no longer keeps a file's tile after it is removed quickly, nor shows a black box
  the first time it opens: its drag-and-drop window now always draws.
- Music from Zen and Firefox keeps its place: the bar no longer jumps back to the start when they report
  0 while playing, a seek lands where it was made, and a length they drop after a seek is kept. Thanks
  to @caffeinepx. A player that starts the same song over (repeat one), or goes back to its start, is
  followed there, and the next video in Firefox starts from its own start, not where the last one was.
- A call in Google Meet no longer shows as WhatsApp when WhatsApp Web is open in another window: of the
  windows naming a call service, the one showing a call under way (a meeting's code, "call", "meeting")
  comes first, then the one in front.
- Notifications show their app's own colour icon at full size (Ghostty, Chrome), rather than shrunk
  onto a grey badge as if it were a one-colour icon.
- A reminder added with Enter keeps a sharp tick ring: opening, its row no longer squeezes the ring,
  which left it a blurred blob.
- Adding an event: Enter clears the field and shows the event at once, faint until its calendar lists
  it, so a slow server no longer invites a second Enter that added it twice. A line refused (a time
  alone) comes back to the field.
- New events no longer offer, or try, calendars that only read, such as a subscribed holiday calendar.
- An event added while its account's calendar is out of reach (offline, or the network up but the
  server not) is kept in Isle with a ring for its dot, "Offline · syncs once online", and sent there
  once in reach, never twice; before, it could sit in Evolution's own queue and never be sent.
  Deleted in Isle while it was being sent, it is taken out of the calendar too.
- An account's calendar no longer goes missing from the choice for the session when isled asked
  about it while offline, or just as it was opening.
- A time written in four digits, last ("Dinner 1930") or after "jam", "at" ("jam 1800"), is read as
  one; a year ("Reunion 2015") stays in the title.
- As an event is typed, the field shows when it takes place, as it will be read ("8:00 PM",
  "All day"), so a 12-hour clock's "8:00" is seen to be the morning's before Enter. A range on a
  12-hour clock says AM or PM once when both share it ("9:00 – 10:00 AM").
- An empty Shelf says one thing as the island opens, "No files on the shelf", in the island and in
  the drag-and-drop helper alike. The island's own words said the helper was missing (it had
  answered before the island listened) until the helper's other words took over: a blink. Its icon
  and words no longer turn bolder a moment after it opens either: the island alone draws them.
- The Shelf's files grow in with the island as it opens: the drag-and-drop window drawing them came
  in whole while the rest still faded in, and a one-line name and the × moved as it took over. It now
  waits for the island, fades in over the island's own tiles, which match it.
- A video with no title tag (in VLC, for one) shows in the island under its file name, rather than
  "Nothing playing"; and a player stopped since no longer hides a paused song in another.
- Isle says things in plain words: no program names, commands, exit codes or raw errors on screen.
  Voice that isn't set up points to Set up; the assistant's steps name folders and what it checks
  ("Checking what's installed…"), not paths and command lines; a command that didn't finish says so;
  and Settings' update, bug report and AI alert messages say what happened and what to do.
- Logging out on GNOME 51 with alerts waiting no longer leaves errors in the log.
- The Shelf's dashed outline stays the same wide dashes as its drag-and-drop window comes over it (it
  turned to fine dots, a flicker), and flashes as a file lands.
- In the island's fields, the cursor no longer runs into the placeholder's first letter.
- A call in the Discord app shows as Discord, with its window in the preview and Open: its microphone
  goes by its voice engine's name, so it showed as "WEBRTC VoiceEngine" with nothing to open. Isle now
  asks the sound server which app holds the microphone, and never shows an engine's name. A call
  keeps its own app when another app opens the microphone too.
- The Calendar page shows every month's events, keeps today's loaded for the event alerts however
  long the session runs, and opens without reloading: GNOME's own calendar and Isle kept asking for
  different dates, each dropping the other's.
- Claude Code and Codex ask in their terminals at once while Isle can't answer (the screen locked,
  Isle off), rather than waiting minutes for it; Always is offered only where it is kept.
- When Codex turns a request down, the assistant says why rather than waiting until it times out.
- An event, task or reminder the assistant adds is added even when the AI splits its title and time
  (Grok did): it said it was noted, and nothing was.
- Do Not Disturb follows a focus session only while it runs (not while the next one waits to start),
  and stays off for the session once you turn it off.
- A notification that comes while you are away waits on screen, unread, until you are back; an
  "Offline" alert no longer shows after the connection is back.
- Pausing and resuming a video in Zen or Firefox, or changing its speed, keeps its place; the player
  switch offers only players with something to show; lyrics are looked up only when turned on.
- A password stays out of the clipboard history when its password manager quits before clearing it.
- Isle keeps running when a Shelf file sits on a network drive that went offline, and the Shelf keeps
  its files in view while Isle restarts.

### Changed

- While Isle's event alert is on, GNOME's own calendar reminder for the same event no longer comes
  too: it showed as a second alert, and clicked, opened a cramped Reminders window with Dismiss and
  Dismiss All. Only a reminder of the very occurrence Isle alerts of, or did alert of, goes; others
  (an all-day event, a task, a day ahead, a meeting under way, one Do Not Disturb kept quiet) come as
  before.
- The day's events are grey rows with a dot of their own calendar's colour (Google's, holidays'),
  rather than every one tinted blue with a bar down its side.
- isled holds about 10 MB, and no longer grows over hours (it reached 16 MB): big blocks it frees
  (a cover, a download) go back to the system, and its libraries are built for size, as isled
  itself is (isle-whisper's keep full speed).
- The open island changes page only by its tabs: a sideways swipe, or a scroll over a page with no list,
  no longer turns the page by surprise. Lists and lyrics scroll as before.
- Alerts fit what they say, with the same room on every side (12 px round the icon, its corners curved
  round it), rather than a short one sitting in a wide island. Off a black bar they no longer leave more
  room above than below.
- The assistant at work in the closed island is as far from its edge as the song's cover on the other
  side, and a little smaller (17.5 px in the top bar, 19.5 below it), as a solid shape looks bigger than
  a picture.
- Alerts with buttons (a call's Accept and Decline, an agent's Allow) fit what they say too, from a short
  one to 440 px, with small buttons under the words; no more wide empty space beside them.
- The Notifications list shows each notification as a card of its own, its buttons on a line under its
  words rather than crowding them when the pointer is over it.
- Buttons are never cut short: an alert widens for them (up to 560 px), and those that still don't fit go
  on to a line below, in the alert and in the Notifications list. A single button beside words that
  would be cut moves under them, and a notification's words take up to two lines.
- Alerts lit along their edges (an agent's ask, a command to run) keep their buttons clear of the light.
- The island sits centred on its display to the pixel, on every display.
- Lighter: a song playing under the closed island costs GNOME Shell about a sixth of the CPU it did (the
  bars move as before, on a timer rather than through every frame of the display), and so does the
  recording dot.
- The open island's tabs show their icon in lines, and filled for the page that is open; icons are the same
  weight and look the same size side by side, drawn sharp at their own size, and light up more calmly under
  the pointer. The calendar's icon is new, after Lucide's (ISC; see gnome-extension/NOTICE-lucide.txt).
- The button to press is the right one: Allow (not Always) on an agent's ask, and a notification's last
  button only when it doesn't turn something down (Accept, not Decline).
- Shelf files look as they do in Files: a PDF or other document shows its first page whole, made as Files
  makes it when there is no thumbnail yet; files without one keep the theme's icon.
- Bluetooth speakers, game controllers, laptops and tablets get icons of their own; other devices show the
  Bluetooth icon.
- The assistant's light tells what it is doing: while it works, the light running round its edge shines
  brighter, and it brightens a moment as the answer arrives; at rest it glows as before. An agent's ask
  breathes gently a few times while it waits for you, and a done alert lights up once as it shows. A file
  landing on the Shelf flares a little longer.

## [1.4.0] - 2026-10-27

### Added

- Updating takes a click: when a new Isle is out, its alert's Update opens Settings → About, where Update
  downloads it, checks it and installs it (no terminal, no password), then Log Out finishes it. If it
  can't, it says why and offers the terminal command. It goes on if Settings is closed. A .deb, .rpm or
  Arch package install says how to update its package.
- Settings → Island → Pages turns each tab of the open island on or off: Music, Notifications, Focus,
  Reminders, Shelf, Calendar and AI Usage. A page turned off takes what goes with it: Music its song in the
  closed island, its bars and the new-song alerts; Notifications the unread dot; Shelf gives Super+V back
  to GNOME. One page always stays on.
- The AI assistant can be turned off in the same place (and first thing on Settings → Assistant): the ✦
  and Super+I go, and Isle never asks an AI.
- World clocks: the time in other cities, under the day's events on the Calendar page; click them (or the
  globe) for how far ahead or behind each is, and its day when it isn't yours. It's GNOME's own list, the
  one in its calendar menu and the Clocks app; add and remove cities in Settings → Island → World Clocks.
- The top bar beside the island goes from glass to black on a slider, rather than a choice of the two;
  the island itself stays black. Your choice carries over.
- The assistant offers only the models your plan includes, by their full names (Opus 5.5, GPT-6.1-Sol,
  Gemini 3.8 Flash), read from your own account, with your plan's name in Settings. When a plan no
  longer includes the model you picked (a subscription that lapsed), the assistant uses your plan's
  default and says so once; your pick comes back by itself when the plan allows it again. A request
  refused for its model is answered with the default rather than failing.
- Grok (xAI's `grok`) as a fourth AI for the assistant, found by itself once installed and signed in,
  with your plan's models, and its plan on the Usage page (a Free plan's week, though Grok doesn't say
  how much of it is used). It runs in Isle's own folder, kept to answering: no commands or files of its
  own, and none of your Claude Code setup. Thanks to @caffeinepx.
- A notification's alert shows all of its buttons, as GNOME's banner does ("Decline" and "Accept", not
  just the first), and a click does what GNOME's would: the app is told, and the notification goes,
  unless it is one that updates itself.

### Changed

- Codex is listed as "Codex (ChatGPT)": it is how Isle uses ChatGPT, with your ChatGPT plan.
- Plans are named as the apps name them: ChatGPT "Pro" (was "Pro Lite"), as Codex does.
- Claude's Fable models are not offered: in the assistant they would use your usage credits without asking.
- The open island's tabs and its pages line up: the open tab's pill, each page's first and last items
  and the settings icon sit on the same left and right edges.
- Settings → Island → Alerts starts with a Notifications switch, on: apps' notifications in the island.
  Turned off, GNOME shows its own banners (it was "GNOME's notification banners", off).
- Opening, closing and switching tabs do less work: the island's shape is drawn once a frame instead of
  twice, and a tab's name is measured once, so the motion stutters less, most of all on fast displays.

### Fixed

- In GNOME's light style the top bar's icons and text turned dark on Isle's black or glass bar; they stay
  white.
- With the top bar hidden by another extension (Hide Top Bar, Just Perfection), or on a display without
  one, a maximized window such as Firefox covered the whole screen and GNOME stopped drawing the island
  over it: it vanished while still taking the pointer, came back with a website's menu or tooltip, and
  flickered. It is drawn now, as GNOME's own menus and notifications are, while such a window is there.
- Hide Top Bar turned on (or updated) while Isle ran put the bar over the island, so hovering it didn't
  open it while the bar showed. The bar goes back below the island.
- An update that fails part way (a full disk) leaves the installed programs and extension whole, and two
  installs at once (Settings and a terminal) can't mix: the second says so and stops.
- Hovering or clicking a notification alert opens the Notifications page; with that page turned off, it
  opened another one.
- A call's preview showed another window of the browser when the call's tab was in, or moved to, a window
  of its own: it follows the window that shows the call.
- The first Codex request of a day could fail: the daily clean-up could delete Codex's databases while
  Codex was starting.
- Settings listed Codex's models as saved under an earlier plan, offering models the plan no longer (or
  not yet) included; picking one made every request fail.

## [1.3.1] - 2026-10-26

### Fixed

- The Usage page shows your ChatGPT plan and limits as they are now, as Codex's /status does, rather than
  as Codex last logged them: after an upgrade or downgrade it said the old plan (and its old limits) until
  Codex was used again. It asks at most every 10 minutes, or when the page opens, as for Claude.
- Settings → AI Usage lists ChatGPT as soon as Codex is signed in, even before Codex was first used.

## [1.3.0] - 2026-10-25

### Changed

- Alerts go sooner: a notification after 4 seconds, as GNOME's own banner does, and a passing one such as
  "Screenshot captured" after 2.5. Once the pointer leaves an alert it goes 1.5 seconds later, its button
  included, rather than starting its time over. An answer from the assistant stays at most 8 seconds.
- Under the pointer, an alert that the pointer doesn't open (one with a button, such as "Show in Files")
  and an answer from the assistant show a small × on their icon to put them away. It closes them while the keys are with another app, where Esc can't reach the island.
- Do Not Disturb shows as a moon before the time (or a call's or recording's length), whatever the island
  holds beside it. Before, music, a timer or the unread dot hid the moon. The Notifications page says what
  still gets through while it is on.
- An answer from the assistant cut short in its alert says "Click to read more".
- The music bars move about 60 times a second on any display. On a 144 Hz one, music playing costs GNOME
  Shell a third less; everything else moves at the display's own rate.
- Settings → About shows whether Isle is up to date ("You're up to date · Checked today"), or which newer
  version is out, with How to update and Copy command. The switch for checking moved there from Alerts.

### Fixed

- A file on the shelf no longer widens its tile to take up the rest of the row (seen after dropping a
  file in). Every tile keeps its own width, as in the island.
- Resting the pointer on an answer from the assistant holds it to read, with its ×. Before, the island
  opened on its pages (often Music) and the answer was gone.
- With the assistant at work in the background, resting the pointer on the island shows its progress, and
  the island goes back to the background when the pointer leaves. Before, it stayed open and kept the
  keyboard from the app. A click still keeps it open, and Esc puts it back.
- After typing in the island (to the assistant, a to-do), alerts and answers go on time again. If the
  pointer left the island while it had the keyboard, Isle went on thinking the pointer was there, and
  alerts waited for it to leave.
- The Caps Lock arrow comes in smoothly with its alert, rising as it fades in. Before, the badge showed
  empty for a moment, and the arrow then blinked out and back as it settled.
- On GNOME 46, a long answer from the assistant in the background shows again. Cutting it to three lines
  failed there, so the answer never showed and later alerts waited behind it.
- An alert that fails to show no longer holds up the alerts behind it, and if Isle's volume or brightness
  alert fails, GNOME's own shows instead.
- After a fullscreen window, alerts go on time again. As with typing, a pointer on the island when it hid
  was still counted as there.
- Closing the island just as you finish speaking no longer loses the request. It carries on in the
  background, its actions run and its answer comes as an alert. Before, the assistant waited unseen.
- The assistant says "Getting ready…" until the microphone really records, rather than "Listening…" while
  the AI or the speech model is still starting: words said then were lost.
- Asked to switch the power mode, the assistant uses Isle's own switch, and only where power-profiles-daemon
  is missing offers a command that works (`sudo tee`, as sudo does not reach a `>` redirect).
- Asking while the assistant is still answering says so, rather than showing "Listening…" until the last
  request ends. A microphone that sends nothing says so after 4 seconds, rather than listening forever.
- Turning the assistant off while it works in the background stops the request. Before, clicking the
  island did nothing until it ended, up to 10 minutes with a command waiting for Run.
- Updating without a user service manager (no `systemctl --user`) now runs the new isled within seconds.
  Before, the old one went on running until the next restart.
- If part of Isle fails to start, it takes away what it had set up, so GNOME's volume pop-up and the
  assistant's shortcut keep working. Turning Isle off also stops watching notifications it showed.

## [1.2.1] - 2026-10-25

### Fixed

- With Codex, the assistant answers an English request in English: it often replied in Indonesian.
- With Codex, asking for a file to be made ("make notes.txt saying hello") offers a command to run, rather
  than saying it cannot write files.
- When the assistant says it cannot look at the computer or find something without having tried, Isle
  tells it that it can, and it looks before it answers.
- "Switch to Chrome" brings Chrome's window up with Codex, rather than going to the focus timer.

### Changed

- The README shows a new demo of the assistant, a command waiting for Run, the island's pages and an agent
  asking, with a link to the full video.
- The installation guide shows how to install on Arch Linux step by step, and says Isle is not in the
  AUR yet.

## [1.2.0] - 2026-10-24

### Added

- The assistant finds out what is wrong with the computer before it answers, as an expert would: it looks
  at the power mode, battery and its health, Wi-Fi and the network, sound, Bluetooth, logs, temperatures,
  drivers, disks and what is running (only commands that look, run at once; anything that changes the
  computer still waits for Run), then says what it found and offers the fix.
- It can switch the power mode (power saver, balanced, performance).

### Changed

- The assistant talks things through: explanations, discussions, research and what it found out get a full
  answer (with short lists, **bold** and `code`) instead of one or two sentences, it gives its own opinion
  when asked, and it never says it may not look at the computer.
- The assistant's pill moves more smoothly: what comes into it (its steps, a command card, a hint) fades
  in as the island grows to it instead of showing cut off by the edge, and the answer fades in where its
  steps were rather than replacing them in one frame.

## [1.1.0] - 2026-10-24

### Changed

- The Files tab always takes dropped files: when it settled without a later change (its fade cut short),
  its drop window could stay away until the island was opened again.
- With AI usage on, Isle's service no longer reads Codex's logs every minute while the screen is locked;
  it reads them again as it unlocks.
- A typed request that cuts listening short lets the speech model go at once, rather than keeping it in
  memory until the island closes.
- While the assistant runs a command, Isle's service sends its state to GNOME Shell only when something
  shows differently: about once a second instead of two or three times, and never the same state twice.
- Opening the island on a song with synced lyrics no longer eases each lyric line behind the player
  before its first frame, and lyrics out of sight no longer wake Isle at every line: they are set as
  they show.
- The closed island no longer runs fades to the opacity its music bars and clock already have each time
  a song, the timer or a call changes.

### Fixed

- Ticking a reminder off no longer drops a frame as its strike draws: only its title and tick box are
  restyled, not every part of its row.
- Super+I starts listening at once even while the AI is still starting (Codex from cold): the AI starts
  as you speak, so the first words are no longer lost.
- Installing Isle again after uninstalling it keeps the top bar look chosen before, instead of resetting it.
- A new version alert tells those who installed a .deb, .rpm or AUR package to install its new package,
  not to run the install command, and the install guide says how.
- Two clipboard images put in Files within the same second both stay: the second no longer replaces the first.
- On a 200% display without fractional scaling (GNOME 46–49), the island, its pages, the assistant and
  alerts are drawn at the right size.
- Dragging files onto the shelf is smooth: the Files tab no longer blinks while the island opens on it
  (its window went away and came back about ten times), nor jumps as a file comes near (the window grew
  over the whole island and back), and the "Drop here" tile no longer pushes the files aside. A file let
  go anywhere on the island still lands on the shelf, and the island's tabs keep their clicks.
- In the Activities overview the Files tab shows its files instead of an empty tray.
- Maximizing and arranging windows by voice no longer logs warnings on GNOME 49 and later.
- The .deb, .rpm and AUR instructions turn Isle on after logging out and back in, not before: until
  then GNOME Shell does not know the new extension, so `gnome-extensions enable` failed and Isle stayed off.
- Installing Isle again after uninstalling it turns it on: the uninstaller left it on GNOME's list of
  turned-off extensions, which outranks the list of turned-on ones, so it stayed off with no word why.
- `isle-setup-voice base` (or another model named) also picks that model in Settings: before, it was
  downloaded but the assistant went on asking for the one chosen there. Settings offer Tiny (44 MB) too.
- The guide says to run `isled --unhook-all` before removing a .deb, .rpm or AUR package (the AUR
  package says so too), so Claude Code and Codex are not left calling a removed `isled`, and to remove
  Isle with `isle-uninstall` rather than the Extensions app's Remove button.
- With the assistant's AI on Automatic, Settings list the models of the AI it answers with (the first
  you are signed in to), not of the first one installed.
- Settings → AI Usage finds Claude Code and Codex where Isle does: in `CLAUDE_CONFIG_DIR` and
  `CODEX_HOME` when set, and Codex's sessions in Isle's assistant, so "Show AI usage" is no longer
  greyed out while the island shows the usage.
- The installer says when `~/.local/bin` is not on the PATH, and the guide gives Isle's commands
  with that folder (`~/.local/bin/isled --doctor`), so they run where their names alone are not found.
- The one-line install works where `/tmp` is mounted `noexec`: it ran the package's installer from
  there directly, which such a system refuses.
- Installing from source goes on without the shelf's drag-and-drop helper when it does not build (it
  needs Rust 1.92), instead of stopping the whole install.
- The installer no longer stops without a word when isled cannot be set to start with the session; it
  says so and finishes.
- The installation guide and settings descriptions are up to date: the installer's last lines, a
  current version to pin, an `ERROR` state as a bug to report, the link for building from source, and
  the voice assistant's AI as Claude Code, Codex or Antigravity rather than only agy.
- An alert that asks (Allow or Deny from Claude or Codex, Run or Deny from the assistant) or has a button
  (Join, a critical notification's) no longer goes 1.5 seconds after the pointer leaves it: it keeps its
  own time. An agent's ask went back to its terminal, and the assistant's command waited unseen.
- Closing the assistant while its command waits for Run or Deny no longer puts an alert that waited in
  place of that ask: the ask was gone, and the command waited unseen for ten minutes.
- Opening the assistant over an alert puts the alert back in line without answering it: Claude's or
  Codex's ask no longer went to the terminal and then came back with Allow and Deny that did nothing. An
  alert already answered is not shown again when another one replaces it.
- Showing the assistant at work again (a click, or its shortcut, while it answers in the background) no
  longer leaves the alert under it to run out unseen; it shows once the assistant closes.
- When a fullscreen window hides the island, the alert on screen waits until it shows again instead of
  running out unseen (a critical notification was marked read, a reminder gone), and Claude's or Codex's
  asks go to their terminals at once, as asks that come while it is hidden do.
- Locking the screen or turning Isle off sends Claude's and Codex's waiting asks to their terminals at
  once; Codex waited nearly ten minutes.
- A notification keeps text in angle brackets, as GNOME shows it: "Ann <ann@example.com>",
  "Vec<String>" and "a < b > c" lost those words in the island.
- A calendar event's alert that waited (the island open, or a fullscreen window) says how many minutes
  are left when it shows, not "in 5 min" from when it was due, and no longer shows once the event is over.
- Do Not Disturb also holds back the AI plan usage warnings, new song alerts and the new version alert,
  as it does the island's other alerts.
- A notification its app takes back goes from the island at once, also while the screen is shared, rather
  than staying for its whole time.
- A notification updated while it waited its turn shows its new words, not the first ones.
- Run or Deny on the assistant's command alert answers that command only, never a newer one, and Run shows
  "Running" for its moment before the alert goes. A notification's title on several lines shows on one.
- Closing the assistant (Esc, or an answer that types or takes a screenshot) right after an answer in the
  conversation no longer leaves the keyboard taken by a closed island.
- The assistant opened with the shortcut listens in the pill again instead of showing the conversation
  left open last time, and no longer switches to typing once it answers.
- The assistant reopened at work from the closed island closes again with Esc or a click elsewhere, and
  Enter or Esc answer a command waiting there for Run or Deny.
- With Isle's service stopped or refusing a request, the assistant says so and closes instead of showing
  "Listening…" or "Thinking…" forever with the keyboard taken.
- Typing right after pressing the shortcut, before the assistant has started listening, stops the
  listening, so the typed request is answered and "Didn't catch that" no longer replaces the field.
- The mic in the open island shows a request still at work instead of starting one that was lost, and a
  request at work when the screen locks carries on afterwards: its answer comes as an alert, and a command
  it waits on asks again.
- Once a command it ran has ended, the assistant keeps its Stop button while it still works on the
  request, instead of offering to type a new one.
- An error no longer shows with the command card of an earlier request, and the assistant's face no longer
  looks glad over an error that came after its command.
- A typed request starts its steps and "Still working" time afresh even when the field opened while an
  earlier request was at work.
- Undo after starting a new chat no longer pops the conversation open on a later change when the old one
  did not come back, nor while the island is closed.
- After Isle's service restarts, the assistant's first answer does what it says (opening an app, say)
  instead of sometimes skipping it.
- A command card that comes after one put away while it waited takes no Enter or click in its first half
  second either, so a key meant for something else never runs it.
- Opening the island (Super+V, say) while the assistant waits for Run or Deny keeps the question: it shows
  as an alert once the island closes, instead of going and leaving the command to wait ten minutes.
- A long answer is cut at the end of a word, never through an emoji or leaving stray bold or code marks;
  the answer as it is written is cut the same way instead of running past the pill; and a cut answer
  always has the chevron to read it whole in the conversation.
- Browsing the calendar to another month no longer empties today's events or stops the "starts soon"
  alerts; a meeting alert still comes after the computer sleeps, and not a second time after unlocking.
- The calendar writes the month as it stands alone, tells weekdays apart in every language ("CN T2"
  in Vietnamese), gives its example time as "8:00 PM" whatever the locale, shows an evening event's end
  on the day clocks go back, and redraws its times when the clock switches between 12 and 24 hours.
- A reminder renamed and left by closing the island shows its title again, not an empty field.
- Scrolling on the volume slider over 100% no longer drops the volume to 100%.
- Previous, Next and Play are dimmed when the player can't do them.
- A song's new cover (and lyrics colour) shows when its player saves it under the last one's name.
- A usage limit's colour follows the percent it shows; a notification's title stays on one line.
- An agent's alert wraps its title at its full width, with the assistant level with it.
- Tidier pages: every page's content starts and ends on the same edges, secondary buttons share one
  grey, placeholders one brightness and no indent, empty lists one style, the Focus buttons one height;
  calendar times, usage percents and header icons line up, and a song counts down with a minus sign.
- A command's output with a letter such as "İ" no longer stops the assistant until Isle restarts, and
  a secret on such a line is still hidden.
- Isle starts even when the login shell leaves a job running (an agent started in `.bashrc`) that kept
  its output open, which left the island without its service.
- Taking a file off the shelf never deletes a file outside the shelf's own folder.
- An AI that hangs as it starts gives up after 20 seconds instead of leaving Super+I doing nothing.
- A quick command the assistant ran is no longer reported as interrupted the next time Isle starts.
- New chat, Undo, Clear conversation and a command's end that come while a request is answered are
  carried out once it is answered instead of being lost, and a request typed while listening is answered.
- An error such as "Didn't catch that" no longer shows the last request's command card under it.
- A command still running when its request is cancelled or runs out of time is followed to its end and
  told, and one running across two restarts of Isle is no longer lost.
- The assistant offers a command only through Isle's own checks, also in the answer it gives once its
  steps run out.
- AI limit warnings at 80% and 95% come once per window, not again when the reset time is read a moment
  off.
- Claude Code gets the sign-in from its settings in a file only you can read, no longer on its command
  line, where other users could see an API key.
- A quiet conversation is cleared when its 30 minutes, 2 hours or day are over even while nothing is
  asked, and at midnight even after the computer slept.
- Moving a browser's tabs, or text, near the island no longer opens the shelf and takes the drop:
  only a drag of files (or links) does.
- If the shelf's drag-and-drop helper crashes, the Files tab shows its files again instead of staying
  blank, and a new helper starts; one that quits just as a file is dragged in no longer misses the drag.
- Cells copied from a spreadsheet are kept in the clipboard history as their text, not as a picture of
  them (a browser's Copy Image still keeps the picture).
- A very large copy is no longer read whole into GNOME Shell only to be turned away; reading stops at
  the history's size limit.
- A password a password manager copies, and clears again soon after, now leaves the clipboard history
  too, unless pinned.
- Dropping more files than the shelf has room for is turned away as you hover, with "Only 2 more fit",
  instead of some of them going missing while the island showed them landing.
- Dropping only links or files online on the shelf says "Only files on this computer" instead of
  lighting up as if they landed.
- The clipboard history's list, which any program can read, now gives only the 160 characters of
  each text a card shows, not 400.
- With the island following the display in use, it no longer stays hidden after moving off a display
  with a fullscreen window (alerts waited forever and Super+V did nothing), nor shows over a fullscreen
  video on the display it moves to.
- A screen share that began before Isle started (turned on again after unlocking, or updated during
  a call) now keeps notification text, the clipboard and the shelf hidden as one begun later does.
- An alert growing under a pointer that rests at the top of the screen no longer opens the island
  (with "open on hover"), nor stays on screen until the pointer moves: it counts once the pointer moves.
- Notifications opened by asking the assistant close with Esc or a click elsewhere, as with Super+V,
  instead of staying open until the pointer went over the island and away.
- On a touchscreen a tap on the island does what a click does (opens it, or an alert's notification),
  and a tap elsewhere closes it; before, taps did nothing and the clock under it could not be reached.
- With the island on another display, GNOME's clock in the top bar opens its calendar again instead of
  closing it the moment it opens.
- Turning Isle off, or leaving Super+V to GNOME, no longer undoes another extension's own Super+V calendar.
- The next alert after one that grew under a resting pointer, or one updated in place under it, runs out
  as it should instead of staying until the pointer moves (or for good, once the island shrank from under
  it), and the assistant's answer closes on its own when the pill grew under a pointer that never moved.
- With animations turned off, and when Isle starts again after unlocking, an island that appears or grows
  under a resting pointer no longer counts as hovered: an alert no longer opened the island ("open on
  hover") or stayed until the pointer moved. A pointer resting on the island as Isle starts again after
  unlocking opens it once it moves, instead of only after leaving it and coming back.
- Notifications still waiting their turn (behind an alert, or while the island was open) no longer pop up
  once Do Not Disturb is on, as when a focus session starts from the open island; they stay unread in the
  list, as those that come in Do Not Disturb do.
- With animations turned off, the open island no longer closes when it narrows from under a resting
  pointer (leaving the music page's lyrics for the Call tab); it waits for the pointer to move, as with
  animations on.
- Clicking the alert with the assistant's answer (or "Isle restarted", or a command's end) opens the
  assistant without that alert coming back once the assistant closes.
- Locking the screen while the assistant's command waits for Run or Deny in an alert no longer shows the
  notification waiting behind it as the screen locks, marking it read with its sound, unseen.
- On a 200% display, the Files tab's drag-and-drop window no longer comes out half the island's size
  when the shelf's helper starts before GNOME has told it the display's scale: it is set to match.
- On a 200% display without fractional scaling, the calendar writes the month whole ("OCTOBER", not
  "OCTOB…").
- A password a password manager clears again also leaves the clipboard history when you pasted it into
  another app (the manager clears it on a timer, with that app in front), and copying blank text no
  longer takes the last copy out of the history.
- Opening the Usage page asks Claude for new numbers at most every two minutes, as the guide says (every
  half minute only while offline); it asked every half minute, four times what the guide promises of an
  endpoint Claude does not document.
- isled no longer keeps a note of every Claude Code and Codex session it ever heard from, which grew
  for as long as it ran.
- isled no longer wakes every minute to check whether the assistant's conversation is over: it waits
  for the end of its quiet time or for midnight, and looks again on waking from sleep.
- The guides give the commands of a .deb, .rpm or AUR install by name (`isled --doctor`,
  `isle-setup-voice`): the `~/.local/bin/…` they gave is only there with the one-line install.
- The installation guide's .deb and .rpm commands match any release's file, not only 1.0.0's.
- A battery whose level reads a little up and down around 20%, 10% or 5% warns once at each, as
  meant, until the charger is plugged in; it warned again at every dip.
- Waking the computer no longer brings an "Offline" alert while Wi-Fi reconnects (with the screen not
  locked on suspend): the connection going with sleep is not one lost.
- The guides say to lift a battery charge limit the assistant set (`isle-charge-limit 100`) before
  removing a .deb, .rpm or AUR package: the limit stayed, with nothing of Isle left to lift it.
- Searching the clipboard history finds words anywhere in a copied text, not only near its start.
- The assistant opened (Super+I) over its answer's alert no longer brings that alert back once it closes,
  and clicking an answer that is over opens the conversation instead of an empty assistant that never
  closed.
- A request typed and sent just before the assistant was closed (its AI still starting) is answered as
  an alert and its actions run, instead of being worked on unseen and its answer dropped.
- Closing the assistant while it turns what was said into text no longer brings a "Didn't catch that"
  alert when nothing was said.
- "Still working" under a request opened again from the closed island counts from when it began,
  instead of showing late and short of the time it has taken.
- While the assistant works step by step, each step shows as it happens ("Searching ~ for “cv”…")
  instead of the words of its last answer staying until the next one starts.

## [1.0.6] - 2026-10-24

### Fixed

- A request typed in the conversation starts its list of steps afresh: the previous request's steps
  (and words it said on the way) no longer show under "Thinking…" for the new one.

## [1.0.5] - 2026-10-24

### Fixed

- Claude Code's and Codex's alerts no longer go missing when another window (an editor on the same
  project) names the project: the agent's own window is found by its process, and a title only counts
  as a whole word ("app" no longer matches "WhatsApp"). A terminal or editor with several windows is
  told apart too.
- A Claude Code permission the island could not ask itself (a long or many-line command) now gets an
  alert instead of nothing.
- The assistant's answers show their Markdown as formatting in the pill and as plain words in alerts,
  never as `**`; an answer with only actions no longer breaks the conversation.
- Stop while a command card waits drops the command for good; a card left unanswered is told to the AI
  as not run, not as denied.
- `sudo` is taken off only where a command starts (`grep sudo log` keeps its word), and a sudo run as
  another user is refused with why.
- Music, reminders, volume, Bluetooth and brightness say when they did not work, with the reason,
  instead of reporting success; a window named by its title is the frontmost, closest match.
- Hints name your own shortcut, Codex gets its approval hooks after an upgrade, a folder an AI cannot
  write is no longer called a used-up plan, and done alerts keep underscores in names.
- A shelf file's name takes two lines, so "Alex Morgan CV.pdf" shows whole; a charging alert never
  shows "0%" before it counts up; a finished command's step reads "Asked to run it".
- The hidden warm-up alert can no longer appear as "Charging · Isle · 0%".
- The conversation stays at its end as a command card below it grows, so the latest message stays in
  sight; an answer gets three lines in its alert, and a reminder and an agent's summary two.

## [1.0.4] - 2026-10-24

### Changed

- Isle speaks for itself: its settings, its description and its documents
  no longer compare it to other companies' products, and the README says
  who holds its copyright under the GPL.
- Isle is always set in Inter, the typeface it installs; it no longer
  switches to another company's font when that one is installed.

### Fixed

- When the password dialog for a command is closed, the assistant says so,
  instead of saying you pressed Deny.

## [1.0.3] - 2026-10-24

### Fixed

- Commands the assistant runs after you press Run (and, for root, enter
  your password) are followed to the end again: Isle told the AI each one
  had failed as soon as it started, so it never saw the result and said
  the password dialog was cancelled, with every AI.
- The battery charge limit can be set by the assistant on an Isle installed
  with the one-line installer: it now runs Isle's helper by its whole path,
  since root's PATH leaves out `~/.local/bin`.
- The assistant no longer says the terminal, Wi-Fi, Settings, a Chrome
  profile or music was opened when the app needed was missing.

## [1.0.2] - 2026-10-24

### Fixed

- Claude Code or Codex installed after logging in now gets its approvals on
  the island at once, as its switch in Settings says; before, it only did
  after the next login.

## [1.0.1] - 2026-10-24

### Changed

- The assistant's answers and the conversation are as wide as the open
  island (600 px instead of 460), with wider bubbles.
- A song and the focus timer together: the closed island keeps the music
  bars on the right, with the timer's time beside them as large as the
  clock and level with it, instead of a small ring.

### Fixed

- Pictures and text no longer shiver as the island opens, closes or shows
  an alert, as pages change, as AI usage switches plans or as messages
  come into the conversation: they slide by whole pixels instead of
  scaling or resting between pixels.
- Smoother assistant: its glow is drawn at most once a frame, which halves
  the frames that came late while it opens and closes.
- Files dragged onto the island land wherever they are let go on it, not
  only over the tray, and the drop light no longer blinks as the pointer
  moves across the island.
- Clicking an event from the desktop's calendars (Google and others) no
  longer opens another app, such as a text editor, when GNOME Calendar is
  not installed: those events are there to read.

## [1.0.0] - 2026-10-24

The first stable release: the assistant can install and fix things for
you, Claude Code and Codex ask you on the island, and the bot is yours to
shape and colour.

### Added

- **The assistant does things on the computer.** Ask it to install
  LibreOffice or the Codex CLI and it first checks what is already there
  (which Linux, which package managers, whether it is installed), searches
  the web when unsure, then shows the command it wants to run on a card:
  what it is for, the command, and what to know (it needs your password,
  it runs a script from the web, it removes files), with **Run** (Enter)
  and **Deny** (Esc). It runs in the background as a systemd unit of its
  own, so closing the island, locking the screen or restarting isled
  leaves it running; the card shows how long it has been at it and its last
  lines, and **Stop** ends it (a package manager asks twice, since stopping
  one halfway can leave things half installed). When it ends, the
  assistant checks it worked before saying so. Commands that need root ask
  with GNOME's own password dialog. Checks that only look run at once;
  anything that changes the computer waits for you, and clearly
  destructive commands are refused outright.
- **Answer Claude Code and Codex from the island.** When one asks
  permission to run something, an alert at the top shows the project and
  the command with **Deny**, **Allow** and, for Claude Code, **Always**
  (the rule Claude Code itself suggests). When one is done, an alert shows
  the first line of its answer. Answered in the agent's terminal instead,
  put away, or with the agent's window in front, it asks in its terminal
  as before. On by default for each agent found, also one installed later,
  with a one-time alert that it is connected; Settings → AI Usage → AI
  Agents turns each one off. Codex needs 0.124 or later, and asks once at
  its next start to trust Isle's hook.
- **The conversation.** The sparkle (or scrolling up) grows the pill into
  the conversation so far, with a field to type in and the mic beside it.
  Select text to copy it; click a command to copy it. **+** starts a new
  one, with **Undo** for 5 seconds. Settings → Assistant sets how long a
  quiet conversation is kept (until midnight, the default, 2 hours or 30
  minutes) and has **Clear the conversation now**; the AI's own copy goes
  with it. Your voice is never kept, only the words recognised.
- **A bot of your own.** Settings → Assistant → Look: eight shapes
  (circle, pebble, squircle, capsule, cloud, hexagon, drop, ghost), eleven
  colours or your own, shaded rather than flat, and a glow that matches the
  bot, the classic violet and blue, or a colour you pick, with a live
  preview.
- **The shelf lights up as you drop files.** A dashed drop zone brightens
  in the dragged files' colours as they come over it and flares as they
  land; a full shelf turns red and the island shakes; new tiles pop into
  place.

### Changed

- The bot has real eyelids, glances about on a spring, perks up and
  bounces with your voice, reads its answer along, nods at a yes, shakes
  at a no, and looks pleased, focused, puzzled or sleepy.
- The glow around the island is livelier: two highlights travel round the
  rim, and it brightens as you speak.
- The assistant answers sooner: its AI starts as the island opens and
  stays ready for 3 minutes after, Codex runs as an app server, and the
  answer shows as it is written. "Still working · 0:12" shows when a step
  takes a while, and the closed island's bot moves while it works.
- The assistant's page in Settings is named Assistant.
- Automatic uses the first AI you are signed in to, in the order Claude
  Code, Codex, Antigravity.
- Your own AI setup is followed: Isle finds the AI tools wherever npm (with
  a prefix of your own), nvm, volta, fnm, pnpm, bun, Homebrew, mise, asdf
  or Nix put them, and takes what your login shell sets for them (another
  config folder, an API key, a proxy). Claude Code signed in through an API
  key helper, Bedrock or Vertex works; Codex with `CODEX_HOME` or a
  provider of your own works; signing out of Codex or agy is no longer
  undone by Isle's copy.
- A model the AI cannot use (not on your plan, renamed) gives way to its
  own default, and a too-old AI tool or a missing Node.js says so.
- Sign in finds the AI tool where Isle found it, and opens Kitty,
  Alacritty, Konsole, Ghostty, WezTerm, foot and others too.

### Removed

- Alerts from Antigravity (agy), whose hooks never ran. agy still answers
  as the assistant's AI.

### Fixed

- An AI tool that runs on Node.js installed as a snap no longer fails to
  start.

## [0.9.0] - 2026-10-23

### Added

- Two things at once in the closed island: with music playing and the
  focus timer running, the cover stays on the left and the timer's ring and
  time left take the right; on a call, the song's bars or the timer do. The
  island widens only as much as they need, and the clock stays centred.
- A reminder before each event with a time in your desktop calendars
  (Google and others through Online Accounts), 5 minutes ahead by default.
  When the event has a Google Meet, Zoom, Teams or Webex link, **Join**
  opens it. Turned on or off, and how long before, under Alerts in Settings.
- Alerts from AI agents: when Claude Code needs your OK, waits for you or
  is done, and when Codex is done, with the project and what it asks for or
  did. **Show** brings its terminal or editor to the front, and nothing
  shows while that window is already in front. Off by default; Settings →
  AI Usage has a switch for each one installed on the computer, and none
  when there is none. Turning one on adds Isle's hook to that AI's own
  settings, and turning it off (or uninstalling Isle) takes it out again,
  leaving yours as they were.
- Reminders have their own tab, as wide as the island, and a long reminder
  wraps over as many lines as it needs.
- An alert waits while the pointer rests on it; on a touchpad, swipe up to
  put it away or down to open it.

### Changed

- The Focus page is a ring with the time left, the work and break lengths
  to change with − and +, and a Start button.
- Notifications are a plain list, newest first, one line each, with Clear;
  their buttons and × show as the pointer passes over.
- What the island shows grows and shrinks with its shape as it opens and
  closes.
- The assistant's button in the open island is a sparkle, not a microphone.
- Only numbers that change or line up (clocks, timers, percentages) keep
  their figures the same width; others read as ordinary text, and larger
  labels are set a little tighter.
- The closed island's signs sit as far in from each end, and the open
  island's tabs and gear line up with its pages.

### Fixed

- Lyrics of songs over an hour long (mixes, podcasts) are no longer asked
  of LRCLIB again and again: it refuses them.
- Clicking a reminder's or an event's × twice no longer asks isled to
  delete it twice.
- A clipboard card shows its text over all the lines it has room for.

## [0.8.1] - 2026-10-23

Lighter and smoother all round, with nothing changed in how Isle looks.

### Changed

- Logging in and unlocking no longer hold the screen still for a tenth of a
  second: Isle builds itself a part at a time, frames drawn in between.
- `isled` is 42% smaller (6.1 MB) and uses about a quarter less memory;
  the files tray's helper is 0.7 MB, loads no OpenGL or Vulkan driver, and
  quits 20 seconds after the tray closes instead of a minute.
- Claude's usage is not asked for while the screen is locked, and isled
  wakes for it only when it is due.
- A computer without Bluetooth, NetworkManager or a battery costs isled no
  wakeups: it waits for the service to appear.
- Speech recognition remembers a computer has no usable GPU and starts on
  the processor straight away.

### Fixed

- The one-line install works when GitHub's API has had enough questions
  from the address for the hour (an office or campus network): it finds
  the latest release from its page instead.
- Lyrics ease only the lines that change; opening the island on
  notifications, the clipboard, usage, the calendar or reminders keeps what
  is already drawn instead of building it again in the frames that animate.
- Searching the clipboard filters the cards it has instead of rebuilding
  them at each key; the music bars, the assistant's glow and the face leave no
  garbage behind each frame, so the shell pauses less to collect it.
- The island's shape is only redrawn when its size changes; the closed
  island's timers tick only while it is on screen.
- Lyrics a song has none of are looked up again after a week, not each time
  it plays; isled shares one connection for its web requests.
- isled saves its state off its event loop and flushes it when stopped.

## [0.8.0] - 2026-10-23

### Added

- Isle draws the island's icons itself, in one rounded style (volume,
  brightness, keyboard light, touchpad, airplane mode, camera, Bluetooth,
  Wi-Fi, display, warning, update, recording), with the system colours;
  a battery on its side replaces GNOME's upright one.
- Each alert's icon moves once as it appears: charging pulses the bolt, a
  reminder sways the bell, Caps Lock lifts its arrow, a stopped service
  shakes, and new notifications, versions and answers bounce. None with
  animations turned off.
- A ring alert (charging, battery, Bluetooth, AI limits) sweeps from empty
  as its badge pops in and its percentage counts up; a volume or brightness
  bar grows from empty; the speaker's waves come and go one by one with the
  volume, and muting fades to the slashed speaker.
- The assistant's face has expressions that morph into one another, after
  [bloub](https://github.com/jeremy-prt/bloub)'s: attentive, surprised at
  the first word, curious while it thinks, happy with an answer, confused
  when it heard nothing, sad on an error, sleepy when left alone. Its eyes
  sit on a ball that turns to the pointer.
- An assistant answer may take two lines in its alert.

### Changed

- Reminders' header and rows are 24 px, so five fit beside the timer.
- A running timer says when it ends ("Ends at 23:56").
- A notification's icon sits beside its text when it has buttons.
- Brightness and the keyboard light say where they apply.
- The assistant's messages and Isle's alerts use the typographic
  apostrophe ("Didn’t catch that").

### Fixed

- A reminder's row kept growing while it was renamed; its selection took
  the theme's orange.
- Long words (an e-mail address, a link) broke with a hyphen added.
- A queued alert is checked again when its turn comes: none for one read
  or withdrawn meanwhile, and only who it is from if the screen is now
  shared. A critical notification interrupted by another alert comes back.
- "N new notifications" counts each notification once, and plays one sound
  when it shows.
- Off states (Bluetooth off, no Wi-Fi, the camera switched off) no longer
  show the "on" icon.
- An alert that follows one of its kind (a second "Charging") animates in
  again, and an update to a ring alert mid-sweep no longer restarts it.
- Opening the island cancels a close still pending; "Isle restarted" no
  longer shows the first time isled starts; Reset all settings keeps focus
  mode's Do Not Disturb.
- The first alert after login is laid out ahead, so it doesn't drop a
  frame; the face draws each frame without leaving garbage to collect.

## [0.7.3] - 2026-10-22

### Changed

- The top bar is glass or black; the theme's own colour is no longer offered
  (a bar set to it before reads as glass).

### Fixed

- Antigravity's logs (one per request) are deleted at the end of the day,
  with its conversations, instead of piling up in Isle's folder.

## [0.7.2] - 2026-10-22

### Fixed

- The files tray's helper (`isle-shelf`) stayed in memory, about 130 MB,
  when something other than opening the tray started it (a drag passing
  the island, at login): it now quits a minute after starting unless the
  tray is shown, as it does after the tray closes.

## [0.7.1] - 2026-10-22

### Changed

- The assistant's steps read as what it does ("Setting the volume to
  30%…", "Turning Wi-Fi off…"), with each step done ticked on a line of its
  own; a long answer is set smaller and lighter, as a paragraph.
- New screenshots in the README: the notifications page, the files tray,
  the assistant at work and its three ways in, and the alerts.

### Fixed

- Alerts with nothing on the right (a reminder, a new song, a summary of
  notifications) sat off-centre; the alert's sides are now even.
- "5-hour limit" and other text in alerts and the assistant no longer has
  the clock's wide digits and dashes.

## [0.7.0] - 2026-10-22

### Added

- **The voice assistant works as an agent, in the background.** A request
  with several steps ("open Firefox, then put it on the left", "find my CV
  and open it") is done one step after another, each step seeing what the
  last one did. Close the island while it works: it carries on, with a small
  mic in the closed island, and the answer comes as an alert. Click the
  island or press Super+I to watch it, and Stop to end it.
- `isled --doctor` checks speech recognition and each AI: where it is
  installed and whether you are signed in, as Isle itself sees them.
  `isle-setup-voice` runs it at the end. Also `isled --version` and `--help`.
- **Type a request instead of saying it**: start typing while the assistant
  listens, or click the keyboard in its panel. No speech recognition runs.
- A Set up button when speech recognition or the model chosen in Settings is
  missing: it opens a terminal that downloads it, with no command to type.
- **Multiple displays**: the island can follow the display you are using
  (Settings), hanging from its top edge there; GNOME's own volume pop-up
  shows on a display the island is not on.
- **Privacy while sharing the screen**: alerts leave out what notifications
  say, and the clipboard history stays hidden, while the screen is shared or
  recorded.
- Notifications keep their buttons ("Mark as read", "Join") on the alert and
  in the list; critical ones and reminders wait until you are back at the
  computer; right-clicking an alert puts it away.
- A switch to another music player when two run, and lyrics online can be
  turned off.
- Settings: open on a click or after a chosen rest; each system alert on its
  own; GNOME's own banners or calendar menu instead of the island's; the
  assistant's shortcut; an About page with the version, help, a bug report
  to copy and a reset of every setting.
- The island says when a newer Isle is out (GitHub, at most once a day; can
  be turned off), and warns, with a Restart button, when its service stops.
- `isled --report` gathers what a bug report needs: versions, what works and
  recent logs.
- Packages: `.deb`, `.rpm` and an AUR `PKGBUILD`, each attested with build
  provenance, besides the one-line install.

### Changed

- **Speech recognition without Python.** The voice assistant now hears you
  with `isle-whisper`, built on whisper.cpp: no Python environment, and about
  a tenth of the space (the program 29 MB and the `small` model 265 MB,
  instead of up to 3 GB). On an NVIDIA, AMD or Intel Arc graphics card it
  runs through Vulkan, in about a second and with a third of the memory; on
  the processor it is about half as fast as before. Integrated graphics are
  not used (Intel UHD crashed). Updating moves a voice set up before over
  by itself: the installer downloads the new model and deletes the old
  Python environment and model (`isle-setup-voice --remove-old` does the
  same by hand). `isled --doctor` shows the models and where speech runs.
- **A calmer voice panel.** Light rises from the panel's edge and flows
  along the bottom, instead of drifting blobs of colour; it follows your
  voice, and your keys as you type. One round button sits at the end: the
  keyboard, Stop while it works, and Send inside the field as you type. The
  face's eyes read along as you type.
- **The assistant checks its work.** An answer's own actions run before it
  answers, so a step that failed is never answered as done: it tries
  another way or says what did not work. Closing an app counts once its
  windows are gone (one asking to save stays open, and you hear so). Out of
  steps, it says where it got to. Slow steps (opening an app, starting a
  player) get the time they need, and an answer in a code block or in plain
  words is read alike from all three AIs.
- Buttons in the island are translucent grey, and alerts take
  the island's own colours: the Claude and ChatGPT plans their own, red when
  nearly used up; reminders and Caps Lock neutral.
- **Nothing of the assistant runs while you are not asking.** The AI quits
  as soon as a request is done (it used to stay ten minutes) and speech
  recognition once your words are text; both run at a lower priority, take
  everything they started with them when they quit, and transcribing uses at
  most half the processor's cores.
- **Lighter when idle.** `isled` sleeps until its next real deadline instead
  of waking every 30 seconds, checks the clock again on waking from
  suspend, and asks nothing about AI usage while that is turned off; the
  files tray's helper quits a minute after the tray closes; on battery the
  music bars rest after 15 seconds without input.
- Updating keeps your top bar settings: the installer sets Isle's look only
  on a first install. It refuses to run as root, stops before changing
  anything on an unsupported GNOME Shell, and says what went wrong when
  GitHub cannot be reached.
- Uninstalling also removes speech recognition and Isle's caches, and lifts
  a battery charge limit Isle set.
- The installer no longer turns other extensions off (Blur my Shell's top
  bar blur, Hide Top Bar, other islands); it says which to turn off and how.
- Sharing the selected text with the assistant is off by default, and the
  spoken language is detected unless you pick one.
- The clock follows GNOME's own (right after waking from suspend and on a
  time-zone change), and times of day follow the 12/24-hour setting
  everywhere.
- `isled` keeps restarting after repeated crashes instead of giving up, and
  can never gain privileges.
- Building from source needs Rust 1.88 (1.92 with the shelf helper).

### Fixed

- **Smoother opening, closing and switching tabs.** The island no longer
  restyles every page whenever the pointer enters or leaves it, or as one
  page takes over from another. While it rests closed, the pages are
  prepared ahead, including any that changed meanwhile, so the frames that
  animate them only draw.
- **New songs no longer stall the island**: covers are decoded once, off
  the main thread, at the size they are shown, however big the cover a
  browser sends.
- Switching between the player, lyrics and outputs no longer restyles the
  whole music page.
- Opening the calendar or notifications no longer rebuilds them unless
  something changed.
- The assistant finds AIs installed with nvm, volta, fnm or pnpm, and the
  Node.js beside them.
- AI usage shows up soon after login: offline at first, Claude is asked
  again within a minute instead of 20; the Usage tab no longer goes
  missing when Isle starts before GNOME Shell asks for it.
- A second `isled` started by hand (`isled --version` did) no longer takes
  over the running one.
- Plugging in at a battery charge limit no longer repeats the Charging and
  On Battery alerts.
- **Nothing is lost behind a fullscreen window**: alerts, notifications and
  reminders wait and show once it is gone, instead of being thrown away; a
  burst of notifications comes as one; a notification counts as seen only
  once it was on screen. Super+I and Super+V do nothing while the island is
  hidden, so nothing listens unseen.
- A login renewed by Codex or agy inside Isle goes back to your own CLI, so
  neither is signed out.
- Reading files in the shell (thumbnails, clipboard images, covers) no
  longer blocks it.
- A song's cover could stay blank after logging in, deleted with the last
  session's covers as it was saved.
- The AI Usage page of Settings had no icon on GNOME's own theme, and the
  typed request's field took the theme's accent ring.

### Security

- Only GNOME Shell may read the clipboard history from Isle's service or
  steer its assistant; other programs on the session bus are refused.

## [0.5.0] - 2026-10-22

### Added

- **A voice assistant.** Press Super+I (or the mic in the open island) and
  ask, in English or Indonesian: play a song, find a file, open or close an
  app, put windows side by side or in a 2×2 grid, add a reminder or an event,
  change the volume, brightness or dark style, write where your cursor is,
  or ask a question. It works as an agent, looking things up on your computer
  and on the web and showing each step, with the AI you already use: Claude
  Code, Codex or Antigravity, picked in Settings → Voice. Speech is
  recognised on your computer; set it up once with `isle-setup-voice`.
- **AI usage**: how much of your Claude and ChatGPT plans' limits is used,
  one plan at a time with its logo, with a warning as a limit nears its end.
  Only the plans you are signed in to show.
- Reminders the assistant sets show as alerts when due.

### Security

- Each AI is started with only web search and reading pages; Isle runs the
  actions it answers with, opens documents and media but never programs,
  never reads folders that hold keys or passwords, even through a link, and
  treats text from other apps and the web as data, never as instructions.

## [0.4.1] - 2026-10-22

### Fixed

- **GNOME Shell could crash** when the island closed in the moment a ticked
  reminder folded away, or when renaming one reminder and then another.
- The island **no longer shakes by a pixel** while it grows and shrinks:
  its contents stay put on screen, and its edges no longer step back.
- **Switching tabs** no longer makes the tabs jump: names open and close
  smoothly, and the Focus page now fits the same width as the others, so
  the island keeps its size from tab to tab.
- One alert replacing another fades over instead of swapping in a frame,
  and an alert shown again while fading out no longer blinks.
- After adding a reminder with Enter, the field keeps the keyboard, ready
  for the next one.
- `isled` stops when its session ends instead of lingering in the
  background.
- Less work while music plays: synced lyrics no longer retry scrolling
  sixty times a second while hidden, the music bars animate without
  re-laying out the island, the output list is not rebuilt as the volume
  moves, and a cover is decoded once.
- Cached covers and lyrics are trimmed to the latest 500 songs.

### Changed

- The Focus page's Break and Focus are round buttons, lit in the phase's
  colour, so the timer and today's reminders share the usual width.

## [0.4.0] - 2026-10-22

### Added

- A **settings gear** in the open island's header, beside the clock.

### Changed

- **Focus and Reminders share one page**: the timer on the left, today's
  reminders on the right, so what to work on sits beside the time to work
  on it. The header has one tab fewer; this page is a little wider than the
  others to fit both.
- **Reminders** look cleaner: an orange title with the number
  still open, a thin ring per reminder that fills with an orange dot when
  ticked, the title struck through at once, then the row folds away; a
  last "New Reminder" row to add one. Four whole rows show before the list
  scrolls.
- **Alerts are slimmer**: as tall as their text (one line or two), with a
  smaller badge and tighter type, so a short alert wastes no room.
- The island opens when the pointer **rests** on it; passing over it on the
  way to the clock or a menu leaves it closed.

### Fixed

- The island no longer flickers open and closed when the pointer passes
  over the top bar, or when it shrinks under a still pointer after
  switching to a narrower page.
- Opening, closing and resizing settle cleanly, with no one-pixel wobble at
  the end, and stop drawing sooner.
- Closing the island right after ticking a reminder no longer leaves the
  list frozen; the reminder stays done.
- The volume alert no longer repeats "Volume" under its title.

## [0.3.0] - 2026-10-21

### Added

- **Calls** in the island, from any app or browser (WhatsApp, Telegram,
  Meet, Zoom, Discord…): the closed island shows a green phone and how long
  the call has lasted, and a **Call** page appears for as long as the call
  lasts. It shows the call live, so you see yourself and whoever you call
  while you work in other windows, with **Mute** and **Open** to go back to
  the call. The preview is drawn by GNOME Shell from the window already on
  screen, so it costs about nothing and records nothing; it hides while you
  share your screen. Both can be turned off in Settings → Calls.
- Right-clicking the closed island during a call brings the call to the
  front.

### Changed

- **Tasks are now Reminders**, laid out as a reminders list: an orange title
  and count, a round tick box, plain rows under hairlines and a New
  Reminder row last (Enter adds one and leaves the field ready for the
  next). A ticked reminder is struck through and folds away a moment later;
  tapping it again in that moment undoes it. Finished ones are no longer
  listed, and the progress ring is gone.
- The shelf holds six files, which still fit the open island's width.
- A file on its way to the shelf lights the drop area with a dashed, tinted
  outline, brighter under the pointer.
- On-screen displays that come with only an icon (touchpad, airplane mode,
  camera) get a title and an On/Off state in the alert.
- During a call the closed island stays slim: the camera and screen-sharing
  dots sit beside the activity, and the open island's header no longer
  repeats the call.

### Fixed

- Typing into the island (Super+V, a new reminder) works on GNOME Shell 50
  and later.
- The first paste from the clipboard history after logging in is no longer
  lost, and pasting works on every keyboard layout (Dvorak, Colemak, a
  Ctrl/Caps swap, Russian, Greek…) and in the Ptyxis terminal.
- A call's preview and Open stay with the window the call is in, and never
  pick another window of the same browser or an unrelated app.
- The microphone dot still shows when another app records during a call.
- The empty shelf shows the same icon in the island and in the shelf
  helper, whatever the icon theme.
- No more warnings in the log when Isle starts while the microphone is in
  use.

## [0.2.0] - 2026-10-21

### Added

- A **Calendar** page, as a calendar widget: the month on the left
  (today in red, a dot under days with events) and the chosen day's events
  on the right. It shows the desktop's calendars (Google and others through
  Online Accounts) and events written in one line on the island, such as
  "Dinner 8:00 pm" or "Standup 9:00-9:15". isled keeps them
  (`Calendar1` on D-Bus).
- Files on the shelf can be copied with a click: a picture as the image
  itself, so it pastes straight into WhatsApp, an AI chat or any web page,
  and other files as files. Double-click opens a file.
- When a file lands on the shelf, the island glows in its colour from its
  bottom corners.

### Changed

- The lyrics: the line being sung large and bright,
  the others smaller and dimmer, faded edges, breathing dots for pauses and
  a long intro, a clearer column for the player with the music bars by the
  title, and proper states for loading, no lyrics and the service being
  unreachable.
- Dropping a file on the island is much quicker: the shelf helper starts as
  soon as a drag begins and takes the drop as soon as the island opens over
  it (about 0.25 s, from over a second), showing where the file will land.
  A drag that goes off elsewhere closes the island again.
- The cover's colour for the lyrics wash is its main hue, not an average
  that could turn two colours into grey.
- The open island lays its pages out at full size from the start and
  reveals them as it grows, so nothing reflows during the animation.

### Fixed

- Files on the shelf keep their × to remove them: a picture's thumbnail
  made its tile grow until the × was pushed out of sight. Tiles now all
  have one size, the same in the helper's window and on the island.
- The island stays steady when a browser moves on to the next video: the
  song, its cover and the dancing music bars no longer drop out for a
  moment between songs.
- Big photos on the shelf no longer make the island stutter as it opens;
  previews are made off the shell's main thread.
- Lyrics opened on a song already playing scroll to the right line.
- No more warnings in the log when the island starts.

## [0.1.2] - 2026-10-20

### Added

- Support for GNOME Shell 47, 48, 49, 50 and 51 besides 46, so Isle installs
  on Ubuntu 24.04 up to 26.10 and the Fedora releases with those versions,
  looking and moving the same on each. Volume and brightness alerts follow
  GNOME 49's new way of showing them, per monitor.
- An [installation guide](docs/install.md): checking the desktop, installing,
  updating, uninstalling, installing offline and troubleshooting.

### Fixed

- Lists scroll with a mouse wheel again: notifications, sound outputs and
  tasks only followed a touchpad.
- The music bars in the closed island keep dancing when the song changes;
  players that drop the title for a moment between songs (Spotify) froze
  them until the island was opened and closed.
- The playing app's badge stays on the cover's corner: with Spotify the
  cover drifted left, leaving a gap before the title, and the badge sat
  apart from it. The same in the song alert.
- `install.sh` finishes without a user service manager (over SSH, say);
  isled then starts when the extension first calls it.

## [0.1.1] - 2026-10-20

### Added

- A one-line install that needs no compiler or cloning:
  `curl -fsSL https://raw.githubusercontent.com/zickrian/isle/main/get.sh | bash`.
  It downloads the latest release package, checks its checksum and installs
  it, leaving an `isle-uninstall` command.
- Release packages with the programs ready-built
  (`isle-<version>-x86_64-linux.tar.gz`), made by a Release workflow for
  every version tag; `install.sh` uses ready-built programs when present.
- Notifications from one app fold into a stack: the newest
  card, the next one's edge under it and "+2 more from Chrome", which
  unfolds them under the app's name with "Show less".

### Changed

- A paused song keeps its cover in the closed island, with the music bars
  resting and dimmed, until the player closes.
- `isle-shelf` draws on the CPU (GTK's cairo renderer): about 28 MB instead
  of 40. A renderer set with `GSK_RENDERER` is kept.
- D-Bus names move to the project's own namespace,
  `io.github.zickrian.isle.*` (`/io/github/zickrian/isle/…`).
  `./install.sh` removes the activation files of the old names.

## [0.1.0] - 2026-10-20

The first release.

### Added

- A code of conduct (Contributor Covenant 2.1) and a security policy.
- A README with a demo, screenshots, installation steps for Ubuntu and
  Fedora, usage, measured resource use, privacy notes and troubleshooting.
- One look across every page: Isle's own solid icons for
  play, pause, skip, close, check, add and the folding arrows instead of
  the theme's; controls are pills and cards share a 12 px corner; the
  Clipboard / Files switch is a segmented control whose chosen segment is
  raised.
- Music laid out as a now-playing card: a large cover beside the title,
  the scrubber and the controls, with lyrics and output as small buttons
  at the top right. Tasks stack today's progress under the ring, drop the
  repeated empty message, and scroll to the finished tasks when unfolded.
- Alerts: the first one shown measures its width right (Volume read
  "Vol…"); focus alerts tint their icon; a critical notification is red; a
  new song carries the playing app's icon; battery and Bluetooth rings hold
  a lit badge; "Keyboard brightness" reads "Keyboard light".
- The closed island keeps the clock centred and whole next to the privacy
  dots. Shelf files that are gone show a plain file icon.
- Tidier pages: Notifications fill the width under a slim row with the
  count and round Do Not Disturb and Clear All buttons; Focus shows the
  time inside its ring with the phase, today's total and one row of
  controls beside it; the clipboard search is a round button that opens
  into a field.
- Notification cards: the app's icon (a system one on a grey
  tile), the title with its time on the right, and a close button in the
  time's place under the pointer. Lists fade out at an edge that scrolls
  on instead of being cut.
- Alerts look cleaner: icon badges lit in the alert's colour with a soft
  gradient, and Caps Lock as its own icon with an "On" / "Off" pill.
- Type set in Inter, which the installer
  now puts in `~/.local/share/fonts/isle`; semibold titles, tighter
  tracking on large figures, medium-weight top bar text instead of the
  theme's bold, and the date without the year ("Tue 20 Oct"). The shelf's
  drag-and-drop window uses the same type.
- Tabs in the open island's header: one per page, the open
  one named on a dark grey pill, and a red dot while notifications are unseen.
  They replace the side arrows and page dots. The island
  reopens on the page picked last (for 5 minutes), and stays on the Shelf
  after a file was dragged onto it.
- The playing app's icon on the cover's corner, found by name when the
  player gives no desktop entry (Chrome).
- A glass top bar, the new default: see-through with no colour of its own,
  and the island as a black notch hanging from the top of the screen.
  "Top bar" in the settings picks glass,
  black (the island blends in) or the theme's colour.
- The closed island sits inside the top bar (32 px), like a notch:
  maximised windows start right below it and the island never covers an
  app. Alerts and the open island still hang below
  for as long as they are shown. "Island inside the top bar" in the settings
  turns it off.

- The island in the GNOME top bar: compact, alert and open presentations
  with spring-driven morphs and a black top bar it blends into.
- Music with cover art, scrubber, controls and synced lyrics (LRCLIB).
- GNOME notifications in the island, a Notifications page and Do Not Disturb.
- Pomodoro focus timer with phase chips.
- Tasks as a plain list with a daily reset of finished tasks: a progress
  ring, an always-ready add field, rename by clicking a title, and finished
  tasks folded under "Completed".
- File shelf with drag and drop through the `isle-shelf` helper.
- Alerts for charging, battery, losing the connection, Bluetooth, volume,
  brightness and Caps Lock.
- Privacy dots for the camera, microphone and screen sharing; a screen
  recording timer with a stop button.
- Volume and output device switching on the music page.
- Daily focus totals and Do Not Disturb during focus sessions.
- Rubber-band stretch when the volume is pressed past its limit.
- Clipboard history on the Shelf page (Clipboard · Files): the 20 latest
  copies plus up to 10 pinned, as cards with search and type filters; click
  to copy, Super+V and Enter to paste, hand-offs to Tasks and Files;
  password managers and chosen apps are ignored.
- The Files tab holds up to 5 files with no scrolling; dragging a file
  towards the island opens it and says whether the file can land, and the
  island stays open while a file is dragged out.
- Right-click brings the music player to the front.
- GNOME's calendar drop-down no longer appears alongside the island.
- Shelf files can be removed with × even without the `isle-shelf` helper.
- The focus timer, and Do Not Disturb during focus, survive the lock screen
  and an `isled` restart.
- `isled` D-Bus service, install and uninstall scripts, product spec and
  D-Bus API docs.

### Changed

- The extension's id is `isle@zickrian.github.io`. `./install.sh` replaces
  an install under the development id `isle@isle.github.io`, keeping its
  settings.

### Fixed

- Lyrics no longer say "Check your connection" when LRCLIB is only busy:
  busy answers are retried at once, and the island tells a busy service
  from being offline. Lookups for YouTube titles are more robust, and media
  without an artist (an Instagram reel) is no longer matched to a random
  song.
- Files can be dragged onto the shelf again: its drop window appeared in the
  middle of the screen instead of over the island.
- An app's logo sent in place of a cover (Chrome does when a page has none)
  is shown on its own, without a dark tile behind it.
- Swiping between pages no longer skips a page or stalls: each swipe was
  counted twice (as a smooth scroll and as clicks), and the leftover of one
  swipe carried into the next. Sideways swipes now turn pages even over
  lists and lyrics.
- Alerts on a glass bar no longer start with an empty black band, and fit
  their content instead of always being 380 px wide.
- With Blur my Shell's popup blur on, the Tasks and clipboard search fields
  were black on black: it restyles every text field in the shell.
- Lyrics over a grey cover are readable: neutral covers now tint the island
  dark, vivid ones bright.
- Text is at least 12 px throughout.

[Unreleased]: https://github.com/zickrian/isle/compare/v1.9.2...HEAD
[1.9.2]: https://github.com/zickrian/isle/compare/v1.9.1...v1.9.2
[1.9.1]: https://github.com/zickrian/isle/compare/v1.9.0...v1.9.1
[1.9.0]: https://github.com/zickrian/isle/compare/v1.8.6...v1.9.0
[1.8.6]: https://github.com/zickrian/isle/compare/v1.8.5...v1.8.6
[1.8.5]: https://github.com/zickrian/isle/compare/v1.8.4...v1.8.5
[1.8.4]: https://github.com/zickrian/isle/compare/v1.8.3...v1.8.4
[1.8.3]: https://github.com/zickrian/isle/compare/v1.8.2...v1.8.3
[1.8.2]: https://github.com/zickrian/isle/compare/v1.8.1...v1.8.2
[1.8.1]: https://github.com/zickrian/isle/compare/v1.8.0...v1.8.1
[1.8.0]: https://github.com/zickrian/isle/compare/v1.7.3...v1.8.0
[1.7.3]: https://github.com/zickrian/isle/compare/v1.7.2...v1.7.3
[1.7.2]: https://github.com/zickrian/isle/compare/v1.7.1...v1.7.2
[1.7.1]: https://github.com/zickrian/isle/compare/v1.7.0...v1.7.1
[1.7.0]: https://github.com/zickrian/isle/compare/v1.6.0...v1.7.0
[1.6.0]: https://github.com/zickrian/isle/compare/v1.5.3...v1.6.0
[1.5.3]: https://github.com/zickrian/isle/compare/v1.5.2...v1.5.3
[1.5.2]: https://github.com/zickrian/isle/compare/v1.5.1...v1.5.2
[1.5.1]: https://github.com/zickrian/isle/compare/v1.5.0...v1.5.1
[1.5.0]: https://github.com/zickrian/isle/compare/v1.4.0...v1.5.0
[1.4.0]: https://github.com/zickrian/isle/compare/v1.3.1...v1.4.0
[1.3.1]: https://github.com/zickrian/isle/compare/v1.3.0...v1.3.1
[1.3.0]: https://github.com/zickrian/isle/compare/v1.2.1...v1.3.0
[1.2.1]: https://github.com/zickrian/isle/compare/v1.2.0...v1.2.1
[1.2.0]: https://github.com/zickrian/isle/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/zickrian/isle/compare/v1.0.6...v1.1.0
[1.0.6]: https://github.com/zickrian/isle/compare/v1.0.5...v1.0.6
[1.0.5]: https://github.com/zickrian/isle/compare/v1.0.4...v1.0.5
[1.0.4]: https://github.com/zickrian/isle/compare/v1.0.3...v1.0.4
[1.0.3]: https://github.com/zickrian/isle/compare/v1.0.2...v1.0.3
[1.0.2]: https://github.com/zickrian/isle/compare/v1.0.1...v1.0.2
[1.0.1]: https://github.com/zickrian/isle/compare/v1.0.0...v1.0.1
[1.0.0]: https://github.com/zickrian/isle/compare/v0.9.0...v1.0.0
[0.9.0]: https://github.com/zickrian/isle/compare/v0.8.1...v0.9.0
[0.8.1]: https://github.com/zickrian/isle/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/zickrian/isle/compare/v0.7.3...v0.8.0
[0.7.3]: https://github.com/zickrian/isle/compare/v0.7.2...v0.7.3
[0.7.2]: https://github.com/zickrian/isle/compare/v0.7.1...v0.7.2
[0.7.1]: https://github.com/zickrian/isle/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/zickrian/isle/compare/v0.5.0...v0.7.0
[0.5.0]: https://github.com/zickrian/isle/compare/v0.4.1...v0.5.0
[0.4.1]: https://github.com/zickrian/isle/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/zickrian/isle/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/zickrian/isle/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/zickrian/isle/compare/v0.1.2...v0.2.0
[0.1.2]: https://github.com/zickrian/isle/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/zickrian/isle/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/zickrian/isle/releases/tag/v0.1.0
