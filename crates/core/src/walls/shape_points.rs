//! A wall face as a terrain in its (station, height above base) chart.

use std::{collections::HashMap, sync::OnceLock};

use super::shape::{Face, FaceShape};
use super::{Axis, Plane};
use crate::geom::{self, P2};
use crate::model::{MAX_COORD, MAX_SHAPE_POINTS, MAX_SPLIT_LINES, Model, Shape, TOL, Wall};

mod index;
mod smooth;
pub(crate) use index::FacetIndex;

pub(super) const EPS: f64 = 1e-7;
type P3 = [f64; 3];
pub(super) type Facet = ([P2; 3], Plane);

/// The rectangle in which a straight, upright wall's face can be shaped.
pub fn face_outline(m: &Model, w: &Wall) -> [P2; 4] {
    let (length, height) = (Axis::of(w).length(), m.own_top(w) - m.own_base(w));
    [P2(0.0, 0.0), P2(length, 0.0), P2(length, height), P2(0.0, height)]
}

/// The wall face's local coordinates at a point in space.
pub fn face_uv(m: &Model, w: &Wall, p: P3) -> P2 {
    P2(Axis::of(w).project(P2(p[0], p[1])).0, p[2] - m.own_base(w))
}

/// Why the selected face does not accept points and split lines.
pub fn points_error(m: &Model, w: &Wall, face: Face) -> Option<&'static str> {
    if w.arc != 0.0 || w.slant != 0.0 || !w.profile.is_empty() || w.attach_top.is_some() || w.attach_base.is_some() {
        Some("points and split lines need a straight, upright wall with a plain profile and no top or base attachment")
    } else if w.panel_of.is_some() || crate::curtain::pattern(m, w).is_some() {
        Some("a curtain wall or a panel of one does not take points and split lines")
    } else if matches!(w.shape.face(face), Some(FaceShape::Batter(_))) {
        Some("reset the batter on this face before adding points or split lines")
    } else {
        None
    }
}

/// The face's constrained triangles and their outward displacement planes in local coordinates.
pub fn face_triangles(m: &Model, w: &Wall, face: Face) -> Vec<([P2; 3], Plane)> {
    w.shape
        .face(face)
        .as_ref()
        .and_then(|shape| PointField::for_face(face_outline(m, w), shape))
        .map_or_else(Vec::new, |field| field.facets)
}

/// The displacement plane at a chart point, with the first facet supplying the plane on a shared edge.
pub(crate) fn facet_plane(facets: &[Facet], size: P2, at: P2) -> Plane {
    facet_plane_from(facets.iter(), size, at)
}

/// The plane of a triangle containing the actual station, including an extension past a joined end.
pub(crate) fn covering_plane<'a>(mut facets: impl Iterator<Item = &'a Facet>, at: P2) -> Option<Plane> {
    facets.find(|(ring, _)| geom::ring_edges(ring).all(|(a, b)| (b - a).unit().cross(at - a) >= -EPS)).map(|(_, p)| *p)
}

fn facet_plane_from<'a>(facets: impl Iterator<Item = &'a Facet>, size: P2, at: P2) -> Plane {
    let q = P2(at.0.clamp(0.0, size.0), at.1.clamp(0.0, size.1));
    let plane = covering_plane(facets, q).unwrap_or_else(|| Plane::flat(0.0));
    // Beyond a wall side's perimeter, continue its boundary displacement at the join.
    let g = P2(if q.0 == at.0 { plane.g.0 } else { 0.0 }, if q.1 == at.1 { plane.g.1 } else { 0.0 });
    Plane { z: plane.at(q) - g.dot(at), g }
}

/// Where a chart segment meets the displacement facets, as fractions strictly between its ends.
pub(crate) fn facet_breaks(facets: &[Facet], a: P2, b: P2) -> Vec<f64> {
    let mut breaks = Vec::new();
    segment_breaks(facets.iter().flat_map(|(ring, _)| geom::ring_edges(ring)), a, b, &mut breaks);
    breaks.sort_by(f64::total_cmp);
    breaks.dedup_by(|a, b| (*a - *b).abs() <= EPS);
    breaks
}

fn segment_breaks(edges: impl Iterator<Item = (P2, P2)>, a: P2, b: P2, out: &mut Vec<f64>) {
    let edge = b - a;
    let length = edge.length();
    if length <= EPS {
        return;
    }
    let along = edge * (1.0 / length);
    let mut add = |r: P2| {
        let t = (r - a).dot(along) / length;
        if t > EPS && t < 1.0 - EPS {
            out.push(t);
        }
    };
    for (c, e) in edges {
        let (side_c, side_e) = (along.cross(c - a), along.cross(e - a));
        if side_c.abs() <= EPS {
            add(c);
        }
        if side_e.abs() <= EPS {
            add(e);
        }
        if side_c.signum() != side_e.signum() && side_c.abs() > EPS && side_e.abs() > EPS {
            add(c + (e - c) * (side_c / (side_c - side_e)));
        }
    }
}

/// How far the face stands out at a local point.
pub fn face_offset_at(m: &Model, w: &Wall, face: Face, at: P2) -> f64 {
    face_offsets(m, w, face)(at)
}

/// Evaluate several chart points against one triangulation.
pub fn face_offsets(m: &Model, w: &Wall, face: Face) -> impl Fn(P2) -> f64 + use<> {
    let outline = face_outline(m, w);
    let shape = w.shape.face(face).as_ref();
    let field = shape.and_then(|shape| PointField::for_face(outline, shape));
    face_evaluator(shape, outline[2].1, field)
}

/// Validate a candidate wall and evaluate the selected face from the same triangulation.
pub fn checked_face_offsets(m: &Model, who: &str, w: &Wall, face: Face) -> Result<impl Fn(P2) -> f64 + use<>, String> {
    let [exterior, interior] = super::shape::check_fields(m, who, w)?;
    let field = match face {
        Face::Exterior => exterior,
        Face::Interior => interior,
    };
    Ok(face_evaluator(w.shape.face(face).as_ref(), face_outline(m, w)[2].1, field))
}

fn face_evaluator(shape: Option<&FaceShape>, height: f64, field: Option<PointField>) -> impl Fn(P2) -> f64 + use<> {
    let batter = match shape {
        Some(FaceShape::Batter(b)) => Some(b.clone()),
        _ => None,
    };
    move |at| field.as_ref().map_or_else(|| batter.as_ref().map_or(0.0, |b| b.offset(at.1, height)), |f| f.plane(at).at(at))
}

/// A point on the shaped face in project coordinates.
pub fn face_point(m: &Model, w: &Wall, face: Face, at: P2) -> P3 {
    face_point_with_offset(m, w, face, at, face_offset_at(m, w, face, at))
}

/// A point with a known outward displacement, without evaluating the face shape.
pub fn face_point_with_offset(m: &Model, w: &Wall, face: Face, at: P2, delta: f64) -> P3 {
    let (exterior, interior) = super::faces(m, w);
    let off = if face == Face::Exterior { exterior + delta } else { interior - delta };
    let p = Axis::of(w).at(at.0, off);
    [p.0, p.1, m.own_base(w) + at.1]
}

pub(super) fn check_shape(outline: [P2; 4], shape: &Shape, smooth: bool) -> Result<PointField, String> {
    if smooth && shape.is_empty() {
        return Err("a smooth face needs at least one shape point or split line".into());
    }
    if shape.points.len() > MAX_SHAPE_POINTS || shape.lines.len() > MAX_SPLIT_LINES {
        return Err(format!("a face shape has at most {MAX_SHAPE_POINTS} points and {MAX_SPLIT_LINES} split lines"));
    }
    let [_, _, P2(length, height), _] = outline;
    for (i, p) in shape.points.iter().enumerate() {
        if !(p.at.is_finite() && p.z.is_finite() && p.z.abs() <= MAX_COORD) {
            return Err("a shape point must have finite face coordinates and an outward offset in mm".into());
        }
        if p.at.0 < -TOL || p.at.0 > length + TOL || p.at.1 < -TOL || p.at.1 > height + TOL {
            return Err(format!("the shape point at ({}, {}) is outside the face", p.at.0, p.at.1));
        }
        let at = on_outline(p.at, length, height);
        if shape.points[..i].iter().any(|q| at.dist(on_outline(q.at, length, height)) <= TOL) {
            return Err(format!("the shape point at ({}, {}) is within a millimetre of another point", p.at.0, p.at.1));
        }
    }
    for l in &shape.lines {
        for at in [l.a, l.b] {
            if !at.is_finite() || !shape.points.iter().any(|p| p.at.dist(at) <= TOL) && !outline.iter().any(|p| p.dist(at) <= TOL) {
                return Err(format!("the split line ends at ({}, {}), which is no shape point or corner", at.0, at.1));
            }
        }
    }
    PointField::new(outline, shape, smooth)
}

pub(super) fn on_outline(at: P2, length: f64, height: f64) -> P2 {
    let snap = |value: f64, end: f64| {
        if value.abs() <= TOL {
            0.0
        } else if (value - end).abs() <= TOL {
            end
        } else {
            value
        }
    };
    P2(snap(at.0, length), snap(at.1, height))
}

#[cfg(test)]
thread_local! {
    /// The fields fitted on this thread: the tests assert on it, not on time, which varies with the load of the machine.
    static MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many times points were made into a field on this thread.
#[cfg(test)]
pub(crate) fn fields_made() -> usize {
    MADE.with(std::cell::Cell::get)
}

pub(super) struct PointField {
    pub(super) facets: Vec<Facet>,
    edges: Vec<(P2, P2)>,
    facet_index: Option<OnceLock<FacetIndex>>,
    edge_index: Option<OnceLock<FacetIndex>>,
    length: f64,
    height: f64,
}

impl PointField {
    pub(super) fn for_face(outline: [P2; 4], shape: &FaceShape) -> Option<Self> {
        Self::new(outline, shape.points()?, shape.is_smooth()).ok()
    }

    fn new(outline: [P2; 4], shape: &Shape, smooth: bool) -> Result<Self, String> {
        #[cfg(test)]
        MADE.with(|n| n.set(n.get() + 1));
        let [_, _, P2(length, height), _] = outline;
        if !(length.is_finite() && height.is_finite() && length > 0.0 && height > 0.0) {
            return Err("the wall face needs positive length and height".into());
        }
        let points: Vec<_> = shape.points.iter().map(|p| on_outline(p.at, length, height)).collect();
        let end = |at: P2| {
            shape.points.iter().zip(&points).find(|(p, _)| p.at.dist(at) <= TOL).map_or(on_outline(at, length, height), |(_, &p)| p)
        };
        let lines: Vec<_> = shape.lines.iter().map(|l| (end(l.a), end(l.b))).collect();
        let mut mesh =
            crate::triangulation::constrained(&outline, &[], &points, &lines).map_err(|why| why.replace("the line", "the split line"))?;
        let mut heights: Vec<_> = mesh
            .points
            .iter()
            .map(|&at| points.iter().zip(&shape.points).find(|(q, _)| q.dist(at) <= TOL).map_or(0.0, |(_, p)| p.z))
            .collect();
        if smooth {
            smooth::refine(&mut mesh, &mut heights, &lines);
        }
        let facets: Vec<_> = mesh
            .triangles
            .iter()
            .filter_map(|ids| {
                let ring = ids.map(|i| mesh.points[i]);
                let lifted = ids.map(|i| [mesh.points[i].0, mesh.points[i].1, heights[i]]);
                if smooth {
                    // Work in triangle-local coordinates so refinements of small triangles far from the origin remain valid.
                    let (u, v) = (ring[1] - ring[0], ring[2] - ring[0]);
                    let area = u.cross(v);
                    let (du, dv) = (lifted[1][2] - lifted[0][2], lifted[2][2] - lifted[0][2]);
                    let g = (u.perp() * dv - v.perp() * du) * (1.0 / area);
                    (area > 0.0 && g.is_finite()).then_some((ring, Plane { z: lifted[0][2] - g.dot(ring[0]), g }))
                } else {
                    Some((ring, Plane::of(&lifted)?))
                }
            })
            .collect();
        if smooth && facets.len() != mesh.triangles.len() {
            return Err("a smooth face could not resolve a degenerate triangle: move one of its shape points".into());
        }
        let mut edges = std::collections::BTreeSet::new();
        for &[a, b, c] in &mesh.triangles {
            edges.extend([(a.min(b), a.max(b)), (b.min(c), b.max(c)), (c.min(a), c.max(a))]);
        }
        let edges: Vec<_> = edges.into_iter().map(|(a, b)| (mesh.points[a], mesh.points[b])).collect();
        let facet_index = smooth.then(OnceLock::new);
        let edge_index = smooth.then(OnceLock::new);
        Ok(Self { facets, edges, facet_index, edge_index, length, height })
    }

    fn clamp(&self, at: P2) -> P2 {
        P2(at.0.clamp(0.0, self.length), at.1.clamp(0.0, self.height))
    }

    /// Project the host's deformed face along a branch onto the nominal host plane.
    /// The two station bounds enclose the strip covered at every height.
    pub(super) fn project_cap(&self, shear: f64) -> Option<(Self, f64, [f64; 2])> {
        let mut mapped = HashMap::new();
        let mut left = f64::NEG_INFINITY;
        let mut right = f64::INFINITY;
        let key = |p: P2| (p.0.to_bits(), p.1.to_bits());
        for (ring, plane) in &self.facets {
            for &p in ring {
                let station = *mapped.entry(key(p)).or_insert_with(|| p.0 + shear * plane.at(p));
                if p.0 == 0.0 {
                    left = left.max(station);
                } else if p.0 == self.length {
                    right = right.min(station);
                }
            }
        }
        if left >= right || !left.is_finite() || !right.is_finite() {
            return None;
        }
        let start = mapped.values().copied().fold(f64::INFINITY, f64::min);
        let end = mapped.values().copied().fold(f64::NEG_INFINITY, f64::max);
        let project = |p: P2| P2(mapped[&key(p)] - start, p.1);
        let facets = self
            .facets
            .iter()
            .map(|(ring, _)| {
                let [a, b, c] = ring.map(project);
                ((b - a).cross(c - a) > 0.0).then_some(([a, b, c], Plane::flat(0.0)))
            })
            .collect::<Option<_>>()?;
        let edges = self.edges.iter().map(|&(a, b)| (project(a), project(b))).collect();
        let projected = Self {
            facets,
            edges,
            facet_index: Some(OnceLock::new()),
            edge_index: Some(OnceLock::new()),
            length: end - start,
            height: self.height,
        };
        Some((projected, start, [left, right]))
    }

    pub(super) fn facet_index(&self) -> Option<&FacetIndex> {
        self.facet_index.as_ref().map(|index| index.get_or_init(|| FacetIndex::new(&self.facets)))
    }

    pub(super) fn is_smooth(&self) -> bool {
        self.facet_index.is_some()
    }

    pub(super) fn plane(&self, at: P2) -> Plane {
        let size = P2(self.length, self.height);
        self.facet_index().map_or_else(|| facet_plane(&self.facets, size, at), |index| index.plane(&self.facets, size, at))
    }

    /// Partition a projected segment at creases, including endpoints of collinear creases.
    pub(super) fn breaks(&self, a: P2, b: P2) -> Vec<f64> {
        let d = b - a;
        let len = d.length();
        if len <= EPS {
            return Vec::new();
        }
        let mut bounds = vec![0.0, 1.0];
        for (start, delta, end) in [(a.0, d.0, self.length), (a.1, d.1, self.height)] {
            if delta.abs() > EPS {
                bounds.extend([(-start) / delta, (end - start) / delta].into_iter().filter(|t| *t > EPS && *t < 1.0 - EPS));
            }
        }
        bounds.sort_by(f64::total_cmp);
        let mut out: Vec<_> = bounds.iter().copied().filter(|t| *t > EPS && *t < 1.0 - EPS).collect();
        for interval in bounds.windows(2) {
            let (ta, tb) = (interval[0], interval[1]);
            let first = out.len();
            let (a, b) = (self.clamp(a + d * ta), self.clamp(a + d * tb));
            if let Some(index) = &self.edge_index {
                let index = index.get_or_init(|| FacetIndex::from_bounds(self.edges.iter().map(|&(a, b)| range([a, b].into_iter()))));
                let edges = index.overlapping(range([a, b].into_iter())).into_iter().map(|i| self.edges[i]);
                segment_breaks(edges, a, b, &mut out);
            } else {
                segment_breaks(self.edges.iter().copied(), a, b, &mut out);
            }
            for t in &mut out[first..] {
                *t = ta + (tb - ta) * *t;
            }
        }
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() * len <= EPS);
        out
    }

    /// Cut a polygon's projection into pieces, so each piece lies on a single displacement plane.
    pub(super) fn partition(&self, poly: &[P3], project: impl Fn(P3) -> P2 + Copy) -> Vec<Vec<P3>> {
        let mut pieces = vec![poly.to_vec()];
        for (coordinate, boundary) in [(0, 0.0), (0, self.length), (1, 0.0), (1, self.height)] {
            pieces = pieces
                .into_iter()
                .flat_map(|piece| {
                    let side = |p| {
                        let q = project(p);
                        if coordinate == 0 { q.0 - boundary } else { q.1 - boundary }
                    };
                    split(piece, side)
                })
                .collect();
        }
        pieces
            .into_iter()
            .flat_map(|piece| {
                let uv = |p| self.clamp(project(p));
                let (a, b) = widest(&piece, uv);
                if a.dist(b) <= EPS {
                    return vec![piece];
                }
                let way = (b - a).unit();
                if piece.iter().all(|&p| way.cross(uv(p) - a).abs() <= EPS) {
                    // A horizontal face or an end parallel to the normal projects to a line.
                    let mut remainder = piece;
                    let mut parts = Vec::new();
                    for t in self.breaks(a, b) {
                        let q = a + (b - a) * t;
                        let side = |p| (q - uv(p)).dot(way);
                        let left = clip(&remainder, side);
                        if left.len() >= 3 {
                            parts.push(left);
                        }
                        remainder = clip(&remainder, |p| -side(p));
                    }
                    if remainder.len() >= 3 {
                        parts.push(remainder);
                    }
                    return parts;
                }
                let bounds = range(piece.iter().map(|&p| uv(p)));
                self.candidates(bounds)
                    .filter_map(|(ring, _)| {
                        let p = geom::ring_edges(ring).fold(piece.clone(), |p, (a, b)| {
                            let u = (b - a).unit();
                            clip(&p, |q| u.cross(uv(q) - a))
                        });
                        (p.len() >= 3).then_some(p)
                    })
                    .collect()
            })
            .collect()
    }

    fn candidates(&self, bounds: [f64; 4]) -> impl Iterator<Item = &Facet> {
        let hits = self.facet_index().map(|index| index.overlapping(bounds));
        let all = hits.is_none().then_some(self.facets.as_slice());
        hits.into_iter()
            .flatten()
            .map(|i| &self.facets[i])
            .chain(all.into_iter().flatten().filter(move |(ring, _)| overlaps(bounds, range(ring.iter().copied()))))
    }
}

fn widest(poly: &[P3], project: impl Fn(P3) -> P2) -> (P2, P2) {
    let points: Vec<_> = poly.iter().copied().map(project).collect();
    points
        .iter()
        .enumerate()
        .flat_map(|(i, &a)| points[i + 1..].iter().map(move |&b| (a, b)))
        .max_by(|(a, b), (c, d)| a.dist(*b).total_cmp(&c.dist(*d)))
        .unwrap_or_default()
}

fn range(points: impl Iterator<Item = P2>) -> [f64; 4] {
    points.fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |[s0, h0, s1, h1], p| {
        [s0.min(p.0), h0.min(p.1), s1.max(p.0), h1.max(p.1)]
    })
}

fn overlaps(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] + EPS && b[0] <= a[2] + EPS && a[1] <= b[3] + EPS && b[1] <= a[3] + EPS
}

fn clip(poly: &[P3], side: impl Fn(P3) -> f64) -> Vec<P3> {
    let mut out = Vec::new();
    for (&a, &b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
        let snap = |v: f64| if v.abs() <= EPS { 0.0 } else { v };
        let (da, db) = (snap(side(a)), snap(side(b)));
        if da >= 0.0 {
            out.push(a);
        }
        if da * db < 0.0 {
            let t = da / (da - db);
            out.push(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t));
        }
    }
    out
}

pub(super) fn split(poly: Vec<P3>, side: impl Fn(P3) -> f64) -> Vec<Vec<P3>> {
    if poly.iter().any(|&p| side(p) > EPS) && poly.iter().any(|&p| side(p) < -EPS) {
        vec![clip(&poly, &side), clip(&poly, |p| -side(p))]
    } else {
        vec![poly]
    }
}

/// Extremes and integral of the combined displacement over the two faces' superimposed triangles.
pub(super) fn thickness(exterior: &[Facet], interior: &[Facet], index: Option<&FacetIndex>, nominal: f64, area: f64) -> (f64, f64, f64) {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut integral = 0.0;
    for (a, pa) in exterior {
        let bounds = range(a.iter().copied());
        let mut measure = |(b, pb): &Facet| {
            let ring = geom::ring_edges(b).fold(a.to_vec(), |p, (a, b)| geom::clip(&p, |q| (b - a).cross(q - a)));
            let width = |q| nominal + pa.at(q) + pb.at(q);
            for &q in &ring {
                min = min.min(width(q));
                max = max.max(width(q));
            }
            if index.is_some() {
                // Use a local triangle fan so the area and centroid of a tiny overlap stay precise at a distant station.
                if let Some((&origin, rest)) = ring.split_first() {
                    let base = width(origin);
                    for pair in rest.windows(2) {
                        let (u, v) = (pair[0] - origin, pair[1] - origin);
                        integral += u.cross(v).abs() * (base + width(pair[0]) + width(pair[1])) / 6.0;
                    }
                }
            } else {
                let covered = geom::area(&ring).abs();
                if covered > 0.0 {
                    integral += width(geom::centroid(&ring)) * covered;
                }
            }
        };
        if let Some(index) = index {
            for i in index.overlapping(bounds) {
                measure(&interior[i]);
            }
        } else {
            for facet in interior.iter().filter(|(r, _)| overlaps(bounds, range(r.iter().copied()))) {
                measure(facet);
            }
        }
    }
    if !min.is_finite() || area <= EPS { (nominal, nominal, nominal) } else { (min, max, integral / area) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ShapePoint, SplitLine};

    const OUTLINE: [P2; 4] = [P2(0.0, 0.0), P2(1000.0, 0.0), P2(1000.0, 1000.0), P2(0.0, 1000.0)];

    fn point(at: P2, z: f64) -> ShapePoint {
        ShapePoint { at, z, ..ShapePoint::default() }
    }

    fn offset(field: &PointField, p: P2) -> f64 {
        field.plane(p).at(p)
    }

    #[test]
    fn smooth_surface_reproduces_affine_controls() {
        let z = |P2(x, y)| 4.0 + x * 0.15 - y * 0.24;
        let points = OUTLINE.into_iter().chain([P2(85.0, 355.0), P2(703.0, 216.0)]).map(|p| point(p, z(p))).collect();
        let shape = Shape { points, lines: vec![] };
        let smooth = check_shape(OUTLINE, &shape, true).unwrap();
        let faceted = check_shape(OUTLINE, &shape, false).unwrap();
        assert_eq!(smooth.facets.len(), faceted.facets.len());
        for p in [P2(5.0, 9.0), P2(830.0, 530.0), P2(500.0, 530.0), P2(0.0, 640.0)] {
            assert!((offset(&smooth, p) - z(p)).abs() < 1e-9);
        }
    }

    #[test]
    fn smooth_bulge_is_bounded_and_interpolates_the_input_and_linear_crease() {
        let peak = P2(500.0, 500.0);
        let sample = P2(350.0, 500.0);
        let mut shape = Shape { points: vec![point(peak, 100.0), point(P2(900.0, 300.0), -25.0)], lines: vec![] };
        let smooth = check_shape(OUTLINE, &shape, true).unwrap();
        let faceted = check_shape(OUTLINE, &shape, false).unwrap();
        assert!(smooth.facets.len() > faceted.facets.len());
        assert!((offset(&smooth, sample) - offset(&faceted, sample)).abs() > 0.5);
        for p in &shape.points {
            assert!((offset(&smooth, p.at) - p.z).abs() < 1e-9);
        }
        assert!(OUTLINE.into_iter().all(|p| offset(&smooth, p).abs() < 1e-9));
        for (tri, plane) in &smooth.facets {
            assert!(tri.iter().all(|&p| (-25.000001..=100.000001).contains(&plane.at(p))));
        }
        shape.points.reverse();
        let reordered = check_shape(OUTLINE, &shape, true).unwrap();
        assert_eq!(smooth.facets, reordered.facets);
        shape.lines.push(SplitLine { a: OUTLINE[0], b: OUTLINE[2], ..SplitLine::default() });
        let split = check_shape(OUTLINE, &shape, true).unwrap();
        for i in 0..=20 {
            let t = f64::from(i) / 20.0;
            assert!((offset(&split, OUTLINE[2] * t) - (1.0 - (2.0 * t - 1.0).abs()) * 100.0).abs() < 1e-8);
        }
    }

    #[test]
    fn a_nearly_straight_split_does_not_make_a_trench_or_plateau() {
        let outline = [P2(0.0, 0.0), P2(4000.0, 0.0), P2(4000.0, 3000.0), P2(0.0, 3000.0)];
        let (a, b) = (outline[0], outline[2]);
        let field = |middle, reversed| {
            let (a, b) = if reversed { (b, a) } else { (a, b) };
            let shape = Shape { points: vec![point(middle, 80.0)], lines: vec![SplitLine { a, b, ..SplitLine::default() }] };
            check_shape(outline, &shape, true).unwrap()
        };
        let straight = field(P2(2000.0, 1500.0), false);
        for delta in [-0.6, -0.1, 0.1, 0.6] {
            let middle = P2(2000.0, 1500.0 + delta);
            let bent = field(middle, false);
            assert_eq!(bent.facets, field(middle, true).facets);
            assert!(bent.facets.iter().all(|(_, p)| p.g.length() < 0.1));
            for x in [800.0, 1400.0, 2000.0, 2600.0, 3200.0] {
                for dy in [-500.0, -100.0, -25.0, 25.0, 100.0, 500.0] {
                    let p = P2(x, 0.75 * x + dy);
                    assert!((offset(&bent, p) - offset(&straight, p)).abs() < 1.0, "at {p:?}, crease bend {delta} mm");
                }
            }
            for end in [a, b] {
                for t in [0.0, 0.2, 0.5, 0.8, 1.0] {
                    assert!((offset(&bent, end + (middle - end) * t) - 80.0 * t).abs() < 1e-8);
                }
            }
        }
    }

    #[test]
    fn a_smooth_and_faceted_face_are_checked_together_for_a_crossed_layer() {
        let outside = Shape { points: vec![point(P2(500.0, 500.0), -80.0)], lines: vec![] };
        let inside_control = P2(450.0, 430.0);
        let inside = Shape { points: vec![point(inside_control, -55.0)], lines: vec![] };
        let exterior = check_shape(OUTLINE, &outside, true).unwrap();
        let interior = check_shape(OUTLINE, &inside, false).unwrap();
        let interior_index = FacetIndex::new(&interior.facets);
        let nominal = 100.0;
        let area = 1_000_000.0;
        let (min, max, avg) = thickness(&exterior.facets, &interior.facets, Some(&interior_index), nominal, area);
        assert!(min >= -35.000001 && min <= nominal + offset(&exterior, inside_control) - 55.0 + 1e-8 && min < 0.0);
        assert!((max - nominal).abs() < 1e-9);
        let (reference_min, reference_max, reference_avg) = thickness(&exterior.facets, &interior.facets, None, nominal, area);
        assert!((min - reference_min).abs() < 1e-9 && (max - reference_max).abs() < 1e-9 && (avg - reference_avg).abs() < 1e-9);
    }
}
