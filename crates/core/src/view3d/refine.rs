//! Camera-dependent chord tolerances for interactive 3D scenes.

use super::{Element, Finer, Model, NEAR, P3, Scene, ShapeKey, Tri, dot, sub, update};
use crate::component_geometry::{ComponentInstance, default_shape, fine_shape};
use crate::family::Fineness;
use crate::graphics::Look;

/// Count the triangles of every refined copy against the same budget.
const FINER_TRIS: usize = crate::derived::FINE_SHAPES_BYTES / std::mem::size_of::<Tri>();

// Reserve space for a replacement scene and mesh, plus the additional geometry and normals.
const COPIED: u64 = 512;
const ADDED: u64 = 672;

/// A camera as refining reads it: its axes and target, half its picture, px, and its scale; in perspective, its focal length,
/// px, and how far the eye stands from the target.
struct Sight {
    back: P3,
    right: P3,
    up: P3,
    target: P3,
    half: (f64, f64),
    scale: f64,
    eye: Option<(f64, f64)>,
}

impl Sight {
    /// None where the camera isn't a number, or its picture is no size.
    fn of(cam: &super::Camera) -> Option<Sight> {
        let numbers = cam.scale.is_finite()
            && cam.scale > 0.0
            && cam.azimuth.is_finite()
            && cam.elevation.is_finite()
            && cam.target.iter().all(|v| v.is_finite());
        if !numbers || cam.width == 0 || cam.height == 0 {
            return None;
        }
        let eye = match cam.lens {
            None => None,
            Some(lens) => {
                let f = f64::from(cam.width) * lens / super::FILM;
                let d = f / cam.scale;
                if !(lens.is_finite() && lens > 0.0 && f.is_finite() && d.is_finite() && d > 0.0) {
                    return None;
                }
                Some((f, d))
            }
        };
        let (back, right, up) = cam.axes();
        let half = (f64::from(cam.width) / 2.0, f64::from(cam.height) / 2.0);
        Some(Sight { back, right, up, target: cam.target, half, scale: cam.scale, eye })
    }

    /// Of what lies within `corners` (a box's, placed): none where it is wholly off the picture, beside it or (in perspective)
    /// behind the eye; else the px a mm it is seen at (in perspective, its nearest point's, no nearer than [`NEAR`]) and how
    /// near it is, the less the nearer (in perspective, how far in front of the eye).
    fn sees(&self, corners: &[P3; 8]) -> Option<(f64, f64)> {
        let (w, h) = self.half;
        // Wholly left, right, below, above, behind.
        let mut past = [true; 5];
        let mut nearest = f64::INFINITY;
        for p in corners {
            let d = sub(*p, self.target);
            let (x, y, z) = (dot(d, self.right), dot(d, self.up), dot(d, self.back));
            if !(x.is_finite() && y.is_finite() && z.is_finite()) {
                return None;
            }
            match self.eye {
                None => {
                    let (x, y) = (x * self.scale, y * self.scale);
                    past = [past[0] && x < -w, past[1] && x > w, past[2] && y < -h, past[3] && y > h, false];
                    nearest = nearest.min(-z);
                }
                // Each side of the picture a plane through the eye: wholly past one, it is wholly off the picture.
                Some((f, e)) => {
                    let ahead = e - z;
                    past = [
                        past[0] && x * f + w * ahead < 0.0,
                        past[1] && w * ahead - x * f < 0.0,
                        past[2] && y * f + h * ahead < 0.0,
                        past[3] && h * ahead - y * f < 0.0,
                        past[4] && ahead < NEAR,
                    ];
                    nearest = nearest.min(ahead);
                }
            }
        }
        if past.iter().any(|p| *p) {
            return None;
        }
        let scale = match self.eye {
            None => self.scale,
            Some((f, _)) => f / nearest.max(NEAR),
        };
        scale.is_finite().then_some((scale, nearest))
    }
}

/// Whether the box round `corners` meets section box `(lo, hi)`.
fn in_box(corners: &[P3; 8], (lo, hi): (P3, P3)) -> bool {
    (0..3).all(|k| corners.iter().any(|p| p[k] >= lo[k]) && corners.iter().any(|p| p[k] <= hi[k]))
}

impl Scene {
    /// Refine the interactive scene of `m` for `cam` and `look`. Returns a replacement snapshot only
    /// when a component moves to another chord band.
    pub fn refined(&self, m: &Model, cam: &super::Camera, look: &Look) -> Option<Scene> {
        self.refined_cancellable(m, cam, look, &|| false)
    }

    /// [`Scene::refined`], releasing superseded work between builds.
    pub fn refined_cancellable(&self, m: &Model, cam: &super::Camera, look: &Look, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Scene> {
        self.refined_with(m, cam, look, crate::memory::free(), FINER_TRIS, cancelled)
    }

    pub(crate) fn refined_with(
        &self,
        m: &Model,
        cam: &super::Camera,
        look: &Look,
        free: Option<u64>,
        budget: usize,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Option<Scene> {
        if cancelled() || !self.refinable {
            return None;
        }
        let sight = Sight::of(cam)?;
        let budget = match free.map(crate::memory::room) {
            None => budget,
            Some(room) => {
                let left = room.checked_sub((self.tris.len() as u64).saturating_mul(COPIED))?;
                budget.min(usize::try_from(left / ADDED).unwrap_or(usize::MAX))
            }
        };
        let cut = look.section_box();
        let mut asked = Vec::new();
        for (n, span) in self.spans.iter().enumerate() {
            if n % 256 == 0 && cancelled() {
                return None;
            }
            let id = span.id;
            let Some(Element::Component(c)) = m.elements.get(id) else { continue };
            let at = self.finer.get(&id).copied().unwrap_or_default();
            if !look.shows(id) {
                if at != Fineness::DEFAULT {
                    asked.push((f64::INFINITY, id, c, at, at, span.at.len()));
                }
                continue;
            }
            if at == Fineness::DEFAULT {
                // A broad world-space test avoids looking up local geometry for offscreen components.
                // Two margins cover the projection of the local margin onto any orthonormal placement.
                let [lo, hi] = crate::family::fineness::finer_reach(crate::family::fineness::finer_reach(span.bounds));
                let corners = std::array::from_fn(|k| std::array::from_fn(|axis| [lo, hi][(k >> axis) & 1][axis]));
                if cut.is_some_and(|b| !in_box(&corners, b)) || sight.sees(&corners).is_none() {
                    continue;
                }
            }
            let key = m.shape_key(c);
            let default = default_shape(m, &key, c);
            let Some(local) = default.bounds else { continue };
            let placement = ComponentInstance::placed(id, 0, &m.component_placement(c));
            let wider = crate::family::fineness::finer_reach(local);
            let corners = std::array::from_fn(|k| placement.place(std::array::from_fn(|axis| wider[(k >> axis) & 1][axis])));
            let seen = cut.is_none_or(|b| in_box(&corners, b)).then(|| sight.sees(&corners)).flatten();
            let (want, near) = seen.map_or((at, f64::INFINITY), |(scale, near)| (at.banded(scale, default.needs), near));
            if want != Fineness::DEFAULT || at != Fineness::DEFAULT {
                asked.push((near, id, c, at, want, span.at.len()));
            }
        }
        asked.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut remaining = budget;
        let mut finer = Finer::new();
        let mut changed = Vec::new();
        for (_, id, c, previous, want, tris) in asked {
            if cancelled() {
                return None;
            }
            let at = if want == Fineness::DEFAULT || remaining == 0 {
                Fineness::DEFAULT
            } else {
                let cost = if want == previous { tris } else { fine_shape(m, &m.shape_key(c), c, want).iter().map(|p| p.tris.len()).sum() };
                match remaining.checked_sub(cost) {
                    Some(left) => {
                        remaining = left;
                        want
                    }
                    None => {
                        remaining = 0;
                        Fineness::DEFAULT
                    }
                }
            };
            if at != Fineness::DEFAULT {
                finer.insert(id, at);
            }
            if at != previous
                && let Some(e) = m.elements.get(id)
            {
                changed.push((id, e));
            }
        }
        if changed.is_empty() || cancelled() {
            return None;
        }
        changed.sort_unstable_by_key(|(id, _)| *id);
        let made = update::element_tris(m, &changed, &m.wall_index(), &finer);
        self.spliced(m, made, finer, cancelled)
    }

    /// Remove superseded refined shapes before the scene is published. The default shapes and the
    /// shapes of runs and curtain walls remain available to incremental updates.
    pub(super) fn compact_fine_shapes(mut self) -> Scene {
        if !self.shape_keys.keys().any(|key| matches!(key, ShapeKey::Family(_, at) if *at != Fineness::DEFAULT)) {
            return self;
        }
        let mut keep = vec![false; self.shapes.len()];
        for (_, c) in &self.placements {
            keep[c.shape] = true;
        }
        for (key, &n) in &self.shape_keys {
            if !matches!(key, ShapeKey::Family(_, at) if *at != Fineness::DEFAULT) {
                keep[n] = true;
            }
        }
        if keep.iter().all(|k| *k) {
            return self;
        }
        let mut to = vec![usize::MAX; self.shapes.len()];
        for (n, shape) in std::mem::take(&mut self.shapes).into_iter().enumerate() {
            if keep[n] {
                to[n] = self.shapes.len();
                self.shapes.push(shape);
            }
        }
        self.shape_keys.retain(|_, n| {
            *n = to[*n];
            *n != usize::MAX
        });
        for (_, c) in &mut self.placements {
            c.shape = to[c.shape];
        }
        self.tris.remap_shapes(&to, &self.smooth, &mut self.shared);
        self
    }

    /// How many components have a finer chord band in this scene.
    pub fn refined_count(&self) -> usize {
        self.finer.len()
    }
}
