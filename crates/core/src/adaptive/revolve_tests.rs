//! Revolves: a profile, a chain of curves, turned about a straight line of the family, as Revit's Revolve. Closed, or open with
//! both ends on the axis and turned all the way round, a solid; turned part of the way, capped at both ends; an open one
//! otherwise, a surface.
use super::*;
use crate::family::Val;
use serde_json::{Value, json};
use std::f64::consts::PI;

fn evaluated(d: &Definition) -> Evaluation {
    d.evaluate(&BTreeMap::new(), &d.preview)
}

fn mesh_of(d: &Definition, id: &str) -> Mesh {
    let r = evaluated(d);
    assert!(!r.failed(), "{:?}", r.diagnostics);
    match r.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) => mesh.clone(),
        other => panic!("`{id}` is no form: {other:?}"),
    }
}

/// `a` is within `share` of `b`.
fn near(a: f64, b: f64, share: f64) {
    assert!((a - b).abs() <= share * b.abs(), "{a} is not within {share} of {b}");
}

/// Points at `at` and the lines from each to the next (round to the first when `closed`): the points' ids, the lines' ids.
fn lines_through(d: &mut Definition, at: &[P3], closed: bool) -> (Vec<String>, Vec<String>) {
    let points: Vec<String> = at.iter().map(|p| d.add_point(*p)).collect();
    let count = if closed { points.len() } else { points.len() - 1 };
    let lines = (0..count).map(|i| d.add_chain(&[points[i].clone(), points[(i + 1) % points.len()].clone()], false).unwrap()).collect();
    (points, lines)
}

/// A line from `a` to `b`.
fn line(d: &mut Definition, a: P3, b: P3) -> String {
    let (pa, pb) = (d.add_point(a), d.add_point(b));
    d.add_chain(&[pa, pb], false).unwrap()
}

/// The vertical axis through the origin, 1000 long.
fn z_axis(d: &mut Definition) -> String {
    line(d, [0., 0., 0.], [0., 0., 1000.])
}

/// A rectangle of four lines in the plane y = 0, from 900 to 1100 out from the z axis and 0 to 300 up: 200 by 300 about a
/// middle 1000 from it.
const RING: [P3; 4] = [[900., 0., 0.], [1100., 0., 0.], [1100., 0., 300.], [900., 0., 300.]];

fn set_angles(d: &mut Definition, id: &str, start: Expr, end: Expr) {
    let Some(Node { operation: Operation::Revolve { start: s, end: e, .. }, .. }) = d.nodes.iter_mut().find(|n| n.id == id) else {
        panic!("`{id}` is a revolve")
    };
    (*s, *e) = (start, end);
}

fn count_at(m: &Mesh, at: P3) -> usize {
    m.vertices.iter().filter(|p| norm(sub(**p, at)) < 1e-9).count()
}

fn has(m: &Mesh, at: P3) -> bool {
    m.vertices.iter().any(|p| norm(sub(*p, at)) < 1e-6)
}

#[test]
fn a_rectangle_of_four_lines_beside_a_vertical_axis_revolves_to_a_ring() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let (_, rectangle) = lines_through(&mut d, &RING, true);
    let id = d.add_revolve(&rectangle, &axis, false).unwrap();
    assert_eq!(d.nodes.last().map(|n| n.name.as_str()), Some("Revolve"));
    let m = mesh_of(&d, &id);
    assert!(m.closed);
    // Pappus: the area times the way its middle goes round.
    near(m.signed_volume(), 2. * PI * 1000. * 200. * 300., 0.01);
    for p in &m.vertices {
        let r = p[0].hypot(p[1]);
        assert!(r > 890. && r < 1100. + 1e-6 && p[2] > -1e-6 && p[2] < 300. + 1e-6, "{p:?}");
    }
    // Its first ring is the profile as drawn, and at least eight steps a quarter turn go round.
    for (p, q) in m.vertices.iter().zip(RING) {
        assert!(norm(sub(*p, q)) < 1e-9, "{p:?} is not {q:?}");
    }
    let outer = m.vertices.iter().filter(|p| (p[0].hypot(p[1]) - 1100.).abs() < 1e-6 && p[2].abs() < 1e-6).count();
    assert!(outer >= 32, "{outer} steps round");
    // The same about the axis drawn downward, turning the other way: the same solid.
    let mut down = Definition::default();
    let axis = line(&mut down, [0., 0., 1000.], [0., 0., 0.]);
    let (_, rectangle) = lines_through(&mut down, &RING, true);
    let id = down.add_revolve(&rectangle, &axis, false).unwrap();
    near(mesh_of(&down, &id).signed_volume(), 2. * PI * 1000. * 200. * 300., 0.01);
}

#[test]
fn a_half_section_touching_the_axis_closes_as_a_solid() {
    // An open polyline out from the axis, up and back in: a cylinder 300 round and 500 high.
    let section = [[0., 0., 0.], [300., 0., 0.], [300., 0., 500.], [0., 0., 500.]];
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let points: Vec<String> = section.iter().map(|p| d.add_point(*p)).collect();
    let half = d.add_chain(&points, false).unwrap();
    let id = d.add_revolve(std::slice::from_ref(&half), &axis, false).unwrap();
    let m = mesh_of(&d, &id);
    assert!(m.closed);
    near(m.signed_volume(), PI * 300. * 300. * 500., 0.01);
    // Each end on the axis is one vertex the triangles fan round.
    assert_eq!(count_at(&m, [0., 0., 0.]), 1);
    assert_eq!(count_at(&m, [0., 0., 500.]), 1);
    // As a void too: it is closed.
    let mut void = d.clone();
    void.add_revolve(std::slice::from_ref(&half), &axis, true).unwrap();

    // Four lines with one side along the axis: the same solid.
    let mut closed = Definition::default();
    let axis = z_axis(&mut closed);
    let (_, lines) = lines_through(&mut closed, &section, true);
    let id = closed.add_revolve(&lines, &axis, false).unwrap();
    let c = mesh_of(&closed, &id);
    assert!(c.closed);
    near(c.signed_volume(), PI * 300. * 300. * 500., 0.01);
    assert_eq!(count_at(&c, [0., 0., 0.]), 1);

    // A vase: a line out from the axis and a spline up from its end, open at the top: a surface, its bottom fanned round one
    // vertex on the axis.
    let mut vase = Definition::default();
    let axis = z_axis(&mut vase);
    let foot = line(&mut vase, [0., 0., 0.], [200., 0., 0.]);
    let body: Vec<String> = [[200., 0., 0.], [120., 0., 300.], [250., 0., 600.]].iter().map(|p| vase.add_point(*p)).collect();
    let body = vase.add_spline(&body, false).unwrap();
    let id = vase.add_revolve(&[foot, body], &axis, false).unwrap();
    let v = mesh_of(&vase, &id);
    assert!(!v.closed);
    assert_eq!(count_at(&v, [0., 0., 0.]), 1);
    assert!(v.vertices.iter().all(|p| p[0].hypot(p[1]) < 260.));
}

#[test]
fn a_quarter_turn_is_a_solid_capped_at_both_ends() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let (_, rectangle) = lines_through(&mut d, &RING, true);
    let id = d.add_revolve(&rectangle, &axis, false).unwrap();
    set_angles(&mut d, &id, Expr::Number(0.), Expr::Number(90.));
    let m = mesh_of(&d, &id);
    assert!(m.closed);
    near(m.signed_volume(), 0.25 * 2. * PI * 1000. * 200. * 300., 0.01);
    // It starts where the profile is drawn and ends a right-handed quarter turn about the axis on, from x to y.
    for [x, _, z] in RING {
        assert!(has(&m, [x, 0., z]) && has(&m, [0., x, z]), "{x} {z}");
    }
    assert!(m.vertices.iter().all(|p| p[0] > -1e-6 && p[1] > -1e-6));
    let steps = m.vertices.iter().filter(|p| (p[0].hypot(p[1]) - 1100.).abs() < 1e-6 && p[2].abs() < 1e-6).count() - 1;
    assert!(steps >= 8, "{steps} steps");
    // The other way round, and from a quarter on to a half.
    set_angles(&mut d, &id, Expr::Number(0.), Expr::Number(-90.));
    let m = mesh_of(&d, &id);
    near(m.signed_volume(), 0.25 * 2. * PI * 1000. * 200. * 300., 0.01);
    assert!(m.vertices.iter().all(|p| p[0] > -1e-6 && p[1] < 1e-6));
    set_angles(&mut d, &id, Expr::Number(90.), Expr::Number(180.));
    let m = mesh_of(&d, &id);
    assert!(m.vertices.iter().all(|p| p[0] < 1e-6 && p[1] > -1e-6));
    assert!(has(&m, [-1100., 0., 300.]));
    // Its angles are formulas a family parameter can drive.
    set_angles(&mut d, &id, Expr::Number(0.), Expr::Formula("Angle".into()));
    assert!(d.exprs().iter().any(|(n, e)| *n == id && **e == Expr::Formula("Angle".into())));
    let r = d.evaluate(&BTreeMap::from([("Angle".to_string(), Val::Number(180.))]), &d.preview);
    let Some(Evaluated::Form { mesh, .. }) = r.values.get(&id) else { panic!("{:?}", r.diagnostics) };
    near(mesh.signed_volume(), 0.5 * 2. * PI * 1000. * 200. * 300., 0.01);
}

#[test]
fn an_open_line_revolved_about_an_axis_it_meets_is_a_cone_surface() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let slant = line(&mut d, [0., 0., 600.], [400., 0., 0.]);
    let before = d.clone();
    let e = d.add_revolve(std::slice::from_ref(&slant), &axis, true).unwrap_err();
    assert!(e.contains("closed"), "{e}");
    assert_eq!(d, before);
    let id = d.add_revolve(std::slice::from_ref(&slant), &axis, false).unwrap();
    let m = mesh_of(&d, &id);
    assert!(!m.closed);
    near(m.area(), PI * 400. * (400f64 * 400. + 600. * 600.).sqrt(), 0.01);
    // The apex is one vertex, fanned round: a triangle a step.
    assert_eq!(count_at(&m, [0., 0., 600.]), 1);
    assert_eq!(m.faces.len(), m.vertices.len() - 1);
    // A line beside the axis and apart from it: a cylinder's side.
    let side = line(&mut d, [300., 0., 0.], [300., 0., 500.]);
    let id = d.add_revolve(&[side], &axis, false).unwrap();
    let m = mesh_of(&d, &id);
    assert!(!m.closed);
    near(m.area(), 2. * PI * 300. * 500., 0.01);
}

#[test]
fn a_profile_crossing_the_axis_or_off_its_plane_is_refused_and_nothing_is_made() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let (_, across) = lines_through(&mut d, &[[-100., 0., 0.], [200., 0., 0.], [200., 0., 300.], [-100., 0., 300.]], true);
    let before = d.clone();
    let e = d.add_revolve(&across, &axis, false).unwrap_err();
    assert!(e.contains("crosses the axis"), "{e}");
    assert_eq!(d, before);
    // Touching the axis at a corner and going on to its other side.
    let (_, bow) = lines_through(&mut d, &[[0., 0., 0.], [200., 0., 100.], [0., 0., 200.], [-200., 0., 100.]], true);
    let before = d.clone();
    let e = d.add_revolve(&bow, &axis, false).unwrap_err();
    assert!(e.contains("crosses the axis"), "{e}");
    assert_eq!(d, before);
    // Beside the axis but not in a plane with it.
    let (_, off) = lines_through(&mut d, &[[900., 50., 0.], [1100., 50., 0.], [1100., 50., 300.], [900., 50., 300.]], true);
    let e = d.add_revolve(&off, &axis, false).unwrap_err();
    assert!(e.contains("plane"), "{e}");
    // Lying along the axis.
    let along = line(&mut d, [0., 0., 100.], [0., 0., 400.]);
    let e = d.add_revolve(&[along], &axis, false).unwrap_err();
    assert!(e.contains("along the axis"), "{e}");
    assert_eq!(d.nodes.iter().filter(|n| n.is_form()).count(), 0);
}

#[test]
fn a_revolve_round_trips_through_json_and_its_definition_says_what_is_wrong() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let (_, rectangle) = lines_through(&mut d, &RING, true);
    let id = d.add_revolve(&rectangle, &axis, false).unwrap();
    let json = serde_json::to_value(&d).unwrap();
    let node = json["nodes"].as_array().unwrap().iter().find(|n| n["id"] == id.as_str()).unwrap();
    assert_eq!(node["operation"], json!({"kind": "revolve", "profile": rectangle, "axis": axis, "start": 0.0, "end": 360.0}));
    let back: Definition = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(back, d);
    assert_eq!(mesh_of(&back, &id), mesh_of(&d, &id));
    let with = |operation: Value| {
        let mut j = json.clone();
        for n in j["nodes"].as_array_mut().unwrap() {
            if n["id"] == id.as_str() {
                n["operation"] = operation.clone();
            }
        }
        serde_json::from_value::<Definition>(j)
    };
    // Given no angles, all the way round from where it is drawn.
    let bare = with(json!({"kind": "revolve", "profile": rectangle, "axis": axis})).unwrap();
    assert_eq!(bare, d);
    // A profile of one curve is its id.
    let mut one = Definition::default();
    let axis1 = z_axis(&mut one);
    let corners: Vec<String> = RING.iter().map(|p| one.add_point(*p)).collect();
    let outline = one.add_chain(&corners, true).unwrap();
    let turned = one.add_revolve(std::slice::from_ref(&outline), &axis1, false).unwrap();
    let node = serde_json::to_value(&one).unwrap()["nodes"].as_array().unwrap().iter().find(|n| n["id"] == turned.as_str()).cloned();
    assert_eq!(node.unwrap()["operation"]["profile"], json!(outline));
    near(mesh_of(&one, &turned).signed_volume(), 2. * PI * 1000. * 200. * 300., 0.01);
    // What check refuses, saying what to fix.
    let e = with(json!({"kind": "revolve", "profile": rectangle, "axis": rectangle[0]})).unwrap().check().unwrap_err();
    assert!(e.contains("both profile and axis"), "{e}");
    let e = with(json!({"kind": "revolve", "profile": [], "axis": axis})).unwrap().check().unwrap_err();
    assert!(e.contains("names no curve"), "{e}");
    let e = with(json!({"kind": "revolve", "profile": rectangle, "axis": "nowhere"})).unwrap().check().unwrap_err();
    assert!(e.contains("missing"), "{e}");
    assert!(with(json!({"kind": "revolve", "profile": rectangle, "axis": axis, "angle": 90})).is_err(), "unknown keys are refused");
    assert!(with(json!({"kind": "revolve", "profile": rectangle})).is_err(), "a revolve has an axis");
}

#[test]
fn a_copied_revolve_turns_about_the_copied_axis() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let (_, rectangle) = lines_through(&mut d, &RING, true);
    let id = d.add_revolve(&rectangle, &axis, false).unwrap();
    let copies = d.copy_elements(std::slice::from_ref(&id), [5000., 0., 0.], &evaluated(&d)).unwrap();
    let copy = copies.iter().find(|c| d.nodes.iter().any(|n| &n.id == *c && n.is_form())).unwrap();
    let Some(Node { operation: Operation::Revolve { profile, axis: a, .. }, .. }) = d.nodes.iter().find(|n| &n.id == copy) else {
        panic!("the copy is a revolve")
    };
    assert_ne!(a, &axis);
    assert!(profile.ids().iter().all(|c| !rectangle.contains(c)), "{profile:?}");
    let m = mesh_of(&d, copy);
    near(m.signed_volume(), 2. * PI * 1000. * 200. * 300., 0.01);
    assert!(m.vertices.iter().all(|p| (p[0] - 5000.).hypot(p[1]) > 890.));
}

#[test]
fn hostile_angles_and_axes_are_refused_without_breaking_anything() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let (_, rectangle) = lines_through(&mut d, &RING, true);
    let point = d.nodes[0].id.clone();
    let bent: Vec<String> = [[0., 0., 0.], [0., 0., 500.], [0., 100., 900.]].iter().map(|p| d.add_point(*p)).collect();
    let bent = d.add_chain(&bent, false).unwrap();
    let loop_: Vec<String> = [[0., 0., 0.], [0., 100., 0.], [0., 0., 900.]].iter().map(|p| d.add_point(*p)).collect();
    let loop_ = d.add_chain(&loop_, true).unwrap();
    let ends: Vec<String> = [[0., 0., 0.], [0., 0., 1000.]].iter().map(|p| d.add_point(*p)).collect();
    let curved = d.add_spline(&ends, false).unwrap();
    let before = d.clone();
    let cases: Vec<(Vec<String>, String)> = vec![
        (vec![], axis.clone()),
        (rectangle.clone(), "nothing".into()),
        (rectangle.clone(), String::new()),
        (rectangle.clone(), point.clone()),
        (rectangle.clone(), bent.clone()),
        (rectangle.clone(), loop_.clone()),
        (rectangle.clone(), curved.clone()),
        (rectangle.clone(), rectangle[0].clone()),
        (vec!["nothing".into()], axis.clone()),
        (vec![point.clone()], axis.clone()),
        (vec![rectangle[0].clone(), rectangle[0].clone()], axis.clone()),
        (vec![String::new(); 5000], axis.clone()),
        (rectangle[..2].to_vec(), axis.clone()),
    ];
    for (profile, axis) in cases {
        let made = d.add_revolve(&profile, &axis, true);
        assert!(made.is_err(), "{profile:?} about {axis:?}: {made:?}");
        assert_eq!(d, before);
    }
    // Angles: no turn, more than a whole one, not numbers, out of range, a formula of nothing.
    let id = d.add_revolve(&rectangle, &axis, false).unwrap();
    let angles = [
        (Expr::Number(0.), Expr::Number(0.)),
        (Expr::Number(45.), Expr::Number(45.)),
        (Expr::Number(0.), Expr::Number(361.)),
        (Expr::Number(0.), Expr::Number(-360.5)),
        (Expr::Number(-1e9), Expr::Number(1e9)),
        (Expr::Number(f64::NAN), Expr::Number(90.)),
        (Expr::Number(0.), Expr::Number(f64::INFINITY)),
        (Expr::Number(0.), Expr::Number(1e300)),
        (Expr::Number(0.), Expr::Formula("Nothing".into())),
        (Expr::Number(0.), Expr::Formula("1/0".into())),
        (Expr::Formula("x".repeat(100_000)), Expr::Number(90.)),
    ];
    for (start, end) in angles {
        let mut flexed = d.clone();
        set_angles(&mut flexed, &id, start.clone(), end.clone());
        let r = evaluated(&flexed);
        assert!(r.diagnostics.iter().any(|g| g.node == id && !g.warning), "{start:?} to {end:?}");
        assert!(!r.values.contains_key(&id));
    }
    // A whole turn the other way, and one from a turn and a half on, are fine.
    for (start, end) in [(0., -360.), (540., 900.), (-30., 330.)] {
        let mut flexed = d.clone();
        set_angles(&mut flexed, &id, Expr::Number(start), Expr::Number(end));
        assert!(mesh_of(&flexed, &id).closed);
    }
}
