// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The island's outline, as the GNOME island draws it (gnome-extension/src/island.js, `_box` and its shader) on a
//! display without a top bar, which is how it sits on Windows: a notch hanging from the screen's top edge, its
//! bottom corners round and its shoulders flaring out to that edge; or a pill floating below it, round all over.
//! In window pixels, y down; the window spans the body and a shoulder on each side.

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

    /// The outline as points, each arc in `per_arc` pieces: for the window's clickable region.
    pub fn points(&self, per_arc: usize) -> Vec<(f64, f64)> {
        let mut points = Vec::new();
        let mut at = (0.0, 0.0);
        for step in self.steps() {
            match step {
                Step::Move(x, y) | Step::Line(x, y) => {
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
        points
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
}
