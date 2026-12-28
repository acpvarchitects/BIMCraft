//! Rectangle and Inscribed Polygon drawn in an adaptive family as the project's Draw panel draws them: corner points on the
//! work plane (hosted on a point's plane, they follow the point), and a line from each corner to the next, sharing them, so the
//! forms take them as one closed loop. All or nothing: a shape that can't be made changes nothing.
use super::*;
use crate::draw::{Options, Shape};
use crate::family::{CENTER_FRONT_BACK, REF_LEVEL};
use crate::geom::P2;

fn evaluated(d: &Definition) -> Evaluation {
    d.evaluate(&BTreeMap::new(), &d.preview)
}

fn level() -> WorkPlane {
    WorkPlane::default()
}

fn near(a: P3, b: P3) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
}

fn node<'a>(d: &'a Definition, id: &str) -> &'a Node {
    d.nodes.iter().find(|n| n.id == id).unwrap_or_else(|| panic!("no `{id}`"))
}

/// The corner each line starts from, in order round: the points the lines run between.
fn corners(d: &Definition, lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .map(|id| match &node(d, id).operation {
            Operation::Line { a, .. } => a.clone(),
            other => panic!("`{id}` is no line: {other:?}"),
        })
        .collect()
}

/// Where each of the corners is, as `d` evaluates them.
fn places(d: &Definition, ids: &[String]) -> Vec<P3> {
    let r = evaluated(d);
    ids.iter().map(|id| r.origin(id).unwrap_or_else(|| panic!("`{id}` is no point"))).collect()
}

/// Each line's two ends, as `d` evaluates them.
fn ends(d: &Definition, lines: &[String]) -> Vec<[P3; 2]> {
    let r = evaluated(d);
    lines
        .iter()
        .map(|id| match r.values.get(id) {
            Some(Evaluated::Curve { curve }) => {
                let at = |k: usize| curve.controls[k].origin;
                [at(0), at(curve.controls.len() - 1)]
            }
            other => panic!("`{id}` is no curve: {other:?}"),
        })
        .collect()
}

/// Point `id` turned `degrees` about its own Z, as its Rotation Angle (RotZ) turns it: its planes turn with it.
fn turn(d: &mut Definition, id: &str, degrees: f64) {
    match d.nodes.iter_mut().find(|n| n.id == id).map(|n| &mut n.operation) {
        Some(Operation::Point { transform, .. }) => transform.rotation[2] = Expr::Number(degrees),
        other => panic!("`{id}` is no point: {other:?}"),
    }
}

/// The lines, closing into one loop as the forms join them.
fn one_loop(d: &Definition, lines: &[String]) {
    let groups = chain::groups(lines, &evaluated(d)).unwrap();
    assert_eq!(groups.len(), 1, "{groups:?}");
    assert!(groups[0].closed && groups[0].gap.is_none(), "{groups:?}");
}

const SQUARE: [P3; 4] = [[0., 0., 0.], [2000., 0., 0.], [2000., 1500., 0.], [0., 1500., 0.]];

#[test]
fn a_rectangle_is_four_corner_points_and_four_lines_in_one_loop() {
    let mut d = Definition::default();
    let r = evaluated(&d);
    let lines = d.add_rectangle(&level(), &[Click::At(SQUARE[0]), Click::At(SQUARE[2])], &r, Planes::default()).unwrap();
    assert_eq!(lines.len(), 4);
    assert_eq!(d.nodes.len(), 8, "four corners and four lines: {:?}", d.nodes);
    let ids = corners(&d, &lines);
    for (k, id) in lines.iter().enumerate() {
        let line = node(&d, id);
        assert_eq!(line.operation, Operation::Line { a: ids[k].clone(), b: ids[(k + 1) % 4].clone() }, "each to the next, sharing it");
        assert_eq!(line.name, "Reference line");
    }
    // Free reference points on Ref. Level, drawn on it as Point Element draws them.
    for id in &ids {
        let point = node(&d, id);
        assert!(
            matches!(&point.operation, Operation::Point { host: Host::World { plane: Some(PlaneRef::Plane(REF_LEVEL)), .. }, .. }),
            "{point:?}"
        );
        assert_eq!(point.name, "Reference point");
    }
    let at = places(&d, &ids);
    for (p, want) in at.iter().zip(SQUARE) {
        assert!(near(*p, want), "{at:?}");
    }
    one_loop(&d, &lines);
}

#[test]
fn a_rectangle_on_a_points_plane_follows_the_point_and_its_turns() {
    let mut d = Definition::default();
    let p = d.add_point([1000., 500., 0.]);
    let plane = WorkPlane::Point { point: p.clone(), plane: Plane::Xz };
    let r = evaluated(&d);
    // The point's XZ plane: its X along the family's, its Y up.
    let lines = d.add_rectangle(&plane, &[Click::At([1200., 500., 100.]), Click::At([1800., 500., 900.])], &r, Planes::default()).unwrap();
    let ids = corners(&d, &lines);
    let want: [P3; 4] = [[1200., 500., 100.], [1800., 500., 100.], [1800., 500., 900.], [1200., 500., 900.]];
    for (q, w) in places(&d, &ids).iter().zip(want) {
        assert!(near(*q, w), "{q:?} at {w:?}");
    }
    for id in &ids {
        assert!(
            matches!(&node(&d, id).operation, Operation::Point { host: Host::Plane { point, plane: Plane::Xz }, .. } if *point == p),
            "hosted on the point's plane: {:?}",
            node(&d, id)
        );
        assert_eq!(node(&d, id).name, "Hosted point");
    }
    // The point moved, the rectangle with it.
    let r = evaluated(&d);
    d.move_point(&p, &r, [1300., 800., 0.]).unwrap();
    for (q, w) in places(&d, &ids).iter().zip(want) {
        assert!(near(*q, [w[0] + 300., w[1] + 300., w[2]]), "{q:?}");
    }
    // Turned a quarter about its Z, the rectangle turns with it: its X now along the family's Y.
    turn(&mut d, &p, 90.);
    let turned: [P3; 4] = [[1300., 1000., 100.], [1300., 1600., 100.], [1300., 1600., 900.], [1300., 1000., 900.]];
    for (q, w) in places(&d, &ids).iter().zip(turned) {
        assert!(near(*q, w), "{q:?} at {w:?}");
    }
    one_loop(&d, &lines);
}

#[test]
fn a_rectangle_takes_a_corner_point_on_its_plane_and_a_new_one_under_a_point_off_it() {
    let mut d = Definition::default();
    let on = d.add_point([0., 0., 0.]);
    let off = d.add_point([2000., 1500., 700.]);
    let r = evaluated(&d);
    let lines = d.add_rectangle(&level(), &[Click::Point(on.clone()), Click::Point(off.clone())], &r, Planes::default()).unwrap();
    let ids = corners(&d, &lines);
    assert_eq!(ids[0], on, "the point clicked on the plane is the corner");
    assert!(!ids.contains(&off), "the point above it is no corner: {ids:?}");
    assert_eq!(d.nodes.len(), 2 + 3 + 4, "three new corners and four lines");
    for (q, w) in places(&d, &ids).iter().zip(SQUARE) {
        assert!(near(*q, w), "the new corner under the point above: {q:?} at {w:?}");
    }
    assert!(near(places(&d, &[off])[0], [2000., 1500., 700.]), "the point above stays where it is");
    one_loop(&d, &lines);
}

#[test]
fn a_rectangle_with_no_width_or_out_of_range_changes_nothing() {
    let mut d = Definition::default();
    let p = d.add_point([0., 0., 0.]);
    // A point turned 30° about Z: a work plane whose rectangles reach further out than their clicks.
    let turned = d.add_point([0., 0., 0.]);
    turn(&mut d, &turned, 30.);
    let before = d.clone();
    let r = evaluated(&d);
    let at = |x: f64, y: f64| Click::At([x, y, 0.]);
    let cases: Vec<(WorkPlane, Vec<Click>)> = vec![
        // A side of no length, one shorter than the tolerance, the same point twice.
        (level(), vec![at(0., 0.), at(2000., 0.)]),
        (level(), vec![at(0., 0.), at(0.5, 1000.)]),
        (level(), vec![Click::Point(p.clone()), Click::Point(p.clone())]),
        // Hostile places.
        (level(), vec![at(0., 0.), at(f64::NAN, 1000.)]),
        (level(), vec![at(0., 0.), at(f64::INFINITY, 1000.)]),
        (level(), vec![at(0., 0.), at(1e300, 1000.)]),
        (level(), vec![at(-2e9, 0.), at(1000., 1000.)]),
        // Clicks within range, a corner out of it: on the turned plane, one corner at y = 1.17e9.
        (WorkPlane::Point { point: turned.clone(), plane: Plane::Xy }, vec![at(9.9e8, 0.), at(0., 9.9e8)]),
        // Too few clicks, too many, a point that isn't there, a plane that isn't.
        (level(), vec![at(0., 0.)]),
        (level(), vec![at(0., 0.), at(1000., 1000.), at(2000., 0.)]),
        (level(), vec![Click::Point("nothing".into()), at(1000., 1000.)]),
        (WorkPlane::Point { point: "nothing".into(), plane: Plane::Xy }, vec![at(0., 0.), at(1000., 1000.)]),
    ];
    for (plane, clicks) in cases {
        let made = d.add_rectangle(&plane, &clicks, &r, Planes::default());
        assert!(made.is_err(), "{clicks:?}: {made:?}");
        assert_eq!(d, before, "{clicks:?} changed nothing");
    }
}

#[test]
fn an_inscribed_polygon_has_its_sides_and_a_corner_where_clicked() {
    // Sides as the project's Options Bar reads them: 3 to 360, fewer taken as 3 and more as 360.
    for (sides, made) in [(3, 3), (6, 6), (360, 360), (2, 3), (0, 3), (361, 360), (usize::MAX, 360)] {
        let mut d = Definition::default();
        let r = evaluated(&d);
        let o = Options { sides, ..Options::default() };
        let clicks = [Click::At([1000., 1000., 0.]), Click::At([1000., 3000., 0.])];
        let lines = d.add_polygon(&level(), &clicks, &o, &r, Planes::default()).unwrap();
        assert_eq!(lines.len(), made, "{sides} sides");
        assert_eq!(d.nodes.len(), 2 * made, "a corner and a line for each side, the centre no element");
        let ids = corners(&d, &lines);
        let at = places(&d, &ids);
        assert!(near(at[0], [1000., 3000., 0.]), "a corner where clicked: {:?}", at[0]);
        for q in &at {
            assert!(((q[0] - 1000.).hypot(q[1] - 1000.) - 2000.).abs() < 1e-6 && q[2] == 0., "round the centre: {q:?}");
        }
        one_loop(&d, &lines);
    }
    // With a Radius, the centre alone: its first corner along the work plane's X.
    let o = Options { sides: 4, radius: Some(500.), offset: 0. };
    let mut d = Definition::default();
    let r = evaluated(&d);
    let lines = d.add_polygon(&level(), &[Click::At([1000., 1000., 0.])], &o, &r, Planes::default()).unwrap();
    let at = places(&d, &corners(&d, &lines));
    let want: [P3; 4] = [[1500., 1000., 0.], [1000., 1500., 0.], [500., 1000., 0.], [1000., 500., 0.]];
    for (q, w) in at.iter().zip(want) {
        assert!(near(*q, w), "{at:?}");
    }
    // On Center (Front/Back), whose X is the family's and whose Y is up: the first corner along X, on the plane.
    let front = WorkPlane::Plane(PlaneRef::Plane(CENTER_FRONT_BACK));
    let mut d = Definition::default();
    let r = evaluated(&d);
    let lines = d.add_polygon(&front, &[Click::At([1000., 0., 2000.])], &o, &r, Planes::default()).unwrap();
    let at = places(&d, &corners(&d, &lines));
    assert!(near(at[0], [1500., 0., 2000.]) && near(at[1], [1000., 0., 2500.]), "{at:?}");
}

#[test]
fn a_polygon_that_cannot_be_made_changes_nothing() {
    let mut d = Definition::default();
    let p = d.add_point([1000., 0., 0.]);
    let before = d.clone();
    let r = evaluated(&d);
    let at = |x: f64, y: f64| Click::At([x, y, 0.]);
    let sized = |r: f64| Options { radius: Some(r), ..Options::default() };
    let cases: Vec<(Vec<Click>, Options)> = vec![
        // A corner on the centre, or less than a millimetre from it.
        (vec![at(0., 0.), at(0., 0.)], Options::default()),
        (vec![Click::Point(p.clone()), Click::Point(p.clone())], Options::default()),
        (vec![at(0., 0.), at(0.4, 0.)], Options::default()),
        // Sides too short to see: 360 of them round a radius of 10 mm.
        (vec![at(0., 0.), at(10., 0.)], Options { sides: 360, ..Options::default() }),
        // Hostile places and radii.
        (vec![at(f64::NAN, 0.), at(1000., 0.)], Options::default()),
        (vec![at(0., 0.), at(1e300, 0.)], Options::default()),
        (vec![at(0., 0.)], sized(1e300)),
        (vec![at(0., 0.)], sized(f64::INFINITY)),
        // A Radius NaN or of no length is none: the polygon takes two clicks.
        (vec![at(0., 0.)], sized(f64::NAN)),
        (vec![at(0., 0.)], sized(0.)),
        (vec![at(0., 0.)], sized(-500.)),
        // A Radius and two clicks: the polygon takes one.
        (vec![at(0., 0.), at(1000., 0.)], sized(500.)),
        (vec![], Options::default()),
    ];
    for (clicks, o) in cases {
        let made = d.add_polygon(&level(), &clicks, &o, &r, Planes::default());
        assert!(made.is_err(), "{clicks:?} {o:?}: {made:?}");
        assert_eq!(d, before, "{clicks:?} {o:?} changed nothing");
    }
}

#[test]
fn a_polygon_past_the_element_cap_changes_nothing() {
    let mut d = Definition::default();
    let o = Options { sides: 360, ..Options::default() };
    let r = evaluated(&d);
    d.add_polygon(&level(), &[Click::At([0., 0., 0.]), Click::At([5000., 0., 0.])], &o, &r, Planes::default()).unwrap();
    assert_eq!(d.nodes.len(), 720, "360 corners and 360 lines");
    let before = d.clone();
    let r = evaluated(&d);
    let e = d.add_polygon(&level(), &[Click::At([20000., 0., 0.]), Click::At([25000., 0., 0.])], &o, &r, Planes::default()).unwrap_err();
    assert!(e.contains(&MAX_NODES.to_string()), "{e}");
    assert_eq!(d, before);
    // One that fills the family to the cap is made: 152 sides are 304 elements, 1024 in all.
    let o = Options { sides: 152, ..Options::default() };
    d.add_polygon(&level(), &[Click::At([20000., 0., 0.]), Click::At([25000., 0., 0.])], &o, &r, Planes::default()).unwrap();
    assert_eq!(d.nodes.len(), MAX_NODES);
    // Full, a rectangle is refused too, and changes nothing.
    let before = d.clone();
    let r = evaluated(&d);
    assert!(d.add_rectangle(&level(), &[Click::At([0., 9000., 0.]), Click::At([1000., 9500., 0.])], &r, Planes::default()).is_err());
    assert_eq!(d, before);
}

#[test]
fn a_hexagon_extrudes_to_its_area_times_its_depth() {
    let mut d = Definition::default();
    let r = evaluated(&d);
    let lines = d
        .add_polygon(&level(), &[Click::At([0., 0., 0.]), Click::At([1000., 0., 0.])], &Options::default(), &r, Planes::default())
        .unwrap();
    assert_eq!(lines.len(), 6);
    let made = d.add_extrusion_in(&BTreeMap::new(), Frame::default(), &lines, 300., false).unwrap();
    assert_eq!(made.len(), 1, "one form of the one loop");
    let r = evaluated(&d);
    assert!(!r.failed(), "{:?}", r.diagnostics);
    let Some(Evaluated::Form { mesh, .. }) = r.values.get(&made[0]) else { panic!("no form: {:?}", r.values.get(&made[0])) };
    assert!(mesh.closed);
    // A regular hexagon of circumradius R is 3√3/2·R² across.
    let area = 1.5 * 3f64.sqrt() * 1000. * 1000.;
    assert!((mesh.signed_volume().abs() - area * 300.).abs() < 1., "{}", mesh.signed_volume());
}

#[test]
fn the_preview_outline_is_what_the_click_makes() {
    let mut base = Definition::default();
    let p = base.add_point([500., -300., 200.]);
    let on_point = WorkPlane::Point { point: p, plane: Plane::Yz };
    let pentagon = Options { sides: 5, ..Options::default() };
    let sized = Options { sides: 7, radius: Some(800.), offset: 0. };
    let cases: Vec<(Shape, WorkPlane, Vec<Click>, Options)> = vec![
        (Shape::Rectangle, level(), vec![Click::At([-500., 200., 0.]), Click::At([1500., 1700., 0.])], Options::default()),
        (Shape::Rectangle, on_point.clone(), vec![Click::At([500., 100., 300.]), Click::At([500., 900., 1100.])], Options::default()),
        (Shape::Inscribed, level(), vec![Click::At([0., 0., 0.]), Click::At([700., 400., 0.])], pentagon),
        (Shape::Inscribed, on_point, vec![Click::At([500., 0., 500.])], sized),
    ];
    for (shape, plane, clicks, o) in cases {
        let mut d = base.clone();
        let r = evaluated(&d);
        let Some((Click::At(cursor), held)) = clicks.split_last() else { panic!("a last click") };
        let outline = shape_outline(shape, &plane, held, *cursor, &o, &r, Planes::default());
        let lines = match shape {
            Shape::Rectangle => d.add_rectangle(&plane, &clicks, &r, Planes::default()),
            _ => d.add_polygon(&plane, &clicks, &o, &r, Planes::default()),
        }
        .unwrap();
        let made = ends(&d, &lines);
        assert_eq!(outline.len(), made.len(), "{shape:?}");
        for (a, b) in outline.iter().zip(&made) {
            assert!(near(a[0], b[0]) && near(a[1], b[1]), "{shape:?}: {a:?} drawn, {b:?} made");
        }
    }
    // A rectangle's first corner to come: nothing shown yet; its first corner clicked, a line to the pointer while it has no
    // width.
    let r = evaluated(&base);
    assert!(shape_outline(Shape::Rectangle, &level(), &[], [100., 100., 0.], &Options::default(), &r, Planes::default()).is_empty());
    let flat =
        shape_outline(Shape::Rectangle, &level(), &[Click::At([0.; 3])], [1000., 0., 0.], &Options::default(), &r, Planes::default());
    assert_eq!(flat.len(), 1);
    assert!(near(flat[0][0], [0.; 3]) && near(flat[0][1], [1000., 0., 0.]), "{flat:?}");
    // A pointer at no place shows nothing.
    let nowhere = [f64::NAN, 0., 0.];
    assert!(
        shape_outline(Shape::Inscribed, &level(), &[Click::At([0.; 3])], nowhere, &Options::default(), &r, Planes::default()).is_empty()
    );
}

#[test]
fn make_adaptive_takes_the_corners_on_ref_level_and_refuses_hosted_ones() {
    let mut d = Definition::default();
    let r = evaluated(&d);
    let lines = d.add_rectangle(&level(), &[Click::At(SQUARE[0]), Click::At(SQUARE[2])], &r, Planes::default()).unwrap();
    let ids = corners(&d, &lines);
    for (k, id) in ids.iter().enumerate() {
        assert_eq!(d.make_adaptive(id), Ok(k as u32 + 1), "a four-point panel's points");
    }
    let r = evaluated(&d);
    assert!(!r.failed(), "{:?}", r.diagnostics);
    for (q, w) in places(&d, &ids).iter().zip(SQUARE) {
        assert!(near(*q, w), "where they were: {q:?}");
    }
    one_loop(&d, &lines);
    // Drawn on a point's plane its corners are hosted there, and stay so: Make Adaptive says why.
    let mut d = Definition::default();
    let p = d.add_point([0., 0., 0.]);
    let r = evaluated(&d);
    let plane = WorkPlane::Point { point: p, plane: Plane::Xy };
    let lines = d.add_rectangle(&plane, &[Click::At([100., 100., 0.]), Click::At([900., 700., 0.])], &r, Planes::default()).unwrap();
    let first = corners(&d, &lines)[0].clone();
    let before = d.clone();
    assert_eq!(d.make_adaptive(&first), Err(format!("`{first}` is hosted: only a point on the work plane can be made adaptive")));
    assert_eq!(d, before);
}

#[test]
fn a_rectangle_has_the_corners_the_projects_rectangle_has_from_the_same_clicks() {
    let (a, b) = (P2(300., -200.), P2(-1700., 1300.));
    let project = crate::draw::make(Shape::Rectangle, &[a, b], &Options::default(), None).unwrap();
    let mut d = Definition::default();
    let r = evaluated(&d);
    let lines = d.add_rectangle(&level(), &[Click::At([a.0, a.1, 0.]), Click::At([b.0, b.1, 0.])], &r, Planes::default()).unwrap();
    let made = ends(&d, &lines);
    assert_eq!(project.len(), made.len());
    for (c, m) in project.iter().zip(&made) {
        let (s, e) = (c.start(), c.end());
        assert!(near([s.0, s.1, 0.], m[0]) && near([e.0, e.1, 0.], m[1]), "{c:?} in the project, {m:?} here");
    }
}

#[test]
fn a_spline_past_its_points_and_a_point_past_the_element_cap_are_refused() {
    let mut d = Definition::default();
    let ids: Vec<String> = (0..257).map(|k| d.add_point([f64::from(k) * 100., 0., 0.])).collect();
    let e = d.add_spline(&ids, false).unwrap_err();
    assert!(e.contains("256"), "{e}");
    assert!(d.add_spline(&ids[..256], false).is_ok());
    while d.nodes.len() < MAX_NODES {
        d.add_point([0., 100. * d.nodes.len() as f64, 0.]);
    }
    let full = d.clone();
    let r = evaluated(&d);
    let e = d.add_point_on(&level(), [0.; 3], &r, Planes::default()).unwrap_err();
    assert!(e.contains(&MAX_NODES.to_string()), "{e}");
    assert!(d.add_spline(&ids[..3], false).is_err());
    assert_eq!(d, full, "nothing added past the cap");
}
