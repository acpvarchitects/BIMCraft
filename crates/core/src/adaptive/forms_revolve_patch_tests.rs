//! Forms campaign (2026-12-24, a build of ca310c1eb): revolves and patches, swept wide. Each test builds a family in code, as
//! the window's Forms panel would make the form (`add_revolve_in`, `add_patch_in`), and asserts what Revit does, or what the
//! code's own docs promise ([adaptive families](../../../../docs/areas/adaptive-families.md)). A test that fails is a finding
//! for the fix stage to make pass.
//!
//! Revolves: closed and open profiles of mixed curves about a line, all the way round and part of the way, touching the axis
//! and crossing it. Patches: loops of three to six sides, flat and warped, of lines, two-point splines (as Cristiano draws a
//! loop's sides) and splines; the thin upright strip of his loft; profiles on points hosted at offsets a parameter drives.

use super::*;
use std::f64::consts::PI;

// --- Building blocks -------------------------------------------------------------------------------------------------------

/// No parameter values.
fn none() -> BTreeMap<String, Val> {
    BTreeMap::new()
}

/// Reference points at `at`: their ids.
fn points(d: &mut Definition, at: &[P3]) -> Vec<String> {
    at.iter().map(|p| d.add_point(*p)).collect()
}

/// A line between points `a` and `b` (ids).
fn line(d: &mut Definition, a: &str, b: &str) -> String {
    d.add_chain(&[a.to_string(), b.to_string()], false).unwrap()
}

/// A two-point spline between points `a` and `b` (ids), as his other family draws a loop's sides.
fn two_point(d: &mut Definition, a: &str, b: &str) -> String {
    d.add_spline(&[a.to_string(), b.to_string()], false).unwrap()
}

/// An open spline through points `ids`.
fn spline(d: &mut Definition, ids: &[&String]) -> String {
    let ids: Vec<String> = ids.iter().map(|s| (*s).clone()).collect();
    d.add_spline(&ids, false).unwrap()
}

/// A line between two new points at `a` and `b`.
fn line_at(d: &mut Definition, a: P3, b: P3) -> String {
    let (pa, pb) = (d.add_point(a), d.add_point(b));
    line(d, &pa, &pb)
}

/// Points at `at` and a line from each to the next, round to the first: the lines.
fn lines_round(d: &mut Definition, at: &[P3]) -> Vec<String> {
    let p = points(d, at);
    (0..p.len()).map(|i| line(d, &p[i], &p[(i + 1) % p.len()])).collect()
}

/// Points at `at` and a two-point spline from each to the next, round to the first: the splines.
fn two_points_round(d: &mut Definition, at: &[P3]) -> Vec<String> {
    let p = points(d, at);
    (0..p.len()).map(|i| two_point(d, &p[i], &p[(i + 1) % p.len()])).collect()
}

/// A point on point `on`'s XY plane at `offset` in its axes (numbers or formulas of the family's parameters): its id.
fn over(d: &mut Definition, on: &str, offset: [Expr; 3]) -> String {
    let id = d.fresh_id("point");
    let transform = Transform { offset, rotation: Default::default() };
    d.nodes.push(Node {
        id: id.clone(),
        name: "Hosted point".into(),
        operation: Operation::Point { host: Host::Plane { point: on.into(), plane: Plane::Xy }, transform },
        appearance: Appearance::default(),
    });
    id
}

fn n(v: f64) -> Expr {
    Expr::Number(v)
}
fn f(formula: &str) -> Expr {
    Expr::Formula(formula.into())
}

/// The mesh form `id` evaluates to with `values`, else the diagnostics.
fn form(d: &Definition, values: &BTreeMap<String, Val>, id: &str) -> Result<Mesh, String> {
    let r = d.evaluate(values, &d.preview);
    match r.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) => Ok(mesh.clone()),
        _ => Err(format!("`{id}` evaluates to no form: {:?}", r.diagnostics.iter().map(|g| &g.message).collect::<Vec<_>>())),
    }
}

/// The patch Patch makes of `curves` (one closed run), as the window makes it, and its mesh; else why none was made.
fn patch(d: &mut Definition, values: &BTreeMap<String, Val>, curves: &[String]) -> Result<Mesh, String> {
    let made = d.add_patch_in(values, Frame::default(), curves)?;
    let [id] = made.as_slice() else { return Err(format!("{} patches made of one loop", made.len())) };
    form(d, values, id)
}

/// The revolve of `profile` about `axis`, made as the window makes it, then turned from `start` to `end` degrees; its id and
/// its mesh, else why none was made.
fn revolve(d: &mut Definition, profile: &[String], axis: &str, start: f64, end: f64) -> Result<(String, Mesh), String> {
    let id = d.add_revolve(profile, axis, false)?;
    set_angles(d, &id, n(start), n(end));
    let mesh = form(d, &none(), &id)?;
    Ok((id, mesh))
}

fn set_angles(d: &mut Definition, id: &str, start: Expr, end: Expr) {
    let Some(Node { operation: Operation::Revolve { start: s, end: e, .. }, .. }) = d.nodes.iter_mut().find(|n| n.id == id) else {
        panic!("`{id}` is a revolve")
    };
    (*s, *e) = (start, end);
}

/// `a` is within `share` of `b`.
fn near(a: f64, b: f64, share: f64) {
    assert!((a - b).abs() <= share * b.abs(), "{a} is not within {share} of {b}");
}

/// The widest angle, degrees, between the normals of two triangles of `mesh` that share an edge: its sharpest crease.
fn sharpest_fold(mesh: &Mesh) -> f64 {
    let normal = |t: &[usize; 3]| {
        let [a, b, c] = t.map(|i| mesh.vertices[i]);
        let v = cross(sub(b, a), sub(c, a));
        let l = norm(v);
        v.map(|x| x / l)
    };
    let mut edges: BTreeMap<(usize, usize), Vec<P3>> = BTreeMap::new();
    for t in &mesh.faces {
        let v = normal(t);
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(v);
        }
    }
    edges.values().filter(|v| v.len() == 2).map(|v| dot(v[0], v[1]).clamp(-1., 1.).acos().to_degrees()).fold(0., f64::max)
}

/// Where the surface `mesh` stands over plan point (`x`, `y`): the height of the triangle that covers it, seen from above.
fn height_at(mesh: &Mesh, x: f64, y: f64) -> Option<f64> {
    mesh.faces.iter().find_map(|t| {
        let [a, b, c] = t.map(|i| mesh.vertices[i]);
        let det = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        if det.abs() < 1e-12 {
            return None;
        }
        let l1 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / det;
        let l2 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / det;
        let l3 = 1. - l1 - l2;
        (l1 >= -1e-9 && l2 >= -1e-9 && l3 >= -1e-9).then(|| l1 * a[2] + l2 * b[2] + l3 * c[2])
    })
}

/// How many of `mesh`'s vertices are within a micron of `at`.
fn count_at(mesh: &Mesh, at: P3) -> usize {
    mesh.vertices.iter().filter(|p| norm(sub(**p, at)) < 1e-6).count()
}

/// The lowest and the highest of `mesh`'s vertices, each way.
fn bounds(mesh: &Mesh) -> (P3, P3) {
    mesh.vertices.iter().fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(lo, hi), p| {
        ([lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])], [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])])
    })
}

/// How many forms `d` has.
fn forms(d: &Definition) -> usize {
    d.nodes.iter().filter(|n| n.is_form()).count()
}

/// Point `at` turned `degrees` about the z axis.
fn turned(at: P3, degrees: f64) -> P3 {
    let (s, c) = degrees.to_radians().sin_cos();
    [at[0] * c - at[1] * s, at[0] * s + at[1] * c, at[2]]
}

/// The z axis through the origin, 1000 long.
fn z_axis(d: &mut Definition) -> String {
    line_at(d, [0., 0., 0.], [0., 0., 1000.])
}

/// A rectangle in the plane y = 0, 900 to 1100 out from the z axis and 0 to 300 up: 200 by 300 about a middle 1000 from it.
const RING: [P3; 4] = [[900., 0., 0.], [1100., 0., 0.], [1100., 0., 300.], [900., 0., 300.]];
/// Pappus: RING turned all the way round the z axis.
const RING_VOLUME: f64 = 2. * PI * 1000. * 200. * 300.;

// --- Revolves of closed profiles -------------------------------------------------------------------------------------------

#[test]
fn a_loop_of_four_two_point_splines_revolves_to_the_same_ring_as_four_lines() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let loop_ = two_points_round(&mut d, &RING);
    let (_, m) = revolve(&mut d, &loop_, &axis, 0., 360.).unwrap();
    assert!(m.closed);
    near(m.signed_volume(), RING_VOLUME, 0.01);
}

#[test]
fn a_closed_profile_of_lines_and_a_spline_revolves_to_a_closed_solid() {
    // The ring's outer side a spline bowing out 100 mm at its middle: more than the ring, less than the ring 100 wider.
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let p = points(&mut d, &[[900., 0., 0.], [1100., 0., 0.], [1200., 0., 150.], [1100., 0., 300.], [900., 0., 300.]]);
    let curves =
        vec![line(&mut d, &p[0], &p[1]), spline(&mut d, &[&p[1], &p[2], &p[3]]), line(&mut d, &p[3], &p[4]), line(&mut d, &p[4], &p[0])];
    let (_, m) = revolve(&mut d, &curves, &axis, 0., 360.).unwrap();
    assert!(m.closed);
    let v = m.signed_volume();
    assert!(v > RING_VOLUME * 1.05 && v < 2. * PI * 1050. * 300. * 300., "{v}");
    let (lo, hi) = bounds(&m);
    assert!(hi[0] > 1190. && hi[0] < 1215. && lo[2].abs() < 1e-6 && (hi[2] - 300.).abs() < 1e-6, "{lo:?} {hi:?}");
}

#[test]
fn a_closed_profile_revolved_part_way_is_a_solid_capped_at_both_ends() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let loop_ = lines_round(&mut d, &RING);
    let (_, m) = revolve(&mut d, &loop_, &axis, 30., 150.).unwrap();
    assert!(m.closed);
    near(m.signed_volume(), RING_VOLUME / 3., 0.01);
    for p in RING {
        assert!(count_at(&m, turned(p, 30.)) == 1 && count_at(&m, turned(p, 150.)) == 1, "{p:?} at both ends");
    }
}

#[test]
fn a_triangle_touching_the_axis_at_a_corner_revolves_whole_into_a_solid() {
    // Corner on the axis at the origin, out 400 along x and 300 up: Pappus, its area round its centroid's circle.
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let triangle = lines_round(&mut d, &[[0., 0., 0.], [400., 0., 0.], [400., 0., 300.]]);
    let (_, m) = revolve(&mut d, &triangle, &axis, 0., 360.).unwrap();
    assert!(m.closed);
    near(m.signed_volume(), 2. * PI * (800. / 3.) * 60_000., 0.01);
    assert_eq!(count_at(&m, [0., 0., 0.]), 1, "the corner on the axis is one vertex");
}

#[test]
fn a_triangle_touching_the_axis_at_a_corner_revolves_part_way_into_a_capped_solid() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let triangle = lines_round(&mut d, &[[0., 0., 0.], [400., 0., 0.], [400., 0., 300.]]);
    let (_, m) = revolve(&mut d, &triangle, &axis, 0., 90.).unwrap();
    assert!(m.closed);
    near(m.signed_volume(), 0.25 * 2. * PI * (800. / 3.) * 60_000., 0.01);
}

#[test]
fn a_rectangle_with_a_side_on_the_axis_revolves_part_way_into_a_quarter_cylinder() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let section = lines_round(&mut d, &[[0., 0., 0.], [300., 0., 0.], [300., 0., 500.], [0., 0., 500.]]);
    let (_, m) = revolve(&mut d, &section, &axis, 0., 90.).unwrap();
    assert!(m.closed);
    near(m.signed_volume(), PI * 300. * 300. * 500. / 4., 0.01);
}

#[test]
fn a_loop_of_two_point_splines_about_a_tilted_axis_revolves_part_way_into_a_capped_solid() {
    // The axis runs up and north, (0, 0.6, 0.8); the ring is drawn in the plane through it and east. His loops' sides are
    // two-point splines, nine points on a line each: the caps must not take three of them for a triangle.
    let along = [0., 0.6, 0.8];
    let east = [1., 0., 0.];
    let at = |s: f64, h: f64| add(mul(east, s), mul(along, h));
    let mut d = Definition::default();
    let axis = line_at(&mut d, [0., 0., 0.], at(0., 1000.));
    let loop_ = two_points_round(&mut d, &[at(900., 0.), at(1100., 0.), at(1100., 300.), at(900., 300.)]);
    let (_, m) = revolve(&mut d, &loop_, &axis, 0., 90.).unwrap_or_else(|e| panic!("Revit revolves it; here: {e}"));
    assert!(m.closed);
    near(m.signed_volume(), RING_VOLUME / 4., 0.01);
}

#[test]
fn a_closed_profile_crossing_the_axis_is_refused_saying_to_keep_it_on_one_side() {
    // Lines and a two-point spline, from 100 on one side of the axis to 200 on the other.
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let p = points(&mut d, &[[-100., 0., 0.], [200., 0., 0.], [200., 0., 300.], [-100., 0., 300.]]);
    let curves =
        vec![line(&mut d, &p[0], &p[1]), two_point(&mut d, &p[1], &p[2]), line(&mut d, &p[2], &p[3]), two_point(&mut d, &p[3], &p[0])];
    let before = d.clone();
    let e = d.add_revolve(&curves, &axis, false).unwrap_err();
    assert!(e.contains("crosses the axis") && e.contains("one side"), "{e}");
    assert_eq!(d, before);
}

#[test]
fn a_closed_profile_crossing_the_axis_is_refused_part_way_round_too() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let across = lines_round(&mut d, &[[-100., 0., 0.], [200., 0., 0.], [200., 0., 300.], [-100., 0., 300.]]);
    d.nodes.push(Node {
        id: "turned".into(),
        name: "Revolve".into(),
        operation: Operation::Revolve { profile: across.clone().into(), axis: axis.clone(), start: n(0.), end: n(90.) },
        appearance: Appearance::default(),
    });
    let r = d.evaluate(&none(), &d.preview);
    let g = r.diagnostics.iter().find(|g| g.node == "turned" && !g.warning).expect("the revolve fails");
    assert!(g.message.contains("crosses the axis"), "{}", g.message);
    assert!(!r.values.contains_key("turned"));
}

#[test]
fn a_revolve_turned_the_other_way_is_the_same_solid_on_the_other_side() {
    // From 90 degrees back to 0 is the quarter from 0 to 90; from 0 to -90, the quarter on the other side.
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let loop_ = lines_round(&mut d, &RING);
    let (id, m) = revolve(&mut d, &loop_, &axis, 90., 0.).unwrap();
    assert!(m.closed);
    near(m.signed_volume(), RING_VOLUME / 4., 0.01);
    assert!(m.vertices.iter().all(|v| v[0] > -1e-6 && v[1] > -1e-6), "between east and north");
    set_angles(&mut d, &id, n(0.), n(-90.));
    let m = form(&d, &none(), &id).unwrap();
    near(m.signed_volume(), RING_VOLUME / 4., 0.01);
    assert!(m.vertices.iter().all(|v| v[0] > -1e-6 && v[1] < 1e-6), "between east and south");
}

#[test]
fn a_loop_of_two_point_splines_revolves_part_way_into_a_capped_solid_wherever_it_starts() {
    // His loops' sides are two-point splines, nine points on a line each. The caps stand where the turn starts and ends: at
    // none of 24 starts may a cap take three points of a side for a triangle.
    let mut failed = Vec::new();
    for k in 0..24 {
        let start = 7. + 15. * k as f64;
        let mut d = Definition::default();
        let axis = z_axis(&mut d);
        let loop_ = two_points_round(&mut d, &RING);
        match revolve(&mut d, &loop_, &axis, start, start + 90.) {
            Ok((_, m)) if m.closed && (m.signed_volume() - RING_VOLUME / 4.).abs() < 0.01 * RING_VOLUME / 4. => {}
            Ok((_, m)) => failed.push(format!("from {start}: closed {}, volume {}", m.closed, m.signed_volume())),
            Err(e) => failed.push(format!("from {start}: {e}")),
        }
    }
    assert!(failed.is_empty(), "{} of 24 quarter turns: {failed:?}", failed.len());
}

#[test]
fn a_closed_spline_beside_the_axis_revolves_whole_and_part_way_into_solids() {
    // A rounded loop through four points, 800 to 1200 out and 300 high: a ring like a tyre, and a quarter of it, capped.
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let p = points(&mut d, &[[800., 0., 150.], [1000., 0., 0.], [1200., 0., 150.], [1000., 0., 300.]]);
    let round = d.add_spline(&p, true).unwrap();
    let (id, whole) = revolve(&mut d, &[round], &axis, 0., 360.).unwrap();
    assert!(whole.closed);
    // More than the diamond through its points turned round, less than the box round it.
    let v = whole.signed_volume();
    assert!(v > 2. * PI * 1000. * 60_000. && v < 2. * PI * 1000. * 400. * 300. * 1.3, "{v}");
    set_angles(&mut d, &id, n(0.), n(90.));
    let quarter = form(&d, &none(), &id).unwrap();
    assert!(quarter.closed);
    near(quarter.signed_volume(), v / 4., 0.01);
}

#[test]
fn a_thin_curved_strip_in_the_axis_s_plane_revolves_whole_and_part_way_into_a_shell() {
    // A strip like his loops, drawn upright in the axis's plane: a spline 500 to 1300 out, the same spline 15 mm up, and a
    // two-point spline at each end. Turned, it is a shell 15 mm thick: 15 mm times the ring it covers seen from above.
    let lower = [[500., 0., 0.], [900., 0., 200.], [1300., 0., 100.]];
    let shell = 15. * PI * (1300. * 1300. - 500. * 500.);
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let lo = points(&mut d, &lower);
    let hi = points(&mut d, &lower.map(|p| add(p, [0., 0., 15.])));
    let loop_ = vec![
        spline(&mut d, &[&hi[0], &hi[1], &hi[2]]),
        two_point(&mut d, &hi[2], &lo[2]),
        spline(&mut d, &[&lo[2], &lo[1], &lo[0]]),
        two_point(&mut d, &lo[0], &hi[0]),
    ];
    let (id, whole) = revolve(&mut d, &loop_, &axis, 0., 360.).unwrap_or_else(|e| panic!("Revit revolves it; here: {e}"));
    assert!(whole.closed);
    near(whole.signed_volume(), shell, 0.01);
    set_angles(&mut d, &id, n(20.), n(110.));
    let quarter = form(&d, &none(), &id).unwrap_or_else(|e| panic!("Revit revolves it part way; here: {e}"));
    assert!(quarter.closed);
    near(quarter.signed_volume(), shell / 4., 0.01);
}

#[test]
fn a_thin_curved_strip_with_lines_at_its_ends_revolves_part_way_into_a_shell() {
    // The same strip with a line at each end in place of the two-point spline.
    let lower = [[500., 0., 0.], [900., 0., 200.], [1300., 0., 100.]];
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let lo = points(&mut d, &lower);
    let hi = points(&mut d, &lower.map(|p| add(p, [0., 0., 15.])));
    let loop_ = vec![
        spline(&mut d, &[&hi[0], &hi[1], &hi[2]]),
        line(&mut d, &hi[2], &lo[2]),
        spline(&mut d, &[&lo[2], &lo[1], &lo[0]]),
        line(&mut d, &lo[0], &hi[0]),
    ];
    let (_, quarter) = revolve(&mut d, &loop_, &axis, 20., 110.).unwrap_or_else(|e| panic!("Revit revolves it part way; here: {e}"));
    assert!(quarter.closed);
    near(quarter.signed_volume(), 15. * PI * (1300. * 1300. - 500. * 500.) / 4., 0.01);
}

#[test]
fn an_axis_drawn_as_a_two_point_spline_is_refused_saying_to_pick_a_line() {
    // docs/areas/adaptive-families.md, Revolves: the axis is "a line, or an open polyline of two points; not a spline or a
    // Bezier". He draws his straight pieces as two-point splines, so this is the refusal he meets.
    let mut d = Definition::default();
    let (a, b) = (d.add_point([0., 0., 0.]), d.add_point([0., 0., 1000.]));
    let axis = two_point(&mut d, &a, &b);
    let loop_ = lines_round(&mut d, &RING);
    let before = d.clone();
    let e = d.add_revolve(&loop_, &axis, false).unwrap_err();
    assert!(e.contains("straight line") && e.contains("pick a line"), "{e}");
    assert_eq!(d, before);
}

// --- Revolves of open profiles ---------------------------------------------------------------------------------------------

#[test]
fn an_open_spline_beside_the_axis_revolves_whole_into_an_open_surface() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let p = points(&mut d, &[[300., 0., 0.], [450., 0., 250.], [300., 0., 500.]]);
    let s = spline(&mut d, &[&p[0], &p[1], &p[2]]);
    let (_, m) = revolve(&mut d, &[s], &axis, 0., 360.).unwrap();
    assert!(!m.closed);
    // More than the cylinder 300 round, less than the one 450 round.
    let a = m.area();
    assert!(a > 2. * PI * 300. * 500. && a < 2. * PI * 450. * 560., "{a}");
}

#[test]
fn an_open_line_revolved_part_way_is_an_open_surface_left_uncapped() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let side = line_at(&mut d, [300., 0., 0.], [300., 0., 500.]);
    let (_, m) = revolve(&mut d, &[side], &axis, 0., 90.).unwrap();
    assert!(!m.closed);
    near(m.area(), 0.25 * 2. * PI * 300. * 500., 0.01);
}

#[test]
fn an_open_line_out_from_the_axis_revolved_part_way_is_a_quarter_disc_fanned_round_one_vertex() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let out = line_at(&mut d, [0., 0., 200.], [400., 0., 200.]);
    let (_, m) = revolve(&mut d, &[out], &axis, 0., 90.).unwrap();
    assert!(!m.closed);
    near(m.area(), PI * 400. * 400. / 4., 0.01);
    assert_eq!(count_at(&m, [0., 0., 200.]), 1);
}

#[test]
fn an_open_chain_with_both_ends_on_the_axis_revolves_whole_into_a_closed_cylinder() {
    // A line out, a two-point spline up and a line back in, as his loops' sides are drawn.
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let p = points(&mut d, &[[0., 0., 0.], [300., 0., 0.], [300., 0., 500.], [0., 0., 500.]]);
    let curves = vec![line(&mut d, &p[0], &p[1]), two_point(&mut d, &p[1], &p[2]), line(&mut d, &p[2], &p[3])];
    let (_, m) = revolve(&mut d, &curves, &axis, 0., 360.).unwrap();
    assert!(m.closed);
    near(m.signed_volume(), PI * 300. * 300. * 500., 0.01);
}

#[test]
fn an_open_spline_from_the_axis_back_to_it_revolves_whole_into_a_closed_solid() {
    // A lemon: a spline from the axis out 300 and back to it, 500 up.
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let p = points(&mut d, &[[0., 0., 0.], [300., 0., 250.], [0., 0., 500.]]);
    let s = spline(&mut d, &[&p[0], &p[1], &p[2]]);
    let (_, m) = revolve(&mut d, &[s], &axis, 0., 360.).unwrap();
    assert!(m.closed);
    let v = m.signed_volume();
    // More than the double cone through the same three points, less than the cylinder round it.
    assert!(v > 2. * PI * 300. * 300. * 250. / 3. && v < PI * 300. * 300. * 500., "{v}");
    assert_eq!(count_at(&m, [0., 0., 0.]), 1);
    assert_eq!(count_at(&m, [0., 0., 500.]), 1);
}

#[test]
fn an_open_chain_with_both_ends_on_the_axis_revolved_part_way_is_a_surface_as_the_docs_say() {
    // docs/areas/adaptive-families.md, Revolves: "An open one makes a surface, or a solid when both its ends lie on the axis
    // and it turns all the way round."
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let p = points(&mut d, &[[0., 0., 0.], [300., 0., 0.], [300., 0., 500.], [0., 0., 500.]]);
    let half = d.add_chain(&p, false).unwrap();
    let (_, m) = revolve(&mut d, &[half], &axis, 0., 90.).unwrap();
    assert!(!m.closed);
    near(m.area(), 2. * (PI * 300. * 300. / 4.) + 0.25 * 2. * PI * 300. * 500., 0.01);
}

#[test]
fn an_open_chain_running_partly_along_the_axis_revolves_into_a_cup_with_nothing_on_the_axis() {
    // Up the axis 500, out 300 and down: the segment along the axis turns into nothing; a lid and a side, open at the bottom.
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let p = points(&mut d, &[[0., 0., 0.], [0., 0., 500.], [300., 0., 500.], [300., 0., 0.]]);
    let cup = d.add_chain(&p, false).unwrap();
    let (_, m) = revolve(&mut d, &[cup], &axis, 0., 360.).unwrap();
    assert!(!m.closed);
    near(m.area(), PI * 300. * 300. + 2. * PI * 300. * 500., 0.01);
}

#[test]
fn an_open_profile_crossing_the_axis_is_refused_and_nothing_is_made() {
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let across = line_at(&mut d, [-200., 0., 100.], [300., 0., 400.]);
    let before = d.clone();
    let e = d.add_revolve(&[across], &axis, false).unwrap_err();
    assert!(e.contains("crosses the axis"), "{e}");
    assert_eq!(d, before);
    assert_eq!(forms(&d), 0);
}

#[test]
fn an_open_profile_of_a_line_and_a_spline_drawn_towards_each_other_revolves_as_one_surface() {
    // A line up from (300, 0) and a spline drawn from the far end back to the line's top: joined whichever way each runs.
    let mut d = Definition::default();
    let axis = z_axis(&mut d);
    let p = points(&mut d, &[[300., 0., 0.], [300., 0., 400.], [450., 0., 600.], [300., 0., 800.]]);
    let curves = vec![line(&mut d, &p[0], &p[1]), spline(&mut d, &[&p[3], &p[2], &p[1]])];
    let (_, m) = revolve(&mut d, &curves, &axis, 0., 360.).unwrap();
    assert!(!m.closed);
    // The cylinder under it and more than a cylinder 300 round over it; less than one 450 round all the way up.
    let a = m.area();
    assert!(a > 2. * PI * 300. * 800. && a < 2. * PI * 450. * 900., "{a}");
    let (lo, hi) = bounds(&m);
    assert!(lo[2].abs() < 1e-6 && (hi[2] - 800.).abs() < 1e-6, "{lo:?} {hi:?}");
}

// --- Revolves on points a parameter moves ----------------------------------------------------------------------------------

/// A family whose ring is drawn on points hosted on a point at the origin: its inner side `Inner` out along x, its outer
/// `Outer`, from 0 to `Height` up; the axis, a line from the origin point up 1000 along its Z. The ring's four lines, the
/// axis's id.
fn ring_on_parameters(d: &mut Definition) -> (Vec<String>, String) {
    let origin = d.add_point([0., 0., 0.]);
    let top = over(d, &origin, [n(0.), n(0.), n(1000.)]);
    let axis = line(d, &origin, &top);
    let corners = [
        over(d, &origin, [f("Inner"), n(0.), n(0.)]),
        over(d, &origin, [f("Outer"), n(0.), n(0.)]),
        over(d, &origin, [f("Outer"), n(0.), f("Height")]),
        over(d, &origin, [f("Inner"), n(0.), f("Height")]),
    ];
    let lines = (0..4).map(|i| line(d, &corners[i], &corners[(i + 1) % 4])).collect();
    (lines, axis)
}

fn ring_values(inner: f64, outer: f64, height: f64) -> BTreeMap<String, Val> {
    BTreeMap::from([
        ("Inner".to_string(), Val::Number(inner)),
        ("Outer".to_string(), Val::Number(outer)),
        ("Height".to_string(), Val::Number(height)),
    ])
}

#[test]
fn a_revolve_of_a_profile_on_offset_points_follows_its_parameters() {
    let mut d = Definition::default();
    let (ring, axis) = ring_on_parameters(&mut d);
    let values = ring_values(900., 1100., 300.);
    let id = d.add_revolve_in(&values, Frame::default(), &ring, &axis, false).unwrap();
    near(form(&d, &values, &id).unwrap().signed_volume(), RING_VOLUME, 0.01);
    // Wider and higher: 1100 to 1500, 600 up, about a middle 1300 out.
    let m = form(&d, &ring_values(1100., 1500., 600.), &id).unwrap();
    assert!(m.closed);
    near(m.signed_volume(), 2. * PI * 1300. * 400. * 600., 0.01);
}

#[test]
fn a_parameter_bringing_the_profile_onto_the_axis_revolves_it_into_a_solid_cylinder() {
    let mut d = Definition::default();
    let (ring, axis) = ring_on_parameters(&mut d);
    let values = ring_values(900., 1100., 300.);
    let id = d.add_revolve_in(&values, Frame::default(), &ring, &axis, false).unwrap();
    let m = form(&d, &ring_values(0., 400., 300.), &id).unwrap();
    assert!(m.closed);
    near(m.signed_volume(), PI * 400. * 400. * 300., 0.01);
}

#[test]
fn a_parameter_pushing_the_profile_across_the_axis_fails_only_that_revolve_saying_so() {
    let mut d = Definition::default();
    let (ring, axis) = ring_on_parameters(&mut d);
    let values = ring_values(900., 1100., 300.);
    let id = d.add_revolve_in(&values, Frame::default(), &ring, &axis, false).unwrap();
    let r = d.evaluate(&ring_values(-100., 400., 300.), &d.preview);
    let g = r.diagnostics.iter().find(|g| g.node == id && !g.warning).expect("the revolve fails");
    assert!(g.message.contains("crosses the axis"), "{}", g.message);
    assert!(r.values.contains_key(&axis) && ring.iter().all(|l| r.values.contains_key(l)), "its curves still stand");
    // Back where it was, it is made again.
    near(form(&d, &values, &id).unwrap().signed_volume(), RING_VOLUME, 0.01);
}

#[test]
fn a_revolve_hosted_on_an_adaptive_point_moves_with_it() {
    let mut d = Definition::default();
    let (ring, axis) = ring_on_parameters(&mut d);
    let origin = d.nodes[0].id.clone();
    d.make_adaptive(&origin).unwrap();
    let values = ring_values(900., 1100., 300.);
    let id = d.add_revolve_in(&values, Frame::default(), &ring, &axis, false).unwrap();
    let r = d.evaluate(&values, &d.preview);
    d.move_point(&origin, &r, [5000., 2000., 700.]).unwrap();
    let m = form(&d, &values, &id).unwrap();
    near(m.signed_volume(), RING_VOLUME, 0.01);
    for v in &m.vertices {
        let r = (v[0] - 5000.).hypot(v[1] - 2000.);
        assert!(r > 890. && r < 1100. + 1e-6 && v[2] > 700. - 1e-6 && v[2] < 1000. + 1e-6, "{v:?}");
    }
}

// --- Patches: three sides --------------------------------------------------------------------------------------------------

#[test]
fn a_flat_triangle_of_three_lines_patches_to_its_area() {
    let mut d = Definition::default();
    let t = lines_round(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [0., 800., 0.]]);
    let m = patch(&mut d, &none(), &t).unwrap();
    assert!(!m.closed);
    near(m.area(), 400_000., 1e-9);
}

#[test]
fn a_three_sided_loop_with_a_spline_bowing_up_patches_into_a_surface_through_it() {
    // Two lines on the level and a spline between their far ends bowing 400 up: the surface spans all three.
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [500., 500., 400.], [0., 1000., 0.]]);
    let curves = vec![line(&mut d, &p[0], &p[1]), spline(&mut d, &[&p[1], &p[2], &p[3]]), line(&mut d, &p[3], &p[0])];
    let m = patch(&mut d, &none(), &curves).unwrap();
    assert!(!m.closed);
    assert!(count_at(&m, [500., 500., 400.]) == 1, "the spline's top is on the patch's border");
    // It covers the triangle seen from above, and more, the spline bowing out.
    assert!(m.area() > 500_000., "{}", m.area());
}

#[test]
fn a_warped_three_sided_loop_patches_into_a_smooth_surface() {
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [500., 500., 400.], [0., 1000., 0.]]);
    let curves = vec![line(&mut d, &p[0], &p[1]), spline(&mut d, &[&p[1], &p[2], &p[3]]), line(&mut d, &p[3], &p[0])];
    let m = patch(&mut d, &none(), &curves).unwrap();
    let fold = sharpest_fold(&m);
    assert!(fold < 15., "Revit spans a non-planar loop with one smooth surface; here it creases {fold:.1} degrees");
}

// --- Patches: four sides ---------------------------------------------------------------------------------------------------

const SQUARE: [P3; 4] = [[0., 0., 0.], [1000., 0., 0.], [1000., 1000., 0.], [0., 1000., 0.]];
/// SQUARE with its far corner raised 400: a twisted panel.
const TWISTED: [P3; 4] = [[0., 0., 0.], [1000., 0., 0.], [1000., 1000., 400.], [0., 1000., 0.]];

#[test]
fn a_flat_square_of_four_different_curves_patches_to_its_area() {
    // A line, a two-point spline, a polyline of three points along a side and a straight spline of three.
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 1000., 0.], [500., 1000., 0.], [0., 1000., 0.], [0., 500., 0.]]);
    let curves = vec![
        line(&mut d, &p[0], &p[1]),
        two_point(&mut d, &p[1], &p[2]),
        d.add_chain(&[p[2].clone(), p[3].clone(), p[4].clone()], false).unwrap(),
        spline(&mut d, &[&p[4], &p[5], &p[0]]),
    ];
    let m = patch(&mut d, &none(), &curves).unwrap();
    near(m.area(), 1e6, 1e-6);
}

#[test]
fn a_flat_tilted_square_of_two_point_splines_patches_to_its_area() {
    // His loops' sides are two-point splines: nine points on a line. Tilted 30 degrees and turned 17, the triangles that
    // fill the square must not be three of them in a line.
    let (tilt, turn) = (30f64.to_radians(), 17f64.to_radians());
    let place = |p: P3| {
        let (y, z) = (p[1] * tilt.cos(), p[1] * tilt.sin());
        [p[0] * turn.cos() - y * turn.sin() + 123.4, p[0] * turn.sin() + y * turn.cos() - 56.7, z + 89.]
    };
    let mut d = Definition::default();
    let loop_ = two_points_round(&mut d, &SQUARE.map(place));
    let m = patch(&mut d, &none(), &loop_).unwrap_or_else(|e| panic!("Revit patches a flat square; here: {e}"));
    near(m.area(), 1e6, 1e-6);
}

#[test]
fn a_twisted_square_of_four_lines_patches_into_its_bilinear_surface() {
    let mut d = Definition::default();
    let loop_ = lines_round(&mut d, &TWISTED);
    let m = patch(&mut d, &none(), &loop_).unwrap();
    // The bilinear surface over the middle of the square is a quarter of the raised corner up.
    let h = height_at(&m, 500., 500.).unwrap();
    assert!((h - 100.).abs() < 1., "{h}");
    assert!(sharpest_fold(&m) < 10., "{}", sharpest_fold(&m));
}

#[test]
fn a_twisted_square_of_four_two_point_splines_patches_as_four_lines_do() {
    let mut d = Definition::default();
    let loop_ = two_points_round(&mut d, &TWISTED);
    let m = patch(&mut d, &none(), &loop_).unwrap();
    for (x, y) in [(500., 500.), (250., 750.), (800., 300.)] {
        let h = height_at(&m, x, y).unwrap();
        let want = 400. * (x / 1000.) * (y / 1000.);
        assert!((h - want).abs() < 2., "at ({x}, {y}): {h}, not {want}");
    }
}

#[test]
fn a_square_of_two_splines_bowing_up_and_two_lines_patches_into_the_surface_between_the_splines() {
    // Front and back sides splines through a middle point 300 up; the ends lines on the level.
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [500., 0., 300.], [1000., 0., 0.], [1000., 1000., 0.], [500., 1000., 300.], [0., 1000., 0.]]);
    let curves = vec![
        spline(&mut d, &[&p[0], &p[1], &p[2]]),
        line(&mut d, &p[2], &p[3]),
        spline(&mut d, &[&p[3], &p[4], &p[5]]),
        line(&mut d, &p[5], &p[0]),
    ];
    let m = patch(&mut d, &none(), &curves).unwrap();
    let h = height_at(&m, 500., 500.).unwrap();
    assert!((h - 300.).abs() < 5., "{h}");
    assert!(sharpest_fold(&m) < 15., "{}", sharpest_fold(&m));
}

#[test]
fn a_warped_square_of_a_spline_opposite_a_line_patches_into_a_smooth_surface() {
    // The back side a spline bowing 300 up; the other three lines on the level. The surface rises smoothly to it, halfway up
    // over the middle (Coons's patch of the four sides is 150 there).
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 1000., 0.], [500., 1000., 300.], [0., 1000., 0.]]);
    let curves =
        vec![line(&mut d, &p[0], &p[1]), line(&mut d, &p[1], &p[2]), spline(&mut d, &[&p[2], &p[3], &p[4]]), line(&mut d, &p[4], &p[0])];
    let m = patch(&mut d, &none(), &curves).unwrap();
    let fold = sharpest_fold(&m);
    assert!(fold < 15., "Revit's surface is smooth; here it creases {fold:.1} degrees");
    let h = height_at(&m, 500., 500.).unwrap_or(f64::NAN);
    assert!((h - 150.).abs() < 30., "over the middle {h}, not about 150");
}

#[test]
fn a_loop_of_two_point_splines_drawn_either_way_patches_as_one_drawn_in_order() {
    // His loops' sides run as he happened to draw them: two of the four against the way round.
    let mut d = Definition::default();
    let p = points(&mut d, &TWISTED);
    let loop_ = vec![
        two_point(&mut d, &p[0], &p[1]),
        two_point(&mut d, &p[1], &p[2]),
        two_point(&mut d, &p[3], &p[2]),
        two_point(&mut d, &p[0], &p[3]),
    ];
    let m = patch(&mut d, &none(), &loop_).unwrap();
    let h = height_at(&m, 500., 500.).unwrap();
    assert!((h - 100.).abs() < 2., "{h}");
}

#[test]
fn a_flat_square_of_two_point_splines_patches_to_its_area_however_it_is_tilted() {
    // The same square on 60 planes. Each side is nine points on a line: on none may the triangles that fill it be three of
    // them.
    let mut failed = Vec::new();
    for k in 0..60 {
        let (tilt, turn) = ((7. + 13. * k as f64).to_radians(), (3. + 29. * k as f64).to_radians());
        let place = |p: P3| {
            let (y, z) = (p[1] * tilt.cos(), p[1] * tilt.sin());
            [p[0] * turn.cos() - y * turn.sin() + 123.4, p[0] * turn.sin() + y * turn.cos() - 56.7, z + 89.]
        };
        let mut d = Definition::default();
        let loop_ = two_points_round(&mut d, &SQUARE.map(place));
        match patch(&mut d, &none(), &loop_) {
            Ok(m) if (m.area() - 1e6).abs() < 1. => {}
            Ok(m) => failed.push(format!("plane {k}: area {}", m.area())),
            Err(e) => failed.push(format!("plane {k}: {e}")),
        }
    }
    assert!(failed.is_empty(), "{} of 60 planes: {failed:?}", failed.len());
}

/// SQUARE with each corner moved up to `plan` in plan and up to `up` up or down, another way for each `k`.
fn shaken(k: usize, plan: f64, up: f64) -> [P3; 4] {
    let shake = |i: usize, way: usize| (12.9898 * k as f64 + 78.233 * i as f64 + 37.719 * way as f64).sin();
    [0, 1, 2, 3].map(|i| add(SQUARE[i], [plan * shake(i, 0), plan * shake(i, 1), up * shake(i, 2)]))
}

#[test]
fn level_four_sided_loops_of_two_point_splines_with_slanting_sides_patch_to_their_areas() {
    // As his points stand after he drags them on the level: no side runs east or north. Each side is nine points on a line.
    let mut failed = Vec::new();
    for k in 0..24 {
        let c = shaken(k, 150., 0.).map(|p| add(p, [0., 0., 10.]));
        let area = 0.5 * (0..4).map(|i| c[i][0] * c[(i + 1) % 4][1] - c[(i + 1) % 4][0] * c[i][1]).sum::<f64>();
        let mut d = Definition::default();
        let loop_ = two_points_round(&mut d, &c);
        match patch(&mut d, &none(), &loop_) {
            Ok(m) if (m.area() - area).abs() < 1e-6 * area => {}
            Ok(m) => failed.push(format!("loop {k}: area {}, not {area}", m.area())),
            Err(e) => failed.push(format!("loop {k}: {e}")),
        }
    }
    assert!(failed.is_empty(), "{} of 24 loops: {failed:?}", failed.len());
}

#[test]
fn warped_four_sided_loops_of_two_point_splines_patch_into_the_surfaces_their_corners_span() {
    // His other family's loops: four two-point splines round four points that are neither level nor in one plane. The docs
    // promise the surface the four sides span, which for straight sides passes through the middle of the four corners.
    let mut failed = Vec::new();
    for k in 0..24 {
        let c = shaken(k, 150., 300.);
        let middle = mul(c.iter().copied().fold([0.; 3], add), 0.25);
        let mut d = Definition::default();
        let loop_ = two_points_round(&mut d, &c);
        match patch(&mut d, &none(), &loop_) {
            Ok(m) if count_at(&m, middle) == 1 => {}
            Ok(m) => failed.push(format!("loop {k}: {} triangles, none through the middle", m.faces.len())),
            Err(e) => failed.push(format!("loop {k}: {e}")),
        }
    }
    assert!(failed.is_empty(), "{} of 24 loops: {failed:?}", failed.len());
}

// --- Patches: five and six sides -------------------------------------------------------------------------------------------

/// A regular polygon of `sides`, 1000 round, its corners up `lift(k)`.
fn polygon(sides: usize, lift: impl Fn(usize) -> f64) -> Vec<P3> {
    (0..sides)
        .map(|k| {
            let a = 2. * PI * k as f64 / sides as f64;
            [1000. * a.cos(), 1000. * a.sin(), lift(k)]
        })
        .collect()
}

/// The area of a regular polygon of `sides`, 1000 round.
fn polygon_area(sides: usize) -> f64 {
    0.5 * sides as f64 * 1e6 * (2. * PI / sides as f64).sin()
}

#[test]
fn a_flat_pentagon_of_lines_patches_to_its_area() {
    let mut d = Definition::default();
    let loop_ = lines_round(&mut d, &polygon(5, |_| 0.));
    near(patch(&mut d, &none(), &loop_).unwrap().area(), polygon_area(5), 1e-9);
}

#[test]
fn a_flat_pentagon_with_a_spline_side_patches_to_more_than_the_pentagon() {
    // Four lines and a spline bowing out 200 past the pentagon's fifth side, all on the level.
    let mut d = Definition::default();
    let c = polygon(5, |_| 0.);
    let mid = mul(add(c[4], c[0]), 0.5);
    let out = add(mid, mul(mid, 200. / norm(mid)));
    let p = points(&mut d, &[c[0], c[1], c[2], c[3], c[4], out]);
    let curves = vec![
        line(&mut d, &p[0], &p[1]),
        line(&mut d, &p[1], &p[2]),
        line(&mut d, &p[2], &p[3]),
        line(&mut d, &p[3], &p[4]),
        spline(&mut d, &[&p[4], &p[5], &p[0]]),
    ];
    let a = patch(&mut d, &none(), &curves).unwrap().area();
    assert!(a > polygon_area(5) + 100_000. && a < polygon_area(5) + 1176. * 200., "{a}");
}

#[test]
fn a_flat_hexagon_of_mixed_curves_patches_to_its_area() {
    // Lines, two-point splines and a polyline of two sides, round a hexagon on a plane tilted up to the north.
    let c: Vec<P3> = polygon(6, |_| 0.).into_iter().map(|p| [p[0], p[1], 0.5 * p[1] + 200.]).collect();
    let mut d = Definition::default();
    let p = points(&mut d, &c);
    let curves = vec![
        line(&mut d, &p[0], &p[1]),
        two_point(&mut d, &p[1], &p[2]),
        d.add_chain(&[p[2].clone(), p[3].clone(), p[4].clone()], false).unwrap(),
        line(&mut d, &p[4], &p[5]),
        two_point(&mut d, &p[5], &p[0]),
    ];
    let m = patch(&mut d, &none(), &curves).unwrap_or_else(|e| panic!("Revit patches a flat hexagon; here: {e}"));
    // Tilted, it is 1 / cos of its slope bigger than seen from above.
    near(m.area(), polygon_area(6) * (1f64 + 0.25).sqrt(), 1e-6);
}

#[test]
fn the_warped_border_of_a_six_point_panel_patches_into_its_smooth_surface() {
    // The docs (Patch: "as the border of a six- or a nine-point panel has") promise the surface its four sides span: a
    // rectangle with a point halfway along its long sides, the far corner raised.
    let mut d = Definition::default();
    let loop_ =
        lines_round(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [2000., 0., 0.], [2000., 1000., 400.], [1000., 1000., 200.], [0., 1000., 0.]]);
    let m = patch(&mut d, &none(), &loop_).unwrap();
    assert!(sharpest_fold(&m) < 10., "{}", sharpest_fold(&m));
    assert!(m.vertices.len() > 6, "cut finer than its rim");
}

/// Every one of `at` is a vertex of `mesh`.
fn through(mesh: &Mesh, at: &[P3]) -> bool {
    at.iter().all(|p| count_at(mesh, *p) >= 1)
}

#[test]
fn a_warped_pentagon_patches_into_a_surface_through_its_corners() {
    let c = polygon(5, |k| [0., 300., 0., 300., 150.][k]);
    let mut d = Definition::default();
    let loop_ = lines_round(&mut d, &c);
    let m = patch(&mut d, &none(), &loop_).unwrap();
    assert!(!m.closed && through(&m, &c));
    // Seen from above it covers the pentagon, so it is no smaller.
    assert!(m.area() > polygon_area(5), "{}", m.area());
}

#[test]
fn a_warped_hexagon_patches_into_a_surface_through_its_corners() {
    let c = polygon(6, |k| if k % 2 == 0 { 300. } else { 0. });
    let mut d = Definition::default();
    let loop_ = two_points_round(&mut d, &c);
    let m = patch(&mut d, &none(), &loop_).unwrap();
    assert!(!m.closed && through(&m, &c));
    assert!(m.area() > polygon_area(6), "{}", m.area());
}

#[test]
fn a_flat_l_shaped_loop_of_six_lines_patches_to_its_area() {
    let mut d = Definition::default();
    let l = lines_round(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 400., 0.], [400., 400., 0.], [400., 1000., 0.], [0., 1000., 0.]]);
    near(patch(&mut d, &none(), &l).unwrap().area(), 640_000., 1e-9);
}

#[test]
fn a_flat_l_shaped_loop_of_two_point_splines_on_a_tilted_plane_patches_to_its_area() {
    // The L leaning 40 degrees: its inner corner turns the other way, and each side is nine points on a line.
    let lean = 40f64.to_radians();
    let l = [[0., 0.], [1000., 0.], [1000., 400.], [400., 400.], [400., 1000.], [0., 1000.]]
        .map(|[x, y]: [f64; 2]| [x, y * lean.cos(), y * lean.sin() + 50.]);
    let mut d = Definition::default();
    let loop_ = two_points_round(&mut d, &l);
    let m = patch(&mut d, &none(), &loop_).unwrap_or_else(|e| panic!("Revit patches a flat loop; here: {e}"));
    near(m.area(), 640_000., 1e-6);
}

// --- Patches of closed splines ---------------------------------------------------------------------------------------------

#[test]
fn a_flat_closed_spline_patches_to_about_the_circle_through_its_points() {
    let mut d = Definition::default();
    let p = points(&mut d, &polygon(8, |_| 0.));
    let ring = d.add_spline(&p, true).unwrap();
    let a = patch(&mut d, &none(), &[ring]).unwrap().area();
    assert!(a > polygon_area(8) && a < PI * 1e6 * 1.01, "{a}");
}

#[test]
fn a_warped_closed_spline_patches_into_a_surface_through_its_points() {
    let c = polygon(8, |k| if k % 2 == 0 { 300. } else { 0. });
    let mut d = Definition::default();
    let p = points(&mut d, &c);
    let ring = d.add_spline(&p, true).unwrap();
    let m = patch(&mut d, &none(), &[ring]).unwrap();
    assert!(!m.closed && through(&m, &c));
    assert!(m.area() > polygon_area(8), "{}", m.area());
}

// --- Patches of his thin strips --------------------------------------------------------------------------------------------

/// His strip: over three points along a row bowing in plan, a spline through points 10 mm up them, one through points 25 mm
/// up, and a two-point spline down at each end (`sides` lines instead); picked round the loop. Each upper point stands
/// straight over its lower one.
fn strip(d: &mut Definition, row: [P3; 3], lines: bool) -> Vec<String> {
    let lo: Vec<String> = row.iter().map(|p| d.add_point(add(*p, [0., 0., 10.]))).collect();
    let hi: Vec<String> = row.iter().map(|p| d.add_point(add(*p, [0., 0., 25.]))).collect();
    let end = |d: &mut Definition, a: &str, b: &str| if lines { line(d, a, b) } else { two_point(d, a, b) };
    let upper = spline(d, &[&hi[0], &hi[1], &hi[2]]);
    let last = end(d, &hi[2], &lo[2]);
    let lower = spline(d, &[&lo[2], &lo[1], &lo[0]]);
    let first = end(d, &lo[0], &hi[0]);
    vec![upper, last, lower, first]
}

/// Nine's front row as he dragged it: bowing 150 in plan over its 2400.
const ROW: [P3; 3] = [[0., 0., 0.], [1200., 150., 0.], [2400., -60., 0.]];

#[test]
fn his_thin_curved_strip_patches_into_a_surface() {
    // The strip is 15 mm high and bows 150 in plan: no plane fits it, and from above it is a line.
    let mut d = Definition::default();
    let loop_ = strip(&mut d, ROW, false);
    let m = patch(&mut d, &none(), &loop_).unwrap_or_else(|e| panic!("Revit spans a closed loop of curves with a surface; here: {e}"));
    let (lo, hi) = bounds(&m);
    assert!((lo[2] - 10.).abs() < 1e-6 && (hi[2] - 25.).abs() < 1e-6, "{lo:?} {hi:?}");
    // About the strip's length times its height.
    let length = 1200f64.hypot(150.) + 1200f64.hypot(210.);
    assert!(m.area() > 15. * length * 0.98 && m.area() < 15. * length * 1.1, "{}", m.area());
}

#[test]
fn his_thin_curved_strip_with_lines_at_its_ends_patches_too() {
    let mut d = Definition::default();
    let loop_ = strip(&mut d, ROW, true);
    let m = patch(&mut d, &none(), &loop_).unwrap_or_else(|e| panic!("Revit spans a closed loop of curves with a surface; here: {e}"));
    assert!(!m.closed && m.area() > 15. * 2400.);
}

#[test]
fn his_thin_strip_over_a_row_moved_up_and_down_as_well_patches() {
    // The row's points dragged in plan and up: its best-fit plane tilts, and the two-point splines at its ends are nine
    // points in a line each.
    let mut d = Definition::default();
    let loop_ = strip(&mut d, [[0., 0., 0.], [1200., 150., 120.], [2400., -60., 40.]], false);
    let m = patch(&mut d, &none(), &loop_).unwrap_or_else(|e| panic!("Revit spans a closed loop of curves with a surface; here: {e}"));
    assert!(!m.closed && m.area() > 15. * 2400.);
}

#[test]
fn his_thin_curved_strip_patches_however_far_its_row_is_moved_up_and_down() {
    // The row bowing 150 in plan, its middle point from 6 to 120 mm up and its last from 2 to 40. The strip's two splines
    // stand one straight over the other, so its surface is 15 mm times the row's length in plan, a little over 2428.
    let mut failed = Vec::new();
    for k in 1..=20 {
        let mut d = Definition::default();
        let loop_ = strip(&mut d, [[0., 0., 0.], [1200., 150., 6. * k as f64], [2400., -60., 2. * k as f64]], false);
        match patch(&mut d, &none(), &loop_) {
            Ok(m) if m.area() > 15. * 2428. * 0.98 && m.area() < 15. * 2428. * 1.15 => {}
            Ok(m) => failed.push(format!("middle {} up: area {}", 6 * k, m.area())),
            Err(e) => failed.push(format!("middle {} up: {e}", 6 * k)),
        }
    }
    assert!(failed.is_empty(), "{} of 20 rows: {failed:?}", failed.len());
}

#[test]
fn a_thin_strip_in_one_upright_plane_patches_to_its_area() {
    // The same strip over a straight row: flat, upright, 2400 by 15.
    let mut d = Definition::default();
    let loop_ = strip(&mut d, [[0., 0., 0.], [1200., 0., 0.], [2400., 0., 0.]], false);
    let m = patch(&mut d, &none(), &loop_).unwrap();
    near(m.area(), 2400. * 15., 1e-6);
}

// --- Patches on points a parameter moves -----------------------------------------------------------------------------------

#[test]
fn a_patch_on_offset_points_follows_a_parameter() {
    // A square of points hosted on one point, `Size` on a side.
    let mut d = Definition::default();
    let origin = d.add_point([0., 0., 0.]);
    let c = [
        over(&mut d, &origin, [n(0.), n(0.), f("Offset")]),
        over(&mut d, &origin, [f("Size"), n(0.), f("Offset")]),
        over(&mut d, &origin, [f("Size"), f("Size"), f("Offset")]),
        over(&mut d, &origin, [n(0.), f("Size"), f("Offset")]),
    ];
    let loop_: Vec<String> = (0..4).map(|i| two_point(&mut d, &c[i], &c[(i + 1) % 4])).collect();
    let values =
        |size: f64, offset: f64| BTreeMap::from([("Size".to_string(), Val::Number(size)), ("Offset".to_string(), Val::Number(offset))]);
    let made = d.add_patch_in(&values(1000., 10.), Frame::default(), &loop_).unwrap();
    near(form(&d, &values(1000., 10.), &made[0]).unwrap().area(), 1e6, 1e-6);
    let m = form(&d, &values(1500., 25.), &made[0]).unwrap();
    near(m.area(), 2.25e6, 1e-6);
    assert!(m.vertices.iter().all(|v| (v[2] - 25.).abs() < 1e-9));
}

#[test]
fn a_patch_flexed_from_flat_to_warped_by_a_parameter_still_builds() {
    let mut d = Definition::default();
    let origin = d.add_point([0., 0., 0.]);
    let c = [
        over(&mut d, &origin, [n(0.), n(0.), n(0.)]),
        over(&mut d, &origin, [n(1000.), n(0.), n(0.)]),
        over(&mut d, &origin, [n(1000.), n(1000.), f("Lift")]),
        over(&mut d, &origin, [n(0.), n(1000.), n(0.)]),
    ];
    let loop_: Vec<String> = (0..4).map(|i| line(&mut d, &c[i], &c[(i + 1) % 4])).collect();
    let lift = |v: f64| BTreeMap::from([("Lift".to_string(), Val::Number(v))]);
    let made = d.add_patch_in(&lift(0.), Frame::default(), &loop_).unwrap();
    near(form(&d, &lift(0.), &made[0]).unwrap().area(), 1e6, 1e-9);
    let m = form(&d, &lift(400.), &made[0]).unwrap();
    assert!((height_at(&m, 500., 500.).unwrap() - 100.).abs() < 1.);
}

#[test]
fn a_patch_on_points_over_adaptive_points_follows_them_when_one_is_dragged_up() {
    // Four adaptive points round a square, a point `Offset` up each, two-point splines round those: dragging one adaptive
    // point up warps the loop, and the patch spans it still, its corners the points over them.
    let mut d = Definition::default();
    let base: Vec<String> = SQUARE.iter().map(|p| d.add_point(*p)).collect();
    for b in &base {
        d.make_adaptive(b).unwrap();
    }
    let up: Vec<String> = base.iter().map(|b| over(&mut d, b, [n(0.), n(0.), f("Offset")])).collect();
    let loop_: Vec<String> = (0..4).map(|i| two_point(&mut d, &up[i], &up[(i + 1) % 4])).collect();
    let values = BTreeMap::from([("Offset".to_string(), Val::Number(10.))]);
    let made = d.add_patch_in(&values, Frame::default(), &loop_).unwrap();
    let r = d.evaluate(&values, &d.preview);
    d.move_point(&base[2], &r, [1000., 1000., 400.]).unwrap();
    let m = form(&d, &values, &made[0]).unwrap();
    assert_eq!(count_at(&m, [1000., 1000., 410.]), 1);
    assert_eq!(count_at(&m, [0., 0., 10.]), 1);
    let h = height_at(&m, 500., 500.).unwrap();
    assert!((h - 110.).abs() < 2., "{h}");
}

// --- His strip on points a parameter moves ---------------------------------------------------------------------------------

/// His family's way: three adaptive points along `row`; over each, a point `Offset` up and one `ThicknessPlusOffset` up; a
/// spline through the upper three, one through the lower three and a two-point spline at each end. The adaptive points and
/// the strip's four curves, round the loop.
fn hosted_strip(d: &mut Definition, row: [P3; 3]) -> (Vec<String>, Vec<String>) {
    let base: Vec<String> = row.iter().map(|p| d.add_point(*p)).collect();
    for b in &base {
        d.make_adaptive(b).unwrap();
    }
    let lo: Vec<String> = base.iter().map(|b| over(d, b, [n(0.), n(0.), f("Offset")])).collect();
    let hi: Vec<String> = base.iter().map(|b| over(d, b, [n(0.), n(0.), f("ThicknessPlusOffset")])).collect();
    let upper = spline(d, &[&hi[0], &hi[1], &hi[2]]);
    let last = two_point(d, &hi[2], &lo[2]);
    let lower = spline(d, &[&lo[2], &lo[1], &lo[0]]);
    let first = two_point(d, &lo[0], &hi[0]);
    (base, vec![upper, last, lower, first])
}

/// His parameters: `Offset`, and `ThicknessPlusOffset` as its formula works it out of `thickness`.
fn strip_values(offset: f64, thickness: f64) -> BTreeMap<String, Val> {
    BTreeMap::from([("Offset".to_string(), Val::Number(offset)), ("ThicknessPlusOffset".to_string(), Val::Number(offset + thickness))])
}

const STRAIGHT: [P3; 3] = [[0., 0., 0.], [1200., 0., 0.], [2400., 0., 0.]];

#[test]
fn a_strip_patched_over_a_straight_row_follows_its_thickness() {
    let mut d = Definition::default();
    let (_, loop_) = hosted_strip(&mut d, STRAIGHT);
    let made = d.add_patch_in(&strip_values(10., 15.), Frame::default(), &loop_).unwrap();
    near(form(&d, &strip_values(10., 15.), &made[0]).unwrap().area(), 2400. * 15., 1e-6);
    let m = form(&d, &strip_values(30., 40.), &made[0]).unwrap();
    near(m.area(), 2400. * 40., 1e-6);
    let (lo, hi) = bounds(&m);
    assert!((lo[2] - 30.).abs() < 1e-9 && (hi[2] - 70.).abs() < 1e-9, "{lo:?} {hi:?}");
}

#[test]
fn a_strip_patched_over_a_straight_row_stays_when_its_middle_point_is_dragged_sideways() {
    // Made while the row is straight, the strip is flat and upright. Dragging the middle adaptive point 150 to the north bows
    // it: Revit's form follows its points.
    let mut d = Definition::default();
    let (base, loop_) = hosted_strip(&mut d, STRAIGHT);
    let values = strip_values(10., 15.);
    let made = d.add_patch_in(&values, Frame::default(), &loop_).unwrap();
    let r = d.evaluate(&values, &d.preview);
    d.move_point(&base[1], &r, [1200., 150., 0.]).unwrap();
    let m = form(&d, &values, &made[0]).unwrap_or_else(|e| panic!("the patch is lost when a point is dragged: {e}"));
    assert_eq!(count_at(&m, [1200., 150., 25.]), 1);
    let (lo, hi) = bounds(&m);
    assert!((lo[2] - 10.).abs() < 1e-6 && (hi[2] - 25.).abs() < 1e-6, "{lo:?} {hi:?}");
}

#[test]
fn a_thickness_of_nothing_fails_only_the_strip_s_forms_and_a_thickness_brings_the_patch_back() {
    let mut d = Definition::default();
    let (base, loop_) = hosted_strip(&mut d, STRAIGHT);
    let made = d.add_patch_in(&strip_values(10., 15.), Frame::default(), &loop_).unwrap();
    // No thickness: the upper points fall on the lower ones, and the loop encloses nothing.
    let r = d.evaluate(&strip_values(10., 0.), &d.preview);
    assert!(!r.values.contains_key(&made[0]), "a patch of a loop closed to nothing");
    assert!(r.diagnostics.iter().any(|g| !g.warning), "it says why");
    assert!(base.iter().all(|b| r.values.contains_key(b)), "the points still stand");
    near(form(&d, &strip_values(10., 15.), &made[0]).unwrap().area(), 2400. * 15., 1e-6);
}

// --- Patches refused -------------------------------------------------------------------------------------------------------

/// A bow tie of four lines on the level, its two lobes alike: seen from above it winds as much one way as the other.
const BOW_TIE: [P3; 4] = [[0., 0., 0.], [1000., 1000., 0.], [1000., 0., 0.], [0., 1000., 0.]];
/// A bow tie with one lobe smaller than the other.
const LOPSIDED: [P3; 4] = [[0., 0., 0.], [1000., 1000., 0.], [1000., 0., 0.], [0., 600., 0.]];

#[test]
fn a_bow_tie_is_refused_saying_it_crosses_itself_and_nothing_is_made() {
    let mut d = Definition::default();
    let tie = lines_round(&mut d, &BOW_TIE);
    let before = d.clone();
    let e = d.add_patch(&tie).unwrap_err();
    assert_eq!(d, before);
    assert!(e.contains("intersect") || e.contains("cross"), "{e}");
}

#[test]
fn a_lopsided_bow_tie_is_refused_saying_it_crosses_itself_and_nothing_is_made() {
    let mut d = Definition::default();
    let tie = lines_round(&mut d, &LOPSIDED);
    let before = d.clone();
    let e = d.add_patch(&tie).unwrap_err();
    assert_eq!(d, before);
    assert!(e.contains("intersect") || e.contains("cross"), "{e}");
}

#[test]
fn the_refusal_of_a_loop_that_crosses_itself_says_what_to_do_about_it() {
    // The repository's rule: an error says what to fix, as the revolve's does ("...: draw it as one outline that doesn't").
    let mut d = Definition::default();
    let tie = lines_round(&mut d, &LOPSIDED);
    let e = d.add_patch(&tie).unwrap_err();
    assert!(
        ["draw", "Draw", "move", "Move", "select", "Select", "pick", "Pick"].iter().any(|w| e.contains(w)),
        "says what's wrong, not what to fix: {e}"
    );
}

#[test]
fn two_loops_selected_together_make_two_patches() {
    let mut d = Definition::default();
    let mut curves = lines_round(&mut d, &SQUARE);
    curves.extend(two_points_round(&mut d, &TWISTED.map(|p| add(p, [3000., 0., 0.]))));
    let made = d.add_patch(&curves).unwrap();
    assert_eq!(made.len(), 2);
    near(form(&d, &none(), &made[0]).unwrap().area(), 1e6, 1e-9);
    assert!(form(&d, &none(), &made[1]).unwrap().area() > 1e6);
}
