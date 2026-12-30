//! Circle, Center-ends Arc and Ellipse drawn in an adaptive family: a circle and an ellipse about a point, in its plane, their
//! radii tied to parameters; an arc through three points, joined to the lines drawn from its ends. The forms, the points hosted
//! on them, Move, Rotate and Copy take them as they take a line.
use super::*;
use crate::draw::Options;
use crate::family::{CENTER_FRONT_BACK, REF_LEVEL};
use std::f64::consts::{PI, TAU};

fn evaluated(d: &Definition) -> Evaluation {
    d.evaluate(&BTreeMap::new(), &d.preview)
}

fn sound(d: &Definition) -> Evaluation {
    d.check().unwrap();
    let r = evaluated(d);
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    r
}

fn level() -> WorkPlane {
    WorkPlane::default()
}

fn near(a: P3, b: P3) -> bool {
    norm(sub(a, b)) < 1e-6
}

fn curve_of(r: &Evaluation, id: &str) -> Curve {
    match r.values.get(id) {
        Some(Evaluated::Curve { curve }) => curve.clone(),
        other => panic!("`{id}` is no curve: {other:?}"),
    }
}

fn mesh_of(r: &Evaluation, id: &str) -> Mesh {
    match r.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) => mesh.clone(),
        other => panic!("`{id}` is no form: {other:?}"),
    }
}

/// What a closed mesh holds, mm³.
fn volume(m: &Mesh) -> f64 {
    m.triangles().iter().map(|t| dot(t[0], cross(t[1], t[2]))).sum::<f64>().abs() / 6.
}

fn operation<'a>(d: &'a mut Definition, id: &str) -> &'a mut Operation {
    &mut d.nodes.iter_mut().find(|n| n.id == id).unwrap_or_else(|| panic!("no `{id}`")).operation
}

fn points(d: &Definition) -> usize {
    d.nodes.iter().filter(|n| matches!(n.operation, Operation::Point { .. })).count()
}

fn circle(d: &mut Definition, clicks: &[Click]) -> String {
    let r = evaluated(d);
    let made = d.add_circle(&level(), clicks, &Options::default(), &r, Planes::default()).unwrap();
    assert_eq!(made.len(), 1);
    made[0].clone()
}

fn arc(d: &mut Definition, clicks: &[Click]) -> String {
    let r = evaluated(d);
    d.add_arc(&level(), clicks, &r, Planes::default()).unwrap()[0].clone()
}

fn ellipse(d: &mut Definition, clicks: &[Click]) -> String {
    let r = evaluated(d);
    d.add_ellipse(&level(), clicks, &r, Planes::default()).unwrap()[0].clone()
}

#[test]
fn a_circle_is_a_point_at_its_centre_and_one_closed_curve() {
    let mut d = Definition::default();
    let id = circle(&mut d, &[Click::At([100., 200., 0.]), Click::At([400., 600., 0.])]);
    assert_eq!((points(&d), d.nodes.len()), (1, 2), "its centre, and no point on it");
    assert!(matches!(operation(&mut d, &id), Operation::Circle { radius: Expr::Number(r), .. } if (*r - 500.).abs() < 1e-9));
    let c = curve_of(&sound(&d), &id);
    assert!(c.closed);
    let samples = c.samples();
    assert_eq!(samples.len(), 64);
    for p in samples {
        assert!((norm(sub(p, [100., 200., 0.])) - 500.).abs() < 1e-6 && p[2].abs() < 1e-9, "{p:?}");
    }
}

#[test]
fn a_circle_with_a_radius_set_takes_its_centre_alone() {
    let mut d = Definition::default();
    let r = evaluated(&d);
    let options = Options { radius: Some(250.), ..Options::default() };
    let id = d.add_circle(&level(), &[Click::At([0.; 3])], &options, &r, Planes::default()).unwrap()[0].clone();
    assert!(matches!(operation(&mut d, &id), Operation::Circle { radius: Expr::Number(r), .. } if *r == 250.));
}

#[test]
fn a_circle_about_a_point_follows_it_and_its_parameter() {
    let mut d = Definition::default();
    let p = d.add_point([0.; 3]);
    let id = circle(&mut d, &[Click::Point(p.clone()), Click::At([300., 0., 0.])]);
    assert_eq!(points(&d), 1, "the point clicked is the centre");
    if let Operation::Circle { radius, .. } = operation(&mut d, &id) {
        *radius = Expr::Formula("Size / 2".into());
    }
    d.move_elements(&[p], [0., 0., 700.], &evaluated(&d)).unwrap();
    d.check().unwrap();
    let r = d.evaluate(&BTreeMap::from([("Size".to_string(), Val::Number(900.))]), &d.preview);
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    assert!(near(curve_of(&r, &id).point(0.), [450., 0., 700.]));
    // The parameter gone or a radius of nothing: said, not drawn.
    for size in [0., -10.] {
        let r = d.evaluate(&BTreeMap::from([("Size".to_string(), Val::Number(size))]), &d.preview);
        assert!(!r.values.contains_key(&id) && r.diagnostics.iter().any(|e| e.node == id && !e.warning), "{size}");
    }
    assert_eq!(d.exprs().iter().filter(|(n, _)| *n == id).count(), 1, "the radius is one of the family's formulas");
}

#[test]
fn a_circle_stands_in_the_work_plane_whichever_plane_of_its_centre_that_is() {
    // On the front plane, about a point of the level: the point's own XZ plane is it.
    let front = WorkPlane::Plane(PlaneRef::Plane(CENTER_FRONT_BACK));
    let mut d = Definition::default();
    let p = d.add_point([0.; 3]);
    let r = evaluated(&d);
    let id =
        d.add_circle(&front, &[Click::Point(p.clone()), Click::At([0., 0., 200.])], &Options::default(), &r, Planes::default()).unwrap()[0]
            .clone();
    assert_eq!(points(&d), 1);
    assert!(curve_of(&sound(&d), &id).samples().iter().all(|p| p[1].abs() < 1e-9), "upright");
    // About a point turned out of every plane: a new centre there, on the work plane.
    let mut d = Definition::default();
    let p = d.add_point([0.; 3]);
    if let Operation::Point { transform, .. } = operation(&mut d, &p) {
        transform.rotation = [Expr::Number(30.), Expr::Number(20.), Expr::Number(0.)];
    }
    let id = circle(&mut d, &[Click::Point(p), Click::At([200., 0., 0.])]);
    assert_eq!(points(&d), 2);
    assert!(curve_of(&sound(&d), &id).samples().iter().all(|p| p[2].abs() < 1e-9), "flat on the level");
}

#[test]
fn a_circle_on_a_points_plane_turns_with_the_point() {
    let mut d = Definition::default();
    let p = d.add_point([0.; 3]);
    let plane = WorkPlane::Point { point: p.clone(), plane: Plane::Yz };
    let r = evaluated(&d);
    let id =
        d.add_circle(&plane, &[Click::Point(p.clone()), Click::At([0., 100., 0.])], &Options::default(), &r, Planes::default()).unwrap()[0]
            .clone();
    assert!(curve_of(&sound(&d), &id).samples().iter().all(|p| p[0].abs() < 1e-9));
    if let Operation::Point { transform, .. } = operation(&mut d, &p) {
        transform.rotation[2] = Expr::Number(90.);
    }
    assert!(curve_of(&sound(&d), &id).samples().iter().all(|p| p[1].abs() < 1e-9), "turned a quarter with its point");
}

#[test]
fn an_arc_runs_through_its_points_the_shorter_way() {
    let mut d = Definition::default();
    let id = arc(&mut d, &[Click::At([0.; 3]), Click::At([1000., 0., 0.]), Click::At([0., 3000., 0.])]);
    assert_eq!(points(&d), 3, "its two ends and one between them");
    let c = curve_of(&sound(&d), &id);
    assert!(!c.closed);
    assert!(near(c.point(0.), [1000., 0., 0.]) && near(c.point(1.), [0., 1000., 0.]), "it ends towards the third click, on the circle");
    assert!(near(c.point(0.5), [1000. * (PI / 4.).cos(), 1000. * (PI / 4.).sin(), 0.]));
    assert_eq!(c.samples().len(), 17, "a quarter of 64 pieces");
    // The other way round, and half a turn.
    let mut d = Definition::default();
    let id = arc(&mut d, &[Click::At([0.; 3]), Click::At([1000., 0., 0.]), Click::At([0., -10., 0.])]);
    assert!(curve_of(&sound(&d), &id).point(0.5)[1] < -700.);
    let mut d = Definition::default();
    let id = arc(&mut d, &[Click::At([0.; 3]), Click::At([1000., 0., 0.]), Click::At([-5., 0., 0.])]);
    assert!(near(curve_of(&sound(&d), &id).point(1.), [-1000., 0., 0.]));
}

#[test]
fn an_arc_and_the_lines_from_its_ends_stay_one_loop() {
    let mut d = Definition::default();
    let a = d.add_point([1000., 0., 0.]);
    let id = arc(&mut d, &[Click::At([0.; 3]), Click::Point(a.clone()), Click::At([0., 1000., 0.])]);
    let Operation::Arc { start, end, .. } = operation(&mut d, &id).clone() else { panic!("no arc") };
    assert_eq!(start, a, "the point clicked is its start");
    let o = d.add_point([0.; 3]);
    let l1 = d.add_chain(&[end.clone(), o.clone()], false).unwrap();
    let l2 = d.add_chain(&[o, a.clone()], false).unwrap();
    let curves = [id.clone(), l1, l2];
    let form = d.add_extrusion(&curves, 100., false).unwrap()[0].clone();
    let held = volume(&mesh_of(&sound(&d), &form));
    let exact = PI * 1e6 / 4. * 100.;
    assert!((held - exact).abs() < exact * 0.002, "{held} for {exact}");
    // Its end pulled up: the arc and the lines still meet there.
    d.move_elements(&[end], [0., 200., 0.], &evaluated(&d)).unwrap();
    let groups = chain::groups(&curves, &sound(&d)).unwrap();
    assert!(groups.len() == 1 && groups[0].closed, "{groups:?}");
}

#[test]
fn an_arc_whose_points_come_into_a_line_says_so() {
    let mut d = Definition::default();
    let ids: Vec<String> = [[0.; 3], [500., 0., 0.], [1000., 0., 0.]].into_iter().map(|p| d.add_point(p)).collect();
    d.nodes.push(Node {
        id: "arc".into(),
        name: String::new(),
        operation: Operation::Arc { start: ids[0].clone(), through: ids[1].clone(), end: ids[2].clone() },
        appearance: Appearance::default(),
    });
    let r = evaluated(&d);
    assert!(r.diagnostics.iter().any(|e| e.node == "arc" && e.message.contains("in a line")), "{:?}", r.diagnostics);
    assert!(!r.values.contains_key("arc"));
}

#[test]
fn an_ellipse_keeps_its_first_axis_and_turns_with_rotate() {
    let mut d = Definition::default();
    let id = ellipse(&mut d, &[Click::At([0.; 3]), Click::At([300., 300., 0.]), Click::At([-70., 70., 0.])]);
    let Operation::Ellipse { radii: [Expr::Number(a), Expr::Number(b)], rotation: Expr::Number(turn), .. } = operation(&mut d, &id).clone()
    else {
        panic!("numbers")
    };
    assert!((a - 300. * 2f64.sqrt()).abs() < 1e-6 && (b - 70. * 2f64.sqrt()).abs() < 1e-6 && (turn - 45.).abs() < 1e-9, "{a} {b} {turn}");
    let c = curve_of(&sound(&d), &id);
    assert!(c.closed && near(c.point(0.), [300., 300., 0.]) && near(c.point(0.25), [-70., 70., 0.]));
    d.rotate_elements(std::slice::from_ref(&id), [0.; 3], [0., 0., 1.], 90., &evaluated(&d)).unwrap();
    assert!(near(curve_of(&sound(&d), &id).point(0.), [-300., 300., 0.]), "turned in its plane, not only its centre");
    d.rotate_elements(std::slice::from_ref(&id), [0.; 3], [0., 0., -1.], 90., &evaluated(&d)).unwrap();
    assert!(near(curve_of(&sound(&d), &id).point(0.), [300., 300., 0.]), "and back, seen from below");
}

#[test]
fn shapes_that_cant_be_made_change_nothing() {
    let mut d = Definition::default();
    let r = evaluated(&d);
    let o = Click::At([0.; 3]);
    let planes = Planes::default();
    assert!(d.add_circle(&level(), &[o.clone(), o.clone()], &Options::default(), &r, planes).is_err(), "no radius");
    assert!(d.add_circle(&level(), std::slice::from_ref(&o), &Options::default(), &r, planes).is_err(), "one click");
    assert!(d.add_circle(&level(), &[o.clone(), Click::At([f64::NAN, 0., 0.])], &Options::default(), &r, planes).is_err());
    assert!(d.add_circle(&level(), &[o.clone(), Click::At([1e12, 0., 0.])], &Options::default(), &r, planes).is_err());
    assert!(d.add_arc(&level(), &[o.clone(), Click::At([100., 0., 0.]), Click::At([200., 0., 0.])], &r, planes).is_err(), "no turn");
    assert!(d.add_arc(&level(), &[o.clone(), o.clone(), Click::At([200., 0., 0.])], &r, planes).is_err());
    assert!(d.add_ellipse(&level(), &[o.clone(), Click::At([100., 0., 0.]), Click::At([50., 0., 0.])], &r, planes).is_err(), "flat");
    let gone = WorkPlane::Point { point: "gone".into(), plane: Plane::Xy };
    assert!(d.add_circle(&gone, &[o.clone(), Click::At([100., 0., 0.])], &Options::default(), &r, planes).is_err());
    assert!(d.nodes.is_empty(), "{:?}", d.nodes);
    // Full: not even its centre.
    while d.nodes.len() < MAX_NODES - 1 {
        d.add_point([0.; 3]);
    }
    let r = Evaluation::default();
    assert!(d.add_circle(&level(), &[o.clone(), Click::At([100., 0., 0.])], &Options::default(), &r, planes).is_err());
    assert!(d.add_arc(&level(), &[o, Click::At([100., 0., 0.]), Click::At([0., 100., 0.])], &r, planes).is_err());
    assert_eq!(d.nodes.len(), MAX_NODES - 1);
}

#[test]
fn a_hostile_file_is_refused_or_diagnosed_never_a_crash() {
    for (radius, shown) in [("1e300", false), ("-5", false), ("0", false), ("\"nothing\"", false), ("1e9", true), ("5", true)] {
        let text = format!(
            r#"{{"nodes": [{{"id": "p", "operation": {{"kind": "point", "host": {{"type": "world"}}}}}},
                {{"id": "c", "operation": {{"kind": "circle", "centre": "p", "radius": {radius}}}}},
                {{"id": "e", "operation": {{"kind": "ellipse", "centre": "p", "plane": "yz", "radii": [{radius}, 10], "rotation": 15}}}}]}}"#
        );
        let d: Definition = serde_json::from_str(&text).unwrap();
        d.check().unwrap();
        let r = evaluated(&d);
        assert_eq!((r.values.contains_key("c"), r.values.contains_key("e")), (shown, shown), "{radius}: {:?}", r.diagnostics);
        // Written and read again, the same.
        let again: Definition = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(again, d);
    }
    // A centre that is a curve, or missing.
    let text = r#"{"nodes": [{"id": "c", "operation": {"kind": "circle", "centre": "c2", "radius": 5}},
        {"id": "c2", "operation": {"kind": "circle", "centre": "gone", "radius": 5}}]}"#;
    let d: Definition = serde_json::from_str(text).unwrap();
    assert!(evaluated(&d).values.is_empty());
}

#[test]
fn the_forms_take_a_circle() {
    let mut d = Definition::default();
    let id = circle(&mut d, &[Click::At([0.; 3]), Click::At([100., 0., 0.])]);
    let form = d.add_extrusion(std::slice::from_ref(&id), 1000., false).unwrap()[0].clone();
    let mesh = mesh_of(&sound(&d), &form);
    let exact = PI * 1e4 * 1000.;
    assert!(mesh.closed && (volume(&mesh) - exact).abs() < exact * 0.002, "{} for {exact}", volume(&mesh));
    d.add_patch(std::slice::from_ref(&id)).unwrap();
    // Carried along an arc, and turned about a line: a bent pipe and a ring.
    let mut d = Definition::default();
    let rail = arc(&mut d, &[Click::At([0.; 3]), Click::At([1000., 0., 0.]), Click::At([0., 1000., 0.])]);
    let front = WorkPlane::Plane(PlaneRef::Plane(CENTER_FRONT_BACK));
    let r = evaluated(&d);
    let section = d
        .add_circle(&front, &[Click::At([1000., 0., 0.]), Click::At([1050., 0., 0.])], &Options::default(), &r, Planes::default())
        .unwrap()[0]
        .clone();
    let pipe = d.add_sweep_section(std::slice::from_ref(&rail), std::slice::from_ref(&section), false).unwrap();
    let exact = PI * 2500. * 1000. * PI / 2.;
    let held = volume(&mesh_of(&sound(&d), &pipe));
    assert!((held - exact).abs() < exact * 0.01, "{held} for {exact}");
    let (a, b) = (d.add_point([0.; 3]), d.add_point([0., 0., 500.]));
    let axis = d.add_chain(&[a, b], false).unwrap();
    let ring = d.add_revolve(std::slice::from_ref(&section), &axis, false).unwrap();
    let exact = PI * 2500. * 1000. * TAU;
    let held = volume(&mesh_of(&sound(&d), &ring));
    assert!((held - exact).abs() < exact * 0.02, "{held} for {exact}");
    // An arc is no axis, though it has two ends.
    assert!(d.add_revolve(&[section], &rail, false).is_err());
}

#[test]
fn a_loft_through_three_circles_is_smooth() {
    let mut d = Definition::default();
    let r = evaluated(&d);
    let rings: Vec<String> = [(0., 100.), (500., 200.), (1000., 100.)]
        .into_iter()
        .map(|(z, radius)| {
            let p = d.add_point([0., 0., z]);
            d.nodes.push(Node {
                id: format!("ring{z}"),
                name: String::new(),
                operation: Operation::Circle { centre: p, plane: Plane::Xy, radius: Expr::Number(radius) },
                appearance: Appearance::default(),
            });
            format!("ring{z}")
        })
        .collect();
    drop(r);
    let form = d.add_loft(&rings, false).unwrap();
    let mesh = mesh_of(&sound(&d), &form);
    assert!(mesh.closed);
    let at_quarter = mesh.vertices.iter().filter(|p| (p[2] - 250.).abs() < 1.).map(|p| p[0].hypot(p[1])).fold(0., f64::max);
    assert!(at_quarter > 165., "a curve through the rings, not a straight line between two (150): {at_quarter}");
}

#[test]
fn points_are_hosted_on_a_circle_and_an_arc() {
    let mut d = Definition::default();
    let id = circle(&mut d, &[Click::At([0.; 3]), Click::At([100., 0., 0.])]);
    let p = d.add_hosted_point(&id, 0.25).unwrap();
    assert!(near(sound(&d).origin(&p).unwrap(), [0., 100., 0.]), "on the circle itself, not on a chord");
    let mut at = |measurement, value: f64, from_end| {
        if let Operation::Point { host: Host::Curve { location, .. }, .. } = operation(&mut d, &p) {
            *location = CurveLocation { measurement, value: Expr::Number(value), from_end };
        }
        evaluated(&d).origin(&p)
    };
    assert!(near(at(Measurement::Angle, 90., false).unwrap(), [0., 100., 0.]));
    assert!(near(at(Measurement::Angle, 90., true).unwrap(), [0., -100., 0.]));
    assert!(near(at(Measurement::NonNormalizedCurveParameter, PI, false).unwrap(), [-100., 0., 0.]));
    assert!(near(at(Measurement::SegmentLength, 50. * PI, false).unwrap(), [0., 100., 0.]), "exactly, round the arc");
    assert!(near(at(Measurement::ChordLength, 100. * 2f64.sqrt(), false).unwrap(), [0., 100., 0.]));
    assert!(at(Measurement::Angle, 361., false).is_none() && at(Measurement::SegmentLength, 700., false).is_none());
}

#[test]
fn copy_move_and_filter_take_them_as_curves() {
    let mut d = Definition::default();
    let ids = [
        circle(&mut d, &[Click::At([0.; 3]), Click::At([100., 0., 0.])]),
        arc(&mut d, &[Click::At([1000., 0., 0.]), Click::At([1100., 0., 0.]), Click::At([1000., 100., 0.])]),
        ellipse(&mut d, &[Click::At([2000., 0., 0.]), Click::At([2100., 0., 0.]), Click::At([2000., 50., 0.])]),
    ];
    for id in &ids {
        assert_eq!(crate::family::select::adaptive_kind(&d, id), Some(crate::family::select::Kind::ReferenceLine));
    }
    let before = evaluated(&d);
    let made = d.copy_elements(&ids, [0., 0., 300.], &before).unwrap();
    let after = sound(&d);
    let curves: Vec<&String> = made.iter().filter(|id| matches!(after.values.get(*id), Some(Evaluated::Curve { .. }))).collect();
    assert_eq!(curves.len(), 3);
    for (was, copy) in ids.iter().zip(curves) {
        let (a, b) = (curve_of(&after, was).point(0.3), curve_of(&after, copy).point(0.3));
        assert!(near(add(a, [0., 0., 300.]), b), "{was} {copy}: {a:?} {b:?}");
    }
    // A centre deleted takes its circle with it.
    let Operation::Circle { centre, .. } = operation(&mut d, &ids[0]).clone() else { panic!("no circle") };
    d.remove(&[centre]);
    assert!(!d.nodes.iter().any(|n| n.id == ids[0]));
}

#[test]
fn the_outline_is_what_the_click_makes() {
    use crate::draw::Shape;
    let r = Evaluation::default();
    let show = |shape, clicks: &[Click], cursor| shape_outline(shape, &level(), clicks, cursor, &Options::default(), &r, Planes::default());
    let round = show(Shape::Circle, &[Click::At([0.; 3])], [100., 0., 0.]);
    assert!(round.len() > 20 && round.iter().flatten().all(|p| (norm(*p) - 100.).abs() < 1e-6), "{}", round.len());
    let quarter = show(Shape::CentreArc, &[Click::At([0.; 3]), Click::At([100., 0., 0.])], [0., 500., 0.]);
    assert!(near(quarter[0][0], [100., 0., 0.]) && near(quarter[quarter.len() - 1][1], [0., 100., 0.]), "{quarter:?}");
    assert_eq!(show(Shape::CentreArc, &[Click::At([0.; 3])], [100., 0., 0.]).len(), 1, "the radius being drawn");
    assert!(REF_LEVEL != CENTER_FRONT_BACK);
}

/// A circle or an ellipse added about a new point at `centre`, whose axes are the family's: its id is `name`.
fn round(d: &mut Definition, name: &str, centre: P3, plane: Plane, radii: [f64; 2], rotation: f64) -> String {
    let centre = d.add_point(centre);
    let operation = if radii[0] == radii[1] {
        Operation::Circle { centre, plane, radius: Expr::Number(radii[0]) }
    } else {
        Operation::Ellipse { centre, plane, radii: radii.map(Expr::Number), rotation: Expr::Number(rotation) }
    };
    d.nodes.push(Node { id: name.into(), name: name.into(), operation, appearance: Appearance::default() });
    name.into()
}

#[test]
fn a_loft_joins_round_profiles_wherever_each_begins() {
    // A circle to an ellipse: the same solid whichever end of its first axis the ellipse was drawn to, and either way round.
    let held = |rotation: f64, over: bool| {
        let mut d = Definition::default();
        let a = round(&mut d, "a", [0.; 3], Plane::Xy, [100., 100.], 0.);
        let b = round(&mut d, "b", [0., 0., 1000.], Plane::Xy, [200., 100.], rotation);
        if over {
            // Its centre turned over: it runs round the other way.
            let Operation::Ellipse { centre, .. } = operation(&mut d, &b).clone() else { panic!("no ellipse") };
            if let Operation::Point { transform, .. } = operation(&mut d, &centre) {
                transform.rotation[0] = Expr::Number(180.);
            }
        }
        let form = d.add_loft(&[a, b], false).unwrap();
        volume(&mesh_of(&sound(&d), &form))
    };
    let exact = PI * 1e4 * 1000. * 1.5;
    for (rotation, over) in [(0., false), (180., false), (90., false), (37., false), (0., true), (180., true)] {
        let v = held(rotation, over);
        assert!((v - exact).abs() < exact * 0.01, "{rotation} {over}: {v} for {exact}");
    }
    // A square drawn from its lower left corner to a circle: it swells from one to the other and never narrows.
    let mut d = Definition::default();
    let corners: Vec<String> =
        [[-100., -100., 0.], [100., -100., 0.], [100., 100., 0.], [-100., 100., 0.]].into_iter().map(|p| d.add_point(p)).collect();
    let square = d.add_chain(&corners, true).unwrap();
    let ring = round(&mut d, "ring", [0., 0., 500.], Plane::Xy, [100., 100.], 0.);
    let form = d.add_loft(&[square, ring], false).unwrap();
    let v = volume(&mesh_of(&sound(&d), &form));
    let (big, small) = (4e4 * 500., PI * 1e4 * 500.);
    assert!(v < big && v > small, "{v} between {small} and {big}");
}

#[test]
fn a_loft_through_many_circles_is_made_with_fewer_rows() {
    let mut d = Definition::default();
    let rings: Vec<String> = (0..40)
        .map(|k| {
            let r = 500. - 5. * f64::from(k);
            round(&mut d, &format!("ring{k}"), [0., 0., 300. * f64::from(k)], Plane::Xy, [r, r], 0.)
        })
        .collect();
    let form = d.add_loft(&rings, false).unwrap();
    let mesh = mesh_of(&sound(&d), &form);
    assert!(mesh.closed && mesh.vertices.len() <= 4096 + 128, "{}", mesh.vertices.len());
}

#[test]
fn a_round_section_is_drawn_coarser_where_a_long_rail_needs_it() {
    // A rounded rectangle, 68 points round: with the circle's 64 that is past the budget.
    let mut d = Definition::default();
    let at = |d: &mut Definition, c: P3, a: P3, b: P3| arc(d, &[Click::At(c), Click::At(a), Click::At(b)]);
    let (w, h, r) = (2000., 1000., 200.);
    let centres = [[w, h, 0.], [-w, h, 0.], [-w, -h, 0.], [w, -h, 0.]];
    let ways = [[r, 0., 0.], [0., r, 0.], [-r, 0., 0.], [0., -r, 0.]];
    let arcs: Vec<String> = (0..4).map(|k| at(&mut d, centres[k], add(centres[k], ways[k]), add(centres[k], ways[(k + 1) % 4]))).collect();
    let mut rail = arcs.clone();
    for k in 0..4 {
        let Operation::Arc { end, .. } = operation(&mut d, &arcs[k]).clone() else { panic!("no arc") };
        let Operation::Arc { start, .. } = operation(&mut d, &arcs[(k + 1) % 4]).clone() else { panic!("no arc") };
        rail.push(d.add_chain(&[end, start], false).unwrap());
    }
    let section = round(&mut d, "section", [w + r, 0., 0.], Plane::Xz, [20., 20.], 0.);
    let form = d.add_sweep_section(&rail, &[section], false).unwrap();
    let length = 4. * (w + h) + TAU * r;
    let exact = PI * 400. * length;
    let held = volume(&mesh_of(&sound(&d), &form));
    assert!((held - exact).abs() < exact * 0.02, "{held} for {exact}");
}

#[test]
fn a_section_square_to_an_ellipse_at_its_sharp_end_is_taken() {
    let mut d = Definition::default();
    let rail = round(&mut d, "rail", [0.; 3], Plane::Xy, [200., 100.], 0.);
    let section = round(&mut d, "section", [200., 0., 0.], Plane::Xz, [10., 10.], 0.);
    d.add_sweep_section(std::slice::from_ref(&rail), &[section], false).unwrap();
    sound(&d);
    // One that leans well off it is still refused.
    let mut d = Definition::default();
    let rail = round(&mut d, "rail", [0.; 3], Plane::Xy, [200., 100.], 0.);
    let section = round(&mut d, "section", [200., 0., 0.], Plane::Xz, [10., 10.], 0.);
    let Operation::Circle { centre, .. } = operation(&mut d, &section).clone() else { panic!("no circle") };
    if let Operation::Point { transform, .. } = operation(&mut d, &centre) {
        transform.rotation[0] = Expr::Number(15.);
    }
    assert!(d.add_sweep_section(&[rail], &[section], false).is_err());
}

#[test]
fn a_swept_blend_takes_a_section_beside_the_end_of_an_arc() {
    let blend = |first: P3| {
        let mut d = Definition::default();
        let rail = arc(&mut d, &[Click::At([0.; 3]), Click::At([1000., 0., 0.]), Click::At([0., 1000., 0.])]);
        let a = round(&mut d, "a", first, Plane::Xz, [20., 20.], 0.);
        let b = round(&mut d, "b", [0., 1000., 0.], Plane::Yz, [40., 40.], 0.);
        d.add_swept_blend(&[rail], &[a, b], false).map(|_| ())
    };
    blend([1000., 0., 0.]).unwrap();
    blend([1100., 0., 0.]).unwrap();
    assert!(blend([1100., -30., 0.]).is_err(), "off its end");
}

#[test]
fn rotate_turns_an_upright_circle_with_its_rail() {
    let mut d = Definition::default();
    let rail = arc(&mut d, &[Click::At([0.; 3]), Click::At([1000., 0., 0.]), Click::At([0., 1000., 0.])]);
    let section = round(&mut d, "section", [1000., 0., 0.], Plane::Xz, [50., 50.], 0.);
    let pipe = d.add_sweep_section(&[rail], &[section], false).unwrap();
    let before = volume(&mesh_of(&sound(&d), &pipe));
    for (axis, degrees) in [([0., 0., 1.], 90.), ([0., 0., 1.], 33.), ([1., 0., 0.], 70.)] {
        d.rotate_elements(std::slice::from_ref(&pipe), [0.; 3], axis, degrees, &evaluated(&d)).unwrap();
        let after = volume(&mesh_of(&sound(&d), &pipe));
        // The rail's own points keep their axes, so off the level the pipe twists a little more along it.
        assert!((after - before).abs() < before * 0.005, "{after} for {before}");
    }
}

#[test]
fn rotate_turns_an_ellipse_once_whatever_its_centre_is_on() {
    let mut d = Definition::default();
    let ends = [d.add_point([0.; 3]), d.add_point([1000., 0., 0.])];
    let line = d.add_chain(&ends, false).unwrap();
    let centre = d.add_hosted_point(&line, 0.5).unwrap();
    d.nodes.push(Node {
        id: "e".into(),
        name: "e".into(),
        operation: Operation::Ellipse {
            centre,
            plane: Plane::Xy,
            radii: [Expr::Number(200.), Expr::Number(100.)],
            rotation: Expr::Number(0.),
        },
        appearance: Appearance::default(),
    });
    // How far the ellipse's first axis is off the line it was drawn along.
    let off = |d: &Definition| {
        let r = sound(d);
        let (c, l) = (curve_of(&r, "e"), curve_of(&r, &line));
        let along = unit(sub(l.point(1.), l.point(0.))).unwrap();
        1. - dot(unit(sub(c.point(0.), c.point(0.5))).unwrap(), along).abs()
    };
    assert!(off(&d) < 1e-9);
    d.rotate_elements(&[line.clone(), "e".into()], [0.; 3], [0., 0., 1.], 90., &evaluated(&d)).unwrap();
    assert!(off(&d) < 1e-9, "it turned with its line, once");
    // Alone, it turns on its line.
    d.rotate_elements(&["e".into()], [0.; 3], [0., 0., 1.], 90., &evaluated(&d)).unwrap();
    assert!(off(&d) > 0.99, "{}", off(&d));
}
