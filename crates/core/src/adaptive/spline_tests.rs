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
    let on = d.add_hosted_point("near", curve(&evaluated(&d), "near").marks()[k]).unwrap();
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

/// Numbers three by three, as points.
fn threes(of: &[f64]) -> Vec<P3> {
    of.chunks(3).map(|p| [p[0], p[1], p[2]]).collect()
}

#[test]
fn a_spline_through_points_at_uneven_distances_is_revits() {
    // Curves by points made in Revit 2024: their points, their length and where they are at each quarter of their parameter.
    let measured: [(&[f64], f64, &[f64]); 5] = [
        (
            &[0., 0., 0., 1000., 500., 0., 4000., 0., 300.],
            4273.484142,
            &[931.75, 478.062, -1.828, 1909.0001, 637.416, 47.5626, 2931.75, 478.062, 148.172],
        ),
        (
            &[0., 0., 0., 1000., 500., 0., 4000., 0., 300., 4500., 2000., 0.],
            6528.789761,
            &[1461.8982, 491.1512, 36.9896, 3103.4597, 95.0528, 222.1828, 4318.2914, 151.428, 296.2846],
        ),
        (
            &[0., 0., 0., 1000., 0., 0., 2000., 1000., 0., 3000., 1000., 0.],
            3541.460414,
            &[882.5825, -70.0825, 0., 1500., 500., 0., 2117.4175, 1070.0825, 0.],
        ),
        (
            &[0., 0., 0., 500., 800., 0., 3000., 700., 200., 3300., -900., 0., 7000., 0., 0.],
            10856.101909,
            &[1862.432, 1164.6394, 130.135, 3297.7737, -214.9676, 107.8244, 3499.824, -2107.0962, -253.0006],
        ),
        (
            &[0., 0., 0., 1000., 300., 0., 1500., 2000., 500., 5000., 1500., 0., 5400., 1000., 0., 9000., 3000., 1000.],
            13121.963308,
            &[1475.9934, 1961.6271, 492.2751, 4260.8438, 2017.9548, 115.1144, 5960.3325, 120.0285, 241.0786],
        ),
    ];
    for (through, length, quarters) in measured {
        let through = threes(through);
        let numbers: Vec<u32> = (1..).take(through.len()).collect();
        let mut nodes = points(&through);
        nodes.push(node("s", Operation::Spline { points: ids(&numbers), closed: false }));
        let c = curve(&evaluated(&Definition { nodes, ..Definition::default() }), "s");
        for (k, want) in threes(quarters).into_iter().enumerate() {
            near(c.point((k + 1) as f64 / 4.), want, 1e-3);
        }
        // It runs through each of its points, and turns there without a kink.
        for (t, p) in spline::Spline::through(&through, false).at_points().into_iter().zip(&through) {
            near(c.point(t), *p, 1e-6);
            if t > 0. && t < 1. {
                let (a, b) = (c.tangent(t - 1e-9).unwrap(), c.tangent(t + 1e-9).unwrap());
                assert!(dot(a, b) > 1. - 1e-9, "a kink at {p:?}");
            }
        }
        let walk = c.walk();
        let fine: Vec<P3> = (0..=20_000).map(|i| walk.point(i as f64 / 20_000.)).collect();
        let long: f64 = fine.windows(2).map(|w| norm(sub(w[1], w[0]))).sum();
        assert!((long - length).abs() < 1e-5 * length, "{long} mm long, {length} in Revit");
        // Not normalized, its parameter is in mm of the distances between its points, as Revit's.
        let apart: f64 = through.windows(2).map(|w| norm(sub(w[1], w[0]))).sum();
        let at = CurveLocation { measurement: Measurement::NonNormalizedCurveParameter, value: Expr::Number(apart / 4.), from_end: false };
        assert!((c.parameter(&at, &BTreeMap::new()).unwrap() - 0.25).abs() < 1e-12);
    }
}

#[test]
fn a_length_along_a_spline_is_measured_from_its_start_whatever_the_distances_between_its_points() {
    let at = [[0., 0., 0.], [1000., 500., 0.], [4000., 0., 300.]];
    let mut nodes = points(&at);
    nodes.push(node("s", Operation::Spline { points: ids(&[1, 2, 3]), closed: false }));
    let c = curve(&evaluated(&Definition { nodes, ..Definition::default() }), "s");
    let half = CurveLocation { measurement: Measurement::NormalizedSegmentLength, value: Expr::Number(0.5), from_end: false };
    let t = c.parameter(&half, &BTreeMap::new()).unwrap();
    let walk = c.walk();
    let long = |a: f64, b: f64| -> f64 {
        let at = |i: i32| walk.point(a + (b - a) * f64::from(i) / 5000.);
        (0..5000).map(|i| norm(sub(at(i + 1), at(i)))).sum()
    };
    assert!((long(0., t) - long(t, 1.)).abs() < 1., "{} and {}", long(0., t), long(t, 1.));
}

#[test]
fn a_closed_spline_bends_as_smoothly_at_its_first_point_as_at_the_others() {
    let at = [[0., 0., 0.], [3000., 0., 0.], [3500., 1000., 200.], [0., 2500., 0.], [-400., 2000., 0.]];
    let s = spline::Spline::through(&at, true);
    // How its direction changes, by the same step either side of each point: as much before as after, so its bend goes on.
    let h = 1e-4;
    for t in s.at_points() {
        let wrap = |t: f64| t.rem_euclid(1.);
        let (a, b, c) = (s.at(wrap(t - h)).1, s.at(wrap(t)).1, s.at(wrap(t + h)).1);
        assert!(norm(sub(sub(c, b), sub(b, a))) < 0.02 * norm(sub(c, a)).max(1e-9), "at {t}: {a:?} {b:?} {c:?}");
    }
    near(s.at(0.).0, at[0], 1e-9);
    near(s.at(1.).0, at[0], 1e-9);
}

#[test]
fn a_spline_being_drawn_with_a_point_twice_over_is_never_infinite() {
    for at in [vec![], vec![[1., 2., 3.]], vec![[1., 2., 3.]; 2], vec![[0.; 3], [5., 0., 0.], [5., 0., 0.], [9., 9., 0.]], vec![[7.; 3]; 5]]
    {
        for closed in [false, true] {
            let drawn = spline::samples(&at, closed);
            assert!(drawn.iter().flatten().all(|v| v.is_finite()), "{at:?}, closed {closed}: {drawn:?}");
        }
    }
}

/// A loft through `profiles`, each a curve `of` makes through its points (`c0`, `c1`, …).
fn lofted_through(profiles: &[&[P3]], of: impl Fn(Vec<String>) -> Operation) -> Evaluation {
    let mut nodes = points(&profiles.concat());
    let mut next = 1..;
    let mut names = Vec::new();
    for (k, p) in profiles.iter().enumerate() {
        let numbers: Vec<u32> = next.by_ref().take(p.len()).collect();
        nodes.push(node(&format!("c{k}"), of(ids(&numbers))));
        names.push(chain::Chain::from(format!("c{k}")));
    }
    nodes.push(node("loft", Operation::Loft { profiles: names }));
    evaluated(&Definition { nodes, ..Definition::default() })
}

fn area(mesh: &Mesh) -> f64 {
    mesh.triangles().iter().map(|t| norm(cross(sub(t[1], t[0]), sub(t[2], t[0]))) / 2.).sum()
}

#[test]
fn a_loft_through_three_profiles_of_straight_lines_is_smooth_as_revits() {
    // Squares 1 m, 1.6 m and 0.6 m wide at 0, 1 and 4 m, lofted in Revit 2024: 8.234771 m³ and 24.456321 m².
    let square = |r: f64, z: f64| [[-r, -r, z], [r, -r, z], [r, r, z], [-r, r, z]];
    let (a, b, c) = (square(500., 0.), square(800., 1000.), square(300., 4000.));
    let r = lofted_through(&[&a, &b, &c], |points| Operation::Polyline { points, closed: true });
    let mesh = form(&r, "loft");
    assert!(mesh.closed);
    let volume = mesh.signed_volume() / 1e9;
    assert!((volume / 8.234771384 - 1.).abs() < 0.003, "{volume} m³");
    let skin = area(&mesh) / 1e6;
    assert!((skin / 24.456321 - 1.).abs() < 0.002, "{skin} m²");
    // It bulges past its widest profile, where a straight loft is never wider than it.
    let widest = mesh.vertices.iter().map(|v| v[0]).fold(0., f64::max);
    assert!((widest - 862.).abs() < 5., "{widest}");
    // Its corners stay sharp, all the way along.
    assert!(mesh.vertices.iter().filter(|v| (v[0] - v[1]).abs() < 1e-6 && v[0] > 0.).count() > 2 * spline::SPLINE_STEPS);

    // Through three straight lines, a sheet of 8.510495 m² in Revit.
    let line = |y: f64, z: f64| [[0., y, z], [2000., y, z]];
    let (a, b, c) = (line(0., 0.), line(1000., 500.), line(4000., 0.));
    let sheet = form(&lofted_through(&[&a, &b, &c], |points| Operation::Polyline { points, closed: false }), "loft");
    let skin = area(&sheet) / 1e6;
    assert!((skin / 8.510495 - 1.).abs() < 0.002, "{skin} m²");

    // Between two it is still straight: 2.613333 m³ exactly.
    let (a, b) = (square(500., 0.), square(300., 4000.));
    let two = form(&lofted_through(&[&a, &b], |points| Operation::Polyline { points, closed: true }), "loft");
    assert!((two.signed_volume() - 7.84e9 / 3.).abs() < 1., "{}", two.signed_volume());
}

#[test]
fn a_loft_spaces_its_profiles_as_revit_does() {
    // Three splines through points at uneven distances, the profiles 1 and 3 m apart. In Revit 2024 the loft's grid runs, a
    // quarter of the way along each spline and by eighths across, through these.
    let rows = [
        [[0., 0., 0.], [500., 0., 300.], [3000., 0., 0.]],
        [[0., 1000., 500.], [500., 1000., 900.], [3000., 1000., 500.]],
        [[0., 4000., 0.], [500., 4000., 100.], [3000., 4000., 0.]],
    ];
    let r = lofted_through(&[&rows[0], &rows[1], &rows[2]], |points| Operation::Spline { points, closed: false });
    let profiles: Vec<Curve> = (0..3).map(|k| curve(&r, &format!("c{k}"))).collect();
    let gaps = geometry::apart(&profiles);
    let quarter = spline::Spline::spaced(profiles.iter().map(|c| c.point(0.25)).collect(), &gaps);
    let revit = threes(&[
        671.2819, 0., 368.4263, 645.1494, 452.7616, 704.6316, 628.9191, 919.0199, 936.3817, 622.591, 1398.7749, 1063.6767, 626.1652,
        1892.0265, 1086.5165, 639.6417, 2398.7749, 1004.9011, 663.0204, 2919.0199, 818.8306, 696.3013, 3452.7616, 528.305, 739.4845, 4000.,
        133.3242,
    ]);
    for (k, want) in revit.into_iter().enumerate() {
        near(quarter.at(k as f64 / 8.).0, want, 0.01);
    }
    let skin = area(&form(&r, "loft")) / 1e6;
    assert!((skin / 14.085592 - 1.).abs() < 0.003, "{skin} m²");
}

#[test]
fn a_loft_between_long_splines_spaced_differently_still_builds() {
    // 64 points each, the far row's bunched towards one end.
    let row = |y: f64, power: f64| -> Vec<P3> { (0..64).map(|k| [10_000. * (f64::from(k) / 63.).powf(power), y, 0.]).collect() };
    let mesh = form(&lofted_through(&[&row(0., 1.), &row(1000., 1.5)], |points| Operation::Spline { points, closed: false }), "loft");
    assert!((area(&mesh) / 1e6 - 10.).abs() < 1e-6, "{}", area(&mesh));
}

#[test]
fn a_loft_through_splines_keeps_its_faces_when_its_points_move() {
    let build = |middle: f64, far: f64| {
        let (a, b) = ([[0., 0., 0.], [middle, 0., 300.], [3000., 0., 0.]], [[0., 1000., 0.], [far, 1000., 200.], [3000., 1000., 0.]]);
        form(&lofted_through(&[&a, &b], |points| Operation::Spline { points, closed: false }), "loft")
    };
    let faces = build(1500., 1500.).faces;
    for (middle, far) in [(400., 1500.), (2500., 700.), (900., 900.)] {
        assert_eq!(build(middle, far).faces, faces, "a point hosted on it would let go");
    }
}

#[test]
fn a_loft_keeps_its_faces_when_a_splines_points_move_whatever_the_other_profile_is() {
    // A spline 1 m from a line of another kind: its samples' number never goes by where its points happen to be.
    let build = |middle: f64, other: &dyn Fn(Vec<String>) -> Operation| {
        let mut nodes =
            points(&[[0., 0., 0.], [middle, 0., 300.], [3000., 0., 0.], [0., 1000., 0.], [1500., 1000., 200.], [3000., 1000., 0.]]);
        nodes.push(node("s", Operation::Spline { points: ids(&[1, 2, 3]), closed: false }));
        nodes.push(node("o", other(ids(&[4, 5, 6]))));
        nodes.push(node("loft", Operation::Loft { profiles: vec!["s".to_string().into(), "o".to_string().into()] }));
        let r = evaluated(&Definition { nodes, ..Definition::default() });
        let mesh = form(&r, "loft");
        // It runs through the spline's middle point.
        let on = mesh.vertices.iter().map(|v| norm(sub(*v, [middle, 0., 300.]))).fold(f64::MAX, f64::min);
        assert!(on < 1e-3, "{on} mm off its own point, at {middle}");
        mesh.faces
    };
    let polyline = |points| Operation::Polyline { points, closed: false };
    let spline = |points| Operation::Spline { points, closed: false };
    for other in [&polyline as &dyn Fn(Vec<String>) -> Operation, &spline] {
        let faces = build(1500., other);
        for middle in [400., 1000., 1510., 2700.] {
            assert_eq!(build(middle, other), faces, "a point hosted on it would let go, at {middle}");
        }
    }
}

#[test]
fn a_loft_runs_through_every_point_of_splines_spaced_differently() {
    let (a, b) = (
        [[0., 0., 0.], [500., 0., 300.], [900., 0., 0.], [4000., 0., 0.]],
        [[0., 1000., 0.], [3000., 1000., 200.], [3500., 1000., 0.], [4000., 1000., 0.]],
    );
    let mesh = form(&lofted_through(&[&a, &b], |points| Operation::Spline { points, closed: false }), "loft");
    for p in a.iter().chain(&b) {
        let on = mesh.vertices.iter().map(|v| norm(sub(*v, *p))).fold(f64::MAX, f64::min);
        assert!(on < 0.05, "{on} mm off {p:?}");
    }
}

#[test]
fn a_long_uneven_spline_lofts_to_a_square_and_a_circle() {
    // 32 points round a ring, one pushed out: 256 samples with either, however its points are spaced.
    let ring: Vec<P3> = (0..32)
        .map(|k| {
            let (turn, r) = (f64::from(k) * std::f64::consts::TAU / 32., if k == 5 { 3300. } else { 3000. });
            [r * turn.cos(), r * turn.sin(), 0.]
        })
        .collect();
    let square = [[2000., 0., 1000.], [0., 2000., 1000.], [-2000., 0., 1000.], [0., -2000., 1000.]];
    let all: Vec<P3> = ring.iter().chain(&square).copied().collect();
    let numbers: Vec<u32> = (1..=36).collect();
    let mut nodes = points(&all);
    nodes.push(node("s", Operation::Spline { points: ids(&numbers[..32]), closed: true }));
    nodes.push(node("o", Operation::Polyline { points: ids(&numbers[32..]), closed: true }));
    nodes.push(node("loft", Operation::Loft { profiles: vec!["s".to_string().into(), "o".to_string().into()] }));
    let mesh = form(&evaluated(&Definition { nodes, ..Definition::default() }), "loft");
    assert!(mesh.closed && mesh.signed_volume() > 0.);
    let frame = Frame::at([0., 0., 1000.]);
    let conic = Some(Conic::round(&frame, [2000.; 2], 0.).unwrap());
    let round = Curve { controls: vec![frame], conic, closed: true, bezier: false, spline: false };
    let ring = Curve { controls: ring.iter().map(|p| Frame::at(*p)).collect(), conic: None, closed: true, bezier: false, spline: true };
    assert!(geometry::loft(&[ring, round]).is_ok());
}

#[test]
fn a_spline_through_four_points_two_of_them_close_together_keeps_its_shape() {
    // The one cubic through them, a third of the way along the first span: -3703.7 mm, however short the middle span.
    for gap in [0.1, 0.001, 0.0001] {
        let s = spline::Spline::through(&[[0., 0., 0.], [10_000., 0., 0.], [10_000., gap, 0.], [20_000., gap, 0.]], false);
        let (y, want) = (s.within(0, 1. / 3.).0[1], -100_000. / 27.);
        assert!((y - want).abs() < 0.1, "{y} mm with a gap of {gap}");
    }
}

#[test]
fn a_loft_through_a_much_narrower_middle_or_four_profiles_is_revits() {
    // The corner of lofts through squares, by eighths from the first to the last, as Revit 2024 makes them. Through the first
    // the corner swings past the middle: Revit makes that form too.
    let square = |r: f64, z: f64| vec![[-r, -r, z], [r, -r, z], [r, r, z], [-r, r, z]];
    let measured: [(&[[f64; 2]], &[f64]); 2] = [
        (
            &[[1000., 0.], [100., 1000.], [100., 4000.]],
            &[606.6178, 306.9274, 293.4877, 669.0184, 60.6096, 1086.273, -92.0164, 1558.6912, -164.3904, 2086.273, -156.5123, 2669.0184],
        ),
        (
            &[[500., 0.], [800., 1000.], [300., 4000.], [600., 4500.]],
            &[712.1424, 547.6333, 803.3274, 1115.8047, 719.5633, 1718.2751, 536.1163, 2335.8614, 345.8193, 2944.9031, 241.5049, 3521.7402],
        ),
    ];
    for (squares, corner) in measured {
        let of: Vec<Vec<P3>> = squares.iter().map(|[r, z]| square(*r, *z)).collect();
        let r = lofted_through(&of.iter().map(Vec::as_slice).collect::<Vec<_>>(), |points| Operation::Polyline { points, closed: true });
        let profiles: Vec<Curve> = (0..squares.len()).map(|k| curve(&r, &format!("c{k}"))).collect();
        let along = spline::Spline::spaced(of.iter().map(|s| s[1]).collect(), &geometry::apart(&profiles));
        for (k, want) in corner.chunks(2).enumerate() {
            near(along.at((k + 1) as f64 / 8.).0, [want[0], -want[0], want[1]], 0.01);
        }
        assert!(form(&r, "loft").closed);
    }
}

#[test]
fn a_loft_that_twists_only_between_its_profiles_is_cut_finer() {
    // Three straight lines, each in one plane with the next; the splines from line to line leave those planes.
    let lines = [[[0., 0., 0.], [2000., 0., 0.]], [[0., 1000., 0.], [2000., 2000., 0.]], [[0., 2000., 2000.], [2000., 3000., 2000.]]];
    let r = lofted_through(&[&lines[0], &lines[1], &lines[2]], |points| Operation::Polyline { points, closed: false });
    let mesh = form(&r, "loft");
    let across = mesh.vertices.len() / (2 * spline::SPLINE_STEPS + 1);
    assert!(across > 2, "each row one cell wide, folded along its diagonal");
}

#[test]
fn a_loft_through_many_arches_almost_alike_follows_them_all_the_way() {
    // Twelve arches of 6 m, the top of each a little further along than the last's: the loft's samples mustn't crowd round
    // the tops and leave the sides straight.
    let arches: Vec<[P3; 3]> = (0..12)
        .map(|k| {
            let (y, top) = (f64::from(k) * 1000., 2850. + 300. * f64::from(k) / 11.);
            [[0., y, 0.], [top, y, 2000.], [6000., y, 0.]]
        })
        .collect();
    let of: Vec<&[P3]> = arches.iter().map(<[P3; 3]>::as_slice).collect();
    let mesh = form(&lofted_through(&of, |points| Operation::Spline { points, closed: false }), "loft");
    let samples = mesh.vertices.iter().filter(|v| v[1].abs() < 1e-6).count();
    let first = spline::Spline::through(&arches[0], false);
    let edge = &mesh.vertices[..samples];
    for k in 0..=200 {
        let p = first.at(f64::from(k) / 200.).0;
        let off = edge
            .windows(2)
            .map(|w| {
                let along = sub(w[1], w[0]);
                let f = (dot(sub(p, w[0]), along) / dot(along, along)).clamp(0., 1.);
                norm(sub(sub(p, w[0]), along.map(|v| v * f)))
            })
            .fold(f64::MAX, f64::min);
        assert!(off < 20., "{off} mm off the first arch at {p:?}");
    }
}

#[test]
fn a_warped_loft_from_square_to_square_keeps_its_ends_faces_as_the_rings_between_move() {
    let square = |r: f64, z: f64| [[-r, -r, z], [r, -r, z], [r, r, z], [-r, r, z]];
    let build = |by: f64| {
        let (mut near, mut far) = (square(1000., 1000.), square(1000., 2000.));
        near[1][0] -= by;
        far[1][0] -= by / 2.;
        let mut nodes = points(&[square(1000., 0.), near, far, square(1000., 3000.)].concat());
        for (k, name) in ["a", "b", "c", "d"].iter().enumerate() {
            let first = 4 * k as u32 + 1;
            let points = ids(&[first, first + 1, first + 2, first + 3]);
            nodes.push(node(
                name,
                if k == 1 || k == 2 { Operation::Spline { points, closed: true } } else { Operation::Polyline { points, closed: true } },
            ));
        }
        nodes.push(node("loft", Operation::Loft { profiles: ["a", "b", "c", "d"].map(|n| n.to_string().into()).to_vec() }));
        form(&evaluated(&Definition { nodes, ..Definition::default() }), "loft").faces
    };
    let faces = build(5.);
    for by in [20., 50., 150.] {
        assert_eq!(build(by), faces, "moved {by} mm");
    }
}
