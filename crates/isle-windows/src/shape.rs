// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/// The island's shape at one moment (its springs' values).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outline {
    /// The body's left and right edges.
    pub left: f64,
    pub right: f64,
    /// The body's bottom.
    pub bottom: f64,
    /// The bottom corners' radius (all four of a pill's, but its top ones' is `crown`).
    pub radius: f64,
    /// How far each shoulder flares out from the body along the top edge (none on a pill).
    pub shoulder: f64,
    /// A pill: how far below the top it starts, and its top corners' radius. None for the notch.
    pub pill: Option<(f64, f64)>,
    /// A split pill's round capsules at the right edge (compact.js's `split`; a pill at rest only — anything
    /// moving is one outline).
    pub split: Option<Split>,
}

/// A split pill's capsules after its first: `count` circles `diameter` across, `space` apart and from the first,
/// still joined by `goo` px as they part (island.js's `_splitGoo`, glass.js's `isleInner`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Split {
    pub count: usize,
    pub diameter: f64,
    pub space: f64,
    pub goo: f64,
}

impl Split {
    /// How much of the island's right the capsules and the space before them take.
    pub fn width(&self) -> f64 {
        self.count as f64 * (self.diameter + self.space)
    }
}

/// One step of the outline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Move(f64, f64),
    Line(f64, f64),
    /// A quarter circle of `radius` to `to`, turning clockwise on screen (y down) or not.
    Arc {
        to: (f64, f64),
        radius: f64,
        clockwise: bool,
    },
    Close,
}

impl Outline {
    /// The radii as they can be drawn: a shoulder no deeper than half the island, corners no larger than what is
    /// left of it (as `_bodyRadius`), so the outline never folds on itself mid-animation.
    pub fn fitted(&self) -> Self {
        let width = (self.right - self.left).max(0.0);
        match self.pill {
            Some((gap, crown)) => {
                let height = (self.bottom - gap).max(0.0);
                let most = (height / 2.0).min(width / 2.0);
                Self {
                    radius: self.radius.clamp(0.0, most),
                    shoulder: 0.0,
                    pill: Some((gap, crown.clamp(0.0, most))),
                    ..*self
                }
            }
            None => {
                let height = self.bottom.max(0.0);
                let shoulder = self.shoulder.clamp(0.0, height / 2.0);
                let radius = self
                    .radius
                    .clamp(0.0, (height - shoulder).max(0.0).min(width / 2.0));
                Self {
                    radius,
                    shoulder,
                    ..*self
                }
            }
        }
    }

    /// The outline as steps, clockwise from the top left.
    pub fn steps(&self) -> Vec<Step> {
        let o = self.fitted();
        let (l, r, b, rad) = (o.left, o.right, o.bottom, o.radius);
        match o.pill {
            Some((gap, _)) if o.split.is_some() => o
                .pieces()
                .flat_map(|(left, right)| capsule(left, right, gap, b))
                .collect(),
            Some((gap, crown)) => vec![
                Step::Move(l + crown, gap),
                Step::Line(r - crown, gap),
                Step::Arc {
                    to: (r, gap + crown),
                    radius: crown,
                    clockwise: true,
                },
                Step::Line(r, b - rad),
                Step::Arc {
                    to: (r - rad, b),
                    radius: rad,
                    clockwise: true,
                },
                Step::Line(l + rad, b),
                Step::Arc {
                    to: (l, b - rad),
                    radius: rad,
                    clockwise: true,
                },
                Step::Line(l, gap + crown),
                Step::Arc {
                    to: (l + crown, gap),
                    radius: crown,
                    clockwise: true,
                },
                Step::Close,
            ],
            None => {
                let sh = o.shoulder;
                vec![
                    // Along the screen's top edge, from the left shoulder's tip to the right one's.
                    Step::Move(l - sh, 0.0),
                    Step::Line(r + sh, 0.0),
                    // The right shoulder curves in and down to the body's side: its circle is outside the island.
                    Step::Arc {
                        to: (r, sh),
                        radius: sh,
                        clockwise: false,
                    },
                    Step::Line(r, b - rad),
                    Step::Arc {
                        to: (r - rad, b),
                        radius: rad,
                        clockwise: true,
                    },
                    Step::Line(l + rad, b),
                    Step::Arc {
                        to: (l, b - rad),
                        radius: rad,
                        clockwise: true,
                    },
                    Step::Line(l, sh),
                    Step::Arc {
                        to: (l - sh, 0.0),
                        radius: sh,
                        clockwise: false,
                    },
                    Step::Close,
                ]
            }
        }
    }

    /// A split pill's pieces from the left, each round all over: the first, then its capsules; the whole body
    /// otherwise.
    pub fn pieces(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        let split = self
            .split
            .filter(|_| self.pill.is_some())
            .unwrap_or_default();
        let first = self.right - split.width();
        std::iter::once((self.left, first)).chain((0..split.count).map(move |i| {
            let left = first + split.space + i as f64 * (split.diameter + split.space);
            (left, left + split.diameter)
        }))
    }

    /// Where a split pill's pieces are still joined as they part, `per_neck` points along each join: polygons filling
    /// what the pieces' smooth union (glass.js's `isleInner`, `goo` px) adds between their ends.
    pub fn necks(&self, per_neck: usize) -> Vec<Vec<(f64, f64)>> {
        let (Some((gap, _)), Some(split)) = (self.pill, self.split) else {
            return Vec::new();
        };
        let k = split.goo;
        let r = (self.bottom - gap) / 2.0;
        if k <= 0.0 || r <= 0.0 {
            return Vec::new();
        }
        let middle = gap + r;
        let ends: Vec<(f64, f64)> = self.pieces().collect();
        let per_neck = per_neck.max(2);
        ends.windows(2)
            .map(|pair| {
                // The circles round the two ends facing each other.
                let (a, b) = (pair[0].1 - r, pair[1].0 + r);
                let inside = |x: f64, y: f64| {
                    let (da, db) = (r - (x - a).hypot(y), r - (x - b).hypot(y));
                    let h = (k - (da - db).abs()).max(0.0) / k;
                    da.max(db) + h * h * k * 0.25
                };
                // Half the union's height at each x, found by halving: nothing reaches past r + k/4.
                let half = |x: f64| {
                    if inside(x, 0.0) < 0.0 {
                        return 0.0;
                    }
                    let (mut lo, mut hi) = (0.0, r + k * 0.25);
                    for _ in 0..16 {
                        let y = (lo + hi) / 2.0;
                        if inside(x, y) >= 0.0 { lo = y } else { hi = y }
                    }
                    lo
                };
                let xs = (0..per_neck).map(|i| a + (b - a) * i as f64 / (per_neck - 1) as f64);
                let top: Vec<(f64, f64)> = xs.map(|x| (x, middle - half(x))).collect();
                let bottom = top.iter().rev().map(|&(x, y)| (x, 2.0 * middle - y));
                top.iter().copied().chain(bottom).collect()
            })
            .collect()
    }

    /// The outline as points, each arc in `per_arc` pieces: for the window's clickable region.
    pub fn points(&self, per_arc: usize) -> Vec<(f64, f64)> {
        self.polygons(per_arc).into_iter().flatten().collect()
    }

    /// The points as one polygon a figure — a split pill's capsules are two, the gap between them not the
    /// island's.
    pub fn polygons(&self, per_arc: usize) -> Vec<Vec<(f64, f64)>> {
        let mut all = Vec::new();
        let mut points = Vec::new();
        let mut at = (0.0, 0.0);
        for step in self.steps() {
            match step {
                Step::Move(x, y) => {
                    if !points.is_empty() {
                        all.push(std::mem::take(&mut points));
                    }
                    points.push((x, y));
                    at = (x, y);
                }
                Step::Line(x, y) => {
                    points.push((x, y));
                    at = (x, y);
                }
                Step::Arc {
                    to,
                    radius,
                    clockwise,
                } => {
                    if radius > 0.0 {
                        let (cx, cy) = centre(at, to, radius, clockwise);
                        let from = (at.1 - cy).atan2(at.0 - cx);
                        let mut sweep = (to.1 - cy).atan2(to.0 - cx) - from;
                        // A quarter turn, the way it turns: positive angles are clockwise on screen.
                        if clockwise && sweep < 0.0 {
                            sweep += std::f64::consts::TAU;
                        } else if !clockwise && sweep > 0.0 {
                            sweep -= std::f64::consts::TAU;
                        }
                        for k in 1..per_arc.max(1) {
                            let a = from + sweep * k as f64 / per_arc.max(1) as f64;
                            points.push((cx + radius * a.cos(), cy + radius * a.sin()));
                        }
                    }
                    points.push(to);
                    at = to;
                }
                Step::Close => {}
            }
        }
        if !points.is_empty() {
            all.push(points);
        }
        all
    }

    /// How far inside its free edge (`x`, `y`) is, less than nothing outside (glass.js's `isleInner`). A notch's top
    /// is the screen's edge, not its own. Of an outline as it can be drawn (`fitted`).
    pub fn depth(&self, x: f64, y: f64) -> f64 {
        // Not `hypot`, several times as slow: this is asked for every pixel of an edge, every frame.
        let length = |x: f64, y: f64| (x * x + y * y).sqrt();
        if let (Some((gap, _)), Some(split)) = (self.pill, self.split) {
            let r = (self.bottom - gap) / 2.0;
            // Joined as they part, by `goo` px.
            return self
                .pieces()
                .map(|(left, right)| {
                    let end = (right - r).max(left + r);
                    r - length(x - x.clamp(left + r, end), y - gap - r)
                })
                .reduce(|a, b| {
                    let near = (split.goo - (a - b).abs()).max(0.0);
                    a.max(b) + near * near / split.goo.max(1e-6) * 0.25
                })
                .unwrap_or(f64::MIN);
        }
        let corner = |radius: f64, cy: f64| {
            let cx = x.clamp(
                self.left + radius,
                (self.right - radius).max(self.left + radius),
            );
            radius - length(x - cx, y - cy)
        };
        let (mut left, mut right) = (x - self.left, self.right - x);
        // Beside a shoulder the side is its arc.
        if self.pill.is_none() && y < self.shoulder {
            let arc = |cx: f64| length(x - cx, y - self.shoulder) - self.shoulder;
            left = arc(self.left - self.shoulder);
            right = arc(self.right + self.shoulder);
        }
        let mut depth = left.min(right).min(self.bottom - y);
        if y > self.bottom - self.radius {
            depth = depth.min(corner(self.radius, self.bottom - self.radius));
        }
        if let Some((gap, crown)) = self.pill {
            depth = depth.min(y - gap);
            if y < gap + crown {
                depth = depth.min(corner(crown, gap + crown));
            }
        }
        depth
    }

    /// The box the outline takes: (left, top, right, bottom).
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        let o = self.fitted();
        match o.pill {
            Some((gap, _)) => (o.left, gap, o.right, o.bottom),
            None => (o.left - o.shoulder, 0.0, o.right + o.shoulder, o.bottom),
        }
    }
}

/// One capsule's steps, round all over (a split pill's halves), clockwise from its top left.
fn capsule(left: f64, right: f64, top: f64, bottom: f64) -> Vec<Step> {
    let radius = ((bottom - top) / 2.0).min((right - left) / 2.0).max(0.0);
    vec![
        Step::Move(left + radius, top),
        Step::Line(right - radius, top),
        Step::Arc {
            to: (right, top + radius),
            radius,
            clockwise: true,
        },
        Step::Line(right, bottom - radius),
        Step::Arc {
            to: (right - radius, bottom),
            radius,
            clockwise: true,
        },
        Step::Line(left + radius, bottom),
        Step::Arc {
            to: (left, bottom - radius),
            radius,
            clockwise: true,
        },
        Step::Line(left, top + radius),
        Step::Arc {
            to: (left + radius, top),
            radius,
            clockwise: true,
        },
        Step::Close,
    ]
}

/// The centre of the quarter circle of `radius` from `from` to `to`, turning as told.
fn centre(from: (f64, f64), to: (f64, f64), radius: f64, clockwise: bool) -> (f64, f64) {
    // A quarter turn between axis-aligned tangents: the centre is one of the two corners of their box.
    let candidates = [(from.0, to.1), (to.0, from.1)];
    let turn = |c: (f64, f64)| {
        let (ax, ay) = (from.0 - c.0, from.1 - c.1);
        let (bx, by) = (to.0 - c.0, to.1 - c.1);
        ax * by - ay * bx
    };
    candidates
        .into_iter()
        .find(|&c| {
            let on_circle = ((from.0 - c.0).hypot(from.1 - c.1) - radius).abs() < 1e-6
                && ((to.0 - c.0).hypot(to.1 - c.1) - radius).abs() < 1e-6;
            on_circle && (turn(c) > 0.0) == clockwise
        })
        .unwrap_or(candidates[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notch() -> Outline {
        Outline {
            left: 10.0,
            right: 162.0,
            bottom: 30.0,
            radius: 16.0,
            shoulder: 10.0,
            pill: None,
            split: None,
        }
    }

    /// Twice the signed area of a closed polygon: positive when it goes clockwise on screen (y down).
    fn area(points: &[(f64, f64)]) -> f64 {
        let n = points.len();
        (0..n)
            .map(|i| points[i].0 * points[(i + 1) % n].1 - points[(i + 1) % n].0 * points[i].1)
            .sum()
    }

    #[test]
    fn the_notch_hangs_from_the_top_with_its_shoulders() {
        let points = notch().points(8);
        assert_eq!(points.first(), Some(&(0.0, 0.0)));
        assert!(points.contains(&(172.0, 0.0)));
        assert_eq!(notch().bounds(), (0.0, 0.0, 172.0, 30.0));
        assert!(area(&points) > 0.0, "clockwise");
        // The shoulders are concave: the point midway round the left one lies outside the body and above its side.
        let quarter = points
            .iter()
            .find(|p| p.0 > 0.0 && p.0 < 10.0 && p.1 > 0.0)
            .copied()
            .unwrap();
        assert!(
            quarter.1 < 10.0 - (10.0 - quarter.0),
            "{quarter:?} is on the outside circle"
        );
        // Nothing below the body or past the shoulders.
        assert!(
            points
                .iter()
                .all(|&(x, y)| (0.0..=172.0).contains(&x) && (0.0..=30.0).contains(&y))
        );
    }

    #[test]
    fn its_corners_never_fold_when_small() {
        let tiny = Outline {
            left: 50.0,
            right: 58.0,
            bottom: 6.0,
            radius: 32.0,
            shoulder: 22.0,
            pill: None,
            split: None,
        }
        .fitted();
        assert!(tiny.shoulder <= 3.0 && tiny.radius <= 3.0);
        let points = tiny.points(6);
        assert!(
            points
                .iter()
                .all(|p| p.0.is_finite() && p.1 >= -1e-9 && p.1 <= 6.0 + 1e-9)
        );
    }

    #[test]
    fn a_pill_is_round_all_over_below_its_gap() {
        let pill = Outline {
            left: 0.0,
            right: 120.0,
            bottom: 40.0,
            radius: 16.0,
            shoulder: 10.0,
            pill: Some((8.0, 16.0)),
            split: None,
        };
        assert_eq!(pill.bounds(), (0.0, 8.0, 120.0, 40.0));
        let points = pill.points(8);
        assert!(
            points.iter().all(
                |&(x, y)| (0.0..=120.0).contains(&x) && (8.0 - 1e-9..=40.0 + 1e-9).contains(&y)
            )
        );
        assert!(area(&points) > 0.0);
        // No shoulders on a pill.
        assert_eq!(pill.fitted().shoulder, 0.0);
    }

    #[test]
    fn how_deep_a_point_is_follows_the_outline() {
        let pill = Outline {
            pill: Some((8.0, 11.0)),
            shoulder: 0.0,
            radius: 11.0,
            ..notch()
        };
        // Every point of an outline is on its edge (the notch's top is the screen's).
        for outline in [notch(), pill] {
            for (x, y) in outline.points(8) {
                let on = outline.depth(x, y).abs() < 1e-9;
                assert!(on || outline.pill.is_none() && y == 0.0, "{x}, {y}");
            }
        }
        // Straight in from the side, the bottom and a pill's top; and outside.
        assert_eq!(notch().depth(13.0, 12.0), 3.0);
        assert_eq!(notch().depth(80.0, 26.0), 4.0);
        assert_eq!(pill.depth(80.0, 10.0), 2.0);
        assert!(notch().depth(10.5, 29.5) < 0.0 && notch().depth(80.0, 31.0) < 0.0);
    }

    #[test]
    fn a_split_pill_is_capsules_with_their_own_gaps() {
        let split = |count, goo| Outline {
            left: 0.0,
            right: 150.0,
            bottom: 36.0,
            radius: 14.0,
            shoulder: 10.0,
            pill: Some((8.0, 14.0)),
            split: Some(Split {
                count,
                diameter: 28.0,
                space: 4.0,
                goo,
            }),
        };
        let xs = |poly: &[(f64, f64)]| {
            poly.iter()
                .map(|p| p.0)
                .fold((f64::MAX, f64::MIN), |(l, r), x| (l.min(x), r.max(x)))
        };
        // One capsule after the first: it ends the gap and a circle short of the island's right edge.
        let polys = split(1, 0.0).polygons(8);
        assert_eq!(polys.len(), 2, "two figures, one a capsule");
        assert_eq!(xs(&polys[0]), (0.0, 150.0 - 28.0 - 4.0));
        assert_eq!(xs(&polys[1]), (150.0 - 28.0, 150.0));
        // Two (a call, the music and the timer): circles as wide as the pill is tall, 4 px apart.
        let polys = split(2, 0.0).polygons(8);
        assert_eq!(polys.len(), 3);
        assert_eq!(xs(&polys[0]), (0.0, 150.0 - 2.0 * 32.0));
        assert_eq!(xs(&polys[1]), (150.0 - 60.0, 150.0 - 32.0));
        assert_eq!(xs(&polys[2]), (150.0 - 28.0, 150.0));
        assert!(polys.iter().all(|p| area(p) > 0.0), "all clockwise");
        // Each reaches from the pill's gap to its bottom.
        assert!(polys.iter().all(|poly| {
            poly.iter()
                .all(|&(_, y)| (8.0 - 1e-9..=36.0 + 1e-9).contains(&y))
        }));
        // Parted: nothing joins them.
        assert!(split(2, 0.0).necks(12).is_empty());
    }

    #[test]
    fn split_capsules_part_from_one_pill_as_their_goo_thins() {
        let necks = |goo| {
            Outline {
                left: 0.0,
                right: 150.0,
                bottom: 36.0,
                radius: 14.0,
                shoulder: 0.0,
                pill: Some((8.0, 14.0)),
                split: Some(Split {
                    count: 2,
                    diameter: 28.0,
                    space: 4.0,
                    goo,
                }),
            }
            .necks(17)
        };
        // Half the join's height in the middle of each gap (x = 88 and 120), and at the circles' centres.
        let at = |neck: &[(f64, f64)], x: f64| {
            neck.iter()
                .filter(|p| (p.0 - x).abs() < 1e-9)
                .map(|p| (p.1 - 22.0).abs())
                .fold(0.0, f64::max)
        };
        // Just split (10 px of goo, as GNOME's): one per gap, still joined across it.
        let joined = necks(10.0);
        assert_eq!(joined.len(), 2);
        assert!(
            joined
                .iter()
                .zip([88.0, 120.0])
                .all(|(neck, x)| at(neck, x) > 3.0)
        );
        // The circles stay as they are: no taller than the pill, and their own height at their centres.
        assert!(
            joined
                .iter()
                .flatten()
                .all(|&(_, y)| (8.0 - 1e-6..=36.0 + 1e-6).contains(&y))
        );
        assert!((at(&joined[0], 72.0) - 14.0).abs() < 0.01);
        // Thinner goo: thinner joins, and apart before the goo is gone (it must outreach the gap twice).
        let thinner = necks(9.0);
        assert!(at(&thinner[0], 88.0) < at(&joined[0], 88.0));
        assert_eq!(at(&necks(7.0)[0], 88.0), 0.0);
    }
}
