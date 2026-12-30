// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Current schema version for `workspaces.json`.
///
/// v1 profiles stored a flat `entries` list and a single `virtual_desktop` preference.
/// v2 introduces ordered `desktops` (workspace desktop groups with per-group apps/layouts) and
/// `final_desktop`. v1 files migrate automatically and losslessly on load.
pub const SCHEMA_VERSION: u32 = 2;
/// Hard safety caps to avoid unbounded config files or runaway launches.
pub const MAX_PROFILES: usize = 32;
pub const MAX_DESKTOPS_PER_PROFILE: usize = 12;
pub const MAX_ENTRIES_PER_PROFILE: usize = 64;
/// Minimum cooldown preventing accidental duplicate launches from rapid clicks.
pub const DUPLICATE_GUARD_MS: u64 = 1200;

/// Versioned persistence container for all saved workspace profiles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceConfig {
    pub version: u32,
    pub profiles: Vec<Profile>,
}

impl Default for WorkspaceConfig {
    fn default() -> Self {
        Self {
            version: SCHEMA_VERSION,
            profiles: Vec::new(),
        }
    }
}

/// A named workspace profile launched with a single click.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_icon")]
    pub icon: String,
    /// Ordered desktop groups executed in sequence during launch.
    #[serde(default)]
    pub desktops: Vec<DesktopGroup>,
    /// Which desktop should remain active once all groups finish launching.
    #[serde(default)]
    pub final_desktop: FinalDesktop,
    /// Legacy v1 fields retained solely for seamless deserialization/migration.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<Entry>,
    #[serde(default, skip_serializing_if = "is_default_vd")]
    pub virtual_desktop: VirtualDesktopPref,
}

fn default_icon() -> String {
    "isle-workspaces".into()
}

fn is_default_vd(v: &VirtualDesktopPref) -> bool {
    *v == VirtualDesktopPref::Current
}

impl Profile {
    /// Ensures v1 fields are migrated into `desktops` and that at least one group exists.
    pub fn normalize(&mut self) {
        if self.desktops.is_empty() {
            let mode = match &self.virtual_desktop {
                VirtualDesktopPref::Current => DesktopMode::Current,
                VirtualDesktopPref::Existing(guid) => DesktopMode::Existing(guid.clone()),
                VirtualDesktopPref::NewIfSupported => DesktopMode::New,
            };
            let entries = std::mem::take(&mut self.entries);
            self.desktops.push(DesktopGroup {
                id: "desk-1".into(),
                name: "Main".into(),
                mode,
                layout_preset: LayoutPreset::Custom,
                entries,
            });
            self.virtual_desktop = VirtualDesktopPref::Current;
        } else if !self.entries.is_empty() {
            // Defensive: fold any stray legacy entries into the first group.
            let extra = std::mem::take(&mut self.entries);
            self.desktops[0].entries.extend(extra);
        }
        self.desktops.truncate(MAX_DESKTOPS_PER_PROFILE);
        let mut total = 0usize;
        for group in &mut self.desktops {
            if group.name.trim().is_empty() {
                group.name = "Desktop".into();
            }
            let left = MAX_ENTRIES_PER_PROFILE.saturating_sub(total);
            group.entries.truncate(left);
            total += group.entries.len();
        }
        // Reset dangling final_desktop target if its group was removed.
        if let FinalDesktop::Group(ref id) = self.final_desktop
            && !self.desktops.iter().any(|g| &g.id == id)
        {
            self.final_desktop = FinalDesktop::StayOnLast;
        }
    }

    /// Total number of launchable entries across all desktop groups.
    pub fn total_entries(&self) -> usize {
        self.desktops.iter().map(|g| g.entries.len()).sum()
    }

    /// Compact subtitle displayed in the notch panel.
    pub fn summary_meta(&self) -> String {
        let items = self.total_entries();
        let item_word = if items == 1 { "item" } else { "items" };
        if self.desktops.len() > 1 {
            format!(
                "{} desktops \u{00b7} {items} {item_word}",
                self.desktops.len()
            )
        } else if let Some(badge) = self.desktops.first().and_then(|g| g.mode.badge()) {
            format!("{items} {item_word} \u{00b7} {badge}")
        } else {
            format!("{items} {item_word}")
        }
    }

    /// Human-readable preview of the entire workspace plan for the editor dialog.
    pub fn preview_text(&self) -> String {
        let mut out = format!("Workspace: {}\n", self.name);
        if self.desktops.is_empty() {
            out.push_str("(No desktop groups)\n");
            return out;
        }
        for (i, group) in self.desktops.iter().enumerate() {
            out.push_str(&format!(
                "\n{}. {} [{}]\n",
                i + 1,
                group.name,
                group.mode.label()
            ));
            if group.entries.is_empty() {
                out.push_str("   (empty)\n");
            } else {
                for entry in &group.entries {
                    let layout = entry
                        .layout
                        .as_ref()
                        .map(|l| format!(" @ {},{} {}x{}", l.x, l.y, l.width, l.height))
                        .unwrap_or_default();
                    out.push_str(&format!(
                        "   - [{}] {} ({}){}\n",
                        entry.kind.label(),
                        entry.label,
                        entry.window_policy().short_label(),
                        layout
                    ));
                }
            }
        }
        let final_label = match &self.final_desktop {
            FinalDesktop::StayOnLast => "Stay on last desktop".to_owned(),
            FinalDesktop::ReturnToInitial => "Return to initial desktop".to_owned(),
            FinalDesktop::Group(id) => self
                .desktops
                .iter()
                .find(|g| &g.id == id)
                .map(|g| format!("Switch to \u{201c}{}\u{201d}", g.name))
                .unwrap_or_else(|| "Stay on last desktop".to_owned()),
        };
        out.push_str(&format!("\nFinish: {final_label}"));
        out
    }
}

/// A workspace desktop group containing apps/links/files/folders assigned to one virtual desktop.
///
/// Note: `name` is a workspace label shown inside Isle; it does not imply Windows virtual desktops
/// were renamed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopGroup {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub mode: DesktopMode,
    #[serde(default)]
    pub layout_preset: LayoutPreset,
    #[serde(default)]
    pub entries: Vec<Entry>,
}

/// Visual layout arrangement preset for windows inside a `DesktopGroup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutPreset {
    Split,
    Grid,
    Maximized,
    #[default]
    Custom,
}

impl LayoutPreset {
    pub const ALL: [LayoutPreset; 4] = [Self::Split, Self::Grid, Self::Maximized, Self::Custom];

    pub fn label(self) -> &'static str {
        match self {
            Self::Split => "Split (1:1)",
            Self::Grid => "Grid (2\u{00d7}2)",
            Self::Maximized => "Maximized",
            Self::Custom => "Custom",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Split => "isle-layout-split",
            Self::Grid => "isle-layout-grid",
            Self::Maximized => "isle-layout-max",
            Self::Custom => "isle-layout-custom",
        }
    }
}

/// Resolution-independent window rectangle stored in `0.0..=1.0` work-area fractions
/// (serialized as integer basis points `0..=1000` for clean `Eq` + compact JSON).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedRect {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl NormalizedRect {
    pub const SCALE: f64 = 1000.0;

    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        let w = w.clamp(0.12, 1.0);
        let h = h.clamp(0.12, 1.0);
        let x = x.clamp(0.0, 1.0 - w);
        let y = y.clamp(0.0, 1.0 - h);
        Self {
            x: (x * Self::SCALE).round() as u16,
            y: (y * Self::SCALE).round() as u16,
            w: (w * Self::SCALE).round() as u16,
            h: (h * Self::SCALE).round() as u16,
        }
    }

    pub fn fx(self) -> f64 {
        f64::from(self.x.min(1000)) / Self::SCALE
    }
    pub fn fy(self) -> f64 {
        f64::from(self.y.min(1000)) / Self::SCALE
    }
    pub fn fw(self) -> f64 {
        f64::from(self.w.clamp(120, 1000)) / Self::SCALE
    }
    pub fn fh(self) -> f64 {
        f64::from(self.h.clamp(120, 1000)) / Self::SCALE
    }

    pub fn to_window_layout(self, monitor: &MonitorRect, state: WindowState) -> WindowLayout {
        let x = monitor.work_x + (f64::from(monitor.work_width) * self.fx()).round() as i32;
        let y = monitor.work_y + (f64::from(monitor.work_height) * self.fy()).round() as i32;
        let width = (f64::from(monitor.work_width) * self.fw())
            .round()
            .max(240.0) as i32;
        let height = (f64::from(monitor.work_height) * self.fh())
            .round()
            .max(180.0) as i32;
        WindowLayout {
            x,
            y,
            width,
            height,
            monitor: Some(MonitorRef {
                device: monitor.device.clone(),
                index: monitor.index,
                width: monitor.width,
                height: monitor.height,
            }),
            state,
            dpi: monitor.dpi,
        }
    }

    pub fn from_window_layout(layout: &WindowLayout, monitor: &MonitorRect) -> Self {
        let mw = f64::from(monitor.work_width.max(1));
        let mh = f64::from(monitor.work_height.max(1));
        Self::new(
            f64::from(layout.x - monitor.work_x) / mw,
            f64::from(layout.y - monitor.work_y) / mh,
            f64::from(layout.width) / mw,
            f64::from(layout.height) / mh,
        )
    }
}

/// Computes normalized window rects for `count` entries according to `preset`.
pub fn apply_preset(preset: LayoutPreset, count: usize) -> Vec<NormalizedRect> {
    if count == 0 {
        return Vec::new();
    }
    match preset {
        LayoutPreset::Maximized => (0..count)
            .map(|_| NormalizedRect::new(0.0, 0.0, 1.0, 1.0))
            .collect(),
        LayoutPreset::Split => {
            if count == 1 {
                return vec![NormalizedRect::new(0.0, 0.0, 1.0, 1.0)];
            }
            let gap = 0.012;
            let col_w = (1.0 - gap * (count as f64 - 1.0)) / count as f64;
            let col_w = col_w.max(0.18);
            (0..count)
                .map(|i| {
                    let x = (i as f64 * (col_w + gap)).min(1.0 - col_w);
                    NormalizedRect::new(x, 0.0, col_w, 1.0)
                })
                .collect()
        }
        LayoutPreset::Grid => {
            let cols = (count as f64).sqrt().ceil().max(1.0) as usize;
            let rows = count.div_ceil(cols).max(1);
            let gap = 0.012;
            let cw = (1.0 - gap * (cols as f64 - 1.0)) / cols as f64;
            let ch = (1.0 - gap * (rows as f64 - 1.0)) / rows as f64;
            (0..count)
                .map(|i| {
                    let c = i % cols;
                    let r = i / cols;
                    NormalizedRect::new(c as f64 * (cw + gap), r as f64 * (ch + gap), cw, ch)
                })
                .collect()
        }
        LayoutPreset::Custom => (0..count)
            .map(|i| {
                let offset = (i % 5) as f64 * 0.05;
                NormalizedRect::new(0.06 + offset, 0.06 + offset, 0.62, 0.72)
            })
            .collect(),
    }
}

/// How Isle selects or creates the Windows virtual desktop for a `DesktopGroup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum DesktopMode {
    /// Reuse the currently active desktop.
    #[default]
    Current,
    /// Create and switch to a new virtual desktop via `Win + Ctrl + D`.
    New,
    /// Navigate/move to a previously captured desktop GUID (best-effort via `IVirtualDesktopManager`).
    Existing(String),
    /// Switch to the next virtual desktop via `Win + Ctrl + Right`.
    Next,
    /// Switch to the previous virtual desktop via `Win + Ctrl + Left`.
    Previous,
}

impl DesktopMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Current => "Current desktop",
            Self::New => "New desktop (Win+Ctrl+D)",
            Self::Existing(_) => "Saved desktop (best-effort)",
            Self::Next => "Next desktop (Win+Ctrl+Right)",
            Self::Previous => "Previous desktop (Win+Ctrl+Left)",
        }
    }

    pub fn badge(&self) -> Option<&'static str> {
        match self {
            Self::Current => None,
            Self::New => Some("New desktop"),
            Self::Existing(_) => Some("Saved desktop"),
            Self::Next => Some("Next desktop"),
            Self::Previous => Some("Prev desktop"),
        }
    }

    #[allow(dead_code)]
    pub fn choice_index(&self) -> usize {
        match self {
            Self::Current => 0,
            Self::New => 1,
            Self::Existing(_) => 2,
            Self::Next => 3,
            Self::Previous => 4,
        }
    }
}

/// Which virtual desktop to activate after launching all desktop groups.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum FinalDesktop {
    /// Leave focus on the last desktop group that ran.
    #[default]
    StayOnLast,
    /// Return to the desktop that was active when the launch started (best-effort).
    ReturnToInitial,
    /// Switch to the named desktop group (best-effort via tracked relative steps).
    Group(String),
}

/// Legacy v1 virtual desktop preference (kept only for reading v1 files).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "mode", content = "value", rename_all = "snake_case")]
pub enum VirtualDesktopPref {
    #[default]
    Current,
    Existing(String),
    NewIfSupported,
}

/// Built-in Windows virtual desktop keyboard shortcuts sent via `SendInput`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopShortcut {
    CreateNew,
    SwitchRight,
    SwitchLeft,
}

/// One synthetic key event (virtual-key code and whether it is a key-up).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyStep {
    pub vk: u16,
    pub up: bool,
}

/// Standard Win32 virtual-key codes used in virtual desktop shortcut sequences.
pub const VK_LWIN_CODE: u16 = 0x5B;
pub const VK_LCONTROL_CODE: u16 = 0xA2;
pub const VK_D_CODE: u16 = 0x44;
pub const VK_LEFT_CODE: u16 = 0x25;
pub const VK_RIGHT_CODE: u16 = 0x27;

impl DesktopShortcut {
    pub fn action_vk(self) -> u16 {
        match self {
            Self::CreateNew => VK_D_CODE,
            Self::SwitchRight => VK_RIGHT_CODE,
            Self::SwitchLeft => VK_LEFT_CODE,
        }
    }

    /// Generates a balanced press/release sequence (modifiers down, key down, key up, modifiers up in LIFO order).
    pub fn key_sequence(self) -> [KeyStep; 6] {
        let key = self.action_vk();
        [
            KeyStep {
                vk: VK_LWIN_CODE,
                up: false,
            },
            KeyStep {
                vk: VK_LCONTROL_CODE,
                up: false,
            },
            KeyStep { vk: key, up: false },
            KeyStep { vk: key, up: true },
            KeyStep {
                vk: VK_LCONTROL_CODE,
                up: true,
            },
            KeyStep {
                vk: VK_LWIN_CODE,
                up: true,
            },
        ]
    }
}

/// Per-entry handling when an application window is already open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WindowPolicy {
    /// Reuse existing window, attempt to move to this group's desktop, and apply layout.
    #[default]
    ReuseAndMove,
    /// Reuse existing window in place (focus & arrange without moving desktops).
    ReuseInPlace,
    /// Always launch a new window when the target supports multiple windows.
    LaunchNew,
    /// Skip launching/moving if an existing window is already close to its saved layout.
    SkipIfPositioned,
}

impl WindowPolicy {
    pub const ALL: [WindowPolicy; 4] = [
        Self::ReuseAndMove,
        Self::ReuseInPlace,
        Self::LaunchNew,
        Self::SkipIfPositioned,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ReuseAndMove => "Reuse & move to desktop",
            Self::ReuseInPlace => "Reuse in place",
            Self::LaunchNew => "Launch new window",
            Self::SkipIfPositioned => "Skip if positioned",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::ReuseAndMove => "reuse+move",
            Self::ReuseInPlace => "reuse",
            Self::LaunchNew => "new",
            Self::SkipIfPositioned => "skip if placed",
        }
    }

    pub fn from_index(idx: usize) -> Self {
        Self::ALL.get(idx).copied().unwrap_or(Self::ReuseAndMove)
    }
}

/// Kind of item launched as part of a workspace profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    #[default]
    App,
    Executable,
    Url,
    File,
    Folder,
}

impl EntryKind {
    #[allow(dead_code)]
    pub const ALL: [EntryKind; 5] = [
        Self::App,
        Self::Executable,
        Self::Url,
        Self::File,
        Self::Folder,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::App => "App",
            Self::Executable => "Executable",
            Self::Url => "Website",
            Self::File => "File",
            Self::Folder => "Folder",
        }
    }

    #[allow(dead_code)]
    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or(Self::App)
    }
}

/// One launchable entry inside a workspace desktop group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub label: String,
    pub kind: EntryKind,
    pub target: String,
    #[serde(default)]
    pub args: String,
    /// Legacy v1 flag kept for backward compatibility.
    #[serde(default = "default_true")]
    pub reuse_window: bool,
    /// Explicit v2 policy; when `None`, derives from `reuse_window`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<WindowPolicy>,
    #[serde(default)]
    pub layout: Option<WindowLayout>,
    /// Resolution-independent layout (`0..=1000` fractions of work area); overrides `layout`
    /// coordinates when projected onto a live monitor at launch time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normalized: Option<NormalizedRect>,
}

impl Entry {
    /// Returns the window layout projected onto `monitor` if normalized coordinates exist,
    /// otherwise returns the saved pixel `layout`.
    pub fn effective_layout(&self, monitors: &[MonitorRect]) -> Option<WindowLayout> {
        if let Some(norm) = self.normalized
            && let Some(mon) = self
                .layout
                .as_ref()
                .and_then(|l| l.monitor.as_ref())
                .and_then(|m| {
                    monitors
                        .iter()
                        .find(|live| !m.device.is_empty() && live.device == m.device)
                        .or_else(|| monitors.get(m.index))
                })
                .or_else(|| monitors.iter().find(|m| m.primary))
                .or_else(|| monitors.first())
        {
            let state = self
                .layout
                .as_ref()
                .map_or(WindowState::Normal, |l| l.state);
            return Some(norm.to_window_layout(mon, state));
        }
        self.layout.clone()
    }
    pub fn window_policy(&self) -> WindowPolicy {
        self.policy.unwrap_or(if self.reuse_window {
            WindowPolicy::ReuseAndMove
        } else {
            WindowPolicy::LaunchNew
        })
    }
}

fn default_true() -> bool {
    true
}

/// Saved window geometry, monitor affinity, and DPI context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowLayout {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    #[serde(default)]
    pub monitor: Option<MonitorRef>,
    #[serde(default)]
    pub state: WindowState,
    #[serde(default = "default_dpi")]
    pub dpi: u32,
}

fn default_dpi() -> u32 {
    96
}

/// Desired window state when restoring layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WindowState {
    #[default]
    Normal,
    Maximized,
    Minimized,
}

/// Monitor identity saved with a layout so fallback matching works across reconnects or resolution changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorRef {
    #[serde(default)]
    pub device: String,
    #[serde(default)]
    pub index: usize,
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
}

/// Live monitor geometry & DPI queried from Windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorRect {
    pub device: String,
    pub index: usize,
    pub primary: bool,
    pub work_x: i32,
    pub work_y: i32,
    pub work_width: i32,
    pub work_height: i32,
    pub width: i32,
    pub height: i32,
    pub dpi: u32,
}

/// Resolved destination rectangle ready to pass to `SetWindowPos`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedLayout {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub state: WindowState,
    pub fell_back: bool,
}

/// Outcome of attempting to create or switch to a virtual desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransitionOutcome {
    Verified,
    Uncertain(String),
    Failed(String),
}

impl TransitionOutcome {
    /// Safety gate: if creating a new desktop fails or cannot be verified, stop blind creation
    /// to avoid spawning orphaned virtual desktops.
    pub fn should_halt_new_desktops(&self, mode: &DesktopMode) -> bool {
        matches!(mode, DesktopMode::New) && matches!(self, Self::Failed(_) | Self::Uncertain(_))
    }
}

/// Deterministic execution step generated by `build_execution_plan`.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutionPhase {
    RecordInitialContext,
    PrepareDesktop {
        group_index: usize,
        group_name: String,
        mode: DesktopMode,
    },
    ExecuteEntry {
        group_index: usize,
        entry_label: String,
    },
    ActivateFinalDesktop,
    Complete,
}

/// Builds the ordered execution plan for a normalized profile.
#[cfg_attr(not(test), allow(dead_code))]
pub fn build_execution_plan(profile: &Profile) -> Vec<ExecutionPhase> {
    let mut plan = vec![ExecutionPhase::RecordInitialContext];
    for (gi, group) in profile.desktops.iter().enumerate() {
        plan.push(ExecutionPhase::PrepareDesktop {
            group_index: gi,
            group_name: group.name.clone(),
            mode: group.mode.clone(),
        });
        for entry in &group.entries {
            plan.push(ExecutionPhase::ExecuteEntry {
                group_index: gi,
                entry_label: entry.label.clone(),
            });
        }
    }
    if !matches!(profile.final_desktop, FinalDesktop::StayOnLast) {
        plan.push(ExecutionPhase::ActivateFinalDesktop);
    }
    plan.push(ExecutionPhase::Complete);
    plan
}

/// Prevents accidental duplicate launches from rapid repeated clicks.
#[derive(Debug, Default)]
pub struct LaunchGuard {
    active: Option<String>,
    last_started: Option<(String, Instant)>,
}

impl LaunchGuard {
    pub fn try_begin(&mut self, profile_id: &str, now: Instant) -> bool {
        if self.active.is_some() {
            return false;
        }
        if let Some((last, at)) = &self.last_started
            && last == profile_id
            && now.duration_since(*at) < Duration::from_millis(DUPLICATE_GUARD_MS)
        {
            return false;
        }
        self.active = Some(profile_id.to_owned());
        self.last_started = Some((profile_id.to_owned(), now));
        true
    }

    pub fn finish(&mut self) {
        self.active = None;
    }
}

/// Live status reported back from the launcher worker thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchProgress {
    pub profile_id: String,
    pub profile_name: String,
    pub desktop_index: usize,
    pub desktop_total: usize,
    pub desktop_name: String,
    pub done: usize,
    pub total: usize,
    pub current: String,
}

/// Outcome of launching one workspace profile.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LaunchSummary {
    pub profile_name: String,
    pub desktops_prepared: usize,
    pub desktops_uncertain: usize,
    pub launched: usize,
    pub reused: usize,
    pub skipped: usize,
    pub placed: usize,
    pub failed: Vec<String>,
    pub notes: Vec<String>,
    pub cancelled: bool,
}

impl LaunchSummary {
    pub fn is_clean(&self) -> bool {
        self.failed.is_empty() && self.desktops_uncertain == 0 && !self.cancelled
    }

    pub fn title(&self) -> String {
        if self.cancelled {
            format!("{} cancelled", self.profile_name)
        } else if !self.failed.is_empty() || self.desktops_uncertain > 0 {
            format!("{} partially ready", self.profile_name)
        } else {
            format!("{} ready", self.profile_name)
        }
    }

    pub fn subtitle(&self) -> String {
        let mut parts = Vec::new();
        if self.desktops_prepared > 1 {
            parts.push(format!("{} desktops", self.desktops_prepared));
        }
        if self.launched > 0 {
            parts.push(format!("{} opened", self.launched));
        }
        if self.reused > 0 {
            parts.push(format!("{} reused", self.reused));
        }
        if self.skipped > 0 {
            parts.push(format!("{} skipped", self.skipped));
        }
        if self.placed > 0 {
            parts.push(format!("{} arranged", self.placed));
        }
        if self.desktops_uncertain > 0 {
            parts.push(format!("{} desktop uncertain", self.desktops_uncertain));
        }
        if !self.failed.is_empty() {
            parts.push(format!("{} failed", self.failed.len()));
        }
        if parts.is_empty() {
            if self.cancelled {
                "Stopped before opening any items".into()
            } else {
                "No entries in this workspace".into()
            }
        } else if let Some(note) = self.notes.first() {
            format!("{} \u{00b7} {note}", parts.join(", "))
        } else {
            parts.join(", ")
        }
    }
}

/// Checks if a live window rect is already close enough to a resolved layout (within tolerance px).
pub fn is_close_to_layout(current: (i32, i32, i32, i32), target: ResolvedLayout, tol: i32) -> bool {
    (current.0 - target.x).abs() <= tol
        && (current.1 - target.y).abs() <= tol
        && (current.2 - target.width).abs() <= tol
        && (current.3 - target.height).abs() <= tol
}

/// Computes relative left/right shortcut steps needed to go from `current_offset` to `target_offset`.
pub fn relative_desktop_steps(current_offset: isize, target_offset: isize) -> Vec<DesktopShortcut> {
    let delta = target_offset - current_offset;
    let count = delta.unsigned_abs().min(MAX_DESKTOPS_PER_PROFILE);
    let step = if delta > 0 {
        DesktopShortcut::SwitchRight
    } else {
        DesktopShortcut::SwitchLeft
    };
    vec![step; count]
}

/// Window metadata evaluated when capturing the user's current desktop.
#[derive(Debug, Clone, Copy)]
pub struct CaptureCandidate<'a> {
    pub pid: u32,
    pub own_pid: u32,
    pub visible: bool,
    pub cloaked: bool,
    pub is_shell: bool,
    pub is_tool: bool,
    pub is_owned: bool,
    pub is_app_window: bool,
    pub class_name: &'a str,
    pub title: &'a str,
}

const EXCLUDED_CLASSES: [&str; 12] = [
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Progman",
    "WorkerW",
    "NotifyIconOverflowWindow",
    "Windows.UI.Core.CoreWindow",
    "ForegroundStaging",
    "MultitaskingViewFrame",
    "tooltips_class32",
    "#32768",
    "IsleIsland",
    "IsleIslandCopy",
];

pub fn should_capture_window(c: CaptureCandidate<'_>) -> bool {
    if c.pid == 0 || c.pid == c.own_pid {
        return false;
    }
    if !c.visible || c.cloaked || c.is_shell {
        return false;
    }
    if (c.is_tool || c.is_owned) && !c.is_app_window {
        return false;
    }
    if c.title.trim().is_empty() {
        return false;
    }
    !EXCLUDED_CLASSES
        .iter()
        .any(|cls| c.class_name.eq_ignore_ascii_case(cls))
}

pub fn validate_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL cannot be empty".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return Err("Website URLs must start with http:// or https://".into());
    }
    let rest = if lower.starts_with("https://") {
        &trimmed[8..]
    } else {
        &trimmed[7..]
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() || host.contains(char::is_whitespace) {
        return Err("Enter a valid website address".into());
    }
    Ok(trimmed.to_owned())
}

pub fn validate_entry(entry: &Entry) -> Result<(), String> {
    if entry.label.trim().is_empty() {
        return Err("Entry name cannot be empty".into());
    }
    if entry.target.trim().is_empty() {
        return Err(format!(
            "“{}” has no target path or URL",
            entry.label.trim()
        ));
    }
    match entry.kind {
        EntryKind::Url => {
            validate_url(&entry.target)?;
        }
        EntryKind::Executable | EntryKind::File => {
            let path = Path::new(entry.target.trim());
            if !path.is_file() {
                return Err(format!(
                    "File not found for “{}”: {}",
                    entry.label.trim(),
                    entry.target.trim()
                ));
            }
        }
        EntryKind::Folder => {
            let path = Path::new(entry.target.trim());
            if !path.is_dir() {
                return Err(format!(
                    "Folder not found for “{}”: {}",
                    entry.label.trim(),
                    entry.target.trim()
                ));
            }
        }
        EntryKind::App => {
            if entry.target.trim().contains(['\r', '\n', '\0']) {
                return Err(format!("Invalid app target for “{}”", entry.label.trim()));
            }
        }
    }
    Ok(())
}

pub fn pick_monitor<'a>(
    saved: Option<&MonitorRef>,
    monitors: &'a [MonitorRect],
) -> Option<(&'a MonitorRect, bool)> {
    if monitors.is_empty() {
        return None;
    }
    if let Some(pref) = saved {
        if !pref.device.is_empty()
            && let Some(m) = monitors.iter().find(|m| m.device == pref.device)
        {
            let res_changed = m.width != pref.width || m.height != pref.height;
            return Some((m, res_changed));
        }
        if let Some(m) = monitors.iter().find(|m| m.index == pref.index) {
            return Some((m, true));
        }
    }
    let primary = monitors.iter().find(|m| m.primary).unwrap_or(&monitors[0]);
    Some((primary, saved.is_some()))
}

pub fn resolve_layout(saved: &WindowLayout, monitors: &[MonitorRect]) -> Option<ResolvedLayout> {
    let (monitor, mut fell_back) = pick_monitor(saved.monitor.as_ref(), monitors)?;
    let saved_dpi = saved.dpi.clamp(72, 480) as f64;
    let target_dpi = monitor.dpi.clamp(72, 480) as f64;
    let scale = target_dpi / saved_dpi;
    if (scale - 1.0).abs() > 0.01 {
        fell_back = true;
    }
    let min_w = 240.min(monitor.work_width.max(1));
    let min_h = 160.min(monitor.work_height.max(1));
    let raw_w = (saved.width as f64 * scale).round() as i32;
    let raw_h = (saved.height as f64 * scale).round() as i32;
    let width = raw_w.clamp(min_w, monitor.work_width.max(min_w));
    let height = raw_h.clamp(min_h, monitor.work_height.max(min_h));
    if width != raw_w || height != raw_h {
        fell_back = true;
    }

    let max_x = monitor.work_x + (monitor.work_width - width).max(0);
    let max_y = monitor.work_y + (monitor.work_height - height).max(0);
    let (cand_x, cand_y) = if fell_back
        && saved
            .monitor
            .as_ref()
            .is_some_and(|m| m.device != monitor.device)
    {
        (
            monitor.work_x + (monitor.work_width - width).max(0) / 2,
            monitor.work_y + (monitor.work_height - height).max(0) / 2,
        )
    } else {
        (saved.x, saved.y)
    };
    let x = cand_x.clamp(monitor.work_x, max_x);
    let y = cand_y.clamp(monitor.work_y, max_y);
    if x != cand_x || y != cand_y {
        fell_back = true;
    }
    Some(ResolvedLayout {
        x,
        y,
        width,
        height,
        state: saved.state,
        fell_back,
    })
}

pub fn parse_guid_parts(raw: &str) -> Option<[u8; 16]> {
    let hex: String = raw
        .trim()
        .trim_matches(|c| c == '{' || c == '}')
        .chars()
        .filter(|&c| c != '-')
        .collect();
    if hex.len() != 32 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0u8; 16];
    for (i, slot) in bytes.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(bytes)
}

pub fn next_id(prefix: &str, existing: &[&str]) -> String {
    for n in 1..10_000 {
        let candidate = format!("{prefix}-{n}");
        if !existing.contains(&candidate.as_str()) {
            return candidate;
        }
    }
    format!("{prefix}-x")
}

#[allow(dead_code)]
impl WorkspaceConfig {
    /// Parses v1 or v2 JSON and migrates all profiles cleanly to v2.
    pub fn parse(text: &str) -> Self {
        let trimmed = text.strip_prefix('\u{feff}').unwrap_or(text);
        let Ok(mut cfg) = serde_json::from_str::<Self>(trimmed) else {
            return Self::default();
        };
        cfg.version = SCHEMA_VERSION;
        cfg.profiles.truncate(MAX_PROFILES);
        for profile in &mut cfg.profiles {
            profile.normalize();
        }
        cfg
    }

    pub fn load(path: &Path) -> (Self, bool) {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return (Self::default(), true);
            }
            Err(_) => return (Self::default(), false),
        };
        let text = String::from_utf8_lossy(&bytes);
        let whole = matches!(text, std::borrow::Cow::Borrowed(_))
            && (text.trim().is_empty()
                || serde_json::from_str::<Self>(text.strip_prefix('\u{feff}').unwrap_or(&text))
                    .is_ok());
        if !whole {
            let aside = path.with_extension("json.unreadable");
            let _ = std::fs::write(aside, &bytes);
            crate::report::trouble(
                "workspaces.json couldn\u{2019}t be read; kept aside as workspaces.json.unreadable",
            );
        }
        (Self::parse(&text), true)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        use std::io::Write;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension("json.new");
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)
    }

    pub fn create_profile(&mut self, name: &str) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Workspace name cannot be empty".into());
        }
        if self.profiles.len() >= MAX_PROFILES {
            return Err(format!("You can save at most {MAX_PROFILES} workspaces"));
        }
        let existing: Vec<&str> = self.profiles.iter().map(|p| p.id.as_str()).collect();
        let id = next_id("ws", &existing);
        self.profiles.push(Profile {
            id: id.clone(),
            name: name.to_owned(),
            description: String::new(),
            icon: default_icon(),
            desktops: vec![DesktopGroup {
                id: "desk-1".into(),
                name: "Main".into(),
                mode: DesktopMode::Current,
                layout_preset: LayoutPreset::Custom,
                entries: Vec::new(),
            }],
            final_desktop: FinalDesktop::StayOnLast,
            entries: Vec::new(),
            virtual_desktop: VirtualDesktopPref::Current,
        });
        Ok(id)
    }

    pub fn rename_profile(&mut self, id: &str, new_name: &str) -> Result<(), String> {
        let new_name = new_name.trim();
        if new_name.is_empty() {
            return Err("Workspace name cannot be empty".into());
        }
        let profile = self
            .profiles
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or("Workspace not found")?;
        profile.name = new_name.to_owned();
        Ok(())
    }

    pub fn delete_profile(&mut self, id: &str) -> bool {
        let before = self.profiles.len();
        self.profiles.retain(|p| p.id != id);
        self.profiles.len() != before
    }

    pub fn profile_mut(&mut self, id: &str) -> Option<&mut Profile> {
        self.profiles.iter_mut().find(|p| p.id == id)
    }

    pub fn add_desktop(
        &mut self,
        profile_id: &str,
        name: &str,
        mode: DesktopMode,
    ) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Desktop group name cannot be empty".into());
        }
        let profile = self.profile_mut(profile_id).ok_or("Workspace not found")?;
        if profile.desktops.len() >= MAX_DESKTOPS_PER_PROFILE {
            return Err(format!(
                "A workspace can hold at most {MAX_DESKTOPS_PER_PROFILE} desktop groups"
            ));
        }
        let existing: Vec<&str> = profile.desktops.iter().map(|g| g.id.as_str()).collect();
        let id = next_id("desk", &existing);
        profile.desktops.push(DesktopGroup {
            id: id.clone(),
            name: name.to_owned(),
            mode,
            layout_preset: LayoutPreset::Custom,
            entries: Vec::new(),
        });
        Ok(id)
    }

    pub fn rename_desktop(
        &mut self,
        profile_id: &str,
        group_id: &str,
        new_name: &str,
    ) -> Result<(), String> {
        let new_name = new_name.trim();
        if new_name.is_empty() {
            return Err("Desktop group name cannot be empty".into());
        }
        let profile = self.profile_mut(profile_id).ok_or("Workspace not found")?;
        let group = profile
            .desktops
            .iter_mut()
            .find(|g| g.id == group_id)
            .ok_or("Desktop group not found")?;
        group.name = new_name.to_owned();
        Ok(())
    }

    pub fn remove_desktop(&mut self, profile_id: &str, group_id: &str) -> Result<(), String> {
        let profile = self.profile_mut(profile_id).ok_or("Workspace not found")?;
        if profile.desktops.len() <= 1 {
            return Err("A workspace needs at least one desktop group".into());
        }
        let before = profile.desktops.len();
        profile.desktops.retain(|g| g.id != group_id);
        if profile.desktops.len() == before {
            return Err("Desktop group not found".into());
        }
        if matches!(&profile.final_desktop, FinalDesktop::Group(id) if id == group_id) {
            profile.final_desktop = FinalDesktop::StayOnLast;
        }
        Ok(())
    }

    pub fn move_desktop(&mut self, profile_id: &str, group_id: &str, delta: i32) -> bool {
        let Some(profile) = self.profile_mut(profile_id) else {
            return false;
        };
        let Some(from) = profile.desktops.iter().position(|g| g.id == group_id) else {
            return false;
        };
        let to = from as i32 + delta;
        if to < 0 || (to as usize) >= profile.desktops.len() {
            return false;
        }
        profile.desktops.swap(from, to as usize);
        true
    }

    pub fn add_entry_to_desktop(
        &mut self,
        profile_id: &str,
        group_id: &str,
        mut entry: Entry,
    ) -> Result<String, String> {
        let profile = self.profile_mut(profile_id).ok_or("Workspace not found")?;
        if profile.total_entries() >= MAX_ENTRIES_PER_PROFILE {
            return Err(format!(
                "A workspace can hold at most {MAX_ENTRIES_PER_PROFILE} items"
            ));
        }
        let existing: Vec<String> = profile
            .desktops
            .iter()
            .flat_map(|g| g.entries.iter().map(|e| e.id.clone()))
            .collect();
        let refs: Vec<&str> = existing.iter().map(String::as_str).collect();
        let group = profile
            .desktops
            .iter_mut()
            .find(|g| g.id == group_id)
            .ok_or("Desktop group not found")?;
        if entry.id.trim().is_empty() || refs.contains(&entry.id.as_str()) {
            entry.id = next_id("item", &refs);
        }
        let id = entry.id.clone();
        group.entries.push(entry);
        Ok(id)
    }

    pub fn remove_entry_from_desktop(
        &mut self,
        profile_id: &str,
        group_id: &str,
        entry_id: &str,
    ) -> bool {
        let Some(profile) = self.profile_mut(profile_id) else {
            return false;
        };
        let Some(group) = profile.desktops.iter_mut().find(|g| g.id == group_id) else {
            return false;
        };
        let before = group.entries.len();
        group.entries.retain(|e| e.id != entry_id);
        group.entries.len() != before
    }

    pub fn move_entry_in_desktop(
        &mut self,
        profile_id: &str,
        group_id: &str,
        entry_id: &str,
        delta: i32,
    ) -> bool {
        let Some(profile) = self.profile_mut(profile_id) else {
            return false;
        };
        let Some(group) = profile.desktops.iter_mut().find(|g| g.id == group_id) else {
            return false;
        };
        let Some(from) = group.entries.iter().position(|e| e.id == entry_id) else {
            return false;
        };
        let to = from as i32 + delta;
        if to < 0 || (to as usize) >= group.entries.len() {
            return false;
        }
        group.entries.swap(from, to as usize);
        true
    }

    /// Moves an entry cleanly from one desktop group to another within the same profile.
    pub fn transfer_entry(
        &mut self,
        profile_id: &str,
        from_group_id: &str,
        to_group_id: &str,
        entry_id: &str,
    ) -> Result<(), String> {
        if from_group_id == to_group_id {
            return Ok(());
        }
        let profile = self.profile_mut(profile_id).ok_or("Workspace not found")?;
        if !profile.desktops.iter().any(|g| g.id == to_group_id) {
            return Err("Destination desktop group not found".into());
        }
        let from_group = profile
            .desktops
            .iter_mut()
            .find(|g| g.id == from_group_id)
            .ok_or("Source desktop group not found")?;
        let pos = from_group
            .entries
            .iter()
            .position(|e| e.id == entry_id)
            .ok_or("Entry not found")?;
        let entry = from_group.entries.remove(pos);
        if let Some(dest) = profile.desktops.iter_mut().find(|g| g.id == to_group_id) {
            dest.entries.push(entry);
        }
        Ok(())
    }
}

/// Checks if a running window's names or title match a workspace entry for reuse.
pub fn matches_window(entry: &Entry, window_names: &[String], window_title: &str) -> bool {
    let needle = crate::desk::squash(&entry.label);
    let target_stem = Path::new(&entry.target)
        .file_stem()
        .map(|s| crate::desk::squash(&s.to_string_lossy()))
        .unwrap_or_default();
    match entry.kind {
        EntryKind::App | EntryKind::Executable => {
            if !target_stem.is_empty()
                && window_names
                    .iter()
                    .any(|n| crate::desk::squash(n) == target_stem)
            {
                return true;
            }
            if crate::desk::pick(&entry.label, std::slice::from_ref(&window_names.to_vec()))
                .is_some()
            {
                return true;
            }
            needle.len() >= 4 && crate::desk::squash(window_title).contains(&needle)
        }
        EntryKind::Folder => {
            let folder_name = Path::new(&entry.target)
                .file_name()
                .map(|s| crate::desk::squash(&s.to_string_lossy()))
                .unwrap_or_default();
            window_names
                .iter()
                .any(|n| crate::desk::squash(n).contains("fileexplorer"))
                && !folder_name.is_empty()
                && crate::desk::squash(window_title).contains(&folder_name)
        }
        EntryKind::Url | EntryKind::File => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entry(label: &str, kind: EntryKind, target: &str) -> Entry {
        Entry {
            id: String::new(),
            label: label.into(),
            kind,
            target: target.into(),
            args: String::new(),
            reuse_window: true,
            policy: None,
            layout: None,
            normalized: None,
        }
    }

    fn sample_monitors() -> Vec<MonitorRect> {
        vec![
            MonitorRect {
                device: "\\\\.\\DISPLAY1".into(),
                index: 0,
                primary: true,
                work_x: 0,
                work_y: 0,
                work_width: 1920,
                work_height: 1032,
                width: 1920,
                height: 1080,
                dpi: 96,
            },
            MonitorRect {
                device: "\\\\.\\DISPLAY2".into(),
                index: 1,
                primary: false,
                work_x: 1920,
                work_y: 0,
                work_width: 2560,
                work_height: 1392,
                width: 2560,
                height: 1440,
                dpi: 144,
            },
        ]
    }

    #[test]
    fn normalized_rects_and_layout_presets_scale_across_resolutions() {
        let fhd = MonitorRect {
            device: "DISPLAY1".into(),
            index: 0,
            primary: true,
            work_x: 0,
            work_y: 0,
            work_width: 1920,
            work_height: 1040,
            width: 1920,
            height: 1080,
            dpi: 96,
        };
        let uhd = MonitorRect {
            device: "DISPLAY1".into(),
            index: 0,
            primary: true,
            work_x: 0,
            work_y: 0,
            work_width: 3840,
            work_height: 2080,
            width: 3840,
            height: 2160,
            dpi: 192,
        };
        let split = apply_preset(LayoutPreset::Split, 2);
        assert_eq!(split.len(), 2);
        let l0 = split[0].to_window_layout(&fhd, WindowState::Normal);
        let l0_uhd = split[0].to_window_layout(&uhd, WindowState::Normal);
        assert!((l0_uhd.width - l0.width * 2).abs() <= 1);
        assert!(split[1].fx() > 0.45);

        let grid = apply_preset(LayoutPreset::Grid, 4);
        assert_eq!(grid.len(), 4);
        assert!(grid[2].fy() > 0.45 && grid[3].fx() > 0.45);

        let max = apply_preset(LayoutPreset::Maximized, 2);
        assert_eq!(max[0], NormalizedRect::new(0.0, 0.0, 1.0, 1.0));

        let round = NormalizedRect::from_window_layout(&l0, &fhd);
        assert_eq!(round.x, split[0].x);
        assert_eq!(round.w, split[0].w);
    }

    #[test]
    fn migrates_v1_profile_losslessly_into_v2_desktop_group() {
        let v1 = r#"{
            "version": 1,
            "profiles": [
                {
                    "id": "ws-1",
                    "name": "Dev",
                    "icon": "isle-workspaces",
                    "virtual_desktop": { "mode": "new_if_supported" },
                    "entries": [
                        {
                            "id": "item-1",
                            "label": "GitHub",
                            "kind": "url",
                            "target": "https://github.com",
                            "args": "",
                            "reuse_window": false
                        }
                    ]
                }
            ]
        }"#;
        let cfg = WorkspaceConfig::parse(v1);
        assert_eq!(cfg.version, SCHEMA_VERSION);
        assert_eq!(cfg.profiles.len(), 1);
        let p = &cfg.profiles[0];
        assert!(p.entries.is_empty());
        assert_eq!(p.desktops.len(), 1);
        assert_eq!(p.desktops[0].mode, DesktopMode::New);
        assert_eq!(p.desktops[0].entries.len(), 1);
        assert_eq!(p.desktops[0].entries[0].label, "GitHub");
        assert_eq!(
            p.desktops[0].entries[0].window_policy(),
            WindowPolicy::LaunchNew
        );
        // Round-trips cleanly as v2.
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(!json.contains("virtual_desktop"));
        assert_eq!(WorkspaceConfig::parse(&json), cfg);
    }

    #[test]
    fn multi_desktop_crud_ordering_transfer_and_final_desktop() {
        let dir = std::env::temp_dir().join(format!("isle-ws-v2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("workspaces.json");

        let mut cfg = WorkspaceConfig::default();
        let ws = cfg.create_profile("Developer").unwrap();
        let d1 = cfg.profiles[0].desktops[0].id.clone();
        cfg.rename_desktop(&ws, &d1, "AI Development").unwrap();
        let d2 = cfg
            .add_desktop(&ws, "Programming", DesktopMode::New)
            .unwrap();
        let d3 = cfg.add_desktop(&ws, "Research", DesktopMode::New).unwrap();

        let e_claude = cfg
            .add_entry_to_desktop(
                &ws,
                &d1,
                sample_entry("Claude", EntryKind::Url, "https://claude.ai"),
            )
            .unwrap();
        let e_code = cfg
            .add_entry_to_desktop(
                &ws,
                &d1,
                sample_entry("VS Code", EntryKind::App, "Microsoft.VisualStudioCode"),
            )
            .unwrap();
        // Move VS Code from Desktop 1 into Desktop 2.
        cfg.transfer_entry(&ws, &d1, &d2, &e_code).unwrap();
        assert_eq!(cfg.profiles[0].desktops[0].entries.len(), 1);
        assert_eq!(cfg.profiles[0].desktops[1].entries[0].id, e_code);

        // Reorder desktop groups.
        assert!(cfg.move_desktop(&ws, &d3, -1));
        assert_eq!(cfg.profiles[0].desktops[1].id, d3);
        assert_eq!(cfg.profiles[0].desktops[2].id, d2);

        // Final desktop points to a valid group and resets safely if removed.
        cfg.profiles[0].final_desktop = FinalDesktop::Group(d3.clone());
        assert_eq!(
            cfg.profiles[0].summary_meta(),
            "3 desktops \u{00b7} 2 items"
        );
        assert!(cfg.profiles[0].preview_text().contains("AI Development"));

        cfg.save(&path).unwrap();
        let (loaded, ok) = WorkspaceConfig::load(&path);
        assert!(ok);
        assert_eq!(loaded, cfg);

        cfg.remove_desktop(&ws, &d3).unwrap();
        assert_eq!(cfg.profiles[0].final_desktop, FinalDesktop::StayOnLast);
        assert!(cfg.remove_entry_from_desktop(&ws, &d1, &e_claude));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shortcut_sequences_always_release_every_modifier_in_lifo_order() {
        for sc in [
            DesktopShortcut::CreateNew,
            DesktopShortcut::SwitchRight,
            DesktopShortcut::SwitchLeft,
        ] {
            let seq = sc.key_sequence();
            assert_eq!(seq.len(), 6);
            let mut stack = Vec::new();
            for step in seq {
                if step.up {
                    assert_eq!(stack.pop(), Some(step.vk));
                } else {
                    stack.push(step.vk);
                }
            }
            assert!(stack.is_empty(), "unreleased key for {sc:?}");
        }
        assert_eq!(
            relative_desktop_steps(2, 0),
            [DesktopShortcut::SwitchLeft, DesktopShortcut::SwitchLeft]
        );
        assert_eq!(relative_desktop_steps(0, 1), [DesktopShortcut::SwitchRight]);
        assert!(relative_desktop_steps(1, 1).is_empty());
    }

    #[test]
    fn execution_plan_and_transition_safety_gate() {
        let mut cfg = WorkspaceConfig::default();
        let ws = cfg.create_profile("Study").unwrap();
        let d1 = cfg.profiles[0].desktops[0].id.clone();
        cfg.add_entry_to_desktop(
            &ws,
            &d1,
            sample_entry("Notes", EntryKind::Url, "https://example.com"),
        )
        .unwrap();
        let d2 = cfg.add_desktop(&ws, "PDFs", DesktopMode::New).unwrap();
        cfg.add_entry_to_desktop(
            &ws,
            &d2,
            sample_entry("Docs", EntryKind::Url, "https://rust-lang.org"),
        )
        .unwrap();
        cfg.profiles[0].final_desktop = FinalDesktop::ReturnToInitial;

        let plan = build_execution_plan(&cfg.profiles[0]);
        assert!(matches!(
            plan.first(),
            Some(ExecutionPhase::RecordInitialContext)
        ));
        assert!(matches!(plan.last(), Some(ExecutionPhase::Complete)));
        assert!(
            plan.iter()
                .any(|p| matches!(p, ExecutionPhase::ActivateFinalDesktop))
        );

        // Failed or uncertain Win+Ctrl+D must halt further blind desktop creation.
        assert!(
            TransitionOutcome::Failed("err".into()).should_halt_new_desktops(&DesktopMode::New)
        );
        assert!(
            TransitionOutcome::Uncertain("unsure".into())
                .should_halt_new_desktops(&DesktopMode::New)
        );
        assert!(!TransitionOutcome::Verified.should_halt_new_desktops(&DesktopMode::New));
        assert!(
            !TransitionOutcome::Uncertain("unsure".into())
                .should_halt_new_desktops(&DesktopMode::Current)
        );
    }

    #[test]
    fn validates_urls_and_paths() {
        assert_eq!(
            validate_url("https://example.com/docs"),
            Ok("https://example.com/docs".into())
        );
        assert!(validate_url("javascript:alert(1)").is_err());
        assert!(validate_url("ftp://example.com").is_err());
        assert!(validate_url("https://bad host.com").is_err());
        assert!(validate_url("").is_err());
    }

    #[test]
    fn resolves_layout_with_dpi_scaling_and_monitor_fallback() {
        let monitors = sample_monitors();
        let saved = WindowLayout {
            x: 1920,
            y: 0,
            width: 800,
            height: 600,
            monitor: Some(MonitorRef {
                device: "\\\\.\\DISPLAY2".into(),
                index: 1,
                width: 2560,
                height: 1440,
            }),
            state: WindowState::Normal,
            dpi: 96,
        };
        let scaled = resolve_layout(&saved, &monitors).unwrap();
        assert_eq!((scaled.width, scaled.height), (1200, 900));
        assert!(is_close_to_layout((1924, 2, 1196, 904), scaled, 16));
        assert!(!is_close_to_layout((100, 100, 600, 400), scaled, 16));

        // Disconnected monitor falls back cleanly to primary work area.
        let missing = WindowLayout {
            x: 5000,
            y: 500,
            width: 2400,
            height: 1600,
            monitor: Some(MonitorRef {
                device: "\\\\.\\DISPLAY9".into(),
                index: 9,
                width: 3840,
                height: 2160,
            }),
            state: WindowState::Normal,
            dpi: 96,
        };
        let fb = resolve_layout(&missing, &monitors).unwrap();
        assert!(fb.fell_back);
        assert!(fb.x >= 0 && fb.x + fb.width <= 1920);
        assert!(fb.y >= 0 && fb.y + fb.height <= 1032);
    }

    #[test]
    fn filters_inappropriate_windows_during_capture() {
        let cand = CaptureCandidate {
            pid: 100,
            own_pid: 42,
            visible: true,
            cloaked: false,
            is_shell: false,
            is_tool: false,
            is_owned: false,
            is_app_window: false,
            class_name: "Chrome_WidgetWin_1",
            title: "Chrome",
        };
        assert!(should_capture_window(cand));
        assert!(!should_capture_window(CaptureCandidate { pid: 42, ..cand }));
        assert!(!should_capture_window(CaptureCandidate {
            cloaked: true,
            ..cand
        }));
        assert!(!should_capture_window(CaptureCandidate {
            is_tool: true,
            ..cand
        }));
        assert!(should_capture_window(CaptureCandidate {
            is_tool: true,
            is_app_window: true,
            ..cand
        }));
        assert!(!should_capture_window(CaptureCandidate {
            class_name: "IsleIsland",
            ..cand
        }));
        assert!(!should_capture_window(CaptureCandidate {
            class_name: "Shell_TrayWnd",
            ..cand
        }));
    }

    #[test]
    fn launch_guard_prevents_rapid_duplicate_clicks() {
        let mut guard = LaunchGuard::default();
        let t0 = Instant::now();
        assert!(guard.try_begin("ws-1", t0));
        assert!(!guard.try_begin("ws-1", t0));
        assert!(!guard.try_begin("ws-2", t0));
        guard.finish();
        assert!(!guard.try_begin("ws-1", t0 + Duration::from_millis(100)));
        assert!(guard.try_begin("ws-2", t0 + Duration::from_millis(100)));
        guard.finish();
        assert!(guard.try_begin("ws-1", t0 + Duration::from_millis(DUPLICATE_GUARD_MS + 5)));
    }

    #[test]
    fn parses_guids_and_formats_launch_summary() {
        assert!(parse_guid_parts("{11223344-5566-7788-99aa-bbccddeeff00}").is_some());
        assert!(parse_guid_parts("not-a-guid").is_none());
        let ok = LaunchSummary {
            profile_name: "Dev".into(),
            desktops_prepared: 3,
            launched: 2,
            reused: 1,
            placed: 3,
            ..Default::default()
        };
        assert!(ok.is_clean());
        assert_eq!(ok.title(), "Dev ready");
        assert!(ok.subtitle().contains("3 desktops"));
        let uncertain = LaunchSummary {
            profile_name: "Study".into(),
            desktops_uncertain: 1,
            launched: 1,
            ..Default::default()
        };
        assert!(!uncertain.is_clean());
        assert_eq!(uncertain.title(), "Study partially ready");
    }
}
