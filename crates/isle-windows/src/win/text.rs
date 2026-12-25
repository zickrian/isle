// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::cell::RefCell;
use std::collections::HashMap;

use windows::core::Result;

use super::graphics::Graphics;
use super::paint::{Format, Text};

/// A style of the island's words, named after the GNOME stylesheet's class. (Some are for pages still to come.)
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Style {
    /// `.isle-compact-time` (hanging), its AM or PM, and the day before it.
    Clock,
    ClockSmall,
    Date,
    /// `.isle-tab-label`, `.isle-header-date`, `.isle-header-time`, `.isle-header-meridiem`.
    Tab,
    HeaderDate,
    HeaderTime,
    HeaderMeridiem,
    /// `.isle-empty-title`, `.isle-empty-hint`.
    Title,
    Hint,
    /// `.isle-track-title`, `.isle-track-subtitle`, `.isle-time`.
    TrackTitle,
    TrackSubtitle,
    Time,
    /// `.isle-peek-title`, `.isle-peek-subtitle`, `.isle-peek-value`.
    PeekTitle,
    PeekSubtitle,
    PeekValue,
    /// `.isle-peek-level-text` and `.isle-peek-status`: a level's figure, a short state ("On").
    PeekLevel,
    /// `.isle-timer-time`, `.isle-timer-phase`, `.isle-stepper-name`, `.isle-stepper-value`,
    /// `.isle-start-pill-label`.
    TimerTime,
    TimerPhase,
    StepperName,
    StepperValue,
    StartLabel,
    /// The song's title and its artist in the clock's place (`.isle-compact-song`, the artist at weight 400).
    Song,
    SongArtist,
    /// The minutes left beside the closed island's ring (`.isle-compact-countdown`).
    Countdown,
    /// A call's name and its length (`.isle-call-name`, `-duration`): 17 px, bold.
    CallName,
    /// A small line of 12 px, 600: a section's name, a count (`.isle-section-title`, `.isle-notif-app`).
    Small,
    /// 12 px, 400: a row's quieter line.
    SmallQuiet,
    /// 13 px, 600 and 400: a row's title and its body (`.isle-notif-title`, `.isle-notif-body`).
    RowTitle,
    RowBody,
    /// 11 px, 500: a day's letter or number on a calendar, a time beside a row.
    Tiny,
    /// 13 px, 500: a calendar's day numbers (`.isle-cal-day`).
    Day,
    /// The Calendar page's own (`.isle-cal-*`), sized in pages/calendar.rs.
    Calendar(super::pages::calendar::Type),
    /// The Reminders page: `.isle-reminders-title`, `.isle-reminders-count`, `.isle-reminder-title` (and the
    /// `.isle-reminder-field` it becomes), `.isle-reminders-empty`.
    RemindersTitle,
    RemindersCount,
    ReminderTitle,
    RemindersEmpty,
    /// The Apps page's heading, its total, a row's name and time (`.isle-apps-heading`, `.isle-apps-total`,
    /// `.isle-apps-name`, `.isle-apps-time`), and a segmented control's word (`.isle-segment`).
    AppsHeading,
    AppsTotal,
    AppsName,
    AppsTime,
    Segment,
    /// A device's card: its name and its status ("Connected", "No battery info") (`.isle-device-name`,
    /// `.isle-device-status`); a touch smaller with three rows to the page.
    DeviceName,
    DeviceStatus,
    DeviceNameDense,
    DeviceStatusDense,
    /// A battery's figure inside it (bold), sized to where it shows.
    Battery(crate::battery::Place),
    /// The Usage page: `.isle-usage-name`, `.isle-usage-plan`, `.isle-usage-stamp` (and `.isle-usage-reset`,
    /// `.isle-usage-plan-plain`, all 11 px), `.isle-usage-window`, `.isle-usage-percent`, `.isle-usage-empty`.
    UsageName,
    UsagePlan,
    UsageSmall,
    UsageWindow,
    UsagePercent,
    UsageEmpty,
    UsageNameSmall,
    UsageWindowSmall,
    UsagePercentSmall,
    /// The lyrics: the player's column beside them (`.isle-side-title`, `.isle-side-artist`), what they say with no
    /// lines (`.isle-lyrics-state-title`, `.isle-lyrics-state-hint`), and a line (`.isle-lyric-line`, `.plain`).
    SideTitle,
    SideArtist,
    LyricsTitle,
    LyricsHint,
    Lyric,
    LyricPlain,
    /// The Notifications page's: `.isle-notifications-heading`, `.isle-notifications-dnd-text`,
    /// `.isle-notification-title`, `.isle-notification-body`, `.isle-notification-time`.
    NotificationsHeading,
    NotificationsNote,
    NotificationTitle,
    NotificationBody,
    NotificationTime,
    /// The word over the first card of a kind (`.isle-notification-caption`: 10 px, 700, 0.6 px apart).
    NotificationCaption,
    /// A small pill's word (`.isle-pill-small`, Clear's too: `.isle-notifications-clear`).
    PillSmall,
    /// 11 px, 500: a call's control's caption and its preview's hint (`.isle-call-control-label`,
    /// `.isle-call-hint`).
    Caption,
    /// An alert's button (`.isle-pill .isle-pill-small`: 12 px, 600, on every size), its answer said
    /// (`.isle-peek-answered-text`), and a command it asks about (`.isle-peek-code`: 12 px, monospace).
    PeekButton,
    PeekAnswered,
    PeekCode,
    /// The System page's figure ("42%"), and the name under a ring on its tiles (`.isle-home-tile-name`).
    SystemFigure,
    SystemTile,
}

/// The size (CSS px), weight and GNOME's letter-spacing (CSS px; drawn as `tracking` says) of `style`, at GNOME's
/// Standard size (Windows has only it).
fn spec(style: Style) -> (f64, f32, f64) {
    let (clock, tight) = (16.0, -0.15);
    let song = 13.5;
    match style {
        Style::Clock => (clock, 600.0, tight),
        Style::ClockSmall => (clock * 0.8, 600.0, 0.0),
        Style::Date => (clock, 500.0, tight),
        Style::Song => (song, 600.0, -0.1),
        Style::Countdown => (13.5, 600.0, -0.3),
        Style::CallName => (17.0, 700.0, -0.2),
        Style::SongArtist => (song, 400.0, -0.1),
        Style::Tab => (13.0, 600.0, 0.0),
        Style::HeaderDate => (13.0, 400.0, 0.0),
        Style::HeaderTime => (13.0, 600.0, 0.0),
        Style::HeaderMeridiem => (10.4, 600.0, 0.0),
        Style::Title => (15.0, 600.0, -0.1),
        Style::Hint => (12.0, 400.0, 0.0),
        Style::TrackTitle => (17.0, 600.0, -0.2),
        Style::TrackSubtitle => (13.0, 400.0, 0.0),
        Style::Time => (12.0, 500.0, 0.0),
        // An alert's: 14 and 13.
        Style::PeekTitle => (14.0, 600.0, 0.0),
        Style::PeekSubtitle => (13.0, 400.0, 0.0),
        Style::PeekValue => (18.0, 600.0, -0.4),
        Style::PeekLevel => (12.0, 600.0, 0.0),
        Style::TimerTime => (24.0, 600.0, -0.5),
        Style::TimerPhase => (12.0, 500.0, 0.0),
        Style::StepperName => (12.0, 500.0, 0.0),
        Style::StepperValue => (15.0, 600.0, -0.1),
        Style::StartLabel => (14.0, 600.0, 0.0),
        Style::Small => (12.0, 600.0, 0.0),
        Style::SmallQuiet => (12.0, 400.0, 0.0),
        Style::RowTitle => (13.0, 600.0, 0.0),
        Style::RowBody => (13.0, 400.0, 0.0),
        Style::Tiny => (11.0, 500.0, 0.0),
        Style::Day => (13.0, 500.0, 0.0),
        Style::Calendar(kind) => kind.spec(),
        Style::RemindersTitle => (14.0, 600.0, -0.1),
        Style::RemindersCount => (14.0, 600.0, -0.2),
        Style::ReminderTitle => (13.0, 400.0, 0.0),
        Style::RemindersEmpty => (13.0, 600.0, 0.0),
        Style::AppsHeading => (13.0, 600.0, 0.0),
        Style::AppsTotal => (11.0, 400.0, 0.0),
        Style::AppsName => (13.0, 400.0, 0.0),
        Style::AppsTime => (12.0, 400.0, 0.0),
        Style::Segment => (12.0, 600.0, 0.0),
        Style::DeviceName => (14.0, 600.0, 0.0),
        Style::DeviceStatus => (12.0, 400.0, 0.0),
        Style::DeviceNameDense => (13.0, 600.0, 0.0),
        Style::DeviceStatusDense => (11.0, 400.0, 0.0),
        Style::Battery(place) => (place.figure(), 700.0, 0.0),
        Style::UsageName => (15.0, 700.0, -0.2),
        Style::UsagePlan => (11.0, 600.0, 0.0),
        Style::UsageSmall => (11.0, 400.0, 0.0),
        Style::UsageWindow => (13.0, 600.0, 0.0),
        Style::UsagePercent => (13.0, 700.0, 0.0),
        Style::UsageEmpty => (12.0, 400.0, 0.0),
        Style::UsageNameSmall => (13.0, 600.0, 0.0),
        Style::UsageWindowSmall => (12.0, 600.0, 0.0),
        Style::UsagePercentSmall => (12.0, 700.0, 0.0),
        Style::SideTitle => (15.0, 700.0, -0.2),
        Style::SideArtist => (12.0, 400.0, 0.0),
        Style::LyricsTitle => (14.0, 600.0, 0.0),
        Style::LyricsHint => (12.0, 400.0, 0.0),
        Style::Lyric => (18.0, 700.0, -0.3),
        Style::LyricPlain => (14.0, 500.0, 0.0),
        Style::NotificationsHeading => (14.0, 600.0, -0.1),
        Style::NotificationsNote | Style::NotificationTime => (12.0, 400.0, 0.0),
        Style::NotificationCaption => (10.0, 700.0, 0.6),
        Style::NotificationTitle => (13.0, 600.0, 0.0),
        Style::NotificationBody => (13.0, 400.0, 0.0),
        Style::PillSmall => (12.0, 600.0, 0.0),
        Style::Caption => (11.0, 500.0, 0.0),
        Style::PeekButton => (12.0, 600.0, 0.0),
        Style::PeekAnswered => (12.0, 600.0, 0.0),
        Style::PeekCode => (12.0, 400.0, 0.0),
        Style::SystemFigure => (20.0, 600.0, -0.4),
        Style::SystemTile => (10.0, 500.0, 0.0),
    }
}

/// The letter-spacing `style` is drawn with (CSS px).
fn tracking(style: Style) -> f64 {
    let (size, _, gnome) = spec(style);
    if style == Style::NotificationCaption {
        gnome
    } else if size >= 20.0 {
        gnome / 2.0
    } else {
        0.0
    }
}

/// A line kept: its words, style, the width it was cut to or wrapped at (if any), and the most lines it may
/// take when wrapped (0: as many as it takes).
#[derive(PartialEq, Eq, Hash)]
struct Key {
    words: String,
    style: Style,
    width: Option<u64>,
    /// Over several lines, `width` wide; at most this many lines (none: all).
    wrap: bool,
    lines: u32,
}

/// Past this many lines kept, the oldest go (all at once: a page's lines are made again on its next frame).
const KEPT: usize = 400;

pub struct Texts {
    scale: f64,
    formats: RefCell<HashMap<Style, Format>>,
    lines: RefCell<HashMap<Key, Text>>,
}

impl Texts {
    pub fn new(scale: f64) -> Self {
        Self {
            scale,
            formats: RefCell::default(),
            lines: RefCell::default(),
        }
    }

    /// Drops cached DirectWrite text layouts when the island is closed and idle.
    pub fn trim(&self) {
        let mut lines = self.lines.borrow_mut();
        lines.clear();
        lines.shrink_to_fit();
    }

    fn format(&self, graphics: &Graphics, style: Style) -> Result<Format> {
        if let Some(format) = self.formats.borrow().get(&style) {
            return Ok(format.clone());
        }
        let (size, weight, _) = spec(style);
        let format =
            if style == Style::PeekCode {
                // GNOME's `monospace`: Windows 11's own (Cascadia Mono).
                unsafe {
                    graphics.write.CreateTextFormat(
                    windows::core::w!("Cascadia Mono"),
                    None,
                    &[windows::Win32::Graphics::DirectWrite::DWRITE_FONT_AXIS_VALUE {
                        axisTag: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_AXIS_TAG_WEIGHT,
                        value: weight,
                    }],
                    (size * self.scale) as f32,
                    graphics.locale(),
                )?
                }
            } else {
                graphics.text((size * self.scale) as f32, weight)?
            };
        self.formats.borrow_mut().insert(style, format.clone());
        Ok(format)
    }

    /// `words` in `style`, on one line.
    pub fn line(&self, graphics: &Graphics, words: &str, style: Style) -> Result<Text> {
        self.make(graphics, words, style, None, false)
    }

    /// `words` in `style`, cut short with "…" past `width` pixels.
    pub fn fitted(
        &self,
        graphics: &Graphics,
        words: &str,
        style: Style,
        width: f64,
    ) -> Result<Text> {
        self.make(graphics, words, style, Some(width.max(1.0)), false)
    }

    /// `words` in `style`, wrapped by word at `width` pixels (a word too long for a line broken where it must),
    /// on as many lines as it takes.
    pub fn wrapped(
        &self,
        graphics: &Graphics,
        words: &str,
        style: Style,
        width: f64,
    ) -> Result<Text> {
        self.make(graphics, words, style, Some(width.max(1.0)), true)
    }

    /// `words` in `style` on one line, laid out now and not kept: a field's words, new with each key.
    pub fn unkept(&self, graphics: &Graphics, words: &str, style: Style) -> Result<Text> {
        let format = self.format(graphics, style)?;
        Text::new(graphics, words, &format, tracking(style) * self.scale)
    }

    /// `words` in `style` wrapped by word at `width` pixels, laid out now and not kept (a field's words on more than
    /// one line), and how many lines that is.
    pub fn unkept_wrapped(
        &self,
        graphics: &Graphics,
        words: &str,
        style: Style,
        width: f64,
    ) -> Result<(Text, usize)> {
        let format = self.format(graphics, style)?;
        let spacing = tracking(style) * self.scale;
        let text = Text::wrapped(graphics, words, &format, spacing, width.max(1.0))?;
        let mut count = 0u32;
        let _ = unsafe { text.layout.GetLineMetrics(None, &mut count) };
        Ok((text, count.max(1) as usize))
    }

    /// `words` in `style`, wrapped to `width` pixels on at most `lines` lines, the last ending in "…" when there is
    /// more (a GNOME label that wraps by words, a word too long by its letters, and ellipsizes at its end).
    pub fn clamped(
        &self,
        graphics: &Graphics,
        words: &str,
        style: Style,
        width: f64,
        lines: u32,
    ) -> Result<Text> {
        let key = Key {
            words: words.to_owned(),
            style,
            width: Some(width.max(1.0).round() as u64),
            wrap: true,
            lines: lines.max(1),
        };
        if let Some(text) = self.lines.borrow().get(&key) {
            return Ok(text.clone());
        }
        let format = self.format(graphics, style)?;
        let spacing = tracking(style) * self.scale;
        let text = wrap(graphics, words, &format, spacing, width.max(1.0), key.lines)?;
        self.keep(key, &text);
        Ok(text)
    }

    fn keep(&self, key: Key, text: &Text) {
        let mut lines = self.lines.borrow_mut();
        if lines.len() >= KEPT {
            lines.clear();
        }
        lines.insert(key, text.clone());
    }

    /// `words` in `style` over as many lines as they take, `width` pixels wide, broken between words (or within
    /// one too long for a line), and how many lines that is.
    pub fn wrapped_lines(
        &self,
        graphics: &Graphics,
        words: &str,
        style: Style,
        width: f64,
    ) -> Result<(Text, usize)> {
        use windows::Win32::Graphics::DirectWrite::DWRITE_WORD_WRAPPING_EMERGENCY_BREAK;
        let key = Key {
            words: words.to_owned(),
            style,
            width: Some(width.max(1.0).round() as u64),
            wrap: true,
            lines: 0,
        };
        let kept = self.lines.borrow().get(&key).cloned();
        let text = match kept {
            Some(text) => text,
            None => {
                let format = self.format(graphics, style)?;
                let spacing = tracking(style) * self.scale;
                let mut text = Text::new(graphics, words, &format, spacing)?;
                unsafe {
                    text.layout.SetMaxWidth(width.max(1.0) as f32)?;
                    text.layout
                        .SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
                    let mut metrics = Default::default();
                    text.layout.GetMetrics(&mut metrics)?;
                    text.width = f64::from(metrics.widthIncludingTrailingWhitespace);
                    text.height = f64::from(metrics.height);
                }
                let mut lines = self.lines.borrow_mut();
                if lines.len() >= KEPT {
                    lines.clear();
                }
                lines.insert(key, text.clone());
                text
            }
        };
        let mut count = 0u32;
        let _ = unsafe { text.layout.GetLineMetrics(None, &mut count) };
        Ok((text, count.max(1) as usize))
    }

    fn make(
        &self,
        graphics: &Graphics,
        words: &str,
        style: Style,
        width: Option<f64>,
        wrap: bool,
    ) -> Result<Text> {
        let key = Key {
            words: words.to_owned(),
            style,
            width: width.map(|w| w.round() as u64),
            wrap,
            lines: 0,
        };
        if let Some(text) = self.lines.borrow().get(&key) {
            return Ok(text.clone());
        }
        let format = self.format(graphics, style)?;
        let spacing = tracking(style) * self.scale;
        let text = match width {
            Some(width) if wrap => Text::wrapped(graphics, words, &format, spacing, width)?,
            Some(width) => Text::fitted(graphics, words, &format, spacing, width)?,
            None => Text::new(graphics, words, &format, spacing)?,
        };
        self.keep(key, &text);
        Ok(text)
    }
}

/// `words` wrapped to `width` pixels, on at most `lines` lines: past them the layout ends where the last one does,
/// and DirectWrite ends that one in "…". Its height is its lines' (what shows); draw it clipped to that.
fn wrap(
    graphics: &Graphics,
    words: &str,
    format: &Format,
    spacing: f64,
    width: f64,
    lines: u32,
) -> Result<Text> {
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_LINE_METRICS, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
        DWRITE_TRIMMING_GRANULARITY_WORD, DWRITE_WORD_WRAPPING_EMERGENCY_BREAK, IDWriteTextLayout1,
    };
    use windows::core::Interface;
    let wide: Vec<u16> = words.encode_utf16().collect();
    unsafe {
        let layout: IDWriteTextLayout1 = graphics
            .write
            .CreateTextLayout(&wide, format, width as f32, 1e5)?
            .cast()?;
        layout.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
        if spacing != 0.0 {
            let half = (spacing / 2.0) as f32;
            layout.SetCharacterSpacing(
                half,
                half,
                0.0,
                DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: wide.len() as u32,
                },
            )?;
        }
        let mut count = 0u32;
        // Asked once for how many lines, then for them.
        let _ = layout.GetLineMetrics(None, &mut count);
        let mut metrics = vec![DWRITE_LINE_METRICS::default(); count.max(1) as usize];
        layout.GetLineMetrics(Some(&mut metrics), &mut count)?;
        let shown = (count.min(lines) as usize).min(metrics.len()).max(1);
        let height: f32 = metrics[..shown].iter().map(|m| m.height).sum();
        if count > lines {
            layout.SetMaxHeight(height + 0.5)?;
            let sign = graphics.write.CreateEllipsisTrimmingSign(&layout)?;
            // The last line ends after a whole word, then "…" (not "Pi…").
            layout.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_WORD,
                    ..Default::default()
                },
                &sign,
            )?;
        }
        let mut measured = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut measured)?;
        Ok(Text {
            layout,
            width: f64::from(measured.width).min(width),
            height: f64::from(height),
            baseline: f64::from(metrics[0].baseline),
        })
    }
}
