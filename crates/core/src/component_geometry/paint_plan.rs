//! The part of each upward family face visible in a floor plan. Compute in local axes for upright
//! placements. A tilted placement is evaluated in world axes, where "up" is known.
use super::{Components, Key, Piece, view};
use crate::geom::P2;
use crate::hosting::Placement;
use crate::model::Component;
use crate::view3d::{P3, cross, dot, sub};
use std::collections::BTreeMap;
use std::sync::Arc;

type Polygon = Vec<P2>;

pub(crate) fn facing(normal: P3, toward: P3) -> bool {
    let len = dot(normal, normal).sqrt();
    len > 1e-12 && dot(normal, toward) >= len * 1f64.to_radians().cos()
}

pub(crate) struct Top {
    pub(crate) piece: usize,
    pub(crate) key: Option<u32>,
    pub(crate) z: f64,
    /// Disjoint convex polygons, including clipped triangles, for solid and built-in fills.
    pub(crate) pieces: Vec<Polygon>,
    /// Boundary rings for named patterns. These include clockwise holes.
    pub(crate) rings: Vec<Polygon>,
}

pub(crate) type CacheKey = (u64, Key, Vec<bool>);
pub(crate) struct Tops {
    pub(crate) faces: Arc<Vec<Top>>,
    pub(crate) placement: Option<Placement>,
    pub(crate) cache_key: Option<CacheKey>,
}

type Box2 = [P2; 2];

fn bounds(points: impl Iterator<Item = P2>) -> Box2 {
    points.fold([P2(f64::INFINITY, f64::INFINITY), P2(f64::NEG_INFINITY, f64::NEG_INFINITY)], |[a, b], p| {
        [P2(a.0.min(p.0), a.1.min(p.1)), P2(b.0.max(p.0), b.1.max(p.1))]
    })
}

pub(super) fn extent(rings: &[Vec<P2>]) -> Box2 {
    bounds(rings.iter().flatten().copied())
}

fn meets([a, b]: Box2, [c, d]: Box2) -> bool {
    a.0 < d.0 && c.0 < b.0 && a.1 < d.1 && c.1 < b.1
}

fn xy(p: P3) -> P2 {
    P2(p[0], p[1])
}

/// Project the part of an upward triangle strictly above the candidate face. Keeping the actual
/// triangles as clippers preserves a hole, an island in that hole, and the edge of a sloped cover.
fn above(tri: &[P3; 3], z: f64) -> Polygon {
    let mut out = Vec::with_capacity(4);
    for i in 0..3 {
        let (a, b) = (tri[i], tri[(i + 1) % 3]);
        if a[2] > z {
            out.push(xy(a));
        }
        if (a[2] > z) != (b[2] > z) {
            out.push(xy(a) + (xy(b) - xy(a)) * ((z - a[2]) / (b[2] - a[2])));
        }
    }
    out
}

pub(super) fn faces<'a>(pieces: impl Iterator<Item = (usize, &'a Piece)>) -> Vec<Top> {
    let mut faces = Vec::<Top>::new();
    let mut cover = Vec::new();
    for (index, p) in pieces {
        let mut groups = BTreeMap::new();
        for (i, tri) in p.tris.iter().enumerate() {
            let normal = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
            if normal[2] <= 1e-9 {
                continue;
            }
            let points = tri.map(xy);
            let high = tri.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
            let key = p.faces.get(i).copied().filter(|k| (*k as usize) < p.keys.len());
            let group = if facing(normal, [0.0, 0.0, 1.0]) {
                // A raw mesh can have many unrelated upward faces under one key. Keep different heights apart.
                let level = (high * 1e6).round().to_bits();
                let idx = *groups.entry((key, level)).or_insert_with(|| {
                    faces.push(Top { piece: index, key, z: high, pieces: Vec::new(), rings: Vec::new() });
                    faces.len() - 1
                });
                faces[idx].pieces.push(points.to_vec());
                Some(idx)
            } else {
                None
            };
            cover.push((group, bounds(points.into_iter()), high, *tri));
        }
    }
    cover.sort_by(|a, b| b.2.total_cmp(&a.2));
    for (n, face) in faces.iter_mut().enumerate() {
        let area = bounds(face.pieces.iter().flatten().copied());
        let z = face.z + 1e-6;
        for (own, b, high, triangle) in &cover {
            if *high <= z {
                break;
            }
            if *own == Some(n) || !meets(area, *b) {
                continue;
            }
            let upper = above(triangle, z);
            if upper.len() >= 3 {
                face.pieces = crate::walls::minus(&face.pieces, &upper);
                if face.pieces.is_empty() {
                    break;
                }
            }
        }
        face.rings = boundary(&face.pieces);
    }
    faces
}

impl Components<'_> {
    pub(crate) fn painted_tops(&mut self, c: &Component, visible: &[bool], placed: &[Piece]) -> Tops {
        let pl = self.model.component_placement(c);
        if !pl.upright {
            return Tops { faces: Arc::new(faces(placed.iter().enumerate())), placement: None, cache_key: None };
        }
        let fine = self.finer(c);
        let band = if fine.is_some() { self.view.as_ref().unwrap().band() } else { 0 };
        let cache_key = (band, self.key(c), visible.to_vec());
        let model = self.model;
        let faces = view::tops(model, &cache_key, || {
            let local = fine.as_deref().map(Vec::as_slice).unwrap_or_else(|| self.local(c));
            faces(local.iter().zip(visible).filter_map(|(piece, keep)| keep.then_some(piece)).enumerate())
        });
        Tops { faces, placement: Some(pl), cache_key: Some(cache_key) }
    }
}

pub(super) fn bytes(faces: &Vec<Top>) -> usize {
    faces.capacity() * size_of::<Top>()
        + faces
            .iter()
            .flat_map(|top| [&top.pieces, &top.rings])
            .map(|set| set.capacity() * size_of::<Polygon>() + set.iter().map(|p| p.capacity() * size_of::<P2>()).sum::<usize>())
            .sum::<usize>()
}

fn boundary(tris: &[Vec<P2>]) -> Vec<Vec<P2>> {
    type Corner = (u64, u64);
    let key = |p: P2| -> Corner { (p.0.to_bits(), p.1.to_bits()) };
    let mut edges: BTreeMap<(Corner, Corner), (P2, P2)> = BTreeMap::new();
    for t in tris {
        for e in 0..t.len() {
            let (a, b) = (t[e], t[(e + 1) % t.len()]);
            if edges.remove(&(key(b), key(a))).is_none() {
                edges.insert((key(a), key(b)), (a, b));
            }
        }
    }
    let mut next: BTreeMap<Corner, Vec<(P2, P2)>> = BTreeMap::new();
    for (a, b) in edges.into_values() {
        next.entry(key(a)).or_default().push((a, b));
    }
    let mut rings = Vec::new();
    while let Some(start) = next.keys().next().copied() {
        let mut ring = Vec::new();
        let mut at = start;
        loop {
            let Some((a, b)) = next.get_mut(&at).and_then(Vec::pop) else { return tris.to_vec() };
            if next.get(&at).is_some_and(Vec::is_empty) {
                next.remove(&at);
            }
            ring.push(a);
            at = key(b);
            if at == start {
                break;
            }
            if ring.len() > 4 * tris.len() + 4 {
                return tris.to_vec();
            }
        }
        rings.push(ring);
    }
    rings
}
