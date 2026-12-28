//! Forms test campaign (forms_extrude_tests): extrusions, and what Create Form makes of what is selected (2026-12-24, a build
//! of ca310c1eb). Each test builds its family in code and asserts what Revit does, or what the code's own docs promise
//! (docs/areas/adaptive-families.md, "Chains" and "Geometry and topology"); one that fails is a finding the fix makes pass.
//!
//! Revit's Create Form, with what is selected: one closed loop extrudes to a solid; two or more closed loops apart loft through
//! them, a solid, in the order picked; a closed loop and an open path sweep the loop along the path; one open curve extrudes to
//! a surface and two or more loft to one. A profile that crosses or touches itself is refused, saying so.

use super::*;

/// A rectangle 1000 by 800 on the level.
const RECT: [P3; 4] = [[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.], [0., 800., 0.]];

fn evaluated(d: &Definition) -> Evaluation {
    d.evaluate(&BTreeMap::new(), &d.preview)
}

/// Form `id` as `r` has it; `r` must not have failed.
fn form(r: &Evaluation, id: &str) -> Mesh {
    assert!(!r.failed(), "{:?}", r.diagnostics);
    match r.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) => mesh.clone(),
        other => panic!("`{id}` is no form: {other:?}"),
    }
}

fn mesh_of(d: &Definition, id: &str) -> Mesh {
    form(&evaluated(d), id)
}

/// Form `id`, a closed solid.
fn solid(d: &Definition, id: &str) -> Mesh {
    let m = mesh_of(d, id);
    assert!(m.closed, "`{id}` should be a closed solid");
    m
}

fn node<'a>(d: &'a Definition, id: &str) -> &'a Node {
    d.nodes.iter().find(|n| n.id == id).unwrap_or_else(|| panic!("no node `{id}`"))
}

fn points(d: &mut Definition, at: &[P3]) -> Vec<String> {
    at.iter().map(|p| d.add_point(*p)).collect()
}

/// A line from each of `at` to the next, the last back to the first.
fn lines_round(d: &mut Definition, at: &[P3]) -> Vec<String> {
    let p = points(d, at);
    (0..p.len()).map(|i| d.add_chain(&[p[i].clone(), p[(i + 1) % p.len()].clone()], false).unwrap()).collect()
}

/// A two-point spline from each of `at` to the next, the last back to the first, as his other family draws a loop's sides.
fn splines_round(d: &mut Definition, at: &[P3]) -> Vec<String> {
    let p = points(d, at);
    (0..p.len()).map(|i| d.add_spline(&[p[i].clone(), p[(i + 1) % p.len()].clone()], false).unwrap()).collect()
}

fn closed_polyline(d: &mut Definition, at: &[P3]) -> String {
    let p = points(d, at);
    d.add_chain(&p, true).unwrap()
}

fn closed_spline(d: &mut Definition, at: &[P3]) -> String {
    let p = points(d, at);
    d.add_spline(&p, true).unwrap()
}

fn line(d: &mut Definition, a: P3, b: P3) -> String {
    let p = points(d, &[a, b]);
    d.add_chain(&p, false).unwrap()
}

fn spline(d: &mut Definition, at: &[P3]) -> String {
    let p = points(d, at);
    d.add_spline(&p, false).unwrap()
}

/// `at` lifted `z`.
fn lifted(at: &[P3], z: f64) -> Vec<P3> {
    at.iter().map(|p| [p[0], p[1], p[2] + z]).collect()
}

/// Points `n` round a circle of `radius` about `centre` on the level.
fn circle(centre: P3, radius: f64, n: usize) -> Vec<P3> {
    (0..n)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            [centre[0] + radius * a.cos(), centre[1] + radius * a.sin(), centre[2]]
        })
        .collect()
}

/// Half the sum of each point crossed with the next, round to the first: the loop's vector area. Seen along any direction, the
/// area it encloses is this dotted with that direction, whatever the surface it bounds.
fn vector_area(at: &[P3]) -> P3 {
    let mut s = [0.; 3];
    for i in 0..at.len() {
        s = add(s, cross(at[i], at[(i + 1) % at.len()]));
    }
    mul(s, 0.5)
}

/// The area `at` encloses seen from above.
fn plan_area(at: &[P3]) -> f64 {
    vector_area(at)[2].abs()
}

/// The length of the polyline through `at`.
fn length(at: &[P3]) -> f64 {
    at.windows(2).map(|w| norm(sub(w[1], w[0]))).sum()
}

/// The curves `ids` joined, as a form is built of them: their points.
fn outline(d: &Definition, ids: &[String]) -> Vec<P3> {
    chain::join(ids, &evaluated(d)).unwrap().samples()
}

/// The volume a closed extrusion `m` of the curves `ids` should have: its base translated by the offset between its first point
/// and that point's copy (its vertices are the base's points, then their copies), so the base's vector area dotted with that
/// offset (Cavalieri), whether the base is flat or warped.
fn translated_volume(d: &Definition, ids: &[String], m: &Mesh) -> f64 {
    let base = outline(d, ids);
    let offset = sub(m.vertices[base.len()], m.vertices[0]);
    dot(vector_area(&base), offset).abs()
}

fn volume(m: &Mesh) -> f64 {
    m.signed_volume().abs()
}

/// `a` within a relative `tol` of `b`.
fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol * b.abs().max(1.), "{a} is not {b} (within {tol} of it)");
}

/// The lowest and highest Z of `m`'s vertices.
fn z_range(m: &Mesh) -> (f64, f64) {
    m.vertices.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[2]), hi.max(p[2])))
}

/// The volume of everything the family shows once its voids have cut its solids.
fn shown_volume(r: &Evaluation) -> f64 {
    r.pieces().iter().map(|p| p.tris.iter().map(|[a, b, c]| dot(*a, cross(*b, *c)) / 6.).sum::<f64>().abs()).sum()
}

/// Extrusion `id`'s depth set to `depth`, a formula of the family's parameters.
fn depth_formula(d: &mut Definition, id: &str, depth: &str) {
    match d.nodes.iter_mut().find(|n| n.id == id) {
        Some(Node { operation: Operation::Extrude { distance, .. }, .. }) => *distance = Expr::Formula(depth.into()),
        _ => panic!("`{id}` is no extrusion"),
    }
}

fn values(pairs: &[(&str, f64)]) -> BTreeMap<String, Val> {
    pairs.iter().map(|(k, v)| (k.to_string(), Val::Number(*v))).collect()
}

/// `at` turned `degrees` about Z, then moved `by`.
fn turned(at: &[P3], degrees: f64, by: P3) -> Vec<P3> {
    let (s, c) = degrees.to_radians().sin_cos();
    at.iter().map(|p| [p[0] * c - p[1] * s + by[0], p[0] * s + p[1] * c + by[1], p[2] + by[2]]).collect()
}

/// `at` tilted `degrees` about X: what was north rises.
fn tilted(at: &[P3], degrees: f64) -> Vec<P3> {
    let (s, c) = degrees.to_radians().sin_cos();
    at.iter().map(|p| [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c]).collect()
}

// --- Create Form: what it makes of what is selected ---------------------------------------------------------------------

#[test]
fn create_form_of_one_closed_polyline_is_a_solid_extrusion() {
    let mut d = Definition::default();
    let outline = closed_polyline(&mut d, &RECT);
    let form = d.create_form(std::slice::from_ref(&outline), 300., false).unwrap();
    let n = node(&d, &form);
    assert!(matches!(&n.operation, Operation::Extrude { chain, .. } if chain.ids() == std::slice::from_ref(&outline)));
    assert_eq!(n.name, "Extrusion");
    near(volume(&solid(&d, &form)), 1000. * 800. * 300., 1e-9);
}

#[test]
fn create_form_of_one_closed_spline_is_a_solid_extrusion() {
    let mut d = Definition::default();
    let round = closed_spline(&mut d, &circle([0., 0., 0.], 500., 6));
    let form = d.create_form(std::slice::from_ref(&round), 250., false).unwrap();
    assert!(matches!(&node(&d, &form).operation, Operation::Extrude { .. }));
    let m = solid(&d, &form);
    let area = plan_area(&outline(&d, std::slice::from_ref(&round)));
    // A spline through six points of a circle runs a little inside it between them: about 3% less than the circle.
    near(area, std::f64::consts::PI * 500. * 500., 0.05);
    near(volume(&m), area * 250., 1e-6);
}

#[test]
fn create_form_void_of_two_loops_apart_is_a_void_loft() {
    let mut d = Definition::default();
    let low = lines_round(&mut d, &RECT);
    let high = lines_round(&mut d, &lifted(&RECT, 1000.));
    let picked: Vec<String> = low.iter().chain(&high).cloned().collect();
    let form = d.create_form(&picked, 300., true).unwrap();
    let n = node(&d, &form);
    assert_eq!(n.name, "Void loft");
    assert!(n.appearance.void);
    assert!(matches!(&n.operation, Operation::Loft { .. }));
}

#[test]
fn create_form_of_nothing_or_of_what_is_no_curve_is_refused_saying_what_to_select() {
    let mut d = Definition::default();
    let p = points(&mut d, &RECT);
    let before = d.clone();
    let e = d.create_form(&[], 300., false).unwrap_err();
    assert!(e.contains("Select"), "{e}");
    let e = d.create_form(&p[..1], 300., false).unwrap_err();
    assert!(e.contains("Select"), "{e}");
    let e = d.create_form(&["nothing".to_string()], 300., false).unwrap_err();
    assert!(e.contains("Select"), "{e}");
    assert_eq!(d, before);
}

#[test]
fn create_form_of_two_loops_apart_is_a_solid_loft_in_the_order_picked() {
    let mut d = Definition::default();
    let low = lines_round(&mut d, &RECT);
    let high = lines_round(&mut d, &lifted(&RECT, 1000.));
    // The top picked first: the loft runs from it.
    let picked: Vec<String> = high.iter().chain(&low).cloned().collect();
    let form = d.create_form(&picked, 300., false).unwrap();
    let n = node(&d, &form);
    assert_eq!(n.name, "Loft");
    let Operation::Loft { profiles } = &n.operation else { panic!("{:?}", n.operation) };
    assert_eq!(profiles, &vec![Chain(high.clone()), Chain(low.clone())]);
    near(volume(&solid(&d, &form)), 1000. * 800. * 1000., 1e-6);
}

#[test]
fn create_form_of_three_loops_lofts_through_all_three() {
    let mut d = Definition::default();
    let loops: Vec<Vec<String>> = [0., 500., 1000.].iter().map(|z| lines_round(&mut d, &lifted(&RECT, *z))).collect();
    let picked: Vec<String> = loops.concat();
    let form = d.create_form(&picked, 300., false).unwrap();
    let Operation::Loft { profiles } = &node(&d, &form).operation else { panic!("a loft") };
    assert_eq!(profiles.len(), 3);
    let m = solid(&d, &form);
    near(volume(&m), 1000. * 800. * 1000., 1e-6);
    assert!(m.vertices.iter().any(|p| (p[2] - 500.).abs() < 1e-9), "through the middle loop");
}

/// A section 1000 wide and 500 high drawn upright across the start of a rail 2000 long running north: (section, rail).
fn section_and_rail(d: &mut Definition) -> (String, String) {
    let section = closed_polyline(d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 0., 500.], [0., 0., 500.]]);
    let rail = line(d, [500., 0., 250.], [500., 2000., 250.]);
    (section, rail)
}

#[test]
fn create_form_of_a_closed_loop_and_an_open_path_sweeps_the_loop_along_the_path() {
    let mut d = Definition::default();
    let (section, rail) = section_and_rail(&mut d);
    let form = d
        .create_form(&[section.clone(), rail.clone()], 300., false)
        .unwrap_or_else(|e| panic!("Revit sweeps a closed loop along an open path selected with it: {e}"));
    match &node(&d, &form).operation {
        Operation::Sweep { path, section: Some(s), .. } => {
            assert_eq!(path.ids(), std::slice::from_ref(&rail));
            assert_eq!(s.ids(), std::slice::from_ref(&section));
        }
        other => panic!("a sweep, not {other:?}"),
    }
    near(volume(&solid(&d, &form)), 1000. * 500. * 2000., 1e-6);
}

#[test]
fn create_form_of_a_path_of_lines_picked_before_its_loop_of_lines_sweeps_as_well() {
    let mut d = Definition::default();
    let section = lines_round(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 0., 500.], [0., 0., 500.]]);
    let p = points(&mut d, &[[500., 0., 250.], [500., 1000., 250.], [500., 2000., 250.]]);
    let rail = vec![d.add_chain(&p[..2], false).unwrap(), d.add_chain(&p[1..], false).unwrap()];
    let picked: Vec<String> = rail.iter().chain(&section).cloned().collect();
    let form = d.create_form(&picked, 300., false).unwrap_or_else(|e| panic!("Revit sweeps the loop along the path: {e}"));
    assert!(matches!(&node(&d, &form).operation, Operation::Sweep { section: Some(_), .. }), "{:?}", node(&d, &form).operation);
    near(volume(&solid(&d, &form)), 1000. * 500. * 2000., 1e-6);
}

#[test]
fn create_form_of_one_open_line_extrudes_it_to_a_surface() {
    let mut d = Definition::default();
    let l = line(&mut d, [0., 0., 0.], [1000., 0., 0.]);
    let form = d
        .create_form(std::slice::from_ref(&l), 300., false)
        .unwrap_or_else(|e| panic!("Revit's Create Form extrudes one open curve to a surface: {e}"));
    let m = mesh_of(&d, &form);
    assert!(!m.closed);
    near(m.area(), 1000. * 300., 1e-9);
}

#[test]
fn create_form_of_one_open_spline_extrudes_it_to_a_surface() {
    let mut d = Definition::default();
    let s = spline(&mut d, &[[0., 0., 0.], [500., 400., 0.], [1000., 0., 0.]]);
    let form = d
        .create_form(std::slice::from_ref(&s), 300., false)
        .unwrap_or_else(|e| panic!("Revit's Create Form extrudes one open curve to a surface: {e}"));
    let m = mesh_of(&d, &form);
    assert!(!m.closed);
    near(m.area(), length(&outline(&d, std::slice::from_ref(&s))) * 300., 1e-6);
}

#[test]
fn create_form_of_an_open_chain_of_lines_extrudes_it_to_a_surface() {
    let mut d = Definition::default();
    let p = points(&mut d, &RECT[..3]);
    let l = vec![d.add_chain(&p[..2], false).unwrap(), d.add_chain(&p[1..], false).unwrap()];
    let form = d.create_form(&l, 300., false).unwrap();
    assert!(matches!(&node(&d, &form).operation, Operation::Extrude { .. }));
    let m = mesh_of(&d, &form);
    assert!(!m.closed);
    near(m.area(), (1000. + 800.) * 300., 1e-9);
}

#[test]
fn create_form_of_two_open_curves_lofts_a_surface_between_them() {
    let mut d = Definition::default();
    let a = line(&mut d, [0., 0., 0.], [1000., 0., 0.]);
    let b = line(&mut d, [0., 1000., 300.], [1000., 1000., 300.]);
    let form = d.create_form(&[a, b], 300., false).unwrap();
    assert!(matches!(&node(&d, &form).operation, Operation::Loft { .. }));
    let m = mesh_of(&d, &form);
    assert!(!m.closed);
    near(m.area(), 1000. * (1000f64 * 1000. + 300. * 300.).sqrt(), 1e-9);
}

#[test]
fn create_form_void_of_one_loop_is_a_void_extrusion() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &RECT);
    let form = d.create_form(&l, 300., true).unwrap();
    let n = node(&d, &form);
    assert_eq!(n.name, "Void extrusion");
    assert!(n.appearance.void);
    assert!(matches!(&n.operation, Operation::Extrude { .. }));
    near(volume(&solid(&d, &form)), 1000. * 800. * 300., 1e-9);
}

#[test]
fn create_form_with_a_negative_depth_extrudes_the_loop_the_other_way() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &RECT);
    let form = d.create_form(&l, -300., false).unwrap();
    let m = solid(&d, &form);
    let (lo, hi) = z_range(&m);
    assert!((lo + 300.).abs() < 1e-9 && hi.abs() < 1e-9, "down from the level: {lo} to {hi}");
    near(volume(&m), 1000. * 800. * 300., 1e-9);
}

// --- One closed loop of one to six curves --------------------------------------------------------------------------------

#[test]
fn a_closed_polyline_triangle_extrudes_to_a_prism() {
    let mut d = Definition::default();
    let t = closed_polyline(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [0., 600., 0.]]);
    let made = d.add_extrusion(std::slice::from_ref(&t), 200., false).unwrap();
    near(volume(&solid(&d, &made[0])), 0.5 * 1000. * 600. * 200., 1e-9);
}

#[test]
fn a_closed_spline_extrudes_to_its_outline_times_the_depth() {
    let mut d = Definition::default();
    let s = closed_spline(&mut d, &RECT);
    let made = d.add_extrusion(std::slice::from_ref(&s), 200., false).unwrap();
    let m = solid(&d, &made[0]);
    let area = plan_area(&outline(&d, std::slice::from_ref(&s)));
    assert!(area > 1000. * 800., "a closed spline through a rectangle's corners bulges out of it: {area}");
    near(volume(&m), area * 200., 1e-6);
}

#[test]
fn two_splines_closing_a_lens_extrude_to_a_solid() {
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [500., 300., 0.], [1000., 0., 0.], [500., -300., 0.]]);
    let a = d.add_spline(&p[..3], false).unwrap();
    let b = d.add_spline(&[p[2].clone(), p[3].clone(), p[0].clone()], false).unwrap();
    let made = d.add_extrusion(&[a, b], 200., false).unwrap();
    assert_eq!(made.len(), 1, "one loop");
    // A spline through three points is the parabola through them: each half of the lens two thirds of its box.
    near(volume(&solid(&d, &made[0])), 2. * (2. / 3.) * 1000. * 300. * 200., 0.01);
}

#[test]
fn a_line_and_a_spline_closing_a_d_extrude_to_a_solid() {
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [500., 400., 0.]]);
    let base = d.add_chain(&p[..2], false).unwrap();
    let arch = d.add_spline(&[p[1].clone(), p[2].clone(), p[0].clone()], false).unwrap();
    let made = d.add_extrusion(&[base, arch], 200., false).unwrap();
    assert_eq!(made.len(), 1);
    near(volume(&solid(&d, &made[0])), (2. / 3.) * 1000. * 400. * 200., 0.01);
}

#[test]
fn three_lines_round_a_triangle_extrude_to_a_prism() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [0., 600., 0.]]);
    let made = d.add_extrusion(&l, 200., false).unwrap();
    near(volume(&solid(&d, &made[0])), 0.5 * 1000. * 600. * 200., 1e-9);
}

#[test]
fn two_lines_and_two_splines_round_a_loop_extrude_to_a_solid() {
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [500., -200., 0.], [1000., 0., 0.], [1000., 1000., 0.], [500., 1200., 0.], [0., 1000., 0.]]);
    let curves = vec![
        d.add_spline(&p[0..3], false).unwrap(),
        d.add_chain(&p[2..4], false).unwrap(),
        d.add_spline(&p[3..6], false).unwrap(),
        d.add_chain(&[p[5].clone(), p[0].clone()], false).unwrap(),
    ];
    let made = d.add_extrusion(&curves, 200., false).unwrap();
    // The square and the two parabolic bulges.
    near(volume(&solid(&d, &made[0])), (1000. * 1000. + 2. * (2. / 3.) * 1000. * 200.) * 200., 0.01);
}

#[test]
fn four_two_point_splines_round_a_rectangle_extrude_as_four_lines_do() {
    let mut s = Definition::default();
    let sides = splines_round(&mut s, &RECT);
    let made = s.add_extrusion(&sides, 200., false).unwrap();
    near(volume(&solid(&s, &made[0])), 1000. * 800. * 200., 1e-9);
}

#[test]
fn four_two_point_splines_round_a_turned_rectangle_extrude_to_a_box() {
    // His loops are drawn so; a rectangle turned in plan puts each side's points off the axes.
    let mut d = Definition::default();
    let sides = splines_round(&mut d, &turned(&RECT, 30., [300., 200., 0.]));
    let made = d.add_extrusion(&sides, 200., false).unwrap_or_else(|e| panic!("a box: {e}"));
    near(volume(&solid(&d, &made[0])), 1000. * 800. * 200., 1e-6);
}

#[test]
fn four_two_point_splines_round_a_tilted_rectangle_extrude_to_a_box() {
    let mut d = Definition::default();
    let sides = splines_round(&mut d, &tilted(&RECT, 30.));
    let made = d.add_extrusion(&sides, 200., false).unwrap_or_else(|e| panic!("a box: {e}"));
    near(volume(&solid(&d, &made[0])), 1000. * 800. * 200., 1e-6);
}

#[test]
fn four_two_point_splines_round_an_upright_rectangle_extrude_to_a_box() {
    let mut d = Definition::default();
    let sides = splines_round(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 0., 800.], [0., 0., 800.]]);
    let made = d.add_extrusion(&sides, 200., false).unwrap_or_else(|e| panic!("a box: {e}"));
    near(volume(&solid(&d, &made[0])), 1000. * 800. * 200., 1e-6);
}

/// The triangles of `faces` over `at` that have no area.
fn flat_triangles(at: &[P3], faces: &[[usize; 3]]) -> Vec<[usize; 3]> {
    faces.iter().copied().filter(|[a, b, c]| norm(cross(sub(at[*b], at[*a]), sub(at[*c], at[*a]))) < 1e-8).collect()
}

#[test]
fn a_flat_loop_with_points_along_its_sides_is_capped_with_no_triangle_of_no_area() {
    // What an extrusion's cap is cut from: the tilted rectangle's four two-point splines joined, nine points a side in a line.
    let mut d = Definition::default();
    let sides = splines_round(&mut d, &tilted(&RECT, 30.));
    let rim = outline(&d, &sides);
    assert_eq!(rim.len(), 32);
    let faces = super::geometry::cap(&rim).unwrap_or_else(|e| panic!("a flat rectangle is capped: {e}"));
    assert_eq!(faces.len(), rim.len() - 2);
    let flat = flat_triangles(&rim, &faces);
    assert!(flat.is_empty(), "{} of {} triangles have no area: {flat:?}", flat.len(), faces.len());
}

#[test]
fn a_closed_polyline_with_a_point_along_a_side_extrudes_to_the_same_box() {
    let mut d = Definition::default();
    let with_midpoint = [[0., 0., 0.], [500., 0., 0.], [1000., 0., 0.], [1000., 800., 0.], [0., 800., 0.]];
    let level = closed_polyline(&mut d, &with_midpoint);
    let made = d.add_extrusion(std::slice::from_ref(&level), 200., false).unwrap_or_else(|e| panic!("a box: {e}"));
    near(volume(&solid(&d, &made[0])), 1000. * 800. * 200., 1e-9);
    for degrees in [10., 30., 45., 60., 80.] {
        let mut d = Definition::default();
        let outline = closed_polyline(&mut d, &tilted(&with_midpoint, degrees));
        let made =
            d.add_extrusion(std::slice::from_ref(&outline), 200., false).unwrap_or_else(|e| panic!("a box, tilted {degrees}: {e}"));
        near(volume(&solid(&d, &made[0])), 1000. * 800. * 200., 1e-6);
    }
}

#[test]
fn a_loop_whose_lines_were_drawn_in_mixed_directions_extrudes_as_one_drawn_round() {
    let mut d = Definition::default();
    let p = points(&mut d, &RECT);
    // The second and the fourth drawn against the way round.
    let l = vec![
        d.add_chain(&[p[0].clone(), p[1].clone()], false).unwrap(),
        d.add_chain(&[p[2].clone(), p[1].clone()], false).unwrap(),
        d.add_chain(&[p[2].clone(), p[3].clone()], false).unwrap(),
        d.add_chain(&[p[0].clone(), p[3].clone()], false).unwrap(),
    ];
    // Picked in any order, too.
    let picked = vec![l[2].clone(), l[0].clone(), l[3].clone(), l[1].clone()];
    let made = d.add_extrusion(&picked, 200., false).unwrap();
    assert_eq!(made.len(), 1);
    let m = solid(&d, &made[0]);
    near(volume(&m), 1000. * 800. * 200., 1e-9);
    assert!((z_range(&m).1 - 200.).abs() < 1e-9, "up from the level");
}

#[test]
fn five_lines_round_a_pentagon_extrude_to_a_prism() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &circle([0., 0., 0.], 500., 5));
    let made = d.add_extrusion(&l, 200., false).unwrap();
    let area = 2.5 * 500. * 500. * 72f64.to_radians().sin();
    near(volume(&solid(&d, &made[0])), area * 200., 1e-9);
}

#[test]
fn six_curves_of_every_kind_round_a_loop_extrude_to_a_solid() {
    let mut d = Definition::default();
    let at = [
        [0., 0., 0.],      // a
        [1000., 0., 0.],   // b
        [1500., 500., 0.], // c
        [1300., 800., 0.],
        [1000., 1000., 0.], // d
        [500., 1150., 0.],
        [0., 1000., 0.], // e
        [-150., 950., 0.],
        [-300., 700., 0.],
        [-300., 500., 0.], // f
    ];
    let p = points(&mut d, &at);
    let bezier = d.fresh_id("bezier");
    d.nodes.push(Node {
        id: bezier.clone(),
        name: "Bezier".into(),
        operation: Operation::Bezier { points: [p[6].clone(), p[7].clone(), p[8].clone(), p[9].clone()] },
        appearance: Appearance::default(),
    });
    let curves = vec![
        d.add_spline(&p[0..2], false).unwrap(),                     // a to b, a two-point spline
        d.add_chain(&p[1..3], false).unwrap(),                      // b to c, a line
        d.add_chain(&p[2..5], false).unwrap(),                      // c to d, a polyline
        d.add_spline(&p[4..7], false).unwrap(),                     // d to e, a spline
        bezier,                                                     // e to f
        d.add_chain(&[p[9].clone(), p[0].clone()], false).unwrap(), // f to a, a line
    ];
    let made = d.add_extrusion(&curves, 200., false).unwrap_or_else(|e| panic!("one solid: {e}"));
    assert_eq!(made.len(), 1);
    let m = solid(&d, &made[0]);
    near(volume(&m), plan_area(&outline(&d, &curves)) * 200., 1e-6);
}

#[test]
fn a_loop_on_an_upright_plane_extrudes_square_to_it() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 0., 800.], [0., 0., 800.]]);
    let made = d.add_extrusion(&l, 200., false).unwrap();
    let m = solid(&d, &made[0]);
    let ys: Vec<f64> = m.vertices.iter().map(|p| p[1]).collect();
    assert!(ys.iter().all(|y| y.abs() < 1e-9 || (y.abs() - 200.).abs() < 1e-9), "along Y: {ys:?}");
    near(volume(&m), 1000. * 800. * 200., 1e-9);
}

#[test]
fn a_tilted_loop_of_lines_extrudes_square_to_its_plane() {
    let mut d = Definition::default();
    let at = tilted(&RECT, 30.);
    let l = lines_round(&mut d, &at);
    let made = d.add_extrusion(&l, 200., false).unwrap();
    let m = solid(&d, &made[0]);
    let normal = [0., -30f64.to_radians().sin(), 30f64.to_radians().cos()];
    for i in 0..4 {
        let offset = sub(m.vertices[4 + i], m.vertices[i]);
        assert!((dot(offset, normal).abs() - 200.).abs() < 1e-6 && norm(offset) - 200. < 1e-6, "square to the loop: {offset:?}");
    }
    near(volume(&m), 1000. * 800. * 200., 1e-9);
}

// --- Loops that aren't flat ----------------------------------------------------------------------------------------------

#[test]
fn a_warped_loop_of_four_lines_extrudes_to_a_closed_solid_with_curved_caps() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 1000., 300.], [0., 1000., 0.]]);
    let made = d.add_extrusion(&l, 100., false).unwrap();
    let m = solid(&d, &made[0]);
    // Each cap the surface its corners span, cut 8 by 8 (docs: Geometry and topology).
    assert!(m.faces.len() >= 2 * 2 * 8 * 8, "{} faces", m.faces.len());
    near(volume(&m), translated_volume(&d, &l, &m), 1e-6);
}

#[test]
fn a_closed_spline_that_isnt_flat_extrudes_to_a_solid() {
    let mut d = Definition::default();
    let s = closed_spline(&mut d, &[[0., 0., 0.], [1000., 0., 300.], [1000., 1000., 0.], [0., 1000., 300.]]);
    let ids = std::slice::from_ref(&s);
    let made = d.add_extrusion(ids, 100., false).unwrap_or_else(|e| panic!("a solid: {e}"));
    let m = solid(&d, &made[0]);
    near(volume(&m), translated_volume(&d, ids, &m), 1e-6);
}

#[test]
fn six_lines_round_a_warped_six_point_border_extrude_to_a_solid() {
    let mut d = Definition::default();
    let l = lines_round(
        &mut d,
        &[[0., 0., 0.], [1200., 0., 200.], [2400., 0., 0.], [2400., 1200., 0.], [1200., 1200., -200.], [0., 1200., 0.]],
    );
    let made = d.add_extrusion(&l, 100., false).unwrap_or_else(|e| panic!("a solid: {e}"));
    let m = solid(&d, &made[0]);
    near(volume(&m), translated_volume(&d, &l, &m), 1e-6);
}

/// One of his thin strips without the family round it: the spline through three upper points, 25 mm up, the one through three
/// lower points, 10 mm up, and a short piece at each end (two-point splines, or lines), the row bowing in plan 150 mm one way
/// and 60 the other, so the strip stands upright, 15 mm high, and isn't flat.
fn strip(d: &mut Definition, ends_as_lines: bool) -> Vec<String> {
    let row = [[0., 0.], [1200., 150.], [2400., -60.]];
    let lo = points(d, &row.map(|[x, y]| [x, y, 10.]));
    let hi = points(d, &row.map(|[x, y]| [x, y, 25.]));
    let mut piece = |a: &String, b: &String| {
        let ends = [a.clone(), b.clone()];
        if ends_as_lines { d.add_chain(&ends, false).unwrap() } else { d.add_spline(&ends, false).unwrap() }
    };
    let last = piece(&hi[2], &lo[2]);
    let first = piece(&lo[0], &hi[0]);
    let upper = d.add_spline(&hi, false).unwrap();
    let lower = d.add_spline(&lo, false).unwrap();
    vec![upper, last, lower, first]
}

/// Strip `ids` extruded 100 mm: a solid whose volume is the strip seen square to the way it went (about 2400 by 15) times 100.
fn strip_extrudes(ends_as_lines: bool) {
    let mut d = Definition::default();
    let ids = strip(&mut d, ends_as_lines);
    let seen = norm(vector_area(&outline(&d, &ids)));
    near(seen, 2400. * 15., 0.05);
    let made = d
        .add_extrusion(&ids, 100., false)
        .unwrap_or_else(|e| panic!("a thin upright strip, simple seen from its side, extrudes to a solid: {e}"));
    let m = solid(&d, &made[0]);
    near(volume(&m), translated_volume(&d, &ids, &m), 1e-6);
    assert!(volume(&m) > 0.9 * 2400. * 15. * 100., "{}", volume(&m));
}

#[test]
fn his_thin_upright_strip_bowed_in_plan_extrudes_to_a_solid() {
    strip_extrudes(false);
}

#[test]
fn his_thin_upright_strip_with_lines_at_its_ends_extrudes_to_a_solid() {
    strip_extrudes(true);
}

// --- Open curves: surfaces -----------------------------------------------------------------------------------------------

#[test]
fn an_open_spline_extrudes_to_a_surface_square_to_the_plane_it_bends_in() {
    let mut d = Definition::default();
    let s = spline(&mut d, &[[0., 0., 0.], [500., 400., 0.], [1000., 0., 0.]]);
    let made = d.add_extrusion(std::slice::from_ref(&s), 300., false).unwrap();
    let m = mesh_of(&d, &made[0]);
    assert!(!m.closed);
    assert!(m.vertices.iter().all(|p| p[2].abs() < 1e-9 || (p[2].abs() - 300.).abs() < 1e-9), "up or down, square to the level");
    near(m.area(), length(&outline(&d, std::slice::from_ref(&s))) * 300., 1e-6);
}

#[test]
fn an_open_chain_of_a_line_and_a_spline_extrudes_to_one_surface() {
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1300., 300., 0.], [1000., 600., 0.]]);
    let curves = vec![d.add_chain(&p[..2], false).unwrap(), d.add_spline(&p[1..], false).unwrap()];
    let made = d.add_extrusion(&curves, 300., false).unwrap();
    assert_eq!(made.len(), 1, "one run");
    let m = mesh_of(&d, &made[0]);
    assert!(!m.closed);
    near(m.area(), length(&outline(&d, &curves)) * 300., 1e-6);
}

#[test]
fn an_open_chain_that_isnt_flat_extrudes_every_point_by_one_offset() {
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 1000., 0.], [1000., 1000., 1000.]]);
    let curves: Vec<String> = (0..3).map(|i| d.add_chain(&p[i..i + 2], false).unwrap()).collect();
    let made = d.add_extrusion(&curves, 300., false).unwrap_or_else(|e| panic!("a surface: {e}"));
    let m = mesh_of(&d, &made[0]);
    assert!(!m.closed);
    assert_eq!(m.vertices.len(), 8);
    assert_eq!(m.faces.len(), 6, "two triangles a segment");
    let offset = sub(m.vertices[4], m.vertices[0]);
    assert!((norm(offset) - 300.).abs() < 1e-6, "{offset:?}");
    for i in 0..4 {
        assert!(norm(sub(sub(m.vertices[4 + i], m.vertices[i]), offset)) < 1e-6, "one offset for every point");
    }
}

// --- Several runs at once ------------------------------------------------------------------------------------------------

#[test]
fn three_loops_selected_together_make_three_extrusions_in_the_order_picked() {
    let mut d = Definition::default();
    let square = lines_round(&mut d, &RECT);
    let triangle = lines_round(&mut d, &[[3000., 0., 0.], [4000., 0., 0.], [3000., 600., 0.]]);
    let round = closed_spline(&mut d, &circle([6000., 0., 0.], 500., 6));
    // The spline first, then the triangle's lines, then the square's.
    let picked: Vec<String> = std::iter::once(round.clone()).chain(triangle.iter().cloned()).chain(square.iter().cloned()).collect();
    let made = d.add_extrusion(&picked, 200., false).unwrap();
    assert_eq!(made.len(), 3);
    let chains: Vec<Vec<String>> = made
        .iter()
        .map(|id| match &node(&d, id).operation {
            Operation::Extrude { chain, .. } => chain.ids().to_vec(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(chains, vec![vec![round.clone()], triangle.clone(), square.clone()]);
    near(volume(&solid(&d, &made[1])), 0.5 * 1000. * 600. * 200., 1e-9);
    near(volume(&solid(&d, &made[2])), 1000. * 800. * 200., 1e-9);
    near(volume(&solid(&d, &made[0])), plan_area(&outline(&d, std::slice::from_ref(&round))) * 200., 1e-6);
}

#[test]
fn a_loop_and_an_open_chain_selected_together_make_a_solid_and_a_surface() {
    let mut d = Definition::default();
    let square = lines_round(&mut d, &RECT);
    let open = line(&mut d, [3000., 0., 0.], [4000., 0., 0.]);
    let picked: Vec<String> = square.iter().cloned().chain([open]).collect();
    let made = d.add_extrusion(&picked, 200., false).unwrap();
    assert_eq!(made.len(), 2);
    assert!(mesh_of(&d, &made[0]).closed);
    let surface = mesh_of(&d, &made[1]);
    assert!(!surface.closed);
    near(surface.area(), 1000. * 200., 1e-9);
}

#[test]
fn a_void_of_a_loop_and_an_open_chain_is_refused_and_nothing_is_made() {
    let mut d = Definition::default();
    let square = lines_round(&mut d, &RECT);
    let open = line(&mut d, [3000., 0., 0.], [4000., 0., 0.]);
    let picked: Vec<String> = square.iter().cloned().chain([open]).collect();
    let before = d.clone();
    let e = d.add_extrusion(&picked, 200., true).unwrap_err();
    assert!(e.contains("void") && e.contains("close"), "{e}");
    assert_eq!(d, before);
}

// --- Loops that cross or touch themselves --------------------------------------------------------------------------------

/// Refused, saying the profile crosses itself, and the family as it was.
fn refused_as_crossing(d: &mut Definition, curves: &[String]) {
    let before = d.clone();
    let e = d.add_extrusion(curves, 200., false).expect_err("a profile that crosses or touches itself makes no form");
    assert!(e.contains("self-intersect") || e.contains("itself"), "{e}");
    assert_eq!(*d, before, "nothing made");
}

#[test]
fn a_loop_that_doubles_back_along_itself_is_refused_saying_it_crosses_itself() {
    let mut d = Definition::default();
    // Round the rectangle, then down past its first corner and back up to it.
    let l = lines_round(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.], [0., 800., 0.], [0., -300., 0.]]);
    refused_as_crossing(&mut d, &l);
}

#[test]
fn a_loop_that_touches_itself_at_a_point_is_refused_saying_so() {
    let mut d = Definition::default();
    // Its fourth point lies on its first side.
    let outline = closed_polyline(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 1000., 0.], [500., 0., 0.], [0., 1000., 0.]]);
    refused_as_crossing(&mut d, &[outline]);
}

#[test]
fn a_closed_spline_that_crosses_itself_is_refused_saying_so() {
    let mut d = Definition::default();
    let bow_tie = closed_spline(&mut d, &[[0., 0., 0.], [1000., 1000., 0.], [1000., 0., 0.], [0., 1000., 0.]]);
    refused_as_crossing(&mut d, &[bow_tie]);
}

#[test]
fn a_closed_spline_that_crosses_itself_with_unequal_lobes_is_refused_saying_so() {
    // As the bow tie, one lobe three times the other, so the two don't cancel seen square to it.
    let mut d = Definition::default();
    let bow_tie = closed_spline(&mut d, &[[0., 0., 0.], [1000., 300., 0.], [1000., 0., 0.], [0., 900., 0.]]);
    refused_as_crossing(&mut d, &[bow_tie]);
}

#[test]
fn a_bow_tie_of_four_lines_is_refused_saying_it_crosses_itself() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &[[0., 0., 0.], [1000., 1000., 0.], [1000., 0., 0.], [0., 1000., 0.]]);
    refused_as_crossing(&mut d, &l);
}

#[test]
fn two_squares_of_lines_that_share_a_corner_are_refused_saying_where_they_branch() {
    let mut d = Definition::default();
    let p = points(
        &mut d,
        &[[0., 0., 0.], [1000., 0., 0.], [1000., 1000., 0.], [0., 1000., 0.], [2000., 1000., 0.], [2000., 2000., 0.], [1000., 2000., 0.]],
    );
    let round = |d: &mut Definition, ids: [usize; 4]| -> Vec<String> {
        (0..4).map(|i| d.add_chain(&[p[ids[i]].clone(), p[ids[(i + 1) % 4]].clone()], false).unwrap()).collect()
    };
    let mut curves = round(&mut d, [0, 1, 2, 3]);
    curves.extend(round(&mut d, [2, 4, 5, 6]));
    let before = d.clone();
    let e = d.add_extrusion(&curves, 200., false).expect_err("four lines meet at the corner the squares share");
    assert!(e.contains("branch") && e.contains("(1000, 1000, 0)"), "{e}");
    assert_eq!(d, before);
}

#[test]
fn a_loop_smaller_than_the_joining_tolerance_is_refused_and_nothing_is_made() {
    let mut d = Definition::default();
    let s = 0.004;
    let l = lines_round(&mut d, &[[0., 0., 0.], [s, 0., 0.], [s, s, 0.], [0., s, 0.]]);
    let before = d.clone();
    assert!(d.add_extrusion(&l, 100., false).is_err());
    assert_eq!(d, before);
}

#[test]
fn two_lines_between_the_same_two_points_enclose_nothing_and_are_refused() {
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.]]);
    let there = d.add_chain(&p, false).unwrap();
    let back = d.add_chain(&[p[1].clone(), p[0].clone()], false).unwrap();
    let before = d.clone();
    let e = d.add_extrusion(&[there, back], 200., false).unwrap_err();
    assert!(e.contains("enclose nothing"), "{e}");
    assert_eq!(d, before);
}

// --- Sizes ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_loop_two_millimetres_across_extrudes_to_a_tiny_solid() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &[[0., 0., 0.], [2., 0., 0.], [2., 2., 0.], [0., 2., 0.]]);
    let made = d.add_extrusion(&l, 2., false).unwrap();
    near(volume(&solid(&d, &made[0])), 8., 1e-9);
}

#[test]
fn a_sliver_a_metre_long_and_a_millimetre_wide_extrudes() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 1., 0.], [0., 1., 0.]]);
    let made = d.add_extrusion(&l, 100., false).unwrap();
    near(volume(&solid(&d, &made[0])), 1000. * 1. * 100., 1e-9);
}

#[test]
fn loops_a_kilometre_across_extrude_to_huge_solids() {
    let mut d = Definition::default();
    let km = 1_000_000.;
    let square = lines_round(&mut d, &[[0., 0., 0.], [km, 0., 0.], [km, km, 0.], [0., km, 0.]]);
    let made = d.add_extrusion(&square, 30_000., false).unwrap();
    near(volume(&solid(&d, &made[0])), km * km * 30_000., 1e-9);
    let round = closed_spline(&mut d, &circle([3. * km, 0., 0.], km / 2., 8));
    let made = d.add_extrusion(std::slice::from_ref(&round), 30_000., false).unwrap();
    let area = plan_area(&outline(&d, std::slice::from_ref(&round)));
    near(area, std::f64::consts::PI * (km / 2.) * (km / 2.), 0.02);
    near(volume(&solid(&d, &made[0])), area * 30_000., 1e-6);
}

// --- Depth ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_negative_depth_extrudes_the_loop_the_other_way() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &RECT);
    let made = d.add_extrusion(&l, -200., false).unwrap();
    let m = solid(&d, &made[0]);
    let (lo, hi) = z_range(&m);
    assert!((lo + 200.).abs() < 1e-9 && hi.abs() < 1e-9, "{lo} to {hi}");
    near(volume(&m), 1000. * 800. * 200., 1e-9);
}

#[test]
fn a_zero_or_unusable_depth_is_refused_when_made_and_nothing_is_made() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &RECT);
    let before = d.clone();
    for depth in [0., 1e-12, f64::NAN, f64::INFINITY, -f64::INFINITY, 2e9] {
        let e = d.add_extrusion(&l, depth, false).unwrap_err();
        assert!(e.to_lowercase().contains("depth"), "says what is wrong with the depth: {e}");
        assert_eq!(d, before);
        assert!(d.create_form(&l, depth, false).is_err());
        assert_eq!(d, before);
    }
}

#[test]
fn an_extrusions_depth_follows_its_parameter() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &RECT);
    let id = d.add_extrusion(&l, 200., false).unwrap().remove(0);
    depth_formula(&mut d, &id, "Depth");
    for depth in [350., 120., 2000.] {
        let m = form(&d.evaluate(&values(&[("Depth", depth)]), &d.preview), &id);
        assert!(m.closed);
        near(volume(&m), 1000. * 800. * depth, 1e-9);
        assert!((z_range(&m).1 - depth).abs() < 1e-9);
    }
    depth_formula(&mut d, &id, "Thickness * 2 + Offset");
    let m = form(&d.evaluate(&values(&[("Thickness", 15.), ("Offset", 10.)]), &d.preview), &id);
    near(volume(&m), 1000. * 800. * 40., 1e-9);
}

#[test]
fn a_negative_depth_parameter_extrudes_the_other_way() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &RECT);
    let id = d.add_extrusion(&l, 200., false).unwrap().remove(0);
    depth_formula(&mut d, &id, "Depth");
    let m = form(&d.evaluate(&values(&[("Depth", -350.)]), &d.preview), &id);
    assert!(m.closed);
    let (lo, hi) = z_range(&m);
    assert!((lo + 350.).abs() < 1e-9 && hi.abs() < 1e-9, "{lo} to {hi}");
    near(volume(&m), 1000. * 800. * 350., 1e-9);
}

#[test]
fn a_depth_parameter_of_zero_fails_only_its_extrusion_saying_what_is_wrong() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &RECT);
    let id = d.add_extrusion(&l, 200., false).unwrap().remove(0);
    let other = lines_round(&mut d, &lifted(&RECT, 1000.));
    let kept = d.add_extrusion(&other, 100., false).unwrap().remove(0);
    depth_formula(&mut d, &id, "Depth");
    let r = d.evaluate(&values(&[("Depth", 0.)]), &d.preview);
    let failure = r.diagnostics.iter().find(|x| x.node == id && !x.warning).expect("its extrusion fails");
    let m = failure.message.to_lowercase();
    assert!((m.contains("depth") || m.contains("distance")) && (m.contains("zero") || m.contains('0')), "{}", failure.message);
    assert!(matches!(r.values.get(&kept), Some(Evaluated::Form { .. })), "the other extrusion still stands");
}

#[test]
fn an_unknown_depth_parameter_is_a_diagnostic_naming_it() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &RECT);
    let id = d.add_extrusion(&l, 200., false).unwrap().remove(0);
    depth_formula(&mut d, &id, "Depth");
    let r = evaluated(&d);
    let failure = r.diagnostics.iter().find(|x| x.node == id && !x.warning).expect("its extrusion fails");
    assert!(failure.message.contains("Depth"), "{}", failure.message);
}

// --- Voids ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_void_extrusion_cuts_the_solid_made_before_it() {
    let mut d = Definition::default();
    let block = lines_round(&mut d, &RECT);
    d.add_extrusion(&block, 200., false).unwrap();
    // A square 200 across, from 50 below the block to 50 over it.
    let hole = lines_round(&mut d, &[[400., 300., -50.], [600., 300., -50.], [600., 500., -50.], [400., 500., -50.]]);
    let void = d.add_extrusion(&hole, 300., true).unwrap().remove(0);
    let n = node(&d, &void);
    assert_eq!(n.name, "Void extrusion");
    assert!(n.appearance.void);
    let r = evaluated(&d);
    assert!(!r.failed(), "{:?}", r.diagnostics);
    near(shown_volume(&r), 1000. * 800. * 200. - 200. * 200. * 200., 1e-6);
}

#[test]
fn a_void_extrusion_with_a_negative_depth_cuts_below_its_loop() {
    let mut d = Definition::default();
    let block = lines_round(&mut d, &RECT);
    d.add_extrusion(&block, -200., false).unwrap();
    let hole = lines_round(&mut d, &[[400., 300., 50.], [600., 300., 50.], [600., 500., 50.], [400., 500., 50.]]);
    d.add_extrusion(&hole, -300., true).unwrap();
    let r = evaluated(&d);
    assert!(!r.failed(), "{:?}", r.diagnostics);
    near(shown_volume(&r), 1000. * 800. * 200. - 200. * 200. * 200., 1e-6);
}

#[test]
fn a_void_extrusion_of_a_warped_loop_is_a_closed_void() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 1000., 300.], [0., 1000., 0.]]);
    let void = d.add_extrusion(&l, 100., true).unwrap().remove(0);
    assert!(node(&d, &void).appearance.void);
    let m = solid(&d, &void);
    near(volume(&m), translated_volume(&d, &l, &m), 1e-6);
}
