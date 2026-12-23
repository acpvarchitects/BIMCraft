//! Revolves: a profile, a chain of curves, turned about a straight line of the family, as Revit's Revolve.
//!
//! The profile is drawn in one plane with the axis and on one side of it, touching it at most. Each of its points goes round in
//! steps, a ring of points a step; a point on the axis stays one vertex, the triangles fanning round it. A closed profile makes a
//! solid: turned all the way round, the rings close on the first; part of the way, flat caps close both ends. An open one makes
//! a surface, or a solid when both its ends lie on the axis and it turns all the way round.
use super::frame::{EPS, norm, unit};
use super::geometry::{self, BUDGET, End, Grid, Laid, MAX_FACES, MAX_VERTICES};
use super::{Curve, Mesh};
use crate::family::Expr;
use crate::geom::{self, P2};
use crate::view3d::{P3, add, cross, dot, mul, sub};

/// How near, in mm, a profile's point may lie to the axis and be on it, and to the plane through the axis and be in it: the
/// tolerance curves join within ([`super::JOIN_TOL`]).
const ON_AXIS: f64 = super::JOIN_TOL;
/// How far, in mm, a step's straight chord may come inside the circle the profile's farthest point turns round: a big profile
/// takes more steps, as the budget allows.
const SAG: f64 = 0.5;
/// The fewest steps a quarter turn is cut into.
const QUARTER_STEPS: f64 = 8.;
/// The furthest, in degrees, a revolve may start or end from where its profile is drawn.
const MAX_ANGLE: f64 = 1e6;
/// How near, in degrees, a turn may come to none or to a whole one and be that.
const ANGLE_TOL: f64 = 1e-9;

/// Where a revolve starts by default: where its profile is drawn, 0 degrees.
pub(super) fn no_turn() -> Expr {
    Expr::Number(0.)
}
/// Where a revolve ends by default: all the way round, 360 degrees.
pub(super) fn whole_turn() -> Expr {
    Expr::Number(360.)
}

/// A point of the profile in the half-plane it is drawn in: `s` out from the axis, `h` along it from its first point; `on`, on
/// the axis (`s` 0).
#[derive(Clone, Copy)]
struct Place {
    s: f64,
    h: f64,
    on: bool,
}

/// `profile` turned about the straight line `axis` (two points, neither a spline nor a Bezier) from `start` to `end` degrees,
/// right-handed about the axis run from its first point to its second, 0 where the profile is drawn. Refused when the turn is
/// none or more than a whole one, the profile lies along the axis, isn't in one plane with it, crosses it or crosses itself, or
/// the mesh would pass the budget.
pub fn revolve(profile: &Curve, axis: &Curve, start: f64, end: f64) -> Result<Mesh, String> {
    revolve_laid(profile, axis, start, end).map(|laid| laid.mesh)
}

/// [`revolve`], laid out: its sides a grid of its rings, a column for each point of the profile (a point on the axis the same
/// vertex in every ring), round to the first ring when it turns all the way; its caps, when it has them, its start and end.
pub(super) fn revolve_laid(profile: &Curve, axis: &Curve, start: f64, end: f64) -> Result<Laid, String> {
    if axis.controls.len() != 2 || axis.closed || axis.bezier || axis.spline {
        return Err("A revolve turns about a straight line: pick a line, or a polyline of two points, as its axis".into());
    }
    if !start.is_finite() || !end.is_finite() || start.abs() > MAX_ANGLE || end.abs() > MAX_ANGLE {
        return Err(format!("A revolve's start and end are angles in degrees, each between -{MAX_ANGLE} and {MAX_ANGLE}"));
    }
    let turn = end - start;
    if turn.abs() < ANGLE_TOL || turn.abs() > 360. + ANGLE_TOL {
        return Err("A revolve turns more than 0 and at most 360 degrees: set its end apart from its start, by a whole turn at most".into());
    }
    let whole = turn.abs() >= 360. - ANGLE_TOL;
    let origin = axis.controls[0].origin;
    let along = unit(sub(axis.controls[1].origin, origin))?;
    let points = profile.samples();
    let n = points.len();
    if n < 2 || (profile.closed && n < 3) {
        return Err("The profile has too few points to revolve: draw it of two points or more, three closed".into());
    }

    // Each point's way out from the axis; the farthest is the side the profile is drawn on, its x, and y is a quarter turn on.
    let radial: Vec<(P3, f64)> = points
        .iter()
        .map(|p| {
            let r = sub(*p, origin);
            let h = dot(r, along);
            (sub(r, mul(along, h)), h)
        })
        .collect();
    let (out, far) = radial.iter().fold(([0.; 3], 0.), |(best, most), (r, _)| if norm(*r) > most { (*r, norm(*r)) } else { (best, most) });
    if far <= ON_AXIS {
        return Err("The profile lies along the axis, so turning it makes nothing: draw it beside the axis".into());
    }
    let x = mul(out, 1. / far);
    let y = cross(along, x);
    let mut places = Vec::with_capacity(n);
    for (r, h) in &radial {
        if dot(*r, y).abs() > ON_AXIS {
            return Err("The profile isn't in one plane with the axis: draw it on a plane through the axis".into());
        }
        let s = dot(*r, x);
        if s < -ON_AXIS {
            return Err("The profile crosses the axis: draw it on one side of the axis, touching it at most".into());
        }
        let on = s <= ON_AXIS;
        places.push(Place { s: if on { 0. } else { s }, h: *h, on });
    }

    // Drawn flat in its half-plane, it may not cross or touch itself, and closed it encloses an area.
    let flat: Vec<P2> = places.iter().map(|p| P2(p.s, p.h)).collect();
    let segments = if profile.closed { n } else { n - 1 };
    if crosses_itself(&flat, segments, profile.closed) {
        return Err("The profile crosses or touches itself: draw it as one outline that doesn't".into());
    }
    if profile.closed && geom::area(&flat).abs() < EPS {
        return Err("The profile encloses no area: draw a closed one round an area".into());
    }

    // How many steps: eight a quarter turn at least, more for a big profile, as many as the budget allows.
    let degrees = turn.abs();
    let fewest = ((degrees / 90. * QUARTER_STEPS).ceil() as usize).max(1);
    let widest = places.iter().fold(0f64, |m, p| m.max(p.s));
    let step = if widest > SAG { 2. * (1. - SAG / widest).acos() } else { std::f64::consts::FRAC_PI_2 };
    let smooth = (degrees.to_radians() / step).ceil().min(degrees.ceil()).max(1.) as usize;
    let off = places.iter().filter(|p| !p.on).count();
    let on = n - off;
    let per_step: usize = (0..segments).map(|i| 2 - usize::from(places[i].on) - usize::from(places[(i + 1) % n].on)).sum();
    let capped = profile.closed && !whole;
    let cap_faces = if capped { 2 * (n - 2) } else { 0 };
    let by_vertices = (MAX_VERTICES.saturating_sub(on) / off.max(1)).saturating_sub(usize::from(!whole));
    let by_faces = MAX_FACES.saturating_sub(cap_faces) / per_step.max(1);
    let steps = smooth.max(fewest).min(by_vertices).min(by_faces);
    if steps < fewest || (whole && steps < 3) {
        return Err(format!("{BUDGET}: revolve a profile of fewer points, or turn it less far"));
    }

    // The rings, the first the profile where it is drawn when it starts at 0; a point on the axis is in the first only.
    let rings = if whole { steps } else { steps + 1 };
    let mut vertices = Vec::with_capacity(off * rings + on);
    let mut index: Vec<Vec<usize>> = Vec::with_capacity(rings);
    for k in 0..rings {
        let (sin, cos) = (start + turn * k as f64 / steps as f64).to_radians().sin_cos();
        let way = add(mul(x, cos), mul(y, sin));
        let ring = places
            .iter()
            .enumerate()
            .map(|(i, p)| match index.first() {
                Some(first) if p.on => first[i],
                _ => {
                    vertices.push(add(add(origin, mul(along, p.h)), mul(way, p.s)));
                    vertices.len() - 1
                }
            })
            .collect();
        index.push(ring);
    }
    // A whole turn's last step closes on the first ring.
    let at = |k: usize, i: usize| index[k % rings][i % n];
    let mut faces = Vec::with_capacity(per_step * steps + cap_faces);
    for i in 0..segments {
        let j = (i + 1) % n;
        let (first, second) = (places[i].on, places[j].on);
        if first && second {
            continue; // along the axis: it turns into nothing.
        }
        for k in 0..steps {
            let (a, b, c, d) = (at(k, i), at(k, j), at(k + 1, j), at(k + 1, i));
            if first {
                faces.push([a, b, c]);
            } else if second {
                faces.push([a, b, d]);
            } else {
                faces.push([a, b, c]);
                faces.push([a, c, d]);
            }
        }
    }
    let mut ends = [None, None];
    if capped {
        let ring: Vec<P3> = (0..n).map(|i| vertices[index[0][i]]).collect();
        let mut cap = geometry::cap(&ring)?;
        // The sides run each edge of the first ring from a point to the next, so its cap runs them back, and the last ring's
        // cap the other way round.
        let forward = (0..segments).find(|i| !(places[*i].on && places[(*i + 1) % n].on)).is_some_and(|i| {
            let j = (i + 1) % n;
            cap.iter().any(|t| (0..3).any(|e| t[e] == i && t[(e + 1) % 3] == j))
        });
        if forward {
            for t in &mut cap {
                t.swap(1, 2);
            }
        }
        let last = rings - 1;
        let from = faces.len();
        faces.extend(cap.iter().map(|t| t.map(|i| index[0][i])));
        let middle = faces.len();
        faces.extend(cap.iter().map(|t| [index[last][t[0]], index[last][t[2]], index[last][t[1]]]));
        ends = [
            Some(End { faces: (from..middle).collect(), rim: index[0].clone() }),
            Some(End { faces: (middle..faces.len()).collect(), rim: index[last].clone() }),
        ];
    }
    let closed = profile.closed || (whole && places[0].on && places[n - 1].on);
    let sides = Grid { rows: index, round: profile.closed, around: whole, strips: geometry::even(n, profile.closed, 1) };
    let mesh = Mesh { vertices, faces, closed }.checked()?;
    Ok(Laid { mesh, grids: vec![sides], ends })
}

/// Whether the profile drawn flat (`flat`, its `segments` from each point to the next, round to the first when `closed`) crosses
/// or touches itself, two segments not next to each other.
fn crosses_itself(flat: &[P2], segments: usize, closed: bool) -> bool {
    let n = flat.len();
    let side = |a: P2, b: P2, p: P2| (b - a).cross(p - a);
    for i in 0..segments {
        let (a, b) = (flat[i], flat[(i + 1) % n]);
        for j in i + 2..segments {
            if closed && i == 0 && j == segments - 1 {
                continue;
            }
            let (c, d) = (flat[j], flat[(j + 1) % n]);
            let touch = geom::dist_to_segment(a, c, d) < EPS
                || geom::dist_to_segment(b, c, d) < EPS
                || geom::dist_to_segment(c, a, b) < EPS
                || geom::dist_to_segment(d, a, b) < EPS;
            if touch || (side(a, b, c) * side(a, b, d) < 0. && side(c, d, a) * side(c, d, b) < 0.) {
                return true;
            }
        }
    }
    false
}
