# AI usage and AI agents

- [Plans' limits](#plans-limits) on the Usage page
- [AI agents](#ai-agents): answering Claude Code, Codex and OpenCode from the island, their questions, plans and edits

## Plans' limits

Isle finds your plans from the apps you are signed in to, and shows each limit a plan has (a 5-hour window, the week, a
model's week), how much is used and when it resets. **Settings → AI Usage → When a limit resets** says
it as the time left, the time of day, or both (GNOME). It warns at 80% and 95%; both can be changed in
**Settings → AI Usage**. A plan you are not signed in to does not show at all.

| Plan | Read from | When | Needs |
|---|---|---|---|
| Claude | The page Claude Code's `/usage` reads | Every 10 minutes | Claude Code signed in |
| ChatGPT | The page Codex's `/status` reads | Every 10 minutes | Codex signed in |
| Grok | Grok's own billing | Every 10 minutes | Grok signed in |
| Antigravity | `agy --print /usage`, which spends none of your quota | As you open the Usage page, at most every 30 minutes | agy 1.1.11 or newer, turned on in Settings |
| OpenCode Go | The opencode 2 CLI and its Console sign-in, or the [Go usage API](https://opencode.ai/docs/console/go/#usage) with a saved Go API key | Every 5 minutes | An OpenCode Go plan |
| Qwen Code | The [Bailian CLI](https://help.aliyun.com/en/model-studio/cli/usage-quota) (`bl`) | Every 5 minutes | An Alibaba Cloud Token Plan or Coding Plan |

On Windows, Isle shows Claude, ChatGPT and Antigravity.

- **Not documented.** Claude's and ChatGPT's pages are not documented APIs, so they may change.
- **When it asks.** Opening the Usage page asks sooner, at most every two minutes (Antigravity as above). Nothing is
  asked on its own while the screen is locked, and nothing at all with AI usage turned off. Offline, as at login before
  the network is up, Isle tries Claude again within a minute; when its server fails it waits longer each time.
- **Several Claude accounts** (GNOME). Claude Code run with a folder of its own (`CLAUDE_CONFIG_DIR=~/.claude-work claude`) keeps
  another sign-in there. Isle shows each account's limits apart, "Claude · work"; two folders of one account show once.
- **Sign-ins.** Isle never signs in or refreshes a sign-in itself.
- **ChatGPT offline.** When ChatGPT can't be asked (offline, or Codex's sign-in ran out), its numbers come from Codex's
  own logs, as of your last use of Codex.
- **Antigravity** has one card for each of its limits (Gemini, Claude and GPT, Argon), showing what is used, where agy
  shows what is left.
- **OpenCode** shows the 5-hour, weekly and monthly Go limits, also for Go Plus and Go Teams.
- **Qwen Code:** sign in to the Bailian CLI with `bl auth login --oauth --console-site international` for an
  international plan, or `bl auth login --oauth` for a China plan. That sign-in renews itself; one made with
  `--console` runs out after a day.
- **Pi** has no usage: its providers bill you directly.

What is sent for each is in [SECURITY.md](../SECURITY.md#what-leaves-your-computer).

## AI agents

When Claude Code, Codex or OpenCode needs your permission, the island asks: **Allow** or **Deny**, and **Always** for Claude Code
where it suggests a rule. It also says when an agent is done.

**Connecting.** Isle connects to each as it finds it, also one installed later, and says so once. It adds its hooks to

- `~/.claude/settings.json`: PermissionRequest, Notification and Stop;
- `~/.codex/hooks.json`: PermissionRequest and Stop. Codex asks once, at its next start, whether to trust them (or trust
  them in `/hooks`). A Codex older than 0.124 gets `notify` in its `config.toml` instead, for done alerts only.
- `~/.config/opencode/plugins/isle.js` (GNOME): a plugin of Isle's own, for OpenCode 1. OpenCode loads it at its next start; it needs
  to have been opened once before.

**Several accounts.** Each folder named `~/.claude-<name>` that Claude Code was run with (`CLAUDE_CONFIG_DIR`) is connected
too (GNOME), once where they share a `settings.json`. Its sessions, questions and alerts say its name, and the ring round the logo is
that account's plan. **Settings → AI Agents → Accounts** leaves one out: nothing of it shows, its plan's usage neither, and it asks in its
terminal alone. **Plan in the ring** picks one account's plan for it, or draws a ring for each, two at most, the session's own outside. Take Isle's hooks out of one by hand and they stay out until Isle's service starts again; the switch in Settings is for all.

**Live sessions.** Isle also follows what each session is doing: its steps, subagents and tasks. This adds hooks that run
beside the agent, which never waits for them, in Claude Code 2.1.335 or later and Codex 0.177 or later; an older one, or
one whose version Isle can't tell, keeps only those above. Codex asks once more to trust the new ones. One more hook waits beside each Claude
Code session, without holding it up, for what you write to it, and one makes Codex wait for the island when it asks you something.

They show beside the closed island's clock, also while music, a call or the timer shows (then the one agent that needs you most). An agent's logo breathes while it works, and has a sign beside it once it is done (a green tick), an error stopped it (a red cross),
it asks you something (an amber "?") or waits for your OK ("!"). **Closed island → Sessions** can put a ring with that state round the logo instead, or a dot for each session. The Agents page (GNOME) calls each by its title,
as its agent keeps it, else by its project, and says the model it runs on, with a ring that fills with its tasks, or turns with no list. Below what it is
doing, the numbers: its tasks, and how much of each of your plan's limits is used, the most used of which shows as a ring
round the agent's logo near its end. Of its steps only names show, of a file, a program or a site: never a command or what a file holds. **Settings → AI Agents → Live sessions** turns it off, and Isle takes
those hooks out. **Closed island → Sessions → Nothing** keeps the page alone.

**Edits.** Before Claude Code or OpenCode changes a file, the island shows the lines that go and those that come. A long change is
read to its end before **Allow** takes a press; one that can't be shown whole (over 200 lines, or with hidden characters; in OpenCode, also in several places at once)
asks with the file's name alone, and says so: its terminal shows it.

**Left to the terminal.** What the island could not show for what it is never comes to it, and the agent asks in its terminal alone: a
command with line breaks or hidden characters, one that asks to run outside Claude Code's sandbox, a file reached through a link (GNOME), and in
OpenCode a patch that moves files and any tool but its commands, edits and pages.

**Questions and plans.** Claude Code's questions come to the island (GNOME) with their choices: press one, or its number, or type
your own answer. A plan comes whole: read it to the end, then **Approve**, or **Ask for changes** and say what. Once
approved, Claude Code still asks before each edit. Its terminal asks at the same time, and the first answer counts: **Later**, or Esc,
only puts the card away, and **Answer** on the Agents page brings it back (with **Live sessions** off there is no such page: answer in the
terminal). Asked several at once, they come one after another, in their order, and each waits for its own answer. A subagent's question shows in the terminal only once the island lets it go. While you type in a card, every other alert
waits behind it. **Settings → AI Agents → Questions and plans** turns it off. OpenCode's questions work the same way.

**Codex's questions** come to the island too, with **Live sessions** on. Codex shows nothing in its terminal while the island asks, so
the card always has **In terminal**, which gives the question back; so do Esc, putting the card away, Do Not Disturb, and going to its window. Given back, it can still be answered from
the island while Codex asks it: press it, or **Answer**, on the Agents page, and its terminal goes on by itself. That needs the server Codex keeps for its
terminals (with `codex --no-daemon`, or one older, only the terminal answers then). While the island asks, Codex takes no
answer as such from outside: Isle stops the question and says there what you answered, so its terminal reads "Blocked by hook" and then
your answer, and it goes on with it. One that asks for a secret stays in its terminal.

**Writing to an agent.** With **Live sessions** on, the Agents page has a field under each session (GNOME): Enter sends what you type to it, and **Reply**
on the alert when one is done opens it there. What it says goes to that session as if typed in its terminal; it never answers a
permission, and changes no mode. Claude Code does not show it as yours: it is asked to begin its reply with it, quoted.

**What Claude Desktop asks by itself.** To use its browser or the computer, the app asks on its own, and Claude Code's hooks do not hear of it. isled reads it in
the app's log, after a second and a half: the session shows as waiting, with what it wants, and an alert has **Open Claude**. It is answered in the app. When the app
sends a notification of its own, that one shows instead, with the app's buttons. The log is not a format the app promises: should it change, this stops, and the rest goes on.

**What a connector asks.** An MCP server can have Claude Code show a form. Its `Elicitation` hook brings it to a card, for up to 9 and a half minutes: Claude shows its own
dialog only once the card lets go, with **In terminal** (or **In Claude**), **Later**, Do Not Disturb, or the agent's window in front. The card takes choices, yes or no, words and
numbers, with their limits; a form with anything else, or a page to open, goes straight to Claude. It follows **Questions and plans** in Settings.

**Claude Desktop's own places.** Beside a session of the app, **New**, **Last** and **Waiting** (when another session of that account waits) open what the app's launcher
offers; an app without those actions shows none.

**Going to a session.** **Open terminal** on the Agents page, and on the alert when one is done, brings its window forward; with several of one
terminal, the last used if none names the project. For a session in Claude Desktop or Codex's app it is **Open Claude** or **Open Codex**, and opens
that very session there (in a second Claude Desktop, of another account, it is that one's window).

| Agent | When it reads it |
|---|---|
| Claude Code | At once, also with nothing going on; at work, between two steps. More than one while it works wait for its turn to end. It takes 8 in a row, a limit of its own: then write once in its terminal |
| Codex | Within some 10 seconds, or when its turn ends. Stopped with Esc, once you write in its terminal |
| OpenCode | At once, or when its turn ends, with the agent (Build, Plan) you last wrote to. One it does not take is left in its own field |

A session open since before Isle connected may have to be started again to take them. **Settings → AI Agents → Write to them** turns it off.

**Answering.** Each hook runs `isled --agent-hook` (Isle itself on Windows), which asks the island and waits for your
answer. With no answer (the alert put away, the agent's window in front, Do Not Disturb, Isle not running) it says
nothing, and the agent asks in its terminal as it would without Isle. Answering in Claude Code's or OpenCode's terminal first
takes the alert away; Claude Code says so only once the command has ended, so a long one keeps its alert until then, and pressing it does
nothing any more. **Deny** in OpenCode ends its turn, as **Reject** there does. **Always** keeps the rule Claude Code itself suggests, usually in the project's
`.claude/settings.local.json`; the alert says which ("Always keeps: …"), and one that can't be shown whole is not offered.

**Codex approving by itself.** Turn off **Settings → AI Agents → Codex permission cards**, and what Codex asks
goes straight back to it (on Windows the switch is in **Settings → Alerts**), so its own approval is not kept waiting. Its alert when it is done stays.

**Turning it off.** Your own hooks and settings are kept as they are. Turning an agent's switch off in
**Settings → AI Agents**, or uninstalling Isle, takes out Isle's entries and OpenCode's plugin only. The hooks send nothing off the
computer.
