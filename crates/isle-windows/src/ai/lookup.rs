// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Which of the three AIs are on this computer, how each starts and whether it is signed in, looked for on a short
//! thread of its own and kept: looking reads the disk in every PATH folder and installer's folder, and a folder
//! elsewhere (a profile on a server) may keep it waiting, so the island's thread only ever reads what was last
//! found. It is looked for again when it is a while old, when Windows' environment changed (an installer adding
//! its folder to the PATH) or when a page asks anew (`stale`); at rest nothing is looked at.

use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use isle_assistant::provider::Provider;

use super::{Found, Launch};

/// Each AI Isle on Windows asks, as found: installed (and how it starts), signed in.
pub type Looked = Vec<(Found, Option<Launch>)>;

/// What was found stays good this long; then the next use looks again.
const KEEP: Duration = Duration::from_secs(5 * 60);

/// What was last found and when, whether it is to be looked for again before it is relied on, and whether a look
/// is under way.
struct Kept {
    found: Option<(Instant, Looked)>,
    stale: bool,
    looking: bool,
}

static KEPT: Mutex<Kept> = Mutex::new(Kept {
    found: None,
    stale: false,
    looking: false,
});

/// Told once a look is done, from its thread (the island posts itself a message, and reads `looked` then).
static TELL: OnceLock<fn()> = OnceLock::new();

/// Has `tell` called whenever a look is done.
pub fn tell_when_looked(tell: fn()) {
    let _ = TELL.set(tell);
}

/// What was found, if it is still good to rely on (`KEEP`, not `stale`); else `None`, and it is looked for again
/// (`tell_when_looked` hears when it is there).
pub fn looked() -> Option<Looked> {
    let (good, last) = read();
    if good { last } else { None }
}

/// What was last found, however old (empty before the first look): good enough to draw. If it is not good to rely
/// on any more, it is looked for again, and the page drawn anew when that is done.
pub fn last_looked() -> Looked {
    read().1.unwrap_or_default()
}

/// What was found, good to rely on: as kept if it is, else looked for now and kept. This waits on the disk: for a
/// thread of its own (the models' look, the assistant's worker), never the island's.
pub fn found_now() -> Looked {
    if let Some(found) = looked() {
        return found;
    }
    let found = look_now();
    kept().found = Some((Instant::now(), found.clone()));
    found
}

/// Looks again before what was found is next relied on: Windows' environment changed, or a page shows it anew.
pub fn stale() {
    kept().stale = true;
}

fn kept() -> std::sync::MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether what was found is good, and what it is; a look started if it is not.
fn read() -> (bool, Option<Looked>) {
    let mut kept = kept();
    let good = !kept.stale
        && kept
            .found
            .as_ref()
            .is_some_and(|(at, _)| at.elapsed() < KEEP);
    if !good && !kept.looking {
        let started = std::thread::Builder::new()
            .name("isle-ai-lookup".into())
            .spawn(look);
        kept.looking = started.is_ok();
    }
    (good, kept.found.as_ref().map(|(_, found)| found.clone()))
}

/// The look itself, on its own thread.
fn look() {
    // Stopped on an error, the next read starts a look again.
    let _gone = crate::report::OnPanic(|| kept().looking = false);
    // Marked stale meanwhile is looked for again: this look may have begun before what changed.
    kept().stale = false;
    let found = look_now();
    {
        let mut kept = kept();
        kept.found = Some((Instant::now(), found));
        kept.looking = false;
    }
    if let Some(tell) = TELL.get() {
        tell();
    }
}

/// Each AI Isle on Windows asks, as found on this computer now (this waits on the disk).
pub fn look_now() -> Looked {
    let places = super::places_here();
    Provider::all()
        .into_iter()
        .filter(|&provider| super::runs_here(provider))
        .map(|provider| {
            let launch = super::launch_of(provider.command(), &places);
            let signed_in =
                super::signed_in(provider, &places.home, |name| std::env::var(name).ok());
            let found = Found {
                provider,
                installed: launch.is_some(),
                signed_in,
            };
            (found, launch)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_looked_for_off_the_callers_thread_and_kept() {
        // Nothing yet: nothing to rely on, and a look begins.
        assert!(looked().is_none());
        let waited = Instant::now();
        while kept().looking && waited.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(5));
        }
        // Found (on Linux: none installed), kept and relied on.
        let found = looked().expect("looked for");
        assert_eq!(found.len(), 3);
        assert!(!kept().looking);
        // Stale: still drawn, no longer relied on, looked for again.
        stale();
        assert!(looked().is_none());
        assert_eq!(last_looked().len(), 3);
        // A thread that may wait has its answer at once.
        assert_eq!(found_now().len(), 3);
    }
}
