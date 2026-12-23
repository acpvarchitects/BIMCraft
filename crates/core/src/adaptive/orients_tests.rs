//! Orients to, each choice on a point standing on a sloping host: what its axes are (a placement point is a local system of
//! axes, which what is built on it follows). Revit's six (host, host and loop system, instance, instance Z then host, global,
//! global Z then host) and three more: host Z with the instance's X, with the project's east, or with Y up the host's slope.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::divided::Grid;
use super::frame::norm;
use super::*;
use crate::bounds::{Bounds, BoundsCache};
use crate::engine::Session;
use crate::model::{Component, Element, Id};
use crate::view3d::{dot, sub};

fn near(a: P3, b: P3) {
    assert!(norm(sub(a, b)) < 1e-9, "{a:?} is not {b:?}");
}

fn unit(v: P3) -> P3 {
    let l = norm(v);
    v.map(|x| x / l)
}

/// A family of one placement point oriented as `orients`, where the family has it at its origin.
fn one_point(orients: OrientsTo) -> Definition {
    let host = Host::Adaptive { number: 1, frame: Frame::at([0.; 3]), orients };
    let nodes = vec![Node {
        id: "p1".into(),
        name: "p1".into(),
        operation: Operation::Point { host, transform: Transform::default() },
        appearance: Appearance::default(),
    }];
    Definition { nodes, ..Definition::default() }
}

/// Where point `p1` of a family of one point oriented as `orients` stands placed on `host`.
fn placed(orients: OrientsTo, host: Frame) -> Frame {
    let placement = Placement { frames: BTreeMap::from([(1, host)]), ..Placement::default() };
    let r = one_point(orients).evaluate(&BTreeMap::new(), &placement);
    assert!(!r.failed(), "{:?}", r.diagnostics);
    match r.values.get("p1") {
        Some(Evaluated::Point { frame }) => *frame,
        other => panic!("p1 is {other:?}"),
    }
}

/// A host leaning back toward the north-east, facing south-west and up: its Z out of it, its X level along it, its Y up its
/// slope.
fn sloping() -> Frame {
    let z = unit([-1., -1., 1.]);
    let x = unit([1., -1., 0.]);
    Frame::from_z([1000., 2000., 3000.], z, x).unwrap()
}

#[test]
fn each_choice_of_orients_to_gives_the_axes_it_says() {
    let host = sloping();
    let o = host.origin;
    let check = |f: Frame| {
        near(f.origin, o);
        assert!((norm(f.x) - 1.).abs() < 1e-9 && (norm(f.y) - 1.).abs() < 1e-9 && (norm(f.z) - 1.).abs() < 1e-9);
        assert!(dot(f.x, f.y).abs() < 1e-9 && dot(f.y, f.z).abs() < 1e-9 && dot(f.z, f.x).abs() < 1e-9);
        near(crate::view3d::cross(f.x, f.y), f.z);
        f
    };
    // Host: the host's axes as they are.
    let f = check(placed(OrientsTo::Host, host));
    near(f.x, host.x);
    near(f.z, host.z);
    // With one point the loop has no winding: as the host.
    let f = check(placed(OrientsTo::HostAndLoopSystem, host));
    near(f.z, host.z);
    // Instance: one point moved without turning, the family's axes.
    let f = check(placed(OrientsTo::Instance, host));
    near(f.x, [1., 0., 0.]);
    near(f.z, [0., 0., 1.]);
    // Global: the project's axes.
    let f = check(placed(OrientsTo::Global, host));
    near(f.x, [1., 0., 0.]);
    near(f.y, [0., 1., 0.]);
    // Global Z then host: straight up, X the host's laid level.
    let f = check(placed(OrientsTo::GlobalZThenHost, host));
    near(f.z, [0., 0., 1.]);
    near(f.x, unit([host.x[0], host.x[1], 0.]));
    // Instance Z then host: the instance's Z (up here), X from the host's.
    let f = check(placed(OrientsTo::InstanceZThenHost, host));
    near(f.z, [0., 0., 1.]);
    // Host Z then instance: square to the host, X the instance's laid on it.
    let f = check(placed(OrientsTo::HostZThenInstance, host));
    near(f.z, host.z);
    assert!(dot(f.x, [1., 0., 0.]) > 0.5 && dot(f.x, host.z).abs() < 1e-9, "{:?}", f.x);
    near(f.x, unit(sub([1., 0., 0.], host.z.map(|c| c * host.z[0]))));
    // Host Z then global: square to the host, X east laid on it.
    let f = check(placed(OrientsTo::HostZThenGlobal, host));
    near(f.z, host.z);
    near(f.x, unit(sub([1., 0., 0.], host.z.map(|c| c * host.z[0]))));
    // Host Z then up: square to the host, Y straight up laid on it, so X is level.
    let f = check(placed(OrientsTo::HostZThenUp, host));
    near(f.z, host.z);
    assert!(f.x[2].abs() < 1e-9, "X level: {:?}", f.x);
    assert!(f.y[2] > 0., "Y up the slope: {:?}", f.y);
    near(f.y, unit(sub([0., 0., 1.], host.z.map(|c| c * host.z[2]))));
    // On a level host, Y up has no slope to follow: the host's axes.
    let level = Frame::from_z([0.; 3], [0., 0., 1.], [0., 1., 0.]).unwrap();
    near(placed(OrientsTo::HostZThenUp, level).x, [0., 1., 0.]);
    // Square to east, X east has nothing to lay: north instead.
    let facing_east = Frame::from_z([0.; 3], [1., 0., 0.], [0., 1., 0.]).unwrap();
    near(placed(OrientsTo::HostZThenGlobal, facing_east).x, [0., 1., 0.]);
}

#[test]
fn a_file_names_each_choice_and_reads_it_back() {
    for (orients, name) in [
        (OrientsTo::Host, "host"),
        (OrientsTo::HostAndLoopSystem, "host_and_loop_system"),
        (OrientsTo::Instance, "instance"),
        (OrientsTo::InstanceZThenHost, "instance_z_then_host"),
        (OrientsTo::Global, "global"),
        (OrientsTo::GlobalZThenHost, "global_z_then_host"),
        (OrientsTo::HostZThenInstance, "host_z_then_instance"),
        (OrientsTo::HostZThenGlobal, "host_z_then_global"),
        (OrientsTo::HostZThenUp, "host_z_then_up"),
    ] {
        assert_eq!(serde_json::to_value(orients).unwrap(), json!(name));
        assert_eq!(serde_json::from_value::<OrientsTo>(json!(name)).unwrap(), orients);
    }
    assert!(serde_json::from_value::<OrientsTo>(json!("sideways")).is_err());
}

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

#[test]
fn on_a_twisted_towers_nodes_each_point_stands_as_its_choice_says() {
    // A four-point panel whose points orient each a way, on a face of the twisted tower, which leans and turns.
    let mut d = four_point_panel();
    for (n, orients) in
        [(1, OrientsTo::Host), (2, OrientsTo::HostZThenUp), (3, OrientsTo::GlobalZThenHost), (4, OrientsTo::HostZThenGlobal)]
    {
        for node in &mut d.nodes {
            if let Operation::Point { host: Host::Adaptive { number, orients: o, .. }, .. } = &mut node.operation
                && *number == n
            {
                *o = orients;
            }
        }
    }
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Panel", "types": {"A": {}}, "adaptive": d}));
    let mass = run(
        &mut s,
        "mass",
        json!({"boundary": [[0, 0], [4000, 0], [4000, 4000], [0, 4000]], "top": [[1268, -732], [4732, 1268], [2732, 4732], [-732, 2732]], "height": 12000}),
    )["id"]
        .as_u64()
        .unwrap();
    let surface: Id = run(&mut s, "divide_surface", json!({"mass": mass, "faces": [0], "u": {"number": 4}, "v": {"number": 8}}))["ids"][0]
        .as_u64()
        .unwrap();
    let hosts: serde_json::Map<String, Value> = (1..=4)
        .zip([(1, 3), (2, 3), (2, 4), (1, 4)])
        .map(|(n, (u, v))| (n.to_string(), json!({"on": "node", "surface": surface, "u": u, "v": v})))
        .collect();
    let panel: Id = run(&mut s, "adaptive_place", json!({"family": "Panel", "placements": [{"adaptive": {"hosts": hosts}}]}))["ids"][0]
        .as_u64()
        .unwrap();
    let Some(Element::DividedSurface(ds)) = s.model.elements.get(surface) else { panic!("a divided surface") };
    let g = Grid::of(&s.model, ds).unwrap();
    let Some(Element::Component(c)) = s.model.elements.get(panel) else { panic!("a component") };
    let r = s.model.component_adaptive_evaluation(c).unwrap();
    assert!(!r.failed(), "{:?}", r.diagnostics);
    let frame = |n: u32| match r.values.get(&format!("p{n}")) {
        Some(Evaluated::Point { frame }) => *frame,
        other => panic!("p{n} is {other:?}"),
    };
    let node = |u: u32, v: u32| g.node(u, v).unwrap();
    // Host: the node's own axes, square to the face, X along it.
    near(frame(1).z, node(1, 3).z);
    near(frame(1).x, node(1, 3).x);
    // Host Z then up: square to the face, X level.
    near(frame(2).z, node(2, 3).z);
    assert!(frame(2).x[2].abs() < 1e-9 && frame(2).y[2] > 0.);
    // Global Z then host: straight up, whatever the face does.
    near(frame(3).z, [0., 0., 1.]);
    // Host Z then global: square to the face, X east laid on it.
    near(frame(4).z, node(1, 4).z);
    assert!(frame(4).x[0] > 0.);
}

/// A family of three placement points oriented as `orients`, at the family's origin, 1 m east and 1 m north of it.
fn three_points(orients: OrientsTo) -> Definition {
    let nodes = (1..=3u32)
        .zip([[0., 0., 0.], [1000., 0., 0.], [0., 1000., 0.]])
        .map(|(number, at)| {
            let host = Host::Adaptive { number, frame: Frame::at(at), orients };
            let operation = Operation::Point { host, transform: Transform::default() };
            Node { id: format!("p{number}"), name: format!("p{number}"), operation, appearance: Appearance::default() }
        })
        .collect();
    Definition { nodes, ..Definition::default() }
}

/// `v` laid on the sloping host's plane, of unit length.
fn laid(v: P3) -> P3 {
    let z = sloping().z;
    unit(sub(v, z.map(|c| c * dot(v, z))))
}

#[test]
fn host_z_then_instance_turns_with_the_instance_where_host_z_then_global_keeps_east() {
    // The three points placed a quarter turn round Z, each on the sloping host: the instance is turned a quarter, its X north.
    let slope = sloping();
    let frames =
        (1..=3u32).zip([[0., 0., 0.], [0., 1000., 0.], [-1000., 0., 0.]]).map(|(n, at)| (n, Frame { origin: at, ..slope })).collect();
    let placement = Placement { frames, ..Placement::default() };
    let x_of = |orients: OrientsTo| {
        let r = three_points(orients).evaluate(&BTreeMap::new(), &placement);
        assert!(!r.failed(), "{:?}", r.diagnostics);
        match r.values.get("p1") {
            Some(Evaluated::Point { frame }) => frame.x,
            other => panic!("p1 is {other:?}"),
        }
    };
    near(x_of(OrientsTo::Instance), [0., 1., 0.]);
    near(x_of(OrientsTo::HostZThenInstance), laid([0., 1., 0.]));
    near(x_of(OrientsTo::Global), [1., 0., 0.]);
    near(x_of(OrientsTo::HostZThenGlobal), laid([1., 0., 0.]));
}

#[test]
fn a_turned_components_points_that_orient_to_the_project_keep_its_axes() {
    // Placed turned (its own axes a quarter and 37 degrees round), a component holds its points in its own axes: what orients
    // to the project still takes the project's east, not the component's.
    let mut s = Session::new();
    for (name, orients) in [("Global", OrientsTo::Global), ("East", OrientsTo::HostZThenGlobal), ("Turned", OrientsTo::HostZThenInstance)] {
        run(&mut s, "family", json!({"name": name, "types": {"A": {}}, "adaptive": three_points(orients)}));
    }
    let slope = sloping();
    let frames: serde_json::Map<String, Value> = (1..=3u32)
        .zip([[0., 0., 0.], [1000., 0., 0.], [0., 1000., 0.]])
        .map(|(n, at)| (n.to_string(), json!(Frame { origin: at, ..slope })))
        .collect();
    for angle in [90., 37.] {
        for (name, expected) in [("Global", [1., 0., 0.]), ("East", laid([1., 0., 0.])), ("Turned", laid([1., 0., 0.]))] {
            let placed =
                run(&mut s, "adaptive_place", json!({"family": name, "placements": [{"adaptive": {"frames": frames}, "angle": angle}]}));
            let id: Id = placed["ids"][0].as_u64().unwrap();
            let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!("{name}: a component") };
            let r = s.model.component_adaptive_evaluation(c).unwrap();
            assert!(!r.failed(), "{name}: {:?}", r.diagnostics);
            let Some(Evaluated::Point { frame }) = r.values.get("p1") else { panic!("{name}: p1") };
            let world = frame.from_local(s.model.component_axes(c).unwrap(), c.mirrored).unwrap();
            near(world.origin, [0., 0., 0.]);
            // The points stand unturned as the family has them, so the instance's X is east too: turning the component
            // turned none of them.
            near(world.x, expected);
        }
    }
}

/// A family of a placement point oriented as `orients`, at its origin, and a triangle on it (the point, 1 m along its X and 1 m
/// along its Y) extruded 500 up its Z: a form that stands as the point's axes do.
fn triangle_on(orients: OrientsTo) -> Definition {
    let node = |id: &str, operation: Operation| Node { id: id.into(), name: id.into(), operation, appearance: Appearance::default() };
    let on_p1 = |offset: [f64; 3]| Operation::Point {
        host: Host::Frame { point: "p1".into() },
        transform: Transform { offset: offset.map(Expr::Number), ..Transform::default() },
    };
    let p1 = Host::Adaptive { number: 1, frame: Frame::at([0.; 3]), orients };
    let nodes = vec![
        node("p1", Operation::Point { host: p1, transform: Transform::default() }),
        node("q", on_p1([1000., 0., 0.])),
        node("r", on_p1([0., 1000., 0.])),
        node("loop", Operation::Polyline { points: vec!["p1".into(), "q".into(), "r".into()], closed: true }),
        node("form", Operation::Extrude { chain: "loop".into(), distance: Expr::Number(500.), direction: Some([0., 0., 1.]) }),
    ];
    Definition { nodes, ..Definition::default() }
}

/// A copy of family `name` placed with its point at `at` in the project, turned `angle` and mirrored or not: its id.
fn place(s: &mut Session, name: &str, at: P3, angle: f64, mirrored: bool) -> Id {
    let placement = json!({"adaptive": {"frames": {"1": Frame::at(at)}}, "angle": angle, "mirrored": mirrored});
    run(s, "adaptive_place", json!({"family": name, "placements": [placement]}))["ids"][0].as_u64().unwrap()
}

fn component(s: &Session, id: Id) -> &Component {
    match s.model.elements.get(id) {
        Some(Element::Component(c)) => c,
        other => panic!("{id} is no component: {other:?}"),
    }
}

/// The corners of form `form` where component `c`'s evaluation has them, in the project.
fn evaluated_corners(s: &Session, c: &Component) -> Vec<P3> {
    let r = s.model.component_adaptive_evaluation(c).unwrap();
    assert!(!r.failed(), "{:?}", r.diagnostics);
    let Some(Evaluated::Form { mesh, .. }) = r.values.get("form") else { panic!("a form: {:?}", r.values.keys()) };
    // The evaluation is in the component's own axes, unmirrored.
    let axes = s.model.component_axes(c).unwrap();
    let flip = |p: P3| if c.mirrored { [p[0], -p[1], p[2]] } else { p };
    mesh.triangles().into_iter().flatten().map(|p| axes.point(flip(p))).collect()
}

/// The corners of component `c`'s pieces where they are drawn: what plans, sections and IFC draw (`Model::component_pieces`).
fn drawn_corners(s: &Session, c: &Component) -> Vec<P3> {
    s.model.component_pieces(c).into_iter().flat_map(|p| p.tris.into_iter().flatten()).collect()
}

/// The corners of what a 3D view of the whole model draws of element `id`.
fn scene_corners(s: &Session, id: Id) -> Vec<P3> {
    crate::view3d::solids(&s.model).iter().filter(|x| x.owner() == id).flat_map(|x| x.corners()).collect()
}

/// That each of `drawn` is a corner of `evaluated`, and each of `evaluated` one of `drawn`.
fn same_corners(what: &str, drawn: &[P3], evaluated: &[P3]) {
    assert!(!drawn.is_empty() && !evaluated.is_empty(), "{what}: drawn {drawn:?}, evaluated {evaluated:?}");
    let among = |p: &P3, of: &[P3]| of.iter().any(|q| norm(sub(*p, *q)) < 1e-6);
    for p in drawn {
        assert!(among(p, evaluated), "{what}: {p:?} is drawn where its evaluation has no corner: {evaluated:?}");
    }
    for p in evaluated {
        assert!(among(p, drawn), "{what}: its evaluation's corner {p:?} isn't drawn: {drawn:?}");
    }
}

#[test]
fn a_turned_components_form_on_the_projects_axes_is_drawn_where_its_evaluation_has_it() {
    // A triangle on a point that takes the project's axes, its copies turned a quarter and 37 degrees: what plans, sections
    // and IFC draw, the 3D view and the copy's box have the form where its evaluation does, 1 m east and 1 m north of the
    // point however the copy turns (and mirrored, where its evaluation has it then).
    let mut s = Session::new();
    for (name, orients) in [("Global", OrientsTo::Global), ("East", OrientsTo::HostZThenGlobal)] {
        run(&mut s, "family", json!({"name": name, "types": {"A": {}}, "adaptive": triangle_on(orients)}));
    }
    for name in ["Global", "East"] {
        for angle in [90., 37.] {
            for mirrored in [false, true] {
                let id = place(&mut s, name, [2000., 3000., 0.], angle, mirrored);
                let c = component(&s, id);
                let what = format!("{name} turned {angle}{}", if mirrored { ", mirrored" } else { "" });
                let evaluated = evaluated_corners(&s, c);
                if !mirrored {
                    for corner in [[2000., 3000., 0.], [3000., 3000., 0.], [2000., 4000., 0.], [3000., 3000., 500.]] {
                        assert!(evaluated.iter().any(|p| norm(sub(*p, corner)) < 1e-6), "{what}: no corner at {corner:?}");
                    }
                }
                same_corners(&what, &drawn_corners(&s, c), &evaluated);
                same_corners(&format!("{what}, in the 3D view"), &scene_corners(&s, id), &evaluated);
                let Bounds::Box([lo, hi]) = BoundsCache::default().get(&s.model, id) else { panic!("{what}: a box") };
                for p in &evaluated {
                    assert!((0..3).all(|k| (lo[k]..=hi[k]).contains(&p[k])), "{what}: {p:?} is outside its box {lo:?}..{hi:?}");
                }
            }
        }
    }
}

/// The components plan `level` draws, in a window from 2 m west to 8 m east of the origin.
fn drawn_in_plan(s: &Session, level: crate::ids::Guid) -> Vec<Id> {
    let view = crate::render::View { angle: 0.0, scale: 0.1, cx: 3000.0, cy: 500.0, width: 1000, height: 400 };
    let mut ids: Vec<Id> = crate::render::draw(&s.model, level, view).owners.into_iter().flatten().collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

#[test]
fn a_plan_finds_each_adaptive_copys_heights_by_its_own_shape() {
    // Copies of one family with no values of their own share their heights in a plan (`Components::heights_of`), but an
    // adaptive copy is shaped by its points: one lying flat at 1.4 m stands over the plan's cut plane at 1.2 m, one tilted
    // there reaches under it. The plan draws the tilted one cut and leaves the flat one out, whichever it comes to first.
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Host", "types": {"A": {}}, "adaptive": triangle_on(OrientsTo::Host)}));
    let on = |s: &mut Session, frame: Frame| -> Id {
        let placement = json!({"adaptive": {"frames": {"1": frame}}});
        run(s, "adaptive_place", json!({"family": "Host", "placements": [placement]}))["ids"][0].as_u64().unwrap()
    };
    let flat = Frame::at([0., 0., 1400.]);
    // Its X dipping 60 degrees: its corner 1 m along it stands 866 under the point.
    let tilted =
        Frame::from_z([5000., 0., 1400.], [60f64.to_radians().sin(), 0., 60f64.to_radians().cos()], [0.5, 0., -(0.75f64.sqrt())]).unwrap();
    for order in [[flat, tilted], [tilted, flat]] {
        let mut s = s.clone();
        let ids: Vec<Id> = order.iter().map(|f| on(&mut s, *f)).collect();
        let (flat_id, tilted_id) = if order[0].origin == flat.origin { (ids[0], ids[1]) } else { (ids[1], ids[0]) };
        let bottom = |id: Id| drawn_corners(&s, component(&s, id)).iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        assert!((bottom(flat_id) - 1400.).abs() < 1e-6 && (bottom(tilted_id) - (1400. - 866.0254)).abs() < 1e-3);
        let drawn = drawn_in_plan(&s, component(&s, flat_id).level);
        assert!(drawn.contains(&tilted_id), "the tilted copy reaches under the cut plane: {drawn:?}");
        assert!(!drawn.contains(&flat_id), "the flat copy stands over it: {drawn:?}");
    }
}

#[test]
fn a_plan_finds_the_heights_of_each_copy_on_its_familys_test_placement_by_its_own_shape() {
    // Copies placed with no frames of their own (`component`) stand on the family's test placement, yet copies turned apart
    // stand apart where a point takes the project's X: Host (z) then Global (xy) lays the project's east on the point's slope,
    // which leans back to the south. Turned 0, the triangle's corner along X stays level and the one along Y rises, so it
    // stands over the plan's cut plane at 1.2 m; turned a quarter, the project's east is the copy's south, down the slope, so
    // the corner along X dips under the cut plane. The plan draws the second cut and leaves the first out, whichever it
    // comes to first, though both are of one family and type with no values of their own.
    let mut d = triangle_on(OrientsTo::HostZThenGlobal);
    let slope = Frame::from_z([0., 0., 1400.], [0., -(0.75f64.sqrt()), 0.5], [1., 0., 0.]).unwrap();
    for node in &mut d.nodes {
        if let Operation::Point { host: Host::Adaptive { frame, .. }, .. } = &mut node.operation {
            *frame = slope;
        }
    }
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Slope", "types": {"A": {}}, "adaptive": d}));
    let copy = |s: &mut Session, x: f64, angle: f64| -> Id {
        run(s, "component", json!({"family": "Slope", "at": [x, 0], "angle": angle}))["id"].as_u64().unwrap()
    };
    for first_flat in [true, false] {
        let mut s = s.clone();
        let (flat, dipping) = if first_flat {
            let flat = copy(&mut s, 0., 0.);
            (flat, copy(&mut s, 5000., 90.))
        } else {
            let dipping = copy(&mut s, 5000., 90.);
            (copy(&mut s, 0., 0.), dipping)
        };
        assert!(component(&s, flat).adaptive.is_none() && component(&s, dipping).adaptive.is_none(), "on the test placement");
        let bottom = |id: Id| drawn_corners(&s, component(&s, id)).iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        let top = |id: Id| drawn_corners(&s, component(&s, id)).iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
        assert!((bottom(flat) - 1400.).abs() < 1e-6 && (top(flat) - 2766.0254).abs() < 1e-3, "{} to {}", bottom(flat), top(flat));
        assert!((bottom(dipping) - 533.9746).abs() < 1e-3 && (top(dipping) - 1900.).abs() < 1e-6);
        let drawn = drawn_in_plan(&s, component(&s, flat).level);
        assert!(drawn.contains(&dipping), "the copy turned a quarter reaches under the cut plane: {drawn:?}");
        assert!(!drawn.contains(&flat), "the copy turned 0 stands over it: {drawn:?}");
    }
}

#[test]
fn a_mirrored_copys_point_on_the_projects_axes_draws_its_x_east_and_its_y_south() {
    // On a mirrored instance every point's frame is drawn mirrored: its X and Z as Orients to gives them, its Y the other way.
    // A point on the project's axes takes the project's X and Z, its Y to the south: the triangle's corner 1 m along the point's
    // X stands 1 m east of it, the one 1 m along its Y 1 m south, as drawn and as `adaptive_evaluate` reports, the copy turned
    // 37 degrees or not at all.
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Global", "types": {"A": {}}, "adaptive": triangle_on(OrientsTo::Global)}));
    let at = [2000., 3000., 0.];
    for angle in [37., 0.] {
        let what = format!("mirrored, turned {angle}");
        let id = place(&mut s, "Global", at, angle, true);
        let report = run(&mut s, "adaptive_evaluate", json!({"id": id}));
        let c = component(&s, id);
        assert!(c.mirrored, "{what}");
        // The report is in the copy's own axes, unmirrored: drawn, its y turns about its x and its axes turn into the project's.
        let axes = s.model.component_axes(c).unwrap();
        let flip = |p: P3| [p[0], -p[1], p[2]];
        let reported = |node: &str| -> Frame {
            let value = &report["evaluation"]["values"][node];
            serde_json::from_value(value["frame"].clone()).unwrap_or_else(|e| panic!("{what}: {node}'s frame: {e}: {value}"))
        };
        let p1 = reported("p1");
        near(axes.point(flip(p1.origin)), at);
        near(axes.vector(flip(p1.x)), [1., 0., 0.]);
        near(axes.vector(flip(p1.y)), [0., -1., 0.]);
        near(axes.vector(flip(p1.z)), [0., 0., 1.]);
        near(axes.point(flip(reported("q").origin)), [3000., 3000., 0.]);
        near(axes.point(flip(reported("r").origin)), [2000., 2000., 0.]);
        // Drawn, the form has its corners there, and up 500 over them; where its evaluation has them.
        let drawn = drawn_corners(&s, c);
        for corner in [[2000., 3000., 0.], [3000., 3000., 0.], [2000., 2000., 0.], [3000., 3000., 500.], [2000., 2000., 500.]] {
            assert!(drawn.iter().any(|p| norm(sub(*p, corner)) < 1e-6), "{what}: no corner drawn at {corner:?}: {drawn:?}");
        }
        same_corners(&what, &drawn, &evaluated_corners(&s, c));
    }
}

#[test]
fn a_linked_copy_on_its_projects_axes_is_drawn_as_its_own_file_draws_it_turned_with_the_link() {
    // A copy of a family whose point takes the project's axes, turned 37 degrees in its own project, and that project linked
    // turned a quarter. The copy keeps the axes of the project it was placed in, turned with the link
    // (`Component::project_turn`): drawn through the link, it is the image of what its own file draws, turned a quarter about
    // the link's origin, in plans and sections, in its evaluation and in the 3D view; not built again on this project's east.
    let mut theirs = Session::new();
    run(&mut theirs, "family", json!({"name": "Global", "types": {"A": {}}, "adaptive": triangle_on(OrientsTo::Global)}));
    let id = place(&mut theirs, "Global", [2000., 1000., 0.], 37., false);
    let own = drawn_corners(&theirs, component(&theirs, id));
    assert!(own.iter().any(|p| norm(sub(*p, [3000., 1000., 0.])) < 1e-6), "east of the point in its own file: {own:?}");
    let path = std::env::temp_dir().join(format!("bimcraft-orients-link-{}.bimcraft", std::process::id()));
    let path = path.to_string_lossy().into_owned();
    run(&mut theirs, "save", json!({"path": path}));
    let mut s = Session::new();
    let linked = run(&mut s, "link", json!({"path": path, "angle": 90}));
    let _ = std::fs::remove_file(&path);
    assert!(linked.get("id").is_some(), "{linked}");
    let seen = crate::link::seen(&s.model);
    let (copy, c) = seen
        .elements
        .iter()
        .find_map(|(id, e)| match e {
            Element::Component(c) if crate::link::is_linked(*id) => Some((*id, c)),
            _ => None,
        })
        .expect("the linked copy");
    assert_eq!(c.project_turn, 90., "the link's turn");
    assert_eq!(component(&theirs, id).project_turn, 0., "its own project's copy");
    // A quarter turn about the link's origin: (x, y) to (-y, x).
    let image: Vec<P3> = own.iter().map(|p| [-p[1], p[0], p[2]]).collect();
    let drawn: Vec<P3> = seen.component_pieces(c).into_iter().flat_map(|p| p.tris.into_iter().flatten()).collect();
    same_corners("linked, as plans draw it", &drawn, &image);
    let r = seen.component_adaptive_evaluation(c).unwrap();
    let Some(Evaluated::Form { mesh, .. }) = r.values.get("form") else { panic!("a form: {:?}", r.values.keys()) };
    let axes = seen.component_axes(c).unwrap();
    let evaluated: Vec<P3> = mesh.triangles().into_iter().flatten().map(|p| axes.point(p)).collect();
    same_corners("linked, as evaluated", &evaluated, &image);
    let scene: Vec<P3> = crate::view3d::solids(&seen).iter().filter(|x| x.owner() == copy).flat_map(|x| x.corners()).collect();
    same_corners("linked, in the 3D view", &scene, &image);
}

#[test]
fn copies_turned_apart_are_built_each_on_its_own_turn_where_a_point_takes_the_projects_axes() {
    // Two copies alike but for where they stand share one shape. One of them turned (`rotate`), a form on a point that takes
    // the project's X and Y stands otherwise in its own axes, so each copy is built on its own turn: as drawn, in one 3D scene
    // and in what a drawing keeps for the next. A form whose points take nothing of them turns as a whole: its copies still
    // share one shape.
    let mut s = Session::new();
    for (name, orients) in [("Global", OrientsTo::Global), ("Instance", OrientsTo::Instance), ("Up", OrientsTo::GlobalZThenHost)] {
        run(&mut s, "family", json!({"name": name, "types": {"A": {}}, "adaptive": triangle_on(orients)}));
    }
    for (name, apart) in [("Global", true), ("Instance", false), ("Up", false)] {
        let a = place(&mut s, name, [0., 0., 0.], 0., false);
        let b = place(&mut s, name, [5000., 0., 0.], 0., false);
        assert_eq!(s.model.shape_key(component(&s, a)), s.model.shape_key(component(&s, b)), "{name}: one shape");
        // Drawn before it turns, its shape is kept for the next drawing.
        assert!(!crate::component_geometry::Components::kept(&s.model).pieces(component(&s, b)).is_empty(), "{name}: built");
        run(&mut s, "rotate", json!({"ids": [b], "about": [5000, 0], "angle": 37}));
        let (ca, cb) = (component(&s, a), component(&s, b));
        assert_eq!(s.model.shape_key(ca) != s.model.shape_key(cb), apart, "{name}: a shape of its own once turned");
        for (id, c) in [(a, ca), (b, cb)] {
            let what = format!("{name} {id}");
            let evaluated = evaluated_corners(&s, c);
            same_corners(&what, &drawn_corners(&s, c), &evaluated);
            same_corners(&format!("{what}, in the 3D view"), &scene_corners(&s, id), &evaluated);
            let kept = crate::component_geometry::Components::kept(&s.model).pieces(c);
            let kept: Vec<P3> = kept.into_iter().flat_map(|p| p.tris.into_iter().flatten()).collect();
            same_corners(&format!("{what}, kept from the drawing before"), &kept, &evaluated);
        }
    }
}

#[test]
fn only_the_choices_that_take_the_projects_x_and_y_stand_otherwise_in_a_turned_component() {
    // A point on the sloping host, evaluated with the project's axes as an unturned component has them and as one turned 37
    // degrees has them: those that stand otherwise are just those whose families keep a shape for each angle.
    let turned = Frame::default().transformed([0.; 3], [0., 0., -37.]).unwrap();
    let placement = Placement { frames: BTreeMap::from([(1, sloping())]), ..Placement::default() };
    for orients in [
        OrientsTo::Host,
        OrientsTo::HostAndLoopSystem,
        OrientsTo::Instance,
        OrientsTo::InstanceZThenHost,
        OrientsTo::Global,
        OrientsTo::GlobalZThenHost,
        OrientsTo::HostZThenInstance,
        OrientsTo::HostZThenGlobal,
        OrientsTo::HostZThenUp,
    ] {
        // A placement point, and a shape handle where the family has it on the host.
        let mut handle = one_point(orients);
        let host = Host::Handle { frame: sloping(), orients, constrained: Constrained::default() };
        handle.nodes[0].operation = Operation::Point { host, transform: Transform::default() };
        for d in [one_point(orients), handle] {
            let p1 = |project: Frame| match d.evaluate_in(&BTreeMap::new(), &placement, project).values.get("p1") {
                Some(Evaluated::Point { frame }) => *frame,
                other => panic!("{orients:?}: p1 is {other:?}"),
            };
            let (still, turning) = (p1(Frame::default()), p1(turned));
            let moved = [(still.x, turning.x), (still.y, turning.y), (still.z, turning.z)].iter().any(|(a, b)| norm(sub(*a, *b)) > 1e-9);
            assert_eq!(moved, d.reads_global_xy(), "{orients:?}");
        }
    }
}
