//! Per-view choice of component meshes. Only the immutable local meshes cross draw calls.
//! Instance placement and the set of shapes meeting the window are resolved anew each draw.
use super::{Component, Key, Model, Piece};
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
    bytes: usize,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);
const MAX_BYTES: usize = 64 << 20;

pub(crate) fn cached(model: &Model, c: &Component, key: &Key, tolerance: f64) -> Shape {
    let id = (tolerance.to_bits(), key.clone());
    {
        let mut slot = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if !slot.as_ref().is_some_and(|s| s.families.is_of(&model.families)) {
            *slot = Some(Cache { families: model.families.identity(), shapes: BTreeMap::new(), bytes: 0 });
        }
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
