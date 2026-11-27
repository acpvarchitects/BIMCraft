//! Per-view choice of component meshes. Only the immutable local meshes cross draw calls.
//! Instance placement and the set of shapes meeting the window are resolved anew each draw.
use super::{Component, Key, Model, Piece, paint_plan};
use crate::family::{Family, chords};
use crate::geom::P2;
use crate::render::View;
use crate::shared::Identity;
use crate::view3d::P3;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

enum Window {
    Plan([P2; 2]),
    Section(crate::view3d::SectionWindow),
}

pub(super) struct ViewShapes {
    window: Window,
    tolerance: f64,
    /// Default shapes whose curves need shorter chords in this view, and their padded local boxes.
    shapes: BTreeMap<Key, [P3; 2]>,
}

impl ViewShapes {
    pub(super) fn new(view: View) -> Option<Self> {
        Some(Self { window: Window::Plan(view.shown()), tolerance: chords::tolerance(view.scale)?, shapes: BTreeMap::new() })
    }

    pub(super) fn section(window: crate::view3d::SectionWindow) -> Self {
        Self { tolerance: window.tolerance, window: Window::Section(window), shapes: BTreeMap::new() }
    }

    pub(super) fn measure(&mut self, model: &Model, c: &Component, key: &Key) -> Vec<Piece> {
        let (pieces, gap) = chords::measure(|| model.component_local_pieces(c));
        if gap > self.tolerance {
            let vertices = pieces.iter().flat_map(|p| p.tris.iter().flatten().copied());
            if let crate::bounds::Bounds::Box([lo, hi]) = crate::bounds::padded(vertices) {
                // The extreme of an arc may fall between two default vertices. Include the bulge from
                // chording a profile as well as the bulge from carrying that profile along a curved path.
                let pad = 2.0 * gap;
                self.shapes.insert(key.clone(), [lo.map(|n| n - pad), hi.map(|n| n + pad)]);
            }
        }
        pieces
    }

    pub(super) fn band(&self) -> u64 {
        self.tolerance.to_bits()
    }

    pub(super) fn could_change(&self, key: &Key) -> bool {
        self.shapes.contains_key(key)
    }

    pub(super) fn pieces(&self, model: &Model, c: &Component, key: &Key) -> Option<Arc<Vec<Piece>>> {
        let bounds = self.shapes.get(key)?;
        let placed = model.component_placement(c);
        let corners = (0..8).map(|k| placed.place([bounds[k & 1][0], bounds[(k >> 1) & 1][1], bounds[(k >> 2) & 1][2]]));
        if let crate::bounds::Bounds::Box(world) = crate::bounds::padded(corners) {
            let meets = match self.window {
                Window::Plan([a, b]) => {
                    let [lo, hi] = world;
                    hi[0] >= a.0 && hi[1] >= a.1 && lo[0] <= b.0 && lo[1] <= b.1
                }
                Window::Section(section) => section.meets(&world),
            };
            if !meets {
                return None;
            }
        }
        cached(model, c, key, self.tolerance)
    }
}

type Shape = Option<Arc<Vec<Piece>>>;

struct Cache {
    families: Identity<BTreeMap<String, Family>>,
    shapes: BTreeMap<(u64, Key), Shape>,
    tops: BTreeMap<paint_plan::CacheKey, PaintEntry>,
    bytes: usize,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);
const MAX_BYTES: usize = 64 << 20;

type Strokes = Vec<Vec<[P2; 2]>>;
struct PaintEntry {
    faces: Arc<Vec<paint_plan::Top>>,
    patterns: Vec<(crate::fills::FillPattern, Arc<Strokes>)>,
}

fn initialize(slot: &mut Option<Cache>, m: &Model) {
    if slot.as_ref().is_none_or(|s| !s.families.is_of(&m.families)) {
        *slot = Some(Cache { families: m.families.identity(), shapes: BTreeMap::new(), tops: BTreeMap::new(), bytes: 0 });
    }
}

pub(super) fn tops(m: &Model, key: &paint_plan::CacheKey, build: impl FnOnce() -> Vec<paint_plan::Top>) -> Arc<Vec<paint_plan::Top>> {
    {
        let mut slot = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        initialize(&mut slot, m);
        if let Some(entry) = slot.as_ref().and_then(|s| s.tops.get(key)) {
            return Arc::clone(&entry.faces);
        }
    }
    let faces = Arc::new(build());
    let (_, k, mask) = key;
    let bytes = 256 + k.0.len() + k.1.len() + k.3.len() + mask.len() + paint_plan::bytes(&faces);
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if bytes <= MAX_BYTES
        && let Some(slot) = guard.as_mut().filter(|s| s.families.is_of(&m.families))
    {
        if let Some(entry) = slot.tops.get(key) {
            return Arc::clone(&entry.faces);
        }
        if slot.bytes + bytes > MAX_BYTES {
            slot.shapes.clear();
            slot.tops.clear();
            slot.bytes = 0;
        }
        slot.bytes += bytes;
        slot.tops.insert(key.clone(), PaintEntry { faces: Arc::clone(&faces), patterns: Vec::new() });
    }
    faces
}

/// Model pattern lines are in family axes, shared by copies of the same mesh and visibility.
/// Replaced pattern definitions are compared by value; no owner material is retained here.
pub(crate) fn top_strokes(m: &Model, tops: &paint_plan::Tops, pat: &crate::fills::FillPattern) -> Option<Arc<Strokes>> {
    let key = tops.cache_key.as_ref()?;
    let cached = |entry: &PaintEntry| entry.patterns.iter().find(|(p, _)| p == pat).map(|(_, v)| Arc::clone(v));
    {
        let slot = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(hit) = slot.as_ref().filter(|s| s.families.is_of(&m.families)).and_then(|s| s.tops.get(key)).and_then(cached) {
            return Some(hit);
        }
    }
    let mut lines = Vec::with_capacity(tops.faces.len());
    let mut left = 50000;
    for face in tops.faces.iter() {
        if face.rings.is_empty() {
            lines.push(Vec::new());
            continue;
        }
        let [a, b] = paint_plan::extent(&face.rings);
        let found = crate::fills::strokes(pat, &face.rings, 1.0, (a, b), left)?;
        left = left.checked_sub(found.len())?;
        lines.push(found);
    }
    let lines = Arc::new(lines);
    let bytes = 128
        + pat.lines.capacity() * size_of::<crate::fills::HatchLine>()
        + pat.lines.iter().map(|l| l.dashes.capacity() * size_of::<f64>()).sum::<usize>()
        + lines.capacity() * size_of::<Vec<[P2; 2]>>()
        + lines.iter().map(|l| l.capacity() * size_of::<[P2; 2]>()).sum::<usize>();
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = guard.as_mut().filter(|s| s.families.is_of(&m.families) && bytes <= MAX_BYTES - s.bytes)
        && let Some(entry) = s.tops.get_mut(key).filter(|e| Arc::ptr_eq(&e.faces, &tops.faces) && e.patterns.len() < 4)
    {
        if let Some(hit) = cached(entry) {
            return Some(hit);
        }
        s.bytes += bytes;
        entry.patterns.push((pat.clone(), Arc::clone(&lines)));
    }
    Some(lines)
}

fn face_key_allocations(mut face: &crate::family::FormFace) -> usize {
    let mut bytes = 0;
    while let crate::family::FormFace::Cut { face: inner, .. } = face {
        bytes += size_of::<crate::family::FormFace>();
        face = inner;
    }
    bytes
}

pub(crate) fn cached(model: &Model, c: &Component, key: &Key, tolerance: f64) -> Shape {
    let id = (tolerance.to_bits(), key.clone());
    {
        let mut slot = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        initialize(&mut slot, model);
        if let Some(shape) = slot.as_ref().and_then(|s| s.shapes.get(&id)) {
            return shape.clone();
        }
    }
    // Failed fine builds (including a CSG limit) use the default. Remember that choice too.
    let shape = chords::refine(tolerance, || model.component_local_pieces(c)).filter(|pieces| !pieces.is_empty()).map(Arc::new);
    let bytes = 256
        + key.0.len()
        + key.1.len()
        + key.3.len()
        + shape.as_ref().map_or(0, |pieces| {
            pieces.capacity() * size_of::<Piece>()
                + pieces
                    .iter()
                    .map(|p| {
                        p.tris.capacity() * size_of::<[P3; 3]>()
                            + p.faces.capacity() * size_of::<u32>()
                            + p.keys.capacity() * size_of::<crate::family::FormFace>()
                            + p.keys.iter().map(face_key_allocations).sum::<usize>()
                            + p.paint.capacity() * size_of::<String>()
                            + p.paint.iter().map(String::capacity).sum::<usize>()
                            + (p.path.capacity() + p.nested.capacity()) * size_of::<crate::ids::Guid>()
                            + p.outline.capacity() * size_of::<P2>()
                            + p.material.capacity()
                            + p.holes.capacity() * size_of::<Vec<P2>>()
                            + p.holes.iter().map(|h| h.capacity() * size_of::<P2>()).sum::<usize>()
                    })
                    .sum::<usize>()
        });
    let mut slot = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if bytes <= MAX_BYTES
        && let Some(cache) = slot.as_mut().filter(|s| s.families.is_of(&model.families))
        && !cache.shapes.contains_key(&id)
    {
        if cache.bytes + bytes > MAX_BYTES {
            cache.shapes.clear();
            cache.tops.clear();
            cache.bytes = 0;
        }
        cache.bytes += bytes;
        cache.shapes.insert(id, shape.clone());
    }
    shape
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{component_geometry::Components, engine::Session, model::Element};
    use serde_json::json;

    #[test]
    fn a_finer_mesh_over_the_csg_limit_still_draws_the_original_piece() {
        let mut s = Session::new();
        s.execute(
            "family",
            &json!({"name":"Ring","types":{"One":{}}, "forms":[
                {"circle":{"centre":[20000,0],"radius":300},"axis":[[0,0],[0,1]],"to":360},
                {"profile":[[30000,0],[31000,0],[31000,500],[30000,500]],"to":500,"void":true}
            ]}),
        )
        .unwrap();
        let id = s.execute("component", &json!({"family":"Ring","at":[0,0]})).unwrap()["id"].as_u64().unwrap();
        let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!("missing ring") };
        let f = &s.model.families["Ring"];
        let values = f.values("One", &c.params).unwrap();
        let error = chords::refine(1.0, || f.pieces(&values)).unwrap().unwrap_err();
        assert!(error.contains("to cut"), "{error}");
        let view = View { cx: 0.0, cy: 0.0, width: 700, height: 700, scale: 0.5, angle: 0.0 };
        let mut shapes = Components::for_plan(&s.model, view);
        let expected = s.model.component_pieces(c);
        assert!(!expected.is_empty());
        assert_eq!(shapes.pieces(c), expected);
    }
}
