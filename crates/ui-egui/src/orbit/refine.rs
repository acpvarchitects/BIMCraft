//! A camera settling in a project 3D view can request a finer immutable scene.
//! A moving camera or an edit keeps painting the last complete scene.
use super::*;
use std::sync::Weak;
use std::time::{Duration, Instant};

#[derive(Clone)]
struct Target {
    model: Weak<Model>,
    scene: Weak<Scene>,
    view: Option<Id>,
    camera: Camera,
    card: bool,
}

impl Target {
    fn same(&self, other: &Self) -> bool {
        self.model.ptr_eq(&other.model)
            && self.scene.ptr_eq(&other.scene)
            && self.view == other.view
            && self.camera == other.camera
            && self.card == other.card
    }
}

struct Refined {
    target: Target,
    scene: Arc<Scene>,
    mesh: Option<Arc<Mesh>>,
}

#[derive(Default)]
pub(super) struct Refinement {
    target: Option<(Target, Instant)>,
    requested: bool,
    worker: Option<crate::view_worker::Latest<Target, Refined>>,
    staging: Option<Refined>,
}

fn build(target: Target, cancel: &crate::view_worker::Cancel) -> Option<Refined> {
    let (model, source) = (target.model.upgrade()?, target.scene.upgrade()?);
    let look = Look::of_3d_view(&model, target.view);
    let budget = source.refinement_budget(bimcraft_core::memory::free());
    if budget == 0 {
        return None;
    }
    let scene = Arc::new(source.refined_cancellable(&model, &target.camera, &look, budget, &|| cancel.cancelled())?);
    let mesh = if target.card {
        let mesh = Mesh::new_cancellable(&scene, &look, &|| cancel.cancelled()).ok()??;
        if !mesh.prepare_picking_cancellable(&|| cancel.cancelled()) {
            return None;
        }
        Some(Arc::new(mesh))
    } else {
        None
    };
    Some(Refined { target, scene, mesh })
}

impl Orbit {
    pub(super) fn refine_project(&mut self, ctx: &egui::Context, model: &Arc<Model>, camera: Camera, card: &mut crate::gpu::Card) {
        let Some((shown, source)) = &self.scene else { return };
        if !Arc::ptr_eq(shown, model) || self.fitting || self.streamed.is_some() {
            self.refinement = Default::default();
            return;
        }
        let target =
            Target { model: Arc::downgrade(model), scene: Arc::downgrade(source), view: self.view, camera, card: card.ready().is_some() };
        let state = &mut self.refinement;
        if state.target.as_ref().is_none_or(|(t, _)| !t.same(&target)) {
            *state = Refinement { target: Some((target, Instant::now())), ..Default::default() };
            ctx.request_repaint_after(Duration::from_millis(200));
            return;
        }
        if let Some((_, since)) = state.target.as_ref() {
            let wait = Duration::from_millis(200).saturating_sub(since.elapsed());
            if !wait.is_zero() {
                ctx.request_repaint_after(wait);
                return;
            }
        }
        if !state.requested {
            state.requested = true;
            let wake = ctx.clone();
            let worker = crate::view_worker::Latest::new(build, move || wake.request_repaint());
            worker.request(target.clone());
            state.worker = Some(worker);
        }
        if let Some(worker) = &state.worker {
            if worker.start().is_err() {
                return;
            }
            if worker.busy() {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
            if let Some(done) = worker.take().filter(|done| done.target.same(&target)) {
                state.staging = Some(done);
            }
        }
        let Some(done) = &state.staging else { return };
        if let Some(mesh) = &done.mesh {
            let Some(gpu) = card.gpu.as_mut() else {
                state.staging = None;
                return;
            };
            match gpu.prepare_refinement(ctx, mesh) {
                Ok(true) => {}
                Ok(false) => return,
                // A device or allocation failure leaves the complete scene and its mesh available.
                Err(_) => {
                    state.staging = None;
                    return;
                }
            }
        }
        let Some(done) = state.staging.take() else { return };
        if let Some(mesh) = done.mesh {
            self.mesh = Some((Arc::clone(model), Ok(mesh)));
        }
        state.target = Some((Target { scene: Arc::downgrade(&done.scene), ..target }, Instant::now()));
        self.scene = Some((Arc::clone(model), done.scene));
        self.picker = None;
        self.shown = None;
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bimcraft_core::engine::Session;

    #[test]
    fn settled_project_zoom_changes_its_scene_and_drops_a_superseded_camera_result() {
        let mut s = Session::new();
        s.script(
            r#"family {"name":"Wheel","types":{"One":{}},"forms":[{"circle":{"centre":[0,0],"radius":2000},"to":500}]}
component {"family":"Wheel","at":[0,0]}"#,
        )
        .unwrap();
        let camera = Camera { azimuth: -90.0, elevation: 40.0, scale: 0.5, target: [0.0, 0.0, 250.0], width: 500, height: 400, lens: None };
        let base = Arc::new(Scene::new(&s.model));
        let mut orbit = Orbit { scene: Some((Arc::clone(&s.model), Arc::clone(&base))), camera: Some(camera), ..Default::default() };
        let mut card = crate::gpu::Card::default();
        let ctx = egui::Context::default();
        orbit.refine_project(&ctx, &s.model, camera, &mut card);
        assert!(!orbit.refinement.requested);
        let (target, since) = orbit.refinement.target.as_mut().unwrap();
        *since -= Duration::from_secs(1);
        let earlier = target.clone();
        let stale = build(earlier, &crate::view_worker::Cancel::default()).unwrap();
        orbit.refinement.staging = Some(stale);
        orbit.refinement.requested = true;
        let moved = Camera { azimuth: -75.0, ..camera };
        orbit.refine_project(&ctx, &s.model, moved, &mut card);
        assert!(orbit.refinement.staging.is_none());
        assert!(Arc::ptr_eq(&orbit.scene.as_ref().unwrap().1, &base));
        let (_, since) = orbit.refinement.target.as_mut().unwrap();
        *since -= Duration::from_secs(1);
        let deadline = Instant::now() + Duration::from_secs(30);
        while Arc::ptr_eq(&orbit.scene.as_ref().unwrap().1, &base) {
            orbit.refine_project(&ctx, &s.model, moved, &mut card);
            assert!(Instant::now() < deadline, "the settled result never reached the project");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
