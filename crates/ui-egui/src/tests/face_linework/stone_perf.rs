//! Release benchmarks driven through the desktop harness at 1600 × 800 and 1 pixel per point.
//! Timed steps include app work and egui layout/output, through the harness's AccessKit update.
//! The moving preview's tessellation is measured separately. Neither interval includes GPU submission, presentation, or a wait
//! for another frame.

use super::*;
use bimcraft_core::dxf::Shape as DxfShape;
use bimcraft_core::face::{Chart, FaceId};
use bimcraft_core::face_linework::DxfPlacement;
use bimcraft_core::graphics::Look;
use bimcraft_core::render::{self, Drawing};
use bimcraft_core::snap::Snaps;
use bimcraft_core::view3d::{Scene, gpu::Mesh};
use egui::epaint::ColorMode;
use std::{path::PathBuf, time::Instant};

const HEIGHT: f64 = 6400.0;
const MARGIN: f64 = 200.0;
const SAMPLES: usize = 30;
const CAD_NAME: &str = "Stone benchmark";

struct Fixture {
    case: String,
    path: PathBuf,
    width: f64,
    arc: f64,
}

impl Fixture {
    fn from_env() -> Self {
        let case = std::env::var("BIMCRAFT_STONE_CASE").expect("set BIMCRAFT_STONE_CASE to small, bay, facade, arc or arc_facade");
        let folder = PathBuf::from(std::env::var_os("BIMCRAFT_STONE_DIR").expect("set BIMCRAFT_STONE_DIR to the DXF fixture directory"));
        let (file, width, arc) = match case.as_str() {
            "small" => ("small.dxf", 2000.0, 0.0),
            "bay" => ("bay.dxf", 4000.0, 0.0),
            "facade" => ("facade.dxf", 16000.0, 0.0),
            "arc" => ("bay.dxf", 4000.0, 30.0),
            "arc_facade" => ("facade.dxf", 16000.0, 30.0),
            other => panic!("unknown stone fixture {other}"),
        };
        Self { case, path: folder.join(file), width, arc }
    }

    fn wall(&self) -> (Harness<'static, BimApp>, Id, Chart, P2) {
        let params = json!({"points": [[-MARGIN, 0.0], [self.width + MARGIN, 0.0]], "height": HEIGHT, "arc": self.arc});
        let h = wide(&format!("wall {params}"));
        let host = ids(&h, "wall")[0];
        let model = &h.state().session.model;
        let chart = model.face_chart(model.guid(host), FaceId::Exterior).unwrap();
        let extent = wall_stations(&chart);
        let across = self.width / chart.station_scale();
        assert!(extent[1] - extent[0] > across + 2.0 * 50.0, "wall is too short for the drawing");
        // Even with object snaps disabled a free click uses the 10 mm drafting grid
        // in developed coordinates. Keep the requested anchor and every sample on it.
        let k = chart.station_scale();
        let middle = (extent[0] + extent[1] + across) * 0.5;
        let anchor = P2((middle * k / 10.).round() * 10. / k, MARGIN);
        (h, host, chart, anchor)
    }

    fn import(&self, h: &mut Harness<BimApp>) -> (Id, usize) {
        let id = execute(h, "import_cad", json!({"path": self.path, "name": CAD_NAME, "position": "origin", "units": "mm"}))["id"]
            .as_u64()
            .unwrap();
        let model = &h.state().session.model;
        let Some(Element::CadImport(import)) = model.elements.get(id) else { panic!("CAD import {id} is missing") };
        let cad = &model.cads[CAD_NAME];
        let curves = cad
            .dxf()
            .entities
            .iter()
            .filter(|e| {
                cad.shows(e, &import.hidden)
                    && matches!(e.shape, DxfShape::Line(..) | DxfShape::Polyline { .. } | DxfShape::Arc { .. } | DxfShape::Circle { .. })
            })
            .count();
        assert!(curves > 0, "DXF fixture has no visible curves");
        (id, curves)
    }

    fn emit(&self, metric: &str, ms: f64, n: usize, details: Value) {
        let mut row = json!({
            "case": self.case, "metric": metric, "ms": ms, "n": n,
            "timer": "wall_clock_egui_harness_step", "window_px": [1600, 800], "pixels_per_point": 1,
            "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        });
        row.as_object_mut().unwrap().extend(details.as_object().unwrap().clone());
        println!("STONE_METRIC {row}");
    }

    fn emit_samples(&self, metric: &str, mut samples: Vec<f64>, mut details: Value) {
        samples.sort_by(f64::total_cmp);
        let n = samples.len();
        details["p95"] = json!(samples[(n * 95).div_ceil(100) - 1]);
        self.emit(metric, (samples[(n - 1) / 2] + samples[n / 2]) * 0.5, n, details);
    }
}

fn execute(h: &mut Harness<BimApp>, command: &str, params: Value) -> Value {
    h.state_mut().exec(command, &params).unwrap_or_else(|e| panic!("{command}: {e}"))
}

fn linework<'a>(h: &'a Harness<'_, BimApp>, id: Id) -> &'a FaceLinework {
    let Some(Element::FaceLinework(mark)) = h.state().session.model.elements.get(id) else { panic!("linework {id} is missing") };
    mark
}

fn wall_stations(chart: &Chart) -> [f64; 2] {
    chart.outline.iter().flatten().fold([f64::INFINITY, f64::NEG_INFINITY], |[min, max], p| [min.min(p.0), max.max(p.0)])
}

fn face_camera(h: &mut Harness<BimApp>, chart: &Chart) {
    let app = h.state_mut();
    let [lo, hi] = wall_stations(chart);
    let center = P2((lo + hi) * 0.5, HEIGHT * 0.5);
    let [nx, ny, _] = chart.normal(center);
    let rect = app.orbit.rect;
    let mut camera = app.orbit.camera.unwrap();
    camera.azimuth = ny.atan2(nx).to_degrees();
    camera.elevation = 0.0;
    camera.target = chart.point(center);
    camera.scale = 0.85 * f64::from(app.orbit.ppp) * (f64::from(rect.width()) / (hi - lo)).min(f64::from(rect.height()) / HEIGHT);
    app.orbit.camera = Some(camera);
    h.run_steps(3);
}

fn timed_frames(h: &mut Harness<BimApp>, frames: usize) -> f64 {
    let start = Instant::now();
    h.run_steps(frames);
    start.elapsed().as_secs_f64() * 1000.0
}

fn timed_click(h: &mut Harness<BimApp>, at: Pos2) -> f64 {
    h.hover_at(at);
    h.step();
    h.event(button(at, true));
    h.event(button(at, false));
    // The harness delivers a queued event per frame, even within the same step.
    timed_frames(h, 1)
}

fn preview_paths(h: &Harness<BimApp>) -> (usize, Option<Pos2>) {
    fn inspect(shape: &egui::Shape, accent: egui::Color32, count: &mut usize, first: &mut Option<Pos2>) {
        match shape {
            egui::Shape::Path(path) if path.stroke.width == 2.0 && path.stroke.color == ColorMode::Solid(accent) => {
                *count += 1;
                if first.is_none() {
                    *first = path.points.first().copied();
                }
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| inspect(shape, accent, count, first)),
            _ => {}
        }
    }
    let rect = h.state().orbit.rect;
    let accent = crate::style::pal().accent;
    let (mut count, mut first) = (0, None);
    for clipped in h.output().shapes.iter().filter(|shape| rect.contains_rect(shape.clip_rect)) {
        inspect(&clipped.shape, accent, &mut count, &mut first);
    }
    (count, first)
}

#[test]
#[ignore = "release benchmark using external stone DXF fixtures"]
fn stone_perf_dxf_placement() {
    let fixture = Fixture::from_env();
    let (mut h, host, chart, anchor) = fixture.wall();
    let (cad, curves) = fixture.import(&mut h);
    let drawing = DxfPlacement::new(&h.state().session.model, cad).unwrap();
    h.state_mut().open_sheet(Sheet::View3D);
    h.run();
    face_camera(&mut h, &chart);
    h.state_mut().snaps = Snaps::none();
    press(&mut h, "Annotate");
    press(&mut h, "Face Linework");
    let [lo, hi] = wall_stations(&chart);
    let hit = h.state().screen3(chart.point(P2((lo + hi) * 0.5, HEIGHT * 0.5)));
    click_at(&mut h, hit);
    assert!(
        matches!(h.state().sketch.as_ref().map(|sk| sk.of),
            Some(crate::sketch::Of::FaceLinework { host: picked, face: FaceId::Exterior, edit: None }) if picked == chart.element),
        "could not pick wall {host}: {:?}",
        h.state().status
    );
    let history = h.state().session.history().len();
    press(&mut h, "Place DXF");
    press(&mut h, &format!("{CAD_NAME} · {cad}"));
    assert!(matches!(h.state().tool, Tool::PlaceFaceDxf(_)), "{:?}", h.state().status);
    face_camera(&mut h, &chart);
    h.input_mut().events.push(Event::PointerGone);
    h.step();
    assert_eq!(preview_paths(&h), (0, None));

    let k = chart.station_scale();
    let developed = chart.clone().developed();
    let expected = drawing.curves(&developed, P2(anchor.0 * k, anchor.1), 1.0, 0.0).unwrap();
    let first = expected[0].points()[0];
    let preview_points = (0..SAMPLES + 3)
        .map(|frame| {
            let du = ((frame % 11) as f64 - 5.0) * 10.0;
            let dv = ((frame % 9) as f64 - 4.0) * 10.0;
            let cursor = h.state().screen3(chart.point(anchor + P2(du / k, dv)));
            let first_point = h.state().screen3(developed.point(first + P2(du, dv)));
            (cursor, first_point)
        })
        .collect::<Vec<_>>();
    let mut samples = Vec::with_capacity(SAMPLES);
    for (frame, &(at, first_point)) in preview_points.iter().enumerate() {
        assert!(h.state().orbit.rect.contains(at), "preview cursor outside the 3D canvas");
        h.hover_at(at);
        let elapsed = timed_frames(&mut h, 1);
        let (count, drawn_first) = preview_paths(&h);
        assert_eq!(count, curves, "preview frame {frame}");
        assert!(
            drawn_first.is_some_and(|point| point.distance(first_point) < 0.25),
            "preview frame {frame}: first point {drawn_first:?} should follow the cursor to {first_point:?}"
        );
        if frame >= 3 {
            samples.push(elapsed);
        }
    }

    // Repeat the same cursor motion so tessellation and output cloning stay out of the measured UI frames.
    let mut tessellation = Vec::with_capacity(SAMPLES);
    for (frame, &(at, _)) in preview_points.iter().enumerate() {
        h.hover_at(at);
        h.step();
        let output = h.output();
        let shapes = output.shapes.clone();
        let start = Instant::now();
        let primitives = h.ctx.tessellate(shapes, output.pixels_per_point);
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        assert!(!primitives.is_empty());
        if frame >= 3 {
            tessellation.push(elapsed);
        }
    }
    assert!(h.state().sketch.as_ref().unwrap().lines.is_empty());
    assert_eq!(h.state().session.history().len(), history);
    let at = h.state().screen3(chart.point(anchor));
    let placed = timed_click(&mut h, at);
    assert_eq!(h.state().sketch.as_ref().unwrap().lines.len(), curves, "{:?}", h.state().status);
    assert_eq!(h.state().session.history().len(), history);
    let finish_at = h.get_by_label("Finish Edit Mode").rect().center();
    let finished = timed_click(&mut h, finish_at);
    assert!(h.state().sketch.is_none(), "{:?}", h.state().status);
    let (_, made) = selected(&h);
    assert_eq!(made.curves.len(), curves);
    assert_eq!((made.host, made.face), (chart.element, FaceId::Exterior));
    assert_eq!(h.state().session.history().len(), history + 1);
    assert!(
        made.curves.iter().zip(&expected).all(|(stored, wanted)| {
            let start = stored.start();
            P2(start.0 * k, start.1).dist(wanted.start()) < 1.0
        }),
        "the placement is more than 1 mm from the requested anchor"
    );
    assert!(!made.outside(&h.state().session.model));
    assert!(!h.state().orbit.on_card);

    let details = json!({"view": "3d", "renderer": "software_3d_and_egui_shapes", "visible_curves": curves});
    fixture.emit_samples("place_dxf_preview_cursor", samples, details.clone());
    let mut tessellation_details = details.clone();
    tessellation_details["timer"] = json!("wall_clock_egui_tessellate");
    tessellation_details["renderer"] = json!("egui_cpu_tessellator");
    tessellation_details["scope"] = json!("whole_ui_frame");
    fixture.emit_samples("place_dxf_preview_tessellation", tessellation, tessellation_details);
    let mut details = details;
    details["frames"] = json!(2);
    fixture.emit("place_dxf_click", placed, 1, details.clone());
    fixture.emit("place_dxf_finish", finished, 1, details);
}

enum ViewFrame {
    Orbit(Arc<Scene>),
    Cut(usize),
    Plan(Arc<Drawing>),
}

impl ViewFrame {
    fn shown(h: &Harness<BimApp>) -> Self {
        let a = h.state();
        match a.sheet {
            Sheet::View3D => {
                let (model, scene) = a.orbit.scene.as_ref().expect("3D scene is missing");
                assert!(Arc::ptr_eq(model, &a.session.model), "3D scene is stale");
                assert!(!a.orbit.on_card);
                Self::Orbit(Arc::clone(scene))
            }
            Sheet::Section(_) => Self::Cut(a.cut.pictures),
            Sheet::Plan(_) => Self::Plan(a.canvas.drawing.shown_drawing().expect("plan drawing is missing")),
            _ => panic!("unexpected benchmark view"),
        }
    }

    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Orbit(a), Self::Orbit(b)) => Arc::ptr_eq(a, b),
            (Self::Cut(a), Self::Cut(b)) => a == b,
            (Self::Plan(a), Self::Plan(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    fn ink(&self, h: &Harness<BimApp>, id: Id) -> (&'static str, usize, &'static str) {
        let app = h.state();
        let model = &app.session.model;
        let owned = |drawing: &Drawing| drawing.owners.iter().filter(|owner| **owner == Some(id)).count();
        match self {
            Self::Orbit(scene) => {
                assert!(scene.incomplete_face_linework().is_empty(), "the desktop clipped an oversized drawing");
                let mesh = Mesh::new(scene, &Look::of_3d_view(model, app.active_3d())).unwrap();
                let owner = mesh.owners.iter().position(|o| o.id == id).expect("no 3D face ink") + 1;
                let vertices = mesh.vertices.iter().filter(|v| v.owner as usize == owner).count();
                ("ink_vertices", vertices, "software_3d_inline_and_egui_shapes")
            }
            Self::Cut(_) => {
                let Sheet::Section(view_id) = app.sheet else { panic!("expected section or elevation") };
                let view = app.canvas.view(view_id).unwrap();
                let drawing = render::section(model, view_id, view);
                ("ink_primitives", owned(&drawing), "software_cut_inline_and_egui_shapes")
            }
            Self::Plan(drawing) => ("ink_primitives", owned(drawing), "egui_shapes"),
        }
    }
}

fn add_linework(h: &mut Harness<BimApp>, host: Id, face: FaceId, anchor: P2, cad: Id, curves: usize) -> Id {
    let added = execute(h, "face_linework", json!({"host": host, "face": face, "from_cad": cad, "at": anchor, "style": "Thin Lines"}));
    assert_eq!(added["outside"], false, "drawing must fit the host face");
    let id = added["id"].as_u64().unwrap();
    assert_eq!(linework(h, id).curves.len(), curves);
    execute(h, "delete", json!({"ids": [cad]}));
    assert!(h.state().session.model.elements.get(cad).is_none());
    id
}

fn measure_view(fixture: &Fixture, h: &mut Harness<BimApp>, label: &str, id: Id, visible: bool) {
    h.input_mut().events.push(Event::PointerGone);
    h.run_steps(5);
    let warm = ViewFrame::shown(h);
    let samples = (0..SAMPLES).map(|_| timed_frames(h, 1)).collect::<Vec<_>>();
    assert!(warm.same(&ViewFrame::shown(h)), "{label} unexpectedly rebuilt during steady frames");

    let before = linework(h, id);
    let curves = before.curves.len();
    let style = if before.style == "Thin Lines" { "Wide Lines" } else { "Thin Lines" };
    let model_before = Arc::clone(&h.state().session.model);
    execute(h, "face_linework", json!({"id": id, "style": style}));
    assert!(!Arc::ptr_eq(&model_before, &h.state().session.model));
    assert_eq!(linework(h, id).style, style);
    let cold = timed_frames(h, 1);
    let rebuilt = ViewFrame::shown(h);
    assert!(!warm.same(&rebuilt), "{label} still shows the pre-edit view");
    let (count_key, ink, renderer) = rebuilt.ink(h, id);
    assert_eq!(ink > 0, visible, "{label} has {ink} face-linework primitives");
    let mut details = json!({"view": label, "renderer": renderer, "source_curves": curves, "ink_visible": visible});
    details[count_key] = json!(ink);
    fixture.emit_samples("ui_steady_frame", samples, details.clone());
    details["edit"] = json!("face_linework_style");
    details["frames"] = json!(1);
    fixture.emit("ui_first_frame_after_edit", cold, 1, details);
}

#[test]
#[ignore = "release benchmark using external stone DXF fixtures"]
fn stone_perf_first_hover() {
    use crate::workplane::{Aim, Picking, aim};
    use std::time::Duration;
    let fixture = Fixture::from_env();
    let (mut h, host, chart, anchor) = fixture.wall();
    let (cad, curves) = fixture.import(&mut h);
    let id = add_linework(&mut h, host, FaceId::Exterior, anchor, cad, curves);
    let model = &h.state().session.model;
    let look = Look::of_3d(model);
    let points = linework(&h, id).curves[0].points();
    let edge = points.windows(2).max_by(|a, b| a[0].dist(a[1]).total_cmp(&b[0].dist(b[1]))).unwrap();
    let mid = (edge[0] + edge[1]) * 0.5;
    let [nx, ny, _] = chart.normal(mid);
    let mut orbit = crate::orbit::Orbit::default();
    let ctx = egui::Context::default();
    assert!(orbit.prepare(&ctx, model, (1600, 800), None, false));
    let installed = Instant::now();
    let scene = &orbit.scene.as_ref().unwrap().1;
    let mut cam = orbit.camera.unwrap();
    cam.azimuth = ny.atan2(nx).to_degrees();
    cam.elevation = 0.0;
    cam.target = chart.point(mid);
    let (x, y, _) = cam.project(cam.target);
    let pick = || {
        let start = Instant::now();
        let Some(Aim::Face(face)) = aim(scene, &cam, (x, y), &Picking::Surface, &look, 1.0) else { panic!("missed survey") };
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(face.owner, id);
        (face, elapsed)
    };
    let (first, elapsed) = pick();
    while scene.needs_ink_picking() {
        assert!(installed.elapsed() < Duration::from_secs(60), "ink worker did not finish");
        std::thread::sleep(Duration::from_millis(1));
    }
    let ready = installed.elapsed().as_secs_f64() * 1000.0;
    let (warm, warm_ms) = pick();
    assert!(!warm.tris.is_empty());
    assert_eq!((first.owner, first.at, first.normal), (warm.owner, warm.at, warm.normal));
    assert_eq!(warm, scene.face_at(&cam, (x, y), &look).unwrap());
    fixture.emit("first_hover",elapsed,1,json!({"timer":"work_plane_surface_pick","view":"3d","warm_ms":warm_ms,"ready_by_ms":ready,"highlight_pending":first.tris.is_empty()}));
}

// Measure an edit that leaves all ribbons intact, then one that changes a single stone.
// As in measure_view, the first-frame timer starts after the command and excludes validation.
fn local_edits(fixture: &Fixture, h: &mut Harness<BimApp>, id: Id) {
    let style = linework(h, id).style.clone();
    let pen = h.state().session.model.line_styles[&style].pen;
    execute(h, "line_style", json!({"name":"Recoloured survey","pen":pen,"color":[155,50,48]}));
    h.run_steps(3);
    let mut curves = serde_json::to_value(linework(h, id)).unwrap()["curves"].take();
    let mut measure = |what: &str, params: Value| {
        let before = ViewFrame::shown(h);
        let begin = Instant::now();
        execute(h, "face_linework", params);
        let command = begin.elapsed().as_secs_f64() * 1000.;
        let elapsed = timed_frames(h, 1);
        let after = ViewFrame::shown(h);
        assert!(!before.same(&after));
        let (_, vertices, _) = after.ink(h, id);
        assert!(vertices > 0);
        fixture.emit(what, elapsed, 1, json!({"view":"3d","command_ms":command,"ink_vertices":vertices}));
        h.run_steps(2);
    };
    let point = &mut curves[0]["points"][0][1];
    *point = json!(point.as_f64().unwrap() + 0.1);
    measure("recolour", json!({"id":id,"style":"Recoloured survey"}));
    measure("one_stroke", json!({"id":id,"curves":curves}));
}

#[test]
#[ignore = "release benchmark using external stone DXF fixtures"]
fn stone_perf_view_frames() {
    let fixture = Fixture::from_env();
    let (mut h, host, chart, anchor) = fixture.wall();
    let (cad, curves) = fixture.import(&mut h);
    let id = add_linework(&mut h, host, FaceId::Exterior, anchor, cad, curves);
    let plan = h.state().sheet;
    let view_line = json!({"start": [fixture.width + 1000.0, 3000.0], "end": [-1000.0, 3000.0]});
    let elevation = execute(&mut h, "elevation", view_line.clone())["id"].as_u64().unwrap();
    let section = execute(&mut h, "section", view_line)["id"].as_u64().unwrap();
    h.state_mut().open_sheet(Sheet::View3D);
    h.run();
    face_camera(&mut h, &chart);
    measure_view(&fixture, &mut h, "3d", id, true);
    for (label, sheet, visible) in
        [("elevation", Sheet::Section(elevation), true), ("section", Sheet::Section(section), true), ("plan_wall_control", plan, false)]
    {
        h.state_mut().open_sheet(sheet);
        measure_view(&fixture, &mut h, label, id, visible);
    }

    h.state_mut().open_sheet(Sheet::View3D);
    h.run();
    face_camera(&mut h, &chart);
    local_edits(&fixture, &mut h, id);

    // Plans show top-face drawings. Put the same outlines on a slab to measure visible ink in plan.
    let x = fixture.width + MARGIN;
    let y = HEIGHT - MARGIN;
    let floor = json!({"boundary": [[-MARGIN, -MARGIN], [x, -MARGIN], [x, y], [-MARGIN, y]]});
    let mut h = wide(&format!("floor {floor}"));
    let host = ids(&h, "floor")[0];
    let (cad, curves) = fixture.import(&mut h);
    let id = add_linework(&mut h, host, FaceId::Top, P2(0.0, 0.0), cad, curves);
    h.state_mut().open_first_plan();
    measure_view(&fixture, &mut h, "plan_slab_top", id, true);
}
