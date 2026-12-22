//! Sweeps of a section drawn in the family: a rail and a section chosen apart, the section read in the frame the sweep stands
//! its profile in where it is drawn, then swept as a loaded profile is.
use super::*;
use serde_json::{Value, json};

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

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs().max(1.), "{a} is not {b}");
}

/// Points at `at` and the lines from each to the next (round to the first when `closed`): the points' ids, the lines' ids.
fn lines_through(d: &mut Definition, at: &[P3], closed: bool) -> (Vec<String>, Vec<String>) {
    let points: Vec<String> = at.iter().map(|p| d.add_point(*p)).collect();
    let count = if closed { points.len() } else { points.len() - 1 };
    let lines = (0..count).map(|i| d.add_chain(&[points[i].clone(), points[(i + 1) % points.len()].clone()], false).unwrap()).collect();
    (points, lines)
}

/// A rail through `at`: one polyline (a line between two points).
fn rail(d: &mut Definition, at: &[P3]) -> String {
    let points: Vec<String> = at.iter().map(|p| d.add_point(*p)).collect();
    d.add_chain(&points, false).unwrap()
}

/// Four lines round a section 100 across and 60 up, square to a rail along x at `x`: across is y, up is z.
fn square_at(d: &mut Definition, x: f64) -> Vec<String> {
    lines_through(d, &[[x, -50., -30.], [x, 50., -30.], [x, 50., 30.], [x, -50., 30.]], true).1
}

fn same_within(a: &Mesh, b: &Mesh, tol: f64) {
    assert_eq!(a.faces, b.faces);
    assert_eq!(a.vertices.len(), b.vertices.len());
    for (p, q) in a.vertices.iter().zip(&b.vertices) {
        assert!((0..3).all(|i| (p[i] - q[i]).abs() <= tol), "{p:?} is not {q:?}");
    }
}

#[test]
fn a_square_section_drawn_square_to_a_straight_rail_at_its_start_sweeps_to_a_box() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    let section = square_at(&mut d, 0.);
    let id = d.add_sweep_section(&[r], &section, false).unwrap();
    let m = mesh_of(&d, &id);
    assert!(m.closed);
    close(m.signed_volume(), 100. * 60. * 2000.);
    for p in &m.vertices {
        assert!(p[0] > -1e-6 && p[0] < 2000. + 1e-6 && p[1].abs() < 50. + 1e-6 && p[2].abs() < 30. + 1e-6, "{p:?}");
    }
    // As a sweep of the same outline loaded as a profile: x across the rail (y here) and y up it (z).
    let mut loaded = d.clone();
    loaded.load_profile(LoadedProfile { name: "P".into(), rings: vec![vec![[-50., -30.], [50., -30.], [50., 30.], [-50., 30.]]] }).unwrap();
    let Some(Node { operation, .. }) = loaded.nodes.iter_mut().find(|n| n.id == id) else { panic!("the sweep") };
    let Operation::Sweep { path, .. } = operation.clone() else { panic!("a sweep") };
    *operation = Operation::Sweep { path, profile: "P".into(), section: None };
    same_within(&mesh_of(&loaded, &id), &m, 1e-9);
}

#[test]
fn the_same_section_drawn_at_the_rails_middle_gives_the_same_solid() {
    let mut start = Definition::default();
    let r = rail(&mut start, &[[0., 0., 0.], [2000., 0., 0.]]);
    let section = square_at(&mut start, 0.);
    let a = start.add_sweep_section(&[r], &section, false).unwrap();
    let mut middle = Definition::default();
    let r = rail(&mut middle, &[[0., 0., 0.], [2000., 0., 0.]]);
    let section = square_at(&mut middle, 1000.);
    let b = middle.add_sweep_section(&[r], &section, false).unwrap();
    same_within(&mesh_of(&middle, &b), &mesh_of(&start, &a), 1e-9);
}

#[test]
fn a_section_on_a_polyline_rail_with_a_turn_is_mitred_there() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.]]);
    let section = square_at(&mut d, 0.);
    let id = d.add_sweep_section(std::slice::from_ref(&r), &section, false).unwrap();
    let m = mesh_of(&d, &id);
    close(m.signed_volume(), 100. * 60. * 1800.);
    // At the turn the section stands halfway round it, stretched across it: its corners on the mitre's diagonal.
    let at_turn: Vec<P3> = m.vertices.iter().copied().filter(|p| (p[0] + p[1] - 1000.).abs() < 1e-6).collect();
    assert_eq!(at_turn.len(), 4, "{:?}", m.vertices);
    // Drawn on the second leg, square to it, the same solid.
    let mut later = Definition::default();
    let r2 = rail(&mut later, &[[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.]]);
    let (_, second) = lines_through(&mut later, &[[950., 400., -30.], [1050., 400., -30.], [1050., 400., 30.], [950., 400., 30.]], true);
    let b = later.add_sweep_section(&[r2], &second, false).unwrap();
    close(mesh_of(&later, &b).signed_volume(), 100. * 60. * 1800.);
}

#[test]
fn a_section_on_a_spline_rail_sweeps_along_its_samples() {
    let mut d = Definition::default();
    let points: Vec<String> = [[0., 0., 0.], [1000., 300., 0.], [2000., 0., 0.]].iter().map(|p| d.add_point(*p)).collect();
    let spline = d.add_spline(&points, false).unwrap();
    // The spline leaves its first point heading (1000, 600): the parabola through its three points. The section is drawn there,
    // square to it, 100 across and 60 up.
    let t = unit([1000., 600., 0.]).unwrap();
    let across = [-t[1], t[0], 0.];
    let corner = |x: f64, z: f64| [across[0] * x, across[1] * x, z];
    let (_, section) = lines_through(&mut d, &[corner(-50., -30.), corner(50., -30.), corner(50., 30.), corner(-50., 30.)], true);
    let id = d.add_sweep_section(std::slice::from_ref(&spline), &section, false).unwrap();
    let m = mesh_of(&d, &id);
    assert!(m.closed);
    // Its volume is its area along the polyline the spline is built as (its middle runs along the rail).
    let r = evaluated(&d);
    let Some(Evaluated::Curve { curve }) = r.values.get(&spline) else { panic!("the spline") };
    let stations = curve.stations().unwrap();
    let length: f64 = stations.windows(2).map(|w| norm(sub(w[1].0, w[0].0))).sum();
    let v = m.signed_volume();
    assert!((v - 6000. * length).abs() < 0.01 * 6000. * length, "{v} against {}", 6000. * length);
    // Its first section is where it was drawn, within the few degrees the first piece of the spline is off its tangent.
    for (p, q) in m.vertices[..4].iter().zip([corner(-50., -30.), corner(50., -30.), corner(50., 30.), corner(-50., 30.)]) {
        assert!(norm(sub(*p, q)) < 3., "{p:?} is far from {q:?}");
    }
}

#[test]
fn a_section_not_square_to_the_rail_is_refused_and_nothing_is_made() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    // Turned 20 degrees about the vertical.
    let s = 20f64.to_radians().tan();
    let (_, section) =
        lines_through(&mut d, &[[-50. * s, -50., -30.], [50. * s, 50., -30.], [50. * s, 50., 30.], [-50. * s, -50., 30.]], true);
    let before = d.clone();
    let e = d.add_sweep_section(std::slice::from_ref(&r), &section, false).unwrap_err();
    assert!(e.contains("square to the rail"), "{e}");
    assert_eq!(d, before);
    // A section drawn flat on the rail's own plane is no section either.
    let (_, flat) = lines_through(&mut d, &[[0., -50., 0.], [100., -50., 0.], [100., 50., 0.], [0., 50., 0.]], true);
    let e = d.add_sweep_section(&[r], &flat, false).unwrap_err();
    assert!(e.contains("square to the rail"), "{e}");
}

#[test]
fn an_open_section_sweeps_to_a_surface_and_a_void_needs_a_closed_one() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    // An L: 100 across, then 60 up.
    let (_, l) = lines_through(&mut d, &[[0., -50., 0.], [0., 50., 0.], [0., 50., 60.]], false);
    let before = d.clone();
    assert!(d.add_sweep_section(std::slice::from_ref(&r), &l, true).unwrap_err().contains("closed"));
    assert_eq!(d, before);
    let id = d.add_sweep_section(&[r], &l, false).unwrap();
    let m = mesh_of(&d, &id);
    assert!(!m.closed);
    close(m.area(), 160. * 2000.);
}

#[test]
fn old_sweeps_of_a_loaded_profile_read_write_and_build_as_before() {
    let old = frame_panel_sweep();
    let json = serde_json::to_value(&old).unwrap();
    let frame = json["nodes"].as_array().unwrap().iter().find(|n| n["id"] == "frame").unwrap();
    assert_eq!(frame["operation"], json!({"kind": "sweep", "path": "border", "profile": "Frame 60x100"}));
    let back: Definition = serde_json::from_value(json).unwrap();
    assert_eq!(back, old);
    assert_eq!(mesh_of(&back, "frame"), mesh_of(&old, "frame"));
}

#[test]
fn a_section_sweep_round_trips_through_json_and_its_definition_says_what_is_wrong() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    let section = square_at(&mut d, 0.);
    let id = d.add_sweep_section(std::slice::from_ref(&r), &section, false).unwrap();
    let json = serde_json::to_value(&d).unwrap();
    let node = json["nodes"].as_array().unwrap().iter().find(|n| n["id"] == id.as_str()).unwrap();
    assert_eq!(node["operation"], json!({"kind": "sweep", "path": r, "section": section}));
    let back: Definition = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(back, d);
    assert_eq!(mesh_of(&back, &id), mesh_of(&d, &id));
    // A section of one closed polyline is its id, as a path of one curve is.
    let mut one = Definition::default();
    let r1 = rail(&mut one, &[[0., 0., 0.], [2000., 0., 0.]]);
    let corners: Vec<String> =
        [[0., -50., -30.], [0., 50., -30.], [0., 50., 30.], [0., -50., 30.]].iter().map(|p| one.add_point(*p)).collect();
    let outline = one.add_chain(&corners, true).unwrap();
    let swept = one.add_sweep_section(&[r1], std::slice::from_ref(&outline), false).unwrap();
    let node = serde_json::to_value(&one).unwrap()["nodes"].as_array().unwrap().iter().find(|n| n["id"] == swept.as_str()).cloned();
    assert_eq!(node.unwrap()["operation"]["section"], json!(outline));
    close(mesh_of(&one, &swept).signed_volume(), 100. * 60. * 2000.);

    // Exactly one of a loaded profile and a section.
    let with = |operation: Value| {
        let mut j = json.clone();
        for n in j["nodes"].as_array_mut().unwrap() {
            if n["id"] == id.as_str() {
                n["operation"] = operation.clone();
            }
        }
        serde_json::from_value::<Definition>(j)
    };
    let mut loaded = with(json!({"kind": "sweep", "path": r, "section": section, "profile": "P"})).unwrap();
    loaded.load_profile(frame_profile()).unwrap();
    let e = loaded.check().unwrap_err();
    assert!(e.contains("one of the two"), "{e}");
    let e = with(json!({"kind": "sweep", "path": r})).unwrap().check().unwrap_err();
    assert!(e.contains("profile") && e.contains("section"), "{e}");
    let e = with(json!({"kind": "sweep", "path": r, "section": []})).unwrap().check().unwrap_err();
    assert!(e.contains("names no curve"), "{e}");
    let e = with(json!({"kind": "sweep", "path": r, "section": [r]})).unwrap().check().unwrap_err();
    assert!(e.contains("rail and section"), "{e}");
    assert!(with(json!({"kind": "sweep", "path": r, "section": section, "sections": []})).is_err(), "unknown keys are refused");
    // Loading and unloading profiles doesn't touch a sweep of a section.
    d.load_profile(frame_profile()).unwrap();
    d.unload_profile("Frame 60x100").unwrap();
    d.check().unwrap();
}

#[test]
fn a_copied_section_sweep_runs_along_the_copied_curves() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    let section = square_at(&mut d, 0.);
    let id = d.add_sweep_section(&[r], &section, false).unwrap();
    let copies = d.copy_elements(std::slice::from_ref(&id), [0., 500., 0.], &evaluated(&d)).unwrap();
    let copy = copies.iter().find(|c| d.nodes.iter().any(|n| &n.id == *c && n.is_form())).unwrap();
    let Some(Node { operation: Operation::Sweep { section: Some(s), .. }, .. }) = d.nodes.iter().find(|n| &n.id == copy) else {
        panic!("the copy is a sweep of a section")
    };
    assert!(s.ids().iter().all(|c| !section.contains(c)), "{s:?}");
    let m = mesh_of(&d, copy);
    close(m.signed_volume(), 100. * 60. * 2000.);
    assert!(m.vertices.iter().all(|p| p[1] > 400.));
}

#[test]
fn hostile_sections_are_refused_without_breaking_anything() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    let section = square_at(&mut d, 0.);
    let point = d.nodes[0].id.clone();
    let before = d.clone();
    let cases: Vec<(Vec<String>, Vec<String>)> = vec![
        (vec![], section.clone()),
        (vec![r.clone()], vec![]),
        (vec!["nothing".into()], section.clone()),
        (vec![r.clone()], vec!["nothing".into()]),
        (vec![r.clone()], vec![point.clone()]),
        (vec![r.clone()], vec![r.clone()]),
        (vec![r.clone()], vec![section[0].clone(), section[0].clone()]),
        (vec![r.clone()], vec![String::new(); 5000]),
    ];
    for (rail, section) in cases {
        assert!(d.add_sweep_section(&rail, &section, false).is_err(), "{rail:?} {section:?}");
        assert_eq!(d, before);
    }
    // A section drawn with more points than a profile has, a circle of 300 lines: refused, saying how many it may have.
    let ring: Vec<P3> = (0..300).map(|k| (k as f64) * std::f64::consts::TAU / 300.).map(|a| [0., 50. * a.cos(), 50. * a.sin()]).collect();
    let (_, many) = lines_through(&mut d, &ring, true);
    let before = d.clone();
    let e = d.add_sweep_section(std::slice::from_ref(&r), &many, false).unwrap_err();
    assert!(e.contains("256"), "{e}");
    assert_eq!(d, before);
    // A section that crosses itself, a bow tie.
    let (_, bow) = lines_through(&mut d, &[[0., -50., -30.], [0., 50., 30.], [0., 50., -30.], [0., -50., 30.]], true);
    assert!(d.add_sweep_section(&[r], &bow, false).is_err());
}

#[test]
fn a_section_drawn_at_a_turn_of_the_rail_sweeps_square_to_either_leg() {
    let corner = [[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.]];
    // Square to the second leg (along y): across is x, up is z.
    let mut second = Definition::default();
    let r = rail(&mut second, &corner);
    let (_, section) = lines_through(&mut second, &[[950., 0., -30.], [1050., 0., -30.], [1050., 0., 30.], [950., 0., 30.]], true);
    let id = second.add_sweep_section(std::slice::from_ref(&r), &section, false).unwrap();
    close(mesh_of(&second, &id).signed_volume(), 100. * 60. * 1800.);
    // Square to the first leg (along x), at the same corner: across is y.
    let mut first = Definition::default();
    let r = rail(&mut first, &corner);
    let (_, section) = lines_through(&mut first, &[[1000., -50., -30.], [1000., 50., -30.], [1000., 50., 30.], [1000., -50., 30.]], true);
    let id = first.add_sweep_section(std::slice::from_ref(&r), &section, false).unwrap();
    close(mesh_of(&first, &id).signed_volume(), 100. * 60. * 1800.);
}

#[test]
fn a_section_drawn_inside_a_turn_square_to_either_leg_sweeps() {
    // A frame's border drawn at a corner on the inside of the turn: its middle lies on the other leg, so the nearest piece is
    // the one it is not square to.
    let corner = [[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.]];
    let mut first = Definition::default();
    let r = rail(&mut first, &corner);
    let (_, section) = lines_through(&mut first, &[[1000., 0., -30.], [1000., 100., -30.], [1000., 100., 30.], [1000., 0., 30.]], true);
    let id = first.add_sweep_section(std::slice::from_ref(&r), &section, false).unwrap();
    assert!(mesh_of(&first, &id).signed_volume() > 0.);
    let mut second = Definition::default();
    let r = rail(&mut second, &corner);
    let (_, section) = lines_through(&mut second, &[[900., 0., -30.], [1000., 0., -30.], [1000., 0., 30.], [900., 0., 30.]], true);
    let id = second.add_sweep_section(std::slice::from_ref(&r), &section, false).unwrap();
    assert!(mesh_of(&second, &id).signed_volume() > 0.);
}
