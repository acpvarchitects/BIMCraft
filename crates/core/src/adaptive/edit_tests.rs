//! Modelling an adaptive family as in Revit's family editor, and moving an instance's adaptive point in the project.
use super::*;
use crate::engine::Session;
use crate::model::Element;
use serde_json::json;

/// A view straight down at 1 px a mm, as a test's camera: x right, y up the picture, nearer the higher.
fn plan(p: P3) -> Option<(f64, f64, f64)> {
    Some((p[0], -p[1], p[2]))
}

fn near(a: P3, b: P3) {
    assert!(frame::norm(view3d_sub(a, b)) < 1e-6, "{a:?} != {b:?}");
}

fn view3d_sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Four reference points drawn on the work plane, made adaptive in the order 3, 1, 2, 4 of drawing, a closed profile through
/// them, and a solid form from it.
fn drawn() -> (Definition, [String; 4], String, String) {
    let mut d = Definition::default();
    let p = [[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.], [0., 800., 0.]].map(|at| d.add_point(at));
    for k in [2, 0, 1, 3] {
        d.make_adaptive(&p[k]).unwrap();
    }
    let profile = d.add_chain(&p, true).unwrap();
    let form = d.create_form(std::slice::from_ref(&profile), 200., false).unwrap();
    d.check().unwrap();
    (d, p, profile, form)
}

#[test]
fn points_made_adaptive_are_numbered_in_that_order_and_a_closed_profile_makes_a_solid() {
    let (d, p, _, form) = drawn();
    let number = |id: &str| match &d.nodes.iter().find(|n| n.id == id).unwrap().operation {
        Operation::Point { host: Host::Adaptive { number, .. }, .. } => *number,
        _ => 0,
    };
    assert_eq!(p.clone().map(|id| number(&id)), [2, 3, 1, 4]);
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    assert!(!r.failed(), "{:?}", r.diagnostics);
    let Some(Evaluated::Form { mesh, .. }) = r.values.get(&form) else { panic!("the form evaluates") };
    assert!(mesh.closed);
    assert!((mesh.signed_volume() - 1000. * 800. * 200.).abs() < 1., "{}", mesh.signed_volume());
    // Making one adaptive again keeps its number; a hosted point can't be.
    let mut d = d;
    assert_eq!(d.make_adaptive(&p[0]).unwrap(), 2);
    let line = d.add_chain(&p[..2], false).unwrap();
    let hosted = d.add_hosted_point(&line, 0.25).unwrap();
    assert!(d.make_adaptive(&hosted).is_err());
    assert!(d.create_form(std::slice::from_ref(&line), 100., false).is_err(), "one open line makes no form");
    assert!(d.add_chain(&p[..2], true).is_err(), "a closed profile needs three points");
}

#[test]
fn two_profiles_loft_and_a_void_cuts() {
    let (mut d, _, profile, _) = drawn();
    let top = [[0., 0., 600.], [1000., 0., 900.], [1000., 800., 600.], [0., 800., 600.]].map(|at| d.add_point(at));
    let upper = d.add_chain(&top, true).unwrap();
    let loft = d.create_form(&[profile, upper], 0., false).unwrap();
    assert!(matches!(d.nodes.iter().find(|n| n.id == loft).unwrap().operation, Operation::Loft { .. }));
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    assert!(!r.failed(), "{:?}", r.diagnostics);
    let hole = [[400., 300., -50.], [600., 300., -50.], [600., 500., -50.], [400., 500., -50.]].map(|at| d.add_point(at));
    let ring = d.add_chain(&hole, true).unwrap();
    let void = d.create_form(&[ring], 2000., true).unwrap();
    assert!(d.nodes.iter().find(|n| n.id == void).unwrap().appearance.void);
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    assert!(!r.failed(), "{:?}", r.diagnostics);
}

#[test]
fn the_pointer_picks_a_point_before_a_line_before_a_form() {
    let (d, p, profile, form) = drawn();
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    assert_eq!(r.pick(&plan, (1003., -4.)), Some(Picked::Point(p[1].clone())));
    let Some(Picked::Curve(id, t)) = r.pick(&plan, (500., 3.)) else { panic!("the profile's first side is under the pointer") };
    assert_eq!(id, profile);
    assert!((t - 0.125).abs() < 1e-6, "a quarter of the way along the first of four sides: {t}");
    assert_eq!(r.pick(&plan, (500., -400.)), Some(Picked::Form(form)));
    assert_eq!(r.pick(&plan, (3000., 3000.)), None);
}

#[test]
fn points_move_where_they_are_dragged_whatever_hosts_them() {
    let (mut d, p, profile, _) = drawn();
    let hosted = d.add_hosted_point(&profile, 0.125).unwrap();
    let child = d.add_point([0.; 3]);
    if let Some(n) = d.nodes.iter_mut().find(|n| n.id == child) {
        n.operation = Operation::Point { host: Host::Frame { point: p[1].clone() }, transform: Transform::default() };
    }
    // An adaptive point, then one with a test frame of its own: that frame moves, the family's stays.
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    d.move_point(&p[0], &r, [0., 0., 300.]).unwrap();
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    near(r.origin(&p[0]).unwrap(), [0., 0., 300.]);
    d.preview.frames.insert(3, Frame::at([1000., 0., 0.]));
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    d.move_point(&p[1], &r, [1200., 0., 0.]).unwrap();
    assert_eq!(d.preview.frames[&3].origin, [1200., 0., 0.]);
    // Hosted on a point: its offset, in the host's axes.
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    d.move_point(&child, &r, [1200., 50., 0.]).unwrap();
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    near(r.origin(&child).unwrap(), [1200., 50., 0.]);
    // On a line: the nearest place along it.
    d.move_point(&hosted, &r, [100., 800., 40.]).unwrap();
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    let at = r.origin(&hosted).unwrap();
    assert!((at[1] - 800.).abs() < 5. && (at[0] - 100.).abs() < 15., "on the side from p3 to p4: {at:?}");
    assert!(d.move_point(&p[2], &r, [f64::NAN, 0., 0.]).is_err());
}

#[test]
fn deleting_a_point_deletes_what_depends_on_it_and_closes_up_the_numbers() {
    let (mut d, p, profile, form) = drawn();
    let spare = d.add_point([5000., 0., 0.]);
    let gone = d.remove(std::slice::from_ref(&p[2]));
    assert_eq!(gone.len(), 3, "{gone:?}");
    assert!(gone.contains(&profile) && gone.contains(&form));
    assert!(d.nodes.iter().any(|n| n.id == spare));
    let numbers: Vec<u32> = d
        .nodes
        .iter()
        .filter_map(|n| match &n.operation {
            Operation::Point { host: Host::Adaptive { number, .. }, .. } => Some(*number),
            _ => None,
        })
        .collect();
    assert_eq!(numbers, [1, 2, 3], "adaptive point 1 went: 2, 3 and 4 close up");
    d.check().unwrap();
    assert_eq!(d.next_number(), 4);
}

#[test]
fn an_instances_adaptive_point_moves_to_where_its_grip_is_dragged_in_one_undo_step() {
    let mut s = Session::new();
    let (d, ..) = drawn();
    s.execute("family", &json!({"name":"Drawn panel","types":{"A":{}},"adaptive":d})).unwrap();
    let id =
        s.execute("component", &json!({"family":"Drawn panel","at":[100,200],"angle":30,"offset":500})).unwrap()["id"].as_u64().unwrap();
    let points = |s: &Session| {
        let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!() };
        s.model.adaptive_points(c)
    };
    let before = points(&s);
    assert_eq!(before.len(), 4);
    s.execute("adaptive_move", &json!({"id": id, "number": 3, "to": [5000, 0, 700]})).unwrap();
    let after = points(&s);
    for ((n, a), (_, b)) in before.iter().zip(&after) {
        if *n == 3 {
            near(b.origin, [5000., 0., 700.]);
            near(b.z, a.z);
        } else {
            near(b.origin, a.origin);
        }
    }
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(points(&s), before);
    assert!(s.execute("adaptive_move", &json!({"id": id, "number": 9, "to": [0, 0, 0]})).is_err());
    assert!(s.execute("adaptive_move", &json!({"id": id, "number": 1, "to": [0, 0]})).is_err());
    assert!(s.execute("adaptive_move", &json!({"id": id, "number": 1, "to": [1e12, 0, 0]})).is_err());
}

#[test]
fn overlapping_lofts_change_front_to_back_order_where_their_faces_cross() {
    let mut d = Definition::default();
    let mut loft = |rise: f64, height: f64| {
        let profiles = [-5., 0.].map(|offset| {
            let points = [[0., 0.], [100., 0.], [100., 100.], [0., 100.]].map(|[x, y]| d.add_point([x, y, rise * x + height + offset]));
            d.add_chain(&points, true).unwrap()
        });
        Picked::Form(d.create_form(&profiles, 0., false).unwrap())
    };
    let slope = loft(3., 0.);
    let level = loft(0., 50.);
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    assert!(!r.failed(), "{:?}", r.diagnostics);
    assert_eq!(r.pick_all(&plan, (10., -50.)), [level.clone(), slope.clone()], "at x=10 the sloping face is 30 mm high");
    assert_eq!(r.pick_all(&plan, (30., -50.)), [slope, level], "at x=30 the sloping face is 90 mm high");
}

#[test]
fn edge_on_face_orders_by_its_front_edge_at_the_pointer() {
    let mut r = Evaluation::default();
    for (id, heights) in [("slope", [0., 300., 200.]), ("level", [50., 50., 40.])] {
        // In plan these vertical triangles project onto the same finite segment.
        let mesh = Mesh {
            vertices: vec![[0., 0., heights[0]], [100., 0., heights[1]], [100., 0., heights[2]]],
            faces: vec![[0, 1, 2]],
            closed: false,
        };
        r.order.push(id.into());
        r.values.insert(id.into(), Evaluated::Form { mesh, appearance: Appearance::default() });
    }
    assert_eq!(r.pick(&plan, (10., 0.)), Some(Picked::Form("level".into())));
    assert_eq!(r.pick(&plan, (30., 0.)), Some(Picked::Form("slope".into())));
    assert!(r.pick_all(&plan, (110., 0.)).is_empty());
}

#[test]
fn an_edge_on_face_is_hit_at_its_drawn_fractional_pixel() {
    let mut r = Evaluation::default();
    let mesh = Mesh { vertices: vec![[500.1, 10., 0.], [500.1, 110., 80.], [500.1, 110., 0.]], faces: vec![[0, 1, 2]], closed: false };
    r.order.push("face".into());
    r.values.insert("face".into(), Evaluated::Form { mesh, appearance: Appearance::default() });
    let x = f64::from(500.1_f32); // The point reported by egui on the projected vertical edge.
    assert_eq!(r.pick(&plan, (x, -60.)), Some(Picked::Form("face".into())));
    assert!(r.pick(&plan, (x, -110.25)).is_none(), "past the end of the edge");
    assert!(r.pick(&plan, (x + 0.25, -60.)).is_none(), "beside the edge");
}

#[test]
fn an_edge_on_form_face_does_not_extend_beyond_its_projected_segment() {
    let (d, _, _, form) = drawn();
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    assert!(r.pick_all(&plan, (500., 0.)).contains(&Picked::Form(form)), "the projected edge belongs to the form");
    let hits = r.pick_all(&plan, (3000., 0.));
    assert!(hits.is_empty(), "the form ends at x=1000, far from this collinear pixel: {hits:?}");
}

#[test]
fn the_pointer_is_over_points_then_lines_then_forms_each_nearest_first() {
    let (mut d, points, profile, form) = drawn();
    let beside = d.add_point([1000., 5., 0.]);
    let ends = [[900., 7., 0.], [1100., 7., 0.]].map(|p| d.add_point(p));
    let line = d.add_chain(&ends, false).unwrap();
    let high = [[200., 200., 1000.], [800., 200., 1000.], [800., 600., 1000.], [200., 600., 1000.]].map(|p| d.add_point(p));
    let ring = d.add_chain(&high, true).unwrap();
    let upper = d.create_form(&[ring], 100., false).unwrap();
    let r = d.evaluate(&BTreeMap::new(), &d.preview);
    let all = r.pick_all(&plan, (998., -3.));
    let ids: Vec<_> = all.iter().map(Picked::id).collect();
    assert_eq!(ids, [beside.as_str(), &points[1], &profile, &line, &form]);
    // Two sides of the same profile are within reach. The second side is closer, three mm along its 800 mm length.
    assert!(matches!(&all[2], Picked::Curve(_, t) if (t - 1.00375 / 4.).abs() < 1e-6));
    assert_eq!(r.pick(&plan, (998., -3.)), all.first().cloned());
    assert_eq!(r.pick_all(&plan, (500., -400.)), [Picked::Form(upper), Picked::Form(form)]);
    assert!(r.pick_all(&plan, (3000., 3000.)).is_empty());
}

#[test]
fn family_with_only_adaptive_changes_the_family_in_one_undo_step() {
    let mut s = Session::new();
    let (d, ..) = drawn();
    s.execute("family", &json!({"name":"Drawn panel","types":{"A":{}},"adaptive":d})).unwrap();
    let adaptive = |s: &Session| s.model.families["Drawn panel"].adaptive.clone();
    let (before, steps) = (adaptive(&s), s.undo_len());
    // The Family Editor sends no other key: with `adaptive` missing from the keys that make a change this was read as a read.
    s.execute("family", &json!({"name":"Drawn panel","adaptive":{"nodes":[]}})).unwrap();
    assert_eq!(adaptive(&s), Some(Definition::default()));
    assert_eq!(s.undo_len(), steps + 1);
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(adaptive(&s), before);
}

/// A node of a divided surface for a test placement's point hosts (the surface need not exist: the placement is only data here).
fn node(u: u32) -> divided::PointHost {
    divided::PointHost::Node { surface: crate::ids::Guid::from_u128(7), u, v: 0 }
}

#[test]
fn a_point_renumbered_or_unnumbered_takes_its_test_frame_and_its_node_with_it() {
    // Drawn 3, 1, 2, 4: p[2] is number 1, p[0] number 2, p[1] number 3, p[3] number 4.
    let (mut d, p, ..) = drawn();
    d.preview.frames = [(1, Frame::at([1000., 800., 500.])), (3, Frame::at([1000., 0., 300.]))].into();
    d.preview.hosts = [(1, node(1)), (3, node(3))].into();
    d.set_number(&p[2], 3).unwrap();
    assert_eq!((d.number(&p[2]), d.number(&p[1])), (Some(3), Some(1)));
    assert_eq!(d.preview.frames[&3].origin, [1000., 800., 500.], "the frame goes with p[2]");
    assert_eq!(d.preview.hosts, [(3, node(1)), (1, node(3))].into(), "and so does the node");
    // p[0], number 2, made a reference point: 3 and 4 close up, with their frames and nodes.
    d.set_point_type(&p[0], PointType::Reference).unwrap();
    assert_eq!(d.number(&p[2]), Some(2));
    assert_eq!(d.preview.frames[&2].origin, [1000., 800., 500.]);
    assert_eq!(d.preview.hosts, [(2, node(1)), (1, node(3))].into());
    // Renumbered back from the definition as it was before both edits, the placement comes out the same.
    let (was, ..) = drawn();
    let placement = Placement {
        frames: [(1, Frame::at([1000., 800., 500.])), (3, Frame::at([1000., 0., 300.]))].into(),
        hosts: [(1, node(1)), (3, node(3))].into(),
        ..Default::default()
    };
    assert_eq!(d.renumbered(&was, &placement), d.preview);
}

#[test]
fn a_point_moved_off_the_node_it_stands_on_lets_go_of_it() {
    let (mut d, p, ..) = drawn();
    d.preview.frames = [(1, Frame::at([1000., 800., 500.]))].into();
    d.preview.hosts = [(1, node(1))].into();
    let r = d.evaluate(&Default::default(), &d.preview);
    d.move_point(&p[2], &r, [1200., 800., 500.]).unwrap();
    assert_eq!(d.preview.frames[&1].origin, [1200., 800., 500.]);
    assert!(d.preview.hosts.is_empty(), "as `adaptive_move` has it in the project, so the node does not pull it back");
}

#[test]
fn a_point_and_a_shape_handle_held_in_the_test_placement_stand_where_they_did() {
    let (mut d, p, ..) = drawn();
    let handle = d.add_point([500., -400., 0.]);
    d.set_point_type(&handle, PointType::ShapeHandle).unwrap();
    // Point 1 raised: the instance's axes are not the family's, so a handle stands elsewhere than its family frame.
    d.preview.frames = [(1, Frame::at([1000., 800., 900.]))].into();
    let r = d.evaluate(&Default::default(), &d.preview);
    let identity = Frame::at([0., 0., 0.]);
    assert!(r.instance != identity, "the instance is turned: {:?}", r.instance);
    let (point, at) = (r.origin(&p[0]).unwrap(), r.origin(&handle).unwrap());
    d.hold_in_placement(&[p[0].clone(), handle.clone()], &r);
    assert!(d.preview.frames.contains_key(&2) && d.preview.handles.contains_key(&handle), "{:?}", d.preview);
    let held = d.evaluate(&Default::default(), &d.preview);
    near(held.origin(&p[0]).unwrap(), point);
    near(held.origin(&handle).unwrap(), at);
}

#[test]
fn a_copy_of_a_point_with_a_test_frame_starts_beside_the_point_as_it_is_seen() {
    let (mut d, p, ..) = drawn();
    d.preview.frames = [(1, Frame::at([1000., 800., 700.]))].into();
    let r = d.evaluate(&Default::default(), &d.preview);
    let made = d.copy_elements(std::slice::from_ref(&p[2]), [100., 0., 0.], &r).unwrap();
    let after = d.evaluate(&Default::default(), &d.preview);
    near(after.origin(&made[0]).unwrap(), [1100., 800., 700.]);
    near(after.origin(&p[2]).unwrap(), [1000., 800., 700.]);
}

#[test]
fn copies_on_a_turned_instance_start_beside_their_originals_as_seen_and_leave_its_axes_and_the_originals_alone() {
    let (mut d, p, ..) = drawn();
    let handle = d.add_point([500., -400., 0.]);
    d.set_point_type(&handle, PointType::ShapeHandle).unwrap();
    // Every point turned a quarter about z where the instance stands: its axes are not the family's.
    d.preview.frames = [
        (1, Frame::at([-800., 1000., 0.])),
        (2, Frame::at([0., 0., 0.])),
        (3, Frame::at([0., 1000., 0.])),
        (4, Frame::at([-800., 0., 0.])),
    ]
    .into();
    let r = d.evaluate(&Default::default(), &d.preview);
    assert!(norm3(sub3(r.instance.x, [0., 1., 0.])) < 1e-9, "turned a quarter: {:?}", r.instance);
    let (point, at) = (r.origin(&p[0]).unwrap(), r.origin(&handle).unwrap());
    let made = d.copy_elements(&[p[0].clone(), handle.clone()], [100., 0., 0.], &r).unwrap();
    let after = d.evaluate(&Default::default(), &d.preview);
    near(after.origin(&made[0]).unwrap(), [point[0] + 100., point[1], point[2]]);
    near(after.origin(&made[1]).unwrap(), [at[0] + 100., at[1], at[2]]);
    near(after.origin(&handle).unwrap(), at);
    assert!(!d.preview.handles.contains_key(&handle), "the original handle still follows the instance");
    near(after.instance.origin, r.instance.origin);
    near(after.instance.x, r.instance.x);
}

#[test]
fn a_shape_handle_moved_on_a_turned_instance_moves_as_far_as_it_is_told() {
    let (mut d, ..) = drawn();
    let handle = d.add_point([500., -400., 0.]);
    d.set_point_type(&handle, PointType::ShapeHandle).unwrap();
    d.preview.frames = [
        (1, Frame::at([-800., 1000., 0.])),
        (2, Frame::at([0., 0., 0.])),
        (3, Frame::at([0., 1000., 0.])),
        (4, Frame::at([-800., 0., 0.])),
    ]
    .into();
    let r = d.evaluate(&Default::default(), &d.preview);
    let at = r.origin(&handle).unwrap();
    d.move_elements(std::slice::from_ref(&handle), [100., 0., 0.], &r).unwrap();
    let after = d.evaluate(&Default::default(), &d.preview);
    near(after.origin(&handle).unwrap(), [at[0] + 100., at[1], at[2]]);
}

#[test]
fn a_copy_of_a_shape_handle_with_an_offset_stands_beside_it_offset_once() {
    let (mut d, ..) = drawn();
    let handle = d.add_point([500., -400., 0.]);
    d.set_point_type(&handle, PointType::ShapeHandle).unwrap();
    if let Some(Operation::Point { transform, .. }) = d.nodes.iter_mut().find(|n| n.id == handle).map(|n| &mut n.operation) {
        transform.offset[2] = crate::family::Expr::Number(250.);
    }
    let r = d.evaluate(&Default::default(), &d.preview);
    let at = r.origin(&handle).unwrap();
    assert!((at[2] - 250.).abs() < 1e-6, "offset: {at:?}");
    let made = d.copy_elements(std::slice::from_ref(&handle), [100., 0., 0.], &r).unwrap();
    let after = d.evaluate(&Default::default(), &d.preview);
    near(after.origin(&made[0]).unwrap(), [at[0] + 100., at[1], at[2]]);
}

#[test]
fn a_point_a_rotate_turns_about_keeps_the_node_it_stands_on() {
    let (mut d, p, ..) = drawn();
    d.preview.frames = [(1, Frame::at([1000., 800., 500.]))].into();
    d.preview.hosts = [(1, node(1))].into();
    let r = d.evaluate(&Default::default(), &d.preview);
    // Turned about the upright through it, from a centre below it: it stays, give or take the rounding of the turn.
    let point = r.origin(&p[2]).unwrap();
    let centre = [point[0], point[1], 0.];
    d.rotate_elements(&[p[2].clone(), p[0].clone()], centre, [0., 0., 1.], 30., &r).unwrap();
    assert_eq!(d.preview.hosts, [(1, node(1))].into(), "it did not move");
}

fn norm3(v: P3) -> f64 {
    frame::norm(v)
}

fn sub3(a: P3, b: P3) -> P3 {
    view3d_sub(a, b)
}
