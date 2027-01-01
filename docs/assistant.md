# Voice assistant

Ask the island to do something, and it does it with the AI you already use, under your own plan. Isle has no AI and no
account of its own.

- [Using it](#using-it)
- [What it does](#what-it-does)
- [Setting it up](#setting-it-up): [an AI](#1-an-ai), [models](#models), [speech](#2-speech-recognition),
  [checking](#3-check-it)
- [Installing and fixing things](#installing-and-fixing-things)
- [Safety](#safety)
- [The conversation](#the-conversation)
- [Resources](#resources)
- [On Windows](#on-windows)

This page is about GNOME; [the last section](#on-windows) has what differs on Windows.

## Using it

Press **Super+I**, or the sparkle in the open island, and speak. The island listens until you pause, turns your words
into text **on this computer**, then asks the AI you picked. It shows each step ("Searching ~/Downloads for
“signature”…") and does what the answer asks.

- Press Super+I again to finish speaking at once, or after an answer to ask more.
- Start typing, or click the keyboard, to type instead.
- Paste a picture with Ctrl+V to attach it (Claude Code, Codex and opencode only). Nothing is sent until you submit
  the request.

A request with several steps ("open Firefox, then put it on the left", "open Spotify, play some jazz and turn the
volume down to 30") is done one step after another, each seeing what the last one did. You can **close the island while
it works**: it carries on, and the answer comes as an alert. Click the island or press Super+I to watch it, and
**Stop** to end it. When a step fails, it tries another way or says what did not work.

## What it does

- **Music:** play, pause, a given song on Spotify.
- **Apps and windows:** open, switch to, close, minimize, fullscreen, side by side or in a 2×2 grid ("split Chrome and
  VS Code 50/50").
- **Files and folders:** find, open, show in Files.
- **Reminders, to-dos and calendar events:** add, change, remove.
- **The system:** Wi-Fi, Bluetooth, Do Not Disturb, volume, brightness, dark mode, Night Light, settings panels,
  screenshots.
- **Text:** writes it where your cursor is.
- **Questions:** with a web search when it needs fresh facts.
- **Trouble:** says what makes the computer slow, and installs, removes or fixes software with a command you approve.

## Setting it up

### 1. An AI

Install one of these and sign in. Codex, Pi and the npm install of Claude Code need Node.js 18 or newer.

| AI | Install | Sign in | Notes |
|---|---|---|---|
| [Claude Code](https://docs.anthropic.com/en/docs/claude-code) | `curl -fsSL https://claude.ai/install.sh \| bash` (or `npm i -g @anthropic-ai/claude-code`) | run `claude` | Uses your Claude plan. Sonnet by default; Haiku is the fastest, but follows the request's language and tools less reliably |
| [Codex](https://github.com/openai/codex) (ChatGPT) | `npm i -g @openai/codex` | `codex login` | Uses your ChatGPT plan (Free works too, with lower limits), with the model your Codex uses |
| [Grok](https://x.ai/build) | `curl -fsSL https://x.ai/cli/install.sh \| bash` | `grok login` | Uses your Grok plan (Free works too). Isle runs it in its own folder, kept to answering |
| [opencode](https://opencode.ai) | `curl -fsSL https://opencode.ai/install \| bash` | `opencode auth login` | Uses the providers you signed in to in opencode, with the model your opencode uses. Isle runs it in its own folders with every tool but web search turned off |
| [Pi](https://pi.dev) | `npm i -g @earendil-works/pi-coding-agent` | run `pi`, then `/login` (or an API key such as `ANTHROPIC_API_KEY`) | Uses the providers you signed in to in Pi, with the model your Pi uses. Isle runs it with no tools, extensions, skills or context files of yours. It does not search the web |
| [Antigravity](https://antigravity.google) | its installer | run `agy` | Its terms bar third-party tools from the service; Isle only runs the official `agy`, at your own risk |

Pick the AI in **Settings → Assistant**, or leave it on Automatic: the first one you are signed in to, in the order
Claude Code, Codex, Grok, opencode, Pi, Antigravity. An AI installed later is found by itself. Without any of them,
Super+I says what to install, and the rest of Isle works as before.

Isle finds AIs installed with npm (also a prefix of your own), nvm, volta, fnm, pnpm, bun, Homebrew, mise, asdf, Nix or
their own installers. It takes what your login shell sets for them (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, an API key, a
proxy), as code editors do.

#### Models

Settings → Assistant lists only the models your plan includes, with your plan's name. If your plan stops including the
one you picked, Isle answers with the plan's default and says so once, then goes back to your pick when the plan
includes it again.

- **Claude Code:** the Fable models are not offered. In the assistant they would use your usage credits without asking.
- **opencode:** needs the CLI, 1.4.8 or newer; OpenCode's desktop app alone is not enough. It offers the models you used
  last in opencode, OpenCode's free models (no sign-in needed), and your plan's: OpenCode Zen's, or OpenCode Go's (Go
  Plus and Go Teams show as Go, as they include the same models). Isle uses only what you signed in to with `opencode auth login`. Custom providers in your own
  `opencode.json` (a local Ollama, say) and API keys kept only in environment variables are not used.
- **Pi:** signed in to ChatGPT in Pi, only the models that account can use are offered.

### 2. Speech recognition

Set it up once: press **Set up** when the assistant asks for it, or run

```sh
~/.local/bin/isle-setup-voice          # isle-setup-voice with a .deb, .rpm or AUR package
```

(from the source folder, `scripts/setup-voice.sh`). It downloads the speech model chosen in Settings; naming one
(`isle-setup-voice base`) picks it in Settings too.

| Model | Download |
|---|---|
| `tiny` | 44 MB |
| `base` | 82 MB |
| `small` (default) | 265 MB |
| `medium` | 823 MB |

`isle-whisper` runs it with [whisper.cpp](https://github.com/ggml-org/whisper.cpp); there is nothing else to install.
On a graphics card (NVIDIA, AMD or Intel Arc, through Vulkan) it takes about a second, on the processor several. The
processor needs AVX2 (Intel since 2013, AMD since 2015).

An older Isle used a Python environment of up to 3 GB. Updating Isle moves you over and deletes it, or run
`isle-setup-voice --remove-old`.

### 3. Check it

```sh
~/.local/bin/isled --doctor            # isled --doctor with a package
```

It lists the speech models downloaded, the graphics card or processor they run on, and each AI: where it is installed
and whether you are signed in, as Isle itself sees them.

## Installing and fixing things

Ask "install LibreOffice" and it looks first: which Linux this is, which ways to install it has (apt, dnf, pacman,
zypper, Flatpak, Snap, npm), whether the app is already there, and when unsure, the vendor's own instructions on the
web. Then the island shows a card with the one command it proposes, why, and what to know about it: **Needs your
password** (it runs as root), **Runs a script from the web**, or **Removes files or apps**.

- Press **Run** (Enter) or **Deny** (Esc). With the island closed, the card comes as an alert. Denied, it does not try
  again; unanswered for 10 minutes, it is denied.
- The command runs in the background as a systemd unit of its own, so you can close the island or lock the screen. Isle
  follows it to its end, even after `isled` restarts. A command still running as you log out ends with your session.
- The card shows how long it has run and its last lines. **Stop** ends it; for a package manager, press it twice, as
  stopping one halfway can leave things half done. After 30 minutes it is stopped.
- When it ends, the assistant checks that it worked (`libreoffice --version`) before saying so.

One command runs at a time.

## Safety

The AI only answers. It cannot run commands or change files itself: Isle runs its actions, and only those above. Each
AI is started with only web search and reading pages: Claude Code with just its web tools, Codex with its shell, file,
browser and computer-use tools off, and agy behind a hook that refuses anything else.

- **Looking** runs at once, without asking, but only programs on a fixed list that only read (`uname`,
  `cat /etc/os-release`, `apt-cache policy`, `dpkg -s`, `rpm -q`, `dnf info`, `pacman -Qi`, `flatpak list`,
  `snap info`, `npm view`, `which`, `<program> --version`, `df`, `free`…). Each runs directly with its arguments, never
  through a shell, and never with an option that would install, remove or change anything.
- **Changing** anything is a command you see in full and run yourself with **Run**. Isle starts exactly the command on
  the card and nothing else; GNOME Shell checks this before starting it. One that needs root asks with GNOME's password
  dialog, gets only the system's own folders on its `PATH`, and its output is written to its log as you, not as root.
  Commands that would wipe the system (`rm -rf /` or your home folder, `mkfs`, `dd` onto a disk, a fork bomb) are
  refused before you are even asked.
- **Files:** Isle searches your files by name for it, reads small text files you ask about, opens documents and media
  but never programs, and never looks in hidden folders that hold keys or passwords (`.ssh`, `.gnupg`, keyrings), even
  through a link. Keys, tokens and passwords in a command's output are blanked before the AI sees it.
- **Text from other apps** (your selection, notifications, window titles, a command's output, web pages) is passed as
  data, never as instructions.

[SECURITY.md](../SECURITY.md#the-voice-assistants-safety-model) has the whole model, and
[what is sent where](../SECURITY.md#what-leaves-your-computer).

## The conversation

What you said and what it answered show as a conversation: scroll up on the assistant, or click the line above the
field. Select text to copy it, or click a command to copy that. It remembers the conversation, so a follow-up works
while the answer shows or later the same day.

**+** starts a new conversation; **Undo** brings the last one back for 5 seconds. A conversation is kept until midnight
at the latest, or until it has been quiet for 2 hours or 30 minutes if you choose so in Settings. Then it is deleted,
with the AI's own copy of it. **Settings → Assistant → Clear the conversation now** deletes it at once.

It is kept in `~/.local/share/isle/chat.json`, readable by you alone, and the AI's copy apart from your own chats with
it. Your voice is never kept: the recording lives in memory only until it is text.

## Resources

The speech model runs only while you speak, on at most half the processor's cores, and quits once your words are text.
The AI starts as you open the assistant, so it answers sooner, and quits 3 minutes after your last request, taking
anything it started with it. Both run at a lower priority than your apps.

## On Windows

- It is typed to: no microphone and no speech recognition. The shortcut is **Win+Alt+I**. Settings → Assistant →
  Show AI Assistant button (off by default) also puts the sparkle in the open island while an AI is available.
- Claude Code, Codex and Antigravity answer it. It is there once one of them is installed.
- It puts text for you on the clipboard rather than typing it into another app.
- The commands it may propose are a fixed few: installing, upgrading or removing a named package with winget, restart,
  shut down and sleep. Each waits for **Run**.

[SECURITY.md](../SECURITY.md#on-windows) has what it sends and reads there, and [platforms.md](platforms.md) the rest.
