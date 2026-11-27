//! A camera settling in a project 3D view can request a finer immutable scene.
//! A moving camera or an edit keeps painting the last complete scene.
use super::*;
use std::sync::Weak;

const SETTLE_SECONDS: f64 = 0.2;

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
    /// Time on egui's frame clock when this camera has settled.
    target: Option<(Target, f64)>,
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
        let now = ctx.input(|i| i.time);
        if state.target.as_ref().is_none_or(|(t, _)| !t.same(&target)) {
            *state = Refinement { target: Some((target, now + SETTLE_SECONDS)), ..Default::default() };
            ctx.request_repaint_after_secs(SETTLE_SECONDS as f32);
            return;
        }
        if !state.requested {
            if let Some((_, deadline)) = &state.target
                && now < *deadline
            {
                ctx.request_repaint_after_secs((*deadline - now) as f32);
                return;
            }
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
            if worker.needs_start() {
                // An admitted worker wakes the UI on completion. A full queue needs a retry
                // even on an otherwise quiet view. egui subtracts the predicted frame time.
                ctx.request_repaint_after_secs(ctx.input(|i| i.predicted_dt) + 0.016);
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
        state.target = Some((Target { scene: Arc::downgrade(&done.scene), ..target }, now));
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
    use bimcraft_core::model::Element;
    use std::time::{Duration, Instant};

    #[test]
    fn moving_the_camera_restarts_the_delay_on_the_frame_clock() {
        let s = Session::new();
        let camera = Camera { azimuth: 0., elevation: 30., scale: 1., target: [0.; 3], width: 300, height: 200, lens: None };
        let moved = Camera { azimuth: 45., ..camera };
        let mut orbit = Orbit { scene: Some((Arc::clone(&s.model), Arc::new(Scene::new(&s.model)))), ..Default::default() };
        let mut card = crate::gpu::Card::default();
        let ctx = egui::Context::default();
        let mut frame = |time, camera| {
            let input = egui::RawInput { time: Some(time), predicted_dt: 0.25, ..Default::default() };
            ctx.run_ui(input, |ui| orbit.refine_project(ui.ctx(), &s.model, camera, &mut card)).drop_without_applying_deltas();
            orbit.refinement.requested
        };
        assert!(!frame(10.0, camera));
        assert!(!frame(10.1, moved));
        assert!(!frame(10.25, moved));
        assert!(frame(10.35, moved));
    }

    fn curved_project() -> (Session, Camera) {
        let mut s = Session::new();
        s.script(
            r#"family {"name":"Wheel","types":{"One":{}},"forms":[{"circle":{"centre":[0,0],"radius":2000},"to":500}]}
component {"family":"Wheel","at":[0,0]}"#,
        )
        .unwrap();
        let camera = Camera { azimuth: -90.0, elevation: 40.0, scale: 0.5, target: [0.0, 0.0, 250.0], width: 500, height: 400, lens: None };
        (s, camera)
    }

    #[test]
    fn a_lost_card_drops_the_staged_gpu_refinement_and_the_processor_refines_and_picks_the_curve() {
        let Some(gpu) = crate::gpu::headless() else {
            eprintln!("no graphics adapter here: staged refinement after device loss is not tried");
            return;
        };
        let (s, camera) = curved_project();
        let base = Arc::new(Scene::new(&s.model));
        let mut orbit = Orbit { scene: Some((Arc::clone(&s.model), Arc::clone(&base))), camera: Some(camera), ..Default::default() };
        let mut card = crate::gpu::Card::with(gpu);
        let ctx = egui::Context::default();
        orbit.refine_project(&ctx, &s.model, camera, &mut card);
        let target = orbit.refinement.target.as_ref().unwrap().0.clone();
        let staged = build(target, &crate::view_worker::Cancel::default()).unwrap();
        assert!(staged.mesh.is_some());
        let stale = Arc::clone(&staged.scene);
        orbit.refinement.staging = Some(staged);
        orbit.refinement.requested = true;
        card.gpu.as_ref().unwrap().lose();
        assert!(matches!(orbit.card_mesh(&ctx, &mut card, true), OnCard::Ready(None, Some(_))));
        orbit.refine_project(&ctx, &s.model, camera, &mut card);
        assert!(orbit.refinement.staging.is_none());
        assert!(Arc::ptr_eq(&orbit.scene.as_ref().unwrap().1, &base));
        ctx.input_mut(|i| i.time += 1.0);
        let deadline = Instant::now() + Duration::from_secs(30);
        while Arc::ptr_eq(&orbit.scene.as_ref().unwrap().1, &base) {
            orbit.refine_project(&ctx, &s.model, camera, &mut card);
            assert!(Instant::now() < deadline, "the processor's refinement did not settle");
            std::thread::sleep(Duration::from_millis(5));
        }
        let scene = &orbit.scene.as_ref().unwrap().1;
        assert!(!Arc::ptr_eq(scene, &stale));
        assert!(orbit.mesh.is_none());
        let wheel = s.model.elements.iter().find(|(_, e)| matches!(e, Element::Component(_))).unwrap().0;
        assert_eq!(scene.render(&camera, &[]).pick(250.0, 200.0), Some(*wheel));
    }

    #[test]
    fn settled_project_zoom_changes_its_scene_and_drops_a_superseded_camera_result() {
        let (s, camera) = curved_project();
        let base = Arc::new(Scene::new(&s.model));
        let mut orbit = Orbit { scene: Some((Arc::clone(&s.model), Arc::clone(&base))), camera: Some(camera), ..Default::default() };
        let mut card = crate::gpu::Card::default();
        let ctx = egui::Context::default();
        orbit.refine_project(&ctx, &s.model, camera, &mut card);
        assert!(!orbit.refinement.requested);
        let earlier = orbit.refinement.target.as_ref().unwrap().0.clone();
        let stale = build(earlier, &crate::view_worker::Cancel::default()).unwrap();
        orbit.refinement.staging = Some(stale);
        orbit.refinement.requested = true;
        let moved = Camera { azimuth: -75.0, ..camera };
        orbit.refine_project(&ctx, &s.model, moved, &mut card);
        assert!(orbit.refinement.staging.is_none());
        assert!(Arc::ptr_eq(&orbit.scene.as_ref().unwrap().1, &base));
        ctx.input_mut(|i| i.time += 1.0);
        let deadline = Instant::now() + Duration::from_secs(30);
        while Arc::ptr_eq(&orbit.scene.as_ref().unwrap().1, &base) {
            orbit.refine_project(&ctx, &s.model, moved, &mut card);
            assert!(Instant::now() < deadline, "the settled result never reached the project");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
