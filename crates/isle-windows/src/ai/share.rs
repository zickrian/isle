// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The user's sign-in, shared into Isle's home for a CLI (Codex, agy), as isled's `sign_in.rs` shares it. There it
//! is a symbolic link; Windows makes those only for administrators or in Developer Mode, so here Isle's is a hard
//! link to the user's file (one file under two names: what either side writes into it, both have), and where that
//! cannot be (another drive) a copy. A CLI that renews its sign-in by replacing the file leaves Isle's name with a
//! file of its own: the newer of the two then goes over the other, so neither side is left holding a token the
//! server has since replaced. Signing out is the user's alone: with their file gone, Isle's goes too.

use std::fs;
use std::io::Write;
use std::path::Path;

/// Makes `linked` (Isle's) the same sign-in as `real` (the user's), first handing a renewed one back.
pub fn share(real: &Path, linked: &Path) {
    // The user signed out (or never signed in): so is Isle's copy, never the other way round.
    let Ok(theirs) = fs::read(real) else {
        let _ = fs::remove_file(linked);
        return;
    };
    if let Ok(ours) = fs::read(linked) {
        // One file under both names, or a copy still good.
        if ours == theirs {
            return;
        }
        // Renewed in Isle's home: the user's own CLI gets it.
        if newer(linked, real) && copy_over(&ours, real).is_err() {
            // Kept as it is rather than replaced with what the server may no longer take.
            return;
        }
    }
    let _ = linked.parent().map_or(Ok(()), fs::create_dir_all);
    let _ = fs::remove_file(linked);
    if fs::hard_link(real, linked).is_err() {
        let _ = fs::copy(real, linked);
    }
}

/// Whether `a` was written after `b`.
fn newer(a: &Path, b: &Path) -> bool {
    let written = |path: &Path| fs::metadata(path).and_then(|m| m.modified());
    matches!((written(a), written(b)), (Ok(a), Ok(b)) if a > b)
}

/// Writes `bytes` over `to` all at once (a file beside it, then put in its place), so no reader finds half of it.
fn copy_over(bytes: &[u8], to: &Path) -> std::io::Result<()> {
    let temporary = to.with_extension("isle-tmp");
    {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&temporary, to).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;

    fn aged(path: &Path, seconds_ago: u64) {
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(seconds_ago))
            .unwrap();
    }

    #[test]
    fn a_renewed_sign_in_goes_back_and_an_old_copy_is_replaced() {
        let root = std::env::temp_dir().join(format!("isle-share-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (real, linked) = (root.join("user/auth.json"), root.join("isle/auth.json"));
        fs::create_dir_all(real.parent().unwrap()).unwrap();
        // Not signed in yet: nothing to share.
        share(&real, &linked);
        assert!(!linked.exists());
        fs::write(&real, "token 1").unwrap();
        share(&real, &linked);
        assert_eq!(fs::read_to_string(&linked).unwrap(), "token 1");
        // One file under two names: a CLI that writes into it (as Codex does) renews both at once.
        fs::write(&linked, "token 1b").unwrap();
        assert_eq!(fs::read_to_string(&real).unwrap(), "token 1b");
        share(&real, &linked);
        assert_eq!(fs::read_to_string(&real).unwrap(), "token 1b");
        // The CLI replaced the file in Isle's home with a renewed one: the user gets it, and they are one again.
        fs::remove_file(&linked).unwrap();
        fs::write(&linked, "token 2").unwrap();
        aged(&real, 60);
        share(&real, &linked);
        assert_eq!(fs::read_to_string(&real).unwrap(), "token 2");
        fs::write(&real, "token 2b").unwrap();
        assert_eq!(fs::read_to_string(&linked).unwrap(), "token 2b");
        // An older copy (the user signed in again since): the user's stays.
        fs::remove_file(&linked).unwrap();
        fs::write(&linked, "stale").unwrap();
        aged(&linked, 120);
        share(&real, &linked);
        assert_eq!(fs::read_to_string(&real).unwrap(), "token 2b");
        assert_eq!(fs::read_to_string(&linked).unwrap(), "token 2b");
        // Signed out (`codex logout`): Isle's copy goes too, and nothing comes back.
        fs::remove_file(&linked).unwrap();
        fs::write(&linked, "token 3").unwrap();
        fs::remove_file(&real).unwrap();
        share(&real, &linked);
        assert!(!real.exists() && !linked.exists());
        fs::remove_dir_all(root).unwrap();
    }
}
