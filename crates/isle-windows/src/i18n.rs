// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

/// The interface language Isle shows.
/// `Auto` follows Windows' user display locale; explicit variants override it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Auto,
    En,
    Ru,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::Auto, Language::En, Language::Ru];

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or(Language::Auto)
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&l| l == self).unwrap_or(0)
    }

    /// Resolves `Auto` to a concrete language using the OS locale.
    pub fn resolve(self) -> Self {
        match self {
            Language::Auto => detect_system(),
            other => other,
        }
    }

    fn code(self) -> u8 {
        match self.resolve() {
            Language::En | Language::Auto => 0,
            Language::Ru => 1,
        }
    }

    fn from_code(code: u8) -> Self {
        match code {
            1 => Language::Ru,
            _ => Language::En,
        }
    }
}

/// The names shown in the Language picker row (Settings → Island → Privacy and start).
/// Language names stay in their own script so users can always find theirs.
pub const LANGUAGE_NAMES: [&str; 3] = ["System default", "English", "Русский"];

static ACTIVE: AtomicU8 = AtomicU8::new(0);
static RU_TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();

/// Sets the active interface language for the whole app.
/// Safe to call from any thread; takes effect immediately on the next lookup.
pub fn set_language(language: Language) {
    ACTIVE.store(language.code(), Ordering::Relaxed);
}

/// Returns the resolved active language (never `Language::Auto`).
pub fn current() -> Language {
    Language::from_code(ACTIVE.load(Ordering::Relaxed))
}

/// Translates an English UI string into the active language.
/// Falls back to the original string if the active language is English or the key is missing.
pub fn t<'a>(text: &'a str) -> &'a str {
    if text.is_empty() {
        return text;
    }
    match current() {
        Language::Ru => ru_table().get(text).copied().unwrap_or(text),
        Language::En | Language::Auto => text,
    }
}

/// Picks the Russian plural form for `n`: `one` (1, 21), `few` (2-4, 22-24), `many` (0, 5-20, 25).
#[allow(dead_code)]
pub fn plural_ru<'a>(n: u64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let mod100 = n % 100;
    let mod10 = n % 10;
    if (11..=14).contains(&mod100) {
        many
    } else if mod10 == 1 {
        one
    } else if (2..=4).contains(&mod10) {
        few
    } else {
        many
    }
}

fn ru_table() -> &'static HashMap<&'static str, &'static str> {
    RU_TABLE.get_or_init(|| parse_table(include_str!("locales/ru.json")))
}

fn parse_table(raw: &str) -> HashMap<&'static str, &'static str> {
    let Ok(map) = serde_json::from_str::<HashMap<String, String>>(raw) else {
        return HashMap::new();
    };
    map.into_iter()
        .filter(|(k, v)| !k.is_empty() && !v.is_empty())
        .map(|(k, v)| {
            let key: &'static str = Box::leak(k.into_boxed_str());
            let val: &'static str = Box::leak(v.into_boxed_str());
            (key, val)
        })
        .collect()
}

#[cfg(windows)]
fn detect_system() -> Language {
    use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SISO639LANGNAME};
    use windows::core::PCWSTR;

    let mut buf = [0u16; 16];
    let len = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_SISO639LANGNAME, Some(&mut buf)) };
    if len <= 1 {
        return Language::En;
    }
    let code = String::from_utf16_lossy(&buf[..(len as usize - 1)]);
    match code.trim().to_ascii_lowercase().as_str() {
        "ru" => Language::Ru,
        _ => Language::En,
    }
}

#[cfg(not(windows))]
fn detect_system() -> Language {
    Language::En
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ru_json_is_valid_and_non_empty() {
        let map: HashMap<String, String> =
            serde_json::from_str(include_str!("locales/ru.json")).expect("valid ru.json");
        assert!(!map.is_empty(), "ru.json should contain translations");
        for (k, v) in &map {
            assert!(!k.trim().is_empty(), "empty key in ru.json");
            assert!(!v.trim().is_empty(), "empty value for key {k:?}");
        }
    }

    #[test]
    fn fallback_and_lookup_work() {
        set_language(Language::En);
        assert_eq!(t("Start with Windows"), "Start with Windows");
        set_language(Language::Ru);
        assert_eq!(t("Start with Windows"), "Запускать вместе с Windows");
        assert_eq!(t("__missing_key__"), "__missing_key__");
        set_language(Language::En);
    }

    #[test]
    fn russian_plurals() {
        let forms = |n| plural_ru(n, "минута", "минуты", "минут");
        assert_eq!(forms(0), "минут");
        assert_eq!(forms(1), "минута");
        assert_eq!(forms(2), "минуты");
        assert_eq!(forms(4), "минуты");
        assert_eq!(forms(5), "минут");
        assert_eq!(forms(11), "минут");
        assert_eq!(forms(12), "минут");
        assert_eq!(forms(14), "минут");
        assert_eq!(forms(21), "минута");
        assert_eq!(forms(22), "минуты");
        assert_eq!(forms(25), "минут");
    }
}
