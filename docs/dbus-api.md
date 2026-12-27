# isled D-Bus API

`isled` owns `io.github.zickrian.isle.Daemon` on the session bus and serves every
interface at `/io/github/zickrian/isle/Daemon`. State is exposed as read-only string
properties holding JSON, with `PropertiesChanged` emitted on every change.
Timestamps are milliseconds since the Unix epoch; durations are
milliseconds unless the name says `_us` (microseconds).

Methods that read what the user copied (`Clipboard1.GetText` and `Search`), steer the
assistant (every `Assistant1` method but `ClearChat`), answer an AI agent
(`Agents1.Resolve`, `Answer`, `SetPresent` and `SetQuestions`), change an AI's settings (`Agents1.SetHooked` and `SetLive`), read what the
agents do (`Agents1.Sessions`) or share
with a phone (`Share1.Start`, `Stop` and `Answer`) answer GNOME Shell only, where the extension runs; any other caller gets
`org.freedesktop.DBus.Error.AccessDenied`.

`isled --version`, `isled --doctor` (what works: the service, speech
recognition, each AI's install and sign-in, and whether its alerts are on) and
`isled --report` (that, the versions and recent logs, for a bug report) print
and exit. `isled --unhook-all` takes Isle's alert hooks out of Claude Code's
and Codex's settings (`uninstall.sh` runs it), one line per AI. A second
`isled` started by hand exits at once ("already running") and leaves the
running one alone.

## io.github.zickrian.isle.Media1

The active MPRIS player: the one picked with `Choose` while it runs, else the one playing, else the one
that played last, a paused song before a browser's media that rests. Another player starting to play ends
the pick. A player put away with `Dismiss` is left out until it plays again.

| Member | Signature | |
|---|---|---|
| `PlayPause()`, `Next()`, `Previous()` | | Control the active player. |
| `SetPosition(x position_us)` | | Seek to an absolute position. |
| `Raise()` | | Bring the player's window to the front. |
| `Choose(s name)` | | Show and control the player `name` (from `Players`). |
| `Dismiss()` | | Put the active player away until it plays again (the Music page's ×); another shows, or none. |
| `SetLyrics(b enabled)` | | Look lyrics up online (LRCLIB), or not; off, `Lyrics` says `off`. The extension sends its setting whenever isled appears. |
| `SetLyricsNetease(b enabled)` | | Also look a song LRCLIB has no lyrics for up on NetEase Cloud Music (`music.163.com`), or not; off until said. Its answers are cached apart, so LRCLIB's stand with it off again. |
| `SetWatching(b watching)` | | While on, read the active player at once and then every second it plays (every 0.35 s to confirm a read that fell behind or while it buffers, every 0.5 s after a read that was off or while a new speed is measured, every 10 s after a read failed). The extension turns it on only while the open island shows the position (the player or lyrics), and sends it again whenever isled appears; off, isled sets no timer at all. |
| `NowPlaying` | `s` | `{available, identity, desktop_entry, status, title, artist, album, art_path, length_us, position_us, sampled_at_ms, rate, can_go_next, can_go_previous, can_play_pause, can_seek, resting}`; `resting`: a browser's media that is over (paused at its end, or paused for a minute), which the closed island leaves out |
| `Lyrics` | `s` | `{track, status, lines: [{time_ms, text}]}`; `status` is `none`, `loading`, `synced`, `plain` (lines have `time_ms` -1), `instrumental`, `not_found`, `error` (LRCLIB could not be reached), `unavailable` (LRCLIB answered but is busy or failing) or `off` (turned off with `SetLyrics`); isled retries `error` and `unavailable` on its own. |
| `Players` | `s` | `[{name, identity, desktop_entry, playing, active}]`, sorted by name; empty unless two or more players run. |

The position is sampled when something changes, and while watched (see
`SetWatching`) every second as well: MPRIS signals no progress, and players
signal stalls, ads and seeks made inside them unreliably. While playing, the
current position is `position_us + (now - sampled_at_ms) * 1000 * rate`.
A player that reports position 0 while it is still playing (Firefox and Zen do)
does not move that sample; a `Seeked` signal does, and its position is the one
kept. A browser's read more than 1.5 s behind the sample is kept only once the
next read moved on from it at a speed a player plays at (a stall, not a stale
read); so is a 0 from any player's poll. Firefox reads whole seconds, cut
down: once three reads in a row are whole seconds, a read moves the sample
only when the sample falls outside the second after it. `rate` is the player's `Rate`, unless
two agreeing steps between reads show another speed (0.25–4, a player that keeps
`Rate` at 1 while it plays faster); that measure ends with a seek, a pause, the
song or a new `Rate`. While two reads in a row stand at the same place though
the player says it plays (buffering), `rate` is 0 until a read moves on. A length that disappears for the same track is kept.
While playing with no length yet, isled reads the player again after 1s and
after 3s. A relative seek, used when the player gives no track id, is measured
from this position when the player's own `Position` read is 0.

The control methods only fail when no player is running. They return
without waiting for the player, so a slow player cannot hold the daemon up;
if the player then rejects the command, isled only logs it.

Downloaded covers and the lyrics found (or not) are cached in `~/.cache/isle`
(`art`, `lyrics`, `lyrics-netease`), the newest 500 songs' of each, trimmed as
each is written.

## io.github.zickrian.isle.Pomodoro1

| Member | Signature | |
|---|---|---|
| `Start()` | | Start a focus session, or resume a paused phase. |
| `StartPhase(s phase)` | | Start `focus`, `short_break` or `long_break` right away (`idle` stops). |
| `Pause()`, `Stop()`, `Skip()` | | `Skip` ends the phase early without counting it. |
| `SetConfig(s json)` | | Replace the configuration (below). |
| `State` | `s` | `{phase, running, ends_at_ms, started_at_ms, remaining_ms, duration_ms, completed_sessions, sessions_before_long_break, today_sessions, today_focus_ms}`; `phase` is `idle`, `focus`, `short_break` or `long_break`; `started_at_ms` is when the phase first ran, null while it waits to be started (a focus session after a break, without `auto_start_focus`). |
| `Config` | `s` | `{focus_minutes, short_break_minutes, long_break_minutes, sessions_before_long_break, auto_start_breaks, auto_start_focus}` |
| `PhaseFinished(s finished, s next)` | signal | A phase ran out (not emitted for `Skip` or `Stop`). |

## io.github.zickrian.isle.Todo1

| Member | Signature | |
|---|---|---|
| `Add(s text) → t id` | | Adds a task; a blank title is refused, and one over 200 characters, or a 501st task, with `LimitsExceeded`. |
| `SetDone(t id, b done)`, `Rename(t id, s title)`, `Remove(t id)`, `ClearDone()` | | Finished tasks are cleared at midnight. `Rename` refuses a title over 200 characters as `Add` does. |
| `Items` | `s` | `[{id, title, done, done_at_ms}]`; `done_at_ms` is when the task was ticked off, or null. A longer title an older isled kept is shown cut to 200 characters, and kept whole. |

## io.github.zickrian.isle.Tasks1

The open tasks of the online lists turned on in Settings (Google Tasks, Nextcloud, Microsoft To Do, GNOME's own),
through Evolution Data Server: GNOME Online Accounts signs in, and isled never sees a password or token. Every method but
`Sources` is GNOME Shell's alone (`AccessDenied` otherwise), and the tasks are no property, which any program on the bus could read.
isled keeps no copy on disk. A list's id is its provider and that provider's own id, `eds:<source uid>`. Super
Productivity's projects are lists too, `sp:<project id>`, after the others, through its local REST API; its access token is
read from the keyring and never comes this way.

| Member | Signature | |
|---|---|---|
| `Sources() → s` | | The lists there are, `[{id, name, account, color, calendar, local}]`; `calendar` is one that is a calendar as well, `local` GNOME's own on this computer. Their names only: none is opened. The one method any program may call, as EDS itself tells any as much. Fails (Failed) while EDS can't be asked. |
| `Suggest() → as` | | The lists worth turning on: not read only, nor a calendar or a list on this computer that holds no task. Opens each. Fails (Failed) when there is none and some could not be opened: ask again later. |
| `SetLists(as lists)` | | Follows exactly these (50 at most), in this order; the extension sends it as it finds isled. Followed lists are live views, not polled. |
| `Get() → s` | | `[{id, name, account, color, can: {add, complete, rename, remove, due, track}, state, tasks: [{id, title, due: {day, time}, recurring}], tracked: {task, title, color, spent_ms, estimate_ms, at_ms}}]`, soonest due first. `state` is `loading`, `ready`, `offline`, `signed-out`, `locked` (Super Productivity's token is in a locked keyring) or `unavailable`; `day` is `YYYY-MM-DD` and `time` `HH:MM` or null, in local time. At most 1,000 tasks a list; titles are cut to 500 characters, without control or direction marks. |
| `Add(s list, s title, s due)` | | `due` is `YYYY-MM-DD` or `""`. Any change that takes longer than 20 seconds is answered with `org.freedesktop.DBus.Error.Timeout`, and may still go through: it is not to be sent again. |
| `SetDone(s list, s task, b done)`, `Rename(s list, s task, s title)`, `Remove(s list, s task)` | | Changed in the account; everything Isle doesn't know in the task stays. Refused (Failed, in words to show) offline, on a read-only list, on a repeating task, and when it was changed elsewhere meanwhile. |
| `SetDue(s list, s task, s due)` | | Another day, `YYYY-MM-DD`, or `""` for none, where `can.due`. A task due at a time keeps it, on the new day. Refused as the others are, and (InvalidArgs) for a day that does not exist. |
| `SetSuperProductivity(b on, b timer)` | | Follows Super Productivity, or stops and forgets it; the extension sends it as it finds isled. `timer`: the task it times shows on the closed island, so it is asked every 15 seconds while one is timed; without it, only with the page open. Before any of its projects were read there is one list, `sp:not read`, telling its `state`: `offline` when it isn't open, `signed-out` without a token it takes. |
| `SetWatching(b watching)` | | Whether the Reminders page is open: Super Productivity is asked every 5 seconds meanwhile. |
| `Look()` | | Super Productivity was just opened, closed or used: it is asked once what is new. |
| `StartTracking(s list, s task)`, `StopTracking(s list, s task)` | | Times a task, where `can.track`, or stops if it is still the one being timed; `tracked` then says which, its time so far as of `at_ms` (Unix time) and going up since, and its estimate (0: none). Starting is refused while another device times one. |
| `Refresh()` | | Has the servers asked for news, at most once a minute; those of lists that fail, each time. |
| `Changed()` | signal | `Get` has something new. Goes to every program, so it carries nothing. |

## io.github.zickrian.isle.Calendar1

Isle's own calendar events, kept in `~/.local/share/isle/calendar.json`.
Times are local wall-clock times. (Events of the desktop's calendars come
from GNOME Shell, not from here.)

| Member | Signature | |
|---|---|---|
| `Add(s date, s text) → t id` | | Adds an event on `date` (`YYYY-MM-DD`) from a line of text, taking its time from it: `Dinner 8:00 pm`, `Standup 9:00-9:15`, `Gym at 7pm`; without a time it lasts all day. A date that does not exist, or no title left, is refused with `InvalidArgs`. |
| `AddTo(s calendar, s date, s text) → s` | | As `Add`, to a desktop calendar: a uid `Calendars` lists, or `"isle"` for Isle's own; `""`, or a uid no longer there, tries each account calendar in order (without waiting on which only read: one that does turns the event down). When none takes it (read only, offline, signed out) the event is kept in Isle's own instead. A calendar out of reach (EDS offline, or its server not taking a TCP connection within 3 seconds; behind a proxy, EDS's word is taken) isn't written to, as EDS would only queue the event: the event waits in Isle's own (its `send`) and isled tries it again every 30 seconds with the same iCalendar uid, so it never lands twice; once there it leaves Isle's own. It stays in Isle's own for good when its calendar goes, or turns it down 10 times running. One its server had, with no answer within 20 seconds, counts as added, so it never shows twice; one still on its way to the server by then waits in Isle's own as above. Returns where it went: the calendar's uid, or `""` for Isle's own. |
| `AddDetails(s calendar, s date, s title, s start, s end) → s` | | As `AddTo`, with the title and times given apart (the Calendar page's time picker): `start` and `end` `HH:MM` or `""` (no start: all day; no end: none given), the title kept whole, numbers and times in it too. Fails (InvalidArgs) on a time that isn't `HH:MM`, an end not after the start, or no title. |
| `Update(t id, s date, s title, s start, s end)` | | Changes one of Isle's own events, keeping its id; arguments as `AddDetails`. Fails (InvalidArgs) when it is gone or waiting to be sent. |
| `RemoveDesktop(s source_uid, s event_uid)` | | Deletes a non-repeating event from a writable desktop calendar through Evolution Data Server (`RemoveObjects`). Read-only calendars and recurring events return an error. |
| `EditDesktop(s source_uid, s event_uid, s title, s date, s start, s end)` | | Changes a desktop calendar's event through Evolution Data Server (`ModifyObjects`): its title, and with a `date` its day and times (`""` keeps them). The uid, attendees, meeting links, reminders and anything else it holds stay as they were. A repeating event is refused (Failed: edit it in the calendar app), as is a calendar that only reads. The edit stamps `DTSTAMP` and `LAST-MODIFIED`, and new times raise `SEQUENCE`. |
| `Calendars() → s` | | The desktop's calendars a new event can go to, `[{uid, name, account, color}]` by account (its own calendar first) and name: those of Online Accounts and other accounts in Evolution Data Server, without the ones that only read (birthdays, weather, web subscriptions, and any EDS reports as not `Writable`, such as a subscribed holiday calendar) nor EDS's own on this computer. `[]` without accounts; fails (Failed) while EDS can't be asked (not running yet), so that is never taken for no accounts. |
| `Colors() → s` | | Every desktop calendar's colour, `{uid: "#rrggbb"}`, read only ones too: GNOME Shell's events name their calendar's uid on the first line of their id. `{}` without EDS. |
| `Parse(s text) → s` | | How `Add` reads `text`, without adding it: `{title, start, end}`, times as `HH:MM` or null. Fails (InvalidArgs) when no title is left. |
| `Remove(t id)` | | One waiting to be sent is taken out of its calendar too, in case a try with no answer got it there. |
| `MeetingLink(s source_uid, s event_uid) → s` | | The meeting link of a desktop calendar's event (the first two lines of the id GNOME Shell's calendar server gives it), or `""`. |
| `SetAlertMinutes(i minutes)` | | How many minutes before its start an event with a time sent to a desktop calendar (`AddTo`, and those sent later) reminds: a `VALARM` (`ACTION:DISPLAY`, `TRIGGER:-PT<minutes>M`), so a phone syncing the calendar reminds too. `0` reminds as it starts (`TRIGGER:PT0S`); `-1` (the default) for none; below -1 or over 1440 is refused (InvalidArgs). Not kept: the extension sets it from its event alerts whenever isled appears. |
| `Events` | `s` | `[{id, title, date, start, end, send?}]` by day and time; `start` and `end` are `HH:MM` or null (all day; no end given); `send` (`{calendar, uid}`) on one waiting to go to a desktop calendar out of reach (see `AddTo`). Events over 400 days old are forgotten. |

`AddTo` writes through Evolution Data Server: `CalendarFactory.OpenCalendar`,
`Calendar.Open`, `CreateObjects([event], 0)` and `Close`, each step given five
seconds. The event is one `VEVENT` with its times in UTC (an hour long without
an end; a whole day without a time), with a `VALARM` when it has a time and
`SetAlertMinutes` asked for one (0: at its start). `Calendars` reads the sources from
`org.gnome.evolution.dataserver.Sources5` (`ObjectManager.GetManagedObjects`),
leaving out those turned off, and those of an account whose calendars are off.
Each one left is opened once (`OpenCalendar`, and `Calendar.Open` when it
reads as read only, then asked again for up to 3 seconds, as a calendar just
opened reads as read only until it has reached its server) for its `Writable`
property. Writable is remembered while isled runs; read only, for an hour, and
only from a server that takes a connection (out of reach, EDS calls a calendar
read only for now).

`MeetingLink` reads the event from Evolution Data Server
(`org.gnome.evolution.dataserver.Calendar8`, else `Calendar7`:
`CalendarFactory.OpenCalendar`, then `Calendar.Open`, `GetObject(uid, "")` and
`Close`) and looks in its `X-GOOGLE-CONFERENCE`, `URL`, `LOCATION` and
`DESCRIPTION`, in that order, for the first `https://` link to Google Meet
(`meet.google.com`), Zoom (`zoom.us` or `*.zoom.us`, `/j/`, `/my/` or `/w/`),
Microsoft Teams (`teams.microsoft.com/l/meetup-join/` or `/meet/`,
`teams.live.com`) or Webex (`*.webex.com`). Answers are kept for six hours (at
most 256 events). Without EDS (not installed, masked or not answering within
five seconds) it is `""`; empty or over-long ids are refused with
`InvalidArgs`.

## io.github.zickrian.isle.Shelf1

| Member | Signature | |
|---|---|---|
| `Add(as uris)` | | Add local `file://` URIs (moved to the front if already there). The shelf holds 6 files: files that do not fit are refused with `LimitsExceeded`. Other URIs are skipped and reported with `InvalidArgs` once the rest are added. |
| `Remove(s uri)`, `Clear()` | | |
| `Refresh()` | | Drop items whose files no longer exist, shortly after it returns. A file that does not answer within two seconds (a network mount gone offline) stays. |
| `Items` | `s` | `[{uri, name, added_at_ms}]`, newest first. |

Files a phone sends (see `Share1`) are kept in the shelf's own folder,
`~/.local/share/isle/shelf`, as copied clipboard images are; taking one off
the shelf deletes it.

## io.github.zickrian.isle.Share1

Sharing the shelf with a phone (see SECURITY.md). While it runs, isled serves
one web page and the shelf's files over plain HTTP on the local network; off,
nothing listens and nothing runs.

| Member | Signature | |
|---|---|---|
| `Start()` | | Starts sharing, or keeps the session already running. It listens on one IPv4 address: the one on the interface of the default route (not a container's, VM's or VPN's), private first, Wi-Fi first; on a random port from 47830 to 47839. Fails (`Failed`, with words for the island) without a network, or with all ten ports taken. GNOME Shell only. |
| `Stop()` | | Stops sharing: the port closes, transfers under way end, pages say it stopped. GNOME Shell only. |
| `Code() → s` | | `{url, qr}`: the address with its token (`http://<address>:<port>/<token>`) and its QR code (level L, without the quiet zone) as rows of `0` and `1` (dark). Kept out of `State`, which any program on the bus can read. Fails while not sharing. GNOME Shell only. |
| `Answer(s id, b allow)` | | Allows or turns down the phone `id` in `asking`, and only that one; turned down, it is told so and its address can't ask again until sharing stops. `InvalidArgs` when no such phone asks. GNOME Shell only. |
| `Remove(s id)` | | Takes the allowed phone `id` off: it sees nothing more, its downloads and uploads stop at their next piece (a file half received is deleted), it is told so, and its address can't ask again until sharing stops. `InvalidArgs` when no such phone is in. GNOME Shell only. |
| `State` | `s` | No secret in it. Off: `{active: false, ended}`, `ended` being why the last session ended (`stopped`, `idle`, `locked`, `asleep`, `gone`, `network`: its address left the computer) or null. On: `{active: true, session, network, firewall, asking, phones, idle_minutes}`: `session` counts sessions (a new one has a new `Code`); `network` is `home`, `open` (Wi-Fi without a password, or OWE), `public` (a public address) or `unknown` (NetworkManager could not say); `firewall`, while ufw is on with a dropping input policy and no phone has got through yet, the command that lets the local network in, else null; `asking` is `[{id, device, address, code}]`, the phones waiting for an answer with the four digits each one's page shows; `phones` is `[{id, device, address, code, here}]`, those allowed. A phone is `here` while its page polls, it moves a file, its page is behind the phone's file picker (up to 5 minutes, said by `api/picking`), or it asked anything in the last 90 s; after a goodbye, 4 s unless it is back (a reload). Away (`here` false) it is still in, still counted, and back without a new Allow when it returns with its cookie from the same address; `Remove` takes it off. An ask lives its full 2 minutes, unless its page said goodbye. An address makes one new phone per 2 minutes, and phones that ended are kept 16 at most. `id` is the island's handle on a phone, never its cookie; `device` is one of a few fixed names ("iPhone · Safari", "Android phone · Chrome"). At most three phones asking or allowed. |
| `Received(s name)` | signal | A file from a phone landed on the shelf under `name`. |

Sharing ends on its own after 10 minutes without a download, an upload, a
phone picking files to send or an Allow (a page open and polling, its hellos
and goodbyes don't count; a transfer under way holds it), when
the screen locks (logind's `LockedHint`), when the computer goes to sleep, and
when the caller of `Start` leaves the bus, and when its network is not the one
it started on: its address gone from its interface, or the connection active
on that interface another, even with the same address (looked at as
NetworkManager reports a change; no polling; another device taking the default
route, a VPN or NetworkManager restarting change nothing, and no answer is
taken as no change).
The extension calls `Stop` when it is turned off.

The phone's side, all under `/<token>`: `GET /<token>` the page; `POST
api/hello` asks to connect (sets the `isle` cookie, `HttpOnly`,
`SameSite=Strict`; answers `{status, code}`, `status` being `asking`,
`allowed`, `denied`, `removed` or `expired`, or `403 {status: denied | busy}`,
or `403 {status: later, wait}` for a new phone from an address that made one
less than 2 minutes ago, `wait` the seconds left);
`GET api/state?v=<n>` where the phone stands (`code` while it asks) and, once
allowed, the shelf (`{v, status, items: [{id, name, size, kind, thumb, view}],
room, capacity, max_file, left}`), held up to 25 s until `v` changes or the
page goes; `POST api/bye` the page is going (closed, reloaded); `POST api/picking` the page goes behind the phone's file picker; `GET f/<id>` a file (`?view=1` shows a JPEG, PNG, GIF or WebP in
place); `GET t/<id>` a picture's preview (the extension's own, in
`~/.cache/isle/shelf`); `PUT api/upload?name=<name>` a file as the body, with
a `Content-Length`, answered `201 {name}` or `400 incomplete`, `403
not-allowed`, `409 shelf-full`, `411 length`, `413 too-big` or
`session-full`, `507 disk`. Every other request is `404 Not found`.

## io.github.zickrian.isle.Clipboard1

Clipboard history. The extension watches the clipboard and reports each copy;
isled keeps the list in `~/.local/share/isle/clipboard.json` and images in
`~/.local/share/isle/clips` (`<hash>.png` as copied, plus a `<hash>.card.png`
thumbnail: the middle of the image cut to the card's shape at 272×216, or at
its own pixels when too small or thin to fill that, and `<hash>.large.png`,
the same at 332×324 for the taller card of Settings → Size → Large).
Thumbnails older versions made (`<hash>.thumb.png`), or left without a Large
one, are made again shortly after isled starts. `app_id` is the desktop app id
of the app copied from, or `""`.

| Member | Signature | |
|---|---|---|
| `AddText(s text, s app_id) → t id` | | Copied text, at most 512 KiB and not blank. A lone `http://` or `https://` address is a `link`. |
| `AddImage(ay png, s app_id) → t id` | | A copied PNG image, at most 16 MiB and 40 million pixels (read from its header, before it is decoded). |
| `AddFiles(as uris, s app_id) → t id` | | Copied files; only `file://` URIs, at most 1,000 (more is `LimitsExceeded`). |
| `GetText(t id) → s` | | The full content to copy back: the text, the URIs one per line, or the path of an image's PNG. GNOME Shell only. |
| `Search(s query) → at ids` | | The items whose whole text (or files' names) holds `query`, ignoring case, in the list's order; images match nothing. Only ids, never the text. GNOME Shell only. |
| `Touch(t id)` | | Move to the top, as copied again (e.g. from the history). |
| `SetPinned(t id, b pinned)` | | At most 10 items are pinned; pinning an eleventh fails with `LimitsExceeded`. |
| `Remove(t id)` | | |
| `Clear()` | | Remove every item that is not pinned. |
| `Items` | `s` | `[{id, kind, preview, uris, image, thumb, thumb_width, thumb_height, large_thumb, large_thumb_width, large_thumb_height, width, height, app_id, at_ms, pinned}]`, newest first. `kind` is `text`, `link`, `image` or `files`; `preview` is the first 160 characters of a text, or the file names one per line (the first 50); `uris` is empty except for files; `image` and `thumb` (paths), `width` and `height` are null except for images; `thumb` is null, and `thumb_width` and `thumb_height` too, while the thumbnail is being made again, and the two sizes are null while an older one stands in; `large_thumb` and its sizes are null until the Large thumbnail is made; `at_ms` is when it was last copied. |

Adding something already in the history (the same text, image or list of
files) moves that item to the top and returns its id; it stays pinned if
it was. Beyond 20 unpinned items the oldest are
dropped; pinned items are only removed by hand. Unknown ids and invalid
content are rejected with `InvalidArgs`.

## io.github.zickrian.isle.Reminders1

Reminders the voice assistant sets ("remind me in ten minutes to…"), kept in
`~/.local/share/isle/reminders.json`. The extension shows each as an alert
when it is due, then dismisses it.

| Member | Signature | |
|---|---|---|
| `Add(t delay_ms, s text) → t id` | | A reminder due `delay_ms` from now, at most a week; at most 50 wait at once. A text over 200 characters is refused with `LimitsExceeded`. |
| `Dismiss(t id)` | | Forgets one, once shown (or cancelled). |
| `Items` | `s` | `[{id, text, due_ms}]`, soonest first; a longer text an older isled kept is shown cut to 200 characters. |

## io.github.zickrian.isle.AppUsage1

Time spent in each application, timed by the extension as GNOME's focus
changes and kept in `~/.local/share/isle/app-usage.json` for 30 days. Only
the application in front is timed, whether or not there is keyboard or
pointer input; it stops when focus moves, when no window is in front, or
when the screen locks. Five minutes without input pause it too, unless a
program holds the session from going idle (a video playing does). The
extension keeps the stretches and reports them at most once a minute, when
the Apps page opens and when timing stops; turning the Apps page or its
switch in Settings off stops the timing.

Every method is GNOME Shell's: the history names every app the user ran.

| Member | Signature | |
|---|---|---|
| `Report(a(ssxx) stretches)` | | Adds timed stretches, each `(app_id, name, start_ms, ms)`: `app_id` is the desktop id (or `window:<wmclass>` when the app has no desktop file), `start_ms` when the stretch began in milliseconds since the Unix epoch, and `ms` how long it lasted. Stretches past local midnight are split between the days. At most 1,000 fit in one call; a blank id, a start before 1970, or a time not between 1 ms and 24 hours refuses the whole batch with `InvalidArgs`. |
| `GetStats() → s` | | `{today: [{id, name, ms}], week: [{id, name, ms}], month: [{id, name, ms}]}`, most used first; `week` is the last seven days including today, and `month` the last 30 (all that is kept). |
| `Clear()` | | Forgets every day. |

## io.github.zickrian.isle.Assistant1

The voice assistant. isled records the microphone, turns speech into text
(whisper.cpp, through `isle-whisper`), asks the AI picked in Settings
(Claude Code, Codex, Grok, opencode, Pi or agy, with the user's own sign-in), runs the look-up
tools the AI asks for (finding files and apps, reading small text files), and
publishes the answer; the extension runs its actions. It works step by step:
desktop actions the AI takes mid-way go to the extension in the `acting`
phase, and what they did (`Results`) goes back to the AI for its next step.
A request carries on after `End`. The speech model runs only while needed;
the AI starts on `Warm` and quits 3 minutes after the last request.

Checks that only read (`uname`, `apt-cache policy`, `<program> --version`…)
isled runs itself, without a shell. A command that changes the computer is
a `run` action: `{type: "run", id, command, why, detail, risks, spawn}`,
where `spawn` is the `systemd-run` argv that starts it as unit
`isle-run-<id>` (the user's, or the system's for root), its output in
`~/.cache/isle/runs/run-<id>.log`. The extension shows the card, waits for
Run, checks `spawn` starts exactly `command` with Isle's own options, and
starts it; isled follows the log to the end (its last line is
`[isle-exit <code>]`) and, after a restart, finds running ones again in
`tasks.json`.

| Member | Signature | |
|---|---|---|
| `Listen(s context)` | | Records a request until the user pauses, then answers it. `context` is JSON from the extension: `{apps, running, windows, actions, provider, agy_model, claude_model, codex_model, grok_model, opencode_model, pi_model, whisper_model, language, keep_chat, selection, notifications}`; `keep_chat` is `day`, `idle-2h` or `idle-30m`; `actions` lists the action types it can run, and the AI is offered only those. |
| `Warm(s context)` | | The island opened on the assistant: starts the AI so the request to come is answered sooner. Asks nothing. |
| `Ask(s text, s context)` | | Answers a typed request, with the same context. |
| `AskWithImages(s text, aay images, s context)` | | `Ask` with pictures pasted into the field: up to 4 PNGs of up to 16 MB and 40 megapixels each (more, or anything else, is refused with InvalidArgs and says why). Each is scaled down to 2576 px on its longest side and under 3.75 MB (5 MB once base64-encoded) to be sent, and saved with a thumbnail of 192×144 px at most in `~/.local/share/isle/chat-images` only as the request begins; `text` may be empty. An AI that reads no pictures (Grok, Pi, Antigravity) answers `error` "<AI> can’t read pictures" before anything is sent. |
| `Stop()` | | Stops recording and answers what was said so far. |
| `End()` | | The island closed: listening stops, and the AI and the speech model quit. A request being answered carries on in the background and finishes as a `reply` or `error`. |
| `Results(t step, s results)` | | What the actions handed out as `step` did: JSON `[{type, ok, detail}]`, one per action, in order. Unanswered within 20 s, they count as not done. |
| `Cancel()` | | Stops the request being answered; the AI quits. |
| `NewChat()` | | Starts a new conversation. The old one comes back with `UndoNewChat()` within 5 seconds; after that it is deleted, with the AI's copy. |
| `UndoNewChat()` | | Brings back the conversation `NewChat` put away. |
| `ClearChat()` | | Deletes the conversation now, with the AI's copy. Any caller (Settings asks it). |
| `State` | `s` | `{phase, heard, reply, actions, error, hint, sign_in, provider, set_up, model, listen, heard_nothing, activity, turn, step}`. With `sign_in`, signing in to `provider` fixes the error; with `set_up`, running `isle-setup-voice model` does. `phase` is `idle`, `listening`, `transcribing`, `thinking`, `acting`, `reply` or `error`. In `acting`, `actions` are to run now, once per `step`, and reported with `Results`; in `reply`, they are what the answer asks, run once per `turn`. `activity` says what the AI is doing while it thinks ("Searching ~/Downloads for “ttd”…"); `draft`, its answer so far as it writes it, sent until it is longer than the island shows (360 characters). `actions` are at most 20 an answer: asked for more, the first 20 are done and `reply` says so. `card` is the command it asked to run, or null: `{id, command, why, detail, risks, status, output, seconds, exit, stop}`, `risks` some of `root`, `internet`, `removes`, `status` `waiting`, `running`, `done`, `failed`, `denied` or `stopped`, `output` its last lines (secrets blanked), and `stop` the argv that stops it. |
| `History` | `s` | The conversation: `[{role, text, spoken, images, thumbs, command, status, at}]`, `role` `user`, `assistant` or `command` (with `command` and its `status`), the newest 50. A request sent with pictures has `images`, the paths of the PNGs as sent, and `thumbs`, their thumbnails in the same order, which the island draws. |
| `Models` | `s` | Each AI installed and signed in, its plan and the models the plan allows: `{claude, codex, grok, opencode, pi, agy}`, each `{plan, default, default_name, models: [{id, name}], checked_ms}`. `plan` is as the account has it (`Team`, `Pro`, `Free`; empty for agy, whose plan cannot be read); `default` is what an empty model in the context answers with (empty: the CLI's own choice). Claude's models are its aliases (`opus`, `sonnet`, `haiku`, never Fable), named as the model each means now, from Claude Code's own cached catalog; Codex's from its app server's `model/list`; Grok's from `grok models`; opencode's from `opencode models` (no plan; its default is the model the user's own opencode uses); agy's from `agy models`, each model once at medium (agy lists every effort as a model of its own), the first its default. Every AI thinks at medium where its model can; that is not a setting. Kept in `models.json`. Any caller (Settings reads it). |
| `RefreshModels()` | | Looks at `Models` again in the background and returns at once; each AI but Claude at most once a minute. Also looked at: Codex's and Claude's when the usage shows another plan, agy's, Grok's, opencode's and Pi's every 6 hours as the assistant opens (and Codex's when it has none), and an AI's after it refused a model. Any caller. |
| `ModelSwitched` (signal) | `ssss` | `(provider, plan, picked, used)`, by names: the AI answers with `used` because its plan lacks `picked` (or it refused it, and the request was asked again with `used`). Once per pick; the pick is kept and used again once the plan allows it. |
| `Notice` (signal) | `sb` | `(text, ok)`: a command ended while no request watched it (isled had restarted). |
| `Level` (signal) | `d` | The microphone's level (0..1) while listening, 20 times a second. |

## io.github.zickrian.isle.Usage1

How much of the user's AI plans is used. Claude's numbers come from
`api.anthropic.com/api/oauth/usage` with Claude Code's sign-in (asked every
ten minutes, at most every two when refreshed; offline, again within a
minute; backing off after the server fails; never refreshing the sign-in);
ChatGPT's from `chatgpt.com/backend-api/wham/usage` with Codex's sign-in (as
often as Claude's; when that fails, from Codex's own logs); Antigravity's
from the official `agy --print /usage` (agy 1.1.11 and newer, which spends no
quota), only on `Refresh` and then at most every 30 minutes (5 after a failed
read, which is first tried again by itself 20 seconds, a minute and three
minutes on); its last numbers are kept in `usage-agy.json` and shown until
read again. Turned off, nothing runs.

| Member | Signature | |
|---|---|---|
| `SetConfig(s config)` | | `{enabled, claude, codex, grok, agy, opencode, qwen, hidden, assistant, warn, critical}`, from Settings; `hidden`, the ids of accounts not to read; off until set. `agy` is off unless sent. `assistant` false: a plan seen here starts no AI to list its models, and Antigravity is not asked. |
| `Refresh()` | | The page opened: reads again now (Claude at most every two minutes, Antigravity every 30). |
| `Usage` | `s` | `{providers: [{id, name, plan, windows: [{label, percent, resets_at_ms}], updated_ms, note}]}`; a provider not signed in is left out. Antigravity is a card per pool agy lists: `agy` (Gemini), `agy-claude-gpt`, `agy-argon`, each with plan `Antigravity`. Another Claude account has the id `claude:<account>` and `account`, its name. |
| `Alert` (signal) | `ssdx` | `(provider, window, percent, resets_at_ms)`: a limit passed the warning or the critical share, once per window. |

## io.github.zickrian.isle.Agents1

AI coding agents on the island: Claude Code, Codex and OpenCode ask their permissions
there (`Decide`), and say when they are waiting or done (`Report`). The
extension turns each on for an agent it finds (Settings can turn it off),
which puts hooks in that AI's own config, running isled as a client
(`isled --agent-hook claude|codex|opencode`).

| Member | Signature | |
|---|---|---|
| `SetHooked(s provider, b on)` | | Puts Isle's hook in `claude`'s, `codex`'s or `opencode`'s config, or takes it out (below). GNOME Shell only. Fails with `Failed` and a message to show (`Codex already sends its notifications to another program`, a config that does not parse); an unknown `provider` is `InvalidArgs`. |
| `Decide(s json)` | `s` | From the hook: `{provider, project, cwd, session, tool, input, always, rule, helper, call, pids}`, at most 1 MiB (`input` the command or file exactly as the AI would run it, cut to 300 characters, `InvalidArgs` with a line break or a character that hides or reorders text; `always` whether the AI offers to keep a rule, which only Claude Code and Grok do, and `rule` what it would keep, in words, there just when `always` is; `helper` the subagent that asks and `call` a number for what it asks, for isled alone and not in `Asking`; `pids` the hook's parent processes, nearest first, at most 32, so the island can tell the agent's own window by its process). Emits `Asking` and waits, at most 9½ minutes, for `Resolve`: returns `allow`, `always` or `deny`, or `""` when the island will not answer (the AI then asks in its own terminal). Returns `""` at once with 8 already waiting, with no GNOME Shell on the bus, or while the island is away (`SetPresent`). When the caller leaves the bus first (the user answered in the terminal), it ends and emits `Withdrawn`. An `Edit` or `Write` of Claude Code, or an edit of OpenCode's, whose change can be shown whole has it in `change`: `{from, lines: [{kind, text}], added, removed, every}`, `kind` being `same`, `removed` or `added`, `from` the first line's number or `null`; at most 200 lines of 400 characters, none with hidden characters, or `InvalidArgs`. `account`, left out for the usual one, says which of the user's Claude accounts asks. |
| `SetQuestions(b on)` | | Whether the island answers questions and plans. Off (as isled starts), `Ask` returns `""` at once, those waiting too. GNOME Shell only. |
| `Ask(s json)` | `s` | From the hook, for Claude Code's `AskUserQuestion` and `ExitPlanMode`, OpenCode's questions as the former, Codex's `request_user_input` and a connector's `Elicitation`: `{from, name, tool, input}`, at most 256 KiB, `from` as in `Signal` and `name` the subagent's. isled reads `input` itself and refuses (`InvalidArgs`) what the island could not show whole. Waits for `Answer` and returns the reply; `""` when the agent's terminal is to ask alone. |
| `Questioned` (signal) | `s` | `{id, provider, account, session, project, pids, helper, ask, stays}`; `stays` when `Answer` still takes it after `Resolve` gave it back (Codex's, run by the server it keeps on this computer), until `Withdrawn`; `ask` is `{kind: "questions", questions: [{text, header, many, choices: [{label, description, preview}]}]}`, `{kind: "plan", text}` or a connector's `{kind: "form", server, text, questions, fields: [{key, kind, optional, least, most, values}]}`, a field for each question, its `kind` `confirm`, `words`, `number`, `integer` or `choice`. To GNOME Shell alone. |
| `Answer(s id, s reply)` | | The island's reply to `Questioned` `id`: `{kind: "answers", answers: [{picked: [0], own: null}]}` (one per question, in order; `own` the user's words), `{kind: "approve"}`, `{kind: "change", note}` or, for a form, `{kind: "decline"}`. One that does not fit what was asked is `InvalidArgs`, and it goes on waiting. One that `stays`, back in Codex's terminal, is answered there through Codex's own socket (`$CODEX_HOME/app-server-control/app-server-control.sock`), if the session still asks just that: `Failed` if that did not take it, and it can be answered again. One over is `Failed` too, and `Withdrawn`. An approved plan never raises the permission mode. GNOME Shell only. |
| `Resolve(s id, s decision)` | `b` | The island's answer to `Asking` `id`, and whether its agent still waited for it; `""` gives back a question or a plan too, to its terminal. GNOME Shell only. |
| `SetMessages(b on)` | | Whether the user writes to the agents from the island. Off (as isled starts), every `Listen` returns `""`. GNOME Shell only. |
| `Listen(s json)` | `s` | From `isled --listen --agent-hook claude\|opencode`, with the session as `from` in `Signal`: waits for what the user writes to it, and returns it. `""` once a later `Listen` for the same session takes its place, the session ends, or messages are off. At most 32 sessions. Only for a caller running isled's own program: what the user writes is for the agent. |
| `Send(s provider, s session, s text)` | `s` | Sends `text` (at most 4000 characters; control characters but line breaks and tabs are left out) to a session in `Sessions`. Claude Code's and OpenCode's go to its `Listen`; at work with none, up to 5 are kept for the next, until its process ends. Codex's go to `codex queue --thread=<session> --message=<text>`, the session a UUID. Returns `now`, `later` (its turn over) or `next` (Codex, stopped: once the user writes there); fails with `Failed` and a message to show. Never logged. GNOME Shell only. |
| `SetPresent(b present)` | | Whether the island is there to answer `Asking`: the extension says `true` once it is built and whenever isled appears, `false` as it is turned off (the screen locks too). Away, every `Decide` waiting returns `""` at once, and new ones do too until it is back; the caller leaving the bus (GNOME Shell stopping or restarting) counts as away, seen within 2 s. Never told (an older extension never says), isled takes the island as there. GNOME Shell only. |
| `Asking` (signal) | `s` | The `Decide` JSON with its `id`. To GNOME Shell alone, as `Withdrawn` and `Event`: what an agent asks or says may hold secrets, and a signal sent to nobody in particular reaches every program on the bus. |
| `Withdrawn` (signal) | `s` | `id` needs no answer any more. |
| `Report(s json)` | | From the hook: `{provider, kind, project, cwd, message, session, pids}`, at most 1 MiB. Unknown providers or kinds are `InvalidArgs`. Texts are put on one line and cut (`message` to 160 characters, `project` to 60, `session` to 100); a `cwd` that is not absolute is dropped, and `project` defaults to its last folder. An event follows another of the same `provider` and `kind` by at least 300 ms, or is dropped. |
| `SetLive(b on)` | `as` | Whether the island shows the agents' sessions. On, isled keeps them and adds the hooks for each step to the AIs already hooked; off, it takes those hooks out and forgets every session. Returns the ids of the AIs whose hooks changed (Codex has the user look new ones over in `/hooks`). Off until told; the extension sends its setting whenever isled appears. GNOME Shell only. |
| `Signal(s json)` | | From the hook: one step of a session, `{from: {provider, account, session, helper, project, title, model, pids, in_app, host, at}, signal: {kind, …}, agent, space}`, at most 8 KiB. `helper` is the subagent it came from, `at` when the hook started, or when OpenCode's plugin says (ms: hooks that run beside the agent arrive in any order), `agent` the agent's own process, with whose end the session goes, and `space` the PID namespace that number is from (`[device, inode]` of `/proc/self/ns/pid`; one from another, a container's, is not followed), `in_app` whether it runs in its maker's app (Claude Desktop, Codex's) and `host` its id there, if another. For a Codex session run by its server, `pids` has its terminal's too. A tool's step carries a label in Isle's words (`Running cargo`, `Editing main.rs`), never what the tool was given or returned; Codex's question alone goes with its words and choices, to show. Ignored while off. |
| `Sessions()` | `s` | `[{provider, account, session, project, title, model, pids, in_app, link, phase, since, why, said, compacting, waiting, asking, questions: [{text, choices}], wants, steps: [{label, started, ended, failed}], helpers: [{name, doing}], done, total}]`: at most 24 sessions, 12 steps and 16 subagents each. `phase` is `idle`, `working`, `done` or `failed` (`why`: the agent's own code for it), `said` its last words once its turn is over (one line of 400 characters at most, code blocks, headings and tables left out; `""` from the next prompt on), `done` and `total` its list of tasks, `waiting` whether it waits for the user's answer, on the island or in its terminal, `asking` whether that is to a question, `questions` those only its terminal takes an answer to (Codex's; four at most, for show), `wants` what Claude Desktop asks by itself, after "wants to" ("click in the browser"; read in its log, answered there alone; else `""`), `link` what opens it in its app (`claude://code/…`, `codex://threads/…`, made by isled of ids it checked; `""` in a terminal), `title` the session's own and `model` the one that answers in it ("Opus 5.6"), or `""`. In memory only; one goes when it ends, when its process does, or after 30 minutes quiet with its process not known to run (OpenCode, one process for all of its sessions: any but the last used), or 12 hours silent at work. GNOME Shell only. |
| `SessionsChanged` (signal) | | `Sessions` has something new; at most ten times a second. To GNOME Shell alone. |
| `Agents` | `s` | `{claude: {found, hooked, edited_ms, accounts}, codex: {…}, opencode: {…}}`: `found`, the CLI is installed; `hooked`, Isle's hook is in its config; `accounts`, the names of Claude Code's (`""`, the usual one, first), left out for the others; `edited_ms`, when its config files last changed, so every edit is published (a hook refused over a mistake in the file is tried again then). Read afresh on each `Get`, and published again after `SetHooked` and whenever either config file changes. |
| `Event(s json)` | signal | `{provider, kind, project, cwd, message, session, account, pids}`; `account` is left out for the usual one, `provider` is `claude`, `codex`, `grok` or `opencode`, `kind` is `permission`, `waiting`, `done`, `asks` (a connector, in the agent's own dialog), `resumed` or `paused` (a plan's limit is back, and the session went on by itself or did not), `project` the name of the folder it works in, `session` its session (Codex: thread) id or `""`. |

The hooks, put in idempotently; taking them out removes only Isle's, and a
file is copied to `<name>.isle-backup` once, before Isle first changes it.
Each is rewritten whole and moved into place, keeping its permissions; a
file that does not parse is never written.

- **Claude Code**: `$CLAUDE_CONFIG_DIR/settings.json`, else
  `~/.claude/settings.json`, gets
  `{"hooks": [{"type": "command", "command": "<isled> --agent-hook claude"}]}`
  under `hooks.Notification` and `hooks.Stop`, and with `"timeout": 600`
  under `hooks.PermissionRequest`, beside the user's own hooks (every other
  key keeps its place). Lists and `hooks` that only Isle's hook was in go
  again with it. With the sessions live, `SessionStart` and `Stop` have a
  second one, `isled --listen --agent-hook claude`, with `async`,
  `asyncRewake` and a timeout of a day: it ends with 2 and the user's
  message as its error, which wakes the session.
- **Codex** 0.124 and newer: `$CODEX_HOME/hooks.json`, else
  `~/.codex/hooks.json`, gets the same for `PermissionRequest` (timeout 600)
  and `Stop`; Codex asks the user to trust them once. With the sessions
  live, `PreToolUse` has a second one for `request_user_input` alone, which
  Codex waits for (timeout 600): `isled --answer --agent-hook codex`. It
  prints a denial whose reason is the user's answer, or nothing. An older Codex gets
  `notify = ["<isled>", "--agent-hook", "codex"]` in its `config.toml` (made
  if missing), with its comments and layout kept; a `notify` that runs
  another program is left alone, and `SetHooked` fails.
- **OpenCode** 1: `plugins/isle.js` in `$XDG_CONFIG_HOME/opencode`, else
  `~/.config/opencode`, a file all Isle's (no backup; one there that is not
  Isle's is left alone, and `SetHooked` fails). Loaded inside OpenCode, it
  runs `isled --agent-hook opencode` with Claude Code's words for the same
  events, and hands the answer to OpenCode: a permission once or rejected,
  never kept (its rule may allow more than what was shown).

`<isled>` is the running isled's own path (`~/.local/bin/isled` or
`/usr/bin/isled`). The client reads the hook JSON from standard input (at
most 32 MiB, what a tool returned skipped). A `PermissionRequest` goes to `Decide` (without starting isled)
and the answer is printed as the hook's decision,
`{"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision":
{"behavior": "allow" | "deny", …}}}`, with Claude's own suggested rule as
`updatedPermissions` for `always`; no answer prints nothing. Claude Code
asks in its terminal at the same time, and leaves the hook waiting when
answered there, so the client watches its `transcript_path` for the call's
result and ends then. Otherwise: Claude's `Notification` is `waiting`,
with its message (one about a permission is left out: `PermissionRequest`
asked already); `Stop`, Claude's or Codex's, is `done`, with the first line
of `last_assistant_message`; Codex's `PreToolUse` of `request_user_input` is
`waiting`, with its first question. An older Codex's `agent-turn-complete` JSON,
its last argument, is `done`, with the first line of
`last-assistant-message`. It calls `Report` with a one-second limit and
without starting isled, prints nothing and always exits 0.

## io.github.zickrian.isle.Updates1

Whether a newer Isle is out: GitHub's latest release, looked up at most once a day while enabled.

| Member | Signature | |
|---|---|---|
| `SetEnabled(b enabled)` | | Look, or not (Settings → New versions); off until set. |
| `Latest` | `s` | The latest release's version (`0.8.0`) when it is newer than this isled; empty otherwise. |

## io.github.zickrian.isle.System1

| Member | Signature | |
|---|---|---|
| `State` | `s` | `{battery: {percent (a whole number), plugged, charging} or null, network: {connected, connection, name}, bluetooth: [{path, name, icon, battery}], camera_in_use}` |
| `Event(s json)` | signal | One of `{kind: "power", plugged, percent}`, `{kind: "battery_low", percent}`, `{kind: "battery_full"}`, `{kind: "network", connected, connection, name}`, `{kind: "bluetooth", connected, device}`, `{kind: "bluetooth_low", device}` (a connected device's battery went under 20, 10 or 5%, `device.battery` its level now: once per level on the way down, again once it has charged more than 5 points above it). |

## io.github.zickrian.isle.ShelfWindow1

Served by `isle-shelf` (not `isled`) as `io.github.zickrian.isle.ShelfWindow` at
`/io/github/zickrian/isle/ShelfWindow`.

| Member | | |
|---|---|---|
| `Show(i x, i y, i width, i height)` | | Show the shelf window over this area, in logical pixels. |
| `ShowOver(i x, i y, i width, i height, i ax, i ay, i awidth, i aheight)` | | While a file is dragged in: the window covers the whole island (the first four), so a drop lands anywhere on it, with the files in the tab's area inside it (the last four). |
| `Hide()` | | |
| `Scale()` | → `i` | The scale GTK draws the window at: X pixels per logical one. |
| `SetScale(i scale)` | | Draw at this scale (1 to 4) from now on: the extension sets it when the window comes out another size than asked, as when GTK started before GNOME told X11 apps the display's scale. |
| `SetDropping(b dropping)` | | A file is being dragged towards the island: show where it will land. |
| `Hovering` | signal `as uris` | The files dragged over the window, for the island to light in their colours; empty once they leave. |
| `SetSaves(b saves)` | | 1.5.4: the extension saves files on `Save`; until it says so (an older one), the helper shows no ↓. The extension says it whenever the helper starts. |
| `Save` | signal `s uri` | 1.5.4: ↓ was pressed on a file the shelf keeps itself (in isled's shelf folder); the extension copies it into Downloads, as from its own tile, and only such a file. |
