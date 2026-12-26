# Isle product spec

The single source of truth for how the island looks and behaves. Code that
disagrees with this document is a bug in one or the other; fix both together.

## 1. Who it is for and what they need

| As a user I want to… | So Isle must… |
|---|---|
| see the time and what is running at a glance | show the clock in the closed island, with live activities beside it (timer ring, music) |
| control music without switching windows | open on hover with cover, scrubber, controls; sing along with synced lyrics |
| keep an eye on a call while I work in another window | show calls from any app or browser: a green phone in the closed island, their length in the open one, a live preview of the call, mute and a way back |
| focus in blocks | run a Pomodoro timer that stays visible while closed (its ring beside the clock, running down with the phase, and the time left) and chimes at the end |
| know where my time goes | time the app in front, if I turn it on, and show it today, over the last seven days or the last 30 |
| not forget small tasks | write them down in one line, tick them off; tasks survive reboots and power cuts |
| move files between apps | park files on the island and drag them out later |
| move files to and from my phone | scan a code on the island and use the phone's browser: no app, no cable, no account |
| know when something changes | show short, consistent alerts: charging, battery, losing the connection, earbuds, volume, brightness, Caps Lock |
| still get my notifications now that the clock is gone | show GNOME's notifications in the island, keep them in a list, and offer Do Not Disturb right there |
| know when I am being watched or recorded | show privacy dots for the camera, microphone and screen sharing, and a timer while the screen records |
| control sound without opening Quick Settings | change the volume and the output device from the music page |
| keep my laptop fast and cool | never poll what can be watched; animate only while something moves |

Out of scope for v1: water reminders (removed), notification banners in the
island, and desktops other than GNOME.

## 2. Presentations

The island is always in exactly one presentation. `P` is the top bar's
height: GNOME's own (2.2em: 32 px at the usual text size, more with larger text)
and the same with the island inside it; with Settings → Size
on Large 2.34em (34 px). The bar's type and spacing stay GNOME's. `B` is the band the closed island fills: `P`
without the space below the island (28 px in the bar with it on, the default; 32 px with it off).
All sizes are logical pixels at the usual text size. With a larger Text Size (Settings → Accessibility) every
size of the island is that much larger, its type, boxes, icons and gaps alike (#92), as far as the open island at its
widest (lyrics, or the header with every tab the settings give, whichever is wider) with its shoulders still fits each
display with 16 px to spare each side and in three quarters of its height (`textSizeRules.js`, to the hundredth
below): at 200% on a display 1280 wide it is 1.63 times as large (1.42 with every page on). On a display narrow in logical pixels
(1920 × 1080 at 175% or 200%, under about 1200 wide) the open island keeps to half its width at its usual size, as much
smaller as that takes and never under 80%; every usual display (1280 wide and more) keeps it at its own size. Changed
while Isle runs (Text Size, a display, its scale), the island is built anew at the new size, as after unlocking.

| Presentation | Size (w × h) | Corner | Shoulder | Content |
|---|---|---|---|---|
| Compact | as wide as it shows: 116 at least with the clock alone (88 a pill), 158 with a sign each side (162 a pill) × B | 10 | 7 | Clock, centred; the first activity left (a call with its length); the next two activities' signs, or what goes with the first, right, privacy dots after it |
| Compact, hanging | as wide as it shows: 124 at least with the clock alone (92 a pill), 176 with a sign each side × (P + 30; Settings 24–40) | 16 | 10 | As above |
| Peek (alert) | fits its content, up to 400 wide (a notification's never under 290) × (P + 50); 50 high off a black bar; 9 px round the badge above, below and on its left; words, the value or a button end 14 px from the right edge, clear of the corner's curve | 18, however tall it grows (a command to confirm, a long answer), its glow on the same outline; a pill's 28 | 13 | Badge · title/subtitle (a notification's words on up to two lines) · value, level bar or button, centred |
| Peek with buttons | fits its words up to 440, its buttons whole up to 560; buttons that don't fit go on to a line below; 16 px round one lit along its edges | 28 | 13 | Badge · title/subtitle · code · small buttons under the words, from the left |
| Expanded | at least 600 × (P + 170) on every page; wider when its tabs and status need room (about 650 with the usual tabs; with Icon-only tabs, `icon-only-tabs`, no tab shows its name and the open tab keeps its pill around its icon alone, so the header is about 100 px shorter); in the top bar it keeps 8 px clear of the bar's own items on either side (the wider side counting for both, read at the items' own width), and Home's cards wrap sooner to stay clear, where it still fits there at its least width; where it doesn't (another extension filling a side of the bar), it opens over the bar's items at its usual width (#130); 720 for lyrics; on Home as wide as its widest row of cards (20 + cards + 8 px gaps + 20): up to three cards one row, from four two rows balanced by width (Music counts as two, never alone in a row), the top one the larger half, up to the display less 16 px each side beyond the shoulders. Never past the display on any page: a header too wide for it drops the open tab's name. With Settings → Island → Size on Large, 720 wide (840 for lyrics) × (P + 230): every page 210 tall, each laid out for the room (the cover and the timer's ring 146 px, the month's days 24 px (22 with six weeks), more rows of notifications and reminders, the call's window copy larger), the type 12% larger (see Size, below) and the clipboard's cards as tall as the page leaves them (170 × 166) | 32 | 22 | Header row (tabs) · page, 20 px in from the sides and the bottom |

Every width is even, so the island sits centred on its display to the pixel.

**Size: Standard or Large** (Settings → Island → Size). Large is the closed island a step larger, its signs
and sides with it, and the open island as the Expanded row says. Closed, inside the bar: the bar is 34 px
(2.34em), the notch 30 tall with the space below it (a pill 30 too), its clock 17.5 px, its cover and ring 20 px, the bars 16 tall, each sign 14 px from the clock as on Standard,
the clock alone 128 wide at least (96 in a pill), its corners 11 px round. Hanging: 4 px deeper than Settings' height,
the clock 18.5 px, the cover 20, the clock alone 136 wide at least (100 in a pill, which is 36 tall), corners 17. Open, every page's type is 12% larger, to the half pixel (13 px is
14.5, 17 is 19: the stylesheet's "Large type", written by scripts/large-type.py from the pages' own sizes), icons
and controls as they are. An alert keeps its height; its title is 15.5 px, its second line 14.5, its figure 20.
On Standard they are 14 and 13; the second line is white at 75%, 83% on the glass looks, so it reads over a white
wallpaper too (4.6:1 on Crystal, the clearest).

**Shape: notch or pill** (Settings → Island → Shape; notch by default). The table is the
notch, joined to the screen's top with its shoulders. A pill floats free, round all over, with no
shoulders and no band. Inside the bar it is 28 tall, 2 px of bar above and below it: the bar keeps the
notch's 32 px, so windows start where they do with a notch. A bar another extension makes taller or
shorter, or floats lower (Just Perfection's panel size, Dash to Panel's own size and margins), keeps those
2 px above and below the pill, which grows or shrinks with it; hanging,
6 px below the bar, 32 tall; on a display without the bar, 8 px from its top. Its clock is the notch's
(16 px inside the bar, 17 px off it) and its signs the notch's (an 18 px cover and ring). Closed, its ends are half its height round; an alert,
the open island and the assistant grow down from 8 px below the top at least (the pill in the bar moves
down to there on the size's spring as it opens, and back up as it closes), their corners as in the table
on all four sides (no larger than half their height), the open island with a header of its own (32 px)
8 px down, its tabs 11 px from the pill's edge and clear of its corners, its pages 20 px from the sides
and the bottom as the notch's. It never blends into a black bar, and a faint hairline (lit from above,
white at 10% fading to 4%) sets it apart from what is behind it on black too.
The island itself still starts at the top, so the room above a pill takes the pointer like the rest
(auto-hide's band, hovering).

**The closed island's width.** Each end's sign sits in a square as big as the
cover (18 px, 20 on Large: about the height of the time's line beside it, as a menu bar's icons are to its text),
8 px in from a pill's end (15 from a notch's, clear of its corner). The privacy dots follow the right side's sign 6 px on;
alone, they sit centred in the end's square. Both sides are as wide as the
wider one, each 14 px from the clock (wider by the crossed-out bell and its 6 px either side while Do Not Disturb is on), so the clock stays
centred. The width is the two insets, the two sides with their gaps, and the
time (with the Do Not Disturb sign's room on both sides of it), never less
than the clock alone (the time with 24 px each side, 26 hanging, and 116 at least, 124 hanging; a pill 88 and 92; Do Not Disturb's sign takes the room
there is and widens the island only past it), rounded up to even: about 150
in the bar with a sign on each side, wider for several dots. It grows and shrinks
with what it shows (a time going from 9:59 to 10:00 too) at its sides, the
clock staying where it is, and a sign that comes in fades in.

The top bar is slimmed to a thin bezel (status icons and the tray stay in
it) and see-through like glass, with no colour of its own. Settings → Island
→ Black top bar beside windows (off by default) turns a see-through or grey bar
black while an app's window on the main display reaches it (its top within 5 px
of the bar: maximized, tiled or moved up there), not in the overview; the bar
eases between the two as GNOME's does, and the island stays where it is. Settings → Island → Dark text on
a light wallpaper (off by default; for a bar under 50% black that Isle colours) turns the bar's text and its
one-colour icons, GNOME's and other extensions', near-black, with no shadow, while the wallpaper behind the
bar is light (its mean brightness there over 62%, and until it falls under 54%); coloured icons keep their
colours. The brightness is read from the wallpaper's picture (the dark style's in GNOME's dark style) when it,
the style or the displays change, never from the screen; a slideshow, a tiled or missing picture or a plain
colour counts as dark. The text is white again in the overview and while the bar is black beside a window. The island has
four looks, chosen in Settings → Island → Island ("Black, or glass that shows what is behind it:
smoked, clear, or rippled crystal"); Black is the default:

- **Black**: a black notch hanging from the top edge of the screen with
  concave shoulders.
- **Glass**: glass, thick at its edge. What is behind it (windows and
  wallpaper; in the overview, the overview itself, #85) is lightly blurred (GNOME Shell's blur, radius 14) and toned in the
  same pass, its shapes and colours still there, a little darkened: a light
  backdrop held deeper from a fifth of the way up, so white text reads at about
  9:1 over a white page (15:1 over a dark wallpaper); under a thin smoke of
  rgba(8, 10, 13) at 22%. Within 24 px of the edge the glass bends what is
  behind it inwards, up to 26 px at the rim, its red and blue a little apart (a
  thin rainbow), and the edge catches the light: a bright line about a pixel
  wide with a soft glow inside it, brightest where the edge faces up and left,
  again (less) down and right. The edge is the outline's: beside a shoulder it follows the shoulder's
curve up to the screen's top, one line with no other where the shoulder meets the body. All in the one pass, so it costs no more than
  the blur; nothing is redrawn while it is still. What is behind the glass is blurred again in the frame it
  changes in; a window is behind it by the part that is seen, not by the clear margin its shadow is drawn in.
  Opening, it is blurred at the size the island goes to, and closing it follows the island down in
  steps, so the glass does not change again once the island stops (`glassRules.js`).
- **Clear Glass** (#81): the same glass, clearer. The same blur (radius 14),
  edge and light, under a much thinner smoke (rgba(5, 6, 9) at 7%), with more
  of what is behind let through and its colours as they are; a light backdrop
  is still held deeper from a quarter of the way up, less than Glass holds it,
  so white text reads at about 5:1 over a white page (15:1 over a dark
  wallpaper). Its buttons, rows and fields are Glass's own at its clear end;
  it has no slider.
- **Crystal** (#155): rippled glass with no smoke, as Blur my Shell draws a pill, built in: nothing
  to install. What is behind keeps its colours, dimmed evenly to seven tenths of its light and blurred
  less than Glass (radius 12, so text in a window behind does not read through), and is drawn
  from up to 3 px aside in still waves about 30 px long with a finer wave
  across them, its red and blue a little apart, under a fine still grain (2% of white). Towards a side
  of the glass the waves still, so nothing is drawn from beyond it. The edge bends what is behind it
  inwards as Glass's does (22 px within 22 px of the rim) inside a fine bright line all round. A
  backdrop lighter than half white is held a little deeper, so white text reads at about 5:1 over a
  white page. One pass with the blur, nothing redrawn while it is still. Its buttons, rows and fields
  are Clear Glass's; it has no slider.

For **Glass**, a Glass slider beside it (Settings → Island) runs from that glass to
dark smoked glass, as GNOME Shell's own blurred menus: what is behind dimmed to
about two fifths with its colour kept, under a thin dark smoke, no sheen or
glow, a faint rim. Buttons, rows and fields follow it; on the dark end they
are flat panes of white, so channels such as the timer's steppers still show.

Glass is cut to the island's exact shape, shoulders and corners included, so
nothing shows outside it, and everything on it is made of the same material:
buttons frosted (white at 14%, lit along the top), rows and cards a pane with
a lit rim, commands and code sunk in darker wells, a call's preview with the
glass round its corners, and greys a step brighter so text reads over bright
windows. An answer (Allow, Run, Join), a toggle that is on (Do Not Disturb,
Mute, world clocks), the volume's fill and the caret take GNOME's accent
colour (the user's, from GNOME 47; blue before); an OK stays white. Music's
own toggles that are on (lyrics, the pin, the output button)
are frosted as the open tab is, not coloured. The assistant's and the alerts' light follows the island's
shape on Black and Glass alike; on Glass it keeps to the edge, each colour
lit by its own lightness, so it never burns to white.

Colours fit the look. On Glass the signal colours are lifted a quarter
towards white, so they read on the lighter grey without glaring:
alerts' badges and icons, the agent's tick and cross, the timer's glyph, ring
and time, the recording and privacy dots and the service warning; red, green
and orange text (a recording's length, a call's phone and length, Reminders'
title, the calendar's month) and links likewise. Text picked in a field takes
the accent. Small times and captions (a notification's or a chat's time,
a command's output) are white at 46% on Black, the least that reads at
4.5:1, and 64% on Glass. A control that can't act is dimmed to 35% opacity
on Black, 41% on Glass, and takes the new look's dimming at once when the
look changes.

Closed, the island sits inside the 32 px bar (GNOME's own), 28 px tall, so it stops just short of maximised
windows while the bar's other buttons stay centred in its full height
(Settings → Island → Space below the island, on by default; off, the
island is as tall as the bar). Maximised
windows start below the bar, so the resting island never covers an app and
no screen space is lost to it. Alerts and the open island reach below the
bar; they cover windows only for as long as they are shown. Their content
sits below the bar's height, and the open island's header row fills the
bar. In the settings the closed island can hang below
the bar instead ("Compact, hanging"); Island height (24–40 px) then takes
the place of the space below the island.

Type is set in Inter (installed with Isle), semibold for titles, nothing heavier than bold, and slightly tighter
tracking on large figures. The island's text fields keep their own look
when Blur my Shell restyles the shell's.

Settings → Island → Look → Blur pill with Blur My Shell lets Blur My Shell's Popups pipeline
blur a single rounded Glass or Clear Glass pill. It is off by default. Isle uses its
own blur until Popups takes over and whenever the surface cannot be delegated, including
notches, split pills and the auto-hide tab. The island keeps its own edge and alert tint.
Crystal is Isle's own glass and is never handed over. The actor handed over is made only while the setting is on and
the surface can be delegated, and it lies beside the island in the stage, right under it, never inside: Blur My Shell
looks through all of an actor that holds one each time its size changes (#159). Preferences shows the switch off, dimmed, with
“Requires Blur My Shell” if GNOME Shell reports that Blur My Shell is absent, and Isle then blurs
itself. The saved choice is kept.

Settings → Island → Look → Follow Blur My Shell (off by default) hands the colours to Blur My Shell: the
island, the menus of Isle's bar items and Isle's dock take the blur radius, brightness and colour of the
pipeline Blur My Shell gives the top bar (its light or dark one when it follows GNOME's style), drawn flat
with no lens or sheen, and Isle writes no colour into the bar, which is Blur My Shell's to blur. All of them
change in one redraw when that pipeline is edited. A light colour laid on thick turns the bar's text dark;
on the island it is held to 18% so white text reads. Shape, split pills and page layout stay Isle's. The
Island look, Glass tint and the Top Bar colour rows go grey and read “Controlled by Blur My Shell”; what
they were set to is kept. The switch is grey with “Blur My Shell is not installed” or “Blur My Shell is
turned off” when it cannot be used, and Blur My Shell turned off or removed while followed turns the
switch off at once and brings Isle's own look back.

A slider takes the bar from glass to black; the island keeps its look. With Settings → Island → Colour
the top bar off (#63), Isle writes no colour of its own into the bar and leaves its colour, transparency and
text to the theme or another extension (it still sizes the bar round the island); the slider and Black top
bar beside windows go grey. The island then blends into the bar only while the theme or another extension draws
it solid black, as GNOME's own bar is (not the overview's see-through one, nor GNOME's light style), so its shoulders
still show below that bar's edge; by any other bar it hangs below the bar as a notch. All
the way to black, bar and island read as one shape: the shoulders then curve
out of the bar's lower edge instead of the screen's top. The installer sets glass (and the slim
bar) on every install, turns off Blur my Shell's top bar blur (it darkens
the bar), and turns off
extensions that take the island's place. Isle's colour is one declaration
in the bar's own style: it writes it only when it is not in effect (however
another extension spells or orders the style), keeps other extensions'
declarations as they are, puts its colour back if another extension takes
it out, and takes out only its own when it stops.

### State details

Every state change shows in the icon, not only in colour, so it reads at a
glance (and for colour-blind users):

| Control | Off | On |
|---|---|---|
| Do Not Disturb | bell outline, grey chip | crossed-out bell, white chip (the accent on Glass); the Notifications tab's bell and the closed island's sign crossed out too |
| Timer | ▶ Start in the timer's colour, between Reset (dimmed) and More; the lengths and presets are in More | ⏸ Pause while it runs, ▶ Resume when paused; Reset lit once started; the lengths and presets locked until Reset, in grey with faint − / + |
| Lyrics | speech bubble outline | filled bubble, lit button |
| Completed tasks | arrow pointing right, folded | arrow pointing down, listed |
| Play / pause | play | pause |
| Task | empty circle | white circle with a black check; title struck through |
| Mute (call) | microphone, grey pill button, "Mute" | crossed-out microphone, white button (the accent on Glass), "Muted"; a red crossed-out microphone on the closed island's right |

Controls that cannot act right now (Clear All with nothing to clear) stay in
place, dimmed, so the layout never jumps.

### Motion

- Size uses one spring for growing and shrinking: stiffness 155, damping 25, the
  corners' spring: straight to its size, never past it and back.
- Settings → Island → Open and close speed (`island-motion-ms`, 250 to 1000 in steps of 50, 550 as Isle comes: the time
  to within 1% of the size) plays that motion faster or slower: stiffness goes with the square of the pace, damping with
  the pace, so no speed overshoots. What is timed to the island's growth goes with it (motion.js's `paced`): the
  cross-fades and page slides below, an alert's icon and level bar, the capture button's wait for the island to have
  closed. Auto-hide, hover delays, how long alerts stay and song fades keep their own time.
- Corner radius and shoulders use the same speed without overshoot, and are
  clamped every frame so corners never exceed the visible body: the outline
  stays clean at every size in between.
- Content cross-fades: outgoing 160 ms, incoming 320 ms after a 120 ms delay
  (the shape makes room first). No scaling.
- Pages slide 48 px with a fade, 260 ms ease-out.
- Touches keep their own time at every open and close speed (`TOUCH` in motion.js), start from wherever the last motion
  left off, never go past their end, and do nothing with the system's animations off:
  - Pressed (pointer, finger or keys), what a button holds draws in by 4 px, an icon by a sixth at most, in 80 ms, and
    comes back in 200 ms as it is let go or left; the shortest click goes all the way down first. The button itself
    keeps its size, so its edge stays a place to click. Cards, notification rows, files and other rows dim instead of
    scaling; a button inside one answers alone.
  - An icon that changes (play and pause, mute, the pin, the bell) draws in and fades in 70 ms, then the new one comes
    in 170 ms: one icon throughout, so quick toggles never show two.
  - The lit ground of the open tab, a segment and a timer preset slides to the new choice in 220 ms (choices.js), by its
    transform alone.
  - A deleted reminder folds away as a ticked one does. A removed clip fades, then the others slide over; a new clip or
    file fades in as the others make room.
  - A slider glides over a change of 4 px or more made elsewhere, never under the pointer nor as it first shows. A tab's
    dot fades in and out.
- A cleared notification fades and folds away in 240 ms, its gap with it; Clear
  ripples down the list 24 ms a card (144 ms at most), then the empty state
  fades in over 180 ms once the last card has gone. A card slid right follows
  the pointer, fading toward 35% at the right edge; let go short of 72 px and it
  glides back over 180 ms, past it and it carries on out to the right over
  240 ms as its gap folds away.
- A new song while the closed island shows one: its cover and title fade out (160 ms), the island takes its
  new width, and they fade in (320 ms after 200 ms). New lyrics on show fade in over 320 ms.
- With "reduce animations" on, everything jumps to its end state; a dragged
  card snaps back or goes at once.

## 3. Interaction flow

| Input | Closed / alert | Open |
|---|---|---|
| Pointer rests 120 ms (Settings: 60–1000 ms, or click only) | Open on the default page | – |
| Pointer on the hidden island (Settings: auto-hide) | Comes back down; then as the row above | – |
| Pointer leaves | – | Close after 300 ms (not while typing or dragging a file) |
| Hold a card and slide it right, or swipe two fingers right over it | – | Drag it right with the pointer or fingers, a red Delete hint showing behind it; let go half the card's width or more (72 px with two fingers) and it goes out to the right as its gap folds away, short of that it glides back; vertical scrolling and leftward swipes on the list still scroll |
| Click | Open now (an alert opens on its page) | Normal button clicks |
| Middle-click | Play / pause | Play / pause |
| Right-click | On an alert: put it away; else bring the call, or the music player, to the front | Bring the music player to the front |
| Pointer on an alert | Holds it; it goes 1.5 s after the pointer leaves (one asking, a reminder or an event keeps its own time). One the pointer doesn't open (with a button) and an answer show a × on their icon to put them away | – |
| Two-finger swipe up / down on an alert | Put it away / open it | – |
| Hold an alert that can be put away and slide it left or right | It follows the pointer, fading; let go 40% of its width or more and it slides out over 180 ms and is put away, short of that it springs back. One that asks (Allow, Deny) is not dragged; the pointer resting on one held aside does not open the island | – |
| Super+V (GNOME's calendar shortcut) | Open the Calendar page, held open (Settings → Pages → Shortcuts may give it to the clipboard history instead, search ready, pressed on the Shelf's row; with the page it opens left out of the island, it opens the other one) | Close; on another page, turn to this one |
| Super+I (Settings: any shortcut) | Ask the assistant; typing while it listens types the request instead | Speak again |
| Click a tab | – | Go to that page |
| Pointer rests 150 ms on a tab (Settings → Island → Switch tabs on hover; off by default) | – | Go to that page; not within 0.4 s of the island opening under the pointer, nor for a tab that slid under a pointer at rest as another opened |
| Ctrl+Tab, Ctrl+Shift+Tab (or Ctrl+Page Down / Up), held open from the keyboard | – | The next or previous page with a tab, round from the last to the first |
| Ctrl+1 … Ctrl+9, held open from the keyboard | – | The first … ninth tab shown |
| A page's own shortcut (Settings → Pages → Shortcuts; none at first) | Open on that page, held open as with Super+V | Close; on another page, turn to that one |

Shortcuts are set in one place, Settings → Pages → Shortcuts, one a page: Super+V shows on the row of the page it opens (the Shelf's clipboard or the Calendar). Given another shortcut there, that page lets go of Super+V, which then opens nothing; Super+V pressed in the sheet that asks for either row's shortcut takes it back: GNOME takes the keys before any window sees them, so Isle hands them to the sheet while it waits. One GNOME or Isle already uses is refused, saying which. A row's × takes off what it shows (its own shortcut, or else Super+V, which then opens nothing until given again); the sheet that asks for a shortcut fits what it says, no scrolling, with Esc to cancel and Backspace to remove. The Clipboard page says which shortcut opens the history.
| Scroll, or swipe with two fingers, over the header (tabs and status) | – | Change page: down or right the next, up or left the one before; one page a swipe, one a wheel click (at most one every 0.2 s while it spins); stops at the first and last page |
| Scroll, or swipe with two fingers, over a page | – | Lists, lyrics and the calendar's events scroll; a card in Notifications slid right clears it; the page never changes |
| ← → ↑ ↓ Enter (search field) | – | Choose a clipboard card, among those the search shows; Enter pastes it into the window in front |
| Esc | – | Clear the search, stop typing or renaming; then close, however the island was opened (a shortcut, a click or hover). Opened by the pointer the island takes no keyboard: the app in front keeps every key but Esc, which is Isle's only while the island is open (a binding of GNOME's, on the desktop and in the overview; a menu or dialog keeps its own Esc) |

**Default page on open**, first match wins: the page of the alert being
shown → the page picked by hand (a tab, a Home card, or the Shelf after a file
was dragged onto the island), remembered for 5 minutes and forgotten when a
call starts → Call during a call → Notifications if some arrived unseen
(during Do Not Disturb) → Home. With Home turned off: Music if something
plays → Timer if the timer runs → the first tab.

Pages, in order: **Call** (only during a call) **· Home · Music · Notifications ·
Timer · Reminders · Agents · Shelf · Calendar · Apps · Devices · Usage · System** (Apps, Devices and
System only with their switches on, Usage only with an AI plan found, Agents only while an agent has a session open), one tab each in the header. Lists scroll
with the wheel or touchpad and never show a scrollbar.

## 4. Closed island

- Where it is: on the main display, in its top bar; or (Settings) on the display of the window in use,
  moving there once closed; or (Settings) on every display. A display without the top bar has the island
  hang from its top edge, with a header of its own when open, and GNOME's clock comes back to the main top
  bar meanwhile (not on every display: the main one always has an island). So does the main display when
  another extension moves the bar off its top (to the bottom of the screen, say), or keeps it for the
  overview alone (Just Perfection with the panel off); Isle then leaves the bar's colour and height as that
  extension has them. A bar slid away for a moment (Hide Top Bar) is still the top bar: the island keeps its
  place in it. While the bar is away, slid out or under a full-screen app, the island has no black bar to grow
  out of and hangs from the screen's top edge, with no band above its shoulders, until the bar is back.
  Where the bar is drawn counts, so a bar inside another extension's panel (Dash to Panel at
  the top) holds the island, drawn over that panel, and one at the bottom of the screen does not.
- Other items another extension puts in the bar's centre (Vitals, Top Bar Organizer) line up beside the
  island, clear of it and its shoulders: the room Isle keeps there grows on the side with fewer items, so the
  island stays centred on the display.
- On a display where another extension puts a top bar of its own, that bar's clock is away while the island or a
  copy of it is there, as GNOME's is in its own bar; a clock kept at that bar's left or right stays (#168).
- On every display, the island itself is on the display of the window in use, as above, and each other
  display shows a copy of it: the closed island, and every alert at the same time and in the same shape.
  Only the island opens. The pointer coming onto a copy (or a press on it) moves the island into the
  copy's place, where it holds an alert or opens as usual; a copy that grew under a still pointer counts
  once the pointer moves, as the island does. Once the pointer leaves and the island is closed, it goes
  back to the display in use. A fullscreen window hides the copy on its display; the island leaves that
  display for one without, so alerts still show on the others. With Over full-screen apps or Reveal in full
  screen on, the island and the copies stay instead, hidden as below. Auto-hide hides each copy as it would the
  island on that display, each with its own wait; pointing at a hidden copy's band brings the island
  there.
- **Hide the top bar** (Settings → Bar and Dock, off by default) leaves the island at the top edge and
  lets maximized windows fill the display. The clock and Do Not Disturb's crossed-out bell are centred together.
  Panel indicators are hidden. The menu button beside the gear opens GNOME Quick Settings below
  the open island, with the island's glass and tint. Super+S opens the same menu. The controls,
  submenus and keyboard navigation belong to GNOME. The island and its copies step aside throughout
  Activities so the search entry stays clear. Turning the option off restores the panel and its space.
  With this option, **Beside windows** and **With the top bar** hide the closed island while an app
  has focus on its display, including a floating window. Resting the pointer for 90 ms within the top
  12 px of the island's width reveals it without taking clicks from the app. In full screen this
  requires **Reveal in full screen**. Alerts follow the usual settings.
- Auto-hide (Settings → Bar and Dock, off by default): **Always**, after the pointer has been off the
  closed island for the chosen wait (3 s by default); **With the top bar**, at once as another
  extension hides the bar (Hide Top Bar, Just Perfection) and back with it; **Beside windows**, after
  the wait while an app's window under it reaches the top (its top within 5 px of the bar:
  maximized, tiled or moved up there), not in the overview. It is drawn up into the top edge
  (260 ms, speeding up, fading only over its last third), clock and activities with it, and the clock's
  place in the bar stays empty; it comes back down (300 ms, slowing as it lands). Whole pixels, cut at
  the island's top, so nothing shows on a display above; GNOME keeps drawing it over a full-screen
  window until it is all the way in. Shown again, what it shows is placed for the width it took
  meanwhile. Hidden, only its top band (the
  bar's height, or 2 px at a display's top without the bar or with the bar hidden by another
  extension) takes the pointer: pointing there brings it back without opening it (it opens once the
  pointer moves on it and rests again), and what is below takes clicks as if it weren't there; on X11
  (GNOME 49 and older) that holds in the top bar only, as a display without it keeps the island's
  input region. Alerts, the open island and the assistant still show.
- Rest as (Settings → Island, the last row of Behaviour; for Auto-hide; over a full-screen app always out of sight): **Out of
  sight** (the default) as above, or **A small tab**: the island shrinks on its springs (width, height
  and corners, not a slide) to a flat tab 64 × 6 hanging from the middle of the display's top edge, its
  bottom corners 3 px round and no content, in the look's own material (black, or its glass); notch-like
  whatever the shape, so a pill rises to the top edge as it shrinks, over the bar. Only the tab's band
  (its width, as deep as the bar or the 2 px edge band, at least the tab) takes the pointer: pointing
  there for 100 ms opens the island in one move, from the tab straight to the open island (no stop at the
  closed island; a pointer only passing along the top edge goes on by); once closed and left, after the wait
  it shrinks to the tab again. Alerts, the open island and the assistant grow out of the tab through the usual morph. Copies
  on other displays rest as tabs too; the clock's place in the bar stays empty as above.
- A top bar another extension shows over a full-screen app (Just Perfection, Hide Top Bar's reveal;
  #83, #116) holds the island as on any desktop: the island shows in it, takes the pointer and alerts,
  and auto-hide works as without the app; once the bar goes, so does the island, as below.
- Over a full-screen app the island is GNOME's to hide, and alerts wait until the app leaves full
  screen; with Settings → Alerts → Over full-screen apps on, it stays there hidden instead and shows
  only for alerts (and the open island or assistant asked for), never on pointing. With Settings →
  Island → Reveal in full screen on (off by default, #80), it stays there hidden too, out of sight, and
  takes no pointer at the top edge: the app keeps it for its own toolbar (#128). A push brings the island
  back until the pointer leaves, whatever auto-hide is set to: the pointer pressed up against the top
  edge within the closed island's span, 100 px of motion within 1 s (a pressure barrier, as GNOME's hot
  corner; none on a display with another directly above it). Brought back so, it shows without opening
  until the pointer moves on it and rests. Copies on other displays do the same.
  Alerts still wait unless Over full-screen apps is on: the one on screen as the app takes the screen
  waits with them, an agent's ask goes back to its terminal, and what waited shows once the app leaves
  full screen (or in the overview). On X11 (GNOME 49 and older) the hidden island leaves the input
  region there too.
- *The tasks left* (GNOME; `tasks-count`, off by default), beside the clock only while nothing else has a side: with one list
  its dot on the left and how many on the right; with two, a dot and a figure each side, mirrored; with more, up to
  three dots on the left and the total on the right. "99+" past 99, nothing with none left. Both sides hold something or neither
  does, each as wide as the wider, so the clock stays in the middle. With music alone, the total takes the place of the song's
  bars, over the dots of up to three lists, in a tile of the cover's size and corners, so both sides look alike; a click there opens Reminders.
- *The AI agents at work* (GNOME; Settings → AI Agents → Live sessions, on by default), beside the clock,
  over the unread dot and the tasks left. With nothing else on the island, one agent: its logo in a ring on the left and a mark for
  each of its sessions on the right. Two: a side each, the logo outside; of more, those with the session that matters most.
  A timed task without its title looks as the timer: a dial with its hand, toward its estimate or round once an hour, and its time in
  its list's colour. Beside an activity (a recording, a call, music, the timer, a timed task) the agents have the island's ends, and the
  activity and what goes with it stay next to the clock: logo, cover | bars, marks; so the ring and the time left, the phone and the call's
  length, the task's dial and its time. Two have a side each, with one mark: Claude, cover | bars, Codex; a second activity, or a muted
  microphone, then takes the place of what goes with the first (a recording has only its dot). With more on the island, a second activity beside one agent, a
  recording with one, or a timed task with its title, one agent stays, at the island's right end: the one that needs the user, else the
  first at work. What goes with the activity then moves to its own side (the cover and its bars, the ring and the
  time left, the phone and the call's length), so both sides hold as much (a recording has only its dot: the next activity's sign goes beside it, the timed task's first, with an agent or a second activity on the right; with the timed task alone, only its mark; and a
  timed task without its title has its mark and its time there); other activities' signs and a muted microphone come before the
  agent, two at most, and then it has one mark. Only the assistant at work, or isled down, takes the agents' place.
  Each of the user's accounts is an agent of its own, with the account's first letter beside the logo. Neither side
  is wider than the other, so the clock stays in the middle.
  - A mark tells its state by its shape as well as its colour: a blue ring that fills with the session's list of tasks (with no
    list, an arc that turns, still with animations off or nobody at the computer), an amber disc with "!" when it waits for
    the user, a green tick when it is done, a red cross when an error stopped it. The most pressing first: waiting,
    failed, working, done. Past three sessions, the first one's mark and how many there are. A tick or a cross goes once
    seen (the Agents page opened, or the agent's window in front), or after 5 minutes. A session at rest has none.
  - *Sessions* (`agent-marks`). *Barely there* (default): the logo alone, with no ring. At work it breathes, from 40% to full and back in 3.2 s, in
    steps of 110 ms (still at two thirds with animations off or nobody at the computer), and says nothing else; one that waits, failed or is done has
    the logo at full and that one mark beside it. *A ring with their state*: round the logo, blue at work, filled with the tasks of all its sessions, or an arc that
    turns with no list; whole and amber, red or green when it waits, failed or is done, with its mark. Alone on the island, the other side has a figure:
    "3/7" tasks, "×2" sessions with no list, "1/3" waiting beside the mark. In both the most pressing session speaks for all, and the plan shows only near its end, a ring
    in amber or red (inside the state's, at work alone). While one agent has no mark, its logo has one end and the activity's sign the other: logo | cover, the time left, the call's length,
    the task's time; with a mark, or two agents, as above.
    The rest show the logo in its *Ring* with: a plain dot each, one that
    needs the user keeping its sign ("?" for a question); a mark each; or how many, amber when they wait. Or nothing.
  - *Plan in the ring* (`agent-ring-account`), with dots, marks or how many and several accounts: the session's own, one account's, or a ring for each
    (two at most, the session's own outside, the logo smaller within); with a logo for each account, each has its own.
  - *Ring* (`agent-ring`), with those too: how much of the plan is used, of its fullest limit, amber and red from the
    Usage page's own marks (default; no ring while AI usage is off or not read yet); the tasks done, of all its sessions
    at work; or none.
- Centre: the clock (24- or 12-hour as Settings → Island → Time format says, by default as GNOME's clock; with 12 hours a smaller, dimmer AM or PM beside it, unless Settings → Island → Show AM/PM is off), exactly centred; with Settings → Island → Show the date, the day before it ("Fri 6", as large, 70% white, 6 px from it), day and time centred together and the island only as much wider as they need, beside the unseen dot and beside an activity too (music, a call, the timer), the island widening for it; not while a song's title stands in for the time; while the screen records,
  how long it has been recording in its place. A call keeps the clock (its length is on the open
  island). With Settings → Island → Clock in the island off (#62), the closed island (and its copies) keeps
  its size with the clock's room left empty, and Show the date goes grey; Isle puts no clock of its own
  anywhere else, so a clock another extension adds to the top bar has it to itself. The open island's header
  keeps its clock. Settings → Bar and Dock → Clock in the top bar (Off by default; Left or Right) adds Isle's own
  clock, an item of its own at the end of that side after what is there (it never moves another's), showing
  the time, the day and time, the date and time (the default), or the date alone (Top bar clock shows), 12- or 24-hour as the island's; a
  press opens the Calendar page held open, as Super+V does, and a press again closes it. It is the side's
  extra: while that side has no room for it beside the other items (GNOME gives each side half the bar beside
  the centre, and a fuller side spills towards the island), it gives way, and comes back once there is room.
  It goes while GNOME's clock shows in the island's place (the island on another display). While it shows, the
  closed island keeps its own clock too (Settings → Bar and Dock → Keep the island's clock too, on by default);
  with that off the island leaves its clock out, so the time is there once, and has it back whenever the bar's is not there.
- Isle's items in the top bar (Settings → Bar and Dock → Items, off by default, each with its own switch), added
  to GNOME's bar as items of Isle's: left of the island, in this order, the Isle menu (a small pill: Isle Settings,
  then Lock, Suspend, Restart and Power Off, each only where GNOME allows it), the focused app's name in bold
  (its windows, New Window, Quit; hidden with no app in use), "Window" (Minimize, Maximize or Restore, Tile Left,
  Tile Right, Move to Workspace, Close, each only where the window allows it; hidden with no window) and the
  workspaces (a 6 px dot each, the one in use 14 px wide; a click goes to the next, a scroll either way), which
  take the place of GNOME's own workspace button while they show. Right of it: other extensions' items, a 1 px
  line, GNOME's system items, the assistant's sparkle (a press opens the assistant as its shortcut does) and Isle's
  clock. Isle never moves, restyles or opens another extension's item: where the island leaves them no room
  (each side has half the bar less half the island), the ones furthest from the system's wait behind "+n"; each
  press on it shows the ones before, a group at a time, and round to the first group again, so all can be reached. On the left Isle's own give way, the Window
  menu first, then the app's name, then the workspaces. Menus are GNOME's popup menus in the island's look
  (black, or the glass in use). The bar is black or white (Settings → Bar and Dock → Colour) at its opacity; white
  from 35% up turns its text and icons dark, and the island keeps its own look on it. None of this while the bar
  is hidden, is not at the top of the screen, or sits in another extension's panel: the bar is then left as it is.
- Isle's dock (Settings → Bar and Dock → Dock; off by default): GNOME's own dash, at the bottom middle of the
  desktop, 6 px clear of the screen's edge, in a 20 px rounded bar that is Black, Glass (its own Glass slider, Clear to Dark,
  apart from the island's), Clear Glass, Crystal or a colour of your own (Look;
  Colour, and Opacity 0–100%: under 100% what is behind the dock shows through, blurred; on a pale colour the
  dock's one-colour signs turn dark), or
  Blur My Shell's while that is followed (the row then reads “Controlled by Blur My Shell”). Its contents are
  GNOME's and are not changed: pinned and running apps, their order, the running dots, the separator, Show Apps,
  each one's menu, drag to reorder. After them, past a line, the Trash (Trash, on by default; GNOME's dash has
  none, Ubuntu's dock does): a click opens it in Files, and its icon tells whether anything is in it. Icons are
  40 px, with 7 px of the bar above and below them, and step down to GNOME's smaller sizes (32, 24, 22, 16)
  when they would not all fit the screen. Under the pointer (Magnify under the pointer, on by default) the icon grows
  from its foot to 1.3 times and rises 4 px, the ones beside it half as much, the second from it not at all, on a
  curve with no corner as the pointer moves (without widening the dock), drawn from a picture of that size so
  it stays crisp; no icon moves sideways, and the bar keeps its length and place. A running app's dot (4 px, white, dark on a pale dock) stays at the dock's foot under its icon as the icon rises. Growing and settling take
  140 ms; nothing moves while the pointer is elsewhere, an item's menu holds the row as it is, and a drag lays
  it flat. Windows keep clear of the dock at rest; it steps aside for a fullscreen window. Auto-hide (`dock-auto-hide`,
  #164, off by default) hides it **When a window covers it** (one on this workspace that lies over its place, in front or
  not, a dialog too) or **Always**. Windows then have the whole height, and the dock slides up over them from the bottom
  edge and off it again, on the island's own spring (so at the Open and close speed), turning round from where it is, at
  once with animations off; its glass goes along without being blurred again. When it does is `dockStep` (`dockRules.js`):
  it comes once the pointer rested 120 ms on the edge under it (moving less than 12 px; pushing on against the edge is
  resting), 300 ms for something dragged, never for one passing by, with a button held, over a full-screen app or while
  a menu or the open island has the pointer; it goes 300 ms after the pointer left it, its grown icons and their name,
  100 ms once it was clicked, and stays while a menu of its is open, an icon is dragged or the keyboard is in it. A
  window covers it once it lay there for 100 ms, and has left once it is 12 px clear for 250 ms, so one held at the border, one
  that opens in steps or a workspace passed through moves it once or not at all. Hidden, it takes no pointer: a click at
  the edge is the window's. The edge is its last 2 px, or 12 with a display below, where the pointer does not stop: one
  on its way down there is through before the 120 ms, and nothing holds it up.
  It shows in the overview, coming and going with it. In the overview it stays as it is on
  the desktop, in place of GNOME's own dash there (larger, and a second dock), which is hidden while Isle's dock
  is on; Show Apps in it opens and closes the app grid there. Never two docks: with Dash to Dock or Ubuntu Dock running, Isle asks “Hide
  … while Isle's dock is on?”: Hide turns that one off, and on again when Isle's dock is turned off or Isle is
  turned off or removed; Cancel turns Isle's dock off. While another extension's panel holds the top bar the
  dock does not show, and its row says so; it shows once that is gone.
- Seconds (#114): with GNOME's own Settings → System → Date & Time → Seconds on (`org.gnome.desktop.interface
  clock-show-seconds`), the closed island's clock, Isle's top bar clock and the open island's header show
  "14:05:09" (no setting of Isle's). The closed island is measured again once as the setting changes; its
  figures are tabular, so it keeps one width from second to second.
- The song in the clock's place (Settings → Island → Song title instead of the clock; off by default): while a song
  plays and music leads (no recording, no call), its title in semibold and its artist after it, quieter (70%),
  in 13 px (14 px hanging). As wide as its words up to 200 px, cut short with "…" past that; it never moves.
  The island widens for it on its spring. Paused, the clock is back.
- Another extension may move GNOME's clock out of the centre to the bar's left or right: Isle then leaves it
  shown where that extension put it (its menu included), keeps the island's room in the centre with a spacer
  of its own, and hides it again once it is back in the centre. A clock moved anywhere else (an extension
  that remakes the whole bar) stays hidden, as before.
- One island, the activities on each side of the clock, as wide as they need and no wider. Left: the first activity that applies, in the order
  screen recording → a call → on GNOME, the task Super Productivity is timing → music (a song playing or paused, until its player closes; a browser's
  video or voice note until it is over, at its end or paused a minute; none with the Music page left out) → the timer (a session or break under way); with none, a white dot while
  notifications are unseen, else the tasks left (below); a call's green phone is followed by its length ("4:12", green, the timer's type)
  when the right holds something else. Right, a warning or the bot alone, else all that apply, in this order:
  1. a warning (Isle's service stopped; a click offers to restart it);
  2. the bot, 18 px, in the look chosen, blinking and glancing every few seconds (the assistant works
     on a request or a command runs with the island closed; a click shows it);
  3. a red crossed-out microphone while a call is muted;
  4. the second and the third activity's signs, 6 px apart: the timer's ring (running down with the phase),
     the song's cover, a call's green phone, or the timed task's mark and time; the song's music bars before the timer's ring when the
     music leads and the timer is the only other;
  5. with no other activity, what goes with the first: the song's music bars (or the tasks left, with their count on); the timer's time left
     ("17:32", to the second, in the timer's colour, 13.5 px bold, 14 on Large); a call's length.

  Tidy to the pixel: the cover, the timer's ring and the music bars are one width (18 px; 20 on Large), the ring's line 2.5 px, the bars 4 px shorter, the phone 16 px and the bell 14, all on the time's centre line, each as odd or even as
  the island's height so it sits centred top to bottom (a bar Isle did not size keeps its signs 2 px
  clear, as small as that takes). So both ends have
  the same room (a pill 8 px, a notch 15) and both signs the same gap to the time (14 px), the time centred
  between them; an odd-wide time (the Large clock) cannot be
  centred on whole pixels, so it sits half a pixel off and its gaps differ by 1. The island's width is
  even and the same at every display scale: the time is measured as drawn at its CSS size, not as
  hinted at the display's scale. With the usual time and music playing: 126 wide in a pill, 140 in a notch
  (Large pill 134); with a timer, 194 and 208. The `tidy` scenario of the headless harness measures every
  state, shape, size, look, Text Size and scale against these rules.

  | Shown | Left | Right |
  |---|---|---|
  | Screen recording | breathing red dot | – |
  | Call | green phone | – (red microphone while muted) |
  | Music | cover art | music bars |
  | Timer alone | its ring | the time left |
  | Timer with privacy dots | its ring | the dots |
  | Call and music | green phone | the song's cover |
  | Music and timer | cover art | the timer's ring |

  The timer's ring and the time left beside it are orange while focusing on Black and white on Glass, Clear Glass and Crystal,
  green on a break, and dim while paused. The ring is a dial: lit for the time left, clockwise from 12 o'clock, a hand from
  its middle at the end of what is lit; the rest of it keeps the colour, dimmed. The bars dance only while the song plays and the closed island is on screen, and rest
  after a minute without input; paused, they rest and dim, and the cover stays until the player
  closes (a browser's, until it is over). While paused, × on the Music page puts the player away until
  it plays again.
- Privacy dots, in the same island after the right side's sign: green camera, orange microphone,
  blue screen sharing (7 px, 4 px apart). On a call the microphone's dot shows only while another app
  records too. Settings → Island → Privacy indicators. While the Shelf is shared with a phone, a
  violet dot joins them (whatever that setting says), so sharing is never forgotten.
- Do Not Disturb: a small crossed-out bell (14 px, 16 on Large) before the time (or the recording's length), the
  time still centred, whatever the sides hold. Beside an activity it takes no room of its own: it sits
  in the middle of the gap between the left sign and the time (within a pixel), and the island keeps
  its width. With the clock alone it hangs 6 px before the time, the island as wide as that needs.

## 5. Pages

Every page shares the header row inside the top bar. On
the left, a tab per page: icons, the open page's in a lit pill with its
name, and a red dot on Notifications while some are unseen. On the right a
red "● 0:42" pill while the screen records (click to stop), a green "📞 1:15"
pill during a call on any page but Call (click: the Call page), the privacy
dots, the music bars, the capture button (Settings → Island → Capture button; off by default), the assistant's sparkle, `[timer ring] Tue 20 Oct 12:26` and the gear. The
first tab's pill, the gear's icon and the pages' contents share the same 20 px edges; every tab is 26 px
tall, 3 px from the band's top and bottom, the open one's name on the clock's line. When the tabs and
the status together need more than 600, the island grows to fit them, by the same amount on both
sides so it stays centred. The Call tab, its phone in green, only shows during a call, and the
Devices tab only while a Bluetooth device is connected. The Call tab always comes first; the others are
in Isle's order (Home, Music, Notifications, Timer, Reminders, Agents, Shelf, Calendar, Apps, Devices, Usage, System) unless
Settings → Pages → Tabs moves them: its arrows move a tab left or right, at once, the open page staying
open, and Reset Order puts Isle's order back. Ctrl+1–9 and Ctrl+Tab follow the order shown. Scrolling or swiping over the header changes
the page (see §3).

Pages sit 20 px in from the island's sides and from its bottom (cards' 12 px corners concentric with
the island's 32); on each page rows and columns line up on shared edges, and buttons and switches
come in one size each (text buttons 25 px tall, an alert's own included).

**Home** (the house; on by default, Settings → Pages → Tabs turns it off like any page) is every other page at a
glance: the cards picked in Settings → Pages → Home (`home-cards`; Notifications, Timer, Reminders and Calendar at
first), side by side in the tabs' order, each only while its tab is on (its switch there is greyed while the tab is
off); with none to show, one quiet line: "Pick cards for Home in Settings → Pages → Home". Shelf and Call have no
card: Shelf is opened from its tab, and Call takes over during a call. Opening the island lands here unless a call or unseen notifications
come first (§3). A card's body opens its page; what is on it acts in place (play and pause, the timer's start, a
reminder's tick). Every card is as tall as the page (144, 204 on Large; 150 on Windows, whose pages are 150 tall), 12 px corners concentric with the island's
32, 8 px apart, the row 20 px in from the sides and bottom; a card grows from its least to its preferred width (a
regular card 152 to 168, Calendar 164 to 176, the music card 224 to 256; on Large 168 to 188, 180 to 196 and 248 to
288), with 10 px inside: compact, so Home's own four cards, two and two, keep the island at its usual 600 wide (720 on Large). A line too long for its card wraps onto a second (a notification's text, a
reminder, the last copy) and a list shows as many whole rows as fit, then "+N more"; only text longer than two lines
ends in "…", after a whole word. Each but Music and Timer starts with a caption, the page's icon (14 px) and name, dim, its text on
one baseline in every card; the contents stretch with the card (the month's seven columns share its width, 20 px each at least, 22 on Large). Cards share all spare room, leaving only the 20 px page insets even with one or two cards.
The island is 20 + cards + gaps + 20 wide, at least the header and 600 (720 on Large), even, centred,
and never past the display less 16 px each side beyond the shoulders. Up to three cards stay in one row; from four
they go in two rows, balanced by width (Music counting as two, never alone in a row), the top one the larger half,
both as wide as the island. On a display too narrow for that they go on to as few rows as fit, as even as can be (an
earlier row takes the extra card), each row edge to edge, 8 px apart, the island growing taller to fit; Home may take
three quarters of the display's height (other pages half), and only rows that would reach past that leave cards out,
whole, from the end of the order (their tabs stay). None is cut or shrunk, nothing scrolls (homeRules.js; Windows' src/home.rs follows the same rules at its own page height).
Moving between Home and another page, the island glides to the other width as it does for the lyrics, the cards
riding its left edge. Each card keeps its size before its data arrives and when it has none; with nothing to show it
is quiet, the same in every card: the page's icon over one dim line.

- **Music** (wide): a cover large enough fills the card, cropped to fill (one that would be enlarged more than 2.25
  times from Isle's 256 px copy, a tall or tiny one, stays in its corner on a plain card) under a thin, even 20%
  black, its words, times and buttons plain white on it, with no shadow. Then the small cover (28 px) with the artist
  over the album; the title (one line, "…" only when too
  long); the seekbar with the times at its ends (not draggable where the player can't seek, no time left for a
  stream); previous, play or pause, next, dimmed where the player can't, as on the Music page. Every player looks the
  same: only the covers differ. With no current track the card goes away, leaving the Music tab available.
- **Timer**: no caption; the ring (70 px, 106 on Large, its colour the phase's) with the countdown alone at its
  optical middle, and under it Pause (Resume, Start) and Stop, each round button named underneath; Start alone while
  idle. The stack is centred in the card.
- **Calendar**: titled as the Calendar page titles its month ("DECEMBER 2026", the month in red, the year dim), in
  place of the icon and name; the current month, weekday initials in local order, today in red and a dot on days with events,
  inside the day's circle at its bottom (white on today's red). A click anywhere on it, a date included, opens the
  Calendar page.
- **Reminders**: as many open ones as fit, up to three, each on up to two lines with its ring (ticking one works in
  place, a second tap within 0.9 s undoes it), "+N more", or "All done"; the count of open ones in orange by the
  caption. With more than one list, each has its list's dot. Which ones: as on the Reminders page.
- **Notifications**: the count of unseen on a red pill, the latest two as they fit (app icon, who, up to two lines of
  what), what they
  say hidden while the screen is shared as on the page; "No notifications". Home showing them does not count as
  seeing them.
- **AI Usage**: up to three plans, each with its most used limit as the Usage page's bar and colours.
- **System**: CPU, GPU, Memory and Disk two by two, from the System page's own samples; or, with Settings → Pages →
  Home → System card on Bars (`system-card-look`, `tiles` until then), CPU and memory as that page's meters with their
  figures. A tile (8 px corners, 6 px apart, a step lighter than the card) has the metric's icon
  in a ring as long as its share (28 px, 36 on Large; down to 20 and 26 where a tight tile's words need the room),
  centred on its height, and beside it the name, dim, over the percentage, bold; the CPU's temperature at the right
  end of the percentage's line, or of the name's where a tile is under 120 px wide (three digits in the tightest take
  the name's place). Rings and the temperature turn amber, then red: use from 70 and 90% as the meters', the disk
  from 90 and 95% full (where GNOME warns; at the meters' steps an ordinary disk would always be amber), the
  temperature from 80 and 95 °C, near where processors slow down. A metric switched off, or that nothing on this
  computer tells, has no tile: of three, the last goes across; one or two take a row each. Before its first reading a
  tile shows "—". The disk is the one that holds the user's home, its share as `df` counts it; on
  Windows the drive Windows is on. The GPU, the temperature and the disk are read for the card only while it shows
  tiles.
- **Apps**: today's total and the app used most, with its time; "Nothing timed today".
- **Devices**: up to three connected devices, each with its level inside a small battery as on the Devices page (red when low; none for a device that reports no battery), or "No devices connected".

In Black the cards are the device cards' tone, one step lighter than the island; in Glass and Clear Glass a second,
lighter layer of the same glass with a 1 px hairline inside, no blur of their own, the greys a step brighter as
everywhere on glass.

The header's capture button (shown only with Settings → Island → Capture button on) closes the island before opening the system selector. The user chooses what to
capture. The system owns saving and copying; Shelf follows its usual clipboard settings. No picture is sent
automatically. On GNOME, Attach adds a copy up to 1600 px on its longest side to the draft. While sharing,
the alert hides its preview and action. Ctrl+V in the assistant also attaches a copied image.

Settings → Island → Split pills (off by default; Pill only) keeps the first activity, its companion and the clock
together (the cover, clock and bars). A second and a third activity (a call, the music, the timer, in that order
after a recording; not a timed task, whose time stays in the island) each get a round capsule of their own, as wide as the pill is tall, 4 px apart, their sign in the
middle (a cover there is the ring's size); music alone stays one pill. The capsules part once the island rests, joined
at first as a drop pinching in two (320 ms); while it moves, and for the open island, the small tab and alerts, it
keeps a single outline. Windows does the same.

**Call**, with labelled pill controls. A call is the microphone held for over 2 s
(sites open it briefly to ask for permission) by a call app (WhatsApp,
Telegram, Signal, Zoom, Discord, Slack, Teams, Element, Mumble…) or by a
browser with one of its own windows on a call service's page ("Meet - …",
"Zoom", "Microsoft Teams") that shows a call under way (a Meet code, "call",
"meeting") or was in front as the microphone opened. Every recording is
looked at, so a call started while dictation holds the microphone is still
found. Anything else holding the microphone (dictation, a voice assistant,
level meters, recorders such as OBS or Audacity, an app recording its own
sound for an equaliser) is the microphone in use, not a call; a browser's is
looked at again every 3 s while held, as a call's page may come. Who holds
each recording comes from one `pactl list source-outputs` per change, which
also keeps the microphone's dot off until it is known what a new recording
records.
The app is found from the microphone stream ("Google Chrome", "firefox", an
app id), then its window: one titled after a call service first, showing a
call under way before one in front, else the app's latest. The call ends 4 s after the microphone
closes, so an app reopening it (switching devices) keeps the same call.

On the left, a live preview of the call's window (rounded 14 px, 128 px
high, as wide as the window's shape allows between 168 and 228 px, cropped
to fill): you and whoever you call, still moving while the window is
covered, minimised or on another workspace. GNOME Shell draws it from the
window's picture already on the graphics card (a `Clutter.Clone`): nothing
is captured, and it only exists while this page is open. Under the pointer
an ↗ shows; click it to go to the call. It shows the window as a frame instead,
a bar with three dots over the app's icon,
while the preview is off (Settings → Alerts → Calls) or no window is known, and
"Hidden while sharing" while the screen is shared. On the right: the service or app name ("Google Meet", "WhatsApp") and, opposite it
on the same line and at the same size (17 px, bold), the length in green; below, "Voice call"
or "Video call" (while the camera is on) and the app it runs in ("Voice call · Chrome", 11 px); then two
26 px pill buttons, a sign and a caption each: **Mute** on the left (GNOME's default microphone, for
every app; white and "Muted" while on) and **Open call** in green on the right, under the length (brings the call's
window to the front, switching workspace if needed, and closes the island).
When the call ends the tab goes and an open island moves to the next page.

**Music**, laid out as a now-playing card. On the left a 104 px cover
(click: bring the player forward) with the playing app's icon on its corner
(Spotify, Chrome, …; found by name when the player gives no desktop entry; GNOME Web and the web apps it
installs give none, so theirs is read from the player's bus name).
Beside it: title and artist — album (or the app's name) with the lyrics and
output buttons small at the right, the scrubber with elapsed / remaining
time, and previous · play/pause · next centred under them. An app's logo
sent in place of a cover is shown whole, without the badge. With Settings → Alerts → Seekbar moves with
the music (off by default; greyed out until [cava](https://github.com/karlstav/cava) is installed) the
played part of the scrubber, in the player and beside the lyrics, keeps its lower edge still while its
upper edge rises in soft swells as loud as the music is (16 levels from cava, 60 a second; up to 5 px above
the 4 px line, a swell 96 px long drifting along in about three seconds, sinking to nothing over the last
28 px at each end, so it meets the start and the knob). Silent, it is the plain line. Cava runs only while the open island shows the player or the lyrics and a song plays, one for
both; paused, closed or on another page it is stopped. It tries PipeWire, then PulseAudio; one that gives
nothing is not tried again for a minute. It hears the sound on this computer and sends nothing anywhere.
Built for Spotify and YouTube in
the browser; any MPRIS player works. With nothing playing: "Nothing
playing" and "Play something in Spotify or on YouTube".

With Settings → Alerts → Bars move with the music (off by default; greyed out until cava is installed) the
closed island's four bars stand as high as the music is loud instead of dancing by themselves: each bar is a
quarter of cava's 16 bands, low notes on the left, never lower than a fifth of the tallest. Cava runs only
while the bars show and a song plays (one for every display), and stops when the island opens, the song
pauses or the screen is idle; without sound from cava the bars dance as before.

**Volume and output** (Music page, the output button at the bottom right).
The volume with a mute button and percentage, then the outputs (speakers,
headphones, earbuds, HDMI) with a check on the current one; click one to
switch. The output button lights up and fills in while this is shown; it
returns to the player when the island closes.

**Lyrics** (Music page, toggled). The island widens to
720, its contents gliding to their new place. Left, in a column: a 64 px cover, title, artist and the music bars
(dancing while it plays), the scrubber, then the lyrics toggle (lit),
previous · play/pause · next and the output button. Right: synced lines;
the one being sung is white and full size, the others a little smaller,
those to come dimmed by distance and those sung dimmest; the view glides to
keep the current line a third of the way down, its edges fading. Pauses in
the singing (and a long intro) show as three breathing dots. Click a line
to jump there; scrolling by hand pauses following for 4 s. A pin right of the title (off until pressed, as the
open island covers the top of the windows) keeps the island open on the lyrics with the pointer away
(#62); it lets go as the island closes (Esc, a click elsewhere while it holds the keyboard, a page's
shortcut), when pressed again, when the lyrics or the song go (after 5 s with no song, so it holds from one
song into the next), under a full-screen app, and when an alert comes, which then shows (a passing one, the
volume or Caps Lock, does not; nor a new song's, which is left out over the pinned lyrics). Pinned, the island lets go of
the keyboard. The island takes
a wash of the cover's main colour (by hue, so a two-colour cover gives one
of them, not the grey between). States, centred with an icon: "Looking for
lyrics" (breathing dots), "No lyrics for this song", "Instrumental", "Can't
reach the lyrics", "Lyrics are busy right now". Lyrics come from LRCLIB; with Settings → Alerts →
Lyrics from NetEase too (off by default), a song LRCLIB has none for is looked up on NetEase Cloud Music
as well, its credit lines ("作词 : …") left out. NetEase not answering leaves "No lyrics for this song".

Between songs the island stays steady: when a song that was playing gives
way to nothing (browsers report no title and "Paused" for a moment between
videos), the song is shown playing for up to 1.5 s, so the cover, bars and
width do not drop out and back; a song paused by itself shows at once.

The lyrics and the scrubber stay in time for the whole song. While the open
island shows the music (the player or the lyrics, not the outputs), `isled`
reads the player's position at once and then once a second while it plays,
since players don't reliably report stalls, ads or seeks made inside them;
closed, or on another page, it reads nothing. A player that says it plays
but stands still between two reads (buffering, an ad) holds the lyrics until
it moves on again. A speed the player doesn't report (it keeps saying 1×
while playing faster) is measured from two agreeing steps between reads; a
player that says 0× while moving plays on at the speed it is seen moving. A
browser's read that jumps back more than 1.5 s, or a read of 0, is believed
only once the next read moves on from it. A player that stops answering
holds up no other.

**Notifications**, as cards: a heading "Notifications" with
**Do Not Disturb** (a bell, or a crossed-out bell on white while on; the accent on Glass; the Notifications tab's bell is crossed out too, on every page) and a **Clear**
pill on its right. Below, a card each, 6 px apart, one line tall: the app's
icon (a symbolic one on a grey tile), the title in bold and its text in grey
after it on the same line (ending in "…" when there is more), how long ago on
the right, and its buttons ("Reply", "Mark as read") under them, whole, going
on to another line when they don't fit; under the pointer the card lights and
× takes the time's place. Critical ones come first, on red, their time in
red, and stay until cleared; then the others; low-urgency ones last, quieter
(the title lighter, the text dimmer) (#156); newest first within each. A list
holding more than one of these kinds says **NOW** over the first ordinary
card and **EARLIER** over the first low one.
Cards past the top or bottom edge fade out alike as the list scrolls (#94), with
8 px of room under the last card at the end. The newest 50 are built
first and the next 50 as the list nears its end, a card is added or removed
on its own as a notification comes or goes, and a title or text longer than
500 characters is cut before it is laid out. Clearing one with × or Clear
fades and folds it away, the cards below rising into its place (Clear from
the top down, one after another, with the ripple capped at 144 ms); once the
last is gone the empty state fades in. Holding a card and sliding it right
drags it with the pointer, fading toward the right edge, with a red
"Delete" showing behind it where it was; let go past half the card's width
and it carries on out to the right as its gap folds away, short of that
it glides back (under reduced motion it jumps back or goes at once). A drag
never clicks the card. With a touchpad, swiping two fingers right over a card
does the same: the card follows the swipe, clears past 72 px, and snaps back
short of it; vertical scrolling and leftward swipes pass through to the list,
and a swipe never changes the page. Click a card to open
it (the island closes). Opening the page marks them seen. Empty: a bell,
"No notifications · You're all caught up". With Settings → Alerts → Taller page (on by default, so a card is never cut off; #94) the page
is up to three cards taller than the others (276; 342 on Large), so it ends on as much of the next card as theirs, the
island growing at its bottom as the page comes and back as another opens; never past the middle of its display,
so on a small one it grows by fewer whole cards (the whole cards that fit), or none. Under it,
Only as tall as needed (on by default) grows it only by the cards its notifications fill, as tall as the other pages
with few, and a list longer than the page ends on a whole card with the island 20 px below it; off, it is always at
its tallest. Each page
is laid out at its own height from the top as the pages slide: the one coming in (or going out) stays where it rests
while only the island's shape grows or shrinks round it.

**Timer** (its tab, its Settings page and its row in Settings → Pages → Tabs say
Timer): a 104 px ring on the left, lit for the time left and running down
as the phase runs (orange while focusing on Black, white on glass; green on a break), the time left inside and the
phase under it ("Focus", "Break", "Long break"). The ring is a plain arc, with
no hand (the hand is only on the closed island's small dial). Beside it, on
GNOME: **Round 2 of 4** (the work session under way of those before a long
break, or the one just finished on a break) with a dot a session (lit for one
finished, a ring for the one under way, grey for those to come, in the ring's
colour); under it a line, "25 min focus · 5 min break" before a session, then
what comes and when the phase ends ("5 min break next · ends 20:53", "Break ·
ends 21:05", "· paused" while paused); then three buttons as wide as each
other: **Reset** (dimmed before a session, so nothing moves as one starts),
**Start** (Pause while it runs, Resume when paused; in the ring's colour:
orange on Black, white on glass, green on a break) and **More**. No glows.

**More** takes the whole page, which grows 16 px for it; the ring is put away
meanwhile. **Back** and **Done** stand either side of its title and both turn
the page back, as leaving the page does. Under them four presets as wide as
each other, one tap each: **25 / 5**, **50 / 10**, **90 / 15** (work and break
minutes, set together) and **Custom**, lit while the lengths are any other
pair; pressed, it hands the keys to Work's field. Then two columns: **Work**
(1–180) and **Break** (1–60), **Long break** (1–120) and **Sessions** (before a
long break, 1–12), **Auto-start breaks** and **Auto-start focus** (both on as Isle comes, so a round runs focus,
break, focus on its own; a timer kept from before 1.9.0 gets Auto-start focus on once). Each length
has its minutes and − / + (each click counts, however fast; − and + dim at a
limit). The minutes can also be typed: a click anywhere in the field selects
the length, so typing replaces it (digits only, up to three, "180" shown
whole); Enter or a click elsewhere keeps it, kept to those limits, while Esc
puts the old one back; leaving the page keeps it too. From Start until Reset
the three lengths and the presets hold still and take no clicks, keys or
focus: each number reads on in grey (white at 60% on Black, 72% on Glass),
its − / + and the presets dimmed as controls that can't act, so they read as
locked, not broken; and a length half typed when Start is pressed goes back.
Sessions and the two switches still change. Settings has no rows for these:
the timer is set in one place.

While a focus session runs (paused part way included), Do Not Disturb is on,
like a Focus mode; it goes off when the phase ends. A focus session waiting
for Start after a break doesn't count. Isle only undoes what it did: if Do Not
Disturb was already on, it is left alone, and turned off mid-session it stays
off until that session ends, past pauses and the lock screen. It stays on
across the lock screen, and is turned off on the next start if the shell
stopped mid-session. (Settings → Pages → Timer → Do Not Disturb.)

**Shelf** (title "Shelf"): things to keep close, in two tabs on a
segmented control (switching crossfades), and a third, Phone, while sharing
with a phone.

- **Clipboard**: what was copied, pinned items first, then newest first, as
  cards (136 × 96): text
  (three lines; code in a monospace font), links (site and address), images
  (thumbnail with its size) and files (icon, name, "+2 more"). Each card shows
  the app it came from (its own icon, 14 px, then its name, cut short) and, at the card's end, how long ago
  (the age makes way for the hover buttons; over a picture, the icon and the age in a pill). Click a card to copy it ("Copied"
  flashes on it). On hover: pin (pinned items stay at the front and are
  never cleared), a hand-off (text to Reminders; images and files to the Files
  tab) and ×. The bar holds type filters (text, links,
  images, files; the chosen one lit, the others dimmed), search (a round
  button that opens into a field, closing again when left empty) and
  Clear all (asks once more; pinned items are kept). Opened with Super+V, the search
  field has the keyboard: ← → ↑ ↓ choose a card (white outline), among those
  the search shows, Enter pastes it into the window in front (Ctrl+Shift+V in
  terminals). While the screen is shared or recorded the cards stay hidden
  ("Hidden while you share your screen"), unless Settings → Pages →
  Clipboard → Hide clipboard history while sharing is off, which lets them
  show for whoever is watching.
- **Files**: at most 6 files, all in view with no scrolling; a seventh is
  refused until one is removed. Each file is a tile of one size: a 52 px
  square preview, as Files shows the file (a picture cut to a square; a
  document's thumbnail, such as a PDF's first page, whole, made as Files makes
  it when there is none yet; else the theme's icon) with a
  round × always on its corner, and the name below, shortened in the
  middle. Click a tile to copy the file ("copied" shows on it): pictures
  as the image itself, so chat apps and AI chats paste an image, other
  files as a file; double-click to open it. A file the Shelf keeps itself
  (sent from the phone, a clipboard picture: the copies × deletes) also has
  a round ↓, the ×'s twin over the preview's other corner, shown under the
  pointer: it saves a copy into Downloads (never over a file: "Photo
  (2).jpg"), copied off the shell's thread however big, then the alert
  "Saved to Downloads" with Show (the file manager on it, else the folder),
  or "Couldn't save to Downloads" and why (no longer on the Shelf, not
  enough space, Downloads can't be written to). The bar says what the tab is
  for ("No files on the shelf · Drop files here, then drag them into any app", in the island's
  words and the helper's alike), how full it is ("3
  of 6 · click to copy, or drag into any app"; with a file of its own, "3 of
  6 · click to copy, ↓ to save, or drag out"), or "Full · remove a file to
  add another". With `isle-shelf` installed, the helper draws this tab in a
  see-through window placed exactly over it, tile for tile as the island
  draws it, at the island's own size with a larger Text Size too (the
  extension tells the helper its zoom, #149; a helper from before 1.8.7
  keeps its usual size): drag a file out to any app (a chat, an email, a folder).
  Dragging copies; a drag that ends nowhere leaves the file on the shelf,
  and the island stays open until the drag ends. Dragging a file near the
  island (within 120 px, or Settings → Pages → Files' 20 to 300, #148) opens this tab by itself; the helper is started as
  the drag begins and shown as soon as the growing island covers the tab,
  so it takes the drop at once. While the file is on its way the tab lights
  up as one rounded area with an empty "Drop here" slot at the front, and
  the bar says "Drop to keep it on the shelf" (or "Full · remove a file
  first", the area edged red, and the drop is refused); a drag that goes
  off elsewhere closes the island again. When a file lands, light in its
  colour (its picture's main colour, or its type's) rises from the island's
  two bottom corners and fades after about 2 s, and the bar says "Added".
  Without the helper the island's own tiles do all but take drops, with an
  install hint when empty.
- **Phone** (sharing with a phone): a **Phone** pill (a phone outline and
  "Phone") at the end of the Files tab's bar starts sharing and opens a Phone
  tab after Files, there only while sharing. On its right, its top on the
  tab bar's and its right on the page's 20 px inset, a QR code: black on a
  white, rounded card, two modules of white round it, each module whole
  device pixels (4 px at 100%, 8 at 200%; 132 px square). On its left, one
  column from the top, under the tab bar and on the tabs' left edge, each
  block 6 px under the one before; nothing centred, nothing cut, nothing
  past the page's bottom:
  - Not connected: "Scan with your phone" (15 px semibold), then three
    numbered steps (12 px, a number in a small round chip): "Same Wi-Fi as
    this computer, or its hotspot" (in orange, "This network looks public ·
    use your phone's hotspot" or "Open Wi-Fi: others nearby could see the
    files · try a hotspot", on such a network), "Scan the code with the
    camera", "Allow it here with the code it shows". At the bottom, its
    right on Stop's: "Can't scan? Send the link another way" with **Copy
    link**, or, while ufw may keep phones out and none got through, "Phone
    can't connect? ufw may block it" with **Copy fix** (the `ufw allow`
    command); "Copied" a moment.
  - A phone asking: in place of the title and steps, a row per phone (two at
    most; the next as one is answered): "Code 4821" (bold, the digits its
    page shows big) over "iPhone · Safari · 192.168.1.40" in grey, then
    Deny and a white Allow that answer that phone alone.
  - Phones in: the title, then a row each: a green dot, "iPhone · Safari ·
    192.168.1.40" and a round × (three phones at most, asking included; with
    three, the title makes room). A phone whose page closed or went quiet (90
    s; 4 after a goodbye; never while it picks files to send) is still in:
    its row dims, its dot greys, "· away" follows, its × still there. ×
    takes the phone off: its row turns in place into a dim "✓ iPhone ·
    Safari disconnected" (same row, same edge, the × kept as room), stays 3
    s, fades and folds away, the rows under it sliding up; with the last
    gone, the steps come back. Three rows at most of any kind: a row saying
    goodbye goes at once when a new one needs its room, and a phone back
    while its row says goodbye gets a fresh row. Stop takes every row away at
    once, so starting again shows the steps.
  - Under the rows, while connected and with room, the network's note in
    orange with a warning sign ("Only share on a network you trust" when
    NetworkManager can't tell).

  **Stop** at the end of the bar ends it; the tab goes and Files shows. A
  phone that asks also gets an alert (below); answered in either place,
  both go. Files sent from the phone land on the Files tab, as dropped ones
  do (the shelf's six at most), in the shelf's own folder. Sharing stops by
  itself after 10 minutes without a download, an upload, a phone picking
  files or an Allow (a page left open doesn't count), when the screen locks, when the computer sleeps, when Isle is
  turned off, and when this computer's address goes (another network, Wi-Fi
  off: then the alert "Phone sharing stopped · This computer's network
  changed"). A new start is a new code and a new address; the old one never
  works again (see SECURITY.md).

  The phone's page (served by `isled`, one file, nothing from the internet):
  black, rounded, the system's font, mobile first, one 20 px gutter with
  every card and button on the same edges, 12 px between a section's parts
  and 36 px between sections. Isle's bot is on it, drawn on a canvas as the
  island draws it (its white body lit from the top left, the violet, blue
  and cyan glow, eyes that blink and follow the finger): attentive by the
  code, a moment of joy as it is let in and as each file lands, sleepy when
  sharing stops, sad when turned down or taken off, puzzled when it can't
  reach the computer. Connected, it sits small at the top beside
  "Connected · to your computer's Shelf". **From your computer** ("Tap ↓ to
  save."): the Shelf's files as cards (a picture's preview or its kind's
  icon; the name whole over as many lines as it needs, size · kind, a round
  ↓). On an iPhone or iPad a picture's ↓ opens it on the page, full size,
  with "Press and hold the picture, then Save to Photos." and ×; other files
  are downloaded. Empty: "Nothing on the Shelf yet." **Send to your
  computer** ("Room for 4 more files, up to 4 GB each."): a big white "+
  Choose photos or files" (the phone's own picker), then a card per file
  sent, newest pick on top: waiting, a bar and the percentage while it
  goes, a green ✓ "on the Shelf", a red ✕ and why ("No room: the Shelf holds
  6 files" for those picked past the room, "Too big to send", "Not enough
  space on the computer"), or "Stopped" when sharing ended under it. With no
  room the button dims and the line says "The Shelf is full. Remove
  something on your computer to send more." Until allowed: the bot big,
  "Allow this phone", "Press Allow on your computer if it shows this code."
  and the code (46 px, spaced). Endings, each final at once (transfers
  marked Stopped, every button off, nothing more asked): "Sharing stopped ·
  It was turned off on your computer." (sleepy); "Disconnected · This
  phone was removed on your computer." with "To connect again, scan a new
  code from Isle." (sad, then calm); "Not allowed · Your computer said no."
  (sad). Then "No answer" (Ask again), "Too many phones" (Try again), "One
  moment · This phone asked a moment ago. Try again in 85 s." (another
  browser on the phone, or its cookies cleared, under 2 minutes after the
  last new phone from it; Try again), and
  "Can't reach your computer · Same Wi-Fi? Is sharing still on?" (Try
  again; a request gives up after 32 s, 8 s once one failed). The page
  follows the Shelf while it is in view, each answer held until something
  changes (25 s at most), asks nothing while hidden, and says goodbye as it
  closes. The bot draws only while seen, 24 frames a second while things go
  on, then settles to a still pose with a blink every few seconds (and so
  with reduced motion).
  while hidden.

Clipboard history is event driven (GNOME tells the shell when the
clipboard changes; nothing polls) and kept by `isled`: the 20 most recent
items plus up to 10 pinned ones ("Pins full · unpin one" past that), images
with a thumbnail made for the card's shape, sharp at 1× and 2×; an image too
small or thin to fill the card shows at its own pixels in the middle. The cards are only
drawn while the page is open, so copying costs nothing on screen. Copies are never kept
when a password manager marks them secret, from ignored apps (password
managers by default; Settings → Pages → Clipboard), or while history is off.

**Reminders** (a page of its own, the island's full width), in dark mode:
an orange "Reminders" (white on Glass, Clear Glass and Crystal, as its ticks and count are) with the number still open on the right
and a +; under it the reminders as rows of a thin ring and the title over a
hairline that runs from the text to the edge (a long title wraps over as
many lines as it needs, the ring by its first line), scrolling past what
fits, and a
last faint row "New Reminder" (Enter adds and stays ready, Esc stops; + puts
the cursor there). A title holds 200 characters and the list 500 reminders;
longer ones kept from before show cut. Clicking the title renames it in place (Enter or clicking
away saves, Esc cancels); × appears on hover. Ticking one fills its ring
with an orange dot and strikes the title through at once; it lingers 0.9 s
(a second tap undoes it), then fades and folds away, the rows below sliding
up. Closing the island in that moment keeps it done. Empty: "No Reminders",
or "All Done" once today's are ticked off. Done ones are cleared at
midnight.

*Tasks from the accounts* (GNOME; `online-tasks`, off until turned on) join them: the task lists of GNOME's Online
Accounts (Google, Nextcloud, Microsoft and any other that keeps tasks), through Evolution Data Server, which signs in
and syncs; Isle never sees a password or a token. A page with none turned on offers them once, in a line under the
reminders ("Not now", "Show tasks"), knowing the lists' names only: no list is opened before the answer. Turned on,
the lists that can be changed show, but for calendars and lists on this computer that hold no task; Settings → Pages
→ Reminders has a switch for each, the calendars that may hold tasks shown and put away with a button. Events stay on the Calendar page, tasks here.

- *Layout* (`tasks-layout`, `auto`): one account is one list, with a filter in the header when it has several; with
  more (this computer's reminders count as one while there are any) the lists stand on the left, 176 px, each a
  dot in its colour, its name and how many are left, and the tasks on the right. Cards (a chip a list, a card a task)
  only when picked. It is chosen as the page opens and holds until it closes, so nothing moves under the pointer.
- *Which show* (`tasks-show`, `today`): those overdue or due today, and this computer's reminders, which have no day;
  or all. Soonest due first. A list looked into shows all it has left, and the figure beside a list
  is always that. The page, Home and the closed island's count
  follow the same setting.
- A row ends with its list's dot and when it is due (Yesterday, in red once late, Today or its time, Tomorrow, the weekday within
  a week, else the date). A colour too dark for black is lightened, and is never the only sign of a list.
- A task that repeats shows with a faint ring: only its own app completes one, as it makes the next. A list that is
  read only, offline or signed out keeps its tasks on show, their rings faint.
- *Another order*: the lists are put in another by holding one and moving it, in the column, among the cards' chips or in
  the list picker; the others make way, and near an edge it scrolls on. Ctrl with an arrow does it from the keyboard.
  The order (`task-list-order`) is Isle's own, the same on the page, in the picker and for the closed island's dots:
  Super Productivity has no way to be told one. A list not placed yet comes after those that are.
- *Another day*: clicking when a task is due (without a day, a calendar shown on hover) opens the day picker over the
  page: Today, Tomorrow, Next week, No date, and a month beside them. A time it had is kept. Not for a task that
  repeats, a list that can't be changed, nor this computer's reminders, which have no day.
- At most 100 are drawn, the soonest, then "+N more"; the figures count them all.
- Delete takes a second press of × within 6 s, as the task goes from the account too.
- A new one goes to the list looked into, else to the one chosen in Settings (`task-list-default`: this computer, a list
  that is on, or Super Productivity's Inbox), else, or while that one is out of reach, to this computer's while it has
  any, else to the first list that takes it; a chip at the end of the field says which, with a second one for its day, Today among today's.
  Clicking them picks another list or project, or another day, for the new ones until the page closes; Settings stays as it is. One that
  doesn't show where it was added is told of under the list ("Added to Thesis · Tomorrow"). A title holds 500 characters there.
- Nothing is queued: a change the server can't take now is undone and says why under the list for 6 s, a new one's
  words back in the field. One without an answer in 20 s "may still go through", and is not offered again. A list out of
  reach or signed out is named there, with Retry, and is tried again by itself as its account changes; one whose
  account was removed can be taken out in Settings. Home says why a tick there was refused, in the "+N more" line.
- Two lists of one name ("My Tasks" of two Google accounts) show whose each is: "My Tasks · ana".

*Super Productivity* (GNOME; `super-productivity`, off until turned on) joins them the same way, with a switch of its
own: each of its projects is a list in the project's colour, and tasks in none are in "No project", which takes no new
ones. With more than one project they stand beside the tasks. Isle asks its local REST API on this computer, with the
access token pasted in Settings, which is kept in the keyring.

- *Its timer*: ▶, always on a row or a card, starts timing the task, which makes it Super Productivity's current one, in place of any other; the one being timed keeps ■ and its
  time on show ("12:36 / 1:00:00" with an estimate), whatever day it is due, and its row or card is filled with its
  project's colour, at 32%. One timed on another of its devices is
  left alone: Isle says to stop it there first.
- *On the closed island* (`tasks-timer`) it is an activity as the others, after a recording and a call and before the
  music and the timer. Its mark is a dot in the project's colour, or with an estimate a ring filling toward it and full
  past it. The clock is in the middle, both sides as wide, and what is on them as near to that as it can be:
  - *Title and time* (`title`): the title on the left; on the right the mark and the time, then the next two
    activities' signs. The title is cut short to the width of the right side, so it has more room the more is there, but
    never to less than 64 px.
  - *Time only* (`time`, the default): the mark on the left, after the song's cover if there is one (not with Split pills, where the
    cover has its capsule); on the right the time, then the timer's ring. As a task starts being timed, or another takes
    its place, it shows as Title and time for 4 s, counted from when the closed island is seen.
  - *Off* (`off`): not there.
  After a recording or a call, its mark and its time are on the right, without the title. Without isled it goes.
- A task with subtasks is not deleted from Isle, as they would go with it.
- *When it is asked*, as it tells of nothing by itself: every 5 s while the Reminders page is open; every 15 s, only for
  what is being timed, while something is and the closed island shows it; as Home opens; as its app opens, closes or its window is left or come back to;
  as something in the keyring changes; and after a change made here. At rest, never. While it starts, five more times in the first minute.
- Closed, or its API off, its lists stay as they were, their rings faint, and the page says so. Without a token, or with
  one it no longer takes, the page says to paste it in Settings; with the keyring locked, to unlock it. Isle never has the
  system ask for that, or for a new keyring. One or two answers missed in a row change nothing on show.

**Agents** (GNOME; there only while an agent has a session open, with Live sessions on). Left (216 px, only with two sessions or more), the
most pressing first, two lines each: its mark (as on the closed island), its title or its project's folder, and the agent's logo; under
it what it is at: "Running cargo · 3 of 7", in amber what it asks ("Wants to run rm": the program alone; "Asks: ‹question›"), the start of what it said
last, "Its limit resets 16:20", or "Waiting for you". Five fit; more scroll. Right, the one picked, at first the first: the agent's logo, its title, the
project, account and model, and for how long it has been in its state; its last steps, each with a mark and how long it
took or has been taking ("Running cargo", "Editing store.rs": a program's or a file's name alone, never the command
or what a file holds); a line for each subagent; what it is at when no step says it ("Thinking", "Waiting for you", why it stopped).
Once done, what it said last (400 characters at most, without code blocks, headings and tables) and "2 steps · 40s" (nothing past 11 steps: the first are not kept). Stopped by its
plan's limit, when that resets, if a limit of its plan is spent (99%) and its time is known. In the foot, with Numbers on the page on (Settings), its tasks ("3 of 7", green) and its plan's
fullest limits, three together, each a name, a number and a thin bar; near its end a limit is amber, then red (the Usage page's marks), and the fullest then says when it resets.
A command that waits for a permission is answered right there: what it is, all of it, what Always would keep, **Deny**, **Always** and **Allow**, in the place of the
steps and of the field to write in (which stays while something is written in it). An edit, a plan or a question has **Review** or **Answer** (white), or a press on what it asks, which brings back its card.
**Open terminal** brings its window forward (of several of one terminal, the one that names the project, else the last used), there only with one known; in its maker's app, **Open Claude** or **Open Codex** opens that very session.
The times run while the page is on screen, and nothing polls.

**Calendar** (title "Calendar"), as a calendar widget. Left: the
month in red capitals with the year (click: back to today) and ‹ › to move
between months; the week's day letters (from the locale's first weekday,
weekends dimmer); the chosen day in a circle, red when it is today and grey
otherwise, and a dot under days with events. The weeks share 105 px, 21 px each for
five, while a six-week month takes 17 px rows and days so it fits the page. Right: the chosen day ("Today, 20
October"; "Tomorrow", "Yesterday", or its weekday), a **Today** pill when
away from it, a field for the event's title ("New event"; what is typed is the title as it is, a time in it
included; without a time from the Time row it is all day; as long as is typed and never cut: the field grows a line at a time with it, the island with the field, up to
four lines, past which it scrolls to the caret's line; a paste made one line; Enter adds), a clock
button that opens the Time row (Start and End fields and an All day toggle on one line, as tall as the add field,
first filled with now and the next whole hour, the end kept within the day; a valid Start with no End after it gets
the next whole hour as its End; All day and Add stay dimmed until the field has a title; while a time is
being set the page widens to fit the button's widest caption and the row whole, fixed while times are typed, and
back after Add, Esc or closing with no time), then the
day's events as grey rows, in order of time: when it starts in a column of its own ("All day", "08:30", "8:30 AM"),
a bar of its calendar's colour as tall as the title's lines (first line to last, not the row), the title whole (wrapped over as many lines as it takes, never ending in "…", the row as tall as
its lines), and on the right how long it lasts ("45 min", "1 h 30 min"; one begun on an earlier day, "until 10:00").
Today, finished events recede, one on now says "now" in green, the next to start adds how soon ("1 h · in 40 min"),
and a red line with the time it is now lies between what has begun and what has not, starting in the times'
column and running to the list's edge, kept current each minute; scrolled out of sight, it is not shown. Four
events show at once, the island growing to fit them and no further; more scroll, a line under the list saying how
many are out of sight ("3 more · scroll", at the end "3 earlier · scroll up"). A day with none shows a ticked calendar over "Nothing
for today" ("Nothing for this day" on another), dim, the island at its usual height. Enter clears the
field at once and shows the event, faint, until its calendar lists it (or 30
seconds at most), so a slow server never invites a second Enter. With the
account's calendar out of reach (offline, its server down) the event is kept in
Isle with a ring of that calendar's colour for its dot, the field says
"Offline · syncs once online" a moment, and `isled` sends it there once in
reach (then the ring gives way to the calendar's own event). Events come
from the desktop's calendars (Evolution, and accounts added in Settings →
Online Accounts such as Google, in each calendar's own colour) and Isle's
own (orange), kept by `isled` and forgotten after 400 days. Use **Accounts** in
the header to connect or disconnect Google in Online Accounts. The pencil on a row opens
a form for Isle events and non-repeating events on writable connected calendars.
Multi-day events have a title field. Isle's own events have a × to remove them. A trash button on
writable connected calendars asks before deleting a non-repeating event from its calendar.
New events go to an account's calendar: a chip in
the add field (its colour, its name, ⌄) shows which; clicking it lists every
calendar that takes events (not a subscribed one, such as holidays) in the
field's place (the header says "New events go
to", with Done), a row each with its account in grey, then Isle on this
computer, a tick on the one in use. Until one is picked, the first
account's calendar; with no account, Isle's own. The assistant adds to the
same one. An event with a time sent to an account's calendar carries a
reminder (a VALARM) as long before it as Isle's event alert (Settings →
Alerts; at its start with 0 minutes), so a phone syncing the account reminds too; none with event alerts
off, none for an all-day event; one already sent keeps the lead it was sent
with. When the account can't be reached the event is kept in Isle and
the field says "Saved in Isle instead" a moment.

**Apps** (title "App Usage"): where the time went. Off until its switch in
Settings → Pages → Tabs is on; off, nothing is timed and the page has no tab. On the
left the title, then how long the period's apps were in front ("2h 34m
today"); on the right a segmented **Today** / **7 days** / **30 days**
switch. Straight under them, one row per app, most used first: its icon (a generic one for
an app without a desktop file), name, a thin bar (250 px, 320 on Large) against the most used
app, and its time ("1h 12m", or "<1m" under a minute). A bar is its app's colour on Black (what its icon is mostly, lifted to read
on black; white for a grey icon) and white on the glass looks, in four shades, the most used the brightest. Empty: "No usage yet
· Time in the app in front shows up here". Only the application in front is
timed, whether or not there is keyboard or pointer input; it stops when focus
moves to another application, when no window is in front, when the screen
locks, and after five minutes without input, unless a video or another
program holds the session awake; the next input goes on timing. The
extension keeps the stretches and sends them to `isled` at most once a
minute, as the page opens, and when timing stops; nothing is asked while
the page is closed. A stretch past local midnight counts for each day it
spans. `isled` keeps 30 days in `~/.local/share/isle/app-usage.json`, and
only GNOME Shell may report, read or clear them. Settings → Pages → Apps
clears them.

**Devices**: the connected Bluetooth devices' batteries. Off until its
switch in Settings → Pages → Tabs is on; then its tab (headphones) shows only while
a device is connected, and goes with the last one (the island moves to the
next page if it was open). "Devices" heads the page, and at the right end of
that line a round blue Bluetooth button opens GNOME's Bluetooth settings; the
page is 32 px taller for the line, so the cards keep their room. With Settings
→ Pages → Devices → Layout on "Side by side" (default "A row each"), the
devices stand side by side instead: each one's icon in a 44 px ring as long as
its battery's level, green above 20% and red from there down (the bare track
for a device that reports none), its name under it, then the percentage, or
"No info"; up to five share the page's width, more scroll sideways. Otherwise
a card per device, every card alike, in the order
they connected: the device's icon (Isle's own for headphones, a speaker, a
mouse, a keyboard, a controller…; Bluetooth's for a kind it has none for) in
white on a 32 px grey tile, 10 px from the card's edge (8 px corners within the
card's 12); its name, and under it a green dot and "Connected" ("Low battery"
and the dot in red at 20% or less); then its battery: a small battery (30 × 14)
with its percentage inside ("72", tabular figures), filled from the left to the
level in white, red at 20% or less, the number dark over the fill and white past
it, right-aligned so the batteries line up (#135). A
device that reports no battery says "No battery info" there instead. The
battery and the level keep their width and the name gives way ("…"), so
nothing overlaps. Only how the cards sit changes with how many there are,
always from the page's top, 52 px tall and 8 px apart: up to three, a row each
across the page; from four, two side by side, an odd last card across both (so
no cell is left empty). Three rows to the page take 42 px each, a touch denser
(a 28 px tile); more scroll with the wheel or touchpad, with no scrollbar. The cards change
only as `isled`'s state does (BlueZ says when a level moves; a new level only
moves that card's fill and number): nothing is asked, polled or timed for the
page, open or not.

**Usage** (only with an AI plan found): how much of each plan's limits is used (Claude, ChatGPT, Grok,
Antigravity when turned on, OpenCode Go and Qwen Code's plans), in the order of Settings → AI Usage → Order (Isle's
own: Claude, ChatGPT, Grok, Antigravity, OpenCode, Qwen Code). OpenCode shows Go's 5-hour, weekly and monthly
limits, read with `opencode` or Go's usage API and its key; Qwen Code shows a Token Plan's or Coding Plan's
5-hour, weekly and monthly quota, read with the Bailian CLI (`bl`) when Qwen Code's settings point at one. Both
are read every 5 minutes at most, every 15 after a failure. Without `bl`, or signed out of it, Qwen Code's card
says how to sign in: with `bl auth login --oauth`, the sign-in `bl` renews by itself (one made with `--console`
runs out after a day). Antigravity (off by default) is a card for each of its pools agy lists for the plan: Gemini,
Claude and GPT, and Argon, named so, with "Antigravity" as the plan and its logo; agy says what is left, the
card what is used, as on every card. It is read with `agy --print /usage` only when the page opens, at most
every 30 minutes. Turned on but not readable now (signed out, agy not installed, the assistant off), its card
stays and says why, and its numbers come back by themselves; Settings → AI Usage keeps listing a plan that was
turned on while it is signed out, saying so. With every plan on the page it is one plan, "Antigravity", with a limit for each pool: the
one of the pool's windows most used, named with it ("Gemini 5h", "Claude/GPT wk"). Settings → AI Usage → Layout
says how more than one plan shows; one plan always shows as the first:

- **One at a time** (the default): the plan's logo, name and plan, when it was read, then up to three
  limits, each its name, when it resets, its share and a bar; a scroll or a dot at the right goes to the
  next plan.
- **All, in rows**: a line per plan, its logo and name in 104 px, then its limits side by side, sharing the
  rest of the line equally (one limit takes it whole).
- **All, side by side**: a column per plan, all as wide, its logo, name and plan, then its limits below.

With every plan on the page a limit is 12 px type over its bar. When it resets shows (the time alone,
"2h 15m" or "Sat 09:30") where there is room: before the share, with two limits to a row or three columns at most; under
the bar in a row with two plans or on a Large island. Settings → AI Usage → When a limit resets: the time left (default), the time
of day (with its day past 20 hours), or both, which one plan alone has room for. A plan's bars keep its colour and turn red from the second warning's share, as its number does.
Nothing scrolls, and scrolling over the page does nothing.

**System** (only with its switch on, in Settings → Pages): four cards side by side, as wide as each other, one each
for CPU, memory, GPU and network, each with its own switch there (the cards left share the width). A card has its
name, its figure large (16 px bold, 18 on Large), a quieter line under it, and its last minute as a small graph:

| Card | Figure | Under it | Graph on Black |
|---|---|---|---|
| CPU | use across all processors, "12%" | "8 cores · 46 °C" (the temperature where a sensor tells it; the line amber from 80 °C, red from 95 °C) | blue |
| Memory | share used, "7%" | "2.3 of 31.7 GB" | green |
| GPU | use, "34%" | — | purple |
| Network | download, "↓ 1.2 MB/s" | upload, "↑ 84 KB/s" | orange, the upload a dimmer line over it |

A graph is a line with the area under it faintly filled, the newest sample at the right edge, each sample placed by
when it was taken (so another interval keeps the minute); with under two samples, a flat line along the bottom. The
network's two lines share one scale: the busiest sample of the minute either way, never less than 64 KiB/s, so
background chatter stays flat. On the glass looks every graph is white and the cards are the glass cards of the other
pages. One repaint per sample, none for a sample that draws the same. Settings → Pages → System Monitor → Graphs
(`system-network-graph`, on by default) turns them off: figures alone, no samples kept. A card with no reading (a GPU
no source reads: "Not supported"; else "Not available") shows "—" and is dimmed. The cards fill the page: nothing is written under them. They are read from
`/proc/stat`, `/proc/meminfo`, `/proc/net/dev`, the processor's hwmon or thermal
sensor, and the GPU's own counters: AMD's `gpu_busy_percent`, Intel's sleep counter (rc6) or else its frequency (an
estimate), or `nvidia-smi` where NVIDIA's driver is loaded. Every 1 to 10 seconds (Settings → Pages → System
Monitor), only while the page is open (or Home shows its System card), the first reading once the page has slid in;
closed, nothing is read, and a reopened card keeps its last value until the new one; the graphs keep their lines too
when the page was away less than a minute, and otherwise start empty before the page shows. With every
card off, the page says so.

On Windows the page has the disk too, in two rows: CPU, GPU and memory over the disk (a bar, as how full it is hardly
moves in a minute) and the network, twice as wide. A card has its icon and name with the quieter words at their right
(the processor's temperature, the graphics card's name, "7.4 of 15.9 GB", the upload), its figure under them (20 px
bold) and its graph beside it. Without a graphics card the others share the row. Its switches and its interval
(2 s) are not in Settings.

## 6. Alerts

One at a time. *Instant* alerts replace whatever is showing; the rest queue
(the same one updated replaces itself in place) and wait while the island is
open or hidden by a fullscreen window. Volume, brightness and Caps Lock are
dropped instead of waiting, since they are stale by then. More than three
notifications waiting come as one ("6 new notifications", shown as long as
one notification); a notification only counts as seen once it was on screen with someone at the computer.
Reminders and critical notifications are *sticky*: their time only runs while
someone is at the computer; any notification waits for them so too, as GNOME's
banner does. Right-clicking an alert puts it away without opening it.

| Alert | Badge | Title / subtitle | Right | Time |
|---|---|---|---|---|
| Charging | green bolt | Charging / Charger connected | 76% | 2.6 s |
| Unplugged | battery | On Battery / Charger disconnected | 76% | 2.6 s |
| Low battery (20, 10, 5%) | red battery | Low Battery / Plug in your charger soon | 10% | 8 s |
| Fully charged | green bolt | Fully Charged | 100% | 2.6 s |
| Earbuds connected | ring + device icon | AirBuds Pro / Connected | 70% | 2.6 s |
| A Bluetooth device's battery low (20, 10, 5%) | red device icon | AirBuds Pro / Low battery | 10% | 8 s |
| Connection lost | Wi-Fi offline icon | Offline / The network connection was lost | – | 2.6 s; taken back once online again |
| Volume, brightness (instant) | icon | Volume / device | level bar + %, gliding to each new level; pressing on at 0% or 100% stretches the island like a rubber band | 1.5 s |
| Caps Lock (instant) | ⇪ | Caps Lock on / off | – | 1.5 s |
| New song (Settings: New songs; only a song that changed, not one still playing as the screen unlocks or the island is built anew for Text Size or a display; at least 300 px wide; it waits up to 400 ms for the new song's own cover, and a cover later still fades into it over 160 ms, never the last song's) | cover | title / artist | – | 2.6 s |
| Timer phase ends (+ chime) | timer | Focus session done… | Start break | 8 s |
| Screen recording started | red record icon | Recording screen | Stop | 2.6 s |
| Notification (GNOME's sound) | app icon, large | title / first line (only who it is from while the screen is shared) | its first button ("Mark as read") | 4 s (Settings → Alerts → Show for: 4–8 s); passing (a screenshot taken) 2.5 s; critical 20 s, instant and sticky |
| Reminder (+ chime) | bell | the reminder | – | 8 s, sticky |
| Assistant done in the background (resting the pointer holds it; it opens no page) | mic | the answer / Isle Assistant (· Click to read more, when cut) | – | as long as it takes to read, at most 8 s |
| Isle's service stopped | warning | Isle's service isn't running | Restart | 8 s |
| A phone asks to connect (sharing) | phone | Allow iPhone · Safari — code 4821? (on two lines if long) / its address · the same code on the phone? | Deny, Allow (for that phone) | sticky, instant; goes once answered (here or on the Phone tab) or after 2 min |
| Files from a phone (opens the Shelf's Files) | phone, green | IMG_3307.jpg / From your phone · on the Shelf; "3 files from your phone" for more while it shows | – | 4 s |
| Sharing stopped as the network changed | phone | Phone sharing stopped / This computer's network changed | – | 4 s |
| A Shelf file saved (↓) | ↓, green | Saved to Downloads / its name in Downloads | Show | 4 s |
| Saving it failed | warning, red | Couldn't save to Downloads / why | – | 4 s |
| Newer Isle (once per version) | update | Isle 0.x is out | How | 8 s |
| AI plan nearly used up | the plan's logo in its colour (Claude coral, ChatGPT green; red when nearly gone) | Claude / Weekly limit · resets Sat 09:30 | 86% | 8 s |
| Event about to start (Settings: 0–60 min before, 5 by default; 0 for the alert at the start only), and again as it starts | video camera when it has a meeting link, else calendar | Weekly sync in 5 min (at the start: Weekly sync now) / 17:30 – 18:00 · Google Meet | Join (blue), with a Meet, Zoom, Teams or Webex link | sticky |
| Claude Code needs the user (off by default) | Claude's logo | Claude needs your OK / project · Allow Bash? (or "is waiting for you") | Show (its window) | sticky |
| Claude Code or Codex is done (off by default) | its logo | Codex is done / project · the gist of its last message | Show | 8 s |
| An AI's alerts could not be turned on | its logo | Couldn't turn on Codex alerts / why | – | 8 s |

Badges are grey unless the colour says something (green charging, red low
battery or failure, the plan's own colour, blue for an event); nothing amber.
Join is the one blue button, marking the action to take. Buttons on alerts,
notifications and the assistant are translucent grey pills with white text,
lighter under the pointer.

While the event alert is on, GNOME's own calendar reminder (Evolution's
`org.gnome.Evolution-alarm-notify`, which opens a window of its own when
clicked) of an event Isle alerts of is taken away as it comes: one reminder
per event, Isle's. It is matched by its calendar, event and occurrence ids,
for an event with a time from 15 minutes gone to 30 minutes before Isle's own
alert, the reminder before and the one at the start each on its own.
A reminder that came in the moment between Isle's alarm and its alert
showing goes as the alert shows. Reminders Isle doesn't give stay GNOME's: an all-day event, a task, one an
hour or a day ahead, a calendar GNOME doesn't show, and any while Do Not
Disturb is on (Isle alerts of nothing then).

When a window is fullscreen the island hides, alerts wait (see above) and
GNOME's own volume pop-up is used; on every display, only when each display
has one. Charging, network, Bluetooth, a
Bluetooth device's battery and Caps Lock alerts each have their own switch,
and wait out Do Not Disturb, except a low battery, the laptop's or a
device's. The volume and the island's own display's brightness show in the
island wherever the pointer is; GNOME's own pop-up shows on the other displays
only, never on the island's (#51, #66); with the island on every display, its
own shows on each. GNOME says nothing as its own volume slider, Sound settings, another app or a headset's buttons
change the volume; the island shows the level then too, as for the brightness, but not as another output is taken
into use. With Settings → Alerts → Volume in the island only (#87; off by
default), the volume shows in the island and on no other display. With
Settings → Pages → Music → Album covers off (#140; on by default), a music note
stands wherever a song's cover would be.

**Low batteries.** The laptop's battery warns at 20, 10 and 5%, once per
level until it is plugged in. A Bluetooth device's warns at the same levels,
each device on its own, once per level on the way down; a level warns again
once the device has charged back more than 5 points above it, so a reading
that wavers round a level (20, 21, 20%) warns once. Several levels passed at
once warn for the lowest. A device's first reading after it connects is no
way down; one that goes and comes back starts afresh. `isled` decides, from
the levels BlueZ already sends: nothing more is watched or asked.

**Events.** The alerts come from the same calendars as the Calendar page
(GNOME Shell's, which reads Evolution Data Server), opened or not: Isle asks
for this month and tomorrow, and plans one alarm for the next event with a time
(all-day ones never alert), the set minutes before it (none with 0), then one at
its start: "Weekly sync now". The one at the start replaces the one before when
that is still on screen or waiting, and is left out when the one before came
less than 30 seconds before the start (it already said "now"). Under Do Not
Disturb neither comes. The alert shows at once; its meeting link is read from
the event itself, through Evolution Data Server, on this computer (Google's
conference data first, then the URL, location and description), and Join is
added when it comes while the alert is still on screen or waiting. An alarm the
computer slept through is dropped once the event has started (the one at the
start a minute after it). Between alarms the wait sleeps (naps of at most 30
seconds, so a computer waking from sleep is caught); nothing polls.

**AI agents.** Claude Code, Codex and OpenCode 1 (GNOME) are connected as soon as Isle finds
them (installed later too), once announced by an alert; Settings → AI Agents
turns each off. Connecting adds Isle's hooks to the agent's own
settings: `PermissionRequest` (timeout 600 s), `Notification` and `Stop` in
Claude Code's `~/.claude/settings.json` (or `$CLAUDE_CONFIG_DIR`, as
isled's service sees it), and in each `~/.claude-<name>` Claude Code was
run with, a file they share only once; `PermissionRequest` and `Stop` in Codex's
`~/.codex/hooks.json` (an older Codex: `notify` in its `config.toml`); for OpenCode, a plugin of Isle's own,
`~/.config/opencode/plugins/isle.js`, with the same alerts, cards, questions and sessions and no Always. The
user's own hooks, keys, comments and order are kept; turning the switch
off, or uninstalling, takes out Isle's entries only. Codex permission cards, under Codex's switch (on by default,
#151): off, what Codex asks goes straight back to it, one waiting too, and it asks or approves by itself; its alert
when it is done stays. **Live sessions** (on by default) adds quiet hooks for each step to the agents already connected, only those the
agent's version knows; Codex runs none of them until looked over in `/hooks`, which an alert says once. Off, they are
taken out and every session is forgotten. When the hooks can't
be added (the agent's settings file has a mistake, or can't be written),
the switch stays as it was set: its row in Settings and one alert say why,
and Isle connects by itself once the file changes.

A question, a plan or a permission has a card (GNOME; 480 px, 540 px with something to read) in the alert's place, its light
round it: the agent's logo, the session's title, its project and account, and on the right
"1 of 2", "Edits will still ask" or "+2 −1"; under them "Has a plan", "Wants to edit store.rs" or "Wants to write store.rs". Nothing on it takes a press in its first half second, and what does not fit scrolls (300 px).
A question ("Pick any" when it takes several answers): its text, a numbered row for each choice (click, or its digit), what the choice looks like beside them when the
agent gives a preview, a field for other words, and **Next** or **Send**; one question with one answer and no preview is sent by the
press itself. A plan: its text, headings and lists told apart, **Ask for changes** (a field, then **Send**) and **Approve**. An
edit: its path (from the project's folder), its lines numbered, those that go red with −, those that come green with +, then **Deny**, **Always** and **Allow**. Under it what Always would keep: for one command or how it starts, in words ("Always allows commands that start with `rm`, in this project"), else as the agent words it ("Always keeps: ‹rule›"), as it must never sound like less. Approve, Always
and Allow are off until the end has been on screen ("Read to the end to approve"). On the left, **In terminal** (**In Claude**, **In Codex** for one in its app) goes there, or **Later**
puts the card away; what it asks then still waits, in the terminal and on the Agents page, with what was picked and typed kept, and the
first answer counts. With Do Not Disturb, or the agent's window in front, no card comes. Codex (and Grok) waits for the island before it asks in its
terminal: its card always has **In terminal**, and put away in any way, or with no card, what it asks goes there at once. Codex's own server takes the answer to a question still: the Agents page can bring it back while its terminal asks; not taken, an alert says
so ("Codex did not take your answer") and it can be answered again from there, with what was picked and typed kept. Opening the island only
puts it behind, and **Answer** on the Agents page brings it back.
Pressed beside its buttons, a plan's or a permission's card takes the keyboard: then **A** allows or approves, **D** denies and Esc is Later, each shown on its button only meanwhile, never while a field is written in; Always has no letter.
Tab and the arrows go round the card's buttons; what is typed scrolls past 110 px; and while the card has the keyboard, every other alert waits
behind it (volume and the like are let pass), so that no key meant for it answers another or reaches a window. Several questions come in the order they were asked, none over another, and one's answer lets go of no other. Settings → AI Agents → Questions and plans (on by default) turns
questions and plans off.

A form a connector (an MCP server) has Claude Code show has a card too: the connector's name on the right, what it asks, then its
fields one after another, "1 of 3": choices, yes or no, words or a number, with what it takes said under it ("A whole number, 1 to 30",
"optional"). **Decline** on the left, **Back** past the first, **Next** or **Send** off until the answer fits; one choice alone that must
be made is sent by the press itself. Claude shows its own dialog only once the card lets go. A form with a rule Isle does not check, or a page to open, never
comes to the island.

What Claude Desktop asks by itself, to use its browser or the computer, comes 1.5 s later as an alert: "Claude wants to click in the browser",
the session's title and **Open Claude**, where it is answered; it goes once it is. None with Do Not Disturb, its window in front, or a notification
of the app's own about it. Beside a session of the app, the Agents page has **New**, **Last** and, when another session of that account waits,
**Waiting**: what the app's own launcher offers, and none of them without it. Sessions open before Isle are on the page too.

The card of a command, or of an edit that can't be shown whole, has the bot (46 px)
with an amber "!" badge, "‹project› needs permission", the session's title and the agent's name,
the whole command or file in a box, what Always would keep, and **Deny**, **Later**, **Always** (Claude Code and OpenCode) and
**Allow**, the last a white pill. Answered, the badge turns into a green tick
and the bot hops ("Allowed", "Always allowed here"), or a red cross and a
shake ("Denied"), and the card goes 0.85 s later. Hovering it never opens
the island. Put away, with the agent's window in front (then or
later), during Do Not Disturb, or with the island hidden, it waits in the agent's
own terminal and on the Agents page; answered there first, it goes. A finished
agent's alert has the bot with a green tick, the first sentence of what it
said, and Open terminal, Open Claude or Open Codex (with a way there known), Reply (with the field below) and OK.

**Writing to an agent.** Settings → AI Agents → Write to them (on by default, with Live sessions). Under the session on the Agents page, a field,
"Message Claude Code"; the page is 40 px taller for it. A click or Reply gives it the keyboard, Enter sends and Esc leaves it. What is
being written belongs to its session: another picked, or one that needs the user, never gets it, and it goes with its session: one that ends while its field has the keyboard stays ("This session is over") until
the field is left. A session at rest stays on the page, to be written to, while its agent is open. For 6 s
beside it: "Sent", "Sent, for when its turn ends", "It reads it once you write in its terminal", or why it was not taken, with the
words kept. At most 4000 characters.

### Voice assistant

Super+I opens a pill below the top bar (280 px wide while it listens, 600 px,
the open island's least width, once there is more to show): the bot on the left (36 px), the text beside
it, one round 32 px button at the end. The bot takes the shape (round: circle,
pebble, squircle, capsule, cloud, hexagon, drop, ghost; or an object: cat, bunny, bull, star, shield, rocket,
speech bubble, light bulb, brain, book, mug, magnifier, controller, witch hat, paint brush, sprout, watering
can, each an outline of 128 points drawn and lit as the round ones, its eyes placed on its largest part and
small enough to stay on it wherever it looks, one shape morphing to the next) and colour (one of Isle's eleven,
one of your own, or Natural: an object's own colours, its face's all over and its other parts painted over
that within the outline, fading in once it has its shape; a round shape is Cloud) chosen
in Settings → Assistant → Look, shaded with a soft highlight, a darker rim
and a glint. Its eyes have lids: they follow the pointer on a spring, glance
about and blink; they perk up and bounce with the voice, read along as you
type and as the answer shows, look up while it thinks, narrow while a
command runs, smile at an answer and droop on an error; it nods at Run and
shakes at Deny. Light rises from the panel's edge, brightest along the
bottom and gone by the top of the sides, in the bot's glow colours (or the
classic violet, blue and cyan), two highlights travelling round the rim; it
follows the voice, each key typed, and breathes while it works. No blobs of
colour.

| State | Text | End button |
|---|---|---|
| Listening | "How can I help?" (a follow-up: what it asked) | keyboard (type instead) |
| Typing | a pill field, Send inside it (dim until there is text or an image) | – |
| Working | what was heard, the step now, done steps ticked below | Stop (a white square) |
| Answer | what was heard, the answer | keyboard (follow up) |
| Error | what went wrong, what to do, and Sign in or Set up when that fixes it | keyboard |

After 8 s on one step, "Still working · 0:12" shows under it. While the AI
writes its answer, the answer shows as it comes (opencode and Antigravity give
it once written), and the island grows with it without bouncing past each
line. One answer does at most 20 things; asked for more, it says how many
it did.

**The AIs.** Claude Code, Codex, Grok, opencode, Pi or Antigravity, whichever is
picked in Settings → Assistant (Automatic: the first signed in, in that
order), each with the user's own sign-in and kept to answering. opencode
answers by default with the model the user's own opencode uses (its config's
`model`, else the one used last). Settings names the OpenCode plan by the
sign-ins (Free models, OpenCode Zen, OpenCode Go: Go Plus and Go Teams have
Go's models and differ in limits only, which no API tells) and offers: up to
8 models used last in opencode ("Recent · …"), OpenCode's free ones ("Free ·
…", no sign-in needed), Zen's with a Zen key and Go's with a Go sign-in, as
`opencode.ai/zen/go/v1/models` lists them now ("Go · …"). Only models
`opencode models` lists are offered. No usage page. Pi answers with the
providers signed in to in Pi (`/login`) or an API key, by default with the
model the user's Pi uses (its settings' default), or one picked in Settings
from those `pi --list-models` lists; signed in to ChatGPT, only the models
Codex lists for that account. It runs with no tools, extensions, skills,
prompt templates or context files, and its sessions are kept apart from the
user's. No web search, no usage page.

**The command card.** A command the AI wants run shows in the pill as a
small terminal: its purpose (bold) and a line on it, then `$ command` in
monospace with the program bold and `sudo` amber, then, left, the one thing
to know (Removes files or apps, red; Runs a script from the web, amber;
Needs your password, amber) and, right, Deny `esc` and Run `↩`. Running:
"Running · 1:12", the last two lines it printed, a light sweep under them,
and Stop (for a package manager, pressed once it says "May leave it half
installed" and turns into Stop anyway for 4 s). Ended, the card is one
line: the command and ✓ with how long, ✕ with the exit code, Denied or
Stopped. With the island closed, a waiting card comes as an alert with Deny
and Run.

**The conversation.** Scrolling up on the pill, or a click on the line above
the field, grows it (up to 420 px) into the conversation: "Conversation"
with + and a chevron to close; a time between messages more than 5 minutes
apart; your messages as right-aligned bubbles; answers on the left after a
small bot; commands that ran as one-line terminals with how they went. The
field stays at the bottom, with the mic in it until there are words, then
Send. Ctrl+V in the field pastes a PNG from the clipboard as an attachment
(up to four, above the field, each with × to remove); a request can be
images alone or images with text. A sent bubble shows the thumbnails above
its text, as soon as it is sent; isled keeps a small thumbnail of each
(192×144 px at most), which is what the conversation draws. Images are sent
to Claude Code, Codex and opencode, each scaled to 2576 px on its longest
side and under 3.75 MB at most (a picture bigger than the AI reads, or than
its upload limit, is answered rather than refused). A paste the field can't
take says why under it, at once, and how to fix it: with Grok, Pi or
Antigravity picked, "<AI> can’t read pictures. Ask in words, or pick Claude
Code, Codex or opencode in Settings → Assistant."; a fifth picture, "Up to 4
pictures go with one request. Remove one to add another."; one over 16 MB,
"That picture is over 16 MB. Copy a smaller one, or a part of it." With
Auto picked and the AI found reading none, the request ends at once with
that line, before anything is sent. Text can be selected and is copied as the selection settles;
a click on a command copies it. Only the newest messages are laid out, older
ones as the list is scrolled up to them, and a message of more than 8,000
characters shows cut; closing the assistant lets its rows go (the
conversation itself is isled's). + shows "Started a new chat · Undo" for 5 s.

Closed while it works, the request and its command carry on: the bot shows
in the closed island and the answer comes as an alert. Resting the pointer on
it shows the work without taking the keyboard, and it goes back when the
pointer leaves; a click keeps it open, Esc putting it back.

### Notifications and Do Not Disturb

The island replaces GNOME's banners and its calendar drop-down while the
extension runs, so nothing shows twice (hovering opens Notifications; Super+V
opens the island's Calendar page instead of the drop-down). It stays on through the lock screen, showing nothing
there but the volume's and the brightness's level (#150: the island's own alert in a black pill, 6 px from the top
of the main display, whatever the theme, as glass would show the windows behind the lock), so notifications that came while it was locked wait for the island and arrive in its list, not as GNOME's
own banners at unlocking (#106). Rules
match GNOME's: low-urgency and already-seen notifications never pop up, and
apps whose banners are turned off in Settings stay quiet. Do Not Disturb is
GNOME's own setting, so it stays in sync with Quick Settings; while it is on,
only critical notifications pop up, and a line under the heading says so. Clicking a notification alert opens it;
hovering opens the Notifications page.

## 7. Data and reliability

- Reminders, shelf, clipboard history (images in `clips/`) and timer settings
  live in `~/.local/share/isle/*.json`,
  written atomically and flushed to disk (file and folder), so they survive
  reboots and power cuts. A corrupt file is set aside, never lost silently.
- Lyrics and cover art are cached in `~/.cache/isle`.
- `isled` restarts on failure (systemd); the extension reconnects on its own.

## 8. Performance budget

- Idle, nothing playing: one wake-up per minute (the clock, GNOME's own WallClock, which also catches
  waking from suspend and time-zone changes; each second while GNOME's "seconds" is on, as GNOME's own clock). No polling.
- `isled` sleeps until its next real deadline (a timer phase, a reminder, midnight) and re-checks the
  clock on waking from suspend; AI usage asks nothing while it is off, nor Claude while the screen is
  locked.
- Speech recognition runs only while a request is heard. The assistant's AI starts as the assistant
  opens and quits 3 minutes after the last request; both run at a lower priority, in a process group
  of their own that is killed whole; transcribing uses at most half the cores. A command the user ran
  is followed by reading its log 2.5 times a second, only while it runs. An agent's hook waiting for
  an answer sleeps on D-Bus. The files tray's helper quits 20 seconds after the tray closes.
- The bot in the closed island is drawn once and moves only while the assistant works.
- Animations run on the display's frame clock only while a spring moves.
- Home asks for nothing while closed: its cards listen and read only while it shows. Then the music card's seekbar
  moves 4×/s and `isled` reads the player's position as for the Music page; the timer card's ring once a second
  while it runs; the System card shows the System page's own samples (every 2 s, sampled only while Home or that page
  shows); Apps' totals are asked once as Home shows, as the Apps page asks. Nothing else moves: open and idle, no
  frame is drawn.
- The open island ticks only the visible page (scrubber 4×/s, timer 1×/s; the scrubber's wave, when on, with
  each of cava's frames, only while a song plays there); the closed island's timer
  ring moves every 5 s, only while on screen, and nothing there ticks each second, except the clock and a timer's time left while it shows
  while GNOME's own "seconds" is on: GNOME's WallClock then calls each second anyway, and only the
  clock's text changes (one width, no new measure).
- MPRIS reports no progress, so `isled` reads the player's position only while the open island shows
  the music (player or lyrics): at once, then once a second while it plays (after 0.35 or 0.5 s to
  confirm a read that fell behind or to measure a new speed, 10 s after a read failed). Closed, it
  sets no timer at all, and it stops if GNOME Shell leaves the bus with the page open. Each read runs
  on its own, so a player that hangs holds up no other.
- Calls are found from the shell's own audio events, never polled. The
  call's length ticks once a second only while it is on screen; the call
  preview reuses the window's picture and exists only while the Call page
  is open. Isle never opens the camera or the microphone itself.
- `isled` sleeps until a D-Bus signal arrives. The camera is watched with
  inotify, so the kernel reports opens and closes; nothing is polled.
- Sharing with a phone runs its web server only while sharing: off, nothing listens and nothing wakes.
  While on, it sleeps until a phone asks something, an ask runs out or the idle stop is due; a page
  waits on one held request at a time and asks nothing while hidden. Files stream to and from disk in
  64 KiB pieces, never whole in memory.
- Moving parts that loop (music bars, the recording dot) run only while on
  screen; the music bars also rest after a minute without input.
