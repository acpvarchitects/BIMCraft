//! Visible on an adaptive family's curves (Cristiano's choice, 2026-12-22): a curve whose Visible is on shows where its family
//! is placed in a project, in plans, sections and 3D views, and clicking it picks its component; one whose Visible is off or
//! unset, as every curve of a family from before it, shows nothing. Tied to a yes/no parameter, it shows as the type says.
//! Forms are built from their curves whatever it says.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::*;
use crate::engine::Session;
use crate::geom::P2;
use crate::graphics::Look;
use crate::model::{Element, Id};
use crate::render;
use crate::view3d::{Camera, Image, Scene};

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn id_of(v: Value) -> Id {
    v["id"].as_u64().unwrap()
}

/// Where the component stands on Level 1: its family's origin goes there.
const AT: [f64; 2] = [2000.0, 1000.0];
/// Line `shown` in the family, from its first placement point to its second, and its middle.
const SHOWN: [[f64; 3]; 2] = [[0.0, -300.0, 500.0], [1200.0, -300.0, 500.0]];
const SHOWN_MIDDLE: [f64; 3] = [600.0, -300.0, 500.0];
/// Line `hidden`, higher and on the other side of the family's x axis, and its middle.
const HIDDEN: [[f64; 3]; 2] = [[0.0, 600.0, 900.0], [1200.0, 600.0, 900.0]];
const HIDDEN_MIDDLE: [f64; 3] = [600.0, 600.0, 900.0];

/// Family point `p` where the component at [`AT`], unturned, has it in the model.
fn placed_at(p: [f64; 3]) -> [f64; 3] {
    [p[0] + AT[0], p[1] + AT[1], p[2]]
}

/// That in plan.
fn plan_at(p: [f64; 3]) -> P2 {
    let q = placed_at(p);
    P2(q[0], q[1])
}

/// Adaptive family `Rail`, a generic model: four placement points, line `shown` through the first two with Visible `visible`
/// (none for null) and line `hidden` through the other two with none, as every curve of a family from before Visible. Its
/// yes/no parameter `Show` is on in type `On`, off in type `Off`.
fn rail(visible: Value) -> Value {
    let point = |n: u32, origin: [f64; 3]| {
        json!({"id": format!("p{n}"),
               "operation": {"kind": "point", "host": {"type": "adaptive", "number": n, "frame": {"origin": origin}}}})
    };
    let mut shown = json!({"id": "shown", "operation": {"kind": "line", "a": "p1", "b": "p2"}});
    if !visible.is_null() {
        shown["appearance"] = json!({ "visible": visible });
    }
    json!({"name": "Rail", "category": "generic",
           "parameters": [{"name": "Show", "kind": "yesno", "value": true}],
           "types": {"On": {}, "Off": {"Show": false}},
           "adaptive": {"nodes": [point(1, SHOWN[0]), point(2, SHOWN[1]), point(3, HIDDEN[0]), point(4, HIDDEN[1]), shown,
                                  {"id": "hidden", "operation": {"kind": "line", "a": "p3", "b": "p4"}}]}})
}

/// `Rail`, `shown`'s Visible `visible`, its type `ty` placed at [`AT`]: the component's id.
fn placed(s: &mut Session, visible: Value, ty: &str) -> Id {
    run(s, "family", rail(visible));
    id_of(run(s, "component", json!({"family": "Rail", "type": ty, "at": AT})))
}

/// Level 1's plan round the component: 0.5 px a mm.
fn plan_view() -> render::View {
    render::View { scale: 0.5, cx: 2600.0, cy: 1150.0, width: 1200, height: 1200, angle: 0.0 }
}

/// The pixels that aren't paper within 6 mm of model point `p` in Level 1's plan.
fn ink_at(s: &Session, p: P2) -> usize {
    let view = plan_view();
    let pm = tiny_skia::Pixmap::decode_png(&render::png(&render::draw(&s.model, 100000, view)).unwrap()).unwrap();
    let (a, b) = (view.px(p - P2(6.0, 6.0)), view.px(p + P2(6.0, 6.0)));
    let (x0, x1) = (a.0.min(b.0) as u32, a.0.max(b.0) as u32);
    let (y0, y1) = (a.1.min(b.1) as u32, a.1.max(b.1) as u32);
    let paper = render::Rgb(255, 255, 255);
    (x0..=x1)
        .flat_map(|x| (y0..=y1).map(move |y| (x, y)))
        .filter(|&(x, y)| pm.pixel(x, y).is_some_and(|c| render::Rgb(c.red(), c.green(), c.blue()) != paper))
        .count()
}

/// A 3D view from the south-west, a little above, round the component: 0.5 px a mm.
fn camera() -> Camera {
    Camera { azimuth: -120.0, elevation: 20.0, scale: 0.5, target: [2600.0, 1150.0, 700.0], width: 800, height: 800, lens: None }
}

fn in_3d(s: &Session) -> Image {
    Scene::new(&s.model).render_in(&camera(), &[], &Look::of_3d(&s.model))
}

/// Whether a pixel within 2 of `(x, y)` in `img` picks `id`.
fn drawn_near(img: &Image, (x, y, _): (f64, f64, f64), id: Id) -> bool {
    (-2..=2).flat_map(|dx| (-2..=2).map(move |dy| (x + f64::from(dx), y + f64::from(dy)))).any(|(x, y)| img.pick(x, y) == Some(id))
}

/// The component `id` of the session.
fn component(s: &Session, id: Id) -> crate::model::Component {
    match s.model.elements.get(id) {
        Some(Element::Component(c)) => c.clone(),
        other => panic!("{id} is no component: {other:?}"),
    }
}

#[test]
fn a_curve_made_visible_is_drawn_in_plan_and_one_not_made_visible_is_not() {
    let mut s = Session::new();
    placed(&mut s, json!(1), "On");
    assert!(ink_at(&s, plan_at(SHOWN_MIDDLE)) > 0, "the visible curve, where the component puts it");
    assert!(ink_at(&s, plan_at([100.0, -300.0, 500.0])) > 0, "all along it");
    assert_eq!(ink_at(&s, plan_at(HIDDEN_MIDDLE)), 0, "not the other");
}

#[test]
fn clicking_a_visible_curve_in_plan_picks_its_component() {
    let mut s = Session::new();
    let id = placed(&mut s, json!(1), "On");
    let d = render::draw(&s.model, 100000, plan_view());
    assert_eq!(d.pick(d.view.px(plan_at(SHOWN_MIDDLE)), 3.0), Some(id), "its curve picks it");
    assert_eq!(d.pick(d.view.px(plan_at(HIDDEN_MIDDLE)), 3.0), None, "a curve not shown picks nothing");
}

#[test]
fn a_visible_curve_turns_and_mirrors_with_its_component_in_plan() {
    let mut s = Session::new();
    run(&mut s, "family", rail(json!(1)));
    run(&mut s, "component", json!({"family": "Rail", "type": "On", "at": AT, "angle": 90}));
    // Turned a quarter about its point: the middle (600, -300) goes to (300, 600) from it.
    assert!(ink_at(&s, P2(2300.0, 1600.0)) > 0, "where it stands, turned");
    assert_eq!(ink_at(&s, plan_at(SHOWN_MIDDLE)), 0, "not where it would stand unturned");
    let mut s = Session::new();
    run(&mut s, "family", rail(json!(1)));
    run(&mut s, "component", json!({"family": "Rail", "type": "On", "at": AT, "mirrored": true}));
    // Mirrored across its x axis: the middle goes to (600, 300) from it.
    assert!(ink_at(&s, P2(2600.0, 1300.0)) > 0, "where it stands, mirrored");
    assert_eq!(ink_at(&s, plan_at(SHOWN_MIDDLE)), 0, "not where it would stand unmirrored");
}

#[test]
fn a_visible_curve_shows_in_3d_and_picks_its_component() {
    let mut s = Session::new();
    let id = placed(&mut s, json!(1), "On");
    let img = in_3d(&s);
    assert!(drawn_near(&img, camera().project(placed_at(SHOWN_MIDDLE)), id), "the visible curve, picking its component");
    assert!(drawn_near(&img, camera().project(placed_at([100.0, -300.0, 500.0])), id), "all along it");
    assert!(!drawn_near(&img, camera().project(placed_at(HIDDEN_MIDDLE)), id), "not the other");
}

#[test]
fn a_visible_curve_shows_in_a_section_past_its_line() {
    let mut s = Session::new();
    let id = placed(&mut s, json!(1), "On");
    // Along y = 0, looking north: both curves are past its line.
    let sec = id_of(run(&mut s, "section", json!({"start": [0, 0], "end": [5000, 0]})));
    assert!(s.model.section(sec).unwrap().looking().1 > 0.5, "looking north");
    let view = render::section_fit(&s.model, sec, 1000, 800);
    let img = render::section_picture(&s.model, sec, view, &[]).unwrap();
    let (cam, _) = render::section_camera(&s.model, sec, view).unwrap();
    assert!(drawn_near(&img, cam.project(placed_at(SHOWN_MIDDLE)), id), "the visible curve, picking its component");
    assert!(!drawn_near(&img, cam.project(placed_at(HIDDEN_MIDDLE)), id), "not the other");
}

#[test]
fn visible_tied_to_a_yes_no_parameter_shows_the_curve_as_the_type_says() {
    let mut s = Session::new();
    let id = placed(&mut s, json!("Show"), "Off");
    assert_eq!(ink_at(&s, plan_at(SHOWN_MIDDLE)), 0, "a type with it off shows nothing in plan");
    assert!(!drawn_near(&in_3d(&s), camera().project(placed_at(SHOWN_MIDDLE)), id), "nor in 3D");
    run(&mut s, "modify", json!({"id": id, "type": "On"}));
    assert!(ink_at(&s, plan_at(SHOWN_MIDDLE)) > 0, "a type with it on shows it");
    assert!(drawn_near(&in_3d(&s), camera().project(placed_at(SHOWN_MIDDLE)), id), "in 3D too");
    // An instance's own value, Show made an instance parameter.
    let mut s = Session::new();
    let mut family = rail(json!("Show"));
    family["parameters"][0]["instance"] = json!(true);
    family["types"] = json!({"On": {}});
    run(&mut s, "family", family);
    let id = id_of(run(&mut s, "component", json!({"family": "Rail", "type": "On", "at": AT, "params": {"Show": false}})));
    assert_eq!(ink_at(&s, plan_at(SHOWN_MIDDLE)), 0, "off for this instance");
    run(&mut s, "modify", json!({"id": id, "params": {"Show": true}}));
    assert!(ink_at(&s, plan_at(SHOWN_MIDDLE)) > 0, "on for it");
}

#[test]
fn a_scene_brought_up_to_date_draws_a_curve_its_new_type_shows() {
    let mut s = Session::new();
    let id = placed(&mut s, json!("Show"), "Off");
    let before = s.model.clone();
    let scene = Scene::new(&before);
    run(&mut s, "modify", json!({"id": id, "type": "On"}));
    let look = Look::of_3d(&s.model);
    let updated = scene.update(&before, &s.model).render_in(&camera(), &[], &look);
    updated.same_as(&Scene::new(&s.model).render_in(&camera(), &[], &look)).unwrap();
    assert!(drawn_near(&updated, camera().project(placed_at(SHOWN_MIDDLE)), id), "drawn once its type shows it");
}

#[test]
fn an_old_familys_curves_have_no_visible_and_draw_nothing() {
    let mut s = Session::new();
    let id = placed(&mut s, Value::Null, "On");
    assert!(!s.model.families["Rail"].shows_lines(), "no curve of it shows");
    let c = component(&s, id);
    assert!(s.model.component_model_lines(&c, None, false).is_empty());
    assert!(s.model.component_model_line_parts(&c).is_empty());
    assert!(crate::view3d::strokes_of(&s.model, &|| false).is_some_and(|s| s.is_empty()), "no line in a 3D view or a section");
    assert_eq!(ink_at(&s, plan_at(SHOWN_MIDDLE)), 0, "none in plan");
    // As files have always written a curve's appearance: Visible null.
    let mut d: Definition = serde_json::from_value(rail(Value::Null)["adaptive"].clone()).unwrap();
    for n in &mut d.nodes {
        n.appearance = serde_json::from_value(json!({"void": false, "material": "", "visible": null})).unwrap();
    }
    assert!(!d.shows_curves());
    assert!(d.visible_curves(&BTreeMap::new(), &d.preview, Frame::default()).is_empty());
    // A Visible of 0, written out, shows none either.
    let d: Definition = serde_json::from_value(rail(json!(0))["adaptive"].clone()).unwrap();
    assert!(!d.shows_curves());
}

#[test]
fn a_curves_visible_is_saved_and_read_back() {
    let d: Definition = serde_json::from_value(rail(json!("Show"))["adaptive"].clone()).unwrap();
    assert_eq!(d.check(), Ok(()), "a curve may have Visible");
    let node = |d: &Definition, id: &str| d.nodes.iter().find(|n| n.id == id).cloned().unwrap();
    let back: Definition = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
    assert_eq!(back, d);
    assert_eq!(node(&back, "shown").appearance.visible, Some(Expr::Formula("Show".into())));
    assert_eq!(node(&back, "hidden").appearance.visible, None);
    // In a project's file, and a number as a number.
    let mut s = Session::new();
    placed(&mut s, json!("Show"), "On");
    let (model, left_out) = crate::model::Model::read(&s.model.to_json().unwrap()).unwrap();
    assert!(left_out.is_empty(), "{left_out:?}");
    let d = model.families["Rail"].adaptive.clone().unwrap();
    assert_eq!(node(&d, "shown").appearance.visible, Some(Expr::Formula("Show".into())));
    let d: Definition = serde_json::from_value(rail(json!(1))["adaptive"].clone()).unwrap();
    let back: Definition = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
    assert_eq!(node(&back, "shown").appearance.visible, Some(Expr::Number(1.0)));
}

/// Reference point `id` at `origin`, on the family's work plane.
fn point(id: &str, origin: [f64; 3]) -> Value {
    json!({"id": id, "operation": {"kind": "point", "host": {"type": "world", "frame": {"origin": origin}}}})
}

fn near(a: P3, b: P3) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9)
}

/// Element `id` doing `operation`, its Visible `visible`.
fn element(id: &str, operation: Operation, visible: Option<Expr>) -> Node {
    Node { id: id.into(), name: id.into(), operation, appearance: Appearance { visible, ..Appearance::default() } }
}

#[test]
fn a_visible_closed_curve_is_drawn_back_to_its_first_point_and_a_spline_through_its_points() {
    let d: Definition = serde_json::from_value(json!({"nodes": [
        point("a", [0.0, 0.0, 0.0]), point("b", [1000.0, 0.0, 0.0]), point("c", [1000.0, 1000.0, 0.0]), point("d", [0.0, 1000.0, 0.0]),
        {"id": "loop", "operation": {"kind": "polyline", "points": ["a", "b", "c", "d"], "closed": true}, "appearance": {"visible": 1}},
        {"id": "off", "operation": {"kind": "line", "a": "a", "b": "c"}, "appearance": {"visible": 0}},
        {"id": "wave", "operation": {"kind": "spline", "points": ["a", "c", "b"]}, "appearance": {"visible": 1}}
    ]}))
    .unwrap();
    assert!(d.shows_curves());
    let curves = d.visible_curves(&BTreeMap::new(), &d.preview, Frame::default());
    assert_eq!(curves.len(), 2, "the two shown, in the family's order, not the one whose Visible is 0: {curves:?}");
    assert_eq!(curves[0], vec![[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [1000.0, 1000.0, 0.0], [0.0, 1000.0, 0.0], [0.0, 0.0, 0.0]]);
    let wave = &curves[1];
    assert!(wave.len() > 3, "a spline drawn smooth: {wave:?}");
    for p in [[0.0, 0.0, 0.0], [1000.0, 1000.0, 0.0], [1000.0, 0.0, 0.0]] {
        assert!(wave.iter().any(|q| near(*q, p)), "through {p:?}");
    }
}

#[test]
fn a_visible_curve_drawn_from_a_form_is_where_the_whole_evaluation_puts_it() {
    let mut d = four_point_panel();
    let values = BTreeMap::new();
    let first = d.evaluate(&values, &d.preview);
    let Some(Evaluated::Form { mesh, .. }) = first.values.get("panel") else { panic!("{:?}", first.diagnostics) };
    let topology = mesh.topology();
    d.nodes.push(element(
        "corner",
        Operation::Point { host: Host::Vertex { form: "panel".into(), topology, vertex: 0 }, transform: Transform::default() },
        None,
    ));
    d.nodes.push(element("tie", Operation::Line { a: "corner".into(), b: "p3".into() }, Some(Expr::Number(1.0))));
    let whole = d.evaluate(&values, &d.preview);
    let Some(Evaluated::Curve { curve }) = whole.values.get("tie") else { panic!("{:?}", whole.diagnostics) };
    assert_eq!(d.visible_curves(&values, &d.preview, Frame::default()), vec![curve.samples()]);
}

/// The pixels that aren't paper within 2 px of `p` in 3D through `cam`, picking `id`.
fn drawn_in_3d(s: &Session, cam: &Camera, p: [f64; 3], id: Id) -> bool {
    drawn_near(&Scene::new(&s.model).render_in(cam, &[], &Look::of_3d(&s.model)), cam.project(p), id)
}

#[test]
fn a_visible_curve_of_a_component_placed_by_its_points_runs_between_the_points_clicked() {
    let mut s = Session::new();
    run(&mut s, "family", rail(json!(1)));
    // Clicked where the family's own points aren't: `shown` from the first to the second, along y = 1900.
    let frames = json!({"1": Frame::at([1600.0, 1900.0, 400.0]), "2": Frame::at([3400.0, 1900.0, 400.0]),
                        "3": Frame::at([1600.0, 300.0, 800.0]), "4": Frame::at([3400.0, 300.0, 800.0])});
    let placed = run(&mut s, "adaptive_place", json!({"family": "Rail", "type": "On", "placements": [{"adaptive": {"frames": frames}}]}));
    let id: Id = placed["ids"][0].as_u64().unwrap();
    assert!(ink_at(&s, P2(2500.0, 1900.0)) > 0, "between the points clicked");
    // Where the family's own points would put it, from the component's point (the first clicked).
    assert_eq!(ink_at(&s, P2(2200.0, 1600.0)), 0, "not where the family's own points are");
    assert_eq!(ink_at(&s, P2(2500.0, 300.0)), 0, "nor the curve not made visible");
    let d = render::draw(&s.model, 100000, plan_view());
    assert_eq!(d.pick(d.view.px(P2(3000.0, 1900.0)), 3.0), Some(id), "it picks its component");
    let cam = Camera { target: [2500.0, 1900.0, 400.0], ..camera() };
    assert!(drawn_in_3d(&s, &cam, [2500.0, 1900.0, 400.0], id), "in 3D too");
    assert!(!drawn_in_3d(&s, &cam, [2200.0, 1600.0, 500.0], id), "not where the family's own points are");
}

/// Adaptive family `Tick`: placement point 1, oriented to the project's axes (Revit's Global), and line `tick` made visible,
/// from it to a point 1 m along its X.
fn tick() -> Definition {
    let p1 = Host::Adaptive { number: 1, frame: Frame::at([0.0; 3]), orients: OrientsTo::Global };
    let along = Transform { offset: [1000.0, 0.0, 0.0].map(Expr::Number), ..Transform::default() };
    Definition {
        nodes: vec![
            element("p1", Operation::Point { host: p1, transform: Transform::default() }, None),
            element("q", Operation::Point { host: Host::Frame { point: "p1".into() }, transform: along }, None),
            element("tick", Operation::Line { a: "p1".into(), b: "q".into() }, Some(Expr::Number(1.0))),
        ],
        ..Definition::default()
    }
}

#[test]
fn a_visible_curve_from_a_point_oriented_to_the_project_runs_along_the_projects_axes_on_a_turned_component() {
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Tick", "types": {"A": {}}, "adaptive": tick()}));
    let placement = json!({"adaptive": {"frames": {"1": Frame::at([2000.0, 1000.0, 400.0])}}, "angle": 90});
    let placed = run(&mut s, "adaptive_place", json!({"family": "Tick", "placements": [placement]}));
    let id: Id = placed["ids"][0].as_u64().unwrap();
    // Its point takes the project's east whatever the component's turn: the line runs east from where it was clicked.
    assert!(ink_at(&s, P2(2500.0, 1000.0)) > 0, "east of its point, as the project's axes have it");
    assert_eq!(ink_at(&s, P2(2000.0, 1500.0)), 0, "not north, as the component's own axes, turned a quarter, would have it");
    let cam = Camera { target: [2500.0, 1000.0, 400.0], ..camera() };
    assert!(drawn_in_3d(&s, &cam, [2500.0, 1000.0, 400.0], id), "in 3D too");
}

#[test]
fn visible_curves_past_the_most_segments_a_component_draws_are_left_out() {
    // Two points, and splines through 256 references going back and forth between them: 255 segments each.
    let refs: Vec<&str> = (0..256).map(|k| if k % 2 == 0 { "a" } else { "b" }).collect();
    let fit = super::visible::MAX_SHOWN_SEGMENTS / 255;
    let mut nodes = vec![point("a", [0.0, 0.0, 0.0]), point("b", [1000.0, 0.0, 0.0])];
    for k in 0..fit + 4 {
        nodes.push(json!({"id": format!("s{k}"), "operation": {"kind": "spline", "points": refs}, "appearance": {"visible": 1}}));
    }
    let d: Definition = serde_json::from_value(json!({ "nodes": nodes })).unwrap();
    let curves = d.visible_curves(&BTreeMap::new(), &d.preview, Frame::default());
    assert!(curves.iter().all(|c| c.len() == 256), "each drawn whole");
    assert_eq!(curves.len(), fit, "those that fit, the rest left out");
    let segments: usize = curves.iter().map(|c| c.len() - 1).sum();
    assert!(segments <= super::visible::MAX_SHOWN_SEGMENTS, "{segments}");
}

#[test]
fn a_components_visible_curves_are_worked_out_once_for_its_shape_not_at_each_drawing() {
    let mut s = Session::new();
    let id = placed(&mut s, json!(1), "On");
    // A second copy of the same shape, far off the plan's window.
    run(&mut s, "component", json!({"family": "Rail", "type": "On", "at": [200000, 0]}));
    let draw = |s: &Session| {
        assert!(ink_at(s, plan_at(SHOWN_MIDDLE)) > 0, "in plan");
        assert!(drawn_near(&in_3d(s), camera().project(placed_at(SHOWN_MIDDLE)), id), "in 3D");
    };
    // As the app draws: each plan once, not held to the twin a test's is drawn beside (every element looked at, no index).
    crate::render::without_twins(|| {
        draw(&s);
        let once = super::visible::worked_out();
        draw(&s);
        draw(&s);
        assert_eq!(super::visible::worked_out(), once, "drawn again, nothing of either copy worked out again");
    });
}

/// A panel whose form stands in Level 1's plan's window, with a line made visible 100 m east of it, out of the window.
fn far_curve_panel() -> Session {
    let mut d = four_point_panel();
    let far =
        |x: f64| Operation::Point { host: Host::World { frame: Frame::at([x, 0.0, 500.0]), plane: None }, transform: Transform::default() };
    d.nodes.extend([
        element("east", far(100_000.0), None),
        element("farther", far(101_000.0), None),
        element("far", Operation::Line { a: "east".into(), b: "farther".into() }, Some(Expr::Number(1.0))),
    ]);
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Panel", "types": {"A": {}}, "adaptive": d}));
    run(&mut s, "component", json!({"family": "Panel", "type": "A", "at": AT}));
    s
}

#[test]
fn a_plan_works_out_no_visible_curve_to_draw_of_a_component_whose_curves_miss_its_window() {
    let s = far_curve_panel();
    // The plans' index, which works its curve out once to find where it reaches, made first.
    assert_eq!(crate::component_geometry::index_locals(&s.model), 1);
    crate::render::without_twins(|| {
        let before = super::visible::worked_out();
        assert!(ink_at(&s, plan_at([0.0, 450.0, 0.0])) > 0, "its form, drawn");
        assert_eq!(super::visible::worked_out(), before, "its curve, which the index has out of the window, not worked out to be drawn");
    });
}

#[test]
fn forms_are_built_from_their_curves_whatever_their_visible_says() {
    let d = four_point_panel();
    let values = BTreeMap::new();
    let before = d.evaluate(&values, &d.preview).pieces();
    assert!(!before.is_empty());
    for visible in [Expr::Number(0.0), Expr::Number(1.0), Expr::Formula("1 / 0".into())] {
        let mut shown = d.clone();
        for n in shown.nodes.iter_mut().filter(|n| n.is_curve()) {
            n.appearance.visible = Some(visible.clone());
        }
        let r = shown.evaluate(&values, &shown.preview);
        assert!(!r.failed(), "{visible:?}: {:?}", r.diagnostics);
        assert_eq!(r.pieces(), before, "{visible:?}");
    }
    // One whose Visible doesn't read isn't drawn, and nothing fails for it.
    let mut odd = d.clone();
    for n in odd.nodes.iter_mut().filter(|n| n.is_curve()) {
        n.appearance.visible = Some(Expr::Formula("Nothing".into()));
    }
    assert!(odd.visible_curves(&values, &odd.preview, Frame::default()).is_empty());
}

#[test]
fn the_plans_index_keeps_where_a_components_visible_curves_reach_not_their_segments() {
    // Each component placed by its own points is a shape of its own: their segments, held for each, would heap up.
    let mut s = Session::new();
    placed(&mut s, json!(1), "On");
    assert_eq!(crate::component_geometry::index_lines(&s.model), 0, "no segment of its curve held in the index");
    // Where they reach, it knows: a plan draws the curve there.
    assert!(ink_at(&s, plan_at(SHOWN_MIDDLE)) > 0);
}

#[test]
fn a_plan_places_no_segment_of_a_component_whose_visible_curves_miss_its_window() {
    let s = far_curve_panel();
    crate::render::without_twins(|| {
        let before = crate::component_geometry::lines_placed();
        assert!(ink_at(&s, plan_at([0.0, 450.0, 0.0])) > 0, "its form, drawn");
        assert_eq!(
            crate::component_geometry::lines_placed(),
            before,
            "its curve, which the index has out of the window, not placed to find that out at each drawing"
        );
    });
}

#[test]
fn a_visible_curve_drawn_from_a_form_is_worked_out_without_cutting_voids_or_building_the_forms_after_it() {
    let mut d = four_point_panel();
    let values = BTreeMap::new();
    let first = d.evaluate(&values, &d.preview);
    let Some(Evaluated::Form { mesh, .. }) = first.values.get("panel") else { panic!("{:?}", first.diagnostics) };
    let topology = mesh.topology();
    // A void that can't cut (a surface), the line from the panel's corner made visible, then a form after it.
    let mut hole = element("hole", Operation::Patch { chain: "outline".into() }, None);
    hole.appearance.void = true;
    d.nodes.push(hole);
    d.nodes.push(element(
        "corner",
        Operation::Point { host: Host::Vertex { form: "panel".into(), topology, vertex: 0 }, transform: Transform::default() },
        None,
    ));
    d.nodes.push(element("tie", Operation::Line { a: "corner".into(), b: "p3".into() }, Some(Expr::Number(1.0))));
    d.nodes.push(element("slab", Operation::Extrude { chain: "outline".into(), distance: Expr::Number(200.0), direction: None }, None));
    let whole = d.evaluate(&values, &d.preview);
    assert!(whole.values.contains_key("slab"), "{:?}", whole.diagnostics);
    assert!(whole.diagnostics.iter().any(|x| x.node == "hole" && x.code == "composition"), "{:?}", whole.diagnostics);
    let Some(Evaluated::Curve { curve }) = whole.values.get("tie") else { panic!("{:?}", whole.diagnostics) };
    let (shown, report) = d.shown_evaluation(&values, &d.preview, Frame::default()).expect("a curve shown");
    assert_eq!(shown, ["tie"]);
    assert!(report.values.contains_key("panel"), "the form it is drawn from");
    assert!(!report.values.contains_key("slab"), "no form after it");
    assert!(report.diagnostics.iter().all(|x| x.code != "composition"), "no form composed, no void cut: {:?}", report.diagnostics);
    assert_eq!(d.visible_curves(&values, &d.preview, Frame::default()), vec![curve.samples()], "where the whole evaluation puts it");
}

#[test]
fn a_scene_no_longer_wanted_stops_before_working_out_a_visible_curve() {
    let mut s = Session::new();
    placed(&mut s, json!(1), "On");
    let before = super::visible::worked_out();
    assert!(crate::view3d::strokes_of(&s.model, &|| true).is_none(), "given up");
    assert_eq!(super::visible::worked_out(), before, "nothing worked out for it");
    assert!(crate::view3d::strokes_of(&s.model, &|| false).is_some_and(|strokes| !strokes.is_empty()), "wanted: its curve");
}

#[test]
fn the_visible_curves_kept_for_a_shape_are_counted_at_the_room_they_hold() {
    // Two placement points, and nine splines through 256 references going back and forth between them: 2,295 segments.
    let refs: Vec<&str> = (0..256).map(|k| if k % 2 == 0 { "p1" } else { "p2" }).collect();
    let point = |n: u32, x: f64| {
        json!({"id": format!("p{n}"),
               "operation": {"kind": "point", "host": {"type": "adaptive", "number": n, "frame": {"origin": [x, 0.0, 500.0]}}}})
    };
    let mut nodes = vec![point(1, 0.0), point(2, 1000.0)];
    for k in 0..9 {
        nodes.push(json!({"id": format!("s{k}"), "operation": {"kind": "spline", "points": refs}, "appearance": {"visible": 1}}));
    }
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Zigzag", "types": {"A": {}}, "adaptive": {"nodes": nodes}}));
    let id = id_of(run(&mut s, "component", json!({"family": "Zigzag", "type": "A", "at": AT})));
    let c = component(&s, id);
    assert_eq!(s.model.component_model_lines(&c, None, false).len(), 9 * 255);
    let kept = crate::component_geometry::kept_curves(&s.model, &s.model.shape_key(&c)).expect("kept for its shape");
    let (_, bytes) = crate::component_geometry::kept_curves_held(&s.model);
    let room = kept.capacity() * std::mem::size_of::<[[f64; 3]; 2]>();
    assert!(bytes >= room, "{bytes} bytes counted for {room} held");
}

#[test]
fn past_the_most_bytes_of_visible_curves_a_generation_keeps_it_starts_again() {
    let mut s = Session::new();
    run(&mut s, "family", rail(json!(1)));
    // Six components, each placed by points spaced its own way (a component holds them from its first): six shapes, whose
    // curves are kept apart.
    let placements: Vec<Value> = (0..6)
        .map(|k| {
            let (x, y) = (1000.0 + 100.0 * f64::from(k), 1000.0 * f64::from(k));
            json!({"adaptive": {"frames": {"1": Frame::at([0.0, y, 400.0]), "2": Frame::at([x, y, 400.0]),
                                           "3": Frame::at([0.0, y + 500.0, 800.0]), "4": Frame::at([x, y + 500.0, 800.0])}}})
        })
        .collect();
    let made = run(&mut s, "adaptive_place", json!({"family": "Rail", "type": "On", "placements": placements}));
    let components: Vec<_> = made["ids"].as_array().unwrap().iter().map(|id| component(&s, id.as_u64().unwrap())).collect();
    assert_eq!(components.len(), 6);
    let lines = |c: &crate::model::Component| s.model.component_model_lines(c, None, false);
    let first = lines(&components[0]);
    assert_eq!(first.len(), 1);
    let (kept, one) = crate::component_geometry::kept_curves_held(&s.model);
    assert_eq!(kept, 1, "the first's alone kept so far");
    // Room for three or so.
    let budget = one * 7 / 2;
    crate::component_geometry::with_curve_budget(budget, || {
        for c in &components[1..] {
            lines(c);
            let (_, bytes) = crate::component_geometry::kept_curves_held(&s.model);
            assert!(bytes <= budget, "{bytes} bytes kept, past {budget}");
        }
        let (kept, _) = crate::component_geometry::kept_curves_held(&s.model);
        assert!((1..6).contains(&kept), "started again: {kept} kept");
        let before = super::visible::worked_out();
        assert_eq!(lines(&components[0]), first, "the first, let go, drawn as it was");
        assert_eq!(super::visible::worked_out(), before + 1, "worked out again");
    });
}

#[test]
fn an_element_made_a_curve_or_made_from_one_leaves_its_visible_behind() {
    let world = || Operation::Point { host: Host::World { frame: Frame::default(), plane: None }, transform: Transform::default() };
    let line = || Operation::Line { a: "p1".into(), b: "p2".into() };
    // A point shown in a project, made a line in Properties: the line doesn't show until its own Visible is ticked.
    let mut n = element("p5", world(), Some(Expr::Number(1.0)));
    n.set_operation(line());
    assert_eq!(n.appearance.visible, None, "a point's Visible isn't the line's");
    // A curve made another curve keeps its own.
    let mut n = element("edge", line(), Some(Expr::Formula("Show".into())));
    n.set_operation(Operation::Spline { points: vec!["p1".into(), "p2".into(), "p3".into()], closed: false });
    assert_eq!(n.appearance.visible, Some(Expr::Formula("Show".into())), "a curve made a spline keeps it");
    // Nor does a curve's go to the point or the form it becomes.
    n.set_operation(world());
    assert_eq!(n.appearance.visible, None, "a curve's Visible isn't the point's");
    let mut n = element("edge", line(), Some(Expr::Number(0.0)));
    n.set_operation(Operation::Extrude { chain: "outline".into(), distance: Expr::Number(100.0), direction: None });
    assert_eq!(n.appearance.visible, None, "nor the form's, which 0 would hide");
}
