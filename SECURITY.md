# Security policy

## Supported versions

Security fixes go into the latest release. Please update to it before
reporting.

| Version | Supported |
|---|---|
| 1.9.x | Yes |
| 1.8.x and older | No |

## Reporting a vulnerability

Please do not report security problems in public issues.

Report them privately instead, through **Security → Report a vulnerability**
on this repository, or by contacting the maintainer,
[@zickrian](https://github.com/zickrian), through the contact details on that
GitHub profile.

Include what you found, how to reproduce it, and what an attacker could do
with it. You will get a reply within 7 days. Once a fix is released, you are
credited in the changelog unless you would rather not be.

## Verifying a release

Each release's tarball, `.deb` and `.rpm` are built by GitHub Actions from
the tagged source and carry a build provenance attestation. With the
[GitHub CLI](https://cli.github.com):

```sh
gh attestation verify isle-<version>-x86_64-linux.tar.gz --repo zickrian/isle
```

`get.sh` also checks each download against the release's `.sha256`, and the
AUR package `isle-bin` checks the same tarball against the SHA-256 in its
`PKGBUILD`.

## What leaves your computer

Isle runs as your user, with no server of its own and no telemetry. It
connects to the network only for these:

| What | Where to | What is sent |
|---|---|---|
| Synced lyrics | [LRCLIB](https://lrclib.net) (`lrclib.net/api`) | The playing song's title, artist, album and length, once per song (then cached) |
| Synced lyrics, only with Settings → Pages → Music → Lyrics from NetEase too (off by default) | NetEase Cloud Music (`music.163.com/api`, its public web API) | The playing song's title and artist, and then the id NetEase gives the song, once per song LRCLIB has no lyrics for (then cached) |
| Cover art | The address the music player gives for the song's cover | A plain download of that picture, once per song (then cached) |
| Claude plan usage | `api.anthropic.com/api/oauth/usage` | Claude Code's own sign-in token, read from Claude Code's credentials; Isle never signs in or refreshes it. With Claude Code signed in to other accounts in folders of their own (`~/.claude-<name>`), each one's token asks for its own limits. Off when AI usage, or Claude in it, is turned off |
| ChatGPT plan usage | `chatgpt.com/backend-api/wham/usage` | Codex's own sign-in token and account id, read from Codex's `auth.json`; Isle never signs in or refreshes it. Off when AI usage, or ChatGPT in it, is turned off |
| Antigravity plan usage, only with Settings → AI Usage → Antigravity (off by default) | Google, by the official `agy` itself (`agy --print /usage`), run in Isle's own home for agy with your agy sign-in | Whatever agy sends to read its own quota; Isle reads only its answer and never your token. Asked only when the Usage page opens, at most every 30 minutes |
| Grok plan usage | Grok's own billing (`cli-chat-proxy.grok.com/v1`, or the address set in Grok's own config; https only) | Grok's own sign-in token and user id, read from Grok's sign-in; Isle never signs in or refreshes it. Off when AI usage, or Grok in it, is turned off |
| OpenCode Go plan usage | OpenCode, by the official `opencode` itself (`opencode api experimental.usage.limits`, run without your project's config), or `opencode.ai/inference/go/v1/usage` with the Go API key opencode keeps | Whatever opencode sends to read its own limits; with the Go key, that key alone. Isle never signs in or refreshes it. Every 5 minutes at most while AI usage and OpenCode in it are on |
| Qwen Code plan usage | Alibaba Cloud Model Studio, by the official Bailian CLI (`bl usage token-plan` or `bl usage coding-plan`), only when Qwen Code is set up for a Token Plan or Coding Plan | Whatever `bl` sends with its own sign-in to read the plan's quota; Isle reads only its answer and never the sign-in. Every 5 minutes at most while AI usage and Qwen Code in it are on |
| Voice assistant | The AI command-line app you picked (Claude Code, Codex, Antigravity, Grok, opencode or Pi), which sends it to its own service under your plan (opencode and Pi: to the provider of the model picked, under your own key or subscription) | The text of your request (speech is turned into text on this computer), any PNG images you paste into it (Claude Code, Codex and opencode only), the context it needs (time, open apps and windows, reminders and events, which Linux and package managers this is), the output of the checks and commands it runs for you (with keys, tokens and passwords blanked), the conversation so far and, only if you allow it, the selected text or your notifications |
| Web search by the assistant | Whatever the AI's own web search and page reading reach; opencode searches with [Exa](https://exa.ai) (`mcp.exa.ai`), as opencode does for its own models, and reads no pages itself | Search words and page addresses the AI chooses for your request |
| Package checks by the assistant | Your package managers' own servers (npm's registry, Snap and Flatpak stores, dnf's mirrors) | Package names it looks up, when a check like `npm view codex` or `snap find vlc` asks them |
| Song check | `open.spotify.com/oembed` | A Spotify link the AI suggested, to check it exists before playing it |
| OpenCode Go's models | `opencode.ai/zen/go/v1/models` (OpenCode's public model list) | A plain request, no key, only with an OpenCode Go sign-in, when Settings or the assistant looks at opencode's models (at most every 6 hours) |
| New versions | `api.github.com` (Isle's newest releases, to find the newest for Linux) | A plain request, at most once a day; off when New versions is turned off in Settings |
| Speech model | `huggingface.co` (the official whisper.cpp and Silero files) | A plain download, only when you run `isle-setup-voice` (or press Set up); each file's SHA-256 is checked |
| Shelf files you share with your phone | Your phone, over the local network, only while sharing (see below) | The names, sizes and contents of the Shelf's files, to a phone you allowed; nothing goes through the internet |
| Events you add to an account's calendar | That account's server (Google, or another in Online Accounts), through Evolution Data Server, as any calendar app sends it | The event's title, day and time, once, when you add it to that calendar (picked with the chip in the add field). Just before, isled opens a connection to that server and closes it, sending nothing, to see it is in reach; behind a proxy it skips that |
| Tasks of your accounts, only with Settings → Pages → Reminders → Tasks from your accounts (off by default) | That account's server (Google, Nextcloud, or another in Online Accounts), through Evolution Data Server, as any task app sends it | What you change: a new task's title and day, a new title, done or deleted. Reading is Evolution Data Server's own sync, asked for at most once a minute as the Reminders page opens. Isle never sees the account's password or token. Before adding, isled opens a connection to that server and closes it, as for events |
| Super Productivity, only with Settings → Pages → Reminders → Super Productivity (off by default) | Its local REST API, `127.0.0.1:3876` on this computer; nothing goes through the network | Its access token, with each request, and what you change. isled reads the token from your keyring, where Settings put it, and keeps it in memory only: it is in no file, log or argument of Isle's, nor on its D-Bus. Before each request isled checks with the kernel that the program listening there is yours, not another user's; it follows no redirect and uses no proxy |

When ChatGPT can't be asked (offline, signed out), its limits are read from
Codex's own logs on this computer, with no network at all.

## What stays on your computer

- The clipboard history, shelf, reminders, calendar events kept in Isle (with
  Isle picked, with no account, or waiting for their calendar's server to be
  in reach), timer settings and the assistant's conversation, in `~/.local/share/isle`
  (readable by you only). The conversation is deleted, with the AI's own
  copy of it, at midnight at the latest (or after 30 minutes or 2 hours
  quiet, as set in Settings), on **+**, and on **Clear the conversation
  now**; pasted images, as sent (scaled down to 2576 px at most) and with a
  small thumbnail, live in `~/.local/share/isle/chat-images` (readable by you
  only) until no conversation refers to them, and are deleted with it. opencode keeps Isle's copy in `~/.local/share/isle/opencode`, apart
  from your own opencode's, and its models list in `~/.cache/isle/opencode`;
  Pi keeps Isle's in `~/.local/share/isle/pi/sessions`, apart from your own.
- Logs of the commands the assistant ran for you, in
  `~/.cache/isle/runs` (readable by you only), deleted once Isle has
  followed each to its end.
- Caches of covers and lyrics, in `~/.cache/isle`.
- What your login shell sets for your AI tools: once at start, isled runs
  your shell as a login shell to read its environment, and keeps only
  `PATH` and the variables those tools read (`CLAUDE_CONFIG_DIR`,
  `CODEX_HOME`, `ANTHROPIC_*`, `CLAUDE_CODE_*`, `OPENAI_*`, `AWS_*`, proxy
  and certificate settings, where Node managers live). They stay in
  isled's memory and go only to the AI tools it starts.
- Your voice: speech is recognised by whisper.cpp (isle-whisper) on this computer, and
  the recording is never stored or sent.
- The call preview: GNOME Shell draws it from the call's window as it is on
  screen; nothing is recorded, and it hides while you share your screen.
- Meeting links: read from the event in your desktop calendars (Evolution
  Data Server) on this computer, and opened in your browser only when you
  click Join.
- AI agents: for each of Claude Code, Codex and OpenCode it finds (unless turned off
  in Settings), Isle adds its hooks to `~/.claude/settings.json` or
  `~/.codex/hooks.json`, keeping a copy of the file as it was
  (`*.isle-backup`) the first time. Folders of yours named
  `~/.claude-<name>` that Claude Code itself was run with
  (`CLAUDE_CONFIG_DIR`) get the same hooks in their `settings.json`, and
  their name says whose session it is. OpenCode has no hooks: Isle puts a
  plugin of its own in `~/.config/opencode/plugins/isle.js`, which runs
  inside OpenCode, only starts the same command, and hands OpenCode your
  answer for the very request it was asked about. The hook runs `isled --agent-hook`,
  which passes what the agent asks (the project's folder name, the tool and
  its command or file) or its last message to the island over the session
  bus, and for a permission waits for your answer and prints it for the
  agent; nothing is sent anywhere. Only GNOME Shell is told of it, and only
  GNOME Shell can answer it. (A program of yours that is not sandboxed can
  still watch the whole session bus, as it can read your files.) A
  command the island cannot show whole (over more lines, longer than 160
  characters, or with hidden characters) is never asked there: the agent
  asks in its terminal. An edit's lines are passed with it, for you to see
  them first: the hook reads the file they go in (text, up to 1 MiB) to
  number and compare them. **Allow** takes a press only once you have seen
  them to the end; a change too long, or with hidden characters, is asked
  by its file's name alone. While **Questions and plans** is on, Claude
  Code's, Codex's and OpenCode's questions and Claude Code's plans are passed too, whole or not at all, and
  your answer goes back the same way. A plan is approved only by you, once
  read to its end, and approving it never lets edits through unasked.
  While **Live sessions** is on, each step of a
  session is passed too, as a short label: a file's name, a command's
  program or a page's site, never a command's arguments, a file's contents,
  an address or what a tool returned. While a session of Claude Desktop is at work, isled also reads what the app adds to its
  log (`~/.config/Claude/logs/main.log`, and `Claude-<name>`), for the permissions it asks by itself: which session, and what
  kind of thing (a click, a page read). It keeps no other line and writes nothing there. When sessions are turned on it
  also runs `claude agents --json`, for those open already, and reads in each one's environment which app started it and its id
  there, no other variable. When its turn ends, the start of its last
  message is kept with it (400 characters at most, code blocks left out), in memory, until the next prompt. So are the session's title and
  model, as the agent keeps them: the hook looks for them alone in the end of Claude Code's
  transcript or of Codex's `session_index.jsonl`, and OpenCode's plugin says
  them. What Codex asks you is passed with its choices, to show; one that
  asks for a secret is answered in its terminal alone. One you answer on the island once it is back in the terminal
  goes to the server Codex itself keeps on this computer, over its Unix socket: isled checks that it runs as you and is the
  process the question came from, joins that session only while it is open, answers only the very question you saw, and leaves. While **Write to them** is on, what you write
  to a session on the island goes to that session, which sends it to its own service as anything
  typed there. Only GNOME Shell can send one, and only isled's own program can wait for it; isled keeps it in memory until it is read,
  and never logs it. It answers no permission and changes no mode. Codex takes it as an argument of its own command
  (`codex queue`), which for that instant other users of this computer may see among the running programs. isled keeps the sessions in memory
  only, for GNOME Shell alone, and forgets each as it ends. **Always** keeps only the rule the agent suggests
  for that command or folder, shown to you first, never a change of its
  permission mode. A command that asks to run outside the agent's sandbox,
  or (on GNOME) a file reached through a link (other than your home or the
  project's own folder being one), is asked in its terminal alone; Windows shows the path as the agent names it. Turning
  the switch off, or uninstalling Isle, removes Isle's entries and leaves
  the rest of the file as it is.

## Clipboard history

The history keeps text, links, images and files you copy, on this computer
only, and can be turned off in Settings. Copies marked as secrets by password
managers (`x-kde-passwordManagerHint`), and every copy from the apps on the
ignore list (KeePassXC, Bitwarden, 1Password, Secrets, Seahorse, Proton Pass
by default; editable in Settings), are never kept. When the password manager
quits, GNOME puts its last copy back without the mark; to leave that out too,
Isle keeps a salted hash of the secret in memory until the next copy, never
the secret itself. Clearing the history deletes its files.

## Sharing the Shelf with a phone

**Phone** on the Shelf's Files tab opens a small web server in `isled` so a
phone on the same network can save the Shelf's files and send files to it, in
its browser. It is plain HTTP on the local network; this is what keeps it
safe:

- **Off unless you start it.** Nothing listens until you press Phone, and the
  server closes when you press Stop, after 10 minutes without a download, an
  upload, a phone picking files to send or an Allow (a page left open and
  checking for changes does not count, nor anything a phone not yet allowed
  does; a transfer under way does), when the screen locks, when the computer sleeps, when Isle is
  turned off, when GNOME Shell leaves the bus, and when its network changes:
  its address gone from its interface, or the connection active on that
  interface another, even with the same address (another device taking the
  default route, a VPN, or NetworkManager restarting change nothing). A phone whose page closed or went
  quiet for 90 seconds (4 after a goodbye) shows as away on the island, still
  in and still counted, with its × to take it off; back with its cookie from
  the same address, it is in without a new Allow, until sharing stops. An
  address makes one new phone per 2 minutes, and phones that ended are kept
  16 at most.
  A new start has a new token: an old address never works again. Only GNOME Shell can start
  or stop it, read its address, or answer or take off a phone.
- **On the local network only.** It listens on one IPv4 address, the one of
  the network your default route goes through (never `0.0.0.0`, never a
  container, VM or VPN interface), on a random port from 47830 to 47839 (with
  all ten taken, sharing doesn't start), and closes without a word any
  connection from outside that network, and from this computer's own
  addresses: a program here could otherwise use an address it read. The
  island warns when the address is public ("This network looks public"), when
  NetworkManager reports Wi-Fi without a password ("Open Wi-Fi"), and when it
  can't tell ("Only share on a network you trust"), and suggests the phone's
  hotspot.
- **A secret in the address.** The QR code's address carries a fresh random
  token of 128 bits (from the kernel's `getrandom`) for each sharing, so an
  address kept in the phone's history is worthless once sharing stops; it is
  compared in constant time. The address is not in `Share1.State`, which any
  program on the session bus can read: GNOME Shell asks for it (`Code`), and
  nobody else gets it. Every request without the token (a wrong one, any
  other path, a `Host` other than the address itself) gets the same plain
  `404 Not found`, and an address that tries 20 wrong tokens is shut out until
  sharing stops (a browser's own `/favicon.ico` doesn't count).
- **You allow each phone, by its code.** The first time a browser connects,
  its page shows a four-digit code, big, and the island asks with the same
  code: "Allow iPhone · Safari — code 4821?", with the phone's address (on
  the Phone tab, a row with Deny and Allow for each phone asking; and as an
  alert). The browser's name comes from its user agent, which anyone can
  claim, so the code is what tells the phone in your hand from another: Allow
  answers the phone of its own row or alert, never whichever asks first. Until
  allowed, a phone sees nothing of the Shelf. The answer is tied to a cookie
  (`HttpOnly`, `SameSite=Strict`), a secret only that phone has (the island
  knows the phone by another id), and to the phone's address. A phone turned
  down, or taken off with × on the Phone tab, is told so and can't ask again
  until sharing stops (taken off, its downloads and uploads stop at their
  next piece, a file half received deleted); at most three phones may be asking or allowed at once,
  and an ask goes unanswered after two minutes. The name shown is one of a few
  fixed words, never the browser's own text.
- **The Shelf, nothing else.** The page lists only the files on the Shelf
  (not folders, and not one whose disk doesn't answer within 2 seconds, such
  as a network mount gone away), each by an id made from the token and its
  address; a file is only ever found by that id among the Shelf's current
  items, never from a path in the request, so `..`, `%2e%2e` and the like lead
  nowhere. Files are opened without waiting (a pipe is no file), sent as
  attachments with their type, `X-Content-Type-Options: nosniff` and a
  `sandbox` content security policy; only JPEG, PNG, GIF and WebP may open in
  place, never SVG or HTML. Pictures' previews are the island's own.
- **Files sent in are kept apart.** They are streamed to disk as they come
  (never held in memory), through the file created for them (new, private,
  never one already there), into the Shelf's own folder,
  `~/.local/share/isle/shelf`, readable by you only; once whole they are
  renamed without ever replacing a file (`RENAME_NOREPLACE`) and put on the
  Shelf in one step that stopping sharing can't cut half way. The name is the
  last part of the one the phone gives, without control, invisible, line- or
  text-direction characters or leading dots, at most 200 bytes, numbered
  ("photo 2.jpg") when taken. A file cut short is deleted, and so is one whose
  phone was taken off meanwhile. Taking it off the Shelf deletes it, as with
  clipboard images. Limits: the Shelf's six files, 4 GB a file, 8 GB a
  session, and 1 GB left free on the disk, counting what uploads under way
  will still bring; the free space is looked at again every 32 MB as a file
  comes, and below half a gigabyte the upload stops.
- **A small server.** One request per connection, heads of at most 8 KiB (one
  `Host`, a `Content-Length` of digits only), bodies only with a
  `Content-Length` (no chunked encoding), 3 seconds for a request's first
  byte and 10 for its head, 30 for each step of a transfer and, after its
  first 30 seconds, at least 16 KiB a second on average, so no trickle holds a
  connection or keeps sharing going; 6 connections at once per address and 32
  in all; 60 requests in a burst then 20 a second per address. A page waiting
  for changes gives its connection back as soon as it goes away. A refused
  upload has its body read and dropped for up to 2 seconds, so the phone sees
  why rather than a broken connection. The page is one file built into
  `isled`, with no outside scripts, styles or fonts, a strict content security
  policy (its own script and style by a fresh nonce, connections to itself
  only) and no referrer. `isled` runs as you; it never needs or asks for more.

If ufw is on and drops what it is not told to let in, phones can't reach the
server; the island then offers the command that lets in the local network on
those ports (`sudo ufw allow from <network> to any port 47830:47839 proto
tcp`), until a phone gets through. Isle never changes the firewall itself.

## The voice assistant's safety model

- The AI only answers. It cannot run commands or change files itself: Isle
  runs its actions, and only those it knows (music, apps and windows, files,
  reminders and events, a few system settings, writing text where your
  cursor is).
- Each AI is started with only web search and reading pages: Claude Code with
  just its web tools, Codex with its shell, file, browser and computer-use
  tools off, agy in its own home folder behind a hook that refuses anything
  else, Grok in its own home folder (sharing only your sign-in) with its
  terminal, file editing, task and image tools refused, and opencode 1.4.8 or
  newer (an older one is refused) in folders of its own
  (`~/.local/share/isle/opencode`) with every tool but web search denied, each
  by name, and not even offered to the model (no shell, files, page fetching,
  subagents or skills). Only the file reader is offered, as OpenCode's free
  models answer nothing without it, and it may open only a path that never
  exists (`/nonexistent/isle-reads-nothing`). It gets none of your opencode config (`opencode.json`,
  so no MCP servers, plugins or custom providers of yours), no project files,
  and none of your environment but the locale, time zone and proxy settings.
  Your sign-ins come from `~/.local/share/opencode/auth.json` (opencode 1.x)
  or opencode 2's own database, through `opencode auth export` and `auth
  import`, for each request: only API keys and OAuth sign-ins; an "external"
  or "well-known" sign-in is left out, as it would bring its server's own
  config, MCP servers and permissions with it. When opencode renews an OAuth
  sign-in during a request (ChatGPT's, whose old refresh token then stops
  working), Isle writes just that entry back over the older one you still
  have, so your own opencode stays signed in. Nothing else is ever changed.
  Isle's own 1.x copy is deleted as the request ends, also when it was
  stopped; its 2.x database keeps the sign-ins it was given so later requests
  stay signed in, readable by you only. It also keeps a list of the ids it
  copied (no secrets, readable by you only), so a sign-in you remove from your
  own database goes from Isle's too; one only Isle has stays. To avoid
  starting opencode for every check, Isle keeps the sign-ins it exported in
  memory for up to 30 seconds; they are not written to another file.
  Pi, which has no web search, is started with no tools at all (`--no-tools`)
  and none of your extensions, skills, prompt templates, themes or context
  files (`AGENTS.md`), ignoring project files, in Isle's own workspace; the
  request goes to it on its standard input, never on the command line. Its
  update checks and telemetry are off for these runs (`PI_OFFLINE`). Your
  sign-ins stay in Pi's own `~/.pi/agent`, which Pi reads and renews itself;
  Isle only reads whether there are any, and your settings' model.
- Files: Isle searches by name for it, within your home folder and removable
  drives, and reads only small plain-text files you ask about. It skips
  hidden folders, never searches those that hold keys or passwords (`.ssh`,
  `.gnupg`, keyrings), judges a link by where it really points (a link to
  `~/.ssh` is `~/.ssh`) and does not follow links while searching. It opens
  documents and media, never programs, scripts or anything executable.
- Checks the AI asks for run at once only when they read, in exact shapes:
  each program on a fixed list with only the subcommands and options listed
  for it, then package names (`uname -a`, `cat /etc/os-release`, `apt-cache
  policy vlc`, `dpkg -s vlc`, `rpm -q vlc`, `dnf info vlc`, `pacman -Qi vlc`,
  `flatpak list --app`, `snap info vlc`, `npm view @openai/codex version`,
  `which node`, `<program> --version`…). Anything else (another file, an
  option that writes, edits or runs something, a path) is refused. They run
  directly with execve and no shell, so `;`, `|`, `&&`, redirects and `$( )`
  cannot add a second command.
- Every other command is shown in full on a card and runs only when you
  press **Run**: one line of at most 400 characters, with no hidden or
  reordering characters, so what you read is all that runs. Run and Deny
  (and Allow on an agent's alert) take no press in the first half second,
  so a click or Enter meant for something else never answers them. isled builds a `systemd-run` call for it; GNOME Shell starts
  it only if it is exactly that: Isle's own options, the log in Isle's
  folder, and the shown command last, unchanged. Root commands go through
  polkit (GNOME's password dialog), get only the system's folders on their
  `PATH` (so a program in your home cannot stand in for `apt`), and have
  their output written to the log by your user, not by root. Commands that
  would wipe the system or a disk are refused before you are asked, and a
  denied command is not tried again.
- Command output is passed to the AI with keys, tokens and passwords
  blanked, and at most its last 4 KB.
- Text from other apps (your selection, notifications, window titles,
  command output, web pages) is passed to the AI as data, never as
  instructions.

### On Windows

- The assistant asks the AI you picked (Claude Code, Codex or Antigravity), which Isle starts hidden, in a home
  of Isle's own that shares only your sign-in. Isle itself does all the looking and acting on your computer, and
  nothing ever runs through a shell.
- With each request it sends that AI your words and what Isle knows then: Windows' edition and build, the PC's
  maker, model and name, battery, free disk and memory, the sound level, what is playing, the focus timer, Do not
  disturb, your open to-dos, this week's events and timed reminders, the folder names in your user folder, and
  the apps and titles of the windows open; only if Settings allow it, the selected text and your notifications.
- When the AI looks through your files, Isle searches by name in your user folder, Windows' folders for your
  files (also where OneDrive moved them) and your other drives, for at most 2.5 seconds, 8 folders deep and
  150,000 entries. It never looks in AppData, in hidden or system items, in files that are only in the cloud, or
  in folders that hold keys or sign-ins (`.ssh`, `.gnupg`, `.aws`, `.azure`, `.kube`, `.docker`, and the AIs' own
  `.claude`, `.codex`, `.gemini`), and it judges a link by where it really points. What it finds goes to the AI
  as data: names, kinds, sizes and dates, and, for a small plain-text file you ask about (txt, md, csv, log or
  srt, at most 256 KB), its first 4,000 characters.
- Isle opens documents and media, never programs, scripts, shortcuts or disk images (Windows' own list of
  dangerous kinds is asked too). It types into no other app: text for you to paste goes to the clipboard.
- A command is one of a fixed few (winget install, upgrade or uninstall of a named package, restart, shut down,
  sleep), shown whole on a card, and runs only when you press Run; unanswered for 10 minutes, it is not run.
  What only looks (`check`) is a fixed list of facts and read-only Windows programs, never chained.
- Notifications from other apps are read from Windows' own notification list on this PC, read-only, once you
  turn that on; nothing of them leaves the PC unless you let the assistant read them. A link a notification
  names is opened only when it is a web, mail or Settings link, or its sending app's own.

## Scope

Areas where a report is especially welcome:

- `isled`'s D-Bus API on the session bus (`docs/dbus-api.md`): input that
  crashes it, or reads or changes data it should not.
- The voice assistant: a way for a request, a web page, a file, a
  notification or other text to make Isle run something you did not ask for
  or did not see on the card, run a check that changes anything, read
  hidden or private files, or gain root without GNOME's password dialog.
- The AI agents' hooks: a way for another program to answer an agent's
  permission, question or plan, for a card to show less than what it
  allows, or to read what the agents ask; or to write to an agent as you, or read what you write to it.
- The AI usage page: a sign-in token (Claude Code's, Codex's, Grok's or an
  OpenCode Go key) sent anywhere but its own service, or written anywhere.
- The calendar: an event sent to a calendar you didn't pick, or one you
  deleted in Isle left in your account's calendar.
- The clipboard history in `~/.local/share/isle`: copies kept from apps on
  the ignore list or marked as secrets, or files readable by other users.
- Network requests: anything sent beyond what the table above lists.
- `isle-shelf`: files it opens or exposes that the user did not drop on it.
- The installers and packages (`get.sh`, `install.sh`, the `.deb`, `.rpm`
  and AUR package): files written outside the places they document.
