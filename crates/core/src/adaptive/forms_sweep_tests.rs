//! Sweeps and swept blends, tested wide (forms campaign, 2026-12-24, a build of ca310c1eb). Rails of one curve and of
//! several, open and closed: among them a sweep round a closed loop of four two-point splines with a small section on a point
//! hosted along it, as his test family's is. Sections drawn as closed chains on a point's plane, at the rail's start and away
//! from it. Rails with sharp corners and with tangent joins; swept blends between sections of different numbers of points;
//! sections bigger than a bend; rails and sections of many pieces; the type and the points flexed after; Create Form with a
//! rail and its sections selected together. Each test builds its family in code and asserts what Revit does, or what the
//! code's docs promise; one that fails is a finding the fix stage makes pass.
use super::*;

fn n(v: f64) -> Expr {
    Expr::Number(v)
}

fn formula(s: &str) -> Expr {
    Expr::Formula(s.into())
}

/// Parameter values by name.
fn values(pairs: &[(&str, f64)]) -> BTreeMap<String, Val> {
    pairs.iter().map(|(k, v)| (k.to_string(), Val::Number(*v))).collect()
}

fn no_values() -> BTreeMap<String, Val> {
    BTreeMap::new()
}

/// A reference point at `at` made adaptive, as Revit's Make Adaptive: its id.
fn adaptive(d: &mut Definition, at: P3) -> String {
    let id = d.add_point(at);
    d.make_adaptive(&id).unwrap();
    id
}

/// A point on plane `plane` of point `on`, `offset` along that plane's X, Y and Z (numbers or formulas): its id.
fn on_plane(d: &mut Definition, on: &str, plane: Plane, offset: [Expr; 3]) -> String {
    let id = d.fresh_id("point");
    d.nodes.push(Node {
        id: id.clone(),
        name: "Hosted point".into(),
        operation: Operation::Point {
            host: Host::Plane { point: on.into(), plane },
            transform: Transform { offset, rotation: Default::default() },
        },
        appearance: Appearance::default(),
    });
    id
}

/// What a loop's or a rail's pieces are drawn as.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Lines,
    /// Two-point splines, as his family draws its loops.
    Splines,
}

/// The curves from each of `points` to the next, round to the first when `closed`, drawn as `kind` says: their ids.
fn joined(d: &mut Definition, points: &[String], closed: bool, kind: Kind) -> Vec<String> {
    let count = if closed { points.len() } else { points.len() - 1 };
    (0..count)
        .map(|i| {
            let ends = [points[i].clone(), points[(i + 1) % points.len()].clone()];
            match kind {
                Kind::Lines => d.add_chain(&ends, false).unwrap(),
                Kind::Splines => d.add_spline(&ends, false).unwrap(),
            }
        })
        .collect()
}

/// A loop drawn on plane `plane` of point `on` through `corners` (each [x, y] in that plane), its sides drawn as `kind` says:
/// its curves' ids.
fn loop_on(d: &mut Definition, on: &str, plane: Plane, corners: &[[Expr; 2]], kind: Kind) -> Vec<String> {
    let points: Vec<String> = corners.iter().map(|[a, b]| on_plane(d, on, plane, [a.clone(), b.clone(), n(0.)])).collect();
    joined(d, &points, true, kind)
}

/// A rectangle `2 half_x` by `2 half_y`, its middle at point `on`, on plane `plane` of it.
fn rectangle_on(d: &mut Definition, on: &str, plane: Plane, half_x: f64, half_y: f64, kind: Kind) -> Vec<String> {
    let (a, b) = (half_x, half_y);
    loop_on(d, on, plane, &[[n(-a), n(-b)], [n(a), n(-b)], [n(a), n(b)], [n(-a), n(b)]], kind)
}

/// Reference points at `at`: their ids.
fn points(d: &mut Definition, at: &[P3]) -> Vec<String> {
    at.iter().map(|p| d.add_point(*p)).collect()
}

/// Form `id` of `d`, evaluated with `v` where the family has its points; else the errors the evaluation gives.
fn built(d: &Definition, v: &BTreeMap<String, Val>, id: &str) -> Result<Mesh, String> {
    built_at(d, v, &d.preview, id)
}

/// Form `id` of `d`, evaluated with `v` and its points placed as `placement` says; else the errors the evaluation gives.
fn built_at(d: &Definition, v: &BTreeMap<String, Val>, placement: &Placement, id: &str) -> Result<Mesh, String> {
    let r = d.evaluate(v, placement);
    match r.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) => Ok(mesh.clone()),
        _ => Err(r.diagnostics.iter().filter(|x| !x.warning).map(|x| format!("{}: {}", x.node, x.message)).collect::<Vec<_>>().join("; ")),
    }
}

fn mesh(d: &Definition, v: &BTreeMap<String, Val>, id: &str) -> Mesh {
    built(d, v, id).unwrap_or_else(|e| panic!("`{id}` builds no form: {e}"))
}

/// Whether `a` is `b` within `share` of it.
fn near(a: f64, b: f64, share: f64) {
    assert!((a - b).abs() <= share * b.abs().max(1.), "{a} is not {b} within {share} of it");
}

/// The lowest and the highest of `m`'s vertices, each way.
fn bounds(m: &Mesh) -> (P3, P3) {
    m.vertices.iter().fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(lo, hi), p| {
        ([lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])], [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])])
    })
}

fn same_point(a: P3, b: P3, tol: f64) {
    assert!(norm(sub(a, b)) <= tol, "{a:?} is not {b:?}");
}

fn has_vertex(m: &Mesh, p: P3, tol: f64) -> bool {
    m.vertices.iter().any(|v| norm(sub(*v, p)) <= tol)
}

/// The length of curve `id` as `d` builds it: along its stations.
fn length_of(d: &Definition, id: &str) -> f64 {
    let r = d.evaluate(&no_values(), &d.preview);
    let Some(Evaluated::Curve { curve }) = r.values.get(id) else { panic!("`{id}` is no curve") };
    let s = curve.stations().unwrap();
    let mut l: f64 = s.windows(2).map(|w| norm(sub(w[1].0, w[0].0))).sum();
    if curve.closed
        && let (Some(a), Some(b)) = (s.first(), s.last())
    {
        l += norm(sub(a.0, b.0));
    }
    l
}

/// The turn, degrees, at each inner station of a polyline through `at`.
fn turns(at: &[P3]) -> Vec<f64> {
    at.windows(3)
        .map(|w| {
            let (a, b) = (unit(sub(w[1], w[0])).unwrap(), unit(sub(w[2], w[1])).unwrap());
            dot(a, b).clamp(-1., 1.).acos().to_degrees()
        })
        .collect()
}

/// The middle of each ring of `count` points of a sweep's mesh, station by station.
fn ring_middles(m: &Mesh, count: usize) -> Vec<P3> {
    m.vertices.chunks(count).filter(|c| c.len() == count).map(|c| mul(c.iter().copied().fold([0.; 3], add), 1. / count as f64)).collect()
}

/// A frustum's volume: `h` long, between ends of areas `a` and `b`.
fn frustum(h: f64, a: f64, b: f64) -> f64 {
    h / 3. * (a + b + (a * b).sqrt())
}

/// His type A, as his test family has it: the lower points `Offset` (10 mm) up, the upper `ThicknessPlusOffset` (25 mm).
fn his_values(offset: f64) -> BTreeMap<String, Val> {
    values(&[("Offset", offset), ("Thickness", 15.), ("ThicknessPlusOffset", offset + 15.)])
}

/// A family built as his test family is: four adaptive points round a warped four-sided plan, a point `Offset` up each on its
/// XY plane and one `ThicknessPlusOffset` up, a closed loop of four two-point splines through the lower points (two of them drawn
/// the other way round), a point hosted halfway along one of them, and four points on that point's XY plane, square to the
/// spline (0 and 30 to its left, 15 above and below it), joined by four two-point splines: the section. Its rail, the loop
/// picked from the spline the section is on, and its section's curves, picked as he picks them; and its adaptive points.
struct His {
    d: Definition,
    rail: Vec<String>,
    section: Vec<String>,
    corners: [P3; 4],
}

fn his_family() -> His {
    let corners = [[0., 0., 0.], [900., -40., 20.], [950., 760., -15.], [-30., 700., 10.]];
    let mut d = Definition::default();
    let a: Vec<String> = corners.iter().map(|p| adaptive(&mut d, *p)).collect();
    let lo: Vec<String> = a.iter().map(|p| on_plane(&mut d, p, Plane::Xy, [n(0.), n(0.), formula("Offset")])).collect();
    for p in &a {
        on_plane(&mut d, p, Plane::Xy, [n(0.), n(0.), formula("ThicknessPlusOffset")]);
    }
    let spline = |d: &mut Definition, a: &str, b: &str| d.add_spline(&[a.to_string(), b.to_string()], false).unwrap();
    let s1 = spline(&mut d, &lo[0], &lo[1]);
    let s2 = spline(&mut d, &lo[1], &lo[2]);
    let s3 = spline(&mut d, &lo[3], &lo[2]);
    let s4 = spline(&mut d, &lo[0], &lo[3]);
    let q = d.add_hosted_point(&s2, 0.5).unwrap();
    let at = |d: &mut Definition, y: f64, z: f64| on_plane(d, &q, Plane::Xy, [n(0.), n(y), n(z)]);
    let (top0, bottom0, top1, bottom1) = (at(&mut d, 0., 15.), at(&mut d, 0., -15.), at(&mut d, 30., 15.), at(&mut d, 30., -15.));
    let s9 = spline(&mut d, &top1, &bottom1);
    let s10 = spline(&mut d, &top0, &top1);
    let s11 = spline(&mut d, &top0, &bottom0);
    let s12 = spline(&mut d, &bottom0, &bottom1);
    His { d, rail: vec![s2, s3, s4, s1], section: vec![s11, s10, s9, s12], corners }
}

/// The length round the loop through `corners`.
fn perimeter(corners: &[P3]) -> f64 {
    (0..corners.len()).map(|i| norm(sub(corners[(i + 1) % corners.len()], corners[i]))).sum()
}

/// A closed loop of four lines round a rectangle 2000 along x and 1000 along y, on Ref. Level: its corners' ids and its lines'.
fn rectangle_rail(d: &mut Definition) -> (Vec<String>, Vec<String>) {
    let p = points(d, &[[0., 0., 0.], [2000., 0., 0.], [2000., 1000., 0.], [0., 1000., 0.]]);
    let lines = joined(d, &p, true, Kind::Lines);
    (p, lines)
}

/// A rectangle 100 across and 60 up swept round `rectangle_rail`, its middle on the rail: 6000 mm² round 6000 mm.
const FRAME_VOLUME: f64 = 6000. * 6000.;

// ---- Rails of one curve ----

#[test]
fn a_rectangle_on_the_plane_of_the_rails_start_point_sweeps_to_a_box() {
    let mut d = Definition::default();
    let (p1, p2) = (adaptive(&mut d, [0., 0., 0.]), adaptive(&mut d, [2000., 0., 0.]));
    let r = d.add_chain(&[p1.clone(), p2], false).unwrap();
    let section = rectangle_on(&mut d, &p1, Plane::Yz, 50., 30., Kind::Lines);
    let id = d.add_sweep_section(&[r], &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 100. * 60. * 2000., 1e-9);
    let (lo, hi) = bounds(&m);
    same_point(lo, [0., -50., -30.], 1e-6);
    same_point(hi, [2000., 50., 30.], 1e-6);
}

#[test]
fn a_rectangle_on_the_plane_of_a_point_hosted_midway_along_the_rail_sweeps_all_of_it() {
    let mut d = Definition::default();
    let (p1, p2) = (adaptive(&mut d, [0., 0., 0.]), adaptive(&mut d, [2000., 0., 0.]));
    let r = d.add_chain(&[p1, p2], false).unwrap();
    let h = d.add_hosted_point(&r, 0.5).unwrap();
    let section = rectangle_on(&mut d, &h, Plane::Yz, 50., 30., Kind::Lines);
    let id = d.add_sweep_section(&[r], &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 100. * 60. * 2000., 1e-9);
    let (lo, hi) = bounds(&m);
    same_point(lo, [0., -50., -30.], 1e-6);
    same_point(hi, [2000., 50., 30.], 1e-6);
}

#[test]
fn a_rectangle_of_two_point_splines_on_an_open_rail_is_capped_as_one_of_lines_is() {
    let mut d = Definition::default();
    let (p1, p2) = (adaptive(&mut d, [0., 0., 0.]), adaptive(&mut d, [2000., 0., 0.]));
    let r = d.add_chain(&[p1.clone(), p2], false).unwrap();
    let section = rectangle_on(&mut d, &p1, Plane::Yz, 50., 30., Kind::Splines);
    let id = d.add_sweep_section(&[r], &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 100. * 60. * 2000., 1e-6);
}

#[test]
fn a_section_on_a_point_hosted_midway_along_a_spline_sweeps_all_of_the_spline() {
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1000., 400., 0.], [2000., 0., 0.], [3000., 300., 0.]]);
    let spline = d.add_spline(&p, false).unwrap();
    let h = d.add_hosted_point(&spline, 0.5).unwrap();
    let section = rectangle_on(&mut d, &h, Plane::Yz, 40., 25., Kind::Lines);
    let id = d.add_sweep_section(std::slice::from_ref(&spline), &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    // Centred on the rail and the rail flat, the solid holds its area along the polyline the spline is built as.
    near(m.signed_volume(), 80. * 50. * length_of(&d, &spline), 5e-3);
    // From the spline's start to its end.
    let (lo, hi) = bounds(&m);
    assert!(lo[0] < 40. && hi[0] > 3000. - 40., "{lo:?} {hi:?}");
}

// ---- Rails of several curves ----

#[test]
fn an_open_chain_of_two_lines_sweeps_as_the_polyline_through_their_points() {
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1500., 0., 0.], [1500., 1000., 0.]]);
    let lines = joined(&mut d, &p, false, Kind::Lines);
    let polyline = d.add_chain(&p, false).unwrap();
    let section = rectangle_on(&mut d, &p[0], Plane::Yz, 50., 30., Kind::Lines);
    let chained = d.add_sweep_section(&lines, &section, false).unwrap();
    let one = d.add_sweep_section(&[polyline], &section, false).unwrap();
    let (a, b) = (mesh(&d, &no_values(), &chained), mesh(&d, &no_values(), &one));
    assert_eq!(a.faces, b.faces);
    assert_eq!(a.vertices.len(), b.vertices.len());
    for (p, q) in a.vertices.iter().zip(&b.vertices) {
        same_point(*p, *q, 1e-9);
    }
    near(a.signed_volume(), 6000. * 2500., 1e-9);
}

#[test]
fn a_chain_picked_out_of_order_with_a_curve_drawn_backwards_sweeps_the_same_solid() {
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1500., 0., 0.], [1500., 1000., 0.]]);
    let first = d.add_chain(&[p[0].clone(), p[1].clone()], false).unwrap();
    // The second piece drawn from its far end back to the corner.
    let second = d.add_chain(&[p[2].clone(), p[1].clone()], false).unwrap();
    let section = rectangle_on(&mut d, &p[0], Plane::Yz, 50., 30., Kind::Lines);
    let in_order = d.add_sweep_section(&[first.clone(), second.clone()], &section, false).unwrap();
    let shuffled = d.add_sweep_section(&[second, first], &section, false).unwrap();
    let (a, b) = (mesh(&d, &no_values(), &in_order), mesh(&d, &no_values(), &shuffled));
    near(b.signed_volume(), a.signed_volume(), 1e-9);
    near(a.signed_volume(), 6000. * 2500., 1e-9);
    let ((alo, ahi), (blo, bhi)) = (bounds(&a), bounds(&b));
    same_point(alo, blo, 1e-6);
    same_point(ahi, bhi, 1e-6);
}

#[test]
fn a_closed_loop_of_four_lines_sweeps_to_a_mitred_frame() {
    let mut d = Definition::default();
    let (_, lines) = rectangle_rail(&mut d);
    let h = d.add_hosted_point(&lines[0], 0.5).unwrap();
    let section = rectangle_on(&mut d, &h, Plane::Yz, 50., 30., Kind::Lines);
    let id = d.add_sweep_section(&lines, &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), FRAME_VOLUME, 1e-9);
    let (lo, hi) = bounds(&m);
    same_point(lo, [-50., -50., -30.], 1e-6);
    same_point(hi, [2050., 1050., 30.], 1e-6);
}

#[test]
fn a_closed_loop_swept_from_a_section_at_its_first_corner_goes_all_round() {
    let mut d = Definition::default();
    let (p, lines) = rectangle_rail(&mut d);
    // On the corner point's YZ plane: square to the first side, which runs along x from it.
    let section = rectangle_on(&mut d, &p[0], Plane::Yz, 50., 30., Kind::Lines);
    let id = d.add_sweep_section(&lines, &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), FRAME_VOLUME, 1e-9);
    let (lo, hi) = bounds(&m);
    same_point(lo, [-50., -50., -30.], 1e-6);
    same_point(hi, [2050., 1050., 30.], 1e-6);
}

#[test]
fn a_section_on_the_far_side_of_a_closed_loop_sweeps_the_same_frame() {
    let mut d = Definition::default();
    let (_, lines) = rectangle_rail(&mut d);
    // The third side runs back along -x at y = 1000; a point halfway along it, its section square to it.
    let h = d.add_hosted_point(&lines[2], 0.5).unwrap();
    let section = rectangle_on(&mut d, &h, Plane::Yz, 50., 30., Kind::Lines);
    let id = d.add_sweep_section(&lines, &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), FRAME_VOLUME, 1e-9);
    let (lo, hi) = bounds(&m);
    same_point(lo, [-50., -50., -30.], 1e-6);
    same_point(hi, [2050., 1050., 30.], 1e-6);
}

#[test]
fn his_closed_loop_of_four_two_point_splines_sweeps_his_small_section_round_it() {
    let His { mut d, rail, section, corners } = his_family();
    let v = his_values(10.);
    let id = d.add_sweep_section_in(&v, Frame::default(), &rail, &section, false).unwrap();
    let m = mesh(&d, &v, &id);
    assert!(m.closed);
    // 900 mm² round the loop, its middle 15 mm to one side of the rail: within a few per cent of 900 mm² round the rail.
    near(m.signed_volume(), 900. * perimeter(&corners), 0.06);
    // From 15 mm under the lower points to 15 mm over them, which stand 10 mm over his points.
    let (lo, hi) = bounds(&m);
    let (low, high) = corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p[2]), h.max(p[2])));
    assert!(lo[2] > low + 10. - 15. - 2. && hi[2] < high + 10. + 15. + 2., "{lo:?} {hi:?}");
}

#[test]
fn his_loop_sweep_rises_with_his_offset_when_the_type_changes() {
    let His { mut d, rail, section, .. } = his_family();
    let id = d.add_sweep_section_in(&his_values(10.), Frame::default(), &rail, &section, false).unwrap();
    let (a, b) = (mesh(&d, &his_values(10.), &id), mesh(&d, &his_values(60.), &id));
    assert!(b.closed);
    near(b.signed_volume(), a.signed_volume(), 1e-6);
    let ((alo, ahi), (blo, bhi)) = (bounds(&a), bounds(&b));
    near(blo[2] - alo[2], 50., 1e-6);
    near(bhi[2] - ahi[2], 50., 1e-6);
}

#[test]
fn his_loop_sweeps_the_same_solid_whichever_of_its_splines_is_picked_first() {
    let His { mut d, rail, section, .. } = his_family();
    let v = his_values(10.);
    let as_his = d.add_sweep_section_in(&v, Frame::default(), &rail, &section, false).unwrap();
    // The rail picked in the order its splines were drawn, from the one before the spline the section is on.
    let mut as_drawn = rail.clone();
    as_drawn.rotate_right(1);
    let other = d.add_sweep_section_in(&v, Frame::default(), &as_drawn, &section, false).unwrap();
    let (a, b) = (mesh(&d, &v, &as_his), mesh(&d, &v, &other));
    near(b.signed_volume(), a.signed_volume(), 1e-6);
    let ((alo, ahi), (blo, bhi)) = (bounds(&a), bounds(&b));
    same_point(alo, blo, 1e-6);
    same_point(ahi, bhi, 1e-6);
}

#[test]
fn his_loop_sweep_follows_his_points_when_they_are_placed_twice_as_far_apart() {
    let His { mut d, rail, section, corners } = his_family();
    let v = his_values(10.);
    let id = d.add_sweep_section_in(&v, Frame::default(), &rail, &section, false).unwrap();
    let placed: Vec<P3> = corners.iter().map(|p| mul(*p, 2.)).collect();
    let placement = Placement { frames: (1..).zip(&placed).map(|(k, p)| (k, Frame::at(*p))).collect(), ..Placement::default() };
    let m = built_at(&d, &v, &placement, &id).unwrap();
    assert!(m.closed);
    near(m.signed_volume(), 900. * perimeter(&placed), 0.04);
}

#[test]
fn his_small_section_swept_along_one_spline_of_his_loop_is_a_capped_bar() {
    let His { mut d, rail, section, corners } = his_family();
    let v = his_values(10.);
    // Only the two-point spline his section stands on: an open rail, so the section of four two-point splines caps each end.
    let id = d.add_sweep_section_in(&v, Frame::default(), &rail[..1], &section, false).unwrap();
    let m = mesh(&d, &v, &id);
    assert!(m.closed);
    near(m.signed_volume(), 900. * norm(sub(corners[2], corners[1])), 1e-6);
}

#[test]
fn a_section_drawn_beside_a_straight_rail_sweeps_beside_it() {
    let mut d = Definition::default();
    let (p1, _, r) = straight_rail(&mut d);
    // 200 to 300 to the rail's side and up to 60 over it, on its first point's YZ plane.
    let section = loop_on(&mut d, &p1, Plane::Yz, &[[n(200.), n(0.)], [n(300.), n(0.)], [n(300.), n(60.)], [n(200.), n(60.)]], Kind::Lines);
    let id = d.add_sweep_section(&[r], &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 100. * 60. * 2000., 1e-9);
    let (lo, hi) = bounds(&m);
    same_point(lo, [0., 200., 0.], 1e-6);
    same_point(hi, [2000., 300., 60.], 1e-6);
}

#[test]
fn a_section_drawn_from_a_corner_of_a_closed_loop_well_inside_it_sweeps_an_inner_frame() {
    let mut d = Definition::default();
    let (p, lines) = rectangle_rail(&mut d);
    // On the first corner's YZ plane, square to the first side: 200 to 300 into the loop and 10 to 70 over it, as a bead
    // inside a frame is drawn from the corner's point.
    let section =
        loop_on(&mut d, &p[0], Plane::Yz, &[[n(200.), n(10.)], [n(300.), n(10.)], [n(300.), n(70.)], [n(200.), n(70.)]], Kind::Lines);
    let id = d.add_sweep_section(&lines, &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    // Its middle runs 250 inside the loop, round a rectangle 1500 by 500.
    near(m.signed_volume(), 100. * 60. * 4000., 1e-9);
    let (lo, hi) = bounds(&m);
    same_point(lo, [200., 200., 10.], 1e-6);
    same_point(hi, [1800., 800., 70.], 1e-6);
}

#[test]
fn a_section_on_the_plane_of_the_rails_end_point_sweeps_back_along_all_of_it() {
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1500., 0., 0.], [1500., 1000., 0.]]);
    let lines = joined(&mut d, &p, false, Kind::Lines);
    // The rail ends running along +y: its last point's XZ plane is square to it.
    let section = rectangle_on(&mut d, &p[2], Plane::Xz, 50., 30., Kind::Lines);
    let id = d.add_sweep_section(&lines, &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 6000. * 2500., 1e-9);
    let (lo, hi) = bounds(&m);
    same_point(lo, [0., -50., -30.], 1e-6);
    same_point(hi, [1550., 1000., 30.], 1e-6);
}

/// A rail of one line from the origin to (1300, 700, 400), askew to every axis: the line's id and its length.
fn askew_rail(d: &mut Definition) -> (String, f64) {
    let to = [1300., 700., 400.];
    let (p1, p2) = (adaptive(d, [0., 0., 0.]), adaptive(d, to));
    (d.add_chain(&[p1, p2], false).unwrap(), norm(to))
}

#[test]
fn a_section_of_two_point_splines_on_a_rail_askew_to_every_axis_is_capped() {
    let mut d = Definition::default();
    let (r, length) = askew_rail(&mut d);
    let h = d.add_hosted_point(&r, 0.).unwrap();
    let section = rectangle_on(&mut d, &h, Plane::Yz, 50., 30., Kind::Splines);
    let id = d.add_sweep_section(&[r], &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 100. * 60. * length, 1e-6);
}

#[test]
fn a_rail_that_climbs_as_it_turns_carries_its_section_all_the_way() {
    let mut d = Definition::default();
    // Half a turn of a helix of radius 1000, climbing 100 between each two of its nine points.
    let at: Vec<P3> = (0..9)
        .map(|k| (f64::from(k), (22.5 * f64::from(k)).to_radians()))
        .map(|(k, a)| [1000. * a.cos(), 1000. * a.sin(), 100. * k])
        .collect();
    let p = points(&mut d, &at);
    let spline = d.add_spline(&p, false).unwrap();
    let h = d.add_hosted_point(&spline, 0.).unwrap();
    let section = rectangle_on(&mut d, &h, Plane::Yz, 30., 20., Kind::Lines);
    let id = d.add_sweep_section(std::slice::from_ref(&spline), &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 60. * 40. * length_of(&d, &spline), 0.01);
    let (lo, hi) = bounds(&m);
    assert!(lo[2] < 30. && hi[2] > 800. - 30., "{lo:?} {hi:?}");
}

#[test]
fn an_open_section_swept_round_a_closed_loop_makes_a_band_with_no_ends() {
    let mut d = Definition::default();
    let (p, lines) = rectangle_rail(&mut d);
    // A line 60 high standing on the rail at its first corner, square to the first side.
    let (a, b) = (on_plane(&mut d, &p[0], Plane::Yz, [n(0.), n(-30.), n(0.)]), on_plane(&mut d, &p[0], Plane::Yz, [n(0.), n(30.), n(0.)]));
    let upright = d.add_chain(&[a, b], false).unwrap();
    let id = d.add_sweep_section(&lines, &[upright], false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(!m.closed);
    near(m.area(), 60. * 6000., 1e-9);
}

// ---- Sharp corners and tangent joins ----

#[test]
fn a_chain_of_two_lines_at_a_right_angle_is_mitred_at_the_corner() {
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.]]);
    let lines = joined(&mut d, &p, false, Kind::Lines);
    let section = rectangle_on(&mut d, &p[0], Plane::Yz, 50., 30., Kind::Lines);
    let id = d.add_sweep_section(&lines, &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 6000. * 1800., 1e-9);
    // The section at the corner stands on the mitre, halfway round the turn.
    let on_mitre = m.vertices.iter().filter(|q| (q[0] + q[1] - 1000.).abs() < 1e-6).count();
    assert_eq!(on_mitre, 4, "{:?}", m.vertices);
}

#[test]
fn a_rail_turning_135_degrees_at_a_corner_is_still_mitred() {
    let mut d = Definition::default();
    let way = 135f64.to_radians();
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000. + 1000. * way.cos(), 1000. * way.sin(), 0.]]);
    let lines = joined(&mut d, &p, false, Kind::Lines);
    let section = rectangle_on(&mut d, &p[0], Plane::Yz, 25., 30., Kind::Lines);
    let id = d.add_sweep_section(&lines, &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 50. * 60. * 2000., 1e-9);
}

#[test]
fn a_rail_that_turns_back_too_sharply_is_refused_saying_so_and_nothing_is_made() {
    let mut d = Definition::default();
    let way = 170f64.to_radians();
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000. + 1000. * way.cos(), 1000. * way.sin(), 0.]]);
    let lines = joined(&mut d, &p, false, Kind::Lines);
    let section = rectangle_on(&mut d, &p[0], Plane::Yz, 25., 30., Kind::Lines);
    let before = d.clone();
    let e = d.add_sweep_section(&lines, &section, false).unwrap_err();
    assert!(e.contains("too sharply"), "{e}");
    assert_eq!(d, before);
}

#[test]
fn a_line_joined_tangent_to_a_spline_sweeps_without_a_crease_at_the_joint() {
    let mut d = Definition::default();
    // The spline through (1000, 0), (2000, 500) and (3000, 2000) is the parabola through them, which leaves its first point
    // heading along +x: the line runs into it tangent.
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [2000., 500., 0.], [3000., 2000., 0.]]);
    let line = d.add_chain(&[p[0].clone(), p[1].clone()], false).unwrap();
    let spline = d.add_spline(&p[1..], false).unwrap();
    let section = rectangle_on(&mut d, &p[0], Plane::Yz, 40., 25., Kind::Lines);
    let id = d.add_sweep_section(&[line.clone(), spline.clone()], &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 80. * 50. * (1000. + length_of(&d, &spline)), 5e-3);
    // The solid turns no more at the joint, its second station, than it does between any two of the spline's pieces.
    let t = turns(&ring_middles(&m, 4));
    let elsewhere = t[1..].iter().copied().fold(0., f64::max);
    assert!(t[0] <= elsewhere + 1e-9, "it turns {} degrees at the joint, at most {elsewhere} elsewhere", t[0]);
}

#[test]
fn a_closed_spline_rail_sweeps_to_a_ring_with_no_ends() {
    let mut d = Definition::default();
    let at: Vec<P3> = (0..8).map(|k| (45. * f64::from(k)).to_radians()).map(|a| [1000. * a.cos(), 1000. * a.sin(), 0.]).collect();
    let p = points(&mut d, &at);
    let ring = d.add_spline(&p, true).unwrap();
    // At (1000, 0) the closed spline heads along +y: the section on that point's XZ plane is square to it.
    let section = rectangle_on(&mut d, &p[0], Plane::Xz, 30., 20., Kind::Lines);
    let id = d.add_sweep_section(std::slice::from_ref(&ring), &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 60. * 40. * length_of(&d, &ring), 5e-3);
}

/// The spline through (0, 0), (1000, 1000) and (2000, 0): the parabola through them, an arch whose top heads along +x and
/// bends there with a radius of 500. Its id.
fn arch(d: &mut Definition) -> String {
    let p = points(d, &[[0., 0., 0.], [1000., 1000., 0.], [2000., 0., 0.]]);
    d.add_spline(&p, false).unwrap()
}

#[test]
fn a_section_on_a_point_hosted_at_the_top_of_an_arched_spline_is_square_to_it() {
    let mut d = Definition::default();
    let spline = arch(&mut d);
    // The hosted point's X runs along the spline there, so its YZ plane is square to the spline: the plane Revit draws on.
    let h = d.add_hosted_point(&spline, 0.5).unwrap();
    let section = rectangle_on(&mut d, &h, Plane::Yz, 50., 30., Kind::Lines);
    let id = d.add_sweep_section(std::slice::from_ref(&spline), &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 100. * 60. * length_of(&d, &spline), 0.01);
}

#[test]
fn a_closed_loop_of_two_arched_splines_sweeps_round_both_of_its_corners() {
    let mut d = Definition::default();
    // A lens: an arch under and an arch over, meeting at a corner of about 77 degrees at each end.
    let p = points(&mut d, &[[0., 0., 0.], [1000., -400., 0.], [2000., 0., 0.], [1000., 400., 0.]]);
    let under = d.add_spline(&[p[0].clone(), p[1].clone(), p[2].clone()], false).unwrap();
    let over = d.add_spline(&[p[2].clone(), p[3].clone(), p[0].clone()], false).unwrap();
    // Narrow across the rail and tall, on the point at the lower arch's middle.
    let h = d.add_hosted_point(&under, 0.5).unwrap();
    let section = rectangle_on(&mut d, &h, Plane::Yz, 10., 30., Kind::Lines);
    let id = d.add_sweep_section(&[under.clone(), over.clone()], &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 20. * 60. * (length_of(&d, &under) + length_of(&d, &over)), 5e-3);
    let (lo, hi) = bounds(&m);
    assert!(lo[0] < 0. && hi[0] > 2000. && lo[1] < -400. && hi[1] > 400., "{lo:?} {hi:?}");
}

// ---- Sections bigger than a bend ----

/// A spline round half a circle of radius 150, from (0, 0) heading +x to (0, 300) heading -x, its middle at (0, 150): its
/// points' ids and its own.
fn tight_bend(d: &mut Definition) -> (Vec<String>, String) {
    let at: Vec<P3> =
        (0..9).map(|k| (-90. + 22.5 * f64::from(k)).to_radians()).map(|a| [150. * a.cos(), 150. + 150. * a.sin(), 0.]).collect();
    let p = points(d, &at);
    let spline = d.add_spline(&p, false).unwrap();
    (p, spline)
}

#[test]
fn a_section_wider_than_the_rails_bend_is_refused_with_a_message_and_nothing_is_made() {
    let mut d = Definition::default();
    let (_, spline) = tight_bend(&mut d);
    // Halfway round the bend, a section 600 across centred on the rail: its inner half reaches 300 towards the bend's middle,
    // 150 away, so the solid would pass through itself there.
    let h = d.add_hosted_point(&spline, 0.5).unwrap();
    let section = rectangle_on(&mut d, &h, Plane::Yz, 300., 30., Kind::Lines);
    let before = d.clone();
    let e = d.add_sweep_section(std::slice::from_ref(&spline), &section, false).unwrap_err();
    assert!(!e.is_empty());
    assert_eq!(d, before);
}

#[test]
fn a_big_section_outside_a_tight_bend_sweeps() {
    let mut d = Definition::default();
    let (_, spline) = tight_bend(&mut d);
    let h = d.add_hosted_point(&spline, 0.5).unwrap();
    // 300 across, all of it on the bend's outside (the rail's right, as it turns left): from 10 to 310 off the rail.
    let section =
        loop_on(&mut d, &h, Plane::Yz, &[[n(-310.), n(-30.)], [n(-10.), n(-30.)], [n(-10.), n(30.)], [n(-310.), n(30.)]], Kind::Lines);
    let id = d.add_sweep_section(std::slice::from_ref(&spline), &section, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    // About its area round half a circle through its middle, 160 outside the rail: radius 310.
    near(m.signed_volume(), 300. * 60. * std::f64::consts::PI * 310., 0.03);
}

#[test]
fn a_section_whose_mitres_reach_past_the_next_corner_is_refused_with_a_message() {
    let mut d = Definition::default();
    // A U: out 1000, across 150, back 1000. A section 400 across, centred, reaches 200 inside each corner along the 150 between.
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 150., 0.], [0., 150., 0.]]);
    let lines = joined(&mut d, &p, false, Kind::Lines);
    let section = rectangle_on(&mut d, &p[0], Plane::Yz, 200., 30., Kind::Lines);
    let before = d.clone();
    let e = d.add_sweep_section(&lines, &section, false).unwrap_err();
    assert!(!e.is_empty());
    assert_eq!(d, before);
}

// ---- Rails and sections of many pieces ----

/// The closed spline through `count` points round a circle of radius `radius`, its middle at point `on`, on plane `plane` of
/// it: its id.
fn round_on(d: &mut Definition, on: &str, plane: Plane, radius: f64, count: u32) -> String {
    let round: Vec<String> = (0..count)
        .map(|k| (360. / f64::from(count) * f64::from(k)).to_radians())
        .map(|a| on_plane(d, on, plane, [n(radius * a.cos()), n(radius * a.sin()), n(0.)]))
        .collect();
    d.add_spline(&round, true).unwrap()
}

#[test]
fn a_round_section_sweeps_along_a_rail_of_ten_straight_two_point_splines() {
    let mut d = Definition::default();
    // A zigzag of ten legs 500 long, turning 30 degrees left and right in turn, each leg a two-point spline as he draws them.
    let (along, aside) = (500. * 15f64.to_radians().cos(), 500. * 15f64.to_radians().sin());
    let at: Vec<P3> = (0..=10).map(|k| [along * f64::from(k), if k % 2 == 1 { aside } else { 0. }, 0.]).collect();
    let p = points(&mut d, &at);
    let rail = joined(&mut d, &p, false, Kind::Splines);
    let h = d.add_hosted_point(&rail[0], 0.).unwrap();
    let section = round_on(&mut d, &h, Plane::Yz, 20., 8);
    let id = d.add_sweep_section(&rail, &[section], false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    // About a circle of radius 20 along 5000.
    near(m.signed_volume(), std::f64::consts::PI * 20. * 20. * 5000., 0.03);
}

#[test]
fn a_sweep_past_the_geometry_budget_says_what_to_draw_simpler() {
    let mut d = Definition::default();
    // A rail through 200 points round a circle of radius 10 m, and a section through 32: 200 rings of 256 points.
    let at: Vec<P3> = (0..200).map(|k| (1.8 * f64::from(k)).to_radians()).map(|a| [10000. * a.cos(), 10000. * a.sin(), 0.]).collect();
    let p = points(&mut d, &at);
    let ring = d.add_spline(&p, true).unwrap();
    let section = round_on(&mut d, &p[0], Plane::Xz, 30., 32);
    let before = d.clone();
    let e = d.add_sweep_section(&[ring], &[section], false).unwrap_err();
    assert!(e.contains("fewer") || e.contains("simpler"), "the message doesn't say what to change: {e}");
    assert_eq!(d, before);
}

// ---- Swept blends ----

/// A rail of one line along x between adaptive points at x = 0 and x = 2000: the points' ids and the line's.
fn straight_rail(d: &mut Definition) -> (String, String, String) {
    let (p1, p2) = (adaptive(d, [0., 0., 0.]), adaptive(d, [2000., 0., 0.]));
    let r = d.add_chain(&[p1.clone(), p2.clone()], false).unwrap();
    (p1, p2, r)
}

/// A triangle 200 across and 180 high on point `on`'s YZ plane, drawn with lines.
fn triangle_on(d: &mut Definition, on: &str) -> Vec<String> {
    loop_on(d, on, Plane::Yz, &[[n(-100.), n(-80.)], [n(100.), n(-80.)], [n(0.), n(100.)]], Kind::Lines)
}

#[test]
fn a_square_blended_into_a_triangle_makes_a_solid_between_the_two() {
    let mut d = Definition::default();
    let (p1, p2, r) = straight_rail(&mut d);
    let mut sections = rectangle_on(&mut d, &p1, Plane::Yz, 100., 100., Kind::Lines);
    sections.extend(triangle_on(&mut d, &p2));
    let id = d.add_swept_blend(&[r], &sections, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    let v = m.signed_volume();
    assert!(v > 2000. * 18000. && v < 2000. * 40000., "{v}");
    for c in [
        [0., -100., -100.],
        [0., 100., -100.],
        [0., 100., 100.],
        [0., -100., 100.],
        [2000., -100., -80.],
        [2000., 100., -80.],
        [2000., 0., 100.],
    ] {
        assert!(has_vertex(&m, c, 1e-6), "no corner at {c:?}");
    }
}

#[test]
fn a_square_of_two_point_splines_blended_into_a_triangle_of_lines_makes_a_solid() {
    let mut d = Definition::default();
    let (p1, p2, r) = straight_rail(&mut d);
    let mut sections = rectangle_on(&mut d, &p1, Plane::Yz, 100., 100., Kind::Splines);
    sections.extend(triangle_on(&mut d, &p2));
    let id = d.add_swept_blend(&[r], &sections, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    let v = m.signed_volume();
    assert!(v > 2000. * 18000. && v < 2000. * 40000., "{v}");
}

#[test]
fn a_square_blended_into_a_closed_spline_round_makes_a_solid() {
    let mut d = Definition::default();
    let (p1, p2, r) = straight_rail(&mut d);
    let mut sections = rectangle_on(&mut d, &p1, Plane::Yz, 100., 100., Kind::Lines);
    let round: Vec<String> = (0..8)
        .map(|k| (45. * f64::from(k)).to_radians())
        .map(|a| on_plane(&mut d, &p2, Plane::Yz, [n(80. * a.cos()), n(80. * a.sin()), n(0.)]))
        .collect();
    sections.push(d.add_spline(&round, true).unwrap());
    let id = d.add_swept_blend(&[r], &sections, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    let v = m.signed_volume();
    assert!(v > 2000. * 0.9 * std::f64::consts::PI * 80. * 80. && v < 2000. * 40000., "{v}");
}

#[test]
fn sections_of_three_four_and_six_corners_blend_one_into_the_next() {
    let mut d = Definition::default();
    let p = [adaptive(&mut d, [0., 0., 0.]), adaptive(&mut d, [1000., 0., 0.]), adaptive(&mut d, [2000., 0., 0.])];
    let r = d.add_chain(&p, false).unwrap();
    let mut sections = triangle_on(&mut d, &p[0]);
    sections.extend(rectangle_on(&mut d, &p[1], Plane::Yz, 60., 60., Kind::Lines));
    let hexagon: Vec<[Expr; 2]> = (0..6).map(|k| (60. * f64::from(k)).to_radians()).map(|a| [n(90. * a.cos()), n(90. * a.sin())]).collect();
    sections.extend(loop_on(&mut d, &p[2], Plane::Yz, &hexagon, Kind::Lines));
    let id = d.add_swept_blend(&[r], &sections, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    // Each section stands where it was drawn.
    for c in [[0., 0., 100.], [1000., 60., 60.], [1000., -60., -60.], [2000., 90., 0.], [2000., -90., 0.]] {
        assert!(has_vertex(&m, c, 1e-6), "no corner at {c:?}");
    }
}

#[test]
fn a_swept_blend_with_a_middle_section_on_a_point_hosted_on_its_rail_passes_through_it() {
    let mut d = Definition::default();
    let (p1, p2, r) = straight_rail(&mut d);
    let h = d.add_hosted_point(&r, 0.5).unwrap();
    let mut sections = rectangle_on(&mut d, &p1, Plane::Yz, 100., 100., Kind::Lines);
    sections.extend(rectangle_on(&mut d, &h, Plane::Yz, 50., 50., Kind::Lines));
    sections.extend(rectangle_on(&mut d, &p2, Plane::Yz, 100., 100., Kind::Lines));
    let id = d.add_swept_blend(&[r], &sections, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 2. * frustum(1000., 40000., 10000.), 1e-9);
    for (y, z) in [(-50., -50.), (50., -50.), (50., 50.), (-50., 50.)] {
        assert!(has_vertex(&m, [1000., y, z], 1e-6), "no corner at (1000, {y}, {z})");
    }
}

#[test]
fn a_swept_blend_along_a_chain_of_two_lines_at_a_right_angle_is_mitred() {
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 800., 0.]]);
    let lines = joined(&mut d, &p, false, Kind::Lines);
    let mut sections = rectangle_on(&mut d, &p[0], Plane::Yz, 50., 50., Kind::Lines);
    // At the far end the rail runs along +y: the point's XZ plane is square to it.
    sections.extend(rectangle_on(&mut d, &p[2], Plane::Xz, 50., 50., Kind::Lines));
    let id = d.add_swept_blend(&lines, &sections, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), 100. * 100. * 1800., 1e-9);
    assert!(m.vertices.iter().filter(|q| (q[0] + q[1] - 1000.).abs() < 1e-6).count() >= 4, "nothing on the mitre");
}

#[test]
fn a_swept_blend_along_a_line_joined_tangent_to_a_spline_makes_a_solid() {
    let mut d = Definition::default();
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [2000., 500., 0.], [3000., 2000., 0.]]);
    let line = d.add_chain(&[p[0].clone(), p[1].clone()], false).unwrap();
    let spline = d.add_spline(&p[1..], false).unwrap();
    let end = d.add_hosted_point(&spline, 1.).unwrap();
    let mut sections = rectangle_on(&mut d, &p[0], Plane::Yz, 40., 40., Kind::Lines);
    sections.extend(rectangle_on(&mut d, &end, Plane::Yz, 20., 20., Kind::Lines));
    let id = d.add_swept_blend(&[line, spline.clone()], &sections, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    let length = 1000. + length_of(&d, &spline);
    let v = m.signed_volume();
    assert!(v > 1600. * length && v < 6400. * length, "{v} along {length}");
}

#[test]
fn a_swept_blend_whose_sections_reach_past_a_short_leg_of_its_rail_is_refused_with_a_message() {
    let mut d = Definition::default();
    // An L: 1000 along x, then 150 along y. Squares 400 across at its ends: the inner corner of the turn's mitre reaches 200
    // along the short leg, past the end section 150 along it.
    let p = points(&mut d, &[[0., 0., 0.], [1000., 0., 0.], [1000., 150., 0.]]);
    let lines = joined(&mut d, &p, false, Kind::Lines);
    let mut sections = rectangle_on(&mut d, &p[0], Plane::Yz, 200., 200., Kind::Lines);
    sections.extend(rectangle_on(&mut d, &p[2], Plane::Xz, 200., 200., Kind::Lines));
    let before = d.clone();
    let e = d.add_swept_blend(&lines, &sections, false).unwrap_err();
    assert!(!e.is_empty());
    assert_eq!(d, before);
}

#[test]
fn a_swept_blend_along_a_closed_loop_is_refused_saying_its_rail_must_be_open() {
    let mut d = Definition::default();
    let (p, lines) = rectangle_rail(&mut d);
    let mut sections = rectangle_on(&mut d, &p[0], Plane::Yz, 50., 50., Kind::Lines);
    let h = d.add_hosted_point(&lines[0], 0.5).unwrap();
    sections.extend(rectangle_on(&mut d, &h, Plane::Yz, 30., 30., Kind::Lines));
    let before = d.clone();
    let e = d.add_swept_blend(&lines, &sections, false).unwrap_err();
    assert!(e.contains("open rail"), "{e}");
    assert_eq!(d, before);
}

#[test]
fn a_swept_blend_along_a_two_point_spline_is_the_one_along_the_line_between_its_points() {
    let mut d = Definition::default();
    let (p1, p2) = (adaptive(&mut d, [0., 0., 0.]), adaptive(&mut d, [2000., 0., 0.]));
    let r = d.add_spline(&[p1.clone(), p2.clone()], false).unwrap();
    let mut sections = rectangle_on(&mut d, &p1, Plane::Yz, 100., 100., Kind::Lines);
    sections.extend(rectangle_on(&mut d, &p2, Plane::Yz, 50., 50., Kind::Lines));
    let id = d.add_swept_blend(&[r], &sections, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), frustum(2000., 40000., 10000.), 1e-6);
}

#[test]
fn squares_of_two_point_splines_blend_along_a_rail_askew_to_every_axis() {
    let mut d = Definition::default();
    let (r, length) = askew_rail(&mut d);
    let (start, end) = (d.add_hosted_point(&r, 0.).unwrap(), d.add_hosted_point(&r, 1.).unwrap());
    let mut sections = rectangle_on(&mut d, &start, Plane::Yz, 100., 100., Kind::Splines);
    sections.extend(rectangle_on(&mut d, &end, Plane::Yz, 50., 50., Kind::Splines));
    let id = d.add_swept_blend(&[r], &sections, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    near(m.signed_volume(), frustum(length, 40000., 10000.), 1e-6);
}

#[test]
fn a_swept_blend_with_a_middle_section_at_the_top_of_an_arched_spline_passes_through_it() {
    let mut d = Definition::default();
    let spline = arch(&mut d);
    let mut sections = Vec::new();
    for (t, half) in [(0., 40.), (0.5, 20.), (1., 40.)] {
        let h = d.add_hosted_point(&spline, t).unwrap();
        sections.extend(rectangle_on(&mut d, &h, Plane::Yz, half, half, Kind::Lines));
    }
    let id = d.add_swept_blend(std::slice::from_ref(&spline), &sections, false).unwrap();
    let m = mesh(&d, &no_values(), &id);
    assert!(m.closed);
    // The middle section stands at the arch's top, (1000, 1000, 0), square to +x.
    for (y, z) in [(-20., -20.), (20., -20.), (20., 20.), (-20., 20.)] {
        assert!(has_vertex(&m, [1000., 1000. + y, z], 1e-6), "no corner at (1000, {}, {z})", 1000. + y);
    }
}

// ---- Flexing ----

#[test]
fn a_sweep_sized_by_a_type_parameter_flexes_when_the_type_changes() {
    let mut d = Definition::default();
    let (p1, _, r) = straight_rail(&mut d);
    let (w, mw, h, mh) = (formula("W / 2"), formula("-(W / 2)"), formula("H / 2"), formula("-(H / 2)"));
    let section = loop_on(&mut d, &p1, Plane::Yz, &[[mw.clone(), mh.clone()], [w.clone(), mh], [w, h.clone()], [mw, h]], Kind::Lines);
    let small = values(&[("W", 100.), ("H", 60.)]);
    let id = d.add_sweep_section_in(&small, Frame::default(), &[r], &section, false).unwrap();
    near(mesh(&d, &small, &id).signed_volume(), 100. * 60. * 2000., 1e-9);
    let wide = mesh(&d, &values(&[("W", 200.), ("H", 60.)]), &id);
    assert!(wide.closed);
    near(wide.signed_volume(), 200. * 60. * 2000., 1e-9);
}

#[test]
fn a_section_on_a_point_hosted_on_the_rail_follows_it_when_an_adaptive_point_is_moved() {
    let mut d = Definition::default();
    let (_, _, r) = straight_rail(&mut d);
    let h = d.add_hosted_point(&r, 0.).unwrap();
    let section = rectangle_on(&mut d, &h, Plane::Yz, 50., 30., Kind::Lines);
    let id = d.add_sweep_section(std::slice::from_ref(&r), &section, false).unwrap();
    // Point 2 dragged round to (1500, 1500): the rail turns 45 degrees and is 2121 long.
    let placement =
        Placement { frames: BTreeMap::from([(1, Frame::at([0., 0., 0.])), (2, Frame::at([1500., 1500., 0.]))]), ..Placement::default() };
    let m = built_at(&d, &no_values(), &placement, &id).unwrap();
    assert!(m.closed);
    near(m.signed_volume(), 6000. * 1500. * std::f64::consts::SQRT_2, 1e-9);
}

#[test]
fn a_swept_blend_flexes_when_a_type_parameter_resizes_its_end_section() {
    let mut d = Definition::default();
    let (p1, p2, r) = straight_rail(&mut d);
    let mut sections = rectangle_on(&mut d, &p1, Plane::Yz, 100., 100., Kind::Lines);
    let (h, m) = (formula("H"), formula("-H"));
    sections.extend(loop_on(
        &mut d,
        &p2,
        Plane::Yz,
        &[[m.clone(), m.clone()], [h.clone(), m.clone()], [h.clone(), h.clone()], [m, h]],
        Kind::Lines,
    ));
    let id = d.add_swept_blend_in(&values(&[("H", 50.)]), Frame::default(), &[r], &sections, false).unwrap();
    near(mesh(&d, &values(&[("H", 50.)]), &id).signed_volume(), frustum(2000., 40000., 10000.), 1e-9);
    let bigger = mesh(&d, &values(&[("H", 80.)]), &id);
    assert!(bigger.closed);
    near(bigger.signed_volume(), frustum(2000., 40000., 160. * 160.), 1e-9);
}

#[test]
fn a_sweep_flexed_into_too_sharp_a_turn_says_why_and_keeps_its_points() {
    let mut d = Definition::default();
    let p = [adaptive(&mut d, [0., 0., 0.]), adaptive(&mut d, [1000., 0., 0.]), adaptive(&mut d, [1000., 800., 0.])];
    let r = d.add_chain(&p, false).unwrap();
    let section = rectangle_on(&mut d, &p[0], Plane::Yz, 50., 30., Kind::Lines);
    let id = d.add_sweep_section(std::slice::from_ref(&r), &section, false).unwrap();
    // Point 3 dragged back almost onto the first piece.
    let placement = Placement {
        frames: BTreeMap::from([(1, Frame::at([0., 0., 0.])), (2, Frame::at([1000., 0., 0.])), (3, Frame::at([0., 50., 0.]))]),
        ..Placement::default()
    };
    let e = built_at(&d, &no_values(), &placement, &id).unwrap_err();
    assert!(e.contains("too sharply"), "{e}");
    let ev = d.evaluate(&no_values(), &placement);
    assert!(matches!(ev.values.get(&p[2]), Some(Evaluated::Point { .. })));
    assert!(matches!(ev.values.get(&r), Some(Evaluated::Curve { .. })));
}

// ---- Create Form ----

#[test]
fn create_form_with_a_closed_section_and_an_open_rail_makes_a_sweep_along_the_rail() {
    let mut d = Definition::default();
    let (p1, _, r) = straight_rail(&mut d);
    let section = rectangle_on(&mut d, &p1, Plane::Yz, 50., 30., Kind::Lines);
    let mut picked = vec![r];
    picked.extend(section);
    let id = d.create_form(&picked, 100., false).unwrap();
    let node = d.nodes.iter().find(|x| x.id == id).unwrap();
    assert!(matches!(node.operation, Operation::Sweep { .. }), "{:?}", node.operation);
    near(mesh(&d, &no_values(), &id).signed_volume(), 6000. * 2000., 1e-9);
}

#[test]
fn create_form_with_a_small_loop_square_to_a_closed_loop_sweeps_it_round() {
    let mut d = Definition::default();
    let (p, lines) = rectangle_rail(&mut d);
    let section = rectangle_on(&mut d, &p[0], Plane::Yz, 50., 30., Kind::Lines);
    let mut picked = lines;
    picked.extend(section);
    let id = d.create_form(&picked, 100., false).unwrap();
    let node = d.nodes.iter().find(|x| x.id == id).unwrap();
    assert!(matches!(node.operation, Operation::Sweep { .. }), "{:?}", node.operation);
    near(mesh(&d, &no_values(), &id).signed_volume(), FRAME_VOLUME, 1e-9);
}

#[test]
fn create_form_with_an_open_rail_and_two_closed_sections_makes_a_swept_blend() {
    let mut d = Definition::default();
    let (p1, p2, r) = straight_rail(&mut d);
    let mut picked = vec![r];
    picked.extend(rectangle_on(&mut d, &p1, Plane::Yz, 100., 100., Kind::Lines));
    picked.extend(rectangle_on(&mut d, &p2, Plane::Yz, 50., 50., Kind::Lines));
    let id = d.create_form(&picked, 100., false).unwrap();
    let node = d.nodes.iter().find(|x| x.id == id).unwrap();
    assert!(matches!(node.operation, Operation::SweptBlend { .. }), "{:?}", node.operation);
    near(mesh(&d, &no_values(), &id).signed_volume(), frustum(2000., 40000., 10000.), 1e-9);
}
