//! Splines through points, as Revit's Spline Through Points, and the lofts through them: a spline runs smooth through its
//! points (a parabola through three equally spaced ones exactly), a point stands on one, and a loft through three of them is
//! smooth both ways; a loft between two straight lines of a warped quad is the curved surface it spans.

use std::collections::BTreeMap;

use super::frame::norm;
use super::*;
use crate::view3d::{cross, dot, sub};

fn node(id: &str, operation: Operation) -> Node {
    Node { id: id.into(), name: id.into(), operation, appearance: Appearance::default() }
}

/// Placement points `p1`, `p2`, … at `at`, in that order.
fn points(at: &[P3]) -> Vec<Node> {
    at.iter()
        .zip(1..)
        .map(|(p, n)| {
            let host = Host::Adaptive { number: n, frame: Frame::at(*p), orients: OrientsTo::Host };
            node(&format!("p{n}"), Operation::Point { host, transform: Transform::default() })
        })
        .collect()
}

fn ids(of: &[u32]) -> Vec<String> {
    of.iter().map(|n| format!("p{n}")).collect()
}

fn evaluated(d: &Definition) -> Evaluation {
    d.check().unwrap_or_else(|e| panic!("{e}"));
    let r = d.evaluate(&BTreeMap::new(), &Placement::default());
    assert!(!r.failed(), "{:?}", r.diagnostics);
    r
}

fn curve(r: &Evaluation, id: &str) -> Curve {
    match r.values.get(id) {
        Some(Evaluated::Curve { curve }) => curve.clone(),
        other => panic!("`{id}` is no curve: {other:?}"),
    }
}

fn form(r: &Evaluation, id: &str) -> Mesh {
    match r.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) => mesh.clone(),
        other => panic!("`{id}` is no form: {other:?}"),
    }
}

fn near(a: P3, b: P3, tol: f64) {
    assert!(norm(sub(a, b)) < tol, "{a:?} is not {b:?}");
}

/// The widest angle, degrees, between the normals of two triangles of `mesh` that share an edge.
fn sharpest_fold(mesh: &Mesh) -> f64 {
    let normal = |f: &[usize; 3]| {
        let [a, b, c] = f.map(|i| mesh.vertices[i]);
        let n = cross(sub(b, a), sub(c, a));
        let l = norm(n);
        n.map(|x| x / l)
    };
    let mut edges: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (k, f) in mesh.faces.iter().enumerate() {
        for i in 0..3 {
            let (a, b) = (f[i], f[(i + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(k);
        }
    }
    edges
        .values()
        .filter(|faces| faces.len() == 2)
        .map(|faces| dot(normal(&mesh.faces[faces[0]]), normal(&mesh.faces[faces[1]])).clamp(-1., 1.).acos().to_degrees())
        .fold(0., f64::max)
}

#[test]
fn a_spline_runs_smooth_through_its_points_a_parabola_exactly() {
    let mut nodes = points(&[[0., 0., 0.], [1000., 0., 500.], [2000., 0., 0.]]);
    nodes.push(node("arch", Operation::Spline { points: ids(&[1, 2, 3]), closed: false }));
    let r = evaluated(&Definition { nodes, ..Definition::default() });
    let c = curve(&r, "arch");
    assert!(c.spline && !c.closed);
    // Through its points, at its spans' ends.
    near(c.point(0.), [0., 0., 0.], 1e-9);
    near(c.point(0.5), [1000., 0., 500.], 1e-9);
    near(c.point(1.), [2000., 0., 0.], 1e-9);
    // Three points equally spaced on a parabola: it is that parabola, z = 500 (1 - ((x - 1000) / 1000)²).
    for t in [0.1, 0.25, 0.4, 0.6, 0.75, 0.9] {
        let x = 2000. * t;
        near(c.point(t), [x, 0., 500. * (1. - ((x - 1000.) / 1000.).powi(2))], 1e-6);
    }
    // No kink where its spans meet.
    let (before, after) = (c.tangent(0.5 - 1e-7).unwrap(), c.tangent(0.5 + 1e-7).unwrap());
    assert!(dot(before, after) / (norm(before) * norm(after)) > 1. - 1e-9);
    // Its samples follow it, eight a span.
    assert_eq!(c.samples().len(), 2 * spline::SPLINE_STEPS + 1);
}

#[test]
fn a_closed_spline_goes_round_through_its_points_smooth_at_its_seam() {
    let mut nodes = points(&[[0., 0., 0.], [1000., 0., 0.], [1000., 1000., 0.], [0., 1000., 0.]]);
    nodes.push(node("ring", Operation::Spline { points: ids(&[1, 2, 3, 4]), closed: true }));
    let r = evaluated(&Definition { nodes, ..Definition::default() });
    let c = curve(&r, "ring");
    near(c.point(0.), [0., 0., 0.], 1e-9);
    near(c.point(0.25), [1000., 0., 0.], 1e-9);
    near(c.point(1.), [0., 0., 0.], 1e-9);
    // It bulges out of the square between its corners, as a round loop through them does.
    let middle = c.point(0.125);
    assert!(middle[1] < -1., "{middle:?}");
    // Round at its seam: the tangent coming in is the one going out.
    let (end, start) = (c.tangent(1. - 1e-7).unwrap(), c.tangent(1e-7).unwrap());
    assert!(dot(end, start) / (norm(end) * norm(start)) > 1. - 1e-9);
}

#[test]
fn a_point_hosted_on_a_spline_stands_on_it_and_a_spline_needs_its_points() {
    let mut d = Definition { nodes: points(&[[0., 0., 0.], [1000., 0., 500.], [2000., 0., 0.]]), ..Definition::default() };
    let arch = d.add_spline(&ids(&[1, 2, 3]), false).unwrap();
    let on = d.add_hosted_point(&arch, 0.25).unwrap();
    let r = evaluated(&d);
    let Some(Evaluated::Point { frame }) = r.values.get(&on) else { panic!("{on} is no point") };
    near(frame.origin, curve(&r, &arch).point(0.25), 1e-6);
    near(frame.origin, [500., 0., 375.], 1e-6);
    // Renamed with the points it runs through.
    assert!(matches!(&d.nodes.iter().find(|n| n.id == arch).unwrap().operation, Operation::Spline { points, .. } if points.len() == 3));
    // Too few points, or what isn't a point, refused.
    assert!(d.add_spline(&ids(&[1]), false).is_err());
    assert!(d.add_spline(&ids(&[1, 2]), true).is_err());
    assert!(d.add_spline(&[arch.clone(), "p1".into()], false).is_err());
    // A spline through a point twice over is a zero-length span: a diagnostic, never a panic.
    let mut nodes = points(&[[0., 0., 0.], [0., 0., 0.]]);
    nodes.push(node("dot", Operation::Spline { points: ids(&[1, 2]), closed: false }));
    nodes.push(node("tube", Operation::Loft { profiles: vec!["dot".into(), "dot".into()] }));
    let r = Definition { nodes, ..Definition::default() }.evaluate(&BTreeMap::new(), &Placement::default());
    assert!(r.failed());
}

#[test]
fn a_loft_through_three_splines_is_smooth_both_ways() {
    // Nine points of a dome, z = 600 - ((x - 1000)² + (y - 1000)²) / 5000: rows of three, one a spline.
    let z = |x: f64, y: f64| 600. - ((x - 1000.).powi(2) + (y - 1000.).powi(2)) / 5000.;
    let at: Vec<P3> =
        (0..3).flat_map(|j| (0..3).map(move |i| (f64::from(i) * 1000., f64::from(j) * 1000.))).map(|(x, y)| [x, y, z(x, y)]).collect();
    let mut nodes = points(&at);
    for (row, first) in [("near", 1), ("middle", 4), ("far", 7)] {
        nodes.push(node(row, Operation::Spline { points: ids(&[first, first + 1, first + 2]), closed: false }));
    }
    nodes.push(node("dome", Operation::Loft { profiles: vec!["near".into(), "middle".into(), "far".into()] }));
    let r = evaluated(&Definition { nodes, ..Definition::default() });
    let mesh = form(&r, "dome");
    // Fine both ways: sixteen pieces along each spline, sixteen across them.
    let steps = 2 * spline::SPLINE_STEPS;
    assert_eq!(mesh.vertices.len(), (steps + 1) * (steps + 1));
    assert_eq!(mesh.faces.len(), 2 * steps * steps);
    // On the dome itself, both ways quadratic: the splines and the loft across them are exact for it.
    for v in &mesh.vertices {
        assert!((v[2] - z(v[0], v[1])).abs() < 1e-6, "{v:?} is off the dome");
    }
    // Smooth: no fold between two triangles sharper than a few degrees.
    let fold = sharpest_fold(&mesh);
    assert!(fold < 4., "a fold of {fold}°");
}

#[test]
fn a_loft_between_two_straight_lines_of_a_warped_quad_is_the_curved_surface_they_span() {
    let at = [[0., 0., 0.], [1000., 0., 0.], [1000., 1000., 400.], [0., 1000., 0.]];
    let mut nodes = points(&at);
    nodes.push(node("near", Operation::Line { a: "p1".into(), b: "p2".into() }));
    nodes.push(node("far", Operation::Line { a: "p4".into(), b: "p3".into() }));
    nodes.push(node("sheet", Operation::Loft { profiles: vec!["near".into(), "far".into()] }));
    let r = evaluated(&Definition { nodes, ..Definition::default() });
    let mesh = form(&r, "sheet");
    // Not two triangles folded along a diagonal: a grid of them on the bilinear surface, its middle the corners' average.
    assert!(mesh.faces.len() > 2 * 16, "{} triangles", mesh.faces.len());
    assert!(mesh.vertices.iter().any(|v| norm(sub(*v, [500., 500., 100.])) < 1e-6));
    for v in &mesh.vertices {
        let (u, w) = (v[0] / 1000., v[1] / 1000.);
        assert!((v[2] - 400. * u * w).abs() < 1e-6, "{v:?} is off the bilinear surface");
    }
    // A flat one stays two triangles.
    let mut nodes = points(&[[0., 0., 0.], [1000., 0., 0.], [1000., 1000., 0.], [0., 1000., 0.]]);
    nodes.push(node("near", Operation::Line { a: "p1".into(), b: "p2".into() }));
    nodes.push(node("far", Operation::Line { a: "p4".into(), b: "p3".into() }));
    nodes.push(node("sheet", Operation::Loft { profiles: vec!["near".into(), "far".into()] }));
    assert_eq!(form(&evaluated(&Definition { nodes, ..Definition::default() }), "sheet").faces.len(), 2);
}

#[test]
fn a_closed_loft_between_warped_loops_is_a_closed_solid_with_curved_ends() {
    // Two loops of four points each, the top one warped: a solid, its ends the surfaces their corners span.
    let at = [
        [0., 0., 0.],
        [1000., 0., 0.],
        [1000., 1000., 0.],
        [0., 1000., 0.],
        [0., 0., 500.],
        [1000., 0., 500.],
        [1000., 1000., 900.],
        [0., 1000., 500.],
    ];
    let mut nodes = points(&at);
    nodes.push(node("bottom", Operation::Polyline { points: ids(&[1, 2, 3, 4]), closed: true }));
    nodes.push(node("top", Operation::Polyline { points: ids(&[5, 6, 7, 8]), closed: true }));
    nodes.push(node("block", Operation::Loft { profiles: vec!["bottom".into(), "top".into()] }));
    let r = evaluated(&Definition { nodes, ..Definition::default() });
    let mesh = form(&r, "block");
    assert!(mesh.closed);
    // Its top runs through the middle of its warped loop, the bilinear surface's (500, 500, 600).
    assert!(mesh.vertices.iter().any(|v| norm(sub(*v, [500., 500., 600.])) < 1e-6), "a curved top");
}

/// `count` points round a circle 10 m across, as far apart as each other.
fn circle(count: usize) -> Vec<P3> {
    let angle = |k: usize| std::f64::consts::TAU * k as f64 / count as f64;
    (0..count).map(|k| [5000. * angle(k).cos(), 5000. * angle(k).sin(), 0.]).collect()
}

#[test]
fn no_spline_open_or_closed_is_drawn_with_more_than_max_samples_points_and_a_sweep_stands_at_them() {
    // 32, 64 or 128 spans of eight, four or two pieces and an open one's last point would be 257.
    for (count, closed) in [(33, false), (65, false), (129, false), (256, false), (32, true), (64, true), (128, true), (256, true)] {
        let at = circle(count);
        let samples = spline::samples(&at, closed);
        assert!(samples.len() <= spline::MAX_SAMPLES, "{count} points, closed {closed}: {} samples", samples.len());
        // A sweep along it stands where it is drawn, a station a sample.
        let c = Curve { controls: at.iter().map(|p| Frame::at(*p)).collect(), closed, bezier: false, spline: true, conic: None };
        let stations = c.stations().unwrap();
        assert_eq!(stations.len(), samples.len(), "{count} points, closed {closed}");
        for ((p, _), q) in stations.iter().zip(&samples) {
            near(*p, *q, 1e-6);
        }
    }
    // A closed one still fills them, and one of fewer than 32 spans is still cut into eight pieces a span.
    assert_eq!(spline::samples(&circle(32), true).len(), spline::MAX_SAMPLES);
    for spans in 1..32 {
        assert_eq!((spline::steps(spans, false), spline::steps(spans, true)), (spline::SPLINE_STEPS, spline::SPLINE_STEPS));
    }
}

#[test]
fn a_loft_between_two_open_splines_through_33_points_each_builds_through_their_samples() {
    // Two rows of 33 points, the far one the near one moved a metre north: 32 spans each.
    let row = |y: f64| (0..33).map(move |k| [f64::from(k) * 100., y, 300. * (f64::from(k) / 5.).sin()]);
    let mut nodes = points(&row(0.).chain(row(1000.)).collect::<Vec<_>>());
    let numbers: Vec<u32> = (1..=66).collect();
    nodes.push(node("near", Operation::Spline { points: ids(&numbers[..33]), closed: false }));
    nodes.push(node("far", Operation::Spline { points: ids(&numbers[33..]), closed: false }));
    nodes.push(node("sheet", Operation::Loft { profiles: vec!["near".into(), "far".into()] }));
    let mut d = Definition { nodes, ..Definition::default() };
    // A point hosted on the near one where one of its samples is drawn.
    let drawn = spline::samples(&row(0.).collect::<Vec<_>>(), false);
    let k = drawn.len() / 3;
    let on = d.add_hosted_point("near", k as f64 / (drawn.len() - 1) as f64).unwrap();
    // Built: eight pieces a span and the last point would sample each profile 257 times, more than a loft takes.
    let r = evaluated(&d);
    assert!(drawn.len() <= spline::MAX_SAMPLES, "{} samples", drawn.len());
    let Some(Evaluated::Point { frame }) = r.values.get(&on) else { panic!("{on} is no point") };
    near(frame.origin, drawn[k], 1e-6);
    // Its rows are the splines' samples, point for point.
    let mesh = form(&r, "sheet");
    assert_eq!(mesh.vertices.len(), 2 * drawn.len());
    for (v, p) in mesh.vertices.iter().zip(&drawn) {
        near(*v, *p, 1e-6);
    }
}
