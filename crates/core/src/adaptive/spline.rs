//! Splines through points, as Revit's Spline Through Points: a smooth curve through each of its points in turn. Each span
//! between two points is the cubic that leaves the one and reaches the next heading along the line between their neighbours
//! (a uniform Catmull–Rom spline); past an open spline's ends its points go on as the parabola through its first three or
//! last three would, so a spline through three points is that parabola and one through two the straight line between them.
//! Points a few degrees apart on a circle give a curve within a hair of the arc. A loft through splines runs as smoothly
//! from one to the next (`geometry::loft`). Detail: [adaptive families](../../../../docs/areas/adaptive-families.md#splines).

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

/// Point `k` of a spline through `points`: past an open one's ends, where the parabola through its last three points (two:
/// the line through them) goes on to; a closed one's round again from its first.
fn at(points: &[P3], closed: bool, k: isize) -> P3 {
    let n = points.len() as isize;
    let p = |i: isize| points.get(i.clamp(0, (n - 1).max(0)) as usize).copied().unwrap_or([0.; 3]);
    if closed && n > 0 {
        return p(k.rem_euclid(n));
    }
    match k {
        k if k < 0 && n >= 3 => add(sub(mul(p(0), 3.), mul(p(1), 3.)), p(2)),
        k if k < 0 => sub(mul(p(0), 2.), p(1)),
        k if k >= n && n >= 3 => add(sub(mul(p(n - 1), 3.), mul(p(n - 2), 3.)), p(n - 3)),
        k if k >= n => sub(mul(p(n - 1), 2.), p(n - 2)),
        k => p(k),
    }
}

/// Where span `i` of the spline through `points` is a fraction `f` of the way from point `i` to the next, and which way it runs
/// there: its derivative by `f`, as long as the span is.
pub fn span(points: &[P3], closed: bool, i: usize, f: f64) -> (P3, P3) {
    let i = i as isize;
    let (p0, p1, p2, p3) = (at(points, closed, i - 1), at(points, closed, i), at(points, closed, i + 1), at(points, closed, i + 2));
    // ½·(2·p1 + (p2 − p0)·f + (2·p0 − 5·p1 + 4·p2 − p3)·f² + (3·p1 − p0 − 3·p2 + p3)·f³)
    let a = sub(p2, p0);
    let b = add(sub(mul(p0, 2.), mul(p1, 5.)), sub(mul(p2, 4.), p3));
    let c = add(sub(mul(p1, 3.), p0), sub(p3, mul(p2, 3.)));
    let point = mul(add(add(mul(p1, 2.), mul(a, f)), add(mul(b, f * f), mul(c, f * f * f))), 0.5);
    let along = mul(add(a, add(mul(b, 2. * f), mul(c, 3. * f * f))), 0.5);
    (point, along)
}

/// The spline through `points` drawn: [`steps`] pieces a span, from its first point, and an open one's last.
pub fn samples(points: &[P3], closed: bool) -> Vec<P3> {
    let n = spans(points.len(), closed);
    let s = steps(n, closed);
    let mut out: Vec<P3> =
        (0..n).flat_map(|i| (0..s).map(move |k| (i, k as f64 / s as f64))).map(|(i, f)| span(points, closed, i, f).0).collect();
    if !closed && let Some(last) = points.last() {
        out.push(*last);
    }
    out
}
