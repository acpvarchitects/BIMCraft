//! The ground under a point: the tops of the project's toposolids and their sub-divisions held once, and asked how high
//! they stand at a point in plan and which way they fall there ([the site](../../../../docs/areas/site.md#ground-height)).
//! What stands on the ground reads it here: scattered components, a retaining wall, and `ground_at` for agents.

use serde_json::{Value, json};

use crate::commands::{absent, bad, hundredth, id_opt, only, point_opt, points};
use crate::engine::Session;
use crate::geom::{self, P2};
use crate::model::{Element, Id, MAX_POINTS, Model, TOL};
use crate::site::topo::{self, Piece};
use crate::walls::Plane;

/// The tops of some toposolids, each with its box in plan, ready to be asked about many points.
pub struct Ground {
    tops: Vec<(Id, [P2; 2], Vec<Piece>)>,
    /// Toposurfaces, each with what is kept of it: read where a reading is asked ([`Ground::read`]), never stood on.
    surfaces: Vec<(Id, std::sync::Arc<crate::site::toposurface::Kept>)>,
}

/// Two tops nearer in height than this at their shared edge meet there; further, one stands a step over the other, mm.
const STEP: f64 = 0.1;
/// How much nearer a point is to a hairline piece than to any other when it is that one's, mm: a file has its points to a
/// hundredth, so with another as near it may be on either.
const INSIDE: f64 = 0.01;

/// The point of simple `ring` nearest `q`: `q` itself in it, else one of its edge.
pub(crate) fn nearest(ring: &[P2], q: P2) -> P2 {
    if geom::contains(ring, q) {
        return q;
    }
    let edges = geom::ring_edges(ring).map(|(a, b)| a + (b - a) * geom::param_on_segment(q, a, b));
    edges.min_by(|a, b| a.dist(q).total_cmp(&b.dist(q))).unwrap_or(q)
}

/// The point of simple `ring` a height is read at for `q`: `q` itself in it or on its edge, the nearest point of its edge
/// within a hair ([`TOL`]) of it, so a point on an edge two pieces share is in one of them. None further off, however near
/// the line of an edge `q` lies: a hairline piece has nothing to say past its ends.
pub(crate) fn foot(ring: &[P2], q: P2) -> Option<P2> {
    let wide = (P2(f64::INFINITY, f64::INFINITY), P2(f64::NEG_INFINITY, f64::NEG_INFINITY));
    let (lo, hi) = ring.iter().fold(wide, |(lo, hi), p| (P2(lo.0.min(p.0), lo.1.min(p.1)), P2(hi.0.max(p.0), hi.1.max(p.1))));
    let by_it = q.0 >= lo.0 - TOL && q.1 >= lo.1 - TOL && q.0 <= hi.0 + TOL && q.1 <= hi.1 + TOL;
    if ring.len() < 3 || !by_it {
        return None;
    }
    let on = nearest(ring, q);
    let away = on.dist(q);
    // Off it by a rounding is on it.
    if away <= 1e-6 { Some(q) } else { (away < TOL).then_some(on) }
}

/// Whether `q` is in `ring`, or within a hair of its edge.
pub(crate) fn in_ring(ring: &[P2], q: P2) -> bool {
    foot(ring, q).is_some()
}

/// Whether `ring` is thinner than the hair's allowance: the triangles a triangulation leaves between points that all but
/// line up. Such a piece is never far from its neighbours, and its plane may stand nearly upright.
fn hairline(ring: &[P2]) -> bool {
    let round: f64 = geom::ring_edges(ring).map(|(a, b)| a.dist(b)).sum();
    geom::area(ring).abs() <= TOL * round / 2.0
}

/// A piece that answers for a point: what its caller knows it by, where it is read, how far from the point that is, the height
/// there, its plane, its place among them, and whether it is a hairline.
struct Answer<T> {
    of: T,
    on: P2,
    off: f64,
    z: f64,
    plane: Plane,
    place: usize,
    thin: bool,
}

/// The one of `pieces` that says how the ground stands at `q`: the nearest, the one `before` puts first where several are
/// as near. A hairline piece gives way to another as near but for [`INSIDE`]. With `steps`, one within a hair of `q` that
/// stands a step from the nearest there is weighed by `before` too. A piece `q` is beside is read at its edge, never on
/// along its plane.
fn pick<'a, T: Copy>(
    pieces: impl IntoIterator<Item = (T, &'a Piece)>,
    q: P2,
    steps: bool,
    before: impl Fn(&Answer<T>, &Answer<T>) -> bool,
) -> Option<(T, f64, Plane)> {
    let found = pieces.into_iter().enumerate().filter_map(|(place, (of, (ring, plane)))| {
        let on = foot(ring, q)?;
        Some(Answer { of, on, off: on.dist(q), z: plane.at(on), plane: *plane, place, thin: hairline(ring) })
    });
    let near: Vec<Answer<T>> = found.filter(|a| a.z.is_finite()).collect();
    let least = |thin: bool| near.iter().filter(|a| a.thin == thin).map(|a| a.off).fold(f64::INFINITY, f64::min);
    let (solid, hair) = (least(false), least(true));
    let thin = hair + INSIDE < solid;
    let as_near = if thin { hair } else { solid } + 1e-6;
    let first = |best, a| if before(a, best) { a } else { best };
    let nearest = near.iter().filter(|a| a.thin == thin && a.off <= as_near).reduce(first)?;
    let apart = |a: &&Answer<T>| steps && (thin || !a.thin) && a.off > as_near && (a.z - nearest.plane.at(a.on)).abs() > STEP;
    let a = near.iter().filter(apart).fold(nearest, first);
    Some((a.of, a.z, a.plane))
}

/// The highest of `pieces` of one top at `q`, each told by what it is given with: which, how high, and its plane. The
/// rules are [`pick`]'s; tops that lie over each other are asked each on its own, as [`Ground::at`] does.
pub(crate) fn highest<'a, T: Copy>(pieces: impl IntoIterator<Item = (T, &'a Piece)>, q: P2) -> Option<(T, f64, Plane)> {
    pick(pieces, q, true, |a, b| a.z > b.z)
}

/// The highest at `q` of `tops` that may lie over each other or stand a step apart, each asked on its own: the piece, and
/// how high.
pub(crate) fn highest_of<'a, T: IntoIterator<Item = &'a Piece>>(tops: impl IntoIterator<Item = T>, q: P2) -> Option<(&'a Piece, f64)> {
    let each = tops.into_iter().filter_map(|top| highest(top.into_iter().map(|piece| (piece, piece)), q));
    each.map(|(piece, z, _)| (piece, z)).reduce(|best, top| if top.1 > best.1 { top } else { best })
}

/// The nearest of `pieces` at `q`, the first where several are as near, and how high it is there: for a top whose pieces
/// lie nowhere over each other. The rules are [`pick`]'s.
pub(crate) fn first<'a>(pieces: impl IntoIterator<Item = &'a Piece>, q: P2) -> Option<(&'a Piece, f64)> {
    pick(pieces.into_iter().map(|piece| (piece, piece)), q, false, |a, b| a.place < b.place).map(|(piece, z, _)| (piece, z))
}

impl Ground {
    /// The ground of `m`: every toposolid's top and every sub-division's, or with `only`, that toposolid's (with its
    /// sub-divisions when it is a ground of its own).
    pub fn of(m: &Model, only: Option<Id>) -> Ground {
        let look = m.lookup();
        let host = only.map(|id| m.guid(id));
        let mut tops = Vec::new();
        for id in look.rare("toposolid") {
            let Some(Element::Toposolid(t)) = m.elements.get(id) else { continue };
            if only.is_some_and(|o| o != id) && (host.is_none() || t.host != host) {
                continue;
            }
            let pieces = topo::top(m, t);
            let (mut lo, mut hi) = (P2(f64::INFINITY, f64::INFINITY), P2(f64::NEG_INFINITY, f64::NEG_INFINITY));
            for q in pieces.iter().flat_map(|(ring, _)| ring.iter()) {
                lo = P2(lo.0.min(q.0), lo.1.min(q.1));
                hi = P2(hi.0.max(q.0), hi.1.max(q.1));
            }
            if !pieces.is_empty() {
                tops.push((id, [lo, hi], pieces));
            }
        }
        Ground { tops, surfaces: Vec::new() }
    }

    /// The ground of `m` as a reading takes it: [`Ground::of`], and the toposurfaces too (or with `only` a toposurface,
    /// that one alone). Nothing is hosted on a toposurface, so what stands on the ground asks [`Ground::of`].
    pub fn read(m: &Model, only: Option<Id>) -> Ground {
        if let Some((id, t)) = only.and_then(|id| m.toposurfaces().find(|(i, _)| *i == id)) {
            return Ground { tops: Vec::new(), surfaces: vec![(id, m.toposurface_kept(t))] };
        }
        let mut ground = Ground::of(m, only);
        if only.is_none() {
            ground.surfaces = m.toposurfaces().map(|(id, t)| (id, m.toposurface_kept(t))).collect();
        }
        ground
    }

    /// Whether there is no ground at all.
    pub fn is_empty(&self) -> bool {
        self.tops.is_empty() && self.surfaces.is_empty()
    }

    /// The ground at `q`: the toposolid (or sub-division) whose top is highest there, how high, mm in the project's z,
    /// and that top's plane. None where no toposolid lies under `q`.
    pub fn at(&self, q: P2) -> Option<(Id, f64, Plane)> {
        self.piece(q).map(|(id, (_, plane), z)| (id, z, *plane))
    }

    /// [`at`](Self::at), with the piece that answers.
    pub(crate) fn piece(&self, q: P2) -> Option<(Id, &Piece, f64)> {
        let near =
            self.tops.iter().filter(|(_, [lo, hi], _)| q.0 >= lo.0 - TOL && q.1 >= lo.1 - TOL && q.0 <= hi.0 + TOL && q.1 <= hi.1 + TOL);
        // Each top on its own: a hairline piece gives way to its own top's others, never to a lower top under it.
        let solids = near.filter_map(|(id, _, pieces)| highest_of([pieces], q).map(|(piece, z)| (*id, piece, z)));
        let surfaces = self.surfaces.iter().filter_map(|(id, kept)| kept.index.at(&kept.pieces, q).map(|(piece, z)| (*id, piece, z)));
        solids.chain(surfaces).reduce(|best, top| if top.2 > best.2 { top } else { best })
    }

    /// How high the ground stands at `q`, mm in the project's z.
    pub fn height(&self, q: P2) -> Option<f64> {
        self.at(q).map(|(_, z, _)| z)
    }

    /// Where the ground breaks along the line from `a` to `b`: how far along it, mm, the line crosses an edge of a piece
    /// of a top, in order, with both its ends. Between two of them the ground under the line is one plane.
    pub fn breaks(&self, a: P2, b: P2) -> Vec<f64> {
        let len = (b.0 - a.0).hypot(b.1 - a.1);
        let mut out = vec![0.0, len];
        if !(len.is_finite() && len > 1e-6) {
            return vec![0.0];
        }
        let u = P2((b.0 - a.0) / len, (b.1 - a.1) / len);
        let (lo, hi) = (P2(a.0.min(b.0), a.1.min(b.1)), P2(a.0.max(b.0), a.1.max(b.1)));
        for (_, [tl, th], pieces) in &self.tops {
            if hi.0 < tl.0 - TOL || hi.1 < tl.1 - TOL || lo.0 > th.0 + TOL || lo.1 > th.1 + TOL {
                continue;
            }
            for (ring, _) in pieces {
                let n = ring.len();
                for i in 0..n {
                    let (Some(c), Some(d)) = (ring.get(i), ring.get((i + 1) % n)) else { continue };
                    // A corner within a hair of the line: the pieces beside a hairline one the line runs in end there.
                    let w = P2(c.0 - a.0, c.1 - a.1);
                    let past = w.dot(u);
                    if w.cross(u).abs() <= TOL && past > 1e-3 && past < len - 1e-3 {
                        out.push(past);
                    }
                    let e = P2(d.0 - c.0, d.1 - c.1);
                    // Within a hair of an edge the ground is read at the nearest of it: past where that is its end, on there.
                    for end in [*c, *d] {
                        let s = (end - a).dot(e) / u.dot(e);
                        if s > 1e-3 && s < len - 1e-3 && (a + u * s).dist(end) <= TOL {
                            out.push(s);
                        }
                    }
                    // Where the line through a and b meets the edge's: none when they run alike.
                    let cross = u.0 * e.1 - u.1 * e.0;
                    if cross.abs() < 1e-12 {
                        continue;
                    }
                    let along = (w.0 * e.1 - w.1 * e.0) / cross;
                    let on_edge = (w.0 * u.1 - w.1 * u.0) / cross;
                    if along > 1e-3 && along < len - 1e-3 && (-1e-9..=1.0 + 1e-9).contains(&on_edge) {
                        out.push(along);
                    }
                }
            }
        }
        out.sort_by(f64::total_cmp);
        out.dedup_by(|x, y| (*x - *y).abs() < 1e-3);
        out
    }
}

/// The toposolid `key` of command `c` names, if it names one.
pub(crate) fn toposolid_opt(c: &str, m: &Model, p: &Value, key: &str) -> Result<Option<Id>, String> {
    let Some(g) = id_opt(c, p, key)? else { return Ok(None) };
    let id = m.elements.id(g).ok_or_else(|| bad(c, format!("no element {g}")))?;
    match m.elements.get(id) {
        Some(Element::Toposolid(_)) => Ok(Some(id)),
        _ => Err(bad(c, format!("`{key}`: {id} is not a toposolid"))),
    }
}

/// A compass bearing, degrees clockwise from north (+y), of the direction `d` in plan: 0 north, 90 east.
fn bearing(d: P2) -> f64 {
    let b = d.0.atan2(d.1).to_degrees();
    hundredth(if b < 0.0 { b + 360.0 } else { b }) % 360.0
}

/// The `ground_at` command.
pub fn ground_at(s: &mut Session, p: &Value) -> Result<Value, String> {
    let c = "ground_at";
    only(c, p, &["at", "points", "id"])?;
    let m = &s.model;
    let asked: Vec<P2> = match (point_opt(c, p, "at")?, absent(p.get("points"))) {
        (Some(q), true) => vec![q],
        (None, false) => points(c, p, "points")?,
        _ => return Err(bad(c, "give `at` [x, y], one point, or `points` [[x, y], …], several")),
    };
    if asked.len() > MAX_POINTS {
        return Err(bad(c, format!("`points` has more than {MAX_POINTS} points")));
    }
    // `id` may be a toposurface: read alone, as a toposolid is with its sub-divisions.
    let only = match id_opt(c, p, "id")?.and_then(|g| m.elements.id(g)) {
        Some(id) if matches!(m.elements.get(id), Some(Element::Toposurface(_))) => Some(id),
        _ => toposolid_opt(c, m, p, "id")?,
    };
    let ground = Ground::read(m, only);
    // True north from project north: a direction in plan as the active site's map turns it.
    let site = m.site();
    let origin = site.to_shared([0.0; 3]);
    let on_map = |d: P2| {
        let q = site.to_shared([d.0, d.1, 0.0]);
        P2(q[0] - origin[0], q[1] - origin[1])
    };
    let read: Vec<Value> = asked
        .iter()
        .map(|q| match ground.at(*q) {
            Some((id, z, plane)) => {
                let slope = plane.g.0.hypot(plane.g.1);
                // The way down: against the gradient; none on the level.
                let down = (slope > 1e-9).then_some(P2(-plane.g.0 / slope, -plane.g.1 / slope));
                json!({
                    "at": q,
                    "id": id,
                    "z": hundredth(z),
                    "slope": hundredth(slope * 100.0),
                    "slope_degrees": hundredth(slope.atan().to_degrees()),
                    "aspect": down.map(bearing),
                    "aspect_true": down.map(|d| bearing(on_map(d))),
                })
            }
            None => json!({"at": q, "id": null, "z": null, "slope": null, "slope_degrees": null, "aspect": null, "aspect_true": null}),
        })
        .collect();
    Ok(json!({"points": read}))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ground of one top, of triangles given by their corners in space.
    fn of(triangles: &[[[f64; 3]; 3]]) -> Ground {
        let pieces: Vec<Piece> =
            triangles.iter().map(|t| (t.iter().map(|p| P2(p[0], p[1])).collect(), Plane::of(t).expect("no upright piece"))).collect();
        let all = pieces.iter().flat_map(|(r, _)| r.iter());
        let (lo, hi) =
            all.fold((P2(1e9, 1e9), P2(-1e9, -1e9)), |(lo, hi), q| (P2(lo.0.min(q.0), lo.1.min(q.1)), P2(hi.0.max(q.0), hi.1.max(q.1))));
        Ground { tops: vec![(100_000, [lo, hi], pieces)], surfaces: Vec::new() }
    }

    /// Two triangles that make the rectangle from `lo` to `hi`, level at `z`.
    fn level(lo: (f64, f64), hi: (f64, f64), z: f64) -> [[[f64; 3]; 3]; 2] {
        let [a, b, c, d] = [[lo.0, lo.1, z], [hi.0, lo.1, z], [hi.0, hi.1, z], [lo.0, hi.1, z]];
        [[a, b, c], [a, c, d]]
    }

    fn near(got: Option<f64>, z: f64) -> bool {
        got.is_some_and(|got| (got - z).abs() < 0.01)
    }

    #[test]
    fn a_hairline_piece_holds_no_point_past_its_ends() {
        // A metre long and a tenth of a millimetre wide, along the slant of y = x / 2.
        let hair = [P2(0.0, 0.0), P2(1000.0, 500.0), P2(500.0, 250.1)];
        assert!(in_ring(&hair, P2(500.0, 250.0)) && in_ring(&hair, P2(1000.0, 500.0)) && in_ring(&hair, P2(200.0, 100.5)));
        assert!(!in_ring(&hair, P2(2000.0, 1000.0)) && !in_ring(&hair, P2(-100.0, -50.0)) && !in_ring(&hair, P2(1002.0, 501.0)));
        // Nor does a sharp corner reach past its tip.
        let sharp = [P2(0.0, 0.0), P2(10_000.0, -10.0), P2(10_000.0, 10.0)];
        assert!(in_ring(&sharp, P2(0.0, 0.0)) && in_ring(&sharp, P2(-0.5, 0.0)) && !in_ring(&sharp, P2(-500.0, 0.0)));
    }

    #[test]
    fn a_thin_steep_piece_does_not_decide_the_height_beside_it() {
        // Level ground at 100 either side of y = 1000, and between the two a piece that dips or climbs 5 m within its width.
        for (width, z) in [(0.1, 5100.0), (0.1, -4900.0), (0.9, 5100.0)] {
            let mut pieces = vec![[[0.0, 1000.0, 100.0], [4000.0, 1000.0, 100.0], [2000.0, 1000.0 + width, z]]];
            pieces.extend(level((0.0, 0.0), (4000.0, 1000.0), 100.0));
            pieces.extend(level((0.0, 1000.0), (4000.0, 2000.0), 100.0));
            let g = of(&pieces);
            for y in [999.2, 999.9, 1001.0, 1001.8] {
                assert!(near(g.height(P2(2000.0, y)), 100.0), "{width} {z} {y}: {:?}", g.height(P2(2000.0, y)));
            }
        }
        // One 3 mm wide, a real part of the ground: over it its own height, beside it the ground's there, and its slope.
        let mut pieces = vec![[[0.0, 1000.0, 100.0], [4000.0, 1000.0, 100.0], [2000.0, 1003.0, 3100.0]]];
        pieces.extend(level((0.0, 0.0), (4000.0, 1000.0), 100.0));
        let g = of(&pieces);
        assert!(near(g.height(P2(2000.0, 1001.5)), 1600.0));
        let (_, z, plane) = g.at(P2(2000.0, 999.5)).unwrap();
        assert_eq!((z, plane.g.length()), (100.0, 0.0));
        // Beyond the ground's edge by half a millimetre, the edge's height, not one read on up the slope.
        let steep = of(&[[[0.0, 0.0, 0.0], [3.0, 0.0, 3000.0], [0.0, 4000.0, 0.0]]]);
        assert!(near(steep.height(P2(-0.5, 2000.0)), 0.0), "{:?}", steep.height(P2(-0.5, 2000.0)));
    }

    #[test]
    fn a_point_on_an_edge_or_a_corner_finds_the_ground() {
        // Turned, so no edge is on an axis and no point of one is exact.
        let (sin, cos) = 0.3f64.sin_cos();
        let turn = |p: [f64; 3]| [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos, p[2]];
        let pieces: Vec<[[f64; 3]; 3]> = [level((0.0, 0.0), (5000.0, 5000.0), 700.0), level((5000.0, 0.0), (9000.0, 5000.0), 700.0)]
            .iter()
            .flatten()
            .map(|t| t.map(turn))
            .collect();
        let g = of(&pieces);
        for t in &pieces {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                for k in 0..=20 {
                    let s = f64::from(k) / 20.0;
                    let q = P2(a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s);
                    assert!(near(g.height(q), 700.0), "{q:?}");
                    // As a file has it, to a hundredth, or half a millimetre off.
                    assert!(near(g.height(P2(hundredth(q.0), hundredth(q.1))), 700.0) && near(g.height(P2(q.0 + 0.5, q.1 - 0.5)), 700.0));
                }
            }
        }
        assert_eq!(g.height(P2(-10.0, -10.0)), None);
    }

    #[test]
    fn ground_of_thin_pieces_alone_still_answers() {
        let g = of(&[
            [[0.0, 0.0, 0.0], [1000.0, 0.0, 1000.0], [0.0, 0.4, 0.0]],
            [[1000.0, 0.0, 1000.0], [1000.0, 0.4, 1000.0], [0.0, 0.4, 0.0]],
        ]);
        for (q, z) in [(P2(500.0, 0.2), 500.0), (P2(0.0, 0.0), 0.0), (P2(1000.0, 0.4), 1000.0), (P2(250.0, 0.9), 250.0)] {
            assert!(near(g.height(q), z), "{q:?}: {:?}", g.height(q));
        }
        assert_eq!(g.height(P2(1500.0, 0.2)), None);
    }

    #[test]
    fn at_a_vertical_step_the_higher_top_is_the_ground() {
        let mut pieces = level((0.0, 0.0), (1000.0, 1000.0), 100.0).to_vec();
        pieces.extend(level((1000.0, 0.0), (2000.0, 1000.0), 900.0));
        for pieces in [pieces.clone(), pieces.into_iter().rev().collect()] {
            let g = of(&pieces);
            // On the step, and within the hair's allowance to either side of it.
            let read = [998.0, 999.5, 1000.0, 1000.5].map(|x| g.height(P2(x, 300.0)));
            assert_eq!(read, [Some(100.0), Some(900.0), Some(900.0), Some(900.0)]);
        }
    }

    #[test]
    fn a_higher_top_of_hairlines_side_by_side_still_stands_over_the_ground_under_it() {
        // Solid ground at 100, and over it a top whose edge is ten strips of 0.4 mm: in the middle of them no solid piece of
        // that top is within a millimetre, and the ground under it is another top's.
        let mut g = of(&level((-1000.0, -1000.0), (3000.0, 3000.0), 100.0));
        let strips = (0..10).flat_map(|i| level((0.0, f64::from(i) * 0.4), (2000.0, f64::from(i + 1) * 0.4), 3100.0));
        let upper: Vec<_> = strips.chain(level((0.0, 4.0), (2000.0, 2000.0), 3100.0)).collect();
        g.tops.extend(of(&upper).tops.into_iter().map(|(_, bounds, pieces)| (100_001, bounds, pieces)));
        for _ in 0..2 {
            for y in [0.1, 1.0, 2.0, 2.9, 3.5, 1000.0] {
                assert_eq!(g.at(P2(700.0, y)).map(|(id, z, _)| (id, z)), Some((100_001, 3100.0)), "{y} mm in");
            }
            assert_eq!(g.at(P2(700.0, -2.0)).map(|(id, z, _)| (id, z)), Some((100_000, 100.0)));
            g.tops.reverse();
        }
    }

    #[test]
    fn a_point_well_inside_a_thin_piece_is_on_it() {
        // 1.5 mm wide at one end, and 3 m up there: a part of the ground all the same, where the point is truly in it.
        let g = of(&[
            [[0.0, 0.0, 3000.0], [6000.0, 0.0, 0.0], [0.0, 1.5, 0.0]],
            [[0.0, 1.5, 0.0], [6000.0, 0.0, 0.0], [6000.0, 2000.0, 0.0]],
            [[0.0, 1.5, 0.0], [6000.0, 2000.0, 0.0], [0.0, 2000.0, 0.0]],
        ]);
        assert!(near(g.height(P2(100.0, 1.1)), 750.0), "{:?}", g.height(P2(100.0, 1.1)));
        assert!(near(g.height(P2(100.0, 1.6)), 0.0), "{:?}", g.height(P2(100.0, 1.6)));
        // Its edge is at y = 1.475 there: 0.015 mm in it is in it, and 0.005 mm is a rounding, which its neighbour answers for.
        assert!(near(g.height(P2(100.0, 1.46)), 30.0), "{:?}", g.height(P2(100.0, 1.46)));
        assert!(near(g.height(P2(100.0, 1.47)), 0.0), "{:?}", g.height(P2(100.0, 1.47)));
        // Its other edge is the ground's own, with no neighbour across it: on it, within a rounding and past it by a hair.
        for (x, y, z) in [(3000.0, 0.0, 1500.0), (3000.0, 0.007, 1486.0), (3000.0, -0.007, 1500.0), (4500.0, -0.3, 750.0)] {
            assert!(near(g.height(P2(x, y)), z), "{x} {y}: {:?}, not {z}", g.height(P2(x, y)));
        }
    }

    #[test]
    fn the_ground_under_a_line_beside_a_steep_piece_is_its_edges() {
        let steep = of(&[[[0.0, 0.0, 0.0], [3.0, 0.0, 3000.0], [0.0, 4000.0, 0.0]]]);
        // Alongside, and at a slant to its edge.
        for (a, b) in [(-0.5, -0.5), (-0.2, -0.8), (-0.8, -0.2)] {
            let line = crate::site::retaining::under(&steep, P2(a, 1000.0), P2(b, 2000.0)).unwrap();
            assert!(!line.is_empty() && line.iter().all(|(_, z)| z.abs() < 0.01), "{a} {b}: {line:?}");
        }
        // Round the end of its edge: what is read along the line is the ground's height, on the edge's end and off it.
        let (a, b) = (P2(-0.5, -0.6), P2(2.0, -0.1));
        let line = crate::site::retaining::under(&steep, a, b).unwrap();
        let len = a.dist(b);
        for k in 0..=100 {
            let s = len * f64::from(k) / 100.0;
            let w = line.windows(2).find(|w| s <= w[1].0 + 1e-6).unwrap();
            let z = w[0].1 + (w[1].1 - w[0].1) * (s - w[0].0) / (w[1].0 - w[0].0);
            let on = steep.height(a + (b - a) * (s / len)).unwrap();
            assert!((z - on).abs() < 1.0, "{s}: {z}, not {on}: {line:?}");
        }
        // Over a step it has both its sides.
        let mut pieces = level((0.0, 0.0), (1000.0, 1000.0), 100.0).to_vec();
        pieces.extend(level((1000.0, 0.0), (2000.0, 1000.0), 900.0));
        let line = crate::site::retaining::under(&of(&pieces), P2(500.0, 300.0), P2(1500.0, 300.0)).unwrap();
        assert_eq!(line, [(0.0, 100.0), (500.0, 100.0), (500.0, 900.0), (1000.0, 900.0)]);
    }

    #[test]
    fn a_surface_is_found_within_a_hair_of_its_edge_wherever_its_grid_begins() {
        let level = of(&level((0.0, 0.0), (1000.0, 1000.0), 100.0)).tops.remove(0).2;
        let kept =
            crate::site::toposurface::Kept { index: crate::site::toposurface::Index::of(&level), pieces: level, ..Default::default() };
        for q in [P2(-0.5, 500.0), P2(500.0, -0.5), P2(1000.5, 500.0), P2(500.0, 1000.5)] {
            assert_eq!(kept.height(q), Some(100.0), "{q:?}");
        }
        assert_eq!(kept.height(P2(-1.5, 500.0)), None);
    }
}
