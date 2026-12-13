// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The AI CLIs the assistant can ask (agy, Claude Code, Codex, Grok, opencode or Pi): who each is, how it signs in,
//! and what a failure of each means, in the words the island shows. Where each is installed, and whether it is
//! signed in, is each system's own to find (isled's `Installed`, Isle for Windows' own).

/// An AI CLI the assistant can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Agy,
    Claude,
    Codex,
    Grok,
    Opencode,
    Pi,
}

/// Tried in this order when the user picked "auto", signed-in ones first. agy comes last: its terms bar
/// third-party tools, so it answers only when it is all there is, or picked.
/// How hard every AI thinks: medium, for each the same, and not a setting. Where a model has no medium (or
/// its CLI no such choice), it thinks as the model does by default.
pub const EFFORT: &str = "medium";

const AUTO: [Provider; 6] = [
    Provider::Claude,
    Provider::Codex,
    Provider::Grok,
    Provider::Opencode,
    Provider::Pi,
    Provider::Agy,
];

impl Provider {
    /// Its id in Settings and in saved state.
    pub fn id(self) -> &'static str {
        match self {
            Provider::Agy => "agy",
            Provider::Claude => "claude",
            Provider::Codex => "codex",
            Provider::Grok => "grok",
            Provider::Opencode => "opencode",
            Provider::Pi => "pi",
        }
    }

    /// The name the island shows ("Sign in to Claude Code").
    pub fn name(self) -> &'static str {
        match self {
            Provider::Agy => "Antigravity",
            Provider::Claude => "Claude Code",
            Provider::Codex => "Codex",
            Provider::Grok => "Grok",
            Provider::Opencode => "opencode",
            Provider::Pi => "Pi",
        }
    }

    /// The program's file name.
    pub fn command(self) -> &'static str {
        match self {
            Provider::Agy => "agy",
            Provider::Claude => "claude",
            Provider::Codex => "codex",
            Provider::Grok => "grok",
            Provider::Opencode => "opencode",
            Provider::Pi => "pi",
        }
    }

    /// Whether Isle can send it pasted pictures: Claude Code (stream-json), Codex (`localImage`) and opencode
    /// (`--file`) take them; Isle has no way to give them to Grok, Pi or agy.
    pub fn takes_images(self) -> bool {
        matches!(
            self,
            Provider::Claude | Provider::Codex | Provider::Opencode
        )
    }

    /// How to sign in to it, in a terminal.
    pub fn sign_in_command(self) -> &'static str {
        match self {
            Provider::Agy => "agy",
            Provider::Claude => "claude",
            Provider::Codex => "codex login",
            Provider::Grok => "grok login",
            Provider::Opencode => "opencode auth login",
            // Its sign-in is a command inside it: `/login`.
            Provider::Pi => "pi",
        }
    }

    /// The provider with id `id` ("agy", "claude", "codex", "grok", "opencode", "pi").
    pub fn from_id(id: &str) -> Option<Provider> {
        AUTO.into_iter().find(|p| p.id() == id)
    }

    /// Whether it takes Isle's job as its own instructions (a system prompt), once per conversation;
    /// agy gets it with the conversation's first request instead.
    pub fn takes_instructions(self) -> bool {
        self != Provider::Agy
    }

    /// Every provider, in "auto" order.
    pub fn all() -> [Provider; 6] {
        AUTO
    }
}

/// A failure as the island shows it: what went wrong, what to do, and whether signing in fixes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub error: String,
    pub hint: String,
    pub sign_in: bool,
    /// Running isle-setup-voice with `model` would fix it (speech recognition, or its model, missing).
    pub set_up: bool,
    pub model: String,
}

impl From<(&str, &str)> for Failure {
    /// Just words: nothing to sign in to or set up.
    fn from((error, hint): (&str, &str)) -> Self {
        Self {
            error: error.into(),
            hint: hint.into(),
            sign_in: false,
            set_up: false,
            model: String::new(),
        }
    }
}

/// `error` from `provider`, as the user sees it.
pub fn explain(provider: Provider, error: &str) -> Failure {
    let name = provider.name();
    let error = error.to_lowercase();
    // Codes and short words count only whole ("401" in a request id says nothing); longer ones are
    // stems too ("eligib", "credential").
    let says = |words: &[&str]| {
        words.iter().any(|word| {
            if word.len() <= 3 || word.chars().all(|c| c.is_ascii_digit()) {
                has_word(&error, word)
            } else {
                error.contains(word)
            }
        })
    };
    // Its script found no Node to run on (`#!/usr/bin/env node`).
    if says(&[
        "env: 'node'",
        "env: node",
        "node: not found",
        "node: no such file",
    ]) {
        return Failure::from((
            &*format!("{name} needs Node.js"),
            "Reinstall it with its own installer, then ask again.",
        ));
    }
    if says(&["could not start"]) {
        return Failure::from((
            &*format!("{name} isn’t installed"),
            "Install it, or pick another in Settings.",
        ));
    }
    // Older than the options and calls Isle uses.
    if says(&[
        "unknown option",
        "unrecognized option",
        "unexpected argument",
        "unknown flag",
        "unknown method",
        "method not found",
        "unknown variant",
        "too old",
    ]) {
        return Failure::from((
            &*format!("Update {name}"),
            "This version is too old for Isle; update it, then ask again.",
        ));
    }
    if error.contains("model")
        && says(&[
            "not found",
            "does not exist",
            "not exist",
            "invalid",
            "not supported",
            "unsupported",
            "unknown",
            "no access",
            "does not have access",
        ])
    {
        return Failure {
            error: format!("{name} can’t use that model"),
            hint: "Pick another model in Settings → Assistant.".into(),
            sign_in: false,
            set_up: false,
            model: String::new(),
        };
    }
    if says(&[
        "log in",
        "login",
        "sign in",
        "signin",
        "sign-in",
        "unauthenticated",
        "unauthorized",
        "credential",
        "authentication",
        "oauth",
        "401",
        "reauth",
        "not authenticated",
        "invalid api key",
        "/login",
    ]) {
        return Failure {
            error: format!("Sign in to {name}"),
            // Pi signs in from inside: its sign-in button opens it, where `/login` does the rest.
            hint: if provider == Provider::Pi {
                "Sign in with /login in Pi, then ask again.".into()
            } else {
                "Sign in, then ask again.".into()
            },
            sign_in: true,
            set_up: false,
            model: String::new(),
        };
    }
    // Its own files it may not write (a folder left to root by running it with sudo once): not its plan.
    if says(&["eacces", "os error 13"]) || (says(&["permission denied"]) && error.contains('/')) {
        return Failure::from((
            &*format!("{name} can’t write its own files"),
            "Reinstalling it with its own installer usually puts this right.",
        ));
    }
    if says(&[
        "quota",
        "rate limit",
        "rate_limit",
        "429",
        "exhausted",
        "usage limit",
        "eligib",
        "permission denied",
        "403",
        "subscription",
        "not entitled",
        "not available in your",
        "limit reached",
        "overloaded",
        // A plan's credits used up (Grok: "402 Payment Required … run out of credits").
        "402",
        "payment required",
        "out of credits",
    ]) {
        return Failure::from((
            &*format!("{name} isn’t available"),
            "Its limit may be used up for now; try again later, or pick another in Settings.",
        ));
    }
    // Pi says only this when its provider is out of reach: offline, or a local model's server not running.
    if provider == Provider::Pi && says(&["connection error"]) {
        return Failure::from((
            "Pi can’t reach its provider",
            "Check the connection, or that the model’s server is running, then ask again.",
        ));
    }
    if says(&[
        "network",
        "dial tcp",
        "no such host",
        "connection refused",
        "unreachable",
        "offline",
        "dns",
    ]) {
        return Failure::from((
            "You’re offline",
            "Check the internet connection and try again.",
        ));
    }
    Failure::from((
        UNKNOWN,
        &*format!("{name} could not answer this time; try again."),
    ))
}

/// Whether `word` (or phrase) is in `text` with no letter or digit right before or after it.
fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// A failure `explain` has no better words for.
pub const UNKNOWN: &str = "Something went wrong";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_go_only_to_the_ais_that_read_them() {
        let readers: Vec<_> = AUTO
            .into_iter()
            .filter(|provider| provider.takes_images())
            .collect();
        assert_eq!(
            readers,
            [Provider::Claude, Provider::Codex, Provider::Opencode]
        );
    }

    #[test]
    fn credits_used_up_is_a_limit_not_a_mystery() {
        // As Grok 1.0.77 said it, on stderr before its result event, for a Free plan out of credits.
        let grok = "Error: Internal error: {\n  \"message\": \"API error (status 402 Payment Required): \
                    personal-team-blocked:spending-limit: You have run out of credits or need a Grok subscription. \
                    Add credits at https://grok.com/?_s=usage or upgrade at https://grok.com/supergrok.\",\n  \
                    \"http_status\": 402\n}: {\"type\":\"result\",\"subtype\":\"error_during_execution\",\"is_error\":true}";
        let failure = explain(Provider::Grok, grok);
        assert_eq!(failure.error, "Grok isn’t available");
        assert!(!failure.sign_in);
        assert_eq!(
            explain(Provider::Pi, "402 Payment Required").error,
            "Pi isn’t available"
        );
    }

    #[test]
    fn explains_each_providers_failures() {
        // A folder it may not write (after `sudo claude` once) is not a used-up plan; a refusal from the
        // service still is.
        assert_eq!(
            explain(
                Provider::Claude,
                "EACCES: permission denied, mkdir '/home/a/.claude/projects'"
            )
            .error,
            "Claude Code can’t write its own files"
        );
        assert_eq!(
            explain(Provider::Claude, "API Error: 403 permission denied").error,
            "Claude Code isn’t available"
        );
        assert_eq!(
            explain(
                Provider::Agy,
                "could not start agy: No such file or directory"
            )
            .error,
            "Antigravity isn’t installed"
        );
        // Installed, but with no Node to run it: not "isn't installed".
        assert_eq!(
            explain(
                Provider::Claude,
                "exit 127: /usr/bin/env: 'node': No such file or directory"
            )
            .error,
            "Claude Code needs Node.js"
        );
        assert_eq!(
            explain(Provider::Claude, "error: unknown option '--json-schema'").error,
            "Update Claude Code"
        );
        assert_eq!(
            explain(
                Provider::Codex,
                "The model `gpt-9` does not exist or you do not have access to it."
            )
            .error,
            "Codex can’t use that model"
        );
        let signed_out = explain(Provider::Claude, "Invalid API key · Please run /login");
        assert!(signed_out.sign_in && signed_out.error == "Sign in to Claude Code");
        assert!(
            explain(
                Provider::Agy,
                "Error: authentication required. Run 'agy' to log in"
            )
            .sign_in
        );
        assert_eq!(
            explain(Provider::Codex, "You've hit your usage limit").error,
            "Codex isn’t available"
        );
        assert_eq!(
            explain(Provider::Agy, "dial tcp: lookup example.com: no such host").error,
            "You’re offline"
        );
        assert_eq!(
            explain(Provider::Codex, "weird").error,
            "Something went wrong"
        );
        // A number or word inside another says nothing.
        assert_eq!(
            explain(Provider::Codex, "request req_4012 failed").error,
            "Something went wrong"
        );
        assert_eq!(
            explain(Provider::Claude, "HTTP 429 Too Many Requests").error,
            "Claude Code isn’t available"
        );
        assert!(explain(Provider::Claude, "No credentials found").sign_in);
        assert_eq!(
            explain(Provider::Codex, "account not eligible").error,
            "Codex isn’t available"
        );
        // opencode's own words for a used-up plan.
        assert_eq!(
            explain(
                Provider::Opencode,
                "AI_APICallError: Free usage limit reached."
            )
            .error,
            "opencode isn’t available"
        );
    }
}
