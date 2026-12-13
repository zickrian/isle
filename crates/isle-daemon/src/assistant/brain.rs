// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The assistant's "brain": whichever AI CLI the user has and picked (agy, Claude Code, Codex, Grok, opencode
//! or Pi), behind one face. Each runs with the user's own sign-in, kept to answering; isled runs the tools and actions itself.

use std::path::{Path, PathBuf};

use tokio::sync::mpsc::UnboundedSender;

pub use isle_assistant::provider::{EFFORT, Failure, Provider, UNKNOWN, explain};

use super::agy::{self, Agy};
use super::answer::Answer;
use super::claude::Claude;
use super::codex::Codex;
use super::grok::Grok;
use super::opencode::Opencode;
use super::pi::Pi;

/// Where each AI's CLI is installed on Linux, and whether its sign-in is there (`Provider` itself is shared with
/// every system: isle-assistant).
pub trait Installed: Sized {
    /// The CLI on the PATH, else where an installer or Node version manager puts it.
    fn program(self) -> Option<PathBuf>;
    /// Whether the user signed in to it, as far as its sign-in file tells.
    fn signed_in(self) -> bool;
    /// `wanted` ("agy", "claude", "codex", "grok", "opencode", "pi" or "auto"), if installed.
    fn pick(wanted: &str) -> Option<Self>;
}

impl Installed for Provider {
    /// The CLI on the PATH, else where an installer or Node version manager puts it: isled starts from
    /// systemd, whose PATH lacks what a shell's profile adds (~/.local/bin, nvm's current Node…).
    fn program(self) -> Option<PathBuf> {
        let name = self.command();
        let home = dirs::home_dir().unwrap_or_default();
        std::env::var_os("PATH")
            .into_iter()
            .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
            .chain(install_dirs(&home))
            .map(|dir| dir.join(name))
            .find(|path| path.is_file())
    }

    /// Whether the user signed in to it, as far as its sign-in file (or for agy, the keyring) tells.
    fn signed_in(self) -> bool {
        match self {
            Provider::Agy => agy::signed_in(),
            Provider::Claude => super::claude::signed_in(),
            Provider::Codex => {
                super::codex::user_auth().exists()
                    || std::env::var_os("OPENAI_API_KEY").is_some_and(|key| !key.is_empty())
            }
            Provider::Grok => super::grok::signed_in(),
            Provider::Opencode => super::opencode::signed_in(),
            Provider::Pi => super::pi::signed_in(),
        }
    }

    /// `wanted` ("agy", "claude", "codex", "grok", "opencode", "pi" or "auto"), if installed; for "auto", the first installed and
    /// signed in, else the first installed (which then asks to sign in).
    fn pick(wanted: &str) -> Option<Provider> {
        let installed = |p: &Provider| p.program().is_some();
        match Provider::all().into_iter().find(|p| p.id() == wanted) {
            Some(provider) => installed(&provider).then_some(provider),
            None => Provider::all()
                .into_iter()
                .find(|p| installed(p) && p.signed_in())
                .or_else(|| Provider::all().into_iter().find(installed)),
        }
    }
}

/// Where installers and Node version managers put CLIs, beyond the PATH: the newest of nvm's Nodes first.
pub fn install_dirs(home: &Path) -> Vec<PathBuf> {
    dirs_in(home, |name| {
        std::env::var_os(name)
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
    })
}

/// `install_dirs`, with `env_dir` for the variables that move them (NVM_DIR…).
fn dirs_in(home: &Path, env_dir: impl Fn(&str) -> Option<PathBuf>) -> Vec<PathBuf> {
    let nvm_dir = env_dir("NVM_DIR").unwrap_or_else(|| {
        // nvm's installer puts it under XDG_CONFIG_HOME when that is set.
        let xdg = env_dir("XDG_CONFIG_HOME").map(|dir| dir.join("nvm"));
        xdg.filter(|dir| dir.is_dir())
            .unwrap_or_else(|| home.join(".nvm"))
    });
    let mut nvm: Vec<PathBuf> = std::fs::read_dir(nvm_dir.join("versions/node"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("bin"))
        .collect();
    // "v22.11.0" after "v9.0.0": by each number, not by text.
    let version = |path: &PathBuf| -> Vec<u64> {
        let name = path.parent().and_then(Path::file_name).unwrap_or_default();
        name.to_string_lossy()
            .trim_start_matches('v')
            .split('.')
            .map(|part| part.parse().unwrap_or(0))
            .collect()
    };
    nvm.sort_by_key(|path| std::cmp::Reverse(version(path)));
    [
        home.join(".local/bin"),
        home.join(".npm-global/bin"),
        env_dir("BUN_INSTALL")
            .map_or_else(|| home.join(".bun"), PathBuf::from)
            .join("bin"),
        env_dir("VOLTA_HOME")
            .map_or_else(|| home.join(".volta"), PathBuf::from)
            .join("bin"),
        env_dir("PNPM_HOME").unwrap_or_else(|| home.join(".local/share/pnpm")),
        home.join(".local/share/fnm/aliases/default/bin"),
        home.join(".fnm/aliases/default/bin"),
        // Claude Code's own older install, mise and asdf, yarn, Homebrew on Linux, Nix.
        home.join(".claude/local"),
        home.join(".grok/bin"),
        home.join(".opencode/bin"),
        home.join(".local/share/mise/shims"),
        home.join(".asdf/shims"),
        home.join(".yarn/bin"),
        PathBuf::from("/home/linuxbrew/.linuxbrew/bin"),
        home.join(".linuxbrew/bin"),
        home.join(".nix-profile/bin"),
        PathBuf::from("/run/current-system/sw/bin"),
    ]
    .into_iter()
    .chain(npm_prefix(home, env_dir("NPM_CONFIG_PREFIX")))
    .chain(nvm)
    .chain([PathBuf::from("/usr/local/bin")])
    .collect()
}

/// The `bin` of the global npm folder set in `~/.npmrc` (`prefix=~/.npm-packages`), if any.
fn npm_prefix(home: &Path, from_env: Option<PathBuf>) -> Option<PathBuf> {
    let set = from_env.or_else(|| {
        let npmrc = std::fs::read_to_string(home.join(".npmrc")).ok()?;
        npmrc.lines().find_map(|line| {
            let value = line
                .trim()
                .strip_prefix("prefix")?
                .trim_start()
                .strip_prefix('=')?
                .trim();
            let value = value.trim_matches('"');
            Some(match value.strip_prefix("~/") {
                Some(rest) => home.join(rest),
                None => PathBuf::from(value.replace("${HOME}", &home.to_string_lossy())),
            })
        })
    })?;
    set.is_absolute().then(|| set.join("bin"))
}

/// The running CLI behind the assistant, whichever it is.
pub enum Brain {
    Agy(Agy),
    Claude(Claude),
    Codex(Codex),
    Grok(Grok),
    Opencode(Opencode),
    Pi(Pi),
}

impl Brain {
    /// Starts `provider`'s CLI, resuming conversation `resume` or starting one with `instructions` as its
    /// job (see `Provider::takes_instructions`). It stays up for the next turns until dropped.
    pub async fn start(
        provider: Provider,
        model: &str,
        resume: Option<&str>,
        workspace: &Path,
        instructions: &str,
    ) -> anyhow::Result<Self> {
        let program = provider.program().ok_or_else(|| {
            anyhow::anyhow!("could not start {}: no such file", provider.command())
        })?;
        Ok(match provider {
            Provider::Agy => Brain::Agy(Agy::start_program(&program, model, resume, workspace)?),
            Provider::Claude => Brain::Claude(Claude::start(
                &program,
                model,
                resume,
                workspace,
                instructions,
            )?),
            Provider::Codex => {
                Brain::Codex(Codex::start(&program, model, resume, workspace, instructions).await?)
            }
            Provider::Grok => {
                Brain::Grok(Grok::start(&program, model, resume, workspace, instructions).await?)
            }
            Provider::Opencode => Brain::Opencode(
                Opencode::start(&program, model, resume, workspace, instructions).await?,
            ),
            Provider::Pi => Brain::Pi(Pi::start(&program, model, resume, workspace, instructions)?),
        })
    }

    /// Gets ready for the first turn, so it need not wait: Codex opens its conversation now.
    pub async fn warm(&mut self) -> anyhow::Result<()> {
        match self {
            Brain::Codex(codex) => codex.warm().await,
            Brain::Agy(_)
            | Brain::Claude(_)
            | Brain::Grok(_)
            | Brain::Opencode(_)
            | Brain::Pi(_) => Ok(()),
        }
    }

    /// Which CLI this is.
    pub fn provider(&self) -> Provider {
        match self {
            Brain::Agy(_) => Provider::Agy,
            Brain::Claude(_) => Provider::Claude,
            Brain::Codex(_) => Provider::Codex,
            Brain::Grok(_) => Provider::Grok,
            Brain::Opencode(_) => Provider::Opencode,
            Brain::Pi(_) => Provider::Pi,
        }
    }

    /// One turn; `activity` hears what it does meanwhile ("Searching the web for …"), and `draft` what it
    /// has said so far, as it writes (Claude and Codex).
    pub async fn ask(
        &mut self,
        prompt: &str,
        images: &[PathBuf],
        activity: Option<&UnboundedSender<String>>,
        draft: Option<&UnboundedSender<String>>,
    ) -> anyhow::Result<Answer> {
        match self {
            Brain::Agy(agy) => agy.ask(prompt, images, activity).await,
            Brain::Claude(claude) => claude.ask(prompt, images, activity, draft).await,
            Brain::Codex(codex) => codex.ask(prompt, images, activity, draft).await,
            Brain::Grok(grok) => grok.ask(prompt, images, activity, draft).await,
            Brain::Opencode(opencode) => opencode.ask(prompt, images, activity).await,
            Brain::Pi(pi) => pi.ask(prompt, images, draft).await,
        }
    }

    /// The conversation's id, to resume it once the process had to go.
    pub fn conversation(&self) -> Option<String> {
        match self {
            Brain::Agy(agy) => agy.conversation.clone(),
            Brain::Claude(claude) => claude.conversation.clone(),
            Brain::Codex(codex) => codex.conversation.clone(),
            Brain::Grok(grok) => grok.conversation.clone(),
            Brain::Opencode(opencode) => opencode.conversation.clone(),
            Brain::Pi(pi) => pi.conversation.clone(),
        }
    }

    /// Deletes the conversation `id` had with `provider` now: a chat that ended, or the eval's.
    pub fn forget(provider: Provider, id: &str) {
        match provider {
            Provider::Agy => agy::forget(id),
            Provider::Claude => super::claude::forget(id),
            Provider::Codex => super::codex::forget(id),
            Provider::Grok => super::grok::forget(id),
            Provider::Opencode => super::opencode::forget(id),
            Provider::Pi => super::pi::forget(id),
        }
    }

    /// Deletes every provider's conversations last used before `today` (Isle's own, never the user's).
    pub fn prune(today: jiff::civil::Date) {
        agy::prune(today);
        super::claude::prune(today);
        super::codex::prune(today);
        super::grok::prune(today);
        super::opencode::prune(today);
        super::pi::prune(today);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_newest_nvm_node_first() {
        let home = std::env::temp_dir().join(format!("isle-nvm-{}", std::process::id()));
        for version in ["v9.0.0", "v22.11.0", "v18.2.1"] {
            std::fs::create_dir_all(home.join(".nvm/versions/node").join(version).join("bin"))
                .unwrap();
        }
        std::fs::write(
            home.join(".npmrc"),
            "fund=false\nprefix = ~/.npm-packages\n",
        )
        .unwrap();
        let dirs = dirs_in(&home, |_| None);
        assert!(dirs.contains(&home.join(".npm-packages/bin")));
        let nvm: Vec<_> = dirs
            .iter()
            .filter(|d| d.starts_with(home.join(".nvm")))
            .map(|d| {
                d.parent()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(nvm, ["v22.11.0", "v18.2.1", "v9.0.0"]);
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn picks_only_installed_providers() {
        assert!(Provider::pick("no-such-provider").is_none_or(|p| p.program().is_some()));
        for provider in Provider::all() {
            assert!(Provider::pick(provider.id()).is_none_or(|p| p == provider));
        }
    }
}
