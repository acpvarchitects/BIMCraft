//! Divided surfaces, driven as the window and agents drive them: a face of a mass divided, an adaptive panel placed on four
//! of its nodes, following them as the mass and the grid change, and repeated across the grid.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::divided::{DividedSurface, Grid, Layout, MAX_DIVISIONS, PointHost, Spacing, shows_own_face, stations};
use super::four_point_panel;
use crate::engine::Session;
use crate::model::{Element, Id, Model};
use crate::view3d::{Camera, P3, dot, sub};

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn id(v: &Value) -> Id {
    v.as_u64().unwrap_or_else(|| panic!("{v} is no id"))
}

fn near(a: P3, b: P3) {
    assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6), "{a:?} is not {b:?}");
}

/// A project with the four-point panel as `Panel`, and a mass 6 m by 4 m and 9 m high: its face 0 is the south one, 1 the east.
fn tower() -> (Session, Id) {
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Panel", "types": {"A": {}}, "adaptive": four_point_panel()}));
    let mass = id(&run(&mut s, "mass", json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "height": 9000}))["id"]);
    (s, mass)
}

/// Face `face` of `mass` divided 6 along by 9 up: on the south face, a node every metre each way.
fn divided(s: &mut Session, mass: Id, face: usize) -> Id {
    id(&run(s, "divide_surface", json!({"mass": mass, "faces": [face], "u": {"number": 6}, "v": {"number": 9}}))["ids"][0])
}

fn grid(s: &Session, surface: Id) -> Grid {
    let Some(Element::DividedSurface(d)) = s.model.elements.get(surface) else { panic!("{surface} is no divided surface") };
    Grid::of(&s.model, d).unwrap_or_else(|| panic!("{surface} has no grid"))
}

/// The panel placed with its points 1 to 4 on nodes `nodes` of `surface`.
fn on_nodes(s: &mut Session, surface: Id, nodes: [(u32, u32); 4]) -> Id {
    let hosts: serde_json::Map<String, Value> =
        (1..=4).zip(nodes).map(|(n, (u, v))| (n.to_string(), json!({"on": "node", "surface": surface, "u": u, "v": v}))).collect();
    id(&run(s, "adaptive_place", json!({"family": "Panel", "placements": [{"adaptive": {"hosts": hosts}}]}))["ids"][0])
}

/// Where component `id`'s points are in the project, in their numbers' order.
fn points(s: &Session, id: Id) -> Vec<P3> {
    let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!("{id} is no component") };
    s.model.adaptive_points(c).into_iter().map(|(_, f)| f.origin).collect()
}

fn hosts(s: &Session, id: Id) -> BTreeMap<u32, PointHost> {
    let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!("{id} is no component") };
    c.adaptive.as_ref().map(|a| a.hosts.clone()).unwrap_or_default()
}

/// The corners of component `id`'s triangles in the project.
fn corners(s: &Session, id: Id) -> Vec<P3> {
    let Some(Element::Component(c)) = s.model.elements.get(id) else { panic!("{id} is no component") };
    s.model.component_pieces(c).into_iter().flat_map(|p| p.tris.into_iter().flatten()).collect()
}

/// The components standing on nodes of `surface`, by the node their point 1 is on.
fn on_surface(s: &Session, surface: Id) -> BTreeMap<(u32, u32), Id> {
    let g = s.model.guid(surface);
    let mut out = BTreeMap::new();
    for (id, e) in s.model.elements.iter() {
        if let Element::Component(c) = e
            && let Some(PointHost::Node { surface, u, v }) = c.adaptive.as_ref().and_then(|a| a.hosts.get(&1)).copied()
            && surface == g
        {
            out.insert((u, v), *id);
        }
    }
    out
}

#[test]
fn a_divided_face_has_its_nodes_where_its_lines_cross_square_to_it_and_out_of_the_mass() {
    let (mut s, mass) = tower();
    let made = run(&mut s, "divide_surface", json!({"mass": mass, "faces": [0, 1], "u": {"number": 6}, "v": {"number": 9}}));
    let (south, east) = (id(&made["ids"][0]), id(&made["ids"][1]));
    let g = grid(&s, south);
    assert_eq!(g.size(), (7, 10), "6 by 9 divisions, borders included");
    for ((i, j), at) in [((0, 0), [0., 0., 0.]), ((6, 9), [6000., 0., 9000.]), ((2, 3), [2000., 0., 3000.])] {
        near(g.point(i, j).unwrap(), at);
    }
    let f = g.node(2, 3).unwrap();
    near(f.origin, [2000., 0., 3000.]);
    near(f.z, [0., -1., 0.]);
    near(f.x, [1., 0., 0.]);
    near(f.y, [0., 0., 1.]);
    let f = grid(&s, east).node(0, 0).unwrap();
    near(f.origin, [6000., 0., 0.]);
    near(f.z, [1., 0., 0.]);
    near(f.x, [0., 1., 0.]);
    assert_eq!(grid(&s, east).lines().len(), 7 + 10);
    // Its nodes shown, for points to snap to.
    run(&mut s, "modify", json!({"id": south, "nodes": true}));
    assert!(matches!(s.model.elements.get(south), Some(Element::DividedSurface(d)) if d.nodes));
}

#[test]
fn lines_at_a_distance_are_measured_out_from_the_middle() {
    let close = |a: Vec<f64>, b: &[f64]| {
        assert!(a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9), "{a:?} is not {b:?}");
    };
    close(stations(Layout::by_distance(1000.), 3000.), &[0., 1. / 3., 2. / 3., 1.]);
    close(stations(Layout::by_distance(1000.), 3500.), &[0., 250. / 3500., 1250. / 3500., 2250. / 3500., 3250. / 3500., 1.]);
    // A line nearer an end than a millimetre is that end's.
    close(stations(Layout::by_distance(1000.), 3000.5), &[0., 1000.25 / 3000.5, 2000.25 / 3000.5, 1.]);
    close(stations(Layout::by_number(4), 123.), &[0., 0.25, 0.5, 0.75, 1.]);
    // Lines too close are spread, so a grid stays in bounds.
    assert!(stations(Layout::by_distance(1.), 1.0e6).len() <= MAX_DIVISIONS as usize + 1);
    let (mut s, mass) = tower();
    let south = id(&run(&mut s, "divide_surface", json!({"mass": mass, "faces": [0], "u": {"distance": 1000}}))["ids"][0]);
    assert_eq!(grid(&s, south).size().0, 7, "a line a metre along a face 6 m long");
    // The properties' way: a layout, and the number and distance it reads, each changed alone.
    run(&mut s, "modify", json!({"id": south, "u": {"distance": 2000}}));
    assert_eq!(grid(&s, south).size().0, 4);
    run(&mut s, "modify", json!({"id": south, "u": {"layout": "number"}}));
    assert_eq!(grid(&s, south).size().0, 11, "its number, 10 unless given");
    run(&mut s, "modify", json!({"id": south, "u": {"number": 3}}));
    assert_eq!(grid(&s, south).size().0, 4);
    let Some(Element::DividedSurface(d)) = s.model.elements.get(south) else { panic!("a divided surface") };
    assert_eq!((d.u.layout, d.u.number, d.u.distance), (Spacing::Number, 3, 2000.));
    // A number typed in a window comes as a float: a whole one is read, another refused.
    run(&mut s, "modify", json!({"id": south, "u": {"number": 5.0}}));
    assert_eq!(grid(&s, south).size().0, 6);
    assert!(s.execute("modify", &json!({"id": south, "u": {"number": 2.5}})).is_err());
}

#[test]
fn a_face_is_divided_once_and_its_grid_kept_in_bounds() {
    let (mut s, mass) = tower();
    run(&mut s, "divide_surface", json!({"mass": mass, "faces": [0]}));
    let again = s.execute("divide_surface", &json!({"mass": mass, "faces": [0]})).unwrap_err();
    assert!(again.contains("divided already"), "{again}");
    for bad in [
        json!({"mass": mass, "faces": [4]}),
        json!({"mass": mass, "faces": []}),
        json!({"mass": mass, "faces": [1], "u": {"number": 0}}),
        json!({"mass": mass, "faces": [1], "u": {"number": MAX_DIVISIONS + 1}}),
        json!({"mass": mass, "faces": [1], "v": {"distance": -5}}),
        json!({"mass": mass, "faces": [1], "v": {"spacing": 5}}),
        json!({"mass": mass, "faces": [1], "nodes": "yes"}),
        json!({"faces": [1]}),
    ] {
        assert!(s.execute("divide_surface", &bad).is_err(), "{bad}");
    }
    let rest = run(&mut s, "divide_surface", json!({"mass": mass, "faces": [1, 2, 3]}));
    assert_eq!(rest["ids"].as_array().map(Vec::len), Some(3), "each face its own");
}

#[test]
fn a_twisted_face_is_divided_as_its_twin_edges_rule_it() {
    let mut s = Session::new();
    // Its top turned a twelfth of a turn over its base.
    let (b0, b1, t1, t0) = ([0., 0., 0.], [4000., 0., 0.], [4732., 1268., 8000.], [1268., -732., 8000.]);
    let mass = id(&run(
        &mut s,
        "mass",
        json!({"boundary": [[0, 0], [4000, 0], [4000, 4000], [0, 4000]], "top": [[1268, -732], [4732, 1268], [2732, 4732], [-732, 2732]], "height": 8000}),
    )["id"]);
    let surface = id(&run(&mut s, "divide_surface", json!({"mass": mass, "faces": [0], "u": {"number": 4}, "v": {"number": 8}}))["ids"][0]);
    let g = grid(&s, surface);
    let lerp = |a: P3, b: P3, t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    for (i, j) in [(0, 0), (4, 8), (2, 4), (1, 6), (3, 1)] {
        let (u, v) = (f64::from(i) / 4., f64::from(j) / 8.);
        let at = lerp(lerp(b0, b1, u), lerp(t0, t1, u), v);
        near(g.point(i, j).unwrap(), at);
        let f = g.node(i, j).unwrap();
        near(f.origin, at);
        // Square to both its lines through the node, and out of the mass.
        let (along, up) = (lerp(sub(b1, b0), sub(t1, t0), v), lerp(sub(t0, b0), sub(t1, b1), u));
        assert!(dot(f.z, along).abs() < 1e-9 * dot(along, along).sqrt(), "{i}, {j}");
        assert!(dot(f.z, up).abs() < 1e-9 * dot(up, up).sqrt(), "{i}, {j}");
        assert!(dot(f.z, [at[0] - 2000., at[1] - 2000., 0.]) > 0., "{i}, {j}: out of the mass");
    }
}

#[test]
fn a_panel_on_four_nodes_stands_on_them_out_of_the_mass() {
    let (mut s, mass) = tower();
    let south = divided(&mut s, mass, 0);
    let panel = on_nodes(&mut s, south, [(1, 1), (2, 1), (2, 2), (1, 2)]);
    let at = points(&s, panel);
    for (p, want) in at.iter().zip([[1000., 0., 1000.], [2000., 0., 1000.], [2000., 0., 2000.], [1000., 0., 2000.]]) {
        near(*p, want);
    }
    // Modelled lying flat and thickened up, it stands on the face and thickens out of it, to the south.
    let tris = corners(&s, panel);
    assert!(tris.iter().all(|p| p[1] <= 1e-6), "into the mass: {tris:?}");
    assert!(tris.iter().any(|p| (p[1] + 60.).abs() < 1e-6), "not 60 mm out: {tris:?}");
    assert_eq!(hosts(&s, panel).get(&3), Some(&PointHost::Node { surface: s.model.guid(south), u: 2, v: 2 }));
    // On the east face, it thickens to the east.
    let east = divided(&mut s, mass, 1);
    let panel = on_nodes(&mut s, east, [(1, 1), (2, 1), (2, 2), (1, 2)]);
    let tris = corners(&s, panel);
    assert!(tris.iter().all(|p| p[0] >= 6000. - 1e-6) && tris.iter().any(|p| (p[0] - 6060.).abs() < 1e-6), "{tris:?}");
    // A node no grid has is refused.
    let off = json!({"family": "Panel", "placements": [{"adaptive": {"hosts": {"1": {"on": "node", "surface": south, "u": 7, "v": 0}}}}]});
    assert!(s.execute("adaptive_place", &off).unwrap_err().contains("no node"));
}

#[test]
fn points_on_nodes_follow_the_mass_and_the_grid() {
    let (mut s, mass) = tower();
    let south = divided(&mut s, mass, 0);
    let panel = on_nodes(&mut s, south, [(1, 1), (2, 1), (2, 2), (1, 2)]);
    run(&mut s, "move", json!({"ids": [mass], "by": [500, -300]}));
    near(points(&s, panel)[2], [2500., -300., 2000.]);
    run(&mut s, "modify", json!({"id": mass, "height": 18000}));
    near(points(&s, panel)[2], [2500., -300., 4000.]);
    run(&mut s, "modify", json!({"id": south, "u": {"number": 12}}));
    near(points(&s, panel)[2], [1500., -300., 4000.]);
    run(&mut s, "undo", json!({}));
    near(points(&s, panel)[2], [2500., -300., 4000.]);
    // Moved itself, it goes back onto its nodes.
    run(&mut s, "move", json!({"ids": [panel], "by": [100, 100]}));
    near(points(&s, panel)[2], [2500., -300., 4000.]);
}

#[test]
fn a_point_whose_node_goes_lets_go_of_it_where_it_stands() {
    let (mut s, mass) = tower();
    let south = divided(&mut s, mass, 0);
    let panel = on_nodes(&mut s, south, [(4, 1), (5, 1), (5, 2), (4, 2)]);
    let was = points(&s, panel);
    run(&mut s, "modify", json!({"id": south, "u": {"number": 4}}));
    assert_eq!(hosts(&s, panel).keys().copied().collect::<Vec<_>>(), vec![1, 4], "nodes (5, 1) and (5, 2) are gone");
    let now = points(&s, panel);
    near(now[1], was[1]);
    near(now[2], was[2]);
    near(now[0], [6000., 0., 1000.]);
    // Dragged off its node, a point lets go of it.
    run(&mut s, "adaptive_move", json!({"id": panel, "number": 1, "to": [5000, -100, 900]}));
    assert_eq!(hosts(&s, panel).keys().copied().collect::<Vec<_>>(), vec![4]);
    near(points(&s, panel)[0], [5000., -100., 900.]);
}

#[test]
fn deleting_the_surface_or_its_mass_lets_the_points_go_and_keeps_the_panel() {
    let (mut s, mass) = tower();
    let south = divided(&mut s, mass, 0);
    let panel = on_nodes(&mut s, south, [(1, 1), (2, 1), (2, 2), (1, 2)]);
    let was = points(&s, panel);
    run(&mut s, "delete", json!({"ids": [south]}));
    assert!(hosts(&s, panel).is_empty());
    assert_eq!(points(&s, panel), was);
    run(&mut s, "undo", json!({}));
    assert_eq!(hosts(&s, panel).len(), 4);
    let deleted = run(&mut s, "delete", json!({"ids": [mass]}))["deleted"].clone();
    assert!(deleted.as_array().is_some_and(|d| d.contains(&json!(south))), "the mass takes its divided surfaces: {deleted}");
    assert!(hosts(&s, panel).is_empty());
    assert_eq!(points(&s, panel), was);
}

#[test]
fn a_copy_of_a_panel_on_nodes_stands_where_it_is_put_on_none() {
    let (mut s, mass) = tower();
    let south = divided(&mut s, mass, 0);
    let panel = on_nodes(&mut s, south, [(1, 1), (2, 1), (2, 2), (1, 2)]);
    let copy = id(&run(&mut s, "copy", json!({"ids": [panel], "by": [0, -2000]}))["ids"][0]);
    assert!(hosts(&s, copy).is_empty());
    near(points(&s, copy)[0], [1000., -2000., 1000.]);
    assert_eq!(hosts(&s, panel).len(), 4);
}

#[test]
fn repeat_fills_the_grid_with_copies_on_its_nodes_in_one_step() {
    let (mut s, mass) = tower();
    let south = divided(&mut s, mass, 0);
    let panel = on_nodes(&mut s, south, [(0, 0), (1, 0), (1, 1), (0, 1)]);
    let made = run(&mut s, "repeat", json!({"id": panel}));
    assert_eq!(made["ids"].as_array().map(Vec::len), Some(6 * 9 - 1), "{made}");
    assert_eq!(made["step"], json!([1, 1]));
    let cells = on_surface(&s, south);
    assert_eq!(cells.len(), 6 * 9);
    assert_eq!(cells.keys().copied().collect::<BTreeSet<_>>(), (0..9).flat_map(|v| (0..6).map(move |u| (u, v))).collect());
    let top = cells[&(5, 8)];
    near(points(&s, top)[2], [6000., 0., 9000.]);
    assert!(corners(&s, top).iter().all(|p| p[1] <= 1e-6), "each copy stands out of the mass");
    run(&mut s, "undo", json!({}));
    assert_eq!(on_surface(&s, south).len(), 1, "one undo takes every copy back");
    run(&mut s, "repeat", json!({"id": panel}));
    let again = run(&mut s, "repeat", json!({"id": panel}));
    assert_eq!(again["ids"], json!([]));
    assert_eq!(again["skipped"], json!(6 * 9 - 1), "every place is taken");
    // The copies follow their nodes as the first does.
    run(&mut s, "modify", json!({"id": mass, "height": 18000}));
    near(points(&s, on_surface(&s, south)[&(5, 8)])[2], [6000., 0., 18000.]);
}

#[test]
fn repeat_steps_as_far_as_it_is_told_and_wants_every_point_on_one_surfaces_nodes() {
    let (mut s, mass) = tower();
    let south = divided(&mut s, mass, 0);
    let panel = on_nodes(&mut s, south, [(0, 0), (1, 0), (1, 1), (0, 1)]);
    let made = run(&mut s, "repeat", json!({"id": panel, "step": [2, 3]}));
    assert_eq!(made["ids"].as_array().map(Vec::len), Some(3 * 3 - 1), "{made}");
    for bad in [json!({"id": panel, "step": [0, 1]}), json!({"id": panel, "step": [1]}), json!({"id": panel, "spacing": 2}), json!({})] {
        assert!(s.execute("repeat", &bad).is_err(), "{bad}");
    }
    // A panel with a point on no node isn't repeated.
    let loose = on_nodes(&mut s, south, [(3, 3), (4, 3), (4, 4), (3, 4)]);
    run(&mut s, "adaptive_move", json!({"id": loose, "number": 2, "to": [4000, -100, 3000]}));
    assert!(s.execute("repeat", &json!({"id": loose})).unwrap_err().contains("no node"));
}

#[test]
fn a_file_keeps_divided_surfaces_and_the_points_on_their_nodes() {
    let (mut s, mass) = tower();
    let south = divided(&mut s, mass, 0);
    run(&mut s, "modify", json!({"id": south, "u": {"distance": 1500}, "nodes": true}));
    let panel = on_nodes(&mut s, south, [(1, 1), (2, 1), (2, 2), (1, 2)]);
    let (back, left_out) = Model::read(&serde_json::to_string(&*s.model).unwrap()).unwrap();
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!(back.elements.get(south), s.model.elements.get(south));
    assert_eq!(back.elements.get(panel), s.model.elements.get(panel));
}

/// How many pixels differ between two pictures of one camera.
fn changed(a: &crate::view3d::Image, b: &crate::view3d::Image) -> usize {
    let (w, h) = (a.width, a.height);
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (f64::from(x) + 0.5, f64::from(y) + 0.5)))
        .filter(|&(x, y)| a.color(x, y) != b.color(x, y))
        .count()
}

fn picture(s: &Session, cam: &crate::view3d::Camera) -> crate::view3d::Image {
    crate::view3d::Scene::new(&s.model).render_in(cam, &[], &crate::graphics::Look::of_3d(&s.model))
}

#[test]
fn a_divided_surface_draws_its_grid_on_its_face_in_the_3d_view() {
    use crate::view3d::{AZIMUTH, ELEVATION, Scene};
    let (mut s, mass) = tower();
    let cam = Scene::new(&s.model).fit(AZIMUTH, ELEVATION, 480, 360);
    let plain = picture(&s, &cam);
    let south = divided(&mut s, mass, 0);
    let ruled = picture(&s, &cam);
    let lines = changed(&plain, &ruled);
    assert!(lines > 300, "its 17 lines over the south face: {lines} pixels");
    // All on the south face: none outside its outline as the picture has it.
    let corners = [[0.0, 0.0, 0.0], [6000.0, 0.0, 0.0], [6000.0, 0.0, 9000.0], [0.0, 0.0, 9000.0]].map(|p| cam.project(p));
    let (x0, x1) = (corners.iter().map(|c| c.0).fold(f64::MAX, f64::min) - 2.0, corners.iter().map(|c| c.0).fold(f64::MIN, f64::max) + 2.0);
    let (y0, y1) = (corners.iter().map(|c| c.1).fold(f64::MAX, f64::min) - 2.0, corners.iter().map(|c| c.1).fold(f64::MIN, f64::max) + 2.0);
    let outside = (0..ruled.height)
        .flat_map(|y| (0..ruled.width).map(move |x| (f64::from(x) + 0.5, f64::from(y) + 0.5)))
        .filter(|&(x, y)| plain.color(x, y) != ruled.color(x, y))
        .filter(|&(x, y)| !(x0..=x1).contains(&x) || !(y0..=y1).contains(&y))
        .count();
    assert_eq!(outside, 0, "{lines} pixels changed, {outside} of them off the south face");
    // Its nodes shown change nothing in the picture: the window shows them, as it places points.
    run(&mut s, "modify", json!({"id": south, "nodes": true}));
    assert_eq!(changed(&ruled, &picture(&s, &cam)), 0);
    // Deleted, the face is as it was.
    run(&mut s, "delete", json!({"ids": [south]}));
    assert_eq!(changed(&plain, &picture(&s, &cam)), 0);
}

#[test]
fn panels_repeated_over_a_twisted_towers_faces_stand_on_their_nodes_smooth() {
    use crate::view3d::{AZIMUTH, ELEVATION, Scene};
    let mut s = Session::new();
    run(&mut s, "family", json!({"name": "Panel", "types": {"A": {}}, "adaptive": four_point_panel()}));
    // Its top turned a twelfth of a turn over its base: each cell of its faces is a warped quad.
    let mass = id(&run(
        &mut s,
        "mass",
        json!({"boundary": [[0, 0], [4000, 0], [4000, 4000], [0, 4000]], "top": [[1268, -732], [4732, 1268], [2732, 4732], [-732, 2732]], "height": 12000}),
    )["id"]);
    let made = run(&mut s, "divide_surface", json!({"mass": mass, "u": {"number": 4}, "v": {"number": 8}, "nodes": true}));
    let surfaces: Vec<Id> = made["ids"].as_array().unwrap().iter().map(id).collect();
    assert_eq!(surfaces.len(), 4);
    for &surface in &surfaces {
        let first = on_nodes(&mut s, surface, [(0, 0), (1, 0), (1, 1), (0, 1)]);
        let r = run(&mut s, "repeat", json!({"id": first}));
        assert_eq!(r["ids"].as_array().unwrap().len(), 4 * 8 - 1, "{r}");
    }
    let panels: Vec<Id> = s.model.elements.iter().filter(|(_, e)| matches!(e, Element::Component(_))).map(|(id, _)| *id).collect();
    assert_eq!(panels.len(), 4 * 4 * 8, "a panel on every cell of the four faces");
    for &p in &panels {
        let Some(Element::Component(c)) = s.model.elements.get(p) else { panic!("{p}") };
        let placement = s.model.adaptive_placement(c).unwrap();
        assert_eq!(placement.hosts.len(), 4, "{p}: all its points on nodes");
        // A warped cell makes a curved panel: many triangles, not a crease between two.
        let tris: usize = s.model.component_pieces(c).iter().map(|q| q.tris.len()).sum();
        assert!(tris > 12, "{p}: {tris} triangles");
        // Its points where their nodes are.
        for (n, f) in s.model.adaptive_points(c) {
            let PointHost::Node { surface, u, v } = placement.hosts[&n];
            let Some(Element::DividedSurface(d)) = s.model.elements.get(surface) else { panic!("{surface:?}") };
            near(f.origin, Grid::of(&s.model, d).unwrap().point(u, v).unwrap());
        }
    }
    // As the agent docs say, look at it: BIMCRAFT_DIVIDED_DUMP=<folder> writes its picture and the project.
    if let Ok(dir) = std::env::var("BIMCRAFT_DIVIDED_DUMP") {
        std::fs::create_dir_all(&dir).unwrap();
        for (name, azimuth, elevation) in [("south-east", AZIMUTH, ELEVATION), ("south-west", 225.0, 20.0)] {
            let cam = Scene::new(&s.model).fit(azimuth, elevation, 1600, 1200);
            std::fs::write(format!("{dir}/twisted-tower-{name}.png"), picture(&s, &cam).png().unwrap()).unwrap();
        }
        std::fs::write(format!("{dir}/twisted-tower.json"), serde_json::to_string(&*s.model).unwrap()).unwrap();
    }
}

/// How far point `p` stands in front of point `q` seen through camera `cam`, mm: along the line of sight from `q`.
fn in_front(cam: &Camera, p: P3, q: P3) -> f64 {
    let toward = cam.toward(q);
    dot(sub(p, q), toward) / dot(toward, toward).sqrt()
}

#[test]
fn a_node_is_hidden_by_what_stands_in_front_of_it_and_never_by_its_own_twisted_face_as_drawn() {
    use crate::graphics::Look;
    use crate::view3d::Scene;
    let mut s = Session::new();
    // Its top turned an eighth of a turn clockwise over its base: the 3D view draws each side in flat strips, which stand in
    // front of the ruled surface its nodes are on, up to 86 mm here seen square to the face's foot.
    let mass = id(&run(
        &mut s,
        "mass",
        json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]], "top": [[-536, 2707], [3707, -1536], [6536, 1293], [2293, 5536]], "height": 9000}),
    )["id"]);
    // Eleven rows up: a row of nodes on a strip's edge stands on the ruled surface the strips are cut from, so the rows are
    // counted so as to fall between edges for any likely number of strips (`massing::STRIPS`, 16 now; ten rows would all fall
    // on edges at 20). The strips stand off that surface as 1/STRIPS, so the counts below are for 16 and shrink if it is
    // raised (at 24 the view from the south finds 2 nodes, at 32 none, and the aslant one 12): lower them with it.
    let made = run(&mut s, "divide_surface", json!({"mass": mass, "faces": [0], "u": {"number": 10}, "v": {"number": 11}}));
    let g = grid(&s, id(&made["ids"][0]));
    // Hidden Line draws the mass opaque, so at a node a strip more than a pixel's worth in front of it shows, not the grid's lines.
    run(&mut s, "visual_style", json!({"style": "hidden_line"}));
    // The nodes whose pixel, in a picture through `cam`, shows an element at a point more than 50 mm (the window's slack) in
    // front of them: each node's numbers and place, the element and the point.
    let behind = |s: &Session, cam: &Camera| -> Vec<(u32, u32, P3, Id, P3)> {
        let scene = Scene::new(&s.model);
        let shown = scene.render_in(cam, &[], &Look::of_3d(&s.model));
        g.points()
            .into_iter()
            .filter_map(|(i, j, q)| {
                let (x, y, _) = cam.project(q);
                let hit = scene.surface_in(&shown, cam, (x, y))?;
                (in_front(cam, hit.at, q) > 50.0).then_some((i, j, q, hit.id, hit.at))
            })
            .collect()
    };
    // From the south, square to the face's foot: what stands in front of a node is its own face's strip, no more.
    let south = Camera { azimuth: -90.0, elevation: 0.0, scale: 0.08, target: [3000.0, 0.0, 4500.0], width: 640, height: 800, lens: None };
    let own = behind(&s, &south);
    assert!(own.len() >= 5, "{} nodes behind their face's strips", own.len());
    for &(i, j, _, owner, at) in &own {
        assert!(owner == mass && g.shows_face(i, j, &south, at), "node ({i}, {j}): {at:?} is its own face as drawn");
    }
    // Aslant, a pixel shows a strip further in front of its node, up to some 200 mm here, and dozens of nodes are behind their
    // own strips more than 50 mm: each is still taken, wherever the camera is moved a little.
    for (dx, dy, scale) in [(0.0, 0.0, 0.08), (-20.0, 12.0, 0.05), (16.0, -8.0, 0.1)] {
        let aslant =
            Camera { azimuth: -60.0, elevation: 15.0, scale, target: [3000.0 + dx, dy, 4500.0], width: 640, height: 800, lens: None };
        let own = behind(&s, &aslant);
        assert!(own.len() >= 20, "{} nodes behind their face's strips, aslant at {scale} px/mm", own.len());
        for &(i, j, _, owner, at) in &own {
            assert!(owner == mass && g.shows_face(i, j, &aslant, at), "node ({i}, {j}): {at:?} is its own face as drawn, aslant");
        }
    }
    // From high in the east, another face of the mass, or its top, stands metres in front of most of the face's nodes above
    // its foot; and at the foot, a pixel may show the face's own bottom strip aslant, which a pick puts on the plane of the
    // triangle at the pixel's middle, a few hundred mm in front of the node, or nothing in front of it, as the camera moves.
    let east =
        Camera { azimuth: -20.0, elevation: 60.0, scale: 0.05, target: [3000.0, 1500.0, 4500.0], width: 900, height: 900, lens: None };
    let mut others = 0;
    for (i, j, q, owner, at) in behind(&s, &east) {
        // A node where the face turns away from the camera isn't shown.
        if owner != mass || !g.node(i, j).is_some_and(|f| dot(f.z, east.toward(q)) > 0.0) {
            continue;
        }
        if j == 0 && (1..10).contains(&i) {
            assert!(g.shows_face(i, j, &east, at), "node ({i}, {j}): {at:?} is its own bottom strip, aslant");
        } else if j > 0 && in_front(&east, at, q) > 500.0 {
            others += 1;
            assert!(!g.shows_face(i, j, &east, at), "node ({i}, {j}): {at:?} is on another face of the mass, in front of it");
        }
    }
    assert!(others >= 20, "{others} nodes behind another face of the mass");
    // A block in front of the face's foot hides the nodes behind it.
    let block =
        id(&run(&mut s, "mass", json!({"boundary": [[2000, -3000], [4000, -3000], [4000, -2500], [2000, -2500]], "height": 3000}))["id"]);
    let blocked: Vec<_> = behind(&s, &south).into_iter().filter(|n| n.3 == block).collect();
    assert!(blocked.len() >= 5, "{} nodes behind the block", blocked.len());
    for (i, j, _, _, at) in blocked {
        assert!(!g.shows_face(i, j, &south, at), "node ({i}, {j}): the block at {at:?} stands in front of it");
    }
}

#[test]
fn a_node_seen_close_up_in_perspective_is_never_hidden_by_its_own_twisted_face_where_that_passes_behind_the_eye() {
    use crate::graphics::Look;
    use crate::view3d::{FILM, Scene};
    let mut s = Session::new();
    // A tower 30 m square and 120 m high, its top turned 30° clockwise about its middle: the 3D view draws its south face in
    // flat strips off the ruled surface its nodes are on.
    let mass = id(&run(
        &mut s,
        "mass",
        json!({"boundary": [[0, 0], [30000, 0], [30000, 30000], [0, 30000]], "top": [[-5490, 9510], [20490, -5490], [35490, 20490], [9510, 35490]], "height": 120000}),
    )["id"]);
    // Eleven rows up, as in the test before, so that the rows fall between the strips' edges.
    let made = run(&mut s, "divide_surface", json!({"mass": mass, "faces": [0], "u": {"number": 10}, "v": {"number": 11}}));
    let surface = id(&made["ids"][0]);
    let g = grid(&s, surface);
    run(&mut s, "visual_style", json!({"style": "hidden_line"}));
    // Through a 35 mm lens, the eye 8 m from the point it looks at: the face's east edge, and so a corner of each of its strips,
    // is behind the eye, and the 3D view draws and picks what of each strip is in front of it, which some nodes' pixels show a
    // few hundred mm in front of them.
    let scale = 1200.0 * 35.0 / FILM / 8000.0;
    let cam =
        Camera { azimuth: -30.0, elevation: 10.0, scale, target: [15000.0, 0.0, 20000.0], width: 1200, height: 1200, lens: Some(35.0) };
    for corner in [[30000.0, 0.0, 0.0], [20490.0, -5490.0, 120000.0]] {
        assert!(cam.project(corner).0.is_nan(), "{corner:?} is behind the eye");
    }
    let scene = Scene::new(&s.model);
    let shown = scene.render_in(&cam, &[], &Look::of_3d(&s.model));
    // Each node whose pixel shows something more than 50 mm (the window's slack) in front of it: its own face's strip, which
    // hides nothing of it.
    let mut own = 0;
    for (i, j, q) in g.points() {
        // A node where the face turns away from the camera isn't shown.
        if !g.node(i, j).is_some_and(|f| dot(f.z, cam.toward(q)) > 0.0) {
            continue;
        }
        let (x, y, _) = cam.project(q);
        let Some(hit) = scene.surface_in(&shown, &cam, (x, y)) else { continue };
        let at = hit.at;
        if in_front(&cam, at, q) > 50.0 {
            own += 1;
            let taken = hit.id == mass && shows_own_face(&s.model, surface, i, j, &cam, at);
            assert!(taken, "node ({i}, {j}): {at:?} is its own face as drawn");
        }
    }
    assert!(own >= 5, "{own} nodes behind their face's strips");
}

/// The divided surfaces of mass `mass`, by face.
fn surfaces_of(s: &Session, mass: Id) -> BTreeMap<usize, Id> {
    let g = s.model.guid(mass);
    s.model
        .elements
        .iter()
        .filter_map(|(id, e)| match e {
            Element::DividedSurface(d) if d.mass == g => Some((d.face, *id)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_mass_copied_mirrored_or_pasted_takes_its_divided_surfaces_and_a_face_is_divided_once() {
    let (mut s, mass) = tower();
    let south = divided(&mut s, mass, 0);
    let panel = on_nodes(&mut s, south, [(1, 1), (2, 1), (2, 2), (1, 2)]);
    // Alone, a surface is no copy: it is its mass's face's.
    let alone = s.execute("copy", &json!({"ids": [south], "by": [0, -10000]})).unwrap_err();
    assert!(alone.contains("copy the mass"), "{alone}");
    // A copy of the mass has the surface on its same face, with its grid.
    let made = run(&mut s, "copy", json!({"ids": [mass], "by": [10000, 0]}));
    let copy = made["ids"].as_array().into_iter().flatten().map(id).find(|c| matches!(s.model.elements.get(*c), Some(Element::Mass(_))));
    let copy = copy.unwrap_or_else(|| panic!("no copy of the mass: {made}"));
    let on_copy = surfaces_of(&s, copy);
    assert_eq!(on_copy.keys().copied().collect::<Vec<_>>(), vec![0], "{made}");
    near(grid(&s, on_copy[&0]).point(1, 1).unwrap(), [11000., 0., 1000.]);
    assert_eq!(surfaces_of(&s, mass).len(), 1, "the original keeps its own");
    assert_eq!(hosts(&s, panel).len(), 4);
    // Mirrored, the copy runs its outline the other way: the surface is on its south face still, by another number.
    let made = run(&mut s, "mirror", json!({"ids": [mass], "axis": [[20000, 0], [20000, 1000]], "copy": true}));
    let mirror = made["ids"].as_array().into_iter().flatten().map(id).find(|c| matches!(s.model.elements.get(*c), Some(Element::Mass(_))));
    let on_mirror = surfaces_of(&s, mirror.unwrap_or_else(|| panic!("no mirrored mass: {made}")));
    assert_eq!(on_mirror.len(), 1, "{made}");
    let g = grid(&s, on_mirror.values().copied().next().unwrap_or_default());
    assert_eq!(g.size(), (7, 10));
    for (i, j) in [(0, 0), (6, 0), (3, 9)] {
        let at = g.point(i, j).unwrap();
        assert!(at[1].abs() < 1e-6 && (34000. - 1e-6..=40000. + 1e-6).contains(&at[0]), "node ({i}, {j}) at {at:?}: not on the south face");
    }
    // A face divided already takes no second surface, however it would come.
    let east = divided(&mut s, mass, 1);
    let again = s.execute("modify", &json!({"id": east, "face": 0})).unwrap_err();
    assert!(again.contains("divided already"), "{again}");
    // Pasted, a mass brings its surfaces, and a panel pasted with it stands on the pasted nodes.
    run(&mut s, "copy_to_clipboard", json!({"ids": [mass, panel], "view": 100000}));
    let pasted = run(&mut s, "paste", json!({"view": 100000, "by": [0, 20000]}));
    let new: Vec<Id> = pasted["ids"].as_array().into_iter().flatten().map(id).collect();
    let new_mass = new.iter().copied().find(|c| matches!(s.model.elements.get(*c), Some(Element::Mass(_))));
    let new_mass = new_mass.unwrap_or_else(|| panic!("no mass pasted: {pasted}"));
    assert_eq!(surfaces_of(&s, new_mass).keys().copied().collect::<Vec<_>>(), vec![0, 1], "{pasted}");
    let new_panel = new.iter().copied().find(|c| matches!(s.model.elements.get(*c), Some(Element::Component(_))));
    let new_panel = new_panel.unwrap_or_else(|| panic!("no panel pasted: {pasted}"));
    assert_eq!(
        hosts(&s, new_panel).values().map(|h| h.surface()).collect::<BTreeSet<_>>(),
        BTreeSet::from([s.model.guid(surfaces_of(&s, new_mass)[&0])])
    );
    near(points(&s, new_panel)[2], [2000., 20000., 2000.]);
    // Pasted without its mass, a surface is left out.
    let lone = s
        .execute("copy_to_clipboard", &json!({"ids": [south], "view": 100000}))
        .and_then(|_| s.execute("paste", &json!({"view": 100000, "by": [0, 30000]})));
    match lone {
        Ok(v) => assert!(v["ids"] == json!([]) && v["left_out"].to_string().contains("mass"), "{v}"),
        Err(e) => assert!(e.contains("mass"), "{e}"),
    }
    // A panel pasted with its surface but not the mass: the surface is left out, so the panel lets go of the nodes where it is
    // pasted, never back onto the original's.
    run(&mut s, "copy_to_clipboard", json!({"ids": [south, panel], "view": 100000}));
    let pasted = run(&mut s, "paste", json!({"view": 100000, "by": [0, 40000]}));
    let lone_panel =
        pasted["ids"].as_array().into_iter().flatten().map(id).find(|c| matches!(s.model.elements.get(*c), Some(Element::Component(_))));
    let lone_panel = lone_panel.unwrap_or_else(|| panic!("no panel pasted: {pasted}"));
    assert!(hosts(&s, lone_panel).is_empty(), "{pasted}");
    near(points(&s, lone_panel)[2], [2000., 40000., 2000.]);
}

#[test]
fn a_face_or_a_span_out_of_any_mass_is_refused_and_breaks_nothing() {
    let (mut s, mass) = tower();
    let south = divided(&mut s, mass, 0);
    let panel = on_nodes(&mut s, south, [(1, 1), (2, 1), (2, 2), (1, 2)]);
    // A span past the mass's four faces, one too many or the most a count may be, lays out no grid, so nothing follows one.
    let Some(Element::DividedSurface(d)) = s.model.elements.get(south) else { panic!("{south} is no divided surface") };
    for span in [5, u32::MAX as usize] {
        assert!(Grid::of(&s.model, &DividedSurface { span, ..d.clone() }).is_none(), "span {span}");
    }
    for change in [
        json!({"face": u64::MAX}),
        json!({"span": u64::MAX}),
        json!({"face": u64::MAX, "span": u64::MAX}),
        json!({"face": 4}),
        json!({"span": 5}),
        json!({"span": u32::MAX}),
    ] {
        let mut p = change.clone();
        p["ids"] = json!([south]);
        assert!(s.execute("modify", &p).is_err(), "{change}");
    }
    near(points(&s, panel)[2], [2000., 0., 2000.]);
    assert_eq!(hosts(&s, panel).len(), 4);
}

#[test]
fn a_surface_given_a_face_or_a_span_out_of_range_is_named_for_it_not_the_one_beside_it() {
    let (mut s, mass) = tower();
    divided(&mut s, mass, 0);
    let east = divided(&mut s, mass, 1);
    // The east surface (the second made) given a face its mass hasn't, or a span past its four faces: the error is its own,
    // and says what to fix, not that the south face (the first) is divided already.
    for (change, says) in [(json!({"face": 4}), "no face 4"), (json!({"span": 5}), "across 5 faces")] {
        let mut p = change.clone();
        p["ids"] = json!([east]);
        let Err(e) = s.execute("modify", &p) else { panic!("{change} was taken") };
        assert!(e.contains(&format!("dividedsurface {east}")) && e.contains(says), "{change}: {e}");
        assert!(!e.contains("divided already"), "{change}: {e}");
    }
}

#[test]
fn points_on_nodes_stay_on_them_when_their_panels_own_level_moves_or_a_group_moves_the_mass() {
    let (mut s, mass) = tower();
    let south = divided(&mut s, mass, 0);
    let upper = id(&run(&mut s, "level", json!({"name": "Upper", "elevation": 3000}))["id"]);
    // The panel on a level of its own: its points stand where the nodes are, not where its level would carry them.
    let hosts_on: serde_json::Map<String, Value> = (1..=4)
        .zip([(1, 1), (2, 1), (2, 2), (1, 2)])
        .map(|(n, (u, v))| (n.to_string(), json!({"on": "node", "surface": south, "u": u, "v": v})))
        .collect();
    let placed =
        run(&mut s, "adaptive_place", json!({"family": "Panel", "placements": [{"adaptive": {"hosts": hosts_on}, "level": upper}]}));
    let panel = id(&placed["ids"][0]);
    near(points(&s, panel)[2], [2000., 0., 2000.]);
    run(&mut s, "modify", json!({"id": upper, "elevation": 5000}));
    near(points(&s, panel)[2], [2000., 0., 2000.]);
    assert_eq!(hosts(&s, panel).len(), 4);
    // The mass in a group moved to the upper level: the group places it again there, and the panel follows its nodes up.
    let group = id(&run(&mut s, "create_group", json!({"ids": [mass]}))["id"]);
    run(&mut s, "modify", json!({"id": group, "level": upper}));
    near(grid(&s, south).point(2, 2).unwrap(), [2000., 0., 7000.]);
    near(points(&s, panel)[2], [2000., 0., 7000.]);
}

#[test]
fn points_on_nodes_follow_their_masss_level_and_a_group_takes_no_surface() {
    let (mut s, mass) = tower();
    let south = divided(&mut s, mass, 0);
    let panel = on_nodes(&mut s, south, [(1, 1), (2, 1), (2, 2), (1, 2)]);
    let Some(Element::Mass(ms)) = s.model.elements.get(mass) else { panic!("no mass") };
    let level = s.model.elements.id(ms.level).unwrap_or_else(|| panic!("the mass's level"));
    run(&mut s, "modify", json!({"id": level, "elevation": 1000}));
    near(points(&s, panel)[2], [2000., 0., 3000.]);
    let refused = s.execute("create_group", &json!({"ids": [south]})).unwrap_err();
    assert!(refused.contains("mass's face"), "{refused}");
}

#[test]
fn a_box_in_3d_takes_a_divided_surface_by_its_grid_lines() {
    let (mut s, mass) = tower();
    let surface = divided(&mut s, mass, 0);
    let (scene, look) = (crate::view3d::Scene::new(&s.model), crate::graphics::Look::of_3d(&s.model));
    // From the south, square to the face.
    let cam = scene.fit(-90.0, 0.0, 800, 600);
    let takes = |a: P3, b: P3, by: f64, crossing: bool| {
        let ((ax, ay, _), (bx, by_, _)) = (cam.project(a), cam.project(b));
        let (lo, hi) = ((ax.min(bx) - by, ay.min(by_) - by), (ax.max(bx) + by, ay.max(by_) + by));
        scene.in_box(&cam, lo, hi, crossing, &look).contains(&surface)
    };
    assert!(takes([0., 0., 0.], [6000., 0., 9000.], 3.0, false), "a window holding every line");
    assert!(!takes([0., 0., 0.], [3000., 0., 9000.], 3.0, false), "one holding some of them");
    assert!(takes([4000., 0., 6500.], [4000., 0., 6500.], 3.0, true), "a crossing over a line");
    assert!(!takes([4500., 0., 6500.], [4500., 0., 6500.], 3.0, true), "one inside a cell");
}
