# Settings

Every setting of Isle, page by page, with what it is when Isle is first installed.

- [Opening Settings](#opening-settings)
- GNOME: [Island](#island) · [Bar and Dock](#bar-and-dock) · [Pages](#pages) · [Alerts](#alerts) ·
  [Assistant](#assistant) · [AI Agents](#ai-agents) ·
  [AI Usage](#ai-usage) · [About](#about)
- [How some of it works](#how-some-of-it-works): [Home](#how-home-is-laid-out),
  [full screen](#full-screen-and-sharing), [events and accounts](#calendar-events-and-accounts),
  [the lyrics' pin](#keeping-the-lyrics-open)
- [Windows](#windows)

**On GNOME, a fresh install is a black notch on a see-through top bar, and nothing else.** Isle's items and clock in
the bar, its dock, the blurred overview, Hide the top bar and Follow Blur My Shell are all off until you turn them on.

## Opening Settings

On GNOME, click the gear in the open island, or Isle's gear in the **Extensions** app. On Windows, click the gear in
the open island, or right-click the island or its icon in the notification area and choose Settings.

A change shows at once. **About → Reset all settings** puts every setting back; your reminders, events and clipboard
history stay.

A row is hidden or grey while it has no effect: "Island height", for example, shows only for a notch outside the top
bar.

## Island

### Look

| Setting | What it does | Default |
|---|---|---|
| Follow Blur My Shell | The island, the menus of Isle's bar items, the dock and the top bar take the blur and colour Blur My Shell gives the top bar. Isle's own look settings are grey meanwhile, and kept. Shown only with that extension installed | Off |
| Theme | **Black**; **Glass**, what is behind it blurred, clear or smoked; **Clear Glass**, the same with more showing through; **Crystal**, rippled clear glass | Black |
| Glass | With the Glass theme: from Clear to Dark | Clear |
| Blur pill with Blur My Shell | Glass and Clear Glass pills take their blur from Blur My Shell's Popups. Shown only with that extension installed | Off |
| Shape | **Notch**, joined to the top of the screen, or **Pill**, floating free | Notch |
| Size | **Standard** or **Large**: larger type, pages and alerts, and a slightly taller top bar | Standard |
| Island inside the top bar | The closed island stays within the bar and never covers a window; off, it hangs below it | On |
| Island height | A notch outside the top bar: how far it hangs, 24 to 40 px | 30 px |
| Space below the island | A notch inside the top bar: a little room between it and the windows below | On |
| Split pills | With the pill shape: a second and a third activity each get a round pill of their own | Off |
| Capture button | A screenshot button in the open island. The island closes and GNOME's screenshot tool opens | Off |
| Icon-only tabs | The open island's tabs show no names | Off |

The island also follows GNOME's Text Size (Settings → Accessibility), as far as it fits the display.

### Clock

| Setting | What it does | Default |
|---|---|---|
| Time format | 12- or 24-hour wherever Isle shows the time | As GNOME |
| Seconds | As the system's clock, always, or never | As system |
| Show AM/PM | Beside a 12-hour clock | On |
| Clock in the island | Off, the closed island keeps its size and shows no time; the open one still does | On |
| Show the date | The day beside the time on the closed island ("Fri 6") | Off |
| Song title instead of the clock | While music plays, its title and artist take the clock's place | Off |

### Behaviour

| Setting | What it does | Default |
|---|---|---|
| Open | **On hover** or **On click** | On hover |
| Rest before opening | How long the pointer rests on the island first, 60 to 1000 ms | 120 ms |
| Open and close speed | How long the island takes to open and close, from 0.25 s (Snappy) to 1 s (Slow) | 0.55 s |
| Switch tabs on hover | Resting the pointer on a tab opens its page | Off |
| Auto-hide | **Always**, **With the top bar** when another extension hides it, or **Beside windows** that reach the top. Alerts still show, and pointing at the island's place brings it back | Off |
| Hide after | Seconds without the pointer before it hides, 1 to 60 | 3 |
| Reveal in full screen | Pushing the pointer up against the top edge of a full-screen app shows the island until the pointer leaves | Off |
| Privacy indicators | Dots while the camera, microphone or screen sharing is in use | On |
| Display | With several displays: the main one, the one in use, or all | Main display |
| Rest as | Where the auto-hidden island waits: out of sight, or a small tab at the top edge | Out of sight |

## Bar and Dock

GNOME only. The top bar keeps GNOME's height, type and spacing. As Isle comes, it only makes the bar see-through.

### Top Bar

| Setting | What it does | Default |
|---|---|---|
| Hide the top bar | Windows fill the display, and Quick Settings open from the island. Other indicators in the bar are hidden too | Off |
| Isle's top bar | Turns on every item below and the clock at once, and gives the bar's menus the island's look | Off |

### Items

| Setting | What it does | Default |
|---|---|---|
| Show the items | Whether the five below show at all | Off |
| Isle menu | Isle Settings, Lock, Suspend, Restart and Power Off | On |
| App name | The app in use; click for its windows and Quit | On |
| Window menu | Minimize, Maximize, Tile, Move to Workspace and Close | On |
| Workspaces | A dot each: click or scroll to switch. Takes the place of GNOME's | On |
| Assistant | A sparkle that opens the assistant | On |

Other extensions' items stay theirs. Those with no room beside the island wait behind "+n".

### Top Bar Clock

| Setting | What it does | Default |
|---|---|---|
| Clock in the top bar | At the left or right end of the bar. A click opens the Calendar | Off |
| Top bar clock shows | The time, the day and time, the date and time, or the date only | Date and time |
| Keep the island's clock too | Off, the closed island shows no time while the bar does | On |

### Top Bar Colour

| Setting | What it does | Default |
|---|---|---|
| Colour the top bar | Isle sets how see-through the bar is. Off, your theme or another extension styles it, and Isle only fits it round the island | On |
| Colour | Black with white text, or white with dark text | Black |
| Opacity | From see-through glass (0%) to solid (100%) | 0% |
| Black top bar beside windows | The bar turns black while a window reaches it | Off |
| Dark text on a light wallpaper | The text and one-colour icons of a see-through bar turn dark over a light wallpaper | Off |

### Dock

| Setting | What it does | Default |
|---|---|---|
| Isle's dock | GNOME's dash at the bottom of the main display, with the same apps, order and menus. If Dash to Dock or Ubuntu Dock runs, Isle asks before turning it off, and turns it on again when Isle's dock goes | Off |
| Look | Black, Glass, Clear Glass, Crystal, or a colour of your own | Black |
| Glass | With the Glass look: from Clear to Dark, apart from the island's | Clear |
| Colour, Opacity | With a colour of your own: which, and how solid | `#1c1c1e`, 100% |
| Auto-hide | The dock slides off the screen when a window covers it (and comes back once none does), or always, and windows get its place. Rest the pointer on the bottom edge under it to bring it up over them; it goes again as the pointer leaves, and always shows in the overview | Off |
| Magnify under the pointer | Icons grow as the pointer passes; the dock keeps its length | On |
| Trash | At the end of the dock | On |

Isle's dock does not show while another extension's panel has replaced the top bar.

### Overview

| Setting | What it does | Default |
|---|---|---|
| Blur the overview's background | Your wallpaper, blurred, behind Activities in place of plain grey. Left to Blur My Shell while that is on | Off |

## Pages

### Tabs

A switch for each tab of the open island, and arrows to move it. **Reset Order** puts Isle's own order back. The
island keeps at least one page.

| Tab | What it has | Default |
|---|---|---|
| Home | The cards picked under Home, below | On |
| Music | The player and the lyrics, while there is a song | On |
| Notifications | The list to look back at. Alerts show either way | On |
| Timer | Focus sessions and breaks | On |
| Reminders | Your to-do list | On |
| Agents | What your coding agents are doing; the same switch as **Live sessions** under AI Agents. Its tab shows while one is open | On |
| Shelf | Clipboard history, the files tray, and sharing with a phone | On |
| Calendar | The month, its events and world clocks | On |
| Apps | Time spent in each app, kept on this computer for 30 days. Nothing is timed while it is off | Off |
| Devices | Connected Bluetooth devices and their batteries. Its tab shows while one is connected | Off |
| AI Usage | Your AI plans' limits. Its tab shows once a plan is found | On |
| System Monitor | CPU, GPU, memory and network | Off |
| AI Assistant | The sparkle in the open island, and the assistant's shortcut | On |

### Home

A switch for each page's card. Notifications, Timer, Reminders and Calendar are on; Music, Apps, Devices, AI Usage and
System Monitor are off. A card needs its tab on, and Music's shows only with a song. Shelf has no card.

| Setting | What it does | Default |
|---|---|---|
| System card | Bars: CPU and memory. Tiles: CPU with its temperature, GPU, memory and disk, each a small ring; one this computer can't read is left out | Tiles |

### Shortcuts

One shortcut a page, none at first. The same shortcut closes the island again. **Super+V** opens the Calendar; press it
on the Shelf's row to give it to the clipboard history instead.

### Music

| Setting | What it does | Default |
|---|---|---|
| Album covers | Off, a music note stands in their place | On |
| Lyrics | Look up the playing song on LRCLIB | On |
| Lyrics from NetEase too | When LRCLIB has none; sends the song's title and artist to music.163.com | Off |
| Seekbar moves with the music | The played part swells as loud as the song | Off |
| Bars move with the music | The closed island's bars rise with the song, low notes on the left | Off |

The last two need [cava](https://github.com/karlstav/cava) from your distribution's packages. Isle runs it only while
what it moves is on screen. It listens on this computer and sends nothing.

### Reminders

On GNOME, the tasks of the accounts in GNOME's Settings → Online Accounts (Google, Nextcloud and others) can show beside
your reminders. So can the projects of [Super Productivity](https://super-productivity.com), with its timer.

| Setting | What it does | Default |
|---|---|---|
| Tasks from your accounts | Shows the lists that can be changed; until it is on, Isle opens none | Off |
| Super Productivity | Its projects and tasks, with its timer | Off |
| Access token | Kept in your keyring; × removes it, to put in another. In Super Productivity, open Settings → General, scroll down to Misc Settings, turn on the local REST API and copy its access token | None |
| Task lists | A switch for each list. Calendars that may hold tasks too are behind Show, and Hide puts them away | The lists Isle found |
| New reminders go to | This computer, one of the lists that are on, or Super Productivity's Inbox; a list you are looking into goes first. Automatic, or while that list is out of reach: this computer while it has reminders, else the first list that takes one | Automatic |
| Layout | Automatic is one list for one account, and lists beside the tasks for more, or for several projects of Super Productivity; or One list, Lists and tasks, Cards | Automatic |
| Tasks to show | Today (with what is overdue, and reminders without a day) or All; on the page, Home and the count | Today |
| Timer when closed | The task Super Productivity is timing, beside the closed island's clock: Time only, the title just for a moment as it starts; Title and time; or Off | Time only |
| Count when closed | How many are left, on both sides of the closed island's clock, while nothing else shows there; or beside a song's cover, in place of its bars | Off |

On the Reminders page itself: hold a list and move it to put the lists in another order, and click the two chips beside
"New reminder" to pick where the next ones go and for which day.

### Timer

| Setting | What it does | Default |
|---|---|---|
| Do Not Disturb while focusing | Silences notifications during a focus session and puts them back after it | On |

The lengths are on the Timer page itself, under **More**: 25 minutes of focus, 5 of break, and a long break of 15 after
4 sessions, or one of the presets (25 / 5, 50 / 10, 90 / 15). Breaks and focus sessions start by themselves; each has a
switch there.

### Clipboard, Files and Devices

| Setting | What it does | Default |
|---|---|---|
| Keep clipboard history | Text, links, images and files you copy, on this computer only | On |
| Hide clipboard history while sharing | Nothing copied shows in the island while you share or record the screen | On |
| Clear history | Deletes it; pinned items are kept | |
| Open for a dragged file within | How near the island a dragged file opens the Shelf, 20 to 300 px | 120 px |
| Layout (Devices) | A row each, or side by side with each battery as a ring | A row each |
| Never Keep Copies From | Apps whose copies are never kept | KeePassXC, Bitwarden, 1Password, Secrets, Seahorse, Proton Pass |

### Apps

**Clear app usage** forgets every day recorded so far. The app in front is timed; five minutes without input pause it,
unless a video keeps the screen awake.

### System Monitor

| Setting | What it does | Default |
|---|---|---|
| CPU, GPU, Memory, Network | A switch for each card. The GPU's needs a driver that reports its use | On |
| Graphs | Each card's last minute as a small graph | On |
| Refresh interval | Seconds between samples, 1 to 10. Isle samples only while the page, or its card on Home, shows | 2 |

### World Clocks

**Show world clocks** (on) puts them under the day's events. **Add a City…** edits the same list as GNOME's calendar
menu and the Clocks app.

## Alerts

### Notifications

| Setting | What it does | Default |
|---|---|---|
| Notifications | Apps' notifications in the island. Off, GNOME shows its own banners | On |
| Show for | How long one stays, 4 to 8 seconds. The pointer on it holds it | 4 seconds |
| Over full-screen apps | Alerts show over a video or a game; off, they wait until it leaves full screen | Off |
| Taller page | The Notifications page grows by up to three notifications | On |
| Only as tall as needed | It grows with what there is to show; off, always to its tallest | On |

### System

| Setting | What it does | Default |
|---|---|---|
| Volume and brightness | In the island instead of the centre of the screen, on the lock screen too | On |
| Volume in the island only | With several displays: not on the others as well | Off |
| Charging and battery | Plugged in, unplugged, full and low | On |
| Network | When the connection drops | On |
| Bluetooth | A device connecting, with its battery | On |
| Bluetooth battery | A device's battery at 20, 10 and 5% | On |
| Caps Lock | When it turns on or off | On |

These wait during Do Not Disturb, except the volume, the brightness and a low battery.

### Music, Calendar and Timer, Calls

| Setting | What it does | Default |
|---|---|---|
| New song | Shows the song for a moment as the track changes | On |
| Calendar events | An alert before each event with a time and another as it starts, with Join for a Meet, Zoom or Teams link | On |
| Minutes before an event | 0 to 60; 0 for the alert at the start only | 5 |
| Sounds | A chime as a focus session or break ends, and for reminders | On |
| Calls in the island | The call's length, mute and a way back to it | On |
| Live preview | The call's window, live in the open island | On |

## Assistant

[Voice assistant](assistant.md) says how it works and how to set it up.

| Setting | What it does | Default |
|---|---|---|
| AI Assistant | Off, Isle never asks an AI | On |
| Shortcut | Opens the assistant and listens | Super+I |
| AI | Which one answers, of those installed | Automatic: the first signed in |
| Model | Only those your plan includes | Sonnet with Claude Code, a light Gemini model with Antigravity, else the AI's own default |
| Speech recognition | Tiny (44 MB), Base (82 MB), Small (265 MB) or Medium (823 MB). Bigger is more accurate and slower | Small |
| Language | Any, Indonesian or English, Indonesian, or English | Any (detected) |
| Keep the conversation | Until midnight, or 2 hours or 30 minutes without a word | Until midnight |
| Clear the conversation now | Deletes it here, and the AI's copy | |
| Use selected text | Sends the text you selected with the request; never from terminals or password managers | Off |
| Read notifications | Lets the AI read your recent notifications | Off |
| Shape | One of 25: round shapes, animals and objects | Circle |
| Colour | One of 11, each object's own colours (Natural), or one of your own | Cloud |
| Glow | The light along the island's edge: Match, Classic or Custom | Match |

## AI Agents

Only the agents found on this computer are listed. See [AI agents](ai-usage.md#ai-agents). On Windows these are in Alerts.

| Setting | What it does | Default |
|---|---|---|
| Claude Code, Codex, OpenCode | Answer it from the island and see what it does. Off, Isle takes its hooks out | On |
| Accounts | With several of Claude Code's: off, nothing of that account shows, its plan's usage neither, and it asks in its terminal alone | On |
| Codex permission cards | Off, what Codex asks goes straight back to it, so it asks or approves by itself. Its alert when it is done stays | On |
| Questions and plans | Answer the agents' questions and approve Claude Code's plans from the island; Codex's with Live sessions on | On |
| When one waits for you | An alert, for what you answer in its terminal | On |
| When one is done | An alert, with how its last message begins | On |
| Live sessions | What each session is doing, on an Agents page and the closed island | On |
| Numbers on the page | A session's tasks, and how much of its plan's limits is used | On |
| Write to them | A field on the Agents page to write to each session, and Reply when one is done | On |
| Sessions (Closed island) | Barely there: the agent's logo, which breathes while it works and has a sign once it needs you or is over. A ring with their state: blue at work (it fills with the tasks), amber when one needs you, green when done, red on an error. Or a dot each, a mark each, how many, or nothing | Barely there |
| Ring | With a dot, a mark or how many: round the agent's logo, the plan used, the tasks done, or no ring. The first two styles show the plan only near its end | Plan used |
| Plan in the ring | With several accounts: the session's own, one account's, or a ring for each | The session's own |

## AI Usage

[AI usage](ai-usage.md) says where the numbers come from.

| Setting | What it does | Default |
|---|---|---|
| Show AI usage | The Usage page and its warnings. Off, Isle asks no one | On |
| Claude, ChatGPT, Grok, OpenCode, Qwen Code | One switch each, for those found on this computer | On |
| Antigravity | Read with its own app when the Usage page opens | Off |
| Show (Layout) | With several plans: one at a time, all in rows, or all side by side | One at a time |
| When a limit resets | The time left, the time of day, or both; where there is little room, the time left alone (GNOME) | Time left |
| Order | Which plan comes first | Isle's own |
| Warn at | Share of a limit, 50 to 99% | 80% |
| Warn again at | Share of a limit, 50 to 100% | 95% |

## About

The version, and **Update** when a newer one is out; **Check for new versions** (on), which asks GitHub once a day;
links to the project and its issues; **Copy a bug report**; and **Reset all settings**.

## How some of it works

### How Home is laid out

The cards follow the tabs' order. Click a card to open its page; its buttons (play, the timer's start, a reminder's
tick) work on the card. Up to three cards sit in one row. Four or more take two rows, the larger half on top, with
Music counting as two; a third row comes only on a display too narrow for two.

The island opens on the page of the alert showing, else the page you picked in the last five minutes, else what is
urgent (a call, unseen notifications), else Home.

### Full screen and sharing

While a window is full screen the island stays away, and alerts, notifications and reminders wait until it is gone. A
burst comes as one alert ("6 new notifications"), each still unread in the list. A reminder stays until you are back
at the computer. **Reveal in full screen** and **Over full-screen apps** change this.

While you share or record the screen, alerts leave out what notifications say, and the clipboard history and the call's
preview are hidden.

### Calendar events and accounts

On the Calendar page, pick a day and type a title. **Time** sets a start and an end; without one the event lasts all
day. The pencil on an event changes it: Isle's own events, and those of a connected calendar you may edit, unless they
repeat. For an event over several days, only the title can be changed.

**Accounts** in the page's header opens GNOME Online Accounts. Add an account and turn on its Calendar; GNOME syncs it,
and its events show beside Isle's own. To disconnect it, turn Calendar off there or remove the account.

### Keeping the lyrics open

The pin beside the song's title on the lyrics keeps the island open on them with the pointer away. It lets go when you
press it again, when the island closes, when the song or its lyrics go, or when an alert comes.

## Windows

**A fresh install is a black notch with Isle's top bar beside it**, in a space of its own at the top of the screen.
An Isle updated from 1.9.0 or older keeps the bar as it was: off, unless you had turned it on.

Isle for Windows has its own Settings window with eight sections. What it lacks is GNOME's only:
[Isle on each system](platforms.md#what-isle-does-on-windows) says why.

### Island on Windows

| Setting | What it does | Default |
|---|---|---|
| Island | Black, or Glass: blurred on Windows 11 with a graphics card, tinted otherwise | Black |
| Glass | With Glass: from Dark to Light | Light |
| Shape | Notch or Pill | Notch |
| Split pills | With the pill shape: each activity in its own pill, up to three | Off |
| Capture button | A button in the open island that takes a screenshot | Off |
| Icon-only tabs | Tabs without names | Off |
| Time format | As Windows, 24-hour or 12-hour | 24-hour |
| Seconds | As Windows, shown or hidden | As Windows |
| Show AM/PM | With the 12-hour format | On |
| Clock in the island | The time on the closed island | On |
| Show the date | The day beside it ("Thu 26") | Off |
| Song title in the closed island | In the clock's place while music plays | Off |
| Open on hover | Off, only a click opens it | On |
| Hover delay | 60 ms to 1 second | 120 ms |
| Switch tabs on hover | Resting the pointer on a tab opens its page | Off |
| Open and close speed | 0.25 s to 1 s | 0.55 s |
| Windows and the island | **Over windows**, or **Its own space** at the top that windows stop below | Its own space |
| Top bar | With its own space: from see-through glass to black | Glass |
| Auto-hide | Off, Always, or while a window is at the top | Off |
| Hide after | 1 second to 1 minute | 3 seconds |
| Small tab | Leaves a small tab at the top while hidden | Off |
| Display | The main one, the one in use, or all | Main display |
| Hide in full screen | Out of the way of games and videos | On |
| Reveal in full screen | Push the pointer up against the top edge to show it | Off |
| Alerts over full-screen apps | They show over a video or a game | Off |
| Privacy indicators | Dots while the camera or microphone is in use | On |
| Hide Isle from screen captures | Leaves the island out of screenshots, recordings and shared screens | Off |
| Start with Windows | Isle starts as you sign in | As chosen in the setup (on) |

The island's size follows Windows' display scale; it has no setting.

### Top Bar on Windows

**Show top bar** (on) puts a bar beside the island and keeps the top of the screen for it; turned off, that space goes
too. **Colour** goes from see-through glass (as it comes) to black. Each item has a switch, all on:

| Item | What it shows | A click |
|---|---|---|
| Active app | The icon and name of the app in front | |
| Microphone in use | Shown while an app uses it | Which apps, and mute |
| Volume | Its level, or muted | A slider and mute; the wheel changes it too |
| Network | Wi-Fi with its signal, or the cable | Wi-Fi's switch and the networks nearby |
| Battery | Its level, on a PC that has one | Time left, and Battery saver's state |
| Date and time | The date and the time | The Calendar page |

### Calendar and Pages on Windows

| Setting | What it does | Default |
|---|---|---|
| Calendar events | An alert before each event with a time, and as it starts | On |
| Minutes before an event | At the start only, or 1 minute to 1 hour before | 5 minutes |
| Show world clocks | Windows' additional clocks, under the day's events | On |
| Tabs | As on GNOME, without the assistant's switch. System Monitor shows the disk too | All but Apps, Devices and System Monitor |
| Home | A switch for each page's card, as on GNOME | Notifications, Timer, Reminders, Calendar |
| System card | Bars: CPU and memory. Tiles: CPU with its temperature, GPU, memory and the disk, a small ring each | Tiles |
| Keep clipboard history | What you copy, on this PC only | On |
| Never keep copies from | Apps whose copies are never kept | KeePassXC, Bitwarden, 1Password, Proton Pass |
| Shortcuts | One a page | None |
| Do not disturb while focusing | Isle's own alerts wait; Windows lets no app turn on its own Do not disturb | On |

### Alerts on Windows

| Setting | What it does | Default |
|---|---|---|
| Show notifications from your apps | Reads Windows' own notification list on this PC. Shown while Windows shares none with Isle | Off |
| Leave notifications to Windows' own banners | No alerts in the island; the page still lists them | Off |
| Taller page, Only as tall as needed | As on GNOME | On |
| Show the new song | For a moment, as the track changes | On |
| Album covers | Off, a music note in their place | On |
| Lyrics | From LRCLIB | On |
| Lyrics from NetEase too | When LRCLIB has none | Off |
| Seekbar moves with the music | Needs nothing else installed | Off |
| Volume and brightness | In the island as well as in Windows' own flyout, which no app can hide | On |
| Network, Caps Lock, Charging and battery, Bluetooth, Bluetooth battery | One switch each | On |
| Calls in the island, Live preview | As on GNOME | On |
| Sounds | As on GNOME | On |
| Claude Code, Codex, Codex permission cards | As on GNOME | On |

### AI Usage, Assistant and About on Windows

- **AI Usage** lists Claude, ChatGPT and Antigravity (off), with the same layouts, order and warnings as on GNOME.
- **Assistant** has its switch (on), the shortcut (Win+Alt+I), the AI and its model, how long a conversation is kept,
  the selected text and notifications (both off), and its shape, colour and glow. There is no speech recognition: it
  is typed to.
- **About** has the version, **Look for new versions** (on), **Copy a bug report** and **Reset all settings**.
