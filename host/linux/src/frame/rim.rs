//! How much of each pixel a rounded shape holds, for frames laid over another picture.

use super::{Radii, Rect};

const LINES: usize = 16;

/// Columns covered by all the masks on this row. Between corners every sample
/// covers the same integer span.
pub(super) enum Rim {
    Straight(i32, i32),
    Curved([(f64, f64); LINES]),
}

impl Rim {
    /// `shapes` holds each rectangle with its fitted radii.
    pub(super) fn new(shapes: &[(Rect, Radii)], y: i32) -> Self {
        let mut from = i32::MIN;
        let mut to = i32::MAX;
        for &(rect, _) in shapes {
            from = from.max(rect.x);
            to = to.min(rect.x + rect.w);
        }
        let mut samples = None;
        for &(rect, [tl, tr, br, bl]) in shapes {
            let above = f64::from(y) - f64::from(rect.y);
            let below = f64::from(rect.h) - above;
            if above >= f64::from(tl.1.max(tr.1)) && below > f64::from(bl.1.max(br.1)) {
                continue;
            }
            // The straight edges are already in the span. Only corners can narrow it.
            let lines = samples.get_or_insert_with(|| [(f64::from(from), f64::from(to)); LINES]);
            for (line, part) in lines.iter_mut().enumerate() {
                let offset = (line as f64 + 0.5) / LINES as f64;
                let inset = |top, bottom| cut(top, above + offset).max(cut(bottom, below - offset));
                let left = inset(tl, bl);
                let right = if tl == tr && bl == br {
                    left
                } else {
                    inset(tr, br)
                };
                part.0 = part.0.max(f64::from(rect.x) + left);
                part.1 = part.1.min(f64::from(rect.x + rect.w) - right);
            }
        }
        match samples {
            Some(lines) => Self::Curved(lines),
            None => Self::Straight(from, to),
        }
    }

    /// The columns that the shapes touch.
    pub(super) fn touched(&self) -> (i32, i32) {
        let lines = match self {
            Self::Straight(x, end) if x < end => return (*x, *end),
            Self::Straight(..) => return (0, 0),
            Self::Curved(lines) => lines,
        };
        let filled = lines.iter().filter(|(from, to)| from < to);
        let (from, to) = filled.fold((f64::MAX, f64::MIN), |all, part| {
            (all.0.min(part.0), all.1.max(part.1))
        });
        if from < to {
            (from.floor() as i32, to.ceil() as i32)
        } else {
            (0, 0)
        }
    }

    /// The columns that the shapes fill. The end is before the start where they fill none.
    pub(super) fn filled(&self) -> (i32, i32) {
        let lines = match self {
            Self::Straight(x, end) => return (*x, *end),
            Self::Curved(lines) => lines,
        };
        let (from, to) = lines.iter().fold((f64::MIN, f64::MAX), |all, part| {
            (all.0.max(part.0), all.1.min(part.1))
        });
        (from.ceil() as i32, to.floor() as i32)
    }

    /// How much of the pixel in column `x` is inside, of 255.
    pub(super) fn share(&self, x: i32) -> u32 {
        let (left, right) = (f64::from(x), f64::from(x + 1));
        let held = |&(from, to): &(f64, f64)| (to.min(right) - from.max(left)).max(0.);
        let lines = match self {
            Self::Straight(from, to) => return if (*from..*to).contains(&x) { 255 } else { 0 },
            Self::Curved(lines) => lines,
        };
        let sum = lines.iter().map(held).sum::<f64>();
        (sum * 255. / LINES as f64).round() as u32
    }
}

/// Columns outside the fully covered span. When the corners cross, visit each column once.
pub(super) fn edges(x: i32, end: i32, (left, right): (i32, i32)) -> impl Iterator<Item = i32> {
    let mid = left.clamp(x, end);
    (x..mid).chain(right.clamp(mid, end)..end)
}

/// How far a corner cuts into a line `depth` below its edge.
fn cut((rx, ry): (i32, i32), depth: f64) -> f64 {
    let (rx, ry) = (f64::from(rx), f64::from(ry));
    if rx <= 0. || depth >= ry {
        return 0.;
    }
    let up = (ry - depth) / ry;
    rx * (1. - (1. - up * up).max(0.).sqrt())
}

/// Move a premultiplied pixel `share` of 255 of the way to `ink`.
pub(super) fn mix(pixel: &mut u32, ink: u32, share: u32) {
    let channel = |shift: u32| {
        let (from, to) = (*pixel >> shift & 255, ink >> shift & 255);
        ((from * (255 - share) + to * share + 127) / 255) << shift
    };
    *pixel = channel(24) | channel(16) | channel(8) | channel(0);
}
