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
fn above(tri: &[P3; 3], height: [f64; 3]) -> Polygon {
    let mut out = Vec::with_capacity(4);
    for i in 0..3 {
        let j = (i + 1) % 3;
        let (a, b) = (xy(tri[i]), xy(tri[j]));
        if height[i] > 0.0 {
            out.push(a);
        }
        if (height[i] > 0.0) != (height[j] > 0.0) {
            out.push(a + (b - a) * (height[i] / (height[i] - height[j])));
        }
    }
    out
}

pub(super) fn faces<'a>(pieces: impl Iterator<Item = (usize, &'a Piece)>) -> Vec<Top> {
    let mut faces = Vec::<Top>::new();
    let mut cover = Vec::new();
    let mut planes = Vec::<(P3, P3, f64)>::new();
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
                // A raw mesh can have many unrelated upward faces under one key. Keep each
                // supporting plane separate so an inclined cover clips against the actual face.
                let slope = normal.map(|v| v / normal[2]);
                let quantize = |x: f64, m: f64| {
                    let rounded = (x * m).round();
                    if rounded == 0.0 { 0 } else { rounded.to_bits() }
                };
                let plane = (quantize(slope[0], 1e10), quantize(slope[1], 1e10), quantize(dot(slope, tri[0]), 1e6));
                let idx = *groups.entry((key, plane)).or_insert_with(|| {
                    faces.push(Top { piece: index, key, z: high, pieces: Vec::new(), rings: Vec::new() });
                    planes.push((tri[0], slope, f64::INFINITY));
                    faces.len() - 1
                });
                planes[idx].2 = tri.iter().map(|p| p[2]).fold(planes[idx].2, f64::min);
                faces[idx].z = faces[idx].z.max(high);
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
        let (origin, slope, low) = planes[n];
        for (own, b, high, triangle) in &cover {
            if *high < low - 1e-6 {
                break;
            }
            if *own == Some(n) || !meets(area, *b) {
                continue;
            }
            let height = triangle.map(|p| dot(slope, sub(p, origin)));
            // The depth buffer keeps the earliest authored triangle at an equal depth. Two
            // coincident faces therefore show one finish in their overlap, with both still
            // visible wherever only one piece is present.
            let upper = if height.iter().all(|h| h.abs() <= 1e-6) {
                if own.is_none_or(|earlier| earlier >= n) {
                    continue;
                }
                triangle.map(xy).to_vec()
            } else {
                above(triangle, height.map(|h| h - 1e-6))
            };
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
        let band = match (&fine, &self.view) {
            (Some(_), Some(view)) => view.band(),
            _ => 0,
        };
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
