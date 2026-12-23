//! Swept blends: two or more closed sections drawn in the family square to one open rail, each read where it stands as a sweep
//! reads its section, taken in the order they stand along the rail, the form blending from each to the next along it, capped
//! at both ends.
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

/// Points at `at` and the lines from each to the next (round to the first when `closed`): the lines' ids.
fn lines_through(d: &mut Definition, at: &[P3], closed: bool) -> Vec<String> {
    let points: Vec<String> = at.iter().map(|p| d.add_point(*p)).collect();
    let count = if closed { points.len() } else { points.len() - 1 };
    (0..count).map(|i| d.add_chain(&[points[i].clone(), points[(i + 1) % points.len()].clone()], false).unwrap()).collect()
}

/// A rail through `at`: one polyline.
fn rail(d: &mut Definition, at: &[P3]) -> String {
    let points: Vec<String> = at.iter().map(|p| d.add_point(*p)).collect();
    d.add_chain(&points, false).unwrap()
}

/// Four lines round a square `2 half` across, square to a rail along x at `x`: across the rail is y, up it z.
fn square_at(d: &mut Definition, x: f64, half: f64) -> Vec<String> {
    lines_through(d, &[[x, -half, -half], [x, half, -half], [x, half, half], [x, -half, half]], true)
}

/// A frustum's volume: `h` long, between ends of areas `a` and `b`.
fn frustum(h: f64, a: f64, b: f64) -> f64 {
    h / 3. * (a + b + (a * b).sqrt())
}

fn node<'a>(d: &'a Definition, id: &str) -> &'a Node {
    d.nodes.iter().find(|n| n.id == id).unwrap()
}

/// Whether `m` has a vertex within `tol` of `p`.
fn has_vertex(m: &Mesh, p: P3, tol: f64) -> bool {
    m.vertices.iter().any(|v| norm(sub(*v, p)) <= tol)
}

#[test]
fn a_square_blended_into_a_smaller_square_along_a_straight_rail_is_a_frustum() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    let mut sections = square_at(&mut d, 0., 100.);
    sections.extend(square_at(&mut d, 2000., 50.));
    let mut voided = d.clone();
    let id = d.add_swept_blend(std::slice::from_ref(&r), &sections, false).unwrap();
    assert_eq!(node(&d, &id).name, "Swept blend");
    assert!(!node(&d, &id).appearance.void);
    let m = mesh_of(&d, &id);
    assert!(m.closed);
    close(m.signed_volume(), frustum(2000., 200. * 200., 100. * 100.));
    // Its ends are the squares as drawn, and nothing of it is outside the bigger one carried along the rail.
    for (x, h) in [(0., 100.), (2000., 50.)] {
        for (y, z) in [(-h, -h), (h, -h), (h, h), (-h, h)] {
            assert!(has_vertex(&m, [x, y, z], 1e-6), "no corner at ({x}, {y}, {z})");
        }
    }
    for p in &m.vertices {
        assert!(p[0] > -1e-6 && p[0] < 2000. + 1e-6 && p[1].abs() < 100. + 1e-6 && p[2].abs() < 100. + 1e-6, "{p:?}");
    }
    // A void of the same sections, in the family without the solid.
    let v = voided.add_swept_blend(&[r], &sections, true).unwrap();
    assert_eq!(node(&voided, &v).name, "Void swept blend");
    assert!(node(&voided, &v).appearance.void);
    close(mesh_of(&voided, &v).signed_volume(), frustum(2000., 200. * 200., 100. * 100.));
}

#[test]
fn a_square_blended_into_a_flatter_rectangle_goes_corner_to_corner_with_flat_sides() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    let mut sections = square_at(&mut d, 0., 100.);
    // 400 across the rail and 100 up it: its corners a smaller share of the way round from its seam than the square's.
    sections.extend(lines_through(&mut d, &[[2000., -200., -50.], [2000., 200., -50.], [2000., 200., 50.], [2000., -200., 50.]], true));
    let id = d.add_swept_blend(&[r], &sections, false).unwrap();
    let m = mesh_of(&d, &id);
    assert!(m.closed);
    // Corner to corner its four sides are flat, and the solid is the prismatoid between the two: its width and its height each
    // change evenly along the rail.
    let (h, (a1, b1), (a2, b2)) = (2000., (200., 200.), (400., 100.));
    close(m.signed_volume(), h * (a1 * b1 / 3. + (a1 * b2 + a2 * b1) / 6. + a2 * b2 / 3.));
    for p in &m.vertices {
        let t = p[0] / h;
        let (half_a, half_b) = ((a1 + (a2 - a1) * t) / 2., (b1 + (b2 - b1) * t) / 2.);
        assert!(p[1].abs() <= half_a + 1e-6 && p[2].abs() <= half_b + 1e-6, "{p:?} is outside the blend");
    }
}

#[test]
fn a_square_blended_into_an_octagon_starts_both_at_their_seam_and_does_not_twist() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    let mut sections = square_at(&mut d, 0., 100.);
    // A regular octagon whose sides are 100 from its middle, drawn clockwise seen along the rail and from a corner far from its
    // seam, the middle of its side at +y (across the rail, the sections' x).
    let radius = 100. / 22.5f64.to_radians().cos();
    let corners: Vec<P3> =
        (0..8).map(|k| (112.5 - 45. * f64::from(k)).to_radians()).map(|a| [2000., radius * a.cos(), radius * a.sin()]).collect();
    sections.extend(lines_through(&mut d, &corners, true));
    let id = d.add_swept_blend(&[r], &sections, false).unwrap();
    let m = mesh_of(&d, &id);
    assert!(m.closed);
    // Both start at the middle of their side at +y, and the faces along that seam lie in the plane of the two sides: no twist.
    let at = |p: P3| m.vertices.iter().position(|v| norm(sub(*v, p)) < 1e-6).unwrap_or_else(|| panic!("no vertex at {p:?}"));
    let (a, b) = (at([0., 100., 0.]), at([2000., 100., 0.]));
    let along: Vec<&[usize; 3]> = m.faces.iter().filter(|f| f.contains(&a) && f.contains(&b)).collect();
    assert_eq!(along.len(), 2, "the seam is an edge of two faces");
    for f in along {
        for i in f {
            assert!((m.vertices[*i][1] - 100.).abs() < 1e-6, "{:?} is off the sides' plane", m.vertices[*i]);
        }
    }
    // It holds more than the octagon carried along the rail, and less than the square.
    let octagon = 8. * 100. * 100. * 22.5f64.to_radians().tan();
    let v = m.signed_volume();
    assert!(v > 2000. * octagon && v < 2000. * 200. * 200., "{v}");
}

#[test]
fn three_sections_blend_one_into_the_next() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [2000., 0., 0.]]);
    let mut sections = square_at(&mut d, 0., 100.);
    sections.extend(square_at(&mut d, 1000., 50.));
    sections.extend(square_at(&mut d, 2000., 100.));
    let id = d.add_swept_blend(&[r], &sections, false).unwrap();
    let m = mesh_of(&d, &id);
    assert!(m.closed);
    close(m.signed_volume(), 2. * frustum(1000., 200. * 200., 100. * 100.));
    // Its waist is the middle section, as drawn.
    for (y, z) in [(-50., -50.), (50., -50.), (50., 50.), (-50., 50.)] {
        assert!(has_vertex(&m, [1000., y, z], 1e-6), "no corner at (1000, {y}, {z})");
    }
}

#[test]
fn sections_picked_out_of_order_are_taken_in_the_order_they_stand_along_the_rail() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [2000., 0., 0.]]);
    let start = square_at(&mut d, 0., 100.);
    let middle = square_at(&mut d, 1000., 50.);
    let end = square_at(&mut d, 2000., 80.);
    let in_order: Vec<String> = [&start, &middle, &end].into_iter().flatten().cloned().collect();
    let shuffled: Vec<String> = [&end, &start, &middle].into_iter().flatten().cloned().collect();
    let a = d.add_swept_blend(std::slice::from_ref(&r), &in_order, false).unwrap();
    let b = d.add_swept_blend(&[r], &shuffled, false).unwrap();
    // Kept as picked, and built in the order they stand along the rail.
    let Operation::SweptBlend { sections, .. } = &node(&d, &b).operation else { panic!("a swept blend") };
    assert_eq!(sections[0].ids(), end.as_slice());
    assert_eq!(mesh_of(&d, &b), mesh_of(&d, &a));
    close(mesh_of(&d, &a).signed_volume(), frustum(1000., 200. * 200., 100. * 100.) + frustum(1000., 100. * 100., 160. * 160.));
}

#[test]
fn sections_at_the_ends_of_a_spline_rail_blend_along_it() {
    let mut d = Definition::default();
    let points: Vec<String> = [[0., 0., 0.], [1000., 300., 0.], [2000., 0., 0.]].iter().map(|p| d.add_point(*p)).collect();
    let spline = d.add_spline(&points, false).unwrap();
    // The spline leaves its first point heading (1000, 600) and comes to its last heading (1000, -600): the parabola through
    // its three points. A rectangle 100 across and 60 up is drawn square to it at its start, one half as big at its end.
    let drawn = |d: &mut Definition, at: P3, heading: P3, w: f64, h: f64| {
        let t = unit(heading).unwrap();
        let across = [-t[1], t[0], 0.];
        let corners: Vec<P3> =
            [(-w, -h), (w, -h), (w, h), (-w, h)].iter().map(|(x, z)| [at[0] + across[0] * x, at[1] + across[1] * x, at[2] + z]).collect();
        (lines_through(d, &corners, true), corners)
    };
    let (start, start_corners) = drawn(&mut d, [0., 0., 0.], [1000., 600., 0.], 50., 30.);
    let (end, end_corners) = drawn(&mut d, [2000., 0., 0.], [1000., -600., 0.], 25., 15.);
    let sections: Vec<String> = start.iter().chain(&end).cloned().collect();
    let id = d.add_swept_blend(std::slice::from_ref(&spline), &sections, false).unwrap();
    let m = mesh_of(&d, &id);
    assert!(m.closed);
    // Its area shrinks as the square of the way along, from 6000 to 1500: 3500 for each millimetre of the polyline the spline is
    // built as, on average.
    let r = evaluated(&d);
    let Some(Evaluated::Curve { curve }) = r.values.get(&spline) else { panic!("the spline") };
    let length: f64 = curve.stations().unwrap().windows(2).map(|w| norm(sub(w[1].0, w[0].0))).sum();
    let v = m.signed_volume();
    assert!((v - 3500. * length).abs() < 0.01 * 3500. * length, "{v} against {}", 3500. * length);
    // Its ends are where they were drawn, within the few degrees the spline's first and last pieces are off its tangent.
    for p in start_corners.iter().chain(&end_corners) {
        assert!(has_vertex(&m, *p, 3.), "no end near {p:?}");
    }
}

#[test]
fn a_swept_blend_round_trips_through_json_and_its_definition_says_what_is_wrong() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    let start = square_at(&mut d, 0., 100.);
    // The end section one closed polyline, whose id stands for it alone.
    let corners: Vec<String> =
        [[2000., -50., -50.], [2000., 50., -50.], [2000., 50., 50.], [2000., -50., 50.]].iter().map(|p| d.add_point(*p)).collect();
    let outline = d.add_chain(&corners, true).unwrap();
    let picked: Vec<String> = start.iter().cloned().chain([outline.clone()]).collect();
    let id = d.add_swept_blend(std::slice::from_ref(&r), &picked, false).unwrap();
    close(mesh_of(&d, &id).signed_volume(), frustum(2000., 200. * 200., 100. * 100.));
    let json = serde_json::to_value(&d).unwrap();
    let found = json["nodes"].as_array().unwrap().iter().find(|n| n["id"] == id.as_str()).unwrap();
    assert_eq!(found["operation"], json!({"kind": "swept_blend", "path": r, "sections": [start, outline]}));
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
    let e = with(json!({"kind": "swept_blend", "path": r, "sections": [start]})).unwrap().check().unwrap_err();
    assert!(e.contains("two or more"), "{e}");
    let e = with(json!({"kind": "swept_blend", "path": r, "sections": [start, r]})).unwrap().check().unwrap_err();
    assert!(e.contains("both rail and section"), "{e}");
    let e = with(json!({"kind": "swept_blend", "path": r, "sections": [start, start]})).unwrap().check().unwrap_err();
    assert!(e.contains("two sections"), "{e}");
    let e = with(json!({"kind": "swept_blend", "path": r, "sections": [[], outline]})).unwrap().check().unwrap_err();
    assert!(e.contains("names no curve"), "{e}");
    let e = with(json!({"kind": "swept_blend", "path": r, "sections": [start, "nothing"]})).unwrap().check().unwrap_err();
    assert!(e.contains("missing"), "{e}");
    assert!(with(json!({"kind": "swept_blend", "path": r, "sections": [start, outline], "section": outline})).is_err(), "an unknown key");
    assert!(with(json!({"kind": "swept_blend", "path": r})).is_err(), "a swept blend has its sections");
}

#[test]
fn a_copied_swept_blend_runs_along_the_copied_curves() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    let mut sections = square_at(&mut d, 0., 100.);
    sections.extend(square_at(&mut d, 2000., 50.));
    let id = d.add_swept_blend(std::slice::from_ref(&r), &sections, false).unwrap();
    let copies = d.copy_elements(std::slice::from_ref(&id), [0., 500., 0.], &evaluated(&d)).unwrap();
    let copy = copies.iter().find(|c| d.nodes.iter().any(|n| &n.id == *c && n.is_form())).unwrap();
    let Operation::SweptBlend { path, sections: copied } = &node(&d, copy).operation else { panic!("the copy is a swept blend") };
    assert!(!path.ids().contains(&r), "{path:?}");
    assert!(copied.iter().flat_map(|s| s.ids()).all(|c| !sections.contains(c)), "{copied:?}");
    let m = mesh_of(&d, copy);
    close(m.signed_volume(), frustum(2000., 200. * 200., 100. * 100.));
    assert!(m.vertices.iter().all(|p| p[1] > 399.), "{:?}", m.vertices);
}

#[test]
fn a_swept_blend_of_sections_a_parameter_places_is_made_with_the_types_values() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    // The start section's top corners raised from its bottom ones by parameter Height.
    let mut raised = |at: P3| {
        let id = d.add_point(at);
        if let Some(Node { operation: Operation::Point { transform, .. }, .. }) = d.nodes.iter_mut().find(|n| n.id == id) {
            transform.offset[2] = Expr::Formula("Height".into());
        }
        id
    };
    let top = [raised([0., 100., -100.]), raised([0., -100., -100.])];
    let bottom = [d.add_point([0., -100., -100.]), d.add_point([0., 100., -100.])];
    let start = d.add_chain(&[bottom[0].clone(), bottom[1].clone(), top[0].clone(), top[1].clone()], true).unwrap();
    let mut sections = vec![start];
    sections.extend(square_at(&mut d, 2000., 50.));
    // Without the type's values its points don't evaluate, so the call without them refuses it and changes nothing.
    let before = d.clone();
    assert!(d.add_swept_blend(std::slice::from_ref(&r), &sections, false).is_err());
    assert_eq!(d, before);
    let values = BTreeMap::from([("Height".to_string(), Val::Number(200.))]);
    let id = d.add_swept_blend_in(&values, Frame::default(), &[r], &sections, false).unwrap();
    let e = d.evaluate(&values, &d.preview);
    assert!(!e.failed(), "{:?}", e.diagnostics);
    let Some(Evaluated::Form { mesh, .. }) = e.values.get(&id) else { panic!("`{id}` is no form") };
    close(mesh.signed_volume(), frustum(2000., 200. * 200., 100. * 100.));
}

#[test]
fn hostile_swept_blends_are_refused_without_breaking_anything() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    let start = square_at(&mut d, 0., 100.);
    let end = square_at(&mut d, 2000., 50.);
    let point = d.nodes[0].id.clone();
    // A second section at the start, where one stands already; one turned 20 degrees about the vertical, so not square to the
    // rail; a bow tie; a circle of 300 lines, more points than a section has; seventeen small squares; a rail that closes.
    let near = square_at(&mut d, 0., 50.);
    let s = 20f64.to_radians().tan();
    let turned = lines_through(
        &mut d,
        &[[-100. * s, -100., -100.], [100. * s, 100., -100.], [100. * s, 100., 100.], [-100. * s, -100., 100.]],
        true,
    );
    let bow = lines_through(&mut d, &[[0., -100., -100.], [0., 100., 100.], [0., 100., -100.], [0., -100., 50.]], true);
    let ring: Vec<P3> = (0..300).map(|k| (k as f64) * std::f64::consts::TAU / 300.).map(|a| [0., 100. * a.cos(), 100. * a.sin()]).collect();
    let many = lines_through(&mut d, &ring, true);
    let seventeen: Vec<String> = (0..17).flat_map(|k| square_at(&mut d, 100. * f64::from(k), 10.)).collect();
    let corners: Vec<String> = [[0., 0., 0.], [2000., 0., 0.], [2000., 800., 0.], [0., 800., 0.]].iter().map(|p| d.add_point(*p)).collect();
    let round = d.add_chain(&corners, true).unwrap();
    let with_end = |section: &[String]| -> Vec<String> { section.iter().chain(&end).cloned().collect() };
    let both = with_end(&start);
    let before = d.clone();
    let cases: Vec<(Vec<String>, Vec<String>, &str)> = vec![
        (vec![], both.clone(), "rail"),
        (vec![r.clone()], vec![], "sections"),
        (vec!["nothing".into()], both.clone(), "not a line"),
        (vec![r.clone()], with_end(&["nothing".into()]), "not a line"),
        (vec![r.clone()], with_end(std::slice::from_ref(&point)), "not a line"),
        (vec![r.clone()], with_end(std::slice::from_ref(&r)), "both rail and section"),
        (vec![r.clone()], [both.clone(), vec![start[0].clone()]].concat(), "twice"),
        (vec![r.clone()], start.clone(), "2 to 16"),
        (vec![r.clone()], seventeen, "2 to 16"),
        (vec![r.clone()], with_end(&start[..3]), "close"),
        (vec![r.clone()], vec![String::new(); 5000], "1024"),
        (vec![round.clone()], both.clone(), "open rail"),
        (vec![r.clone()], [both.clone(), near].concat(), "same point of the rail"),
        (vec![r.clone()], with_end(&turned), "square to the rail"),
        (vec![r.clone()], with_end(&many), "256"),
        (vec![r.clone()], with_end(&bow), "cross"),
    ];
    for (rail, sections, why) in cases {
        let e = d.add_swept_blend(&rail, &sections, false).unwrap_err();
        assert!(e.contains(why), "{rail:?} {sections:?}: {e}");
        assert_eq!(d, before);
    }
    // Built by hand past the checks, with none, one or more sections than a swept blend has: each fails with a diagnostic of its
    // own, and everything else builds.
    for count in [0, 1, 17] {
        let mut hand = before.clone();
        let sections = (0..count).map(|k| Chain(if k % 2 == 0 { start.clone() } else { end.clone() })).collect();
        let operation = Operation::SweptBlend { path: r.as_str().into(), sections };
        hand.nodes.push(Node { id: "blend".into(), name: String::new(), operation, appearance: Appearance::default() });
        let e = evaluated(&hand);
        assert!(e.diagnostics.iter().any(|g| g.node == "blend" && !g.warning), "{count}: {:?}", e.diagnostics);
        assert!(e.diagnostics.iter().all(|g| g.node == "blend" || g.warning), "{count}: {:?}", e.diagnostics);
    }
}

#[test]
fn a_section_between_two_points_of_the_rail_stands_where_it_is_drawn() {
    // A straight rail of two points and three squares on it, at its start, its middle and its end, the middle one smaller: the
    // rail is cut at the middle one, and the solid narrows to it and widens again.
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    let mut sections = square_at(&mut d, 0., 100.);
    sections.extend(square_at(&mut d, 1000., 50.));
    sections.extend(square_at(&mut d, 2000., 100.));
    let id = d.add_swept_blend(&[r], &sections, false).unwrap();
    let m = mesh_of(&d, &id);
    assert!(m.closed);
    close(m.signed_volume(), 2. * frustum(1000., 200. * 200., 100. * 100.));
    // Its cross-section in the middle is the middle square, as drawn.
    for (y, z) in [(-50., -50.), (50., -50.), (50., 50.), (-50., 50.)] {
        assert!(has_vertex(&m, [1000., y, z], 1e-6), "no corner at (1000, {y}, {z})");
    }
    for p in &m.vertices {
        let half = 50. + 50. * (p[0] - 1000.).abs() / 1000.;
        assert!(p[1].abs() <= half + 1e-6 && p[2].abs() <= half + 1e-6, "{p:?} is outside the blend");
    }
}

#[test]
fn a_section_nearer_one_end_of_a_piece_of_the_rail_is_not_moved_to_that_end() {
    // A square at the start of a straight rail of two points and a smaller one 1200 along it, nearer its end, or 900, nearer
    // its start: the blend runs from the one to the other, as far as the second is drawn.
    for x in [1200., 900.] {
        let mut d = Definition::default();
        let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
        let mut sections = square_at(&mut d, 0., 100.);
        sections.extend(square_at(&mut d, x, 50.));
        let id = d.add_swept_blend(&[r], &sections, false).unwrap();
        let m = mesh_of(&d, &id);
        assert!(m.closed);
        close(m.signed_volume(), frustum(x, 200. * 200., 100. * 100.));
        for (y, z) in [(-50., -50.), (50., -50.), (50., 50.), (-50., 50.)] {
            assert!(has_vertex(&m, [x, y, z], 1e-6), "no corner at ({x}, {y}, {z})");
        }
        assert!(m.vertices.iter().all(|p| p[0] > -1e-6 && p[0] < x + 1e-6), "{x}: {:?}", m.vertices);
    }
}

#[test]
fn a_section_between_the_two_points_of_a_vertical_rail_stands_where_it_is_drawn() {
    // A rail straight up, a square at its foot and a smaller one 1200 up it: the blend stops at the second, 800 short of the top.
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [0., 0., 2000.]]);
    let square = |d: &mut Definition, z: f64, half: f64| {
        lines_through(d, &[[-half, -half, z], [half, -half, z], [half, half, z], [-half, half, z]], true)
    };
    let mut sections = square(&mut d, 0., 100.);
    sections.extend(square(&mut d, 1200., 50.));
    let id = d.add_swept_blend(&[r], &sections, false).unwrap();
    let m = mesh_of(&d, &id);
    close(m.signed_volume(), frustum(1200., 200. * 200., 100. * 100.));
    for (x, y) in [(-50., -50.), (50., -50.), (50., 50.), (-50., 50.)] {
        assert!(has_vertex(&m, [x, y, 1200.], 1e-6), "no corner at ({x}, {y}, 1200)");
    }
    assert!(m.vertices.iter().all(|p| p[2] < 1200. + 1e-6), "{:?}", m.vertices);
}

#[test]
fn a_section_beyond_the_end_of_the_rail_is_refused_not_moved_onto_it() {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    let mut sections = square_at(&mut d, 0., 100.);
    sections.extend(square_at(&mut d, 2500., 50.));
    let before = d.clone();
    let e = d.add_swept_blend(&[r], &sections, false).unwrap_err();
    assert!(e.contains("500.0 mm off the rail"), "{e}");
    assert_eq!(d, before);
}

#[test]
fn an_end_section_at_a_turn_of_the_rail_is_read_square_to_the_piece_the_blend_runs_along() {
    // A rail that turns 120 degrees at (1000, 0, 0), on to (500, 866, 0).
    let at: [P3; 3] = [[0., 0., 0.], [1000., 0., 0.], [500., 866., 0.]];
    let way = unit(sub(at[2], at[1])).unwrap();
    // A square `2 half` across at `p`, square to the second leg.
    let square_to_leg_2 = |d: &mut Definition, p: P3, half: f64| {
        let corners: Vec<P3> = [(-half, -half), (half, -half), (half, half), (-half, half)]
            .iter()
            .map(|(x, z)| [p[0] + way[1] * x, p[1] - way[0] * x, p[2] + z])
            .collect();
        lines_through(d, &corners, true)
    };
    // The first section at the turn square to the second leg, which the blend runs along: it blends into the last, at its end.
    let mut d = Definition::default();
    let r = rail(&mut d, &at);
    let mut sections = square_to_leg_2(&mut d, at[1], 100.);
    sections.extend(square_to_leg_2(&mut d, at[2], 50.));
    let id = d.add_swept_blend(&[r], &sections, false).unwrap();
    close(mesh_of(&d, &id).signed_volume(), frustum(norm(sub(at[2], at[1])), 200. * 200., 100. * 100.));
    // Square to the first leg instead, it is refused: the blend runs on from it along the second.
    let mut d = Definition::default();
    let r = rail(&mut d, &at);
    let mut sections = square_at(&mut d, 1000., 100.);
    sections.extend(square_to_leg_2(&mut d, at[2], 50.));
    let e = d.add_swept_blend(&[r], &sections, false).unwrap_err();
    assert!(e.contains("at the turn of the rail at (1000, 0, 0)") && e.contains("before the turn"), "{e}");
    // The last section at the turn square to the second leg, while the blend runs into it along the first: refused too.
    let mut d = Definition::default();
    let r = rail(&mut d, &at);
    let mut sections = square_at(&mut d, 0., 100.);
    sections.extend(square_to_leg_2(&mut d, at[1], 50.));
    let e = d.add_swept_blend(&[r], &sections, false).unwrap_err();
    assert!(e.contains("at the turn of the rail at (1000, 0, 0)") && e.contains("after the turn"), "{e}");
}

#[test]
fn c_sections_drawn_from_different_corners_start_at_the_same_tip() {
    // A C opening along +y (the sections' x), 100 across and 200 up, its sides 10 thick, drawn from a corner of its back; and
    // one half its size drawn from its upper inner tip. Each is its own mirror image across the ray along x from the middle of
    // its area, which passes out through its opening without crossing it, so each starts at one of its two inner tips.
    let c: [(f64, f64); 8] = [(-50., -100.), (50., -100.), (50., -90.), (-40., -90.), (-40., 90.), (50., 90.), (50., 100.), (-50., 100.)];
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    let big: Vec<String> = c.iter().map(|(y, z)| d.add_point([0., *y, *z])).collect();
    let start = d.add_chain(&big, true).unwrap();
    let small: Vec<String> = (0..8).map(|k| c[(k + 5) % 8]).map(|(y, z)| d.add_point([2000., y / 2., z / 2.])).collect();
    let end = d.add_chain(&small, true).unwrap();
    let id = d.add_swept_blend(&[r], &[start, end], false).unwrap();
    let m = mesh_of(&d, &id);
    assert!(m.closed);
    // Tip to tip and corner to corner, each ring the C scaled about the rail: the frustum between the two.
    close(m.signed_volume(), frustum(2000., 3800., 950.));
    let at = |p: P3| m.vertices.iter().position(|v| norm(sub(*v, p)) < 1e-6).unwrap_or_else(|| panic!("no vertex at {p:?}"));
    for (y, z) in c {
        let (a, b) = (at([0., y, z]), at([2000., y / 2., z / 2.]));
        assert!(m.faces.iter().any(|f| f.contains(&a) && f.contains(&b)), "({y}, {z}) is not blended into its half");
    }
}

#[test]
fn a_rail_that_cant_be_swept_along_is_named_with_where_it_fails() {
    for (end, why) in [([500., 0., 0.], "turns back on itself"), ([0., 100., 0.], "turns too sharply to be mitred")] {
        let mut d = Definition::default();
        let r = rail(&mut d, &[[0., 0., 0.], [1000., 0., 0.], end]);
        let mut sections = square_at(&mut d, 0., 100.);
        sections.extend(square_at(&mut d, 1000., 50.));
        let e = d.add_swept_blend(&[r], &sections, false).unwrap_err();
        assert!(e.contains(&format!("The swept blend's rail {why} at (1000, 0, 0)")), "{e}");
    }
}

/// A family of one swept blend, `blend` (a void when `void`), along rail `path` and of `sections`, each one curve, named as
/// [`sweep_payloads`]'s family has them: a vertical line `rail` from (0, 0, 0) up to (0, 0, 2000), and closed polylines round
/// it, squares 200 across square to it, `s0` at its start, `s1` in its middle and `s2` at its end; `half`, one 100 across at its
/// start; `tilted`, one round its middle turned 30 degrees off square; `bow`, a bow tie at its end; `beyond`, a square 500 past
/// its end; `q0` to `q16`, seventeen small squares up it; and lines `e1` to `e4` round a rectangle beside it.
fn blend_family(path: &[&str], sections: &[String], void: bool) -> (&'static str, Value) {
    let mut d = Definition::default();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut drawn = |d: &mut Definition, name: &str, at: &[P3], closed: bool| {
        let points: Vec<String> = at.iter().map(|p| d.add_point(*p)).collect();
        let id = d.add_chain(&points, closed).unwrap();
        names.insert(name.to_string(), id);
    };
    drawn(&mut d, "rail", &[[0., 0., 0.], [0., 0., 2000.]], false);
    let square = |z: f64, half: f64| [[-half, -half, z], [half, -half, z], [half, half, z], [-half, half, z]];
    for (name, z, half) in [("s0", 0., 100.), ("s1", 1000., 100.), ("s2", 2000., 100.), ("half", 0., 50.), ("beyond", 2500., 100.)] {
        drawn(&mut d, name, &square(z, half), true);
    }
    let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    let tilted = [(-100., -100.), (100., -100.), (100., 100.), (-100., 100.)].map(|(x, y)| [x * c, y, 1000. + x * s]);
    drawn(&mut d, "tilted", &tilted, true);
    // Lopsided, so that it encloses an area and is refused for crossing itself.
    drawn(&mut d, "bow", &[[-100., -100., 2000.], [100., 100., 2000.], [100., -100., 2000.], [-100., 50., 2000.]], true);
    for k in 0..17 {
        drawn(&mut d, &format!("q{k}"), &square(100. * f64::from(k), 10.), true);
    }
    let corners: Vec<String> =
        [[500., -100., 0.], [500., 100., 0.], [500., 100., 2000.], [500., -100., 2000.]].iter().map(|p| d.add_point(*p)).collect();
    for k in 0..4 {
        let id = d.add_chain(&[corners[k].clone(), corners[(k + 1) % 4].clone()], false).unwrap();
        names.insert(format!("e{}", k + 1), id);
    }
    let id = |n: &str| names.get(n).cloned().unwrap_or_else(|| n.to_string());
    let operation = Operation::SweptBlend {
        path: Chain(path.iter().map(|n| id(n)).collect()),
        sections: sections.iter().map(|s| Chain(vec![id(s)])).collect(),
    };
    let appearance = Appearance { void, ..Appearance::default() };
    d.nodes.push(Node { id: "blend".into(), name: "Swept blend".into(), operation, appearance });
    ("family", json!({"name": "Hostile Blend", "types": {"A": {}}, "adaptive": d}))
}

/// The hostile sweep's swept blends (`tests::hostile_params_never_panic_or_break_the_model`), on a family of their own whose
/// sections are drawn square to the rail, so that each reaches the blend: one of three sections that builds, a void of two, then
/// seventeen sections, a closed rail of other curves, two sections at one point of the rail, one not square to it, a bow tie
/// and one beyond the rail's end, each refused where the blend is built.
pub(crate) fn sweep_payloads() -> Vec<(&'static str, Value)> {
    let of = |names: &[&str]| -> Vec<String> { names.iter().map(|n| n.to_string()).collect() };
    let seventeen: Vec<String> = (0..17).map(|k| format!("q{k}")).collect();
    vec![
        blend_family(&["rail"], &of(&["s0", "s1", "s2"]), false),
        blend_family(&["rail"], &of(&["s0", "s2"]), true),
        blend_family(&["rail"], &seventeen, false),
        blend_family(&["e1", "e2", "e3", "e4"], &of(&["s0", "s2"]), false),
        blend_family(&["rail"], &of(&["s0", "half", "s2"]), false),
        blend_family(&["rail"], &of(&["s0", "tilted", "s2"]), false),
        blend_family(&["rail"], &of(&["s0", "bow"]), false),
        blend_family(&["rail"], &of(&["s0", "beyond"]), false),
    ]
}

#[test]
fn the_hostile_sweeps_swept_blends_each_reach_the_blend() {
    let why = ["", "", "2 to 16", "open rail", "same point of the rail", "square to the rail", "cross", "off the rail"];
    let payloads = sweep_payloads();
    assert_eq!(payloads.len(), why.len());
    for ((command, params), why) in payloads.iter().zip(why) {
        assert_eq!(*command, "family");
        let d: Definition = serde_json::from_value(params["adaptive"].clone()).unwrap();
        d.check().unwrap();
        let r = evaluated(&d);
        if why.is_empty() {
            assert!(!r.failed(), "{:?}", r.diagnostics);
            assert!(matches!(r.values.get("blend"), Some(Evaluated::Form { .. })), "{:?}", r.values.get("blend"));
        } else {
            let found = r.diagnostics.iter().find(|g| g.node == "blend" && !g.warning);
            assert!(found.is_some_and(|g| g.message.contains(why)), "{why}: {:?}", r.diagnostics);
        }
    }
}

/// A square into an octagon along a straight rail, as the test of the two draws them.
fn into_an_octagon() -> Definition {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [2000., 0., 0.]]);
    let mut sections = square_at(&mut d, 0., 100.);
    let radius = 100. / 22.5f64.to_radians().cos();
    let corners: Vec<P3> =
        (0..8).map(|k| (112.5 - 45. * f64::from(k)).to_radians()).map(|a| [2000., radius * a.cos(), radius * a.sin()]).collect();
    sections.extend(lines_through(&mut d, &corners, true));
    d.add_swept_blend(&[r], &sections, false).unwrap();
    d
}

/// Three sections round a turn of a polyline rail: a square at its start, a smaller one at the turn square to the first leg, and
/// a rectangle at its end square to the second.
fn round_a_turn() -> Definition {
    let mut d = Definition::default();
    let r = rail(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1600., 800., 0.]]);
    let mut sections = square_at(&mut d, 0., 100.);
    sections.extend(square_at(&mut d, 1000., 50.));
    let across = [-0.8, 0.6, 0.];
    let corners: Vec<P3> = [(-120., -60.), (120., -60.), (120., 60.), (-120., 60.)]
        .iter()
        .map(|(x, z)| [1600. + across[0] * x, 800. + across[1] * x, *z])
        .collect();
    sections.extend(lines_through(&mut d, &corners, true));
    d.add_swept_blend(&[r], &sections, false).unwrap();
    d
}

#[test]
fn swept_blends_placed_in_a_project_build_and_look_right() {
    use crate::engine::Session;
    use crate::model::Element;
    let mut spline = Definition::default();
    let points: Vec<String> = [[0., 0., 0.], [1000., 300., 0.], [2000., 0., 0.]].iter().map(|p| spline.add_point(*p)).collect();
    let curve = spline.add_spline(&points, false).unwrap();
    let mut sections = Vec::new();
    for (at, heading, w, h) in [([0., 0., 0.], [1000., 600., 0.], 50., 30.), ([2000., 0., 0.], [1000., -600., 0.], 25., 15.)] {
        let t: P3 = unit(heading).unwrap();
        let corners: Vec<P3> = [(-w, -h), (w, -h), (w, h), (-w, h)].iter().map(|(x, z)| [at[0] - t[1] * x, at[1] + t[0] * x, *z]).collect();
        sections.extend(lines_through(&mut spline, &corners, true));
    }
    spline.add_swept_blend(&[curve], &sections, false).unwrap();
    let mut s = Session::new();
    for (k, (name, d)) in [("Octagon", into_an_octagon()), ("Spline", spline), ("Turn", round_a_turn())].into_iter().enumerate() {
        s.execute("family", &json!({"name": name, "types": {"A": {}}, "adaptive": d})).unwrap();
        s.execute("component", &json!({"family": name, "at": [0, 2500 * k]})).unwrap();
    }
    let mut built = 0;
    for (id, e) in s.model.elements.iter() {
        if let Element::Component(c) = e {
            let r = s.model.component_adaptive_evaluation(c).unwrap();
            assert!(!r.failed(), "{id}: {:?}", r.diagnostics);
            assert!(!s.model.component_pieces(c).is_empty(), "{id} builds nothing");
            built += 1;
        }
    }
    assert_eq!(built, 3);
    // As the agent docs say, look at it: BIMCRAFT_BLEND_DUMP=<folder> writes its pictures.
    if let Ok(dir) = std::env::var("BIMCRAFT_BLEND_DUMP") {
        std::fs::create_dir_all(&dir).unwrap();
        let look = crate::graphics::Look::of_3d(&s.model);
        for (name, azimuth, elevation) in [("south-east", 315.0, 25.0), ("north-west", 135.0, 30.0)] {
            let scene = crate::view3d::Scene::new(&s.model);
            let cam = scene.fit(azimuth, elevation, 1600, 1000);
            std::fs::write(format!("{dir}/swept-blends-{name}.png"), scene.render_in(&cam, &[], &look).png().unwrap()).unwrap();
        }
    }
}
