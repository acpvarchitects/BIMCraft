//! Splines through points, as Revit's Spline Through Points: a smooth curve through each of its points in turn. It is the cubic
//! spline whose parameter runs from each point to the next by the straight distance between them, so that a long span bends
//! gently and a short one doesn't throw the next about; where two spans meet, both its direction and its curvature go on. An
//! open one's first two spans are one cubic, and its last two (de Boor's "not-a-knot" ends), so a spline through three points is
//! a parabola and one through two the straight line between them; a closed one goes round without a seam. Measured in Revit
//! 2024 on curves by points of three to six points: the same directions at every point to 1e-8. A loft through three profiles
//! or more runs from one to the next along such splines too (`geometry::loft`), but ending as [`Spline::spaced`] says. Detail:
//! [adaptive families](../../../../docs/areas/adaptive-families.md#splines).

use super::frame::norm;
use crate::view3d::{P3, add, mul, sub};

/// How many straight pieces each span of a spline is drawn and built with, at most ([`steps`]).
pub const SPLINE_STEPS: usize = 8;

/// The most points a spline is drawn and built with, whatever it runs through: a long spline's spans are cut into fewer pieces.
pub const MAX_SAMPLES: usize = 256;

/// The most points a spline (or a polyline) runs through.
pub const MAX_POINTS: usize = 256;

/// How many pieces each of a spline's `spans` is cut into: [`SPLINE_STEPS`], fewer where that would draw it with more than
/// [`MAX_SAMPLES`] points, an open one's last point counted; one at the least (the polyline through its points).
pub fn steps(spans: usize, closed: bool) -> usize {
    // An open spline's last point comes after its spans' pieces.
    let room = if closed { MAX_SAMPLES } else { MAX_SAMPLES - 1 };
    (room / spans.max(1)).clamp(1, SPLINE_STEPS)
}

/// How many spans a spline through `n` points has: one between each two, and closed, one back to the first.
pub fn spans(n: usize, closed: bool) -> usize {
    if closed { n } else { n.saturating_sub(1) }
}

/// A spline fitted to its points. Its parameter runs from 0 to 1, from point to point by the gaps between them.
#[derive(Clone, Debug)]
pub struct Spline {
    /// Its points, a closed one's first again at the end.
    points: Vec<P3>,
    /// How far along it, by the gaps, each point is: from 0, never falling.
    knots: Vec<f64>,
    /// Which way it runs at each point, by a unit of that distance.
    slopes: Vec<P3>,
}

/// How a spline ends.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ends {
    /// Its first two spans one cubic, and its last two: a curve through points.
    OneCubic,
    /// Leaving its first point as the parabola through its first three does, and reaching its last as that through its last
    /// three: across a loft.
    Parabola,
    /// Back at its first point, bending on through it.
    Closed,
}

impl Spline {
    /// The spline through `points`, spaced by the straight distances between them.
    pub fn through(points: &[P3], closed: bool) -> Spline {
        let mut points = points.to_vec();
        if closed && let Some(first) = points.first().copied() {
            points.push(first);
        }
        let gaps = points.windows(2).map(|w| norm(sub(w[1], w[0]))).collect();
        Spline::fit(points, gaps, if closed { Ends::Closed } else { Ends::OneCubic })
    }

    /// The open spline through `points`, its parameter running `gaps` from each to the next, whatever the distances are: what
    /// keeps the splines across a loft in step. It ends as the parabolas through its first three points and its last three do, as
    /// those of Revit 2024's lofts (measured on lofts of three squares and of four).
    pub fn spaced(points: Vec<P3>, gaps: &[f64]) -> Spline {
        Spline::fit(points, gaps.to_vec(), Ends::Parabola)
    }

    fn fit(points: Vec<P3>, mut gaps: Vec<f64>, ends: Ends) -> Spline {
        gaps.resize(points.len().saturating_sub(1), 1.);
        // Two points in one place are refused before a family is built; a line still being drawn may have them.
        let least = (gaps.iter().copied().fold(0., f64::max) * 1e-9).max(1e-9);
        for g in &mut gaps {
            *g = if g.is_finite() { g.max(least) } else { least };
        }
        let mut knots = Vec::with_capacity(points.len());
        let mut so_far = 0.;
        for i in 0..points.len() {
            knots.push(so_far);
            so_far += gaps.get(i).copied().unwrap_or(0.);
        }
        let chords: Vec<P3> = points.windows(2).zip(&gaps).map(|(w, g)| mul(sub(w[1], w[0]), 1. / g)).collect();
        let slopes = match ends {
            Ends::Closed if gaps.len() >= 3 => round(&gaps, &chords),
            Ends::Parabola if gaps.len() >= 3 => between_parabolas(&gaps, &chords),
            _ => open(&gaps, &chords),
        };
        Spline { points, knots, slopes }
    }

    /// Its spans, one between each two of its points in turn.
    fn count(&self) -> usize {
        self.knots.len().saturating_sub(1)
    }

    /// How far its parameter runs before it is made 0 to 1: the sum of the gaps, mm.
    pub fn total(&self) -> f64 {
        self.knots.last().copied().unwrap_or(0.)
    }

    /// The parameter of each of its points, from 0 to 1.
    pub fn at_points(&self) -> Vec<f64> {
        let total = self.total();
        let last = self.count();
        self.knots.iter().enumerate().map(|(i, k)| if i == last && last > 0 { 1. } else { k / total.max(f64::MIN_POSITIVE) }).collect()
    }

    /// The span parameter `t` falls in, and how far along it, 0 to 1.
    pub fn locate(&self, t: f64) -> (usize, f64) {
        let spans = self.count();
        if spans == 0 {
            return (0, 0.);
        }
        let d = t.clamp(0., 1.) * self.total();
        let i = self.knots.partition_point(|k| *k <= d).saturating_sub(1).min(spans - 1);
        (i, ((d - self.knots[i]) / (self.knots[i + 1] - self.knots[i])).clamp(0., 1.))
    }

    /// Where it is at parameter `t`, and which way it runs there (any length but none).
    pub fn at(&self, t: f64) -> (P3, P3) {
        let (i, f) = self.locate(t);
        self.within(i, f)
    }

    /// Where it is a fraction `f` of the way along span `i`, and which way it runs there.
    pub fn within(&self, i: usize, f: f64) -> (P3, P3) {
        let (Some(a), Some(b)) = (self.points.get(i), self.points.get(i + 1)) else {
            return (self.points.last().copied().unwrap_or([0.; 3]), [0.; 3]);
        };
        let h = self.knots[i + 1] - self.knots[i];
        let (m, n) = (mul(self.slopes[i], h), mul(self.slopes[i + 1], h));
        let across = sub(*b, *a);
        // Hermite's cubic: from a, leaving by m, to b, reaching it by n.
        let (g, s) = (1. - f, f * f * (3. - 2. * f));
        let point = add(add(*a, mul(across, s)), add(mul(m, f * g * g), mul(n, -f * f * g)));
        let along = add(mul(across, 6. * f * g), add(mul(m, g * (1. - 3. * f)), mul(n, f * (3. * f - 2.))));
        (point, mul(along, 1. / h))
    }

    /// Where it is drawn and built with a point, as parameters from 0 to 1: each span cut into `steps`.
    pub fn marks(&self, steps: usize) -> Vec<f64> {
        let at = self.at_points();
        let steps = steps.max(1);
        let mut out: Vec<f64> =
            at.windows(2).flat_map(|w| (0..steps).map(move |k| w[0] + (w[1] - w[0]) * k as f64 / steps as f64)).collect();
        out.push(1.);
        out
    }
}

/// The slopes at the points of an open spline `gaps` apart, its spans' chords running `chords`: those with which its curvature
/// goes on from span to span and its first two spans, and its last two, are each one cubic.
fn open(gaps: &[f64], chords: &[P3]) -> Vec<P3> {
    let n = gaps.len();
    match n {
        0 => return vec![[0.; 3]],
        1 => return vec![chords[0]; 2],
        2 => {
            // A parabola: halfway along each chord it runs the way the chord does.
            let middle = mul(add(mul(chords[0], gaps[1]), mul(chords[1], gaps[0])), 1. / (gaps[0] + gaps[1]));
            return vec![sub(mul(chords[0], 2.), middle), middle, sub(mul(chords[1], 2.), middle)];
        }
        3 => {
            // One cubic, from Newton's divided differences: solved as below, a short span between two long ones would leave
            // the difference of two nearly equal numbers.
            let (a, b, c) = (gaps[0], gaps[1], gaps[2]);
            let near = mul(sub(chords[1], chords[0]), 1. / (a + b));
            let far = mul(sub(chords[2], chords[1]), 1. / (b + c));
            let turn = mul(sub(far, near), 1. / (a + b + c));
            let slope = |chord: P3, bend: P3, by: f64, turned: f64| add(add(chord, mul(bend, by)), mul(turn, turned));
            return vec![
                slope(chords[0], near, -a, a * (a + b)),
                slope(chords[0], near, a, -a * b),
                slope(chords[2], far, -c, -c * b),
                slope(chords[2], far, c, c * (b + c)),
            ];
        }
        _ => {}
    }
    // Three slopes in a row in each equation, but two in the first and the last.
    let end = |a: f64, b: f64, near: P3, next: P3| mul(add(mul(near, (3. * a + 2. * b) * b), mul(next, a * a)), 1. / (a + b));
    let mut rows = vec![(0., gaps[1], gaps[0] + gaps[1], end(gaps[0], gaps[1], chords[0], chords[1]))];
    rows.extend((1..n).map(|i| smooth(gaps[i - 1], gaps[i], chords[i - 1], chords[i])));
    rows.push((gaps[n - 1] + gaps[n - 2], gaps[n - 2], 0., end(gaps[n - 1], gaps[n - 2], chords[n - 1], chords[n - 2])));
    in_turn(&rows)
}

/// The same for a spline of three spans or more that ends as parabolas do ([`Ends::Parabola`]).
fn between_parabolas(gaps: &[f64], chords: &[P3]) -> Vec<P3> {
    let n = gaps.len();
    let end = |a: f64, b: f64, near: P3, next: P3| sub(near, mul(sub(next, near), a / (a + b)));
    let mut rows = vec![(0., 1., 0., end(gaps[0], gaps[1], chords[0], chords[1]))];
    rows.extend((1..n).map(|i| smooth(gaps[i - 1], gaps[i], chords[i - 1], chords[i])));
    rows.push((0., 1., 0., end(gaps[n - 1], gaps[n - 2], chords[n - 1], chords[n - 2])));
    in_turn(&rows)
}

/// The same for a closed spline, its last point its first: its curvature goes on at every point.
fn round(gaps: &[f64], chords: &[P3]) -> Vec<P3> {
    let n = gaps.len();
    let mut rows: Vec<_> = (0..n)
        .map(|i| {
            let before = (i + n - 1) % n;
            smooth(gaps[before], gaps[i], chords[before], chords[i])
        })
        .collect();
    // The first equation has the last slope in it and the last the first: solved without the two, then put right
    // (Sherman and Morrison's formula).
    let (first, last) = (rows[0].0, rows[n - 1].2);
    let g = -rows[0].1;
    rows[0].1 -= g;
    rows[n - 1].1 -= first * last / g;
    let straight = in_turn(&rows);
    for (i, row) in rows.iter_mut().enumerate() {
        row.3 = [
            if i == 0 {
                g
            } else if i == n - 1 {
                last
            } else {
                0.
            },
            0.,
            0.,
        ];
    }
    let turn: Vec<f64> = in_turn(&rows).iter().map(|p| p[0]).collect();
    let by = mul(add(straight[0], mul(straight[n - 1], first / g)), 1. / (1. + turn[0] + first * turn[n - 1] / g));
    let mut out: Vec<P3> = straight.iter().zip(&turn).map(|(s, t)| sub(*s, mul(by, *t))).collect();
    out.push(out[0]);
    out
}

/// The equation that has the curvature go on where a span `before` long, its chord running `came`, meets one `after` long whose
/// chord runs `goes`: what the slopes at the point before, at this one and at the next are multiplied by, and what they come to.
fn smooth(before: f64, after: f64, came: P3, goes: P3) -> (f64, f64, f64, P3) {
    (after, 2. * (before + after), before, mul(add(mul(came, after), mul(goes, before)), 3.))
}

/// The unknowns of equations that each have the one before, their own and the one after in them.
fn in_turn(rows: &[(f64, f64, f64, P3)]) -> Vec<P3> {
    let mut left: Vec<(f64, P3)> = Vec::with_capacity(rows.len());
    for (i, (before, own, after, sum)) in rows.iter().enumerate() {
        let (c, d) = if i == 0 { (0., [0.; 3]) } else { left[i - 1] };
        let pivot = own - before * c;
        left.push((after / pivot, mul(sub(*sum, mul(d, *before)), 1. / pivot)));
    }
    let mut out = vec![[0.; 3]; rows.len()];
    for i in (0..rows.len()).rev() {
        let next = out.get(i + 1).copied().unwrap_or([0.; 3]);
        out[i] = sub(left[i].1, mul(next, left[i].0));
    }
    out
}

/// The spline through `points` drawn: [`steps`] pieces a span, from its first point, and an open one's last.
pub fn samples(points: &[P3], closed: bool) -> Vec<P3> {
    let spline = Spline::through(points, closed);
    let n = spans(points.len(), closed);
    let s = steps(n, closed);
    let mut out: Vec<P3> = (0..n).flat_map(|i| (0..s).map(move |k| (i, k as f64 / s as f64))).map(|(i, f)| spline.within(i, f).0).collect();
    if !closed && let Some(last) = points.last() {
        out.push(*last);
    }
    out
}
