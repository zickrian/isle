// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! A toast as its app wrote it: Windows keeps each notification as the XML its app sent (the toast schema), and
//! an Isle without a package identity reads them from Windows' own list (`win/toasts.rs`). Here is what that XML
//! says, as far as a card and an alert show it: its words, the picture that leads it, the link a click opens, how
//! urgent it is, and the buttons Isle can really press. Also which of Windows' rows are notifications to show,
//! and which the user put away in Isle (Windows' list is only read, never written).
//!
//! Read with a small scanner of its own: the payloads are a few hundred bytes of plain elements and attributes, and
//! one that is not well formed gives what was read before it broke, never an error.

use crate::notifications::Button;

/// At most this many buttons show, as GNOME's banner has them (MAX_NOTIFICATION_BUTTONS in alerts.js).
pub const MOST_BUTTONS: usize = 3;
/// A link longer than this is no link.
const MOST_LINK: usize = 2048;
/// Links any toast may have opened: the web, mail, and Windows' own settings. Any other scheme only where Windows
/// registered it to the very app that sent the toast (`parse`'s `own`): an app may hand over to itself, never to a
/// third program through a scheme of that program's (search, troubleshooters, help files, Office's).
const OPENED: [&str; 4] = ["http", "https", "mailto", "ms-settings"];
/// Links never opened, whoever claims them: they name a file or run a script rather than hand over to an app.
const NEVER: [&str; 8] = [
    "file",
    "javascript",
    "vbscript",
    "data",
    "shell",
    "about",
    "blob",
    "res",
];

/// What a toast says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Toast {
    /// Its lines in order, the title first (empty where its template has none: its app's name stands in).
    pub texts: Vec<String>,
    /// The picture that leads it in place of its app's logo (a sender's face), as written: a path or a link.
    pub picture: String,
    /// What a click on it opens, when that is a link to hand to Windows; empty where only its app can take the
    /// click.
    pub link: String,
    /// An alarm, a reminder, a call or one marked urgent: it must not be missed.
    pub urgent: bool,
    pub buttons: Vec<Button>,
}

/// One piece of the XML.
#[derive(Debug, PartialEq)]
enum Piece<'a> {
    /// An element opens (`closed`: and closes at once, `<image … />`).
    Open {
        name: &'a str,
        attributes: Vec<(&'a str, String)>,
        closed: bool,
    },
    Close(&'a str),
    Text(String),
}

/// `text` with its entities as the characters they stand for.
fn plain(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(';').filter(|&end| end <= 10);
        let decoded = end.and_then(|end| {
            let name = &rest[1..end];
            match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => {
                    let code = name.strip_prefix('#')?;
                    let number = match code.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => code.parse().ok()?,
                    };
                    char::from_u32(number)
                }
            }
        });
        match (decoded, end) {
            (Some(c), Some(end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The XML in pieces, as far as it is well formed.
fn pieces(xml: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut rest = xml;
    while !rest.is_empty() {
        let Some(open) = rest.find('<') else {
            out.push(Piece::Text(plain(rest)));
            break;
        };
        if open > 0 {
            out.push(Piece::Text(plain(&rest[..open])));
        }
        rest = &rest[open..];
        // What is not an element: a comment, the declaration, a doctype; character data as it is.
        if let Some(inside) = rest.strip_prefix("<![CDATA[") {
            let Some(end) = inside.find("]]>") else { break };
            out.push(Piece::Text(inside[..end].to_owned()));
            rest = &inside[end + 3..];
            continue;
        }
        if let Some(inside) = rest.strip_prefix("<!--") {
            let Some(end) = inside.find("-->") else { break };
            rest = &inside[end + 3..];
            continue;
        }
        if rest.starts_with("<?") || rest.starts_with("<!") {
            let Some(end) = rest.find('>') else { break };
            rest = &rest[end + 1..];
            continue;
        }
        if let Some(inside) = rest.strip_prefix("</") {
            let Some(end) = inside.find('>') else { break };
            out.push(Piece::Close(inside[..end].trim()));
            rest = &inside[end + 1..];
            continue;
        }
        let Some((piece, after)) = element(&rest[1..]) else {
            break;
        };
        out.push(piece);
        rest = after;
    }
    out
}

/// An element's opening tag from after its `<`: its name and attributes, and what follows it.
fn element(tag: &str) -> Option<(Piece<'_>, &str)> {
    let name_end = tag.find(|c: char| c.is_whitespace() || c == '>' || c == '/')?;
    let name = &tag[..name_end];
    if name.is_empty() {
        return None;
    }
    let mut attributes = Vec::new();
    let mut rest = tag[name_end..].trim_start();
    loop {
        if let Some(after) = rest.strip_prefix("/>") {
            return Some((
                Piece::Open {
                    name,
                    attributes,
                    closed: true,
                },
                after,
            ));
        }
        if let Some(after) = rest.strip_prefix('>') {
            return Some((
                Piece::Open {
                    name,
                    attributes,
                    closed: false,
                },
                after,
            ));
        }
        let equals = rest.find('=')?;
        let key = rest[..equals].trim();
        let value = rest[equals + 1..].trim_start();
        let quote = value.chars().next().filter(|&c| c == '"' || c == '\'')?;
        let end = value[1..].find(quote)?;
        attributes.push((key, plain(&value[1..=end])));
        rest = value[end + 2..].trim_start();
    }
}

/// One `<binding>`: its template, its lines and its pictures.
#[derive(Default)]
struct Binding {
    template: String,
    texts: Vec<String>,
    logo: String,
    /// A picture of an old template, which has no logo of its own: its first.
    first_image: String,
}

/// The toast in `xml`. `data` holds what its app bound to it since (`{progressValue}`): a value written as
/// `{key}` reads as that key's. `own` says whether a link's scheme is the sending app's own, as Windows registered
/// it: only such a link, or one of OPENED, is kept.
pub fn parse(xml: &str, data: &[(String, String)], own: &dyn Fn(&str) -> bool) -> Toast {
    let bound = |value: &str| -> String {
        value
            .strip_prefix('{')
            .and_then(|rest| rest.strip_suffix('}'))
            .and_then(|key| data.iter().find(|(k, _)| k == key))
            .map_or_else(|| value.to_owned(), |(_, v)| v.clone())
    };
    let mut toast = Toast::default();
    let mut bindings: Vec<Binding> = Vec::new();
    let mut header = String::new();
    // The elements open now; a line's words gathered until it closes, and where it goes.
    let mut inside: Vec<&str> = Vec::new();
    let mut line: Option<(String, bool)> = None;
    let mut attribution = String::new();
    for piece in pieces(xml) {
        match piece {
            Piece::Open {
                name,
                attributes,
                closed,
            } => {
                let get = |key: &str| {
                    attributes
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(key))
                        .map(|(_, v)| bound(v))
                        .unwrap_or_default()
                };
                let in_binding = inside.contains(&"binding");
                match name {
                    "toast" => {
                        let launch = get("launch");
                        if get("activationType").eq_ignore_ascii_case("protocol")
                            && let Some(link) = link(&launch, own)
                        {
                            toast.link = link.to_owned();
                        }
                        toast.urgent = matches!(
                            get("scenario").to_ascii_lowercase().as_str(),
                            "urgent" | "alarm" | "reminder" | "incomingcall"
                        );
                    }
                    "header" => header = get("title"),
                    "binding" => bindings.push(Binding {
                        template: get("template"),
                        ..Binding::default()
                    }),
                    "text" if in_binding => {
                        let aside = get("placement").eq_ignore_ascii_case("attribution");
                        if closed {
                            if let (false, Some(binding)) = (aside, bindings.last_mut()) {
                                binding.texts.push(String::new());
                            }
                        } else {
                            line = Some((String::new(), aside));
                        }
                    }
                    "image" if in_binding => {
                        let src = get("src");
                        if let Some(binding) = bindings.last_mut() {
                            if get("placement").eq_ignore_ascii_case("appLogoOverride") {
                                binding.logo = src;
                            } else if binding.first_image.is_empty() {
                                binding.first_image = src;
                            }
                        }
                    }
                    "progress" if in_binding => {
                        if let Some(binding) = bindings.last_mut() {
                            let words = progress(
                                &get("title"),
                                &get("status"),
                                &get("value"),
                                &get("valueStringOverride"),
                            );
                            if !words.is_empty() {
                                binding.texts.push(words);
                            }
                        }
                    }
                    "action" if inside.contains(&"actions") => {
                        if toast.buttons.len() < MOST_BUTTONS
                            && let Some(button) = button(
                                &get("content"),
                                &get("arguments"),
                                &get("activationType"),
                                &get("placement"),
                                own,
                            )
                        {
                            toast.buttons.push(button);
                        }
                    }
                    _ => {}
                }
                if !closed {
                    inside.push(name);
                }
            }
            Piece::Close(name) => {
                if name == "text"
                    && let Some((words, aside)) = line.take()
                {
                    if aside {
                        attribution = words;
                    } else if let Some(binding) = bindings.last_mut() {
                        binding.texts.push(words);
                    }
                }
                // Closed out of turn (not well formed): back to where it was opened, if it was.
                if let Some(at) = inside.iter().rposition(|open| *open == name) {
                    inside.truncate(at);
                }
            }
            Piece::Text(words) => {
                if let Some((line, _)) = &mut line {
                    line.push_str(&words);
                }
            }
        }
    }
    // The one Windows 10 and 11 show; an older toast has only its own.
    let chosen = bindings
        .iter()
        .position(|b| b.template.eq_ignore_ascii_case("ToastGeneric"))
        .or((!bindings.is_empty()).then_some(0));
    if let Some(binding) = chosen.map(|at| bindings.swap_remove(at)) {
        let old = !binding.template.eq_ignore_ascii_case("ToastGeneric");
        toast.texts = binding.texts;
        // The old templates ending in 01 are one run of words with no title.
        if old && binding.template.ends_with("01") {
            toast.texts.insert(0, String::new());
        }
        toast.picture = if !binding.logo.is_empty() {
            binding.logo
        } else if old {
            binding.first_image
        } else {
            String::new()
        };
    }
    if !header.trim().is_empty() && toast.texts.iter().all(|line| line.trim().is_empty()) {
        toast.texts = vec![header];
    }
    // Who it is from, where the toast says so apart from its lines ("via SMS"): after them.
    if !attribution.trim().is_empty() && !toast.texts.is_empty() {
        toast.texts.push(attribution);
    }
    toast
}

/// A progress bar in words: what it is about, how it stands, and how far it is ("Downloading · 40%").
fn progress(title: &str, status: &str, value: &str, said: &str) -> String {
    let figure = if !said.trim().is_empty() {
        said.trim().to_owned()
    } else {
        value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .map(|v| format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round() as u32))
            .unwrap_or_default()
    };
    [title.trim(), status.trim(), &figure]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

/// A toast's `<action>` as a button Isle can press: one that opens a link, or Windows' own "dismiss". The others
/// are answered by the app itself, which only Windows can reach: they are left out, never shown dead. One in the
/// toast's menu (`contextMenu`) is no button.
fn button(
    content: &str,
    arguments: &str,
    activation: &str,
    placement: &str,
    own: &dyn Fn(&str) -> bool,
) -> Option<Button> {
    if placement.eq_ignore_ascii_case("contextMenu") {
        return None;
    }
    let label = crate::notifications::one_line(content);
    if activation.eq_ignore_ascii_case("protocol") {
        let link = link(arguments, own)?;
        return (!label.is_empty()).then(|| Button {
            label,
            link: link.to_owned(),
        });
    }
    if activation.eq_ignore_ascii_case("system") && arguments.eq_ignore_ascii_case("dismiss") {
        return Some(Button {
            label: if label.is_empty() {
                "Dismiss".to_owned()
            } else {
                label
            },
            link: String::new(),
        });
    }
    None
}

/// `text` as a link Isle hands to Windows: a scheme of two letters or more (so no drive's `C:`), one of OPENED or
/// the sending app's `own`, and none of NEVER.
pub fn link<'a>(text: &'a str, own: &dyn Fn(&str) -> bool) -> Option<&'a str> {
    let text = text.trim();
    if text.len() > MOST_LINK || text.chars().any(char::is_control) {
        return None;
    }
    let (scheme, rest) = text.split_once(':')?;
    let named = scheme.len() >= 2
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    let never = NEVER.iter().any(|no| scheme.eq_ignore_ascii_case(no));
    let opened = OPENED.iter().any(|yes| scheme.eq_ignore_ascii_case(yes))
        || (named && !never && own(&scheme.to_ascii_lowercase()));
    (named && !never && opened && !rest.is_empty()).then_some(text)
}

/// Where a toast's picture is on this computer, if it is a file here: a path, a `file:` link, or the app's own
/// folder (`ms-appdata:///local/…`, for the packaged app `app`); `local` is %LOCALAPPDATA%. One on the web is never
/// fetched, and one inside the app's package is left to its logo.
pub fn picture_file(
    picture: &str,
    app: &str,
    local: &std::path::Path,
) -> Option<std::path::PathBuf> {
    let picture = picture.trim();
    let lower = picture.to_ascii_lowercase();
    if let Some(rest) = lower
        .strip_prefix("file:///")
        .map(|_| &picture["file:///".len()..])
    {
        let path = percent(rest).replace('/', "\\");
        return rooted(&path).then(|| path.into());
    }
    if lower.starts_with("ms-appdata:///") {
        let rest = &picture["ms-appdata:///".len()..];
        let (place, inside) = rest.split_once('/')?;
        let folder = match place.to_ascii_lowercase().as_str() {
            "local" => "LocalState",
            "temp" => "TempState",
            "roaming" => "RoamingState",
            _ => return None,
        };
        // A packaged app's id is its family's name, then `!` and the app in it.
        let (family, _) = app.split_once('!')?;
        let inside = percent(inside);
        if family.is_empty() || inside.split(['/', '\\']).any(|part| part == "..") {
            return None;
        }
        return Some(
            local
                .join("Packages")
                .join(family)
                .join(folder)
                .join(inside.replace('/', "\\")),
        );
    }
    (rooted(picture) && !picture.contains("://")).then(|| picture.into())
}

/// Whether `path` is a whole Windows path on a drive (`C:\…`): never a share's, which reading would reach out for.
fn rooted(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
}

/// `text` with its `%20`s as the characters they stand for.
fn percent(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether a row of Windows' list is a notification to show at `now` (both Windows times: 100 ns since 1601): a
/// toast (tiles and badges are the Start menu's), not past its end (0: it has none).
pub fn shows(kind: &str, expires: i64, now: i64) -> bool {
    kind.eq_ignore_ascii_case("toast") && (expires == 0 || expires > now)
}

/// The app's name from its id where Windows names none: a program's file without its folder and `.exe`, a packaged
/// app's family without its publisher's mark.
pub fn name_from_id(app: &str) -> String {
    let last = app.rsplit(['\\', '/']).next().unwrap_or(app);
    let last = last
        .strip_suffix(".exe")
        .or_else(|| last.strip_suffix(".EXE"))
        .unwrap_or(last);
    let family = last.split('!').next().unwrap_or(last);
    let name = family.split('_').next().unwrap_or(family);
    name.rsplit('.').next().unwrap_or(name).to_owned()
}

/// The notifications put away in Isle, which Windows' list still holds (Isle only reads it): each by its number
/// and when it came, so a number Windows gives again later is another notification.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct PutAway {
    gone: Vec<(u32, i64)>,
}

impl PutAway {
    /// As kept in its file: a line each, the number and the time.
    pub fn parse(text: &str) -> Self {
        Self {
            gone: text
                .lines()
                .filter_map(|line| {
                    let (id, at) = line.trim().split_once(' ')?;
                    Some((id.parse().ok()?, at.parse().ok()?))
                })
                .collect(),
        }
    }

    pub fn text(&self) -> String {
        self.gone
            .iter()
            .map(|(id, at)| format!("{id} {at}\n"))
            .collect()
    }

    pub fn has(&self, id: u32, at: i64) -> bool {
        self.gone.contains(&(id, at))
    }

    /// Puts one away; whether it was not yet.
    pub fn add(&mut self, id: u32, at: i64) -> bool {
        let new = !self.has(id, at);
        if new {
            self.gone.push((id, at));
        }
        new
    }

    /// Forgets those Windows' list no longer holds (`present`); whether any went.
    pub fn keep_only(&mut self, present: &[(u32, i64)]) -> bool {
        let before = self.gone.len();
        self.gone.retain(|one| present.contains(one));
        self.gone.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Read as Windows' own Security app sent it: `windowsdefender:` is registered to it.
    fn toast(xml: &str) -> Toast {
        parse(xml, &[], &|scheme| scheme == "windowsdefender")
    }

    #[test]
    fn reads_a_generic_toast_with_its_buttons() {
        // As Defender sends it (shortened): a link to open, a menu entry, Windows' dismiss, a link button.
        let t = toast(
            r#"<toast duration="short" launch="windowsdefender://fullhistory" activationType="protocol"><visual><binding template="ToastGeneric"><text id="1">Microsoft Defender summary</text><text id="2">No threats found &amp; nothing to do.</text></binding></visual><actions><action activationType="protocol" placement="contextMenu" arguments="windowsdefender://settings" content="See fewer notifications"/><action activationType="system" content="Dismiss" arguments="dismiss"/><action activationType="protocol" content="Open &quot;Security&quot;" arguments="windowsdefender://settings"/></actions></toast>"#,
        );
        assert_eq!(
            t.texts,
            [
                "Microsoft Defender summary",
                "No threats found & nothing to do."
            ]
        );
        assert_eq!(t.link, "windowsdefender://fullhistory");
        assert!(!t.urgent);
        assert_eq!(
            t.buttons,
            [
                Button {
                    label: "Dismiss".into(),
                    link: String::new()
                },
                Button {
                    label: "Open \"Security\"".into(),
                    link: "windowsdefender://settings".into()
                },
            ]
        );
    }

    #[test]
    fn buttons_only_the_app_can_answer_are_left_out() {
        let t = toast(
            r#"<toast launch="action=open&amp;id=7"><visual><binding template="ToastGeneric"><text>Budi</text><text>Jadi makan siang?</text></binding></visual><actions><input id="box" type="text"/><action content="Reply" arguments="reply" hint-inputId="box"/><action content="Mark read" arguments="read" activationType="background"/><action content="Later" arguments="snooze" activationType="system"/><action content="" arguments="dismiss" activationType="system"/></actions></toast>"#,
        );
        // Its click is the app's own (no protocol): Isle opens the app instead.
        assert_eq!(t.link, "");
        assert_eq!(t.buttons.len(), 1);
        assert_eq!(t.buttons[0].label, "Dismiss");
        // Never more than three.
        let many = (0..5)
            .map(|n| {
                format!(r#"<action content="B{n}" activationType="protocol" arguments="https://a/{n}"/>"#)
            })
            .collect::<String>();
        let t = toast(&format!(
            "<toast><visual><binding template='ToastGeneric'><text>t</text></binding></visual><actions>{many}</actions></toast>"
        ));
        assert_eq!(t.buttons.len(), MOST_BUTTONS);
    }

    #[test]
    fn urgent_by_its_scenario() {
        for (scenario, urgent) in [
            ("urgent", true),
            ("alarm", true),
            ("reminder", true),
            ("incomingCall", true),
            ("default", false),
            ("", false),
        ] {
            let t = toast(&format!(
                r#"<toast scenario="{scenario}"><visual><binding template="ToastGeneric"><text>x</text></binding></visual></toast>"#
            ));
            assert_eq!(t.urgent, urgent, "{scenario}");
        }
    }

    #[test]
    fn old_templates_and_what_stands_beside_the_lines() {
        // One run of words with no title: the app's name will be its title.
        let one = toast(
            r#"<toast><visual><binding template="ToastText01"><text id="1">Backup finished</text></binding></visual></toast>"#,
        );
        assert_eq!(one.texts, ["", "Backup finished"]);
        // A title and a line, with the old template's picture.
        let two = toast(
            r#"<?xml version="1.0"?><toast><visual><binding template="ToastImageAndText02"><image id="1" src="C:\Users\a\cover.png"/><text id="1">Song</text><text id="2">Artist</text></binding></visual></toast>"#,
        );
        assert_eq!(two.texts, ["Song", "Artist"]);
        assert_eq!(two.picture, r"C:\Users\a\cover.png");
        // The generic one is the one shown, wherever it stands; its logo is its picture, not its hero or inline.
        let both = toast(
            r#"<toast><visual><binding template="ToastText02"><text>old</text></binding><binding template="ToastGeneric"><image placement="hero" src="https://a/b.png"/><image src="C:\inline.png"/><image placement="appLogoOverride" hint-crop="circle" src="file:///C:/Users/a/face%20one.png"/><text hint-maxLines="1">Ann</text><group><subgroup><text hint-style="base">Lunch?</text><text/></subgroup></group><text placement="attribution">via SMS</text><!-- a note --><text><![CDATA[1 < 2]]></text></binding></visual></toast>"#,
        );
        assert_eq!(both.texts, ["Ann", "Lunch?", "", "1 < 2", "via SMS"]);
        assert_eq!(both.picture, "file:///C:/Users/a/face%20one.png");
        // No lines, a header: its title.
        let headed = toast(
            r#"<toast><header id="h" title="Camping!!" arguments=""/><visual><binding template="ToastGeneric"></binding></visual></toast>"#,
        );
        assert_eq!(headed.texts, ["Camping!!"]);
    }

    #[test]
    fn progress_in_words_with_what_the_app_bound_since() {
        let xml = r#"<toast><visual><binding template="ToastGeneric"><text>Downloading</text><progress title="Weekly playlist" value="{progressValue}" valueStringOverride="{progressValueString}" status="{progressStatus}"/></binding></visual></toast>"#;
        let data = [
            ("progressValue".to_owned(), "0.6".to_owned()),
            ("progressValueString".to_owned(), "15/26 songs".to_owned()),
            (
                "progressStatus".to_owned(),
                "Downloading\u{2026}".to_owned(),
            ),
        ];
        assert_eq!(
            parse(xml, &data, &|_| false).texts[1],
            "Weekly playlist \u{b7} Downloading\u{2026} \u{b7} 15/26 songs"
        );
        assert_eq!(progress("", "Copying", "0.404", ""), "Copying \u{b7} 40%");
        assert_eq!(progress("", "", "indeterminate", ""), "");
    }

    #[test]
    fn what_is_not_well_formed_gives_what_was_read() {
        assert_eq!(toast(""), Toast::default());
        assert_eq!(toast("not xml at all").texts, Vec::<String>::new());
        let cut = toast(
            r#"<toast><visual><binding template="ToastGeneric"><text>Whole</text><text>Cut of"#,
        );
        assert_eq!(cut.texts, ["Whole"]);
        let odd = toast(
            r#"<toast><visual><binding template="ToastGeneric"><text>A &unknown; &#x41;&#66;&#xZZ; &amp</text></visual></toast>"#,
        );
        assert_eq!(odd.texts, ["A &unknown; AB&#xZZ; &amp"]);
        assert_eq!(toast("<toast launch=nothing><visual>").link, "");
    }

    #[test]
    fn only_links_to_hand_to_an_app() {
        let own = |scheme: &str| scheme == "spotify" || scheme == "file";
        for yes in [
            "https://example.com/a?b=1",
            "HTTP://example.com",
            "ms-settings:notifications",
            "mailto:a@b.c",
            " spotify:track:1 ",
        ] {
            assert_eq!(link(yes, &own), Some(yes.trim()), "{yes}");
        }
        for no in [
            "",
            "action=open&id=7",
            r"C:\Windows\System32\calc.exe",
            "c:/x.exe",
            // Registered to another app, or to Windows itself: never handed over for an app.
            "windowsdefender://settings",
            r"search-ms:query=x&crumb=location:\\evil\share",
            "search:query=x",
            "ms-msdt:/id PCWDiagnostic",
            "ms-officecmd:{}",
            "hcp://services/x",
            "its:x.chm::/a.htm",
            "mk:@MSITStore:x.chm",
            "ldap://evil",
            // Never, even where an app claims it as its own.
            "file:///C:/x.exe",
            "FILE:x",
            "javascript:alert(1)",
            "shell:AppsFolder\\x",
            "https:",
            "1ab:x",
            "ht tp://a",
            "https://a\nb",
        ] {
            assert_eq!(link(no, &own), None, "{no}");
        }
        // A toast naming a search as its button and its click: neither offered, its app opened instead.
        let t = parse(
            r#"<toast launch="search-ms:query=x" activationType="protocol"><visual><binding template="ToastGeneric"><text>t</text></binding></visual><actions><action content="Find" activationType="protocol" arguments="search-ms:query=x"/><action content="Open" activationType="protocol" arguments="https://a"/></actions></toast>"#,
            &[],
            &|_| false,
        );
        assert_eq!(t.link, "");
        assert_eq!(t.buttons.len(), 1);
        assert_eq!(t.buttons[0].label, "Open");
    }

    #[test]
    fn a_picture_is_read_only_from_a_file_here() {
        let local = std::path::Path::new(r"C:\Users\a\AppData\Local");
        let file = |picture, app| picture_file(picture, app, local);
        assert_eq!(
            file("file:///C:/Users/a/face%20one.png", "x"),
            Some(r"C:\Users\a\face one.png".into())
        );
        assert_eq!(
            file(r"C:\Users\a\cover.png", "x"),
            Some(r"C:\Users\a\cover.png".into())
        );
        assert_eq!(
            file(
                "ms-appdata:///local/avatars/7.png",
                "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"
            ),
            Some(
                local
                    .join("Packages")
                    .join("5319275A.WhatsAppDesktop_cv1g1gvanyjgm")
                    .join("LocalState")
                    .join(r"avatars\7.png")
            )
        );
        for no in [
            "https://example.com/a.png",
            "http://example.com/a.png",
            "ms-appx:///Assets/logo.png",
            "ms-appdata:///local/../../secret.png",
            "ms-appdata:///local/a.png",
            r"\\server\share\a.png",
            "file://server/share/a.png",
            "a.png",
            "",
        ] {
            assert_eq!(file(no, "desktop.app"), None, "{no}");
        }
    }

    #[test]
    fn which_rows_show_and_what_an_app_is_called() {
        assert!(shows("toast", 0, 100));
        assert!(shows("toast", 101, 100));
        assert!(!shows("toast", 100, 100));
        assert!(!shows("tile", 0, 100));
        assert!(!shows("badge", 0, 100));
        assert_eq!(
            name_from_id(
                r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe"
            ),
            "powershell"
        );
        assert_eq!(
            name_from_id("5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"),
            "WhatsAppDesktop"
        );
        assert_eq!(
            name_from_id("Windows.Defender.SecurityCenter"),
            "SecurityCenter"
        );
        assert_eq!(name_from_id("Slack"), "Slack");
    }

    #[test]
    fn put_away_until_windows_lets_go_of_it() {
        let mut gone = PutAway::default();
        assert!(gone.add(7, 100));
        assert!(!gone.add(7, 100));
        gone.add(9, 300);
        assert!(gone.has(7, 100));
        // The same number at another time is another notification.
        assert!(!gone.has(7, 200));
        let kept = PutAway::parse(&gone.text());
        assert_eq!(kept, gone);
        assert_eq!(PutAway::parse("rubbish\n3\n4 x\n5 6\n").text(), "5 6\n");
        // Windows no longer holds 7: forgotten.
        assert!(gone.keep_only(&[(9, 300), (10, 400)]));
        assert!(!gone.has(7, 100));
        assert!(gone.has(9, 300));
        assert!(!gone.keep_only(&[(9, 300)]));
    }
}
