//! A warped four-point panel is the curved surface its corners span, not two triangles folded along a diagonal; and an
//! instance's extrusion keeps the side of its points' loop that the family's has, so a panel on any face of a mass stands out
//! from it when its points are clicked as the family's run, and turns over when they are clicked the other way round.

use std::collections::BTreeMap;

use super::frame::norm;
use super::*;
use crate::view3d::{add, cross, dot, mul, sub};

fn node(id: &str, operation: Operation) -> Node {
    Node { id: id.into(), name: id.into(), operation, appearance: Appearance::default() }
}

/// A panel of four adaptive points at `corners`, oriented to the instance, its outline extruded `thickness` mm.
fn panel(corners: [P3; 4], thickness: f64) -> Definition {
    let mut nodes: Vec<Node> = corners
        .iter()
        .enumerate()
        .map(|(i, at)| {
            let host = Host::Adaptive { number: i as u32 + 1, frame: Frame::at(*at), orients: OrientsTo::Instance };
            node(&format!("p{}", i + 1), Operation::Point { host, transform: Transform::default() })
        })
        .collect();
    nodes.push(node("outline", Operation::Polyline { points: (1..=4).map(|i| format!("p{i}")).collect(), closed: true }));
    nodes.push(node("panel", Operation::Extrude { chain: "outline".into(), distance: Expr::Number(thickness), direction: None }));
    Definition { nodes, ..Definition::default() }
}

/// Points 1 to 4 placed at `at`.
fn placed(at: [P3; 4]) -> Placement {
    Placement { frames: at.iter().enumerate().map(|(i, p)| (i as u32 + 1, Frame::at(*p))).collect(), ..Placement::default() }
}

fn form(r: &Evaluation, id: &str) -> Mesh {
    assert!(!r.failed(), "{:?}", r.diagnostics);
    match r.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) => mesh.clone(),
        other => panic!("`{id}` is no form: {other:?}"),
    }
}

/// The heights at which the upright line through `(x, y)` meets the mesh.
fn heights(mesh: &Mesh, x: f64, y: f64) -> Vec<f64> {
    mesh.triangles()
        .iter()
        .filter_map(|[a, b, c]| {
            let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
            if d.abs() < 1e-9 {
                return None;
            }
            let l1 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / d;
            let l2 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / d;
            let l3 = 1. - l1 - l2;
            (l1 >= -1e-9 && l2 >= -1e-9 && l3 >= -1e-9).then_some(l1 * a[2] + l2 * b[2] + l3 * c[2])
        })
        .collect()
}

fn lowest(mesh: &Mesh, x: f64, y: f64) -> f64 {
    heights(mesh, x, y).into_iter().fold(f64::INFINITY, f64::min)
}

fn off_segment(p: P3, a: P3, b: P3) -> f64 {
    let ab = sub(b, a);
    let t = (dot(sub(p, a), ab) / dot(ab, ab)).clamp(0., 1.);
    norm(sub(p, add(a, mul(ab, t))))
}

/// The edges of an extruded four-point panel's outline: its two loops (the placed points, the first four vertices, and their
/// copies, the next four) and the four edges joining them.
fn outline(mesh: &Mesh) -> Vec<(P3, P3)> {
    let v = &mesh.vertices;
    (0..4).flat_map(|i| [(v[i], v[(i + 1) % 4]), (v[4 + i], v[4 + (i + 1) % 4]), (v[i], v[4 + i])]).collect()
}

#[test]
fn a_warped_four_point_panel_is_the_curved_surface_its_corners_span_not_two_triangles() {
    let mesh = form(&four_point_panel().evaluate(&BTreeMap::new(), &Placement::default()), "panel");
    // Its corners are (0, 0, 0), (1200, 0, 120), (1200, 900, 240) and (0, 900, 0): the surface they span, straight along both
    // ways, is z = 120 s + 120 s t at (1200 s, 900 t). Two triangles would put its middle on a diagonal, 60 or 120 mm up.
    for (s, t) in [(0.5, 0.5), (0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.5, 0.125)] {
        let want = 120. * s + 120. * s * t;
        let got = lowest(&mesh, 1200. * s, 900. * t);
        assert!((got - want).abs() < 1e-6, "its underside at ({s}, {t}) is {got} mm up, not {want}");
    }
    // Anywhere between those, within a millimetre of it.
    for (s, t) in [(0.33, 0.41), (0.9, 0.95), (0.07, 0.6)] {
        let (want, got) = (120. * s + 120. * s * t, lowest(&mesh, 1200. * s, 900. * t));
        assert!((got - want).abs() < 1., "its underside at ({s}, {t}) is {got} mm up, not about {want}");
    }
}

#[test]
fn a_strongly_warped_panel_shows_no_crease_across_it() {
    // The third corner 500 mm up: two triangles would fold about 27° along a diagonal, and a view would draw it.
    let d = panel([[0., 0., 0.], [1200., 0., 120.], [1200., 900., 500.], [0., 900., 0.]], 60.);
    let mesh = form(&d.evaluate(&BTreeMap::new(), &Placement::default()), "panel");
    let edges = outline(&mesh);
    for (a, b) in mesh.folds(20.) {
        let middle = mul(add(a, b), 0.5);
        assert!(edges.iter().any(|(p, q)| off_segment(middle, *p, *q) < 1e-6), "a crease runs across the panel at {middle:?}");
    }
}

#[test]
fn a_warped_panel_is_a_closed_solid_with_its_placed_points_first() {
    for reversed in [false, true] {
        let mut corners = [[0., 0., 0.], [1200., 0., 120.], [1200., 900., 500.], [0., 900., 0.]];
        if reversed {
            corners.reverse();
        }
        let mesh = form(&panel(corners, 60.).evaluate(&BTreeMap::new(), &Placement::default()), "panel");
        assert!(mesh.closed);
        assert_eq!(mesh.vertices[..4], corners[..], "the placed points are its first vertices, in their order");
        let offset = sub(mesh.vertices[4], mesh.vertices[0]);
        for i in 1..4 {
            assert!(norm(sub(sub(mesh.vertices[4 + i], mesh.vertices[i]), offset)) < 1e-9, "their copies come next");
        }
        assert!((norm(offset) - 60.).abs() < 1e-9);
        // Each edge used twice, once each way.
        let mut uses = BTreeMap::new();
        for [a, b, c] in &mesh.faces {
            for (a, b) in [(*a, *b), (*b, *c), (*c, *a)] {
                *uses.entry((a.min(b), a.max(b))).or_insert(0) += if a < b { 1 } else { -1 };
            }
        }
        assert!(uses.values().all(|v| *v == 0), "reversed {reversed}");
        // A loop swept straight holds the volume of its area across the sweep, whatever surface spans it.
        let area = (0..4).fold([0.; 3], |s, i| add(s, mul(cross(corners[i], corners[(i + 1) % 4]), 0.5)));
        let (want, got) = (dot(area, offset).abs(), mesh.signed_volume());
        assert!((got - want).abs() < 1e-6 * want, "volume {got}, not {want}");
    }
}

#[test]
fn a_flat_or_barely_warped_panel_keeps_its_two_triangles() {
    for lift in [0., 0.004] {
        let d = panel([[0., 0., 0.], [1000., 0., 0.], [1000., 1000., lift], [0., 1000., 0.]], 100.);
        let mesh = form(&d.evaluate(&BTreeMap::new(), &Placement::default()), "panel");
        assert_eq!((mesh.vertices.len(), mesh.faces.len()), (8, 12), "lift {lift}");
    }
}

#[test]
fn a_warped_patch_is_the_same_curved_surface() {
    let mut d = four_point_panel();
    d.nodes.push(node("surface", Operation::Patch { chain: "outline".into() }));
    let mesh = form(&d.evaluate(&BTreeMap::new(), &Placement::default()), "surface");
    assert!(!mesh.closed);
    let got = lowest(&mesh, 600., 450.);
    assert!((got - 90.).abs() < 1e-6, "{got}");
}

/// The extruded panel's vertices, placed at `at`.
fn built(at: [P3; 4]) -> Vec<P3> {
    form(&four_point_panel().evaluate(&BTreeMap::new(), &placed(at)), "panel").vertices
}

#[test]
fn panels_on_opposite_faces_of_a_mass_both_stand_out_from_it() {
    // A box from y 0 to 4000. Seen from outside, each panel's points run counter-clockwise, as the family's do seen from above.
    let south = built([[0., 0., 0.], [1200., 0., 0.], [1200., 0., 900.], [0., 0., 900.]]);
    assert!(south.iter().all(|p| p[1] <= 1e-6), "the south panel stands out to the south: {south:?}");
    assert!(south.iter().any(|p| (p[1] + 60.).abs() < 1e-6), "60 mm out: {south:?}");
    let north = built([[1200., 4000., 0.], [0., 4000., 0.], [0., 4000., 900.], [1200., 4000., 900.]]);
    assert!(north.iter().all(|p| p[1] >= 4000. - 1e-6), "the north panel stands out to the north: {north:?}");
    assert!(north.iter().any(|p| (p[1] - 4060.).abs() < 1e-6), "60 mm out: {north:?}");
    let east = built([[6000., 0., 0.], [6000., 4000., 0.], [6000., 4000., 900.], [6000., 0., 900.]]);
    assert!(east.iter().all(|p| p[0] >= 6000. - 1e-6) && east.iter().any(|p| (p[0] - 6060.).abs() < 1e-6), "{east:?}");
}

#[test]
fn clicking_a_panels_points_the_other_way_round_turns_it_over() {
    let inward = built([[0., 0., 0.], [0., 0., 900.], [1200., 0., 900.], [1200., 0., 0.]]);
    assert!(inward.iter().all(|p| p[1] >= -1e-6) && inward.iter().any(|p| (p[1] - 60.).abs() < 1e-6), "{inward:?}");
    // Lying down, clicked clockwise seen from above: it hangs below its points.
    let under = built([[0., 0., 0.], [0., 900., 0.], [1200., 900., 0.], [1200., 0., 0.]]);
    assert!(under.iter().all(|p| p[2] <= 1e-6) && under.iter().any(|p| (p[2] + 60.).abs() < 1e-6), "{under:?}");
    // The family's own panel still thickens upward from its points.
    let own = form(&four_point_panel().evaluate(&BTreeMap::new(), &Placement::default()), "panel").vertices;
    assert!((0..4).all(|i| own[4 + i][2] > own[i][2]), "{own:?}");
}
