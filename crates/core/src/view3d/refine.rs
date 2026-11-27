//! View-dependent meshes for the project 3D scene. The authored model and export scene
//! keep their ordinary tessellation. A settled camera can replace just the changed owners.
use super::*;
use crate::component_geometry::{self, Key};
use crate::family::{Piece, chords};
use crate::model::Component;

#[derive(Clone)]
pub(super) struct Choice {
    pub(super) tolerance: f64,
    pub(super) pieces: Arc<Vec<Piece>>,
}

struct Metric {
    gap: f64,
    bounds: Option<[P3; 2]>,
    envelope: Option<[P3; 2]>,
}

#[derive(Clone, Default)]
pub(super) struct Resolution {
    pub(super) chosen: BTreeMap<Id, Choice>,
    metrics: Arc<OnceLock<BTreeMap<Key, Metric>>>,
}

fn corners(b: [P3; 2]) -> impl Iterator<Item = P3> {
    (0..8).map(move |n| std::array::from_fn(|k| b[(n >> k) & 1][k]))
}

fn scale_band(scale: f64, previous: Option<f64>) -> Option<f64> {
    let target = 0.5 / scale;
    if let Some(old) = previous
        && target >= old / std::f64::consts::SQRT_2
        && target < old * 2.0 * std::f64::consts::SQRT_2
    {
        return Some(old);
    }
    chords::tolerance(scale)
}

impl Scene {
    /// Resolve a surface picked from this project scene using the exact tessellation displayed for that component.
    pub fn component_face(&self, model: &Model, hit: Surface) -> Option<crate::paint::FaceAt> {
        let Some(choice) = self.resolution.chosen.get(&hit.id) else { return model.component_face(hit.id, hit.at, hit.normal) };
        let Element::Component(component) = model.elements.get(hit.id)? else { return None };
        let placement = model.component_placement(component);
        Model::face_on_pieces(choice.pieces.iter().map(|p| placement.solid(p)), hit.at, hit.normal)
    }

    fn curve_metrics(&self, m: &Model, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<&BTreeMap<Key, Metric>> {
        if self.resolution.metrics.get().is_none() {
            let mut metrics = BTreeMap::new();
            for (i, span) in self.spans.iter().enumerate() {
                if i % 64 == 0 && cancelled() {
                    return None;
                }
                let Some(Element::Component(c)) = m.elements.get(span.id) else { continue };
                metrics.entry(m.shape_key(c)).or_insert_with(|| {
                    let (ordinary, gap) = chords::measure(|| m.component_local_pieces(c));
                    let extent = bounds(ordinary.iter().flat_map(|p| p.tris.iter().flatten().copied()));
                    let envelope = m.families.get(&c.family).and_then(|family| {
                        let values = family.values(&c.type_name, &c.params).ok()?;
                        family.conservative_bounds(&values)
                    });
                    Metric { gap, bounds: extent, envelope }
                });
            }
            if cancelled() {
                return None;
            }
            let _ = self.resolution.metrics.set(metrics);
        }
        self.resolution.metrics.get()
    }

    /// Triangle allowance for a settled desktop view while its current scene remains displayed.
    /// Reserve room for a second scene, its picking data and its mesh before admitting extra detail.
    pub fn refinement_budget(&self, free: Option<u64>) -> usize {
        let available = free.map_or(256u64 << 20, |n| (n / 4).saturating_sub((self.tris.len() as u64).saturating_mul(512)));
        (available.min(256 << 20) / size_of::<Tri>() as u64) as usize
    }

    /// A scene at the curved detail visible through this camera, if any owner changed.
    /// The triangle budget counts each visible placement. A cancelled computation publishes no scene.
    pub fn refined_cancellable(
        &self,
        m: &Model,
        camera: &Camera,
        look: &Look,
        budget: usize,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Option<Scene> {
        if cancelled()
            || camera.width == 0
            || camera.height == 0
            || !camera.scale.is_finite()
            || camera.scale <= 0.0
            || !camera.azimuth.is_finite()
            || !camera.elevation.is_finite()
            || !camera.target.iter().all(|n| n.is_finite())
            || camera.lens.is_some_and(|l| !l.is_finite() || l <= 0.0)
        {
            return None;
        }
        if self.resolution.chosen.is_empty() && (budget == 0 || (camera.lens.is_none() && chords::tolerance(camera.scale).is_none())) {
            return None;
        }
        let metrics = self.curve_metrics(m, cancelled)?;
        let mut seen = Vec::new();
        let (back, ..) = camera.axes();
        let project = camera.projector();
        let cut = look.section_box();
        let visible = |b: [P3; 2]| {
            if let Some((lo, hi)) = cut
                && (0..3).any(|i| b[0][i] > hi[i] || b[1][i] < lo[i])
            {
                return false;
            }
            if camera.lens.is_some() && corners(b).all(|p| project.ahead(p) < NEAR) {
                return false;
            }
            Tiles::screen(&project, &b).is_none_or(|[x0, x1, y0, y1, ..]| {
                x1 >= -1.0 && x0 <= f64::from(camera.width) + 1.0 && y1 >= -1.0 && y0 <= f64::from(camera.height) + 1.0
            })
        };
        for (i, span) in self.spans.iter().enumerate() {
            if i % 128 == 0 && cancelled() {
                return None;
            }
            let Some(Element::Component(c)) = m.elements.get(span.id) else { continue };
            if !look.shows(span.id) {
                continue;
            }
            let key = m.shape_key(c);
            let Some(shape) = metrics.get(&key).filter(|s| s.gap > 0.0) else { continue };
            let world = if let Some(local) = shape.envelope {
                match crate::bounds::place_component(m, c, local) {
                    crate::bounds::Bounds::Box(bounds) => bounds,
                    _ => span.bounds,
                }
            } else {
                let placed = m.component_placement(c);
                shape.bounds.and_then(|local| bounds(corners(local).map(|p| placed.place(p)))).unwrap_or(span.bounds)
            };
            // The authored envelope encloses all bands. Where it is unknown we verify visibility
            // against the actual fine vertices below, including slivers past the ordinary box.
            if shape.envelope.is_some() && !visible(world) {
                continue;
            }
            let nearest = corners(world).map(|p| dot(sub(p, camera.target), back)).fold(f64::NEG_INFINITY, f64::max);
            let scale = match project.eye {
                Some((focal, eye)) => focal / (eye - nearest).max(NEAR),
                None => camera.scale,
            };
            let old = self.resolution.chosen.get(&span.id).map(|c| c.tolerance);
            if let Some(tol) = scale_band(scale, old).filter(|tol| *tol < shape.gap) {
                seen.push((nearest, span.id, c, key, tol, shape.envelope.is_some()));
            }
        }
        seen.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut chosen = BTreeMap::new();
        let mut left = budget;
        for (_, id, c, key, tolerance, enclosed) in seen {
            if left == 0 {
                break;
            }
            if cancelled() {
                return None;
            }
            let pieces = match self.resolution.chosen.get(&id) {
                Some(old) if old.tolerance == tolerance => Arc::clone(&old.pieces),
                _ => {
                    let Some(p) = component_geometry::fine_shape(m, c, &key, tolerance) else { continue };
                    p
                }
            };
            if !enclosed {
                let placement = m.component_placement(c);
                let world = bounds(pieces.iter().flat_map(|p| p.tris.iter().flatten()).map(|p| placement.place(*p)));
                if world.is_some_and(|b| !visible(b)) {
                    continue;
                }
            }
            let count = pieces.iter().map(|p| p.tris.len()).sum::<usize>();
            if count > left {
                break;
            }
            left -= count;
            chosen.insert(id, Choice { tolerance, pieces });
        }
        let changed = chosen.len() != self.resolution.chosen.len()
            || chosen.iter().any(|(id, v)| self.resolution.chosen.get(id).is_none_or(|old| old.tolerance != v.tolerance));
        if !changed {
            return None;
        }
        self.apply_choices(m, chosen, cancelled)
    }

    /// Carry only an already-budgeted, identical local mesh across an edit. A more expensive
    /// recipe must earn its place in the next camera pass with the other visible placements.
    pub(super) fn resolution_after(&self, before: &Model, after: &Model, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Resolution> {
        let mut resolution = Resolution::default();
        if !before.families.same_allocation(&after.families) {
            return Some(resolution);
        }
        for (&id, choice) in &self.resolution.chosen {
            if cancelled() {
                return None;
            }
            let (Some(Element::Component(was)), Some(Element::Component(now))) = (before.elements.get(id), after.elements.get(id)) else {
                continue;
            };
            if before.shape_key(was) == after.shape_key(now) {
                resolution.chosen.insert(id, choice.clone());
            }
        }
        Some(resolution)
    }

    pub(super) fn apply_choices(&self, m: &Model, chosen: BTreeMap<Id, Choice>, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Scene> {
        let owners: BTreeSet<_> = chosen.keys().chain(self.resolution.chosen.keys()).copied().collect();
        let mut made = HashMap::new();
        for id in owners {
            if cancelled() {
                return None;
            }
            let next = chosen.get(&id);
            if next.map(|c| c.tolerance) == self.resolution.chosen.get(&id).map(|c| c.tolerance) {
                continue;
            }
            let Some(Element::Component(c)) = m.elements.get(id) else { continue };
            let default;
            let pieces = match next {
                Some(choice) => choice.pieces.as_slice(),
                None => {
                    default = m.component_local_pieces(c);
                    &default
                }
            };
            made.insert(id, component_triangles(m, id, c, pieces));
        }
        self.spliced(m, made, Resolution { chosen, metrics: Arc::clone(&self.resolution.metrics) }, cancelled)
    }
}

fn component_triangles(m: &Model, id: Id, c: &Component, pieces: &[Piece]) -> Vec<Tri> {
    let placement = m.component_placement(c);
    let placed = pieces.iter().map(|p| placement.solid(p)).collect();
    let mut tris = Vec::new();
    for solid in component_solids(m, id, c, placed).into_iter().flat_map(|s| layered(m, s)) {
        solid.tris(&mut tris);
    }
    let rules = rules_of(m, std::iter::once(id));
    let faces: Vec<_> = tris.iter().map(|t| rules.get(&id).map_or("", |rule| rule.face(&t.p))).collect();
    painted(m, &mut tris, &faces);
    local_surfaces(&mut tris);
    tris
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Session;
    use serde_json::json;

    fn scene() -> (Session, Vec<Id>, Camera) {
        let mut s = Session::new();
        s.execute(
            "family",
            &json!({"name":"Wheel","types":{"One":{}},"forms":[{
            "circle":{"centre":[0,0],"radius":2000},"plane":"xz","from":-50,"to":50}]}),
        )
        .unwrap();
        let ids = [[0, 0], [200, 0], [0, 4500], [100_000, 0]]
            .into_iter()
            .map(|at| s.execute("component", &json!({"family":"Wheel","at":at})).unwrap()["id"].as_u64().unwrap())
            .collect();
        let camera =
            Camera { azimuth: -90.0, elevation: 0.0, scale: 0.4, target: [0.0, 0.0, 0.0], width: 700, height: 500, lens: Some(35.0) };
        (s, ids, camera)
    }

    #[test]
    fn a_pick_on_the_refined_wheel_resolves_the_visible_authored_side() {
        let (s, ids, camera) = scene();
        let m = &s.model;
        let ordinary = Scene::new(m);
        let fine = ordinary.refined_cancellable(m, &camera, &Look::of_3d_view(m, None), 1_000_000, &|| false).unwrap();
        let id = ids[0];
        let Some(Element::Component(c)) = m.elements.get(id) else { panic!("wheel") };
        let placed = m.component_placement(c);
        let choice = &fine.resolution.chosen[&id];
        for p in choice.pieces.iter().map(|p| placed.solid(p)) {
            for (t, k) in p.tris.iter().zip(&p.faces) {
                let key = &p.keys[*k as usize];
                if !matches!(key, crate::family::FormFace::Side { .. } | crate::family::FormFace::Edge(_)) {
                    continue;
                }
                let at = mul(add(add(t[0], t[1]), t[2]), 1.0 / 3.0);
                let normal = unit(cross(sub(t[1], t[0]), sub(t[2], t[0])));
                let hit = Surface { id, at, normal };
                if ordinary.component_face(m, hit).is_none() {
                    let resolved = fine.component_face(m, hit).expect("point on the visible finer face");
                    assert_eq!((&resolved.face, resolved.form), (key, p.form));
                    return;
                }
            }
        }
        panic!("the ordinary chords must lie over one millimetre away from at least one refined side");
    }

    #[test]
    fn project_camera_shares_each_band_and_spends_the_budget_nearest_first() {
        let (mut s, ids, camera) = scene();
        // The camera looks north. Give the second copy a distinct, closer depth in
        // the same resolution band, independent of rounding in the camera axes.
        s.execute("move", &json!({"ids":[ids[1]],"by":[0,-20]})).unwrap();
        let look = Look::of_3d_view(&s.model, None);
        let coarse = Scene::new(&s.model);
        let fine = coarse.refined_cancellable(&s.model, &camera, &look, usize::MAX, &|| false).unwrap();
        let selected = &fine.resolution.chosen;
        assert!(selected[&ids[0]].tolerance < selected[&ids[2]].tolerance);
        assert_eq!(selected[&ids[0]].tolerance, selected[&ids[1]].tolerance);
        assert!(!selected.contains_key(&ids[3]));
        let shape = |id| fine.placements.iter().find(|(_, instance)| instance.owner == id).unwrap().1.shape;
        assert_eq!(shape(ids[0]), shape(ids[1]));
        assert_ne!(shape(ids[0]), shape(ids[2]));
        let mesh = super::super::gpu::Mesh::new(&fine, &look).unwrap();
        assert!(mesh.shapes.iter().any(|shape| shape.instances.len() >= 2));
        let close_tris = selected[&ids[0]].pieces.iter().map(|p| p.tris.len()).sum::<usize>();
        let limited = coarse.refined_cancellable(&s.model, &camera, &look, close_tris, &|| false).unwrap();
        assert_eq!(limited.resolution.chosen.keys().copied().collect::<Vec<_>>(), [ids[1]]);
        assert!(
            fine.refined_cancellable(&s.model, &Camera { scale: camera.scale * 1.001, ..camera }, &look, usize::MAX, &|| false).is_none()
        );
        // Exactly coincident copies have identical depth and tie-break by element id.
        s.execute("move", &json!({"ids":[ids[1]],"by":[-200,20]})).unwrap();
        let tied = Scene::new(&s.model).refined_cancellable(&s.model, &camera, &look, close_tris, &|| false).unwrap();
        assert_eq!(tied.resolution.chosen.keys().copied().collect::<Vec<_>>(), [ids[0]]);
    }

    #[test]
    fn a_finer_project_silhouette_preserves_the_export_scene_and_survives_an_edit() {
        let (mut s, ids, _) = scene();
        let model = Arc::clone(&s.model);
        let look = Look::of_3d_view(&model, None);
        let angle = std::f64::consts::PI / 32.0;
        // Negative x keeps the other near copy away from the sampled edge.
        let cam = Camera {
            azimuth: -90.0,
            elevation: 0.0,
            width: 170,
            height: 130,
            scale: 2.0,
            target: [-2000.0 * angle.cos(), 0.0, 2000.0 * angle.sin()],
            lens: None,
        };
        let coarse = Scene::new(&model);
        let before = coarse.render_in(&cam, &[], &look);
        let glb = crate::gltf::export(&model).unwrap();
        let fine = coarse.refined_cancellable(&model, &cam, &look, usize::MAX, &|| false).unwrap();
        assert_ne!(before.pick(87.0, 65.0), Some(ids[0]));
        let image = fine.render_in(&cam, &[], &look);
        assert_eq!(image.pick(87.0, 65.0), Some(ids[0]));
        assert_ne!(image.pick(82.0, 65.0), Some(ids[0]));
        coarse.render_in(&cam, &[], &look).same_as(&before).unwrap();
        let far = Camera { scale: 0.0001, ..cam };
        let restored = fine.refined_cancellable(&model, &far, &look, usize::MAX, &|| false).unwrap();
        restored.render_in(&cam, &[], &look).same_as(&before).unwrap();
        assert!(restored.shape_keys.keys().all(|k| !matches!(k,ShapeKey::Family(_,t) if *t!=0)));
        assert!(crate::gltf::export(&model).unwrap().bytes == glb.bytes);
        s.execute("move", &json!({"ids":[ids[0]],"by":[-20,0]})).unwrap();
        let updated = fine.update(&model, &s.model);
        assert_eq!(updated.resolution.chosen[&ids[0]].tolerance, fine.resolution.chosen[&ids[0]].tolerance);
        assert_ne!(updated.tris, fine.tris);
    }

    #[test]
    fn building_fresh_house_and_curved_scenes_keeps_export_geometry_after_view_changes() {
        let mut house = Session::new();
        house.script(crate::sample::SAMPLE).unwrap();
        let (curved, _, curved_camera) = scene();
        for s in [&house, &curved] {
            let m = &s.model;
            let look = Look::of_3d_view(m, None);
            let before = Scene::new(m);
            let glb = crate::gltf::export(m).unwrap().bytes;
            let fitted = before.fit_in(AZIMUTH, ELEVATION, 400, 300, &look);
            let camera = if std::ptr::eq(s, &house) { Camera { scale: fitted.scale * 8.0, ..fitted } } else { curved_camera };
            if let Some(fine) = before.refined_cancellable(m, &camera, &look, 2_000_000, &|| false) {
                let reverted =
                    fine.refined_cancellable(m, &Camera { lens: None, scale: 1e-6, ..camera }, &look, 2_000_000, &|| false).unwrap();
                reverted.render_in(&camera, &[], &look).same_as(&before.render_in(&camera, &[], &look)).unwrap();
            }
            let rebuilt = Scene::new(m);
            let bits = |s: &Scene| s.tris.iter().map(|t| t.p.map(|p| p.map(f64::to_bits))).collect::<Vec<_>>();
            assert_eq!(bits(&before), bits(&rebuilt));
            assert_eq!(before.planes, rebuilt.planes);
            assert_eq!(before.faces, rebuilt.faces);
            assert_eq!(before.placements, rebuilt.placements);
            assert_eq!(before.shapes, rebuilt.shapes);
            assert!(crate::gltf::export(m).unwrap().bytes == glb);
        }
    }

    #[test]
    fn a_more_expensive_family_after_an_edit_reenters_through_the_camera_budget() {
        let (mut s, ids, cam) = scene();
        let before = Arc::clone(&s.model);
        let look = Look::of_3d_view(&before, None);
        let coarse = Scene::new(&before);
        let fine = coarse.refined_cancellable(&before, &cam, &look, usize::MAX, &|| false).unwrap();
        assert!(fine.resolution.chosen.contains_key(&ids[0]));
        let forms: Vec<_> = (0..30).map(|i| json!({"circle":{"centre":[0,i*100],"radius":3000},"plane":"xz","from":-50,"to":50})).collect();
        let edited = serde_json::from_value(json!({"types":{"One":{}},"forms":forms})).unwrap();
        s.model_mut().families.insert("Wheel".into(), edited);
        let updated = fine.update(&before, &s.model);
        assert!(updated.resolution.chosen.is_empty());
        let look = Look::of_3d_view(&s.model, None);
        assert!(updated.refined_cancellable(&s.model, &cam, &look, 100, &|| false).is_none());
        assert_eq!(updated.tris, Scene::new(&s.model).tris);
    }

    #[test]
    fn cancelled_or_invalid_camera_refinements_leave_the_source_drawable() {
        let (s, _, cam) = scene();
        let look = Look::of_3d_view(&s.model, None);
        let coarse = Scene::new(&s.model);
        for bad in [
            Camera { scale: f64::NAN, ..cam },
            Camera { width: 0, ..cam },
            Camera { lens: Some(f64::INFINITY), ..cam },
            Camera { target: [0.0, f64::NAN, 0.0], ..cam },
        ] {
            assert!(coarse.refined_cancellable(&s.model, &bad, &look, 10000, &|| false).is_none());
        }
        assert!(coarse.refined_cancellable(&s.model, &cam, &look, 1_000_000, &|| true).is_none());
        assert!(coarse.refined_cancellable(&s.model, &cam, &look, 0, &|| false).is_none());
        assert_eq!(coarse.refinement_budget(Some(0)), 0);
    }
    #[test]
    #[ignore = "measure a settled project camera on a quiet machine"]
    fn time_settled_project_camera_geometry() {
        let (mut s, _, camera) = scene();
        for column in 0..12 {
            for row in 0..8 {
                s.execute("component", &json!({"family":"Wheel","at":[(column - 5)*5250, row*5250]})).unwrap();
            }
        }
        let look = Look::of_3d_view(&s.model, None);
        let now = std::time::Instant::now();
        let source = Scene::new(&s.model);
        println!("base: {} triangles in {} placements, {:?}", source.tris.len(), source.placements.len(), now.elapsed());
        let mut current = source;
        for (name, cam) in [
            ("near", camera),
            ("repeat", camera),
            ("pan", Camera { target: [12000.0, 0.0, 0.0], ..camera }),
            ("zoom out", Camera { lens: None, scale: 0.0001, ..camera }),
        ] {
            let now = std::time::Instant::now();
            let next = current.refined_cancellable(&s.model, &cam, &look, 2_000_000, &|| false);
            let changed = next.is_some();
            let time = now.elapsed();
            if let Some(next) = next {
                current = next;
            }
            println!(
                "{name}: {} triangles, {} fine placements, {} local shapes, changed {changed}, {time:?}",
                current.tris.len(),
                current.resolution.chosen.len(),
                current.shapes.len()
            );
        }
    }
}
