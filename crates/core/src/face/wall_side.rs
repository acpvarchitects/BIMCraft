//! A wall side keeps station zero at the location line's start. The ends of its usable surface come from the
//! same caps as the wall body. A mitre can move either end past the line, and the two faces can have different ends.

use super::{Axis, EndChord, Id, Model, P2, P3, Plane, station, walls};
use crate::{geom, model::Wall};
use walls::shape::{Batter, Face, FaceShape, Shaper};

type Facet = ([P2; 3], Plane);

/// A cap goes clockwise to counter-clockwise looking away from its node. At the end of the wall that
/// reverses the order of its sides. Intermediate corners (the hub or the layer returns) belong to the cap.
fn corner(cap: &[P2], at_end: bool, exterior: bool) -> Option<P2> {
    (if exterior == at_end { cap.first() } else { cap.last() }).copied()
}

/// Trim a path (bottom to top for an upper attachment, reversed for a lower one) where it meets
/// the attachment. Intersect the actual segment, including a horizontal ledge or a leaning corner.
/// Its final segment may run on: the wall's nominal height range stops at the location line's ends.
fn attach(path: &mut Vec<P2>, sign: f64, bound: impl Fn(f64) -> f64) -> Option<()> {
    let inside = |p: P2| sign * (bound(p.0) - p.1);
    let last = path.len().checked_sub(2)?;
    let i = path.iter().rposition(|q| inside(*q) >= 0.0)?.min(last);
    let (a, b) = (path[i], path[i + 1]);
    let (da, db) = (inside(a), inside(b));
    let end = if (da - db).abs() > 1e-9 { a + (b - a) * (da / (da - db)) } else { P2(b.0, bound(b.0)) };
    path.truncate(i + 1);
    path.push(end);
    Some(())
}

pub(super) struct Side {
    pub outline: Vec<Vec<P2>>,
    pub facets: Vec<Facet>,
    pub authored: Vec<Facet>,
    pub chords: Vec<EndChord>,
}

/// The displacement triangles of a battered side: one band between each two heights where it bends, the heights at which
/// the solid bends too ([`Shaper::knots`]) and its base, below which it is plumb.
fn batter_facets(b: &Batter, height: f64, rings: &[Vec<P2>]) -> Vec<Facet> {
    let (lo, hi) = rings.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), q| (lo.min(q.1), hi.max(q.1)));
    let mut levels: Vec<f64> = std::iter::once(0.0).chain(b.profile.iter().map(|p| p[0])).collect();
    levels.retain(|v| lo + 1e-6 < *v && *v < hi - 1e-6);
    levels.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    levels.insert(0, lo);
    levels.push(hi);
    let pieces: Vec<_> = rings.iter().flat_map(|ring| walls::convex_pieces(ring)).collect();
    let mut facets = Vec::new();
    for band in levels.windows(2) {
        let (lo, hi) = (band[0], band[1]);
        let (from, to) = (b.offset(lo, height), b.offset(hi, height));
        let rise = (to - from) / (hi - lo);
        if !rise.is_finite() {
            continue;
        }
        let plane = Plane { z: from - rise * lo, g: P2(0.0, rise) };
        for piece in &pieces {
            let part = geom::clip(&geom::clip(piece, |q| q.1 - lo), |q| hi - q.1);
            let Some((&a, rest)) = part.split_first() else { continue };
            facets.extend(rest.windows(2).map(|p| [a, p[0], p[1]]).filter(|t| geom::area(t) > 1e-9).map(|t| (t, plane)));
        }
    }
    facets
}

/// The gross side in wall coordinates. A shaped side also needs the triangles used for measurement and fill.
pub(super) fn lay(m: &Model, id: Id, w: &Wall, side: Face, off: f64, jambs: impl Iterator<Item = f64>) -> Option<Side> {
    let axis = Axis::of(w);
    let len = axis.length();
    let z0 = m.own_base(w);
    let exterior = side == Face::Exterior;
    let index = w.join.then(|| m.wall_index());
    let index = index.as_deref();
    let joined = [false, true].into_iter().any(|at_end| walls::joined_at(m, id, at_end, index));
    let attached = w.attach_base.is_some() || w.attach_top.is_some();
    let heights = walls::side_heights(m, w, off);
    let mut edges = [Vec::new(), Vec::new()];
    let mut facets = Vec::new();
    let mut field = None;
    let mut chords = Vec::new();
    if joined {
        let lofted = walls::slant::lofted(m, id, index);
        let cuts = (axis.arc().is_some() && !lofted).then(|| walls::body_stations(w, jambs));
        let shaper = if lofted {
            // Lofted solids already carry the lean in their corners.
            Shaper::of(m, w).filter(|_| w.shape.has_points())
        } else {
            walls::shaper(m, id, index, &|_| true)
        };
        let shaper = shaper.map(|s| s.for_side(side));
        let points = w.shape.face(side).as_ref().is_some_and(|s| s.points().is_some());
        let (base, top) = if attached { walls::heights(m, w) } else { (z0, m.own_top(w)) };
        let mut levels = vec![base];
        levels.extend(walls::cap_heights(m, id, index).into_iter().filter(|z| base < *z && *z < top));
        levels.push(top);
        for band in levels.windows(2) {
            let (lo, hi) = (band[0], band[1]);
            let standing = (lo + hi) / 2.0;
            let cap = |at_end, z| {
                let cap = if levels.len() == 2 && !lofted {
                    walls::cap_in(m, id, at_end, index)
                } else {
                    walls::cap_with(m, id, at_end, index, z, standing)
                };
                corner(&cap, at_end, exterior)
            };
            let edge = |at_end| {
                let a = cap(at_end, lo)?;
                let b = if lofted { cap(at_end, hi)? } else { a };
                Some([[a.0, a.1, lo], [b.0, b.1, hi]])
            };
            let ends = [edge(false)?, edge(true)?];
            for (i, [a, b]) in ends.iter().copied().enumerate() {
                let end = if i == 1 { len } else { 0.0 };
                if let Some(cuts) = &cuts {
                    let corner = P2(a[0], a[1]);
                    if corner.dist(axis.at(end, off)) > 1e-6 && cuts.len() >= 2 {
                        let station = cuts[if i == 1 { cuts.len() - 2 } else { 1 }];
                        chords.push(EndChord { corner, next: axis.at(station, off), bottom: lo, top: hi, station });
                    }
                }
                let path = shaper.as_ref().map_or_else(|| vec![a, b], |s| s.side_edge(a, b));
                for [x, y, z] in path {
                    let u = station(&axis, P2(x, y), end);
                    let u = if (u - end).abs() < 1e-8 { end } else { u };
                    edges[i].push(P2(u, z - z0));
                }
            }
            if points {
                let [start, end] = ends;
                let [[a, b], [c, d]] = if exterior { [end, start] } else { [start, end] };
                let tris = shaper.as_ref()?.deform_mesh(&[[a, c, d], [a, d, b]]);
                facets.extend(tris.into_iter().filter_map(|t| facet(t, &axis, z0, off, exterior)));
            }
        }
        if points {
            field = Some(shaper?);
        }
        for edge in &mut edges {
            edge.dedup_by(|p, q| p.dist(*q) < 1e-7);
            if w.attach_top.is_some() {
                attach(edge, 1.0, |u| heights(u).1 - z0)?;
            }
            if w.attach_base.is_some() {
                edge.reverse();
                attach(edge, -1.0, |u| heights(u).0 - z0)?;
                edge.reverse();
            }
        }
    } else {
        for (edge, u) in edges.iter_mut().zip([0.0, len]) {
            let (lo, hi) = heights(u);
            edge.extend([P2(u, lo - z0), P2(u, hi - z0)]);
        }
        facets = walls::shape::face_triangles(m, w, side);
    }
    let [start, end] = edges;
    let (a, b) = (*start.first()?, *end.first()?);
    let (c, d) = (*end.last()?, *start.last()?);
    // Most ends cannot meet. Only a short side needs to be split where its two cap paths cross.
    let rightmost_start = start.iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max);
    let leftmost_end = end.iter().map(|q| q.0).fold(f64::INFINITY, f64::min);
    // Keep the sampling of arcs and attachments between the actual ends of each edge.
    let samples = |a: P2, b: P2, top: bool| {
        let n = if attached { 32 } else { axis.stations(a.0, b.0).len() - 1 };
        let heights = &heights;
        (1..n).map(move |i| {
            let u = a.0 + (b.0 - a.0) * i as f64 / n as f64;
            let (lo, hi) = heights(u);
            P2(u, (if top { hi } else { lo }) - z0)
        })
    };
    let mut ring = vec![a];
    ring.extend(samples(a, b, false));
    ring.extend(end);
    // Sample both edges from the start. Identical stations must stay bit-for-bit equal
    // on a rectangular developed side so the batch renderer can prove it needs no clipping.
    ring.extend(samples(d, c, true).rev());
    ring.extend(start.into_iter().skip(1).rev());
    ring.dedup_by(|p, q| p.dist(*q) < 1e-7);
    let outline = if rightmost_start < leftmost_end { vec![ring] } else { visible_parts(&ring) };
    if outline.is_empty() {
        return None;
    }
    let mut authored = match field {
        Some(s) => {
            let original = s.finish_side(side, &outline, &mut facets);
            if facets.is_empty() {
                return None;
            }
            original
        }
        None => Vec::new(),
    };
    if let Some(FaceShape::Batter(b)) = w.shape.face(side)
        && axis.arc().is_none()
        && !walls::slant::lofted(m, id, index)
    {
        let height = m.own_top(w) - z0;
        facets = batter_facets(b, height, &outline);
        if facets.is_empty() {
            return None;
        }
        // The whole of the wall's own side, for what lies past a joined end or an attached edge.
        authored = batter_facets(b, height, &[vec![P2(0.0, 0.0), P2(len, 0.0), P2(len, height), P2(0.0, height)]]);
    }
    Some(Side { outline, facets, authored, chords })
}

/// On a short wall the two returns can consume the whole side at just some heights. Split at
/// crossing ends and overlapping ledges. The walk up the end and down the start winds positively
/// around visible regions and negatively where the start has passed the end.
fn visible_parts(ring: &[P2]) -> Vec<Vec<P2>> {
    let edges: Vec<_> = geom::ring_edges(ring).collect();
    geom::faces(&edges, 1e-6)
        .into_iter()
        .filter(|part| geom::area(part) > 1e-7)
        .filter(|part| {
            // An ear gives a point inside even a deeply notched region.
            let Some([i, j, k]) = geom::triangulate(part).first().copied() else { return false };
            let at = (part[i] + part[j] + part[k]) * (1.0 / 3.0);
            let mut winding = 0;
            for &(a, b) in &edges {
                let side = (b - a).cross(at - a);
                if a.1 <= at.1 && at.1 < b.1 && side > 0.0 {
                    winding += 1;
                } else if b.1 <= at.1 && at.1 < a.1 && side < 0.0 {
                    winding -= 1;
                }
            }
            winding > 0
        })
        .collect()
}

/// Reproject the deformed side triangles. Sliding a corner along its mitre can change the station as well
/// as the displacement. Merely trimming the original shape-point triangles would miss the extended strip.
fn facet(triangle: [P3; 3], axis: &Axis, z0: f64, off: f64, exterior: bool) -> Option<Facet> {
    let t = axis.tangent(0.0);
    let local = triangle.map(|[x, y, z]| {
        let p = P2(x, y) - axis.start;
        let delta = p.dot(t.perp()) - off;
        [p.dot(t), z - z0, if exterior { delta } else { -delta }]
    });
    let plane = Plane::of(&local)?;
    let mut uv = local.map(|[u, v, _]| P2(u, v));
    if crate::geom::area(&uv) < 0.0 {
        uv.reverse();
    }
    Some((uv, plane))
}
