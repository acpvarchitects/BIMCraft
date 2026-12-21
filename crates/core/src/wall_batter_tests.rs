//! Shaped walls, option A (batter): a face leaning or curving up a wall's height, through the commands every front end drives,
//! measured on the shaped solid against what a hand works out.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::engine::Session;
use crate::geom::P2;
use crate::model::{Element, Wall};

mod fit_cloud;
mod smooth;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn fails(s: &mut Session, id: &str, p: Value) -> String {
    let before = s.model.clone();
    let e = s.execute(id, &p).expect_err(&format!("{id} {p} should fail"));
    assert_eq!(*s.model, *before, "a refused {id} changes nothing");
    e
}

fn wall_of(s: &Session, id: u64) -> &Wall {
    let Some(Element::Wall(w)) = s.model.elements.get(id) else { panic!("no wall {id}") };
    w
}

/// A session with a 300 mm wall type of no layers, `Thick`.
fn session() -> Session {
    let mut s = Session::new();
    run(&mut s, "type", json!({"category": "wall", "name": "Thick", "thickness": 300}));
    s
}

/// A straight wall of `Thick`, 3000 mm tall, its location line its centre, from `a` to `b`.
fn wall(s: &mut Session, a: [f64; 2], b: [f64; 2]) -> u64 {
    run(s, "wall", json!({"points": [a, b], "type": "Thick", "height": 3000, "location": "centre"}))["ids"][0].as_u64().unwrap()
}

fn details(s: &mut Session, id: u64) -> Value {
    let all = run(s, "elements", json!({"category": "walls"}));
    all["elements"].as_array().unwrap().iter().find(|e| e["id"] == id).unwrap().clone()
}

fn volume(s: &Session, id: u64, openings: bool) -> f64 {
    crate::walls::volume(&s.model, id, openings)
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn wall_face_subelements_keep_ids_through_edit_file_roundtrip_and_undo() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(&mut s, "add_wall_face_point", json!({"id": id, "face": "exterior", "at": [1200, 1400], "z": 80}));
    run(&mut s, "add_wall_face_split_line", json!({"id": id, "face": "exterior", "a": [1200, 1400], "b": [4000, 1400]}));
    let before = run(&mut s, "edit_wall_face_shape", json!({"id": id, "face": "exterior"}));
    assert_eq!(before["corners"].as_array().unwrap().len(), 4);
    assert_eq!(before["points"].as_array().unwrap().len(), 2);
    assert_eq!(before["points"][1]["z"].as_f64(), Some(0.0));
    let line_id = before["lines"][0]["id"].as_u64().unwrap();
    let point_id = before["points"][0]["id"].as_u64().unwrap();
    assert!(point_id > id && line_id > id && point_id != line_id, "{before}");
    let mut points = before["points"].clone();
    points[0]["z"] = json!(40);
    run(&mut s, "edit_wall_face_shape", json!({"id": id, "face": "exterior", "points": points, "lines": before["lines"]}));
    let after = run(&mut s, "edit_wall_face_shape", json!({"id": id, "face": "exterior"}));
    assert_eq!(after["points"][0]["id"], point_id);
    assert_eq!(after["points"][0]["z"].as_f64(), Some(40.0));
    assert_eq!(after["lines"][0]["id"], line_id);
    let (back, skipped) = crate::model::Model::read(&s.model.to_json().unwrap()).unwrap();
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(back.wall(id).unwrap().shape, wall_of(&s, id).shape);
    run(&mut s, "reset_wall_shape", json!({"id": id, "face": "exterior"}));
    assert!(wall_of(&s, id).shape.is_empty());
    run(&mut s, "undo", json!({}));
    assert_eq!(run(&mut s, "edit_wall_face_shape", json!({"id": id, "face": "exterior"})), after);
}

#[test]
fn wall_face_subelements_refuse_crossings_outside_points_and_incompatible_wall_shapes() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    fails(&mut s, "add_wall_face_point", json!({"id": id, "face": "exterior", "at": [4200, 1500], "z": 40}));
    fails(&mut s, "add_wall_face_point", json!({"id": id, "face": "exterior", "at": [2000, 1500], "z": -350}));
    run(&mut s, "add_wall_face_split_line", json!({"id": id, "face": "exterior", "a": [0, 0], "b": [4000, 3000]}));
    fails(&mut s, "add_wall_face_split_line", json!({"id": id, "face": "exterior", "a": [4000, 0], "b": [0, 3000]}));
    fails(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -30}));
    fails(&mut s, "modify", json!({"id": id, "slant": 10}));
    run(&mut s, "reset_wall_shape", json!({"id": id}));
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -30}));
    fails(&mut s, "add_wall_face_point", json!({"id": id, "face": "exterior", "at": [2000, 1500]}));
    run(&mut s, "add_wall_face_point", json!({"id": id, "face": "interior", "at": [2000, 1500], "z": 30}));
}

#[test]
fn a_wall_face_uses_the_variable_layer_marked_in_its_type() {
    let mut s = Session::new();
    let layers = json!([
        {"function": "finish", "thickness": 80, "variable": true},
        {"function": "structure", "thickness": 200},
        {"function": "finish", "thickness": 20},
    ]);
    run(&mut s, "type", json!({"category": "wall", "name": "Layered", "layers": layers}));
    let id = run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "type": "Layered", "height": 3000}))["ids"][0].as_u64().unwrap();
    assert_eq!(run(&mut s, "edit_wall_face_shape", json!({"id": id, "face": "exterior"}))["variable_layer"], 0);
    run(&mut s, "add_wall_face_point", json!({"id": id, "face": "exterior", "at": [2000, 1500], "z": -75}));
    fails(&mut s, "add_wall_face_point", json!({"id": id, "face": "exterior", "at": [2000, 1500], "z": -85}));
    let before = run(&mut s, "edit_wall_face_shape", json!({"id": id, "face": "exterior"}));
    let mut layers = layers;
    layers[1]["variable"] = json!(true);
    fails(&mut s, "type", json!({"category": "wall", "name": "Layered", "layers": layers}));
    layers[1]["variable"] = json!(false);
    layers[0]["thickness"] = json!(60);
    run(&mut s, "type", json!({"category": "wall", "name": "Thin Variable Layer", "layers": layers}));
    fails(&mut s, "modify", json!({"id": id, "type": "Thin Variable Layer"}));
    layers[0]["variable"] = json!(false);
    layers[1]["variable"] = json!(true);
    run(&mut s, "type", json!({"category": "wall", "name": "Variable Core", "layers": layers}));
    run(&mut s, "modify", json!({"id": id, "type": "Variable Core"}));
    let retyped = run(&mut s, "edit_wall_face_shape", json!({"id": id, "face": "exterior"}));
    assert_eq!(retyped["variable_layer"], 1);
    assert_eq!(retyped["points"], before["points"]);
}

#[test]
fn a_wall_face_shape_follows_flip_mirror_and_copy() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(&mut s, "add_wall_face_point", json!({"id": id, "face": "exterior", "at": [1200, 1400], "z": 80}));
    run(&mut s, "add_wall_face_split_line", json!({"id": id, "face": "exterior", "a": [0, 0], "b": [1200, 1400]}));
    run(&mut s, "flip", json!({"ids": [id]}));
    let flipped = run(&mut s, "edit_wall_face_shape", json!({"id": id, "face": "interior"}));
    assert_eq!(flipped["points"][0]["at"], json!([2800.0, 1400.0]));
    assert_eq!(flipped["lines"][0]["a"], json!([4000.0, 0.0]));
    run(&mut s, "mirror", json!({"ids": [id], "axis": [[0, 0], [0, 1000]], "copy": false}));
    let mirrored = run(&mut s, "edit_wall_face_shape", json!({"id": id, "face": "interior"}));
    assert_eq!(mirrored["points"][0]["at"], json!([1200.0, 1400.0]));
    assert_eq!(mirrored["points"][0]["id"], flipped["points"][0]["id"]);
    let copy = run(&mut s, "copy", json!({"ids": [id], "by": [0, 5000]}))["ids"][0].as_u64().unwrap();
    let copied = run(&mut s, "edit_wall_face_shape", json!({"id": copy, "face": "interior"}));
    assert_eq!(copied["points"][0]["at"], mirrored["points"][0]["at"]);
    assert_ne!(copied["points"][0]["id"], mirrored["points"][0]["id"]);
    assert_ne!(copied["lines"][0]["id"], mirrored["lines"][0]["id"]);
    assert_eq!(run(&mut s, "edit_wall_face_shape", json!({"id": id, "face": "interior"})), mirrored);
    assert!(fails(&mut s, "split", json!({"id": id, "at": [-2000, 0]})).contains("reset_wall_shape"));
}

/// Every edge of `tris` is used once each way: the solid is closed, with no gap.
fn closed(tris: &[[[f64; 3]; 3]]) -> bool {
    let key = |p: [f64; 3]| p.map(|x| (x * 1e3).round() as i64);
    let mut edges: BTreeMap<([i64; 3], [i64; 3]), i64> = BTreeMap::new();
    for t in tris {
        for i in 0..3 {
            let (a, b) = (key(t[i]), key(t[(i + 1) % 3]));
            if a == b {
                continue;
            }
            *edges.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
        }
    }
    edges.values().all(|n| *n == 0)
}

/// Wall `id`'s shaped solid, its pieces' triangles.
fn meshes(s: &Session, id: u64, openings: bool) -> Vec<Vec<[[f64; 3]; 3]>> {
    let prisms = crate::walls::prisms(&s.model, id, openings);
    crate::walls::shaped_meshes(&s.model, id, &prisms, None).expect("shaped")
}

#[test]
fn a_wall_face_point_makes_a_closed_solid_with_the_expected_volume_and_plan_crease() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(&mut s, "add_wall_face_point", json!({"id": id, "face": "exterior", "at": [2000, 1500], "z": 100}));
    let meshes = meshes(&s, id, false);
    assert!(!meshes.is_empty() && meshes.iter().all(|m| closed(m)));
    assert!(meshes.iter().flatten().flatten().any(|p| p.iter().zip([2000.0, 250.0, 1500.0]).all(|(a, b)| near(*a, b, 1e-6))));
    // The deformation adds a pyramid with base area 4000 × 3000 and depth 100.
    assert!(near(volume(&s, id, false), 4.0e9, 1.0));
    let w = wall_of(&s, id);
    let (min, max, mean) = crate::walls::shape::thickness_range(&s.model, w);
    assert!(near(min, 300.0, 1e-6) && near(max, 400.0, 1e-6) && near(mean, 1000.0 / 3.0, 1e-6));
    let outline = crate::walls::outline(&s.model, id);
    let cut = crate::walls::at_height(&s.model, id, outline, 1500.0, None);
    assert!(cut.iter().any(|p| p.dist(P2(2000.0, 250.0)) < 1e-6));
    assert!(crate::geom::contains(&cut, P2(2000.0, 240.0)));
    assert!(!crate::geom::contains(&cut, P2(500.0, 240.0)));
}

#[test]
fn a_wall_face_shape_changes_the_width_removed_by_a_door() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let door = run(&mut s, "door", json!({"wall": id, "offset": 2000}))["id"].as_u64().unwrap();
    let all = run(&mut s, "elements", json!({"category": "doors"}));
    let opening = all["elements"].as_array().unwrap().iter().find(|e| e["id"] == door).unwrap();
    let (width, height) = (opening["width"].as_f64().unwrap(), opening["height"].as_f64().unwrap());
    run(
        &mut s,
        "edit_wall_face_shape",
        json!({
            "id": id, "face": "exterior",
            "points": [{"at": [2000, 0], "z": 100}, {"at": [2000, 3000], "z": 100}],
            "lines": [{"a": [2000, 0], "b": [2000, 3000]}]
        }),
    );
    assert!(meshes(&s, id, true).iter().all(|m| closed(m)));
    let expected_gross = 4000.0 * 3000.0 * 350.0;
    let removed = width * height * (400.0 - 0.0125 * width);
    assert!(near(volume(&s, id, false), expected_gross, 1.0));
    assert!(near(volume(&s, id, true), expected_gross - removed, 1.0));
}

#[test]
fn a_wall_face_with_a_steep_facet_keeps_its_side_for_hosting_and_paint() {
    use crate::hosting::FaceRole;
    use crate::view3d::{Camera, Scene};

    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(&mut s, "add_wall_face_point", json!({"id": id, "face": "exterior", "at": [400, 100], "z": 1000}));
    let at = s.model.face_at(s.model.guid(id), FaceRole::Exterior, [400.0, 50.0]).unwrap();
    assert!(at.normal[1] > 0.0 && at.normal[1] < 0.5, "{at:?}");
    assert_eq!(s.model.face_role(id, at.point, at.normal), Some(FaceRole::Exterior));
    let interior = s.model.face_at(s.model.guid(id), FaceRole::Interior, [400.0, 50.0]).unwrap();
    assert_eq!(s.model.face_role(id, interior.point, interior.normal), Some(FaceRole::Interior));
    let reveal = [interior.point[0], interior.point[1] + 30.0, interior.point[2]];
    assert_eq!(s.model.face_role(id, reveal, interior.normal), None);
    let [x, y, z] = at.point;
    let camera = Camera::at([x, y + 800.0, z - 800.0], at.point, 50.0, 200, 200);
    let image = Scene::new(&s.model).render(&camera, &[]);
    let (x, y, _) = camera.project(at.point);
    assert_eq!(image.pick(x, y), Some(id));
    assert_eq!(image.face(x, y), Some("exterior"));
}

#[test]
fn a_battered_wall_measures_its_volume_and_thickness_as_by_hand() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    assert!(near(volume(&s, id, true), 4000.0 * 300.0 * 3000.0, 1.0));
    // Its exterior face 100 mm in at its top: a wedge of 4000 × 100 × 3000 / 2 comes off.
    let reply = run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -100}));
    assert_eq!([&reply["thickness_min"], &reply["thickness_max"], &reply["thickness_avg"]], [200.0, 300.0, 250.0]);
    assert!(near(volume(&s, id, true), 3.0e9, 1e3), "{}", volume(&s, id, true));
    let d = details(&mut s, id);
    assert_eq!((d["volume_m3"].as_f64(), d["thickness_min"].as_f64(), d["thickness_avg"].as_f64()), (Some(3.0), Some(200.0), Some(250.0)));
    assert!(meshes(&s, id, true).iter().all(|m| closed(m)));
    // By an angle: the same face.
    let angle = (100.0f64 / 3000.0).atan().to_degrees();
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "angle": -angle}));
    assert!(near(volume(&s, id, true), 3.0e9, 1e3));
    // A scarp: 100 mm in over the first metre, plumb above: 4000 × (1000 × 250 + 2000 × 200).
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "profile": [[1000, -100]]}));
    assert!(near(volume(&s, id, true), 2.6e9, 1e3), "{}", volume(&s, id, true));
    let d = details(&mut s, id);
    assert_eq!((d["thickness_min"].as_f64(), d["thickness_max"].as_f64()), (Some(200.0), Some(300.0)));
    // Both faces: a buttress tapering 50 mm a side, and a wall leaning out of plumb, its faces parallel.
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -50}));
    run(&mut s, "batter", json!({"id": id, "face": "interior", "top": -50}));
    assert!(near(volume(&s, id, true), 4000.0 * 250.0 * 3000.0, 1e3));
    run(&mut s, "batter", json!({"id": id, "face": "interior", "top": 50}));
    let d = details(&mut s, id);
    assert_eq!((d["thickness_min"].as_f64(), d["thickness_max"].as_f64(), d["volume_m3"].as_f64()), (Some(300.0), Some(300.0), Some(3.6)));
    // Taken off, it is as it was; undone, shaped again.
    run(&mut s, "reset_wall_shape", json!({"id": id}));
    assert!(wall_of(&s, id).shape.is_empty());
    assert!(near(volume(&s, id, true), 3.6e9, 1.0));
    run(&mut s, "undo", json!({}));
    assert!(wall_of(&s, id).shape.exterior.is_some());
}

#[test]
fn only_the_core_takes_up_the_batter_its_finishes_keeping_their_thickness() {
    let mut s = Session::new();
    run(
        &mut s,
        "type",
        json!({"category": "wall", "name": "Rendered", "layers": [
            {"function": "finish", "thickness": 20}, {"function": "structure", "thickness": 260}, {"function": "finish", "thickness": 20}]}),
    );
    let id = run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "type": "Rendered", "height": 3000, "location": "centre"}))["ids"]
        [0]
    .as_u64()
    .unwrap();
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -100}));
    let w = wall_of(&s, id).clone();
    let shaper = crate::walls::shape::Shaper::of(&s.model, &w).unwrap();
    // At its top: the render 20 mm, the core 160 mm, the plaster 20 mm.
    let b = crate::walls::boundaries(&s.model, &w);
    let top: Vec<f64> = b.iter().map(|off| shaper.offset(*off, 3000.0)).collect();
    assert_eq!(top, vec![50.0, 30.0, -130.0, -150.0]);
    // A core thinner than nothing is refused, saying where.
    let e = fails(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -300}));
    assert!(e.contains("layer 2 (260 mm)") && e.contains("-40.0 mm thick 3000 mm over its base"), "{e}");
}

#[test]
fn a_plan_cuts_a_battered_wall_where_its_cut_plane_is() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    // Its exterior (north) face 300 mm in at its top: at 1000 mm up 100 mm in, at 2000 mm up 200 mm.
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -300}));
    let view = crate::render::View { angle: 0.0, scale: 0.2, cx: 2000.0, cy: 0.0, width: 1200, height: 400 };
    let inside = |s: &Session, y: f64| crate::render::draw(&s.model, 100000, view).pick(view.px(P2(2000.0, y)), 0.0) == Some(id);
    run(&mut s, "modify", json!({"id": 100000, "view_range": {"cut": 1000}}));
    assert!(inside(&s, 30.0) && !inside(&s, 70.0) && inside(&s, -140.0), "cut at 1000: 250 thick, its north face at y 50");
    run(&mut s, "modify", json!({"id": 100000, "view_range": {"cut": 2000}}));
    let at = [30.0, -30.0, -70.0, -140.0].map(|y| inside(&s, y));
    assert_eq!(at, [false, false, true, true], "cut at 2000: 150 thick, its north face at y -50");
    // The outline at those heights, as the plan fills it.
    let outline = |z: f64| {
        let ring = crate::walls::outline(&s.model, id);
        crate::walls::at_height(&s.model, id, ring, z, None)
    };
    let north = |ring: Vec<P2>| ring.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    assert!(near(north(outline(1000.0)), 50.0, 1e-6) && near(north(outline(2000.0)), -50.0, 1e-6));
}

#[test]
fn an_opening_cuts_through_a_battered_wall_at_its_faces() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let win = run(&mut s, "window", json!({"wall": id, "offset": 2000, "sill": 900}))["id"].as_u64().unwrap();
    let all = run(&mut s, "elements", json!({"category": "windows"}));
    let wd = all["elements"].as_array().unwrap().iter().find(|e| e["id"] == win).unwrap().clone();
    let (w, h) = (wd["width"].as_f64().unwrap(), wd["height"].as_f64().unwrap());
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -150}));
    // The hole takes the thickness there is between its sill and its head: 300 − 0.05 h mm at h up.
    let (z0, z1) = (900.0, 900.0 + h);
    let hole = w * (300.0 * (z1 - z0) - 0.025 * (z1 * z1 - z0 * z0));
    let gross = 4000.0 * (300.0 * 3000.0 - 0.025 * 3000.0 * 3000.0);
    assert!(near(volume(&s, id, false), gross, 1e3));
    assert!(near(volume(&s, id, true), gross - hole, 1e3), "{} vs {}", volume(&s, id, true), gross - hole);
    assert!(meshes(&s, id, true).iter().all(|m| closed(m)));
    // In 3D it is meshes, closed, that a section cuts; a plan through the window clears it.
    let solids = crate::view3d::solids(&s.model);
    assert!(solids.iter().filter(|x| x.owner() == id).all(|x| matches!(x, crate::view3d::Solid::Mesh { cut: true, .. })));
}

#[test]
fn a_battered_wall_joins_a_straight_one_with_no_gap_or_overlap() {
    let mut s = session();
    // An L, both faces out to the north-west: the west wall battered on its exterior, 150 mm in at its top.
    let a = wall(&mut s, [0.0, 0.0], [0.0, 4000.0]);
    let b = wall(&mut s, [0.0, 4000.0], [4000.0, 4000.0]);
    let (va, vb) = (volume(&s, a, true), volume(&s, b, true));
    assert!(near(va, 1.2e6 * 3000.0, 1.0) && near(vb, 1.2e6 * 3000.0, 1.0), "mitred, each 300 × 4000 in plan");
    run(&mut s, "batter", json!({"id": a, "face": "exterior", "top": -150}));
    // The strip off its exterior face runs up to the mitre: ∫ (4150 d − d²/2) dh with d = h / 20, over 3000 mm.
    let off = 4150.0 * 0.05 * 3000.0f64.powi(2) / 2.0 - 0.00125 * 3000.0f64.powi(3) / 3.0;
    assert!(near(volume(&s, a, true), 1.2e6 * 3000.0 - off, 1e3), "{}", volume(&s, a, true));
    assert!(near(volume(&s, b, true), vb, 1e-3), "the straight wall is as it was");
    assert!(meshes(&s, a, true).iter().all(|m| closed(m)));
    // Its corner slides along the mitre: at its top, on the line x + y = 4000 it shares with the other.
    let top = crate::walls::at_height(&s.model, a, crate::walls::outline(&s.model, a), 3000.0, None);
    assert!(top.iter().any(|p| near(p.0, 0.0, 1e-6) && near(p.1, 4000.0, 1e-6)) && top.iter().all(|p| p.0 >= -1e-6), "{top:?}");
}

#[test]
fn a_room_bounded_by_faces_ends_at_the_battered_face() {
    let mut s = session();
    // A box 6 × 4 m drawn clockwise, its exteriors out, its west wall's interior battered 200 mm out at its top.
    let ids = run(
        &mut s,
        "wall",
        json!({"points": [[0, 0], [0, 4000], [6000, 4000], [6000, 0], [0, 0]], "type": "Thick", "height": 3000, "location": "centre"}),
    )["ids"]
        .clone();
    let west = ids[0].as_u64().unwrap();
    run(&mut s, "room_area", json!({"at": "finish"}));
    let room = run(&mut s, "room", json!({"point": [3000, 2000]}))["id"].as_u64().unwrap();
    let area = |s: &mut Session| {
        let all = run(s, "elements", json!({"category": "rooms"}));
        all["elements"].as_array().unwrap().iter().find(|e| e["id"] == room).unwrap()["area_m2"].as_f64().unwrap()
    };
    let before = area(&mut s);
    assert!(near(before, 5.7 * 3.7, 0.006), "{before}");
    run(&mut s, "batter", json!({"id": west, "face": "interior", "top": 200}));
    // At the level's computation height (1200 mm), the face stands 80 mm into the room, ending at each corner on the other
    // wall's face: the room is 80 mm narrower, with no notch at its corners.
    let z = s.model.levels()[0].1.computation_height;
    let after = area(&mut s);
    // Measured at the wall's centre line, it keeps the line.
    run(&mut s, "room_area", json!({"at": "centre"}));
    assert!(near(area(&mut s), 24.0, 0.006));
    let d = 0.2 * z / 3000.0;
    assert!(near(after, (5.7 - d) * 3.7, 0.006), "{after}");
}

#[test]
fn a_shape_that_crosses_the_faces_or_is_out_of_range_is_refused() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let e = fails(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -200, "angle": 3}));
    assert!(e.contains("one of `angle`, `top` or `profile`"), "{e}");
    fails(&mut s, "batter", json!({"id": id, "face": "exterior"}));
    fails(&mut s, "batter", json!({"id": id, "face": "sideways", "top": 10}));
    fails(&mut s, "batter", json!({"id": id, "top": 10}));
    fails(&mut s, "batter", json!({"id": id, "face": "exterior", "angle": 85}));
    fails(&mut s, "batter", json!({"id": id, "face": "exterior", "angle": f64::NAN}));
    fails(&mut s, "batter", json!({"id": id, "face": "exterior", "profile": [[1000, 10], [500, 20]]}));
    fails(&mut s, "batter", json!({"id": id, "face": "exterior", "profile": [[0, 10]]}));
    fails(&mut s, "batter", json!({"id": id, "face": "exterior", "top": 10, "bulge": 2}));
    // The faces would cross: 150 in at the top on both sides of a 300 wall is a knife edge, more is past it.
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -150}));
    run(&mut s, "batter", json!({"id": id, "face": "interior", "top": -150}));
    let e = fails(&mut s, "batter", json!({"id": id, "face": "interior", "top": -151}));
    assert!(e.contains("lessen the batter or thicken the wall"), "{e}");
    // A profile crossing them half way up, though plumb at the top, is refused too.
    let e = fails(&mut s, "batter", json!({"id": id, "face": "interior", "profile": [[1500, -400], [2500, 0]]}));
    assert!(e.contains("1500 mm over its base"), "{e}");
    // Raising the wall carries an angle's batter higher: past the knife edge, refused.
    run(&mut s, "batter", json!({"id": id, "face": "interior", "angle": -(150.0f64 / 3000.0).atan().to_degrees()}));
    fails(&mut s, "modify", json!({"id": id, "height": 3100}));
    // Not a wall.
    let level = 100000;
    fails(&mut s, "batter", json!({"id": level, "face": "exterior", "top": 10}));
}

#[test]
fn a_shaped_wall_round_trips_through_its_file_and_an_unshaped_one_is_written_as_before() {
    let mut s = Session::new();
    s.script(crate::sample::SAMPLE).unwrap();
    let before = s.model.to_json().unwrap();
    let ifc_before: String = crate::ifc::export(&s.model);
    assert!(!before.contains("\"batter\""));
    let id = s.model.elements.iter().find(|(_, e)| matches!(e, Element::Wall(_))).map(|(id, _)| *id).unwrap();
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "profile": [[600, -40], [1200, -60]]}));
    let text = s.model.to_json().unwrap();
    assert!(text.contains("\"shape\":{\"exterior\":{\"batter\":{\"profile\":[[600.0,-40.0],[1200.0,-60.0]]}}}"), "the shape as saved");
    let (back, left_out) = crate::model::Model::read(&text).unwrap();
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!(back.elements.get(id), s.model.elements.get(id));
    assert_eq!(back.to_json().unwrap(), text);
    // Taken off again, the file and its IFC are byte for byte what they were.
    run(&mut s, "reset_wall_shape", json!({"id": id, "face": "exterior"}));
    assert_eq!(s.model.to_json().unwrap(), before);
    // (but for the time it was written, in its header)
    let timeless = |f: String| f.lines().filter(|l| !l.starts_with("FILE_NAME(")).collect::<Vec<_>>().join("\n");
    assert_eq!(timeless(crate::ifc::export(&s.model)), timeless(ifc_before));
    // Unshaped, no wall's solid is bent.
    let walls: Vec<u64> = s.model.elements.iter().filter(|(_, e)| matches!(e, Element::Wall(_))).map(|(id, _)| *id).collect();
    assert!(walls.iter().all(|w| crate::walls::shaped_meshes(&s.model, *w, &[], None).is_none()));
}

#[test]
fn a_shaped_wall_goes_to_ifc_as_a_wall_with_a_triangulated_body() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(&mut s, "window", json!({"wall": id, "offset": 2000, "sill": 900}));
    let plain = crate::ifc::export(&s.model);
    let n = |f: &str, e: &str| f.matches(&format!("={e}(")).count();
    assert_eq!((n(&plain, "IFCWALL"), n(&plain, "IFCTRIANGULATEDFACESET")), (1, 0));
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -100}));
    let f = crate::ifc::export(&s.model);
    // The wall's body, and the window's panel bent along its core.
    assert_eq!((n(&f, "IFCWALL"), n(&f, "IFCTRIANGULATEDFACESET"), n(&f, "IFCOPENINGELEMENT")), (1, 2, 1));
    assert!(f.contains("'Body','Tessellation'"));
    // Its quantities are the shaped solid's: 3.0 m³ gross.
    assert!(
        f.contains("IFCQUANTITYVOLUME('GrossVolume',$,$,3.,$)"),
        "{}",
        f.lines().filter(|l| l.contains("Volume")).collect::<Vec<_>>().join("\n")
    );
    // IFC2x3 has no face sets: a faceted B-rep.
    let old = crate::ifc::export_as(&s.model, crate::ifc::Origin::Internal, crate::ifc::Schema::Ifc2x3);
    assert_eq!((n(&old, "IFCWALL"), n(&old, "IFCTRIANGULATEDFACESET")), (1, 0));
    assert!(n(&old, "IFCFACETEDBREP") >= 1);
}

#[test]
fn a_section_across_a_battered_wall_shows_its_true_profile() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -100}));
    let sec = run(&mut s, "section", json!({"start": [2000, -1000], "end": [2000, 1000]}))["id"].as_u64().unwrap();
    let view = crate::render::section_fit(&s.model, sec, 1000, 800);
    let d = crate::render::section(&s.model, sec, view);
    // The cut's corners, along the line and up: 300 wide at its base, 200 at its top, its exterior side leaning.
    let pts: Vec<P2> = d
        .prims
        .iter()
        .zip(&d.owners)
        .filter_map(|(p, o)| match p {
            crate::render::Prim::Fill { rings, .. } if *o == Some(id) => {
                Some(rings.iter().flatten().map(|q| view.mm(*q)).collect::<Vec<_>>())
            }
            _ => None,
        })
        .flatten()
        .collect();
    let width = |z: f64| {
        let at: Vec<f64> = pts.iter().filter(|p| (p.1 - z).abs() < 5.0).map(|p| p.0).collect();
        at.iter().copied().fold(f64::NEG_INFINITY, f64::max) - at.iter().copied().fold(f64::INFINITY, f64::min)
    };
    assert!(near(width(0.0), 300.0, 5.0) && near(width(3000.0), 200.0, 5.0), "{} {} {pts:?}", width(0.0), width(3000.0));
}

#[test]
fn a_battered_wall_exported_to_ifc_and_imported_comes_back_battered() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "profile": [[1000, -60], [2000, -80]]}));
    run(&mut s, "batter", json!({"id": id, "face": "interior", "top": 30}));
    let file = crate::ifc::export(&s.model);
    let i = crate::import::ifc(file.as_bytes(), "x").unwrap();
    assert_eq!(i.skipped, Vec::<String>::new());
    let (back, w) = i
        .model
        .elements
        .iter()
        .find_map(|(id, e)| match e {
            Element::Wall(w) => Some((*id, w.clone())),
            _ => None,
        })
        .expect("a wall");
    assert_eq!(i.model.thickness(&w), 300.0, "as thick as at its base");
    let profile = |f: &Option<crate::walls::shape::FaceShape>| match f {
        Some(crate::walls::shape::FaceShape::Batter(b)) => b.profile.clone(),
        _ => Vec::new(),
    };
    assert_eq!(profile(&w.shape.exterior), vec![[1000.0, -60.0], [2000.0, -80.0]]);
    assert!(matches!(&w.shape.interior, Some(crate::walls::shape::FaceShape::Batter(b)) if b.top == Some(30.0)));
    assert!(near(crate::walls::volume(&i.model, back, false), volume(&s, id, false), 1e3));
    // A plumb wall comes back plumb.
    let mut plain = session();
    wall(&mut plain, [0.0, 0.0], [4000.0, 0.0]);
    let i = crate::import::ifc(crate::ifc::export(&plain.model).as_bytes(), "x").unwrap();
    assert!(i.model.elements.values().all(|e| !matches!(e, Element::Wall(w) if !w.shape.is_empty())));
}

/// The highest and lowest `y` of wall `id`'s outline where a plan cutting at `z` has it.
fn y_range(s: &Session, id: u64, z: f64) -> (f64, f64) {
    let ring = crate::walls::at_height(&s.model, id, crate::walls::outline(&s.model, id), z, None);
    (ring.iter().map(|p| p.1).fold(f64::INFINITY, f64::min), ring.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max))
}

#[test]
fn walls_ending_on_a_battered_face_follow_it_in_a_t_and_an_x_with_no_gap_or_overlap() {
    for sign in [-1.0, 1.0] {
        let mut s = session();
        // A wall along x, and two ending on its middle from the north (on its exterior) and from the south (its interior).
        let host = wall(&mut s, [0.0, 0.0], [6000.0, 0.0]);
        let north = wall(&mut s, [3000.0, 0.0], [3000.0, 4000.0]);
        let south = wall(&mut s, [3000.0, 0.0], [3000.0, -4000.0]);
        let plain = [north, south].map(|id| volume(&s, id, true));
        assert!(plain.iter().all(|v| near(*v, 300.0 * 3850.0 * 3000.0, 1.0)), "{plain:?}");
        // Both faces 150 mm out (or in) at the top: d = h / 20.
        run(&mut s, "batter", json!({"id": host, "face": "exterior", "top": 150.0 * sign}));
        run(&mut s, "batter", json!({"id": host, "face": "interior", "top": 150.0 * sign}));
        assert!(near(volume(&s, host, true), 6000.0 * (300.0 * 3000.0 + sign * 0.05 * 3000.0 * 3000.0), 1e3));
        // Each wall ending on it as much shorter (or longer) as the face stands out at each height: 300 × ∫ d dh.
        let change = 300.0 * 0.05 * 3000.0 * 3000.0 / 2.0;
        for id in [north, south] {
            assert!(near(volume(&s, id, true), 300.0 * 3850.0 * 3000.0 - sign * change, 1e3), "{sign}: {}", volume(&s, id, true));
            assert!(meshes(&s, id, true).iter().all(|m| closed(m)), "{sign}: closed");
        }
        assert!(meshes(&s, host, true).iter().all(|m| closed(m)));
        // In plan, at two heights, each ends exactly on the face: no gap, no overlap.
        for z in [1000.0, 2000.0] {
            let d = sign * 0.05 * z;
            let (lo, hi) = y_range(&s, host, z);
            assert!(near(hi, 150.0 + d, 1e-6) && near(lo, -150.0 - d, 1e-6), "{sign} {z}: {lo} {hi}");
            assert!(near(y_range(&s, north, z).0, hi, 1e-6), "{sign} {z}: north {:?}", y_range(&s, north, z));
            assert!(near(y_range(&s, south, z).1, lo, 1e-6), "{sign} {z}: south {:?}", y_range(&s, south, z));
        }
    }
}

#[test]
fn an_oblique_t_ends_on_the_smooth_host_between_cap_vertices() {
    use crate::walls::shape::{Face, face_offsets};

    let mut s = session();
    let host = wall(&mut s, [0.0, 0.0], [6000.0, 0.0]);
    let branch = wall(&mut s, [3000.0, 0.0], [5500.0, 3500.0]);
    run(
        &mut s,
        "edit_wall_face_shape",
        json!({"id": host, "face": "exterior", "smooth": true, "points": [
            {"at": [3150, 1500], "z": 200.0}, {"at": [4100, 900], "z": 70.0}
        ]}),
    );
    let meshes = meshes(&s, branch, false);
    assert!(meshes.iter().all(|m| closed(m)));
    let offset = face_offsets(&s.model, wall_of(&s, host), Face::Exterior);
    let gap = |[x, y, z]: [f64; 3]| (y - (150.0 + offset(P2(x, z)))).abs();
    let mut cap_faces = 0;
    let mut widest_gap: f64 = 0.0;
    for tri in meshes.iter().flatten().filter(|tri| tri.iter().all(|&p| gap(p) < 1e-6)) {
        cap_faces += 1;
        let centre = std::array::from_fn(|i| (tri[0][i] + tri[1][i] + tri[2][i]) / 3.0);
        widest_gap = widest_gap.max(gap(centre));
        for i in 0..3 {
            let midpoint = std::array::from_fn(|j| (tri[i][j] + tri[(i + 1) % 3][j]) / 2.0);
            widest_gap = widest_gap.max(gap(midpoint));
        }
    }
    assert!(cap_faces > 5, "found {cap_faces} cap triangles");
    assert!(widest_gap < 1e-6, "the branch cap strays {widest_gap} mm from its host");
}

#[test]
fn a_face_leaning_past_a_corner_ends_on_the_neighbours_face() {
    // An L, both faces out to the north-west, as in the mitre test: the west wall's exterior 150 mm out at its top.
    let mut s = session();
    let a = wall(&mut s, [0.0, 0.0], [0.0, 4000.0]);
    let b = wall(&mut s, [0.0, 4000.0], [4000.0, 4000.0]);
    let vb = volume(&s, b, true);
    run(&mut s, "batter", json!({"id": a, "face": "exterior", "top": 150}));
    // The strip it gains runs up to the other's exterior plane, y 4150: ∫ 4150 d dh, no spur past it.
    let gained = 4150.0 * 0.05 * 3000.0f64.powi(2) / 2.0;
    assert!(near(volume(&s, a, true), 1.2e6 * 3000.0 + gained, 1e3), "{}", volume(&s, a, true));
    assert!(near(volume(&s, b, true), vb, 1e-3));
    assert!(meshes(&s, a, true).iter().all(|m| closed(m)));
    let top = crate::walls::at_height(&s.model, a, crate::walls::outline(&s.model, a), 3000.0, None);
    assert!(top.iter().all(|p| p.1 <= 4150.0 + 1e-6), "{top:?}");
    assert!(top.iter().any(|p| near(p.0, -300.0, 1e-6) && near(p.1, 4150.0, 1e-6)), "{top:?}");
    // On the inside corner, its interior leaning into the room: it ends on the other's interior plane, y 3850, no notch.
    run(&mut s, "reset_wall_shape", json!({"id": a}));
    run(&mut s, "batter", json!({"id": a, "face": "interior", "top": 150}));
    let gained = 3850.0 * 0.05 * 3000.0f64.powi(2) / 2.0;
    assert!(near(volume(&s, a, true), 1.2e6 * 3000.0 + gained, 1e3), "{}", volume(&s, a, true));
    assert!(meshes(&s, a, true).iter().all(|m| closed(m)));
    let top = crate::walls::at_height(&s.model, a, crate::walls::outline(&s.model, a), 3000.0, None);
    assert!(top.iter().all(|p| p.0 <= 150.0 + 1e-6 || p.1 <= 3850.0 + 1e-6), "{top:?}");
    assert!(top.iter().any(|p| near(p.0, 300.0, 1e-6) && near(p.1, 3850.0, 1e-6)), "{top:?}");
}

#[test]
fn what_is_hosted_on_a_battered_face_follows_it() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -300}));
    // A point on its exterior face: 150 mm in at 1500 mm up, its normal leaning up as the face does (0.1 mm in per mm).
    let at = s.model.face_at(s.model.guid(id), crate::hosting::FaceRole::Exterior, [2000.0, 1500.0]).unwrap();
    assert!(near(at.point[1], 0.0, 1e-6) && near(at.point[2], 1500.0, 1e-6), "{:?}", at.point);
    let k = 1.0 / 1.01f64.sqrt();
    assert!(near(at.normal[1], k, 1e-6) && near(at.normal[2], 0.1 * k, 1e-6), "{:?}", at.normal);
    // A window's panel stays in the wall at every height, 280 mm in at its top, which would have left a plumb one out.
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -280}));
    let win = run(&mut s, "window", json!({"wall": id, "offset": 2000, "sill": 900}))["id"].as_u64().unwrap();
    let w = wall_of(&s, id).clone();
    let solids = crate::view3d::solids(&s.model);
    let mut points = Vec::new();
    for x in solids.iter().filter(|x| x.owner() == win) {
        points.extend(x.corners());
    }
    assert!(!points.is_empty());
    for p in points {
        let (ext, int) = crate::walls::shaped_faces_at(&s.model, &w, p[2]);
        assert!(p[1] <= ext + 1e-6 && p[1] >= int - 1e-6, "{p:?} out of {int}..{ext}");
    }
    // A dimension to its exterior face measures it where its level's plan cuts it (1200 mm up: 112 mm in).
    let line = s
        .model
        .reference_line(&crate::model::Reference { id: s.model.guid(id), face: crate::model::Face::Left, point: None, link: None })
        .unwrap();
    assert!(near(line.0.1, 150.0 - 280.0 * 1200.0 / 3000.0, 1e-6), "{line:?}");
}

#[test]
fn a_family_windows_voids_go_deeper_by_the_lean() {
    let mut s = session();
    run(
        &mut s,
        "family",
        json!({"name": "Holed", "category": "window", "types": {"A": {}},
        "parameters": [{"name": "Width", "value": 1000}, {"name": "Height", "value": 1500}, {"name": "Sill Height", "value": 900}],
        "forms": [
            {"void": true, "plane": "xz", "profile": [[-500, 0], [500, 0], [500, 1500], [-500, 1500]], "from": -150, "to": 150},
            {"profile": [[-500, -40], [500, -40], [500, 40], [-500, 40]], "from": 0, "to": 40, "material": ""}
        ]}),
    );
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let win = run(&mut s, "window", json!({"wall": id, "offset": 2000, "family": "Holed"}))["id"].as_u64().unwrap();
    let depth = |s: &Session| {
        let e = s.model.elements.get(win).unwrap();
        s.model.opening_voids_local(e).iter().flatten().flatten().map(|p| p[1].abs()).fold(0.0, f64::max)
    };
    assert!(near(depth(&s), 150.0, 1e-6));
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": 120}));
    assert!(near(depth(&s), 270.0, 1e-6), "{}", depth(&s));
}

#[test]
fn a_flipped_wall_keeps_its_batter_on_the_same_side() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -100}));
    let (before, v) = (y_range(&s, id, 3000.0), volume(&s, id, true));
    assert!(near(before.1, 50.0, 1e-6));
    run(&mut s, "flip", json!({"ids": [id]}));
    let w = wall_of(&s, id);
    assert!(w.shape.exterior.is_none() && w.shape.interior.is_some());
    let after = y_range(&s, id, 3000.0);
    assert!(near(after.0, before.0, 1e-6) && near(after.1, before.1, 1e-6), "{before:?} {after:?}");
    assert!(near(volume(&s, id, true), v, 1e-3));
}

#[test]
fn a_face_is_plumb_below_its_base_and_an_imported_shape_it_cant_take_is_left_off() {
    let b = crate::walls::shape::Batter { angle: Some(10.0), ..Default::default() };
    assert_eq!(b.offset(-500.0, 3000.0), 0.0);
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -100}));
    // The index boxes it by its lean too.
    let plain = crate::walls::reach(&s.model, &wall_of(&s, id).clone()).unwrap();
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": 400}));
    let leaning = crate::walls::reach(&s.model, &wall_of(&s, id).clone()).unwrap();
    assert!(near(leaning[3] - plain[3], 300.0, 1e-6), "{plain:?} {leaning:?}");
    // A file saying the core goes thinner than nothing: the wall comes in plumb.
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "top": -100}));
    let file = crate::ifc::export(&s.model).replace("-100.0", "-400.0");
    let i = crate::import::ifc(file.as_bytes(), "x").unwrap();
    let w = i.model.elements.values().find_map(|e| if let Element::Wall(w) = e { Some(w.clone()) } else { None }).unwrap();
    assert!(w.shape.is_empty());
}

#[test]
fn a_battered_face_and_a_slant_or_an_edited_profile_are_refused_together_either_way() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    let outline = json!([[[0, 0], [4000, 0], [4000, 2000], [2000, 3000], [0, 2000]]]);
    // Slanted, or with an edited profile, first: a batter is refused and the wall stays as it was.
    run(&mut s, "modify", json!({"id": id, "slant": 5}));
    let e = fails(&mut s, "batter", json!({"id": id, "face": "exterior", "angle": 5}));
    assert!(e.contains("is slanted") && e.contains("can't be battered"), "{e}");
    assert!(wall_of(&s, id).shape.is_empty());
    run(&mut s, "modify", json!({"id": id, "slant": 0, "profile": outline}));
    let e = fails(&mut s, "batter", json!({"id": id, "face": "interior", "top": 50}));
    assert!(e.contains("has an edited profile") && e.contains("can't be battered"), "{e}");
    assert!(wall_of(&s, id).shape.is_empty());
    // Battered first: a slant or an edited profile is refused, the batter kept.
    run(&mut s, "modify", json!({"id": id, "profile": []}));
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "angle": 5}));
    let e = fails(&mut s, "modify", json!({"id": id, "slant": 5}));
    assert!(e.contains("has a battered face and is slanted"), "{e}");
    let e = fails(&mut s, "modify", json!({"id": id, "profile": outline}));
    assert!(e.contains("has a battered face and has an edited profile"), "{e}");
    let w = wall_of(&s, id);
    assert!(w.slant == 0.0 && w.profile.is_empty() && w.shape.exterior.is_some());
}

#[test]
fn the_model_check_refuses_a_wall_both_battered_and_slanted() {
    let mut s = session();
    let id = wall(&mut s, [0.0, 0.0], [4000.0, 0.0]);
    run(&mut s, "batter", json!({"id": id, "face": "exterior", "angle": 5}));
    assert_eq!(s.model.check(), Ok(()));
    if let Some(Element::Wall(w)) = s.model_mut().elements.get_mut(id) {
        w.slant = 5.0;
    }
    let e = s.model.check().unwrap_err();
    assert!(e.contains("has a battered face and is slanted"), "{e}");
}
