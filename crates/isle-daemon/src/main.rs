// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

mod accounts;
mod agents;
mod app_usage;
mod assistant;
mod calendar;
mod caller;
mod clipboard;
mod clock;
mod eds;
mod http;
mod login_env;
mod media;
mod meeting;
mod pomodoro;
mod reminders;
mod share;
mod shelf;
mod store;
mod system;
mod tasks;
mod todo;
mod updates;
mod uri;
mod usage;

use anyhow::{Context, bail};
use futures_util::StreamExt;
use isle_core::agents::hooks::{ANSWERS, LISTENS};
use log::{info, warn};
use tokio::signal::unix::{SignalKind, signal};
use zbus::connection;
use zbus::fdo::{DBusProxy, RequestNameFlags, RequestNameReply};

use crate::agents::AgentsService;
use crate::app_usage::AppUsageService;
use crate::assistant::AssistantService;
use crate::calendar::CalendarService;
use crate::clipboard::ClipboardService;
use crate::media::MediaService;
use crate::pomodoro::PomodoroService;
use crate::reminders::RemindersService;
use crate::share::ShareService;
use crate::shelf::ShelfService;
use crate::system::SystemService;
use crate::tasks::TasksService;
use crate::todo::TodoService;
use crate::updates::UpdatesService;
use crate::usage::UsageService;

const BUS_NAME: &str = "io.github.zickrian.isle.Daemon";
const OBJECT_PATH: &str = "/io/github/zickrian/isle/Daemon";

const HELP: &str = "isled: the Isle background service (started by systemd or D-Bus, not by hand)

Usage: isled [--version | --doctor | --report | --unhook-all | --help]
  --version     print the version
  --doctor      check the service, speech recognition, each AI's install and sign-in, and its alerts
  --report      everything a bug report needs: versions, the doctor's check and recent logs
  --unhook-all  take Isle's alert hooks out of Claude Code, Codex and OpenCode
  --help        print this

Claude Code, Codex and OpenCode run `isled --agent-hook claude|codex|opencode` themselves, once their alerts are on.";

/// glibc keeps freed memory to use again, so one big picture or download held isled's memory up for
/// good: big blocks go back to the system once freed, and one pool serves both threads.
#[cfg(target_env = "gnu")]
fn keep_heap_small() {
    const BIG: libc::c_int = 64 * 1024;
    // SAFETY: tuning glibc's allocator, before any thread but this one exists.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 1);
        libc::mallopt(libc::M_MMAP_THRESHOLD, BIG);
        libc::mallopt(libc::M_TRIM_THRESHOLD, BIG);
    }
}

/// Runs the service, or one of the command-line tools in `HELP`.
fn main() -> anyhow::Result<()> {
    #[cfg(target_env = "gnu")]
    keep_heap_small();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(run())
}

/// The service, or a command-line tool, on the runtime `main` made.
async fn run() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args_os()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    match args.get(1).map(String::as_str) {
        None => {}
        // Run by an AI's hook: says nothing and always succeeds.
        Some("--agent-hook") => {
            agents::hook::run(&args[2..]).await;
            return Ok(());
        }
        // As that, but only to wait for the user: their answer, or a message of theirs.
        Some(ANSWERS) if args.get(2).is_some_and(|arg| arg == "--agent-hook") => {
            agents::hook::answer_only(&args[3..]).await;
            return Ok(());
        }
        Some(LISTENS) if args.get(2).is_some_and(|arg| arg == "--agent-hook") => {
            agents::hook::listen(&args[3..]).await;
            return Ok(());
        }
        Some("--unhook-all") => {
            agents::unhook_all();
            return Ok(());
        }
        Some("--version" | "-V") => {
            println!("isled {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("--help" | "-h") => {
            println!("{HELP}");
            return Ok(());
        }
        Some("--doctor") => {
            doctor().await;
            return Ok(());
        }
        Some("--report") => {
            report().await;
            return Ok(());
        }
        Some(other) => bail!("unknown option {other}; see isled --help"),
    }
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    // Before anything reads the environment or starts a thread.
    login_env::import();
    let session = connection::Builder::session()
        .build()
        .await
        .context("could not connect to the session bus")?;
    // A second isled (started by hand) leaves the running one alone, before it opens or prunes anything.
    if running(&session).await {
        bail!("isled is already running");
    }
    // The clipboard history lives here; keep it from other users, including
    // folders made by older versions.
    if let Err(err) = store::create_private_dir(&store::data_dir()) {
        warn!(
            "could not make {} private: {err}",
            store::data_dir().display()
        );
    }

    // One cover and one lyrics file per song: only the latest few hundred are kept.
    tokio::task::spawn_blocking(|| {
        for kind in ["art", "lyrics", "lyrics-netease"] {
            store::prune_newest(&store::cache_dir().join(kind), store::CACHED_SONGS);
        }
    });
    let (assistant, assistant_commands) = AssistantService::new();
    let (usage, usage_refresh) = UsageService::new();
    let (updates, updates_wake) = UpdatesService::new();
    let (media, media_wishes) = MediaService::new();
    let server = session.object_server();
    server.at(OBJECT_PATH, media).await?;
    server.at(OBJECT_PATH, PomodoroService::load()).await?;
    server.at(OBJECT_PATH, TodoService::load()).await?;
    server
        .at(OBJECT_PATH, TasksService::new(session.clone()))
        .await?;
    server.at(OBJECT_PATH, ShelfService::load()).await?;
    server.at(OBJECT_PATH, ShareService::default()).await?;
    server.at(OBJECT_PATH, ClipboardService::load()).await?;
    server.at(OBJECT_PATH, CalendarService::load()).await?;
    server.at(OBJECT_PATH, RemindersService::load()).await?;
    server.at(OBJECT_PATH, SystemService::default()).await?;
    server.at(OBJECT_PATH, AppUsageService::load()).await?;
    server.at(OBJECT_PATH, assistant).await?;
    server.at(OBJECT_PATH, usage).await?;
    server.at(OBJECT_PATH, updates).await?;
    server.at(OBJECT_PATH, AgentsService::default()).await?;

    let media = server.interface::<_, MediaService>(OBJECT_PATH).await?;
    let pomodoro = server.interface::<_, PomodoroService>(OBJECT_PATH).await?;
    let todo = server.interface::<_, TodoService>(OBJECT_PATH).await?;
    let system = server.interface::<_, SystemService>(OBJECT_PATH).await?;
    let app_usage = server.interface::<_, AppUsageService>(OBJECT_PATH).await?;
    let assistant = server.interface::<_, AssistantService>(OBJECT_PATH).await?;
    let usage = server.interface::<_, UsageService>(OBJECT_PATH).await?;
    tokio::spawn(usage::run(usage, usage_refresh));
    let updates = server.interface::<_, UpdatesService>(OBJECT_PATH).await?;
    tokio::spawn(updates::run(updates, updates_wake));
    let agents = server.interface::<_, AgentsService>(OBJECT_PATH).await?;
    tokio::spawn(agents::tell_sessions(agents.clone()));
    tokio::spawn(agents::follow_apps(agents.clone()));
    tokio::spawn(agents::watch(agents));
    tokio::spawn(shelf::prune(
        server.interface::<_, ShelfService>(OBJECT_PATH).await?,
    ));
    tokio::spawn(clipboard::remake_thumbs(
        server.interface::<_, ClipboardService>(OBJECT_PATH).await?,
    ));
    let calendar = server.interface::<_, CalendarService>(OBJECT_PATH).await?;
    tokio::spawn(calendar::send_waiting(calendar.clone(), session.clone()));
    let own_data = assistant::Sources {
        todo: todo.clone(),
        calendar,
        reminders: server.interface::<_, RemindersService>(OBJECT_PATH).await?,
    };

    let session_for_media = session.clone();
    tokio::spawn(async move {
        if let Err(err) = media::watch(session_for_media, media, media_wishes).await {
            warn!("media monitoring stopped: {err}");
        }
    });
    tokio::spawn(todo::run(todo));
    tokio::spawn(tasks::run(
        server.interface::<_, TasksService>(OBJECT_PATH).await?,
    ));
    tokio::spawn(app_usage::run(app_usage));
    tokio::spawn(assistant::run(assistant, own_data, assistant_commands));
    tokio::spawn(assistant::watch_keyring(session.clone()));

    match zbus::Connection::system().await {
        Ok(bus) => system::spawn_watchers(bus, system),
        Err(err) => warn!("no system bus, so no battery, network or Bluetooth status: {err}"),
    }

    // Claim the name last, so callers never see a half-initialised service; never taking it from another.
    let claimed = session
        .request_name_with_flags(BUS_NAME, RequestNameFlags::DO_NOT_QUEUE)
        .await
        .with_context(|| format!("could not own {BUS_NAME}"))?;
    if claimed != RequestNameReply::PrimaryOwner {
        bail!("isled is already running");
    }
    info!("isled is running as {BUS_NAME}");
    // Started only now: a restored phase that ran out while isled was down finishes at once,
    // and clients only see its PhaseFinished signal if it comes from the claimed name.
    tokio::spawn(pomodoro::run(pomodoro));

    // Runs until the session bus goes (the session ended) or the name is lost; never outlives its
    // session, which would leave it polling with nobody to tell.
    let lost = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameLost")
        .build()?;
    let mut events = zbus::MessageStream::for_match_rule(lost, &session, None).await?;
    // systemd stops it with SIGTERM (at logout too).
    let mut terminate = signal(SignalKind::terminate())?;
    tokio::select! {
        event = events.next() => match event {
            Some(Ok(_)) => info!("lost {BUS_NAME}; stopping"),
            Some(Err(err)) => info!("the session bus went away ({err}); stopping"),
            None => info!("the session bus went away; stopping"),
        },
        _ = terminate.recv() => {
            info!("asked to stop");
            // `exit` runs no drops: the AI CLIs' groups, each its own, would outlive isled.
            assistant::kill_all();
            store::flush();
            // At once, as the signal itself did: a download or helper still running goes with it.
            std::process::exit(0);
        }
    }
    assistant::kill_all();
    store::flush();
    Ok(())
}

/// Hands memory freed after big, passing work (an image, an assistant's turn) back to the system.
fn trim_memory() {
    // SAFETY: malloc_trim only walks the allocator's own free lists.
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::malloc_trim(0);
    }
}

/// Whether an isled already owns the name on this session's bus.
async fn running(bus: &zbus::Connection) -> bool {
    let Ok(dbus) = DBusProxy::new(bus).await else {
        return false;
    };
    match BUS_NAME.try_into() {
        Ok(name) => dbus.name_has_owner(name).await.unwrap_or(false),
        Err(_) => false,
    }
}

/// Whether an isled runs, from a connection of its own.
async fn is_running() -> bool {
    match zbus::Connection::session().await {
        Ok(bus) => running(&bus).await,
        Err(_) => false,
    }
}

/// `isled --doctor`: what works and what to do about what does not.
async fn doctor() {
    println!("isled {}", env!("CARGO_PKG_VERSION"));
    println!(
        "Service: {}",
        if is_running().await {
            "running"
        } else {
            "not running (systemctl --user restart isled)"
        }
    );
    assistant::prepare_report().await;
    println!("Voice assistant:\n{}", assistant::report());
    println!("AI alerts:\n{}", agents::report());
}

/// `isled --report`: what a bug report needs, to paste whole; it holds no clipboard, tasks or chats.
/// Printed as it goes; a reader that stops early (`| head`) just ends it.
async fn report() {
    // Rust's println! panics on a closed pipe; quitting quietly is what a shell tool does.
    // SAFETY: restores SIGPIPE's default disposition; no handler of ours is involved.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    let run = |program: &str, args: &[&str]| -> String {
        std::process::Command::new(program)
            .args(args)
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .unwrap_or_else(|err| format!("({program} failed: {err})"))
    };
    let env = |name: &str| std::env::var(name).unwrap_or_else(|_| "(unset)".into());
    let distro = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("PRETTY_NAME="))
                .map(|name| name.trim_matches('"').to_owned())
        })
        .unwrap_or_default();
    println!("## Isle report\n");
    println!("- isled: {}", env!("CARGO_PKG_VERSION"));
    println!("- {}", run("gnome-shell", &["--version"]));
    println!("- System: {distro} ({})", run("uname", &["-m"]));
    println!(
        "- Session: {} on {}",
        env("XDG_SESSION_TYPE"),
        env("XDG_CURRENT_DESKTOP")
    );
    println!(
        "\n### Extension\n\n```\n{}\n```",
        run("gnome-extensions", &["info", "isle@zickrian.github.io"])
    );
    println!("\n### Doctor\n\n```");
    doctor().await;
    println!("```");
    println!(
        "\n### isled's log\n\n```\n{}\n```",
        run(
            "journalctl",
            &[
                "--user",
                "-u",
                "isled",
                "-n",
                "60",
                "--no-pager",
                "-o",
                "cat"
            ]
        )
    );
    let shell_log = run(
        "journalctl",
        &[
            "-b",
            "-n",
            "4000",
            "--no-pager",
            "-o",
            "cat",
            "/usr/bin/gnome-shell",
        ],
    );
    let isle_lines: Vec<&str> = shell_log
        .lines()
        .filter(|line| line.contains("Isle") || line.contains("isle@zickrian"))
        .collect();
    let recent = &isle_lines[isle_lines.len().saturating_sub(40)..];
    println!(
        "\n### GNOME Shell's log about Isle\n\n```\n{}\n```",
        recent.join("\n")
    );
}
