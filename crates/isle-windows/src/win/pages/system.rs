// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use isle_core::system::{self, Load, NETWORK_FLOOR, disk_load, heat, load, percent, rate, steady};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN,
};
use windows::Win32::Graphics::Direct2D::{D2D1_LINE_JOIN_ROUND, D2D1_STROKE_STYLE_PROPERTIES};
use windows_numerics::Vector2;

use super::apps::{Glass, PAGE_TOP};
use super::{Cx, Rect};
use crate::motion::{Curve, Ease};
use crate::settings::SystemCard;
use crate::win::paint;
use crate::win::system_monitor::{Rest, Sample};
use crate::win::text::Style;

/// Between the page's cards, and in them: round their corners, at their sides, above and below.
const GAP: f64 = 8.0;
const RADIUS: f64 = 12.0;
const SIDE: f64 = 11.0;
const EDGE: f64 = 9.0;
const ICON: f64 = 14.0;
/// The room a card's figure has beside its graph: "100%", or a rate.
const FIGURE: f64 = 56.0;
const RATE_FIGURE: f64 = 104.0;
const GRAPH: f64 = 28.0;
const BAR: f64 = 4.0;
/// The time a graph holds.
const PAST: Duration = Duration::from_secs(60);
/// A smaller step is not worth a glide's frames: a bar moves under two pixels, a ring less.
const LEAST_GLIDE: f64 = 0.03;

/// Home's tiles: between two, round their corners, at their sides and between the ring and the words; the ring, as
/// large as the words leave it, its line and the icon in it (a share of the ring); the lines' middles from the tile's.
const TILE_GAP: f64 = 6.0;
const TILE_RADIUS: f64 = 8.0;
const TILE_SIDE: f64 = 5.0;
const TILE_WORDS: f64 = 5.0;
const TILE_RING: [f64; 2] = [20.0, 28.0];
const TILE_LINE: f64 = 2.5;
const TILE_ICON: f64 = 0.46;
const TILE_LINES: f64 = 8.0;
/// More room at a temperature's right, as the ring's round leaves at the left.
const TILE_HEAT_SIDE: f64 = 3.0;

const YELLOW: [f64; 3] = [1.0, 0.839, 0.039];

/// What has a share of itself in use.
#[derive(Clone, Copy, PartialEq)]
enum Metric {
    Cpu,
    Gpu,
    Memory,
    Disk,
}

const METRICS: [Metric; 4] = [Metric::Cpu, Metric::Gpu, Metric::Memory, Metric::Disk];

impl Metric {
    fn icon(self) -> &'static str {
        match self {
            Metric::Cpu => "isle-cpu",
            Metric::Gpu => "isle-gpu",
            Metric::Memory => "isle-memory",
            Metric::Disk => "isle-disk",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Metric::Cpu => "CPU",
            Metric::Gpu => "GPU",
            Metric::Memory => "Memory",
            Metric::Disk => "Disk",
        }
    }

    fn load(self, share: f64) -> Load {
        match self {
            Metric::Disk => disk_load(share),
            _ => load(share),
        }
    }

    /// Its graph's colour on black (GNOME's), on Glass white as the rest there.
    fn color(self) -> [f64; 3] {
        match self {
            Metric::Cpu => [0.04, 0.52, 1.0],
            Metric::Gpu => [0.75, 0.35, 0.95],
            _ => [0.19, 0.82, 0.35],
        }
    }
}

const NETWORK_COLOR: [f64; 3] = [1.0, 0.62, 0.04];

#[derive(Default)]
pub struct SystemPage {
    /// Settings → Pages → System Monitor: the tab shows.
    pub on: bool,
    /// How its card on Home looks.
    pub look: SystemCard,
    /// The last reading, kept while the page is away; and those of the last minute, for the graphs.
    last: Option<Sample>,
    past: VecDeque<Sample>,
    /// Each metric's share as shown, gliding to the last one read; none before the first.
    shown: [Option<Ease>; 4],
}

impl SystemPage {
    pub fn available(&self) -> bool {
        self.on
    }

    /// Whether its tab has the dot: never.
    pub fn news(&self) -> bool {
        false
    }

    /// Whether what it shows moves with the seconds: never, a reading brings its own drawing.
    pub fn ticks(&self) -> bool {
        false
    }

    /// Whether a bar, a ring or a figure glides.
    pub fn moving(&self, now: Instant) -> bool {
        self.shown.iter().flatten().any(|ease| !ease.done(now))
    }

    /// A new reading, gliding to it if `animate`.
    pub fn set(&mut self, mut sample: Sample, now: Instant, animate: bool) {
        // Away for a while: a line across it would be made up.
        if self
            .past
            .back()
            .is_some_and(|last| !steady((sample.at - last.at).as_secs_f64()))
        {
            self.past.clear();
        }
        self.past.push_back(sample.clone());
        while self
            .past
            .front()
            .is_some_and(|first| sample.at - first.at > PAST)
        {
            self.past.pop_front();
        }
        // Home's bars read two of them: the rest stays as last known, for the page's first moment.
        if sample.rest.is_none() {
            sample.rest = self.last.take().and_then(|last| last.rest);
        }
        self.last = Some(sample);
        for metric in METRICS {
            let share = self.last.as_ref().and_then(|last| share(last, metric));
            let shown = &mut self.shown[metric as usize];
            *shown = share.map(|to| {
                let from = shown.map_or(0.0, |ease| ease.value(now));
                let step = (to - from).abs();
                if animate && step >= LEAST_GLIDE {
                    let length = Duration::from_secs_f64(0.12 + 0.38 * step);
                    Ease::at_rest(from, now).towards(
                        to,
                        now,
                        Duration::ZERO,
                        length,
                        Curve::OutQuad,
                    )
                } else {
                    Ease::at_rest(to, now)
                }
            });
        }
    }

    fn rest(&self) -> Option<&Rest> {
        self.last.as_ref()?.rest.as_ref()
    }

    /// Whether `metric` has a place: one this computer doesn't tell has none, one not read yet keeps it.
    fn has(&self, metric: Metric) -> bool {
        self.shown[metric as usize].is_some()
            || match metric {
                Metric::Gpu | Metric::Disk => self.rest().is_none(),
                Metric::Cpu | Metric::Memory => self.last.is_none(),
            }
    }

    /// `metric`'s share as it shows now, its figure, and the figure's ink.
    fn figure(&self, cx: &Cx, metric: Metric) -> (f64, String, D2D1_COLOR_F) {
        match self.shown[metric as usize] {
            Some(ease) => {
                let share = ease.value(cx.now);
                (
                    share,
                    percent(share),
                    ink(cx, metric.load(share), cx.white(1.0)),
                )
            }
            None => (0.0, "\u{2014}".into(), quiet(cx)),
        }
    }

    /// The page: what works on top (processor, graphics, memory), then what it is kept on and what comes and goes.
    pub fn draw(&self, cx: &Cx, area: Rect) {
        let gap = cx.px(GAP).round();
        let top = area.y + cx.px(PAGE_TOP);
        let height = ((area.bottom() - top - gap) / 2.0).floor();
        let upper: Vec<Metric> = METRICS[..3]
            .iter()
            .copied()
            .filter(|&metric| self.has(metric))
            .collect();
        let columns = upper.len().max(1);
        let cell = |row: usize, from: usize, to: usize| {
            let edge =
                |column: usize| (area.x + (area.w + gap) * column as f64 / columns as f64).round();
            let x = edge(from);
            let y = top.round() + row as f64 * (height + gap);
            Rect::new(x, y, edge(to) - gap - x, height)
        };
        for (column, &metric) in upper.iter().enumerate() {
            self.card(cx, cell(0, column, column + 1), metric);
        }
        let disk = usize::from(self.has(Metric::Disk) && columns > 1);
        if disk == 1 {
            self.card(cx, cell(1, 0, 1), Metric::Disk);
        }
        self.network(cx, cell(1, disk, columns));
    }

    fn card(&self, cx: &Cx, card: Rect, metric: Metric) {
        let rest = self.rest();
        let amount = |amount: Option<system::Amount>| amount.map(system::Amount::words);
        let (detail, detail_ink) = match metric {
            Metric::Cpu => match rest.and_then(|rest| rest.degrees) {
                Some(degrees) => (
                    Some(format!("{degrees} \u{b0}C")),
                    ink(cx, heat(degrees), quiet(cx)),
                ),
                None => (None, quiet(cx)),
            },
            Metric::Gpu => (
                rest.and_then(|rest| rest.gpu.as_ref())
                    .map(|gpu| gpu.1.clone()),
                quiet(cx),
            ),
            Metric::Memory => (
                amount(self.last.as_ref().and_then(|last| last.memory)),
                quiet(cx),
            ),
            Metric::Disk => (amount(rest.and_then(|rest| rest.disk)), quiet(cx)),
        };
        let inner = frame(
            cx,
            card,
            metric.icon(),
            metric.name(),
            detail.map(|detail| (detail, detail_ink)),
        );
        let (share, words, figure_ink) = self.figure(cx, metric);
        let beside = figure(cx, inner, &words, figure_ink, FIGURE);
        if metric == Metric::Disk {
            // How full a disk is hardly moves in a minute: a bar says it, not a flat line.
            let bar = Rect::new(
                beside.x,
                (beside.middle().1 - cx.px(BAR) / 2.0).round(),
                beside.w,
                cx.px(BAR),
            );
            meter(cx, bar, share, ink(cx, metric.load(share), cx.white(1.0)));
            return;
        }
        let line = self.line(1.0, |sample| self::share(sample, metric));
        graph(cx, beside, &[&line], metric.color());
    }

    fn network(&self, cx: &Cx, card: Rect) {
        let rest = self.rest();
        let network = rest.and_then(|rest| rest.network);
        let detail = match (network, rest) {
            (Some(network), _) => Some(format!("\u{2191} {}", rate(network.sent))),
            (None, Some(rest)) if !rest.connected => Some("Not connected".into()),
            _ => None,
        };
        let inner = frame(
            cx,
            card,
            "isle-globe",
            "Network",
            detail.map(|detail| (detail, quiet(cx))),
        );
        let (words, ink) = match network {
            Some(network) => (
                format!("\u{2193} {}", rate(network.received)),
                cx.white(1.0),
            ),
            None => ("\u{2014}".into(), quiet(cx)),
        };
        let beside = figure(cx, inner, &words, ink, RATE_FIGURE);
        let rates = |sample: &Sample| sample.rest.as_ref().and_then(|rest| rest.network);
        // Both on one scale, the minute's highest.
        let most = self
            .past
            .iter()
            .filter_map(rates)
            .fold(NETWORK_FLOOR, |most, r| most.max(r.received).max(r.sent));
        let received = self.line(most, |sample| rates(sample).map(|r| r.received));
        let sent = self.line(most, |sample| rates(sample).map(|r| r.sent));
        graph(cx, beside, &[&received, &sent], NETWORK_COLOR);
    }

    /// The last minute of `value`: how far along the graph each reading is and how high, 0 to 1, `most` the top.
    fn line(&self, most: f64, value: impl Fn(&Sample) -> Option<f64>) -> Vec<(f64, f64)> {
        let Some(last) = self.past.back() else {
            return Vec::new();
        };
        self.past
            .iter()
            .filter_map(|sample| {
                let ago = (last.at - sample.at).as_secs_f64() / PAST.as_secs_f64();
                Some((1.0 - ago, (value(sample)? / most).clamp(0.0, 1.0)))
            })
            .collect()
    }

    /// Its card on Home, as Settings has it.
    pub fn draw_home(&self, cx: &Cx, body: Rect, row: f64) {
        match self.look {
            SystemCard::Bars => self.bars(cx, body, row),
            SystemCard::Tiles => self.tiles(cx, body),
        }
    }

    /// The processor and the memory, a bar each, `row` apart.
    fn bars(&self, cx: &Cx, body: Rect, row: f64) {
        for (index, metric) in [Metric::Cpu, Metric::Memory].into_iter().enumerate() {
            let middle = body.y + index as f64 * row + cx.px(8.0);
            let (share, words, figure_ink) = self.figure(cx, metric);
            if let Some(name) = cx.line(metric.name(), Style::Small) {
                let _ = name.draw(
                    cx.context,
                    body.x,
                    middle - name.height / 2.0,
                    cx.white(0.95),
                );
            }
            if let Some(words) = cx.line(&words, Style::Small) {
                let _ = words.draw(
                    cx.context,
                    body.right() - words.width,
                    middle - words.height / 2.0,
                    figure_ink,
                );
            }
            let bar = Rect::new(body.x, middle + cx.px(9.0), body.w, cx.px(BAR));
            meter(cx, bar, share, ink(cx, metric.load(share), cx.white(1.0)));
        }
    }

    /// Everything with a share, a small ring each, two by two; the last of three across both columns.
    fn tiles(&self, cx: &Cx, body: Rect) {
        let shown: Vec<Metric> = METRICS.into_iter().filter(|&m| self.has(m)).collect();
        let gap = cx.px(TILE_GAP).round();
        let columns = if shown.len() > 2 { 2 } else { 1 };
        let (x0, y0) = (body.x.round(), body.y.round());
        let (width, height) = (body.right().round() - x0, body.bottom().round() - y0);
        let wide = ((width - gap * (columns - 1) as f64) / columns as f64).floor();
        let tall = ((height - gap) / 2.0).floor();
        // One size of ring for all: what the longest words leave it.
        let measured = |words: &str, style| cx.line(words, style).map_or(0.0, |text| text.width);
        let figure = measured("100%", Style::RowTitle);
        let words = shown
            .iter()
            .map(|metric| measured(metric.name(), Style::SystemTile))
            .fold(figure, f64::max);
        let left = wide - cx.px(2.0 * TILE_SIDE + TILE_WORDS) - words;
        let ring = left.clamp(cx.px(TILE_RING[0]), cx.px(TILE_RING[1])).floor();
        for (index, &metric) in shown.iter().enumerate() {
            let x = x0 + (index % columns) as f64 * (wide + gap);
            let y = y0 + (index / columns) as f64 * (tall + gap);
            let last = index % columns == columns - 1 || index == shown.len() - 1;
            let w = if last { x0 + width - x } else { wide };
            self.tile(cx, Rect::new(x, y, w, tall), metric, ring, figure);
        }
    }

    /// One tile: its icon in a ring, `ring` across, its name over its figure, which has `figure` of room.
    fn tile(&self, cx: &Cx, tile: Rect, metric: Metric, ring: f64, figure: f64) {
        cx.pill(
            tile,
            cx.px(TILE_RADIUS),
            cx.white(if cx.glass { 0.08 } else { 0.06 }),
        );
        let (share, percent, percent_ink) = self.figure(cx, metric);
        let middle = tile.middle().1;
        let ring_x = tile.x + cx.px(TILE_SIDE) + ring / 2.0;
        let line = cx.px(TILE_LINE);
        let _ = paint::ring(
            cx.context,
            ring_x,
            middle,
            (ring - line) / 2.0,
            line,
            share,
            ink(cx, metric.load(share), cx.white(1.0)),
            cx.white(0.16),
        );
        let icon = ring * TILE_ICON;
        cx.icon(
            metric.icon(),
            ring_x - icon / 2.0,
            middle - icon / 2.0,
            icon,
            0.9,
        );
        let x = ring_x + ring / 2.0 + cx.px(TILE_WORDS);
        let right = tile.right() - cx.px(TILE_SIDE);
        let (upper, lower) = (middle - cx.px(TILE_LINES), middle + cx.px(TILE_LINES));
        let write = |words: &str, style, x: f64, middle: f64, ink| {
            if let Some(text) = cx.fitted(words, style, (right - x).max(0.0)) {
                let _ = text.draw(cx.context, x, middle - text.height / 2.0, ink);
            }
        };
        write(&percent, Style::RowTitle, x, lower, percent_ink);
        let heat = self
            .rest()
            .and_then(|rest| rest.degrees)
            .filter(|_| metric == Metric::Cpu)
            .and_then(|degrees| {
                let words = cx.line(&format!("{degrees}\u{b0}"), Style::SystemTile)?;
                Some((words, ink(cx, heat(degrees), quiet(cx))))
            });
        let end = right - cx.px(TILE_HEAT_SIDE);
        // The temperature at the figure's right; in a tile too narrow for both at the name's, and where that has no room
        // either in the name's place, the chip in the ring telling whose it is.
        if let Some((heat, heat_ink)) = heat {
            let name = cx
                .line(metric.name(), Style::SystemTile)
                .map_or(0.0, |name| name.width);
            let beside = |words: f64, end: f64| x + words + cx.px(3.0) + heat.width <= end;
            let (left, middle) = if beside(figure, end) {
                (end - heat.width, lower)
            } else if beside(name, right) {
                (right - heat.width, upper)
            } else {
                (x, upper)
            };
            let _ = heat.draw(cx.context, left, middle - heat.height / 2.0, heat_ink);
            if left == x {
                return;
            }
        }
        write(metric.name(), Style::SystemTile, x, upper, quiet(cx));
    }
}

fn share(sample: &Sample, metric: Metric) -> Option<f64> {
    let rest = sample.rest.as_ref();
    match metric {
        Metric::Cpu => sample.cpu,
        Metric::Memory => Some(sample.memory?.share()),
        Metric::Gpu => Some(rest?.gpu.as_ref()?.0),
        Metric::Disk => Some(rest?.disk?.share()),
    }
}

/// The quieter words' ink, as Home's.
fn quiet(cx: &Cx) -> D2D1_COLOR_F {
    cx.white(Glass::of(cx).quiet(0.55, 0.7))
}

/// `calm`, or the colour a warm or a hot `load` has; red on Glass a touch lighter, as the Usage page has it.
fn ink(cx: &Cx, load: Load, calm: D2D1_COLOR_F) -> D2D1_COLOR_F {
    match load {
        Load::Calm => calm,
        Load::Warm => cx.rgba(YELLOW, 1.0),
        Load::Hot if cx.glass => cx.rgba([1.0, 0.588, 0.553], 1.0),
        Load::Hot => cx.rgba(crate::look::RED, 1.0),
    }
}

/// A level's bar.
fn meter(cx: &Cx, bar: Rect, share: f64, ink: D2D1_COLOR_F) {
    let track = if cx.glass { 0.16 } else { 0.1 };
    cx.pill(bar, bar.h / 2.0, cx.white(track));
    if share > 0.0 {
        let filled = (bar.w * share).max(bar.h);
        cx.pill(Rect::new(bar.x, bar.y, filled, bar.h), bar.h / 2.0, ink);
    }
}

/// One of the page's cards: its icon and name, and at the right its `detail`, cut where there is no room. What is
/// left inside.
fn frame(
    cx: &Cx,
    card: Rect,
    icon: &'static str,
    name: &str,
    detail: Option<(String, D2D1_COLOR_F)>,
) -> Rect {
    cx.pill(
        card,
        cx.px(RADIUS),
        cx.white(if cx.glass { 0.08 } else { 0.07 }),
    );
    let inner = Rect::new(
        card.x + cx.px(SIDE),
        card.y + cx.px(EDGE),
        card.w - cx.px(2.0 * SIDE),
        card.h - cx.px(2.0 * EDGE),
    );
    let size = cx.px(ICON);
    let middle = inner.y + size / 2.0;
    cx.icon(icon, inner.x, inner.y, size, 0.7);
    let mut x = inner.x + size + cx.px(6.0);
    if let Some(name) = cx.line(name, Style::Small) {
        let _ = name.draw(
            cx.context,
            x,
            middle - name.height / 2.0,
            cx.white(if cx.glass { 0.95 } else { 0.9 }),
        );
        x += name.width + cx.px(8.0);
    }
    if let Some((detail, ink)) = detail
        && let Some(detail) = cx.fitted(&detail, Style::Tiny, (inner.right() - x).max(0.0))
    {
        let _ = detail.draw(
            cx.context,
            inner.right() - detail.width,
            middle - detail.height / 2.0,
            ink,
        );
    }
    inner
}

/// A card's figure at its lower left, in `room` whatever it says, so what is beside it stays: that place.
fn figure(cx: &Cx, inner: Rect, words: &str, ink: D2D1_COLOR_F, room: f64) -> Rect {
    let height = cx.px(GRAPH).min(inner.h - cx.px(ICON + 4.0));
    let y = inner.bottom() - height;
    if let Some(text) = cx.line(words, Style::SystemFigure) {
        let _ = text.draw(cx.context, inner.x, y + (height - text.height) / 2.0, ink);
    }
    let x = inner.x + cx.px(room);
    Rect::new(x, y, (inner.right() - x).max(0.0), height)
}

/// The last minute as a line over its shade, a second one quieter over the first; its zero a faint line.
fn graph(cx: &Cx, place: Rect, lines: &[&[(f64, f64)]], color: [f64; 3]) {
    let color = if cx.glass { [1.0; 3] } else { color };
    let line = cx.px(1.5);
    cx.pill(
        Rect::new(place.x, place.bottom() - cx.px(1.0), place.w, cx.px(1.0)),
        0.0,
        cx.white(0.1),
    );
    let high = place.h - line;
    let at = |&(x, y): &(f64, f64)| Vector2 {
        x: (place.x + place.w * x) as f32,
        y: (place.bottom() - line / 2.0 - high * y) as f32,
    };
    for (index, points) in lines.iter().enumerate() {
        let [first, .., last] = points else {
            continue;
        };
        let opacity = if index == 0 { 0.95 } else { 0.5 };
        let _ = (|| -> windows::core::Result<()> {
            unsafe {
                let factory = cx.context.GetFactory()?;
                if index == 0 {
                    let shade = factory.CreatePathGeometry()?;
                    let sink = shade.Open()?;
                    let floor = |&(x, _): &(f64, f64)| Vector2 {
                        x: (place.x + place.w * x) as f32,
                        y: place.bottom() as f32,
                    };
                    sink.BeginFigure(floor(first), D2D1_FIGURE_BEGIN_FILLED);
                    points.iter().for_each(|point| sink.AddLine(at(point)));
                    sink.AddLine(floor(last));
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    sink.Close()?;
                    let brush = paint::solid(cx.context, cx.rgba(color, 0.16))?;
                    cx.context.FillGeometry(&shade, &brush, None);
                }
                let path = factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(at(first), D2D1_FIGURE_BEGIN_HOLLOW);
                points[1..].iter().for_each(|point| sink.AddLine(at(point)));
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                let style = factory.CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES {
                        lineJoin: D2D1_LINE_JOIN_ROUND,
                        ..Default::default()
                    },
                    None,
                )?;
                let brush = paint::solid(cx.context, cx.rgba(color, opacity))?;
                cx.context.DrawGeometry(&path, &brush, line as f32, &style);
                Ok(())
            }
        })();
    }
}
