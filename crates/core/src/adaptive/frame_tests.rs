//! Framed panels, the two ways one is modelled: lofts between closed polylines through points offset from the placement points,
//! and a loaded profile swept round the panel's border with the glass an extrusion. Each stands square to the surface under
//! each of its points, on a flat face and on a curved one, and repeats across a divided surface; and the profiles a family
//! loads are held to their rules.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::divided::{Grid, PointHost};
use super::frame::{norm, unit};
use super::*;
use crate::engine::Session;
use crate::model::{Element, Id};
use crate::view3d::{add, cross, dot, mul, sub};

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn id(v: &Value) -> Id {
    v.as_u64().unwrap_or_else(|| panic!("{v} is no id"))
}

fn near(a: P3, b: P3, tol: f64) {
    assert!(norm(sub(a, b)) < tol, "{a:?} is not {b:?}");
}

fn evaluated(d: &Definition) -> Evaluation {
    d.check().unwrap_or_else(|e| panic!("{e}"));
    let r = d.evaluate(&BTreeMap::new(), &Placement::default());
    assert!(!r.failed(), "{:?}", r.diagnostics);
    r
}

fn form(r: &Evaluation, id: &str) -> Mesh {
    match r.values.get(id) {
        Some(Evaluated::Form { mesh, .. }) => mesh.clone(),
        other => panic!("`{id}` is no form: {other:?}"),
    }
}

fn frame_of(r: &Evaluation, id: &str) -> Frame {
    match r.values.get(id) {
        Some(Evaluated::Point { frame }) => *frame,
        other => panic!("`{id}` is no point: {other:?}"),
    }
}

/// A circle of `points` points `r` round about (`x`, 0), counter-clockwise, as a profile's loop.
fn circle(x: f64, r: f64, points: u32) -> Value {
    json!(
        (0..points)
            .map(|k| f64::from(k) / f64::from(points) * std::f64::consts::TAU)
            .map(|a| [x + r * a.cos(), r * a.sin()])
            .collect::<Vec<_>>()
    )
}

/// A frame's volume: its members `width` wide and `depth` deep inside a panel `w` by `h`, mitred at its corners.
fn frame_volume(w: f64, h: f64, width: f64, depth: f64) -> f64 {
    depth * (w * h - (w - 2. * width) * (h - 2. * width))
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs().max(1.), "{a} is not {b}");
}

#[test]
fn a_profile_swept_round_a_panel_is_a_closed_frame_mitred_at_its_corners() {
    let r = evaluated(&frame_panel_sweep());
    let frame = form(&r, "frame");
    assert!(frame.closed);
    // Each member 60 wide and 100 deep, inside the panel's border, meeting its neighbours mitred: the volume a frame of
    // four mitred pieces has.
    close(frame.signed_volume(), frame_volume(1200., 900., 60., 100.));
    for v in &frame.vertices {
        assert!((-1e-6..=1200. + 1e-6).contains(&v[0]) && (-1e-6..=900. + 1e-6).contains(&v[1]), "{v:?} is outside the border");
        assert!(v[2].abs() <= 50. + 1e-6, "{v:?} is out of the frame's depth");
    }
    // The glass inside it, 24 thick through its middle.
    let glass = form(&r, "glass");
    close(glass.signed_volume(), 1100. * 800. * 24.);
    assert!(glass.vertices.iter().all(|v| v[2].abs() <= 12. + 1e-6));
}

#[test]
fn a_frame_of_lofts_between_sections_at_its_corners_meets_mitred() {
    let r = evaluated(&frame_panel_loft());
    let mut total = 0.;
    for i in 1..=4 {
        let member = form(&r, &format!("member{i}"));
        assert!(member.closed, "member {i}");
        total += member.signed_volume();
    }
    close(total, frame_volume(1200., 900., 60., 100.));
    // The bottom member is a trapezoid in plan, its inner edge 60 shorter at each end.
    close(form(&r, "member1").signed_volume(), (1200. + 1080.) / 2. * 60. * 100.);
    let glass = form(&r, "glass");
    assert!(glass.closed);
    close(glass.signed_volume(), 1100. * 800. * 24.);
}

#[test]
fn a_sweep_along_an_open_path_is_capped_and_a_catalogue_section_sweeps_as_it_is_drawn() {
    use super::sweep::sweep;
    let up = [0., 0., 1.];
    // A profile 60 by 100 about the path, along an L 1000 then 800: mitred at its turn, capped at its ends.
    let square = vec![vec![[-30., -50.], [30., -50.], [30., 50.], [-30., 50.]]];
    let l = sweep(&[([0., 0., 0.], up), ([1000., 0., 0.], up), ([1000., 800., 0.], up)], false, &square).unwrap();
    assert!(l.closed);
    close(l.signed_volume(), 60. * 100. * 1800.);
    // IPE 100 from the steel catalogue, loaded by its name: its outline's area along a straight run.
    let ipe: LoadedProfile = serde_json::from_value(json!({"name": "IPE 100", "section": "IPE 100"})).unwrap();
    ipe.check().unwrap();
    let area = crate::geom::area(&ipe.rings[0].iter().map(|q| crate::geom::P2(q[0], q[1])).collect::<Vec<_>>()).abs();
    assert!(area > 500. && area < 1500., "IPE 100's outline is {area} mm²");
    let beam = sweep(&[([0., 0., 0.], up), ([3000., 0., 0.], up)], false, &ipe.rings).unwrap();
    close(beam.signed_volume(), area * 3000.);
    // A profile with a hole goes round a closed path only.
    let tube = vec![vec![[-50., -50.], [50., -50.], [50., 50.], [-50., 50.]], vec![[-40., -40.], [-40., 40.], [40., 40.], [40., -40.]]];
    let ring = [([0., 0., 0.], up), ([2000., 0., 0.], up), ([2000., 2000., 0.], up), ([0., 2000., 0.], up)];
    let hollow = sweep(&ring, true, &tube).unwrap();
    close(hollow.signed_volume(), (100. * 100. - 80. * 80.) * 4. * 2000.);
    assert!(sweep(&ring[..2], false, &tube).is_err());
    // A path that turns back, or one of a single point, is refused.
    assert!(sweep(&[([0., 0., 0.], up), ([1000., 0., 0.], up), ([0., 0., 0.], up)], false, &square).is_err());
    assert!(sweep(&[([0., 0., 0.], up)], false, &square).is_err());
}

#[test]
fn a_sweep_whose_path_runs_along_its_points_z_never_turns_its_profile_over() {
    use super::sweep::sweep;
    let up = [0., 0., 1.];
    // A post up, then a beam across, its points' Z all up: the post runs along it, which says nothing of its up there, so it
    // is carried round the bend from the beam's; a post turned over on the way would be pinched and hold far less.
    let square = vec![vec![[-30., -50.], [30., -50.], [30., 50.], [-30., 50.]]];
    let post = sweep(&[([0., 0., 0.], up), ([0., 0., 1000.], up), ([1000., 0., 1000.], up)], false, &square).unwrap();
    close(post.signed_volume(), 60. * 100. * 2000.);
    // A frame stood up in a vertical plane with its points' Z all up, in its plane: every member's up points into the frame,
    // the jambs' as the sills', so the profile's 100 lies in the plane about the border and its 60 out of it.
    let frame = vec![vec![[0., -50.], [60., -50.], [60., 50.], [0., 50.]]];
    let border = [([0., 0., 0.], up), ([1200., 0., 0.], up), ([1200., 0., 900.], up), ([0., 0., 900.], up)];
    let stood = sweep(&border, true, &frame).unwrap();
    close(stood.signed_volume(), 60. * (1300. * 1000. - 1100. * 800.));
    let side = |lo: f64, hi: f64| stood.vertices.iter().all(|v| (lo - 1e-6..=hi + 1e-6).contains(&v[1]));
    assert!(side(0., 60.) || side(-60., 0.), "the frame stands 60 out of its plane, on one side of it");
}

#[test]
fn a_sweep_round_a_closed_path_turns_its_profile_over_where_it_turns_most_anyway() {
    use super::sweep::sweep;
    let up = [0., 0., 1.];
    // Round this path the ups its points give can't all agree with the up carried from the point before, so one piece turns
    // the profile over. On the piece back to the first point it would turn about 176 degrees and pinch the solid to 23.08e6
    // mm³; on the piece into the last point, whose up is furthest from the one carried into it, it turns 108 and the solid
    // holds 24.38e6 (the profile's area times the path's length is 28.97e6).
    let square = [vec![[-30., -50.], [30., -50.], [30., 50.], [-30., 50.]]];
    let path = [([0., 0., 0.], up), ([-1000., 0., 0.], up), ([0., -1000., 0.], up), ([0., -1000., -1000.], up)];
    let volume = sweep(&path, true, &square).unwrap().signed_volume();
    assert!((volume - 24.3773e6).abs() < 1e3, "the solid holds {volume} mm³");
}

#[test]
fn a_sweep_round_a_closed_path_whose_points_give_no_up_spreads_its_twist_over_every_piece() {
    use super::sweep::{carry, ups};
    // Eight pieces of a metre round a loop that isn't flat (two out along x, across, back, up, back, across and down): an up
    // carried once round it comes back turned about the path, here by about 51 degrees. Spread round it, each piece twists
    // an eighth of that, rather than the piece back to the first point all of it.
    let points: [P3; 8] = [
        [0., 0., 0.],
        [1000., 0., 0.],
        [2000., 0., 0.],
        [2000., 1000., 0.],
        [1000., 1000., 0.],
        [1000., 1000., 1000.],
        [0., 1000., 1000.],
        [0., 0., 1000.],
    ];
    let n = points.len();
    // The way the path runs at each point, halfway round its turn there, as a sweep takes it.
    let alongs: Vec<P3> = (0..n)
        .map(|k| {
            let (a, b) = (unit(sub(points[k], points[(k + n - 1) % n])).unwrap(), unit(sub(points[(k + 1) % n], points[k])).unwrap());
            unit(add(a, b)).unwrap()
        })
        .collect();
    let ups = ups(&points, &alongs, &[None; 8], true);
    let twists: Vec<f64> = (0..n)
        .map(|k| {
            let (along, up) = (alongs[(k + 1) % n], ups[(k + 1) % n]);
            let carried = carry(ups[k], alongs[k], along);
            dot(cross(carried, up), along).atan2(dot(carried, up)).to_degrees()
        })
        .collect();
    let whole: f64 = twists.iter().sum();
    assert!(whole.abs() > 45., "the path turns its up {whole} degrees once round: {twists:?}");
    for t in &twists {
        assert!((t - whole / 8.).abs() < 0.01, "{twists:?} don't each take an eighth of {whole} degrees");
    }
    for (up, along) in ups.iter().zip(&alongs) {
        assert!((norm(*up) - 1.).abs() < 1e-9 && dot(*up, *along).abs() < 1e-9, "{up:?} is no up square to the path");
    }
}

#[test]
fn a_sweep_spreads_the_twist_between_two_points_that_give_an_up_by_how_far_along_each_point_is() {
    use super::sweep::ups;
    // A straight open path along x, its second point's up Z and its fifth's Y, the others giving none: the up turns a quarter
    // round between the two, each point between taking the share of it that it has come of their 4 m (1 m and 3 m), and is
    // carried on unturned before the first and after the last.
    let points = [0., 500., 1500., 3500., 4500., 5000.].map(|x| [x, 0., 0.]);
    let mut given = [None; 6];
    given[1] = Some([0., 0., 1.]);
    given[4] = Some([0., 1., 0.]);
    let ups = ups(&points, &[[1., 0., 0.]; 6], &given, false);
    assert_eq!(ups.len(), 6);
    for (up, degrees) in ups.iter().zip([0., 0., 22.5, 67.5, 90., 90.]) {
        let a = f64::to_radians(degrees);
        near(*up, [0., a.sin(), a.cos()], 1e-9);
    }
}

#[test]
fn hostile_profiles_are_refused_with_a_reason_never_a_panic() {
    let tri = json!([[0, 0], [100, 0], [0, 100]]);
    let long: Vec<[f64; 2]> = (0..257).map(|k| f64::from(k) / 257. * std::f64::consts::TAU).map(|a| [a.cos(), a.sin()]).collect();
    let refused = [
        json!({"name": "", "rings": [tri]}),
        json!({"name": "x".repeat(129), "rings": [tri]}),
        json!({"name": "none", "rings": []}),
        json!({"name": "two points", "rings": [[[0, 0], [1, 0]]]}),
        json!({"name": "flat", "rings": [[[0, 0], [1, 0], [2, 0]]]}),
        json!({"name": "bow tie", "rings": [[[0, 0], [10, 10], [10, 0], [0, 10]]]}),
        json!({"name": "far", "rings": [[[0, 0], [1.0e7, 0], [0, 1]]]}),
        json!({"name": "hole on the edge", "rings": [[[0, 0], [100, 0], [100, 100], [0, 100]], [[0, 10], [10, 10], [10, 20]]]}),
        json!({"name": "too many", "rings": vec![tri.clone(); 17]}),
        json!({"name": "too long", "rings": [long]}),
        json!({"name": "too many points", "rings": [circle(0., 1000., 200), circle(-500., 100., 200), circle(500., 100., 200)]}),
        // Apart, but a loop outside the outline, or an island in a hole, would be swept inside out.
        json!({"name": "beside", "rings": [[[-50, -50], [50, -50], [50, 50], [-50, 50]], [[100, -20], [140, -20], [140, 20], [100, 20]]]}),
        json!({"name": "island", "rings": [circle(0., 100., 24), circle(0., 80., 24), circle(0., 40., 24)]}),
    ];
    for p in refused {
        let refused = serde_json::from_value::<LoadedProfile>(p.clone()).map_err(|e| e.to_string()).and_then(|q| q.check());
        assert!(refused.is_err(), "{p}");
    }
    let unread = [
        json!({"name": "no section", "section": "IPE 9999"}),
        json!({"name": "neither"}),
        json!({"name": "both", "rings": [tri], "section": "IPE 100"}),
        json!({"name": "colour", "rings": [tri], "colour": 1}),
        json!({"name": "nan", "rings": [[["a", 0], [1, 0], [0, 1]]]}),
    ];
    for p in unread {
        assert!(serde_json::from_value::<LoadedProfile>(p.clone()).is_err(), "{p}");
    }
    let nan = LoadedProfile { name: "nan".into(), rings: vec![vec![[f64::NAN, 0.], [1., 0.], [0., 1.]]] };
    assert!(nan.check().is_err());
    // A family's sweep carries a profile it has loaded, of a name it has once, of at most 32.
    let mut d = frame_panel_sweep();
    d.profiles.clear();
    assert!(d.check().unwrap_err().contains("isn't loaded"));
    let mut d = frame_panel_sweep();
    d.profiles.push(frame_profile());
    assert!(d.check().is_err(), "two profiles of one name");
    let mut d = frame_panel_sweep();
    d.profiles.extend((0..32).map(|k| LoadedProfile { name: format!("extra {k}"), ..frame_profile() }));
    assert!(d.check().is_err(), "33 profiles");
    // A hole inside the outline is one.
    let tube = json!({"name": "tube", "rings": [circle(0., 100., 24), circle(0., 80., 24)]});
    serde_json::from_value::<LoadedProfile>(tube).unwrap().check().unwrap();
}

#[test]
fn profiles_load_and_unload_and_a_sweep_is_made_on_a_line() {
    let mut d =
        Definition { nodes: frame_panel_sweep().nodes.into_iter().filter(|n| n.id.starts_with('p')).collect(), ..Definition::default() };
    let border = d.add_chain(&["p1".into(), "p2".into(), "p3".into(), "p4".into()], true).unwrap();
    assert!(d.add_sweep(&border, "Frame 60x100", false).unwrap_err().contains("isn't loaded"));
    d.load_profile(frame_profile()).unwrap();
    let swept = d.add_sweep(&border, "Frame 60x100", false).unwrap();
    assert!(d.add_sweep("p1", "Frame 60x100", false).is_err(), "a point is no path");
    let r = evaluated(&d);
    close(form(&r, &swept).signed_volume(), frame_volume(1200., 900., 60., 100.));
    // Loaded again, a profile of the same name is replaced; while a sweep carries it, it stays.
    d.load_profile(LoadedProfile { rings: vec![vec![[0., -25.], [40., -25.], [40., 25.], [0., 25.]]], ..frame_profile() }).unwrap();
    assert_eq!(d.profiles.len(), 1);
    close(form(&evaluated(&d), &swept).signed_volume(), frame_volume(1200., 900., 40., 50.));
    assert!(d.unload_profile("Frame 60x100").is_err());
    d.remove(&[swept]);
    d.unload_profile("Frame 60x100").unwrap();
    assert!(d.profiles.is_empty());
    assert!(d.load_profile(LoadedProfile { name: "bad".into(), rings: vec![vec![[0., 0.], [1., 0.]]] }).is_err());
}

/// A project with family `name` of definition `d`, and the 6 m by 4 m tower 9 m high, its south face divided a metre each way.
fn tower_with(name: &str, d: &Definition) -> (Session, Id) {
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": name, "types": {"A": {}}, "adaptive": d}));
    let mass = id(&run(&mut s, "mass", json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "height": 9000}))["id"]);
    let south = id(&run(&mut s, "divide_surface", json!({"mass": mass, "faces": [0], "u": {"number": 6}, "v": {"number": 9}}))["ids"][0]);
    (s, south)
}

/// Family `family` placed with its points 1, 2, … on `nodes` of `surface`.
fn on_nodes(s: &mut Session, family: &str, surface: Id, nodes: &[(u32, u32)]) -> Id {
    let hosts: serde_json::Map<String, Value> =
        (1..).zip(nodes).map(|(n, (u, v))| (n.to_string(), json!({"on": "node", "surface": surface, "u": u, "v": v}))).collect();
    id(&run(s, "adaptive_place", json!({"family": family, "placements": [{"adaptive": {"hosts": hosts}}]}))["ids"][0])
}

/// The corners of the triangles of component `id`'s form `form`, in the project.
fn corners_of(s: &Session, id: Id, form: &str) -> Vec<P3> {
    let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!("{id} is no component") };
    let r = s.model.component_adaptive_evaluation(c).unwrap();
    assert!(!r.failed(), "{:?}", r.diagnostics);
    let axes = s.model.component_axes(c).unwrap();
    let Some(Evaluated::Form { mesh, .. }) = r.values.get(form) else { panic!("{id} has no form {form}") };
    mesh.vertices.iter().map(|v| axes.point(*v)).collect()
}

#[test]
fn a_swept_frame_on_a_face_stands_square_to_it_in_its_cell_and_repeats() {
    let (mut s, south) = tower_with("Framed", &frame_panel_sweep());
    let first = on_nodes(&mut s, "Framed", south, &[(0, 0), (1, 0), (1, 1), (0, 1)]);
    let made = run(&mut s, "repeat", json!({"id": first}));
    assert_eq!(made["ids"].as_array().map(Vec::len), Some(6 * 9 - 1), "{made}");
    let lookup = s.model.lookup();
    let panels: Vec<Id> = lookup.referrers(&s.model.guid(south)).collect();
    assert_eq!(panels.len(), 6 * 9);
    for p in panels {
        let Some(Element::Component(c)) = s.model.elements.get(p) else { panic!("{p}") };
        let PointHost::Node { u, v, .. } = c.adaptive.as_ref().unwrap().hosts[&1];
        let (x0, z0) = (f64::from(u) * 1000., f64::from(v) * 1000.);
        // The frame inside its cell of the face, 50 out of it and 50 in: square to it.
        for q in corners_of(&s, p, "frame") {
            assert!(q[0] >= x0 - 1e-6 && q[0] <= x0 + 1000. + 1e-6 && q[2] >= z0 - 1e-6 && q[2] <= z0 + 1000. + 1e-6, "{p}: {q:?}");
            assert!(q[1].abs() <= 50. + 1e-6, "{p}: {q:?}");
        }
        // Its glass 50 in from the cell's edges, 12 either side of the face.
        for q in corners_of(&s, p, "glass") {
            assert!(q[0] >= x0 + 50. - 1e-6 && q[0] <= x0 + 950. + 1e-6 && q[1].abs() <= 12. + 1e-6, "{p}: {q:?}");
        }
    }
}

#[test]
fn a_frame_of_lofts_on_a_curved_surface_stands_square_to_it_under_each_corner() {
    // Twelve sides of 6 m round, six of them divided as one surface, a node on each edge every 2.25 m up.
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Framed", "types": {"A": {}}, "adaptive": frame_panel_loft()}));
    let r = 6000.;
    let boundary: Vec<[f64; 2]> = (0..12).map(|k| f64::from(k) * 30f64.to_radians()).map(|a| [r * a.cos(), r * a.sin()]).collect();
    let mass = id(&run(&mut s, "mass", json!({"boundary": boundary, "height": 9000}))["id"]);
    let surface = id(&run(
        &mut s,
        "divide_surface",
        json!({"mass": mass, "faces": [0, 1, 2, 3, 4, 5], "as_one": true, "u": {"number": 6}, "v": {"number": 4}}),
    )["ids"][0]);
    let first = on_nodes(&mut s, "Framed", surface, &[(0, 0), (1, 0), (1, 1), (0, 1)]);
    let made = run(&mut s, "repeat", json!({"id": first}));
    assert_eq!(made["ids"].as_array().map(Vec::len), Some(6 * 4 - 1), "{made}");
    let Some(Element::DividedSurface(d)) = s.model.elements.get(surface) else { panic!("a divided surface") };
    let grid = Grid::of(&s.model, d).unwrap();
    let lookup = s.model.lookup();
    for p in lookup.referrers(&s.model.guid(surface)) {
        let Some(Element::Component(c)) = s.model.elements.get(p) else { panic!("{p}") };
        let ev = s.model.component_adaptive_evaluation(c).unwrap();
        assert!(!ev.failed(), "{p}: {:?}", ev.diagnostics);
        let hosts = &c.adaptive.as_ref().unwrap().hosts;
        for corner in 1..=4u32 {
            let PointHost::Node { u, v, .. } = hosts[&corner];
            let node = grid.node(u, v).unwrap();
            // Each corner's section stands along the surface's normal there: its outer points 50 out and 50 in along it.
            let at = frame_of(&ev, &format!("p{corner}")).origin;
            let (top, bottom) = (frame_of(&ev, &format!("o{corner}t")).origin, frame_of(&ev, &format!("o{corner}b")).origin);
            near(sub(top, at), mul(node.z, 50.), 1e-6);
            near(sub(bottom, at), mul(node.z, -50.), 1e-6);
            // And its inner points in from the corner along the surface, square to the normal.
            let inner = frame_of(&ev, &format!("n{corner}t")).origin;
            assert!((dot(sub(inner, top), node.z)).abs() < 1e-6, "{p}: corner {corner} leans off the surface");
            close(norm(sub(inner, top)), 60. * 2f64.sqrt());
        }
        for i in 1..=4u32 {
            let Some(Evaluated::Form { mesh, .. }) = ev.values.get(&format!("member{i}")) else { panic!("{p}: member {i}") };
            // About a straight member's: 60 wide, 100 deep, as long as the middle of its mitred ends, but for the surface's turn
            // under its corners; one twisted or turned inside out would hold far less.
            let (a, b) = (frame_of(&ev, &format!("p{i}")).origin, frame_of(&ev, &format!("p{}", i % 4 + 1)).origin);
            let expected = 60. * 100. * (norm(sub(b, a)) - 60.);
            let volume = mesh.signed_volume();
            assert!((volume - expected).abs() < 0.1 * expected, "{p}: member {i} holds {volume} mm³, not about {expected}");
        }
    }
}
