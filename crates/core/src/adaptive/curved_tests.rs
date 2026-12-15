//! Curved divided surfaces and the panels of six and nine points on them: a run of a many-sided mass's faces divided as one
//! surface has its nodes on the curve its footprint follows, square to it; a panel of three nodes a row bends through them,
//! and Repeat lays it over the whole surface, every copy bent as the first.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::divided::{Grid, PointHost, covered, mirrored_face, smooth_runs};
use super::frame::norm;
use super::*;
use crate::engine::Session;
use crate::model::{Element, Id};
use crate::view3d::{cross, dot, sub};

const R: f64 = 6000.;
const H: f64 = 9000.;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn id(v: &Value) -> Id {
    v.as_u64().unwrap_or_else(|| panic!("{v} is no id"))
}

fn near(a: P3, b: P3, tol: f64) {
    assert!(norm(sub(a, b)) < tol, "{a:?} is not {b:?}");
}

/// A mass of `sides` sides round a circle `R` across about `centre`, `H` high: its corner k at k turns of `sides`.
fn round_mass(s: &mut Session, sides: u32, centre: [f64; 2]) -> Id {
    let boundary: Vec<[f64; 2]> = (0..sides)
        .map(|k| f64::from(k) / f64::from(sides) * std::f64::consts::TAU)
        .map(|a| [centre[0] + R * a.cos(), centre[1] + R * a.sin()])
        .collect();
    id(&run(s, "mass", json!({"boundary": boundary, "height": H}))["id"])
}

fn grid(s: &Session, surface: Id) -> Grid {
    let Some(Element::DividedSurface(d)) = s.model.elements.get(surface) else { panic!("{surface} is no divided surface") };
    Grid::of(&s.model, d).unwrap_or_else(|| panic!("{surface} has no grid"))
}

/// Family `family` placed with its points 1, 2, … on `nodes` of `surface`.
fn on_nodes(s: &mut Session, family: &str, surface: Id, nodes: &[(u32, u32)]) -> Id {
    let hosts: serde_json::Map<String, Value> =
        (1..).zip(nodes).map(|(n, (u, v))| (n.to_string(), json!({"on": "node", "surface": surface, "u": u, "v": v}))).collect();
    id(&run(s, "adaptive_place", json!({"family": family, "placements": [{"adaptive": {"hosts": hosts}}]}))["ids"][0])
}

/// The components standing on `surface`'s nodes.
fn on_surface(s: &Session, surface: Id) -> Vec<Id> {
    let lookup = s.model.lookup();
    let mut out: Vec<Id> = lookup.referrers(&s.model.guid(surface)).collect();
    out.sort_unstable();
    out
}

/// Component `id`'s form `form` in the project: its vertices, and its faces.
fn form_of(s: &Session, id: Id, form: &str) -> (Vec<P3>, Vec<[usize; 3]>) {
    let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!("{id} is no component") };
    let r = s.model.component_adaptive_evaluation(c).unwrap();
    assert!(!r.failed(), "{id}: {:?}", r.diagnostics);
    let axes = s.model.component_axes(c).unwrap();
    let Some(Evaluated::Form { mesh, .. }) = r.values.get(form) else { panic!("{id} has no form {form}") };
    (mesh.vertices.iter().map(|v| axes.point(*v)).collect(), mesh.faces.clone())
}

/// How far `p` is from the axis of the round mass about `centre`.
fn radius(p: P3, centre: [f64; 2]) -> f64 {
    (p[0] - centre[0]).hypot(p[1] - centre[1])
}

/// The widest angle, degrees, between the normals of two triangles that share an edge.
fn sharpest_fold(vertices: &[P3], faces: &[[usize; 3]]) -> f64 {
    let normal = |f: &[usize; 3]| {
        let [a, b, c] = f.map(|i| vertices[i]);
        let n = cross(sub(b, a), sub(c, a));
        let l = norm(n);
        n.map(|x| x / l)
    };
    let mut edges: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (k, f) in faces.iter().enumerate() {
        for i in 0..3 {
            let (a, b) = (f[i], f[(i + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(k);
        }
    }
    edges
        .values()
        .filter(|f| f.len() == 2)
        .map(|f| dot(normal(&faces[f[0]]), normal(&faces[f[1]])).clamp(-1., 1.).acos().to_degrees())
        .fold(0., f64::max)
}

/// The nodes of a nine-point panel whose corner is node (`u`, `v`), in its points' order: round its border from that corner,
/// then its middle.
fn nine(u: u32, v: u32) -> [(u32, u32); 9] {
    [(u, v), (u + 1, v), (u + 2, v), (u + 2, v + 1), (u + 2, v + 2), (u + 1, v + 2), (u, v + 2), (u, v + 1), (u + 1, v + 1)]
}

/// The nodes of a six-point panel whose corner is node (`u`, `v`), in its points' order.
fn six(u: u32, v: u32) -> [(u32, u32); 6] {
    [(u, v), (u + 1, v), (u + 2, v), (u + 2, v + 1), (u + 1, v + 1), (u, v + 1)]
}

#[test]
fn a_run_of_faces_divides_as_one_surface_its_nodes_on_the_curve_square_to_it() {
    let mut s = Session::new();
    let mass = round_mass(&mut s, 12, [0., 0.]);
    let made = run(
        &mut s,
        "divide_surface",
        json!({"mass": mass, "faces": [0, 1, 2, 3, 4, 5], "as_one": true, "u": {"number": 6}, "v": {"number": 4}}),
    );
    let ids = made["ids"].as_array().unwrap();
    assert_eq!(ids.len(), 1, "one surface across six faces: {made}");
    let surface = id(&ids[0]);
    let Some(Element::DividedSurface(d)) = s.model.elements.get(surface) else { panic!("a divided surface") };
    assert_eq!((d.face, d.span), (0, 6));
    let g = grid(&s, surface);
    assert_eq!(g.size(), (7, 5));
    assert_eq!(g.faces.len(), 6);
    // A u line on each edge the faces share, so every node is on the circle, square to it, its X along it level.
    for i in 0..7 {
        let a = f64::from(i) * 30f64.to_radians();
        for j in 0..5 {
            near(g.point(i, j).unwrap(), [R * a.cos(), R * a.sin(), f64::from(j) * H / 4.], 1e-6);
            let f = g.node(i, j).unwrap();
            near(f.z, [a.cos(), a.sin(), 0.], 1e-9);
            near(f.x, [-a.sin(), a.cos(), 0.], 1e-9);
        }
    }
    // Its v lines a piece across each face.
    assert_eq!(g.lines().len(), 7 + 5 * 6);
    // The faces round the other side divided as one too; a face is still divided once, and a run must be one.
    run(&mut s, "divide_surface", json!({"mass": mass, "faces": [6, 7, 8, 9, 10, 11], "as_one": true}));
    for bad in [
        json!({"mass": mass, "faces": [5, 6], "as_one": true}),
        json!({"mass": mass, "faces": [3]}),
        json!({"mass": mass, "faces": [0, 2], "as_one": true}),
        json!({"mass": mass, "faces": [1], "as_one": "yes"}),
    ] {
        assert!(s.execute("divide_surface", &bad).is_err(), "{bad}");
    }
    for bad in [json!({"id": surface, "span": 7}), json!({"id": surface, "span": 0}), json!({"id": surface, "span": 13})] {
        assert!(s.execute("modify", &bad).is_err(), "{bad}");
    }
    // What the project says of it: its faces' corners.
    let shown = run(&mut s, "modify", json!({"id": surface, "nodes": true}));
    assert_eq!(shown["faces"].as_array().map(Vec::len), Some(6), "{shown}");
}

#[test]
fn divide_surface_makes_a_curve_of_faces_one_surface_and_a_boxs_faces_one_each() {
    let mut s = Session::new();
    let mass_of = |s: &Session, id: Id| match s.model.elements.get(id) {
        Some(Element::Mass(m)) => m.clone(),
        _ => panic!("{id} is no mass"),
    };
    let none = BTreeSet::new();
    let round = round_mass(&mut s, 12, [0., 0.]);
    assert_eq!(smooth_runs(&mass_of(&s, round), &none), vec![(0..12).collect::<Vec<_>>()]);
    // Broken where a face is divided already, the rest one run on from it, round past face 0.
    let taken = BTreeSet::from([5]);
    assert_eq!(smooth_runs(&mass_of(&s, round), &taken), vec![vec![6, 7, 8, 9, 10, 11, 0, 1, 2, 3, 4]]);
    let boxed = id(&run(&mut s, "mass", json!({"boundary": [[20000, 0], [26000, 0], [26000, 4000], [20000, 4000]], "height": 9000}))["id"]);
    assert_eq!(smooth_runs(&mass_of(&s, boxed), &none), vec![vec![0], vec![1], vec![2], vec![3]]);
    // A D: a half circle of six faces and the straight back, sharp at both its ends.
    let half: Vec<[f64; 2]> = (0..=6)
        .map(|k| f64::from(k) / 6. * std::f64::consts::PI - std::f64::consts::FRAC_PI_2)
        .map(|a| [40000. + R * a.cos(), R * a.sin()])
        .collect();
    let d = id(&run(&mut s, "mass", json!({"boundary": half, "height": H}))["id"]);
    assert_eq!(smooth_runs(&mass_of(&s, d), &none), vec![vec![0, 1, 2, 3, 4, 5], vec![6]]);
    // What the window's Divide Surface sends for each, made: one surface round the round mass, its nodes on the curve.
    let made = run(&mut s, "divide_surface", json!({"mass": round, "faces": (0..12).collect::<Vec<_>>(), "as_one": true}));
    let g = grid(&s, id(&made["ids"][0]));
    assert_eq!(g.faces.len(), 12);
}

#[test]
fn a_surface_the_whole_way_round_closes_on_itself_and_a_box_keeps_its_corners_square() {
    let mut s = Session::new();
    let mass = round_mass(&mut s, 12, [0., 0.]);
    let all: Vec<usize> = (0..12).collect();
    let surface = id(&run(&mut s, "divide_surface", json!({"mass": mass, "faces": all, "as_one": true, "u": {"number": 12}}))["ids"][0]);
    let g = grid(&s, surface);
    for j in 0..g.size().1 {
        near(g.point(0, j).unwrap(), g.point(12, j).unwrap(), 1e-6);
        near(g.node(0, j).unwrap().z, g.node(12, j).unwrap().z, 1e-9);
        near(g.node(0, j).unwrap().z, [1., 0., 0.], 1e-9);
    }
    // A box's corner is no curve: a node on it stands square to its own face.
    let boxed = id(&run(&mut s, "mass", json!({"boundary": [[20000, 0], [26000, 0], [26000, 4000], [20000, 4000]], "height": 9000}))["id"]);
    let south = id(&run(&mut s, "divide_surface", json!({"mass": boxed, "faces": [0, 1], "as_one": true, "u": {"number": 5}}))["ids"][0]);
    let g = grid(&s, south);
    let corner = (0..g.size().0).find(|i| norm(sub(g.point(*i, 0).unwrap(), [26000., 0., 0.])) < 1e-6).expect("a u line on the corner");
    let f = g.node(corner, 0).unwrap();
    assert!(norm(sub(f.z, [0., -1., 0.])) < 1e-9 || norm(sub(f.z, [1., 0., 0.])) < 1e-9, "{:?} is either face's", f.z);
    near(g.node(0, 0).unwrap().z, [0., -1., 0.], 1e-9);
}

#[test]
fn a_run_mirrored_covers_the_same_faces_counted_the_other_way() {
    let mut s = Session::new();
    let mass = round_mass(&mut s, 12, [0., 0.]);
    let surface = id(&run(&mut s, "divide_surface", json!({"mass": mass, "faces": [2, 3, 4], "as_one": true}))["ids"][0]);
    let Some(Element::DividedSurface(d)) = s.model.elements.get(surface).cloned() else { panic!("a divided surface") };
    assert_eq!(covered(&d, 12), BTreeSet::from([2, 3, 4]));
    // Mirrored, face f is face 10 - f: faces 8, 7 and 6, which it now begins at.
    assert_eq!(mirrored_face(&d, 12), 6);
    let before = grid(&s, surface);
    let made = run(&mut s, "mirror", json!({"ids": [mass], "axis": [[20000, 0], [20000, 1000]], "copy": true}));
    let mirrored: Vec<(Id, usize, usize)> = s
        .model
        .elements
        .iter()
        .filter_map(|(id, e)| match e {
            Element::DividedSurface(o) if o.mass != d.mass => Some((*id, o.face, o.span)),
            _ => None,
        })
        .collect();
    let [(copy, 6, 3)] = mirrored[..] else { panic!("{mirrored:?} after {made}") };
    // Its nodes the first's mirrored, counted from the other end.
    let after = grid(&s, copy);
    let (nu, nv) = before.size();
    assert_eq!(after.size(), (nu, nv));
    for i in 0..nu {
        for j in 0..nv {
            let (a, b) = (before.point(i, j).unwrap(), after.point(nu - 1 - i, j).unwrap());
            // A mirrored footprint is kept to the thousandth of a millimetre.
            near(b, [40000. - a[0], a[1], a[2]], 1e-2);
        }
    }
}

#[test]
fn nine_point_panels_bend_with_a_curved_surface_and_repeat_over_it() {
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Nine", "types": {"A": {}}, "adaptive": nine_point_panel()}));
    let mass = round_mass(&mut s, 12, [0., 0.]);
    let surface = id(&run(
        &mut s,
        "divide_surface",
        json!({"mass": mass, "faces": [0, 1, 2, 3, 4, 5], "as_one": true, "u": {"number": 6}, "v": {"number": 4}}),
    )["ids"][0]);
    let first = on_nodes(&mut s, "Nine", surface, &nine(0, 0));
    let made = run(&mut s, "repeat", json!({"id": first}));
    assert_eq!(made["step"], json!([2, 2]));
    assert_eq!(made["ids"].as_array().map(Vec::len), Some(3 * 2 - 1), "{made}");
    let panels = on_surface(&s, surface);
    assert_eq!(panels.len(), 6);
    let g = grid(&s, surface);
    let mut corners_seen = BTreeSet::new();
    for p in panels {
        let Some(Element::Component(c)) = s.model.elements.get(p) else { panic!("{p}") };
        let hosts = &c.adaptive.as_ref().unwrap().hosts;
        assert_eq!(hosts.len(), 9, "{p}: every point on a node");
        let PointHost::Node { u, v, .. } = hosts[&1];
        corners_seen.insert((u, v));
        for (n, f) in s.model.adaptive_points(c) {
            let PointHost::Node { u, v, .. } = hosts[&n];
            near(f.origin, g.point(u, v).unwrap(), 1e-6);
        }
        let (vertices, faces) = form_of(&s, p, "panel");
        // On the curve, not across it: every point of it near the circle, its middle far outside the chords a flat panel
        // between its nodes would make (6000 cos 15° = 5796 mm from the axis).
        for q in &vertices {
            let r = radius(*q, [0., 0.]);
            assert!((r - R).abs() < 60., "{p}: {q:?} is {r} mm from the axis");
        }
        let middles = vertices.iter().filter(|q| {
            let a = q[1].atan2(q[0]).to_degrees().rem_euclid(30.);
            (a - 15.).abs() < 1.
        });
        assert!(middles.clone().count() > 0 && middles.clone().all(|q| radius(*q, [0., 0.]) > R - 60.), "{p}: flat across a cell");
        // And smooth: no fold sharper than the circle turns from one sliver of it to the next.
        let fold = sharpest_fold(&vertices, &faces);
        assert!(fold < 5., "{p}: a fold of {fold}°");
    }
    assert_eq!(corners_seen, BTreeSet::from([(0, 0), (2, 0), (4, 0), (0, 2), (2, 2), (4, 2)]));
    // The copies follow their nodes as the first does: a taller mass, taller panels.
    run(&mut s, "modify", json!({"id": mass, "height": 2. * H}));
    let top = on_surface(&s, surface).into_iter().flat_map(|p| form_of(&s, p, "panel").0).map(|q| q[2]).fold(0., f64::max);
    assert!((top - 2. * H).abs() < 1e-6, "{top}");
}

#[test]
fn six_point_panels_bend_with_a_curved_surface_and_repeat_over_it() {
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Six", "types": {"A": {}}, "adaptive": six_point_panel()}));
    let mass = round_mass(&mut s, 12, [0., 0.]);
    let surface = id(&run(
        &mut s,
        "divide_surface",
        json!({"mass": mass, "faces": [0, 1, 2, 3, 4, 5], "as_one": true, "u": {"number": 6}, "v": {"number": 4}}),
    )["ids"][0]);
    let first = on_nodes(&mut s, "Six", surface, &six(0, 0));
    let made = run(&mut s, "repeat", json!({"id": first}));
    assert_eq!(made["step"], json!([2, 1]));
    assert_eq!(made["ids"].as_array().map(Vec::len), Some(3 * 4 - 1), "{made}");
    let panels = on_surface(&s, surface);
    assert_eq!(panels.len(), 12);
    for p in panels {
        let (vertices, faces) = form_of(&s, p, "panel");
        assert!(vertices.iter().all(|q| (radius(*q, [0., 0.]) - R).abs() < 60.), "{p}: off the curve");
        let middle = vertices.iter().filter(|q| (q[1].atan2(q[0]).to_degrees().rem_euclid(30.) - 15.).abs() < 1.).count();
        assert!(middle > 0, "{p}: nothing between its nodes");
        assert!(sharpest_fold(&vertices, &faces) < 5., "{p}: folded");
    }
}

#[test]
fn nine_point_panels_on_a_twisted_towers_faces_span_their_warped_cells() {
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Nine", "types": {"A": {}}, "adaptive": nine_point_panel()}));
    let mass = id(&run(
        &mut s,
        "mass",
        json!({"boundary": [[0, 0], [4000, 0], [4000, 4000], [0, 4000]], "top": [[1268, -732], [4732, 1268], [2732, 4732], [-732, 2732]], "height": 12000}),
    )["id"]);
    let made = run(&mut s, "divide_surface", json!({"mass": mass, "faces": [0], "u": {"number": 4}, "v": {"number": 8}}));
    let surface = id(&made["ids"][0]);
    let first = on_nodes(&mut s, "Nine", surface, &nine(0, 0));
    let r = run(&mut s, "repeat", json!({"id": first}));
    assert_eq!(r["ids"].as_array().map(Vec::len), Some(2 * 4 - 1), "{r}");
    let g = grid(&s, surface);
    let face = g.faces[0];
    for p in on_surface(&s, surface) {
        let (vertices, faces) = form_of(&s, p, "panel");
        assert!(faces.len() > 2 * 8, "{p}: {} triangles", faces.len());
        // On the face's ruled surface, not across its warped cells: its splines through three nodes in a line are straight,
        // and the loft through them runs along the face's straight lines the other way.
        for q in vertices {
            let off = off_bilinear(&face, q);
            assert!(off < 1e-6, "{p}: {q:?} is {off} mm off the face");
        }
    }
}

/// How far `q` is from the bilinear surface face `c` spans (its base's corners, then its top's, the second's first).
fn off_bilinear(c: &[P3; 4], q: P3) -> f64 {
    let [b0, b1, t1, t0] = *c;
    let lerp = |a: P3, b: P3, f: f64| [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f];
    let at = |u: f64, v: f64| lerp(lerp(b0, b1, u), lerp(t0, t1, u), v);
    let (mut u, mut v) = (0.5, 0.5);
    for _ in 0..50 {
        // Gauss-Newton on the distance: the surface's two tangents there, and the step that best closes the gap.
        let du = lerp(sub(b1, b0), sub(t1, t0), v);
        let dv = sub(lerp(t0, t1, u), lerp(b0, b1, u));
        let r = sub(q, at(u, v));
        let (a, b, d) = (dot(du, du), dot(du, dv), dot(dv, dv));
        let (e, f) = (dot(du, r), dot(dv, r));
        let det = a * d - b * b;
        if det.abs() < 1e-12 {
            break;
        }
        u += (d * e - b * f) / det;
        v += (a * f - b * e) / det;
    }
    norm(sub(q, at(u, v)))
}

#[test]
fn curved_and_framed_panels_over_curved_and_twisted_masses_look_right() {
    use crate::view3d::Scene;
    let mut s = Session::new();
    for (name, d) in [
        ("Nine", nine_point_panel()),
        ("Six", six_point_panel()),
        ("Lofted frame", frame_panel_loft()),
        ("Swept frame", frame_panel_sweep()),
    ] {
        run(&mut s, "family", json!({"name": name, "types": {"A": {}}, "adaptive": d}));
    }
    // A round tower the whole way round in nine-point panels.
    let round = round_mass(&mut s, 12, [0., 0.]);
    let all: Vec<usize> = (0..12).collect();
    let ring = id(&run(
        &mut s,
        "divide_surface",
        json!({"mass": round, "faces": all, "as_one": true, "u": {"number": 12}, "v": {"number": 4}}),
    )["ids"][0]);
    let first = on_nodes(&mut s, "Nine", ring, &nine(0, 0));
    run(&mut s, "repeat", json!({"id": first}));
    assert_eq!(on_surface(&s, ring).len(), 6 * 2);
    // Half of another in six-point panels.
    let half = round_mass(&mut s, 12, [16000., 0.]);
    let six_surface = id(&run(
        &mut s,
        "divide_surface",
        json!({"mass": half, "faces": [9, 10, 11, 0, 1, 2], "as_one": true, "u": {"number": 6}, "v": {"number": 4}}),
    )["ids"][0]);
    let first = on_nodes(&mut s, "Six", six_surface, &six(0, 0));
    run(&mut s, "repeat", json!({"id": first}));
    assert_eq!(on_surface(&s, six_surface).len(), 3 * 4);
    // A twisted tower framed with lofts, a box framed with a sweep.
    let twisted = id(&run(
        &mut s,
        "mass",
        json!({"boundary": [[-4000, 12000], [0, 12000], [0, 16000], [-4000, 16000]], "top": [[-2732, 11268], [732, 13268], [-1268, 16732], [-4732, 14732]], "height": 12000}),
    )["id"]);
    let tw = id(&run(&mut s, "divide_surface", json!({"mass": twisted, "faces": [0], "u": {"number": 4}, "v": {"number": 8}}))["ids"][0]);
    let first = on_nodes(&mut s, "Lofted frame", tw, &[(0, 0), (1, 0), (1, 1), (0, 1)]);
    run(&mut s, "repeat", json!({"id": first}));
    assert_eq!(on_surface(&s, tw).len(), 4 * 8);
    let boxed =
        id(&run(&mut s, "mass", json!({"boundary": [[8000, 12000], [14000, 12000], [14000, 16000], [8000, 16000]], "height": 9000}))["id"]);
    let south = id(&run(&mut s, "divide_surface", json!({"mass": boxed, "faces": [0], "u": {"number": 6}, "v": {"number": 9}}))["ids"][0]);
    let first = on_nodes(&mut s, "Swept frame", south, &[(0, 0), (1, 0), (1, 1), (0, 1)]);
    run(&mut s, "repeat", json!({"id": first}));
    assert_eq!(on_surface(&s, south).len(), 6 * 9);
    // Every panel builds.
    for (pid, e) in s.model.elements.iter() {
        if let Element::Component(c) = e {
            let r = s.model.component_adaptive_evaluation(c).unwrap();
            assert!(!r.failed(), "{pid}: {:?}", r.diagnostics);
        }
    }
    // As the agent docs say, look at it: BIMCRAFT_DIVIDED_DUMP=<folder> writes its pictures and the project.
    if let Ok(dir) = std::env::var("BIMCRAFT_DIVIDED_DUMP") {
        std::fs::create_dir_all(&dir).unwrap();
        let look = crate::graphics::Look::of_3d(&s.model);
        for (name, azimuth, elevation) in [("south-east", 315.0, 25.0), ("south-west", 225.0, 20.0), ("north-east", 45.0, 30.0)] {
            let scene = Scene::new(&s.model);
            let cam = scene.fit(azimuth, elevation, 1800, 1200);
            std::fs::write(format!("{dir}/curved-panels-{name}.png"), scene.render_in(&cam, &[], &look).png().unwrap()).unwrap();
        }
        std::fs::write(format!("{dir}/curved-panels.json"), serde_json::to_string(&*s.model).unwrap()).unwrap();
    }
}
