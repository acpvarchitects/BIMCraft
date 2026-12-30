//! Circles, arcs and ellipses of an adaptive family, as Revit's Circle, Center-ends Arc and Ellipse draw them. A circle and an
//! ellipse stand about a point, in one of its three planes, their radii (and an ellipse's turn) numbers or formulas of the
//! family's parameters: they move and turn with the point. An arc runs from one point through a second to a third, so it always
//! ends where its points are, and lines drawn from them stay joined to it. They are drawn and built with straight pieces, each a
//! fixed part of a turn ([`Conic::steps`]). Detail:
//! [adaptive families](../../../../docs/areas/adaptive-families.md#circles-arcs-and-ellipses).

use super::frame::{Frame, norm, unit};
use super::{JOIN_TOL, P3, add, cross, dot, mul, sub};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// How many straight pieces a whole turn is drawn and built with.
pub const TURN_STEPS: usize = 64;

/// The most times a form halves the number of those pieces to come within its budget: a whole turn with 16.
pub const MOST_HALVED: u32 = 2;

/// The largest radius, mm: past it three points are taken to be in a line.
const MAX_RADIUS: f64 = 1e9;

/// Part or all of a circle or an ellipse: from `centre` + `x`, turning towards `centre` + `y`, through `sweep` radians. `x` and
/// `y` are square to each other, as long as its radii.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Conic {
    pub centre: P3,
    pub x: P3,
    pub y: P3,
    pub sweep: f64,
    /// How many times its straight pieces are halved in number, where a form's budget has no room for all ([`Conic::coarser`]).
    #[serde(skip)]
    pub halved: u32,
}

impl Conic {
    /// All of the circle or ellipse about `frame`'s origin in its XY plane, `radii` along its axes, the first turned `rotation`
    /// degrees from the frame's X towards its Y.
    pub fn round(frame: &Frame, radii: [f64; 2], rotation: f64) -> Result<Conic, String> {
        for r in radii {
            if !(r > JOIN_TOL && r <= MAX_RADIUS) {
                return Err(format!("A radius of {r} mm can't be drawn: give one of more than {JOIN_TOL} mm, up to {MAX_RADIUS} mm"));
            }
        }
        let (sin, cos) = rotation.to_radians().sin_cos();
        let u = add(mul(frame.x, cos), mul(frame.y, sin));
        let v = sub(mul(frame.y, cos), mul(frame.x, sin));
        Ok(Conic { centre: frame.origin, x: mul(u, radii[0]), y: mul(v, radii[1]), sweep: TAU, halved: 0 })
    }

    /// The arc from `a` through `m` to `b`.
    pub fn through(a: P3, m: P3, b: P3) -> Result<Conic, String> {
        let (u, v) = (sub(m, a), sub(b, a));
        if norm(u) <= JOIN_TOL || norm(v) <= JOIN_TOL || norm(sub(b, m)) <= JOIN_TOL {
            return Err("Two of the arc's three points are in one place: move one".into());
        }
        let n = cross(u, v);
        let nn = dot(n, n);
        // The circle's centre, from `a`; as the three come into a line `nn` goes to nothing and the radius past any size.
        let out = mul(add(mul(cross(n, u), dot(v, v)), mul(cross(v, n), dot(u, u))), 0.5 / nn);
        let radius = norm(out);
        if !radius.is_finite() || radius > MAX_RADIUS {
            return Err("The arc's three points are in a line: move one off it".into());
        }
        let centre = add(a, out);
        let x = mul(out, -1.);
        let y = cross(unit(n)?, x);
        let to = sub(b, centre);
        let angle = dot(to, y).atan2(dot(to, x));
        let sweep = if angle <= 0. { angle + TAU } else { angle };
        Ok(Conic { centre, x, y, sweep, halved: 0 })
    }

    /// Where it is a fraction `t` of the way round.
    pub fn point(&self, t: f64) -> P3 {
        let (sin, cos) = (self.sweep * t).sin_cos();
        add(self.centre, add(mul(self.x, cos), mul(self.y, sin)))
    }

    /// Which way it runs there.
    pub fn tangent(&self, t: f64) -> P3 {
        let (sin, cos) = (self.sweep * t).sin_cos();
        sub(mul(self.y, cos), mul(self.x, sin))
    }

    /// The radius of a circle or an arc of one; none for an ellipse.
    pub fn radius(&self) -> Option<f64> {
        let (a, b) = (norm(self.x), norm(self.y));
        ((a - b).abs() <= a.max(b) * 1e-9).then_some(a)
    }

    /// How many straight pieces it is drawn and built with: [`TURN_STEPS`] for a whole turn, and for a part of one the first of 4,
    /// 8, 16, … that turns no more a piece, so the pieces of arcs of different lengths fall together in a loft.
    pub fn steps(&self) -> usize {
        let wanted = TURN_STEPS as f64 * self.sweep / TAU - 1e-6;
        let mut n = 4;
        while n < TURN_STEPS && (n as f64) < wanted {
            n *= 2;
        }
        (n >> self.halved.min(MOST_HALVED)).max(4)
    }

    /// It drawn with its pieces halved in number `times` times, up to [`MOST_HALVED`].
    pub fn coarser(self, times: u32) -> Conic {
        Conic { halved: times.min(MOST_HALVED), ..self }
    }

    /// The whole of it begun, and run round, so that it lies as near `ring` as it can, point for point: `ring` a loft's profile
    /// beside it, at even steps round, which runs round `normal` (any length). As it is where no way to begin is nearer than
    /// another, as when `ring` lies square to its plane.
    pub fn begun(self, ring: &[P3], normal: P3) -> Conic {
        let y = if dot(cross(self.x, self.y), normal) < 0. { mul(self.y, -1.) } else { self.y };
        // Begun `t` round, its points' products with the ring's come to a cos t + b sin t: most where the two lie nearest.
        let (mut a, mut b, mut size) = (0., 0., 0.);
        for (i, p) in ring.iter().enumerate() {
            let (sin, cos) = (TAU * i as f64 / ring.len() as f64).sin_cos();
            a += dot(*p, add(mul(self.x, cos), mul(y, sin)));
            b += dot(*p, sub(mul(y, cos), mul(self.x, sin)));
            size += norm(*p) * norm(self.x).max(norm(y));
        }
        let r = a.hypot(b);
        if !(r.is_finite() && r > 1e-6 * size) {
            return self;
        }
        let (cos, sin) = (a / r, b / r);
        Conic { x: add(mul(self.x, cos), mul(y, sin)), y: sub(mul(y, cos), mul(self.x, sin)), ..self }
    }
}
