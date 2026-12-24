//! Parts of a wall whose faces a survey reshaped, or that ends on the face of one: each layer's part follows the wall's
//! real surface, so the parts hold between them what the wall holds.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::model::{Element, Id, Model};
use crate::parts::{BuildingPart, solid};
use crate::walls;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn ids(v: &Value) -> Vec<Id> {
    v["ids"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect()
}

/// 20 mm of plaster, 460 of rubble, 20 of plaster, in walls 3 m tall about their centre line.
fn session() -> Session {
    let mut s = Session::new();
    run(
        &mut s,
        "type",
        json!({"category": "wall", "name": "Historic - 500mm", "layers": [
            {"function": "finish", "material": "Plaster", "thickness": 20},
            {"function": "structure", "material": "Brick", "thickness": 460},
            {"function": "finish", "material": "Plaster", "thickness": 20},
        ]}),
    );
    s
}

fn wall(s: &mut Session, points: Value) -> Vec<Id> {
    ids(&run(s, "wall", json!({"points": points, "type": "Historic - 500mm", "height": 3000, "location": "centre"})))
}

fn parts(s: &mut Session, wall: Id) -> Vec<Id> {
    ids(&run(s, "create_parts", json!({"id": wall})))
}

fn part(m: &Model, id: Id) -> &BuildingPart {
    match m.elements.get(id) {
        Some(Element::Part(p)) => p,
        other => panic!("{id} is no part: {other:?}"),
    }
}

/// Part `id`'s net area (m²) and volume (m³), its solid checked closed.
fn measured(m: &Model, id: Id) -> (f64, f64) {
    let p = part(m, id);
    let tris = m.part_solid(p).unwrap_or_else(|e| panic!("part {id}: {e}"));
    assert!(solid::closed(&tris), "part {id} is closed");
    let (area, volume) = m.part_quantities(p).unwrap();
    (area.unwrap() / 1e6, volume / 1e9)
}

fn near(got: f64, want: f64, by: f64, what: &str) {
    assert!((got - want).abs() <= by, "{what}: {got}, not {want}");
}

/// The parts `of` hold together what their wall holds, m³.
fn add_up(m: &Model, wall: Id, of: &[Id]) {
    let sum: f64 = of.iter().map(|id| measured(m, *id).1).sum();
    near(sum, walls::volume(m, wall, true) / 1e9, 1e-6, "the parts' volume and the wall's");
}

#[test]
fn a_battered_walls_layers_follow_its_face_and_the_variable_one_takes_the_change() {
    let mut s = session();
    let w = wall(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let of = parts(&mut s, w);
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    let [out, core, inside] = [0, 1, 2].map(|k| measured(&s.model, of[k]));
    let slope = 3.0_f64.hypot(0.3);
    near(out.0, 4.0 * slope, 1e-6, "the plaster measured on the leaning face");
    near(out.1, 4.0 * 3.0 * 0.02, 1e-9, "the plaster as thick as before");
    near(core.1, 4.0 * 3.0 * (0.46 + 0.15), 1e-9, "the masonry takes the batter");
    near(inside.0, 12.0, 1e-9, "the far face as it was");
    near(inside.1, 0.24, 1e-9, "the far plaster as it was");
    add_up(&s.model, w, &of);
    // The plaster lies out where the face went.
    let tris = s.model.part_solid(part(&s.model, of[0])).unwrap();
    let far = tris.iter().flatten().map(|q| q[1]).fold(f64::MIN, f64::max);
    near(far, 550.0, 1e-6, "the plaster's top edge");
}

#[test]
fn a_profiled_batter_is_followed_past_a_window_and_at_a_corner() {
    // At a corner of layered walls one wall's structure runs on under the other's plaster; of plain ones, they are mitred.
    // A layered corner's face going in past its plaster is left out: there the wall's own outline crosses itself.
    let out = json!([[1000, 80], [2000, 100], [3000, 40]]);
    let slightly_in = json!([[1000, -10], [3000, -5]]);
    let far_in = json!([[1000, -60], [3000, -20]]);
    for (kind, profiles) in [("Historic - 500mm", vec![out.clone(), slightly_in]), ("Plain", vec![out, far_in])] {
        let mut s = session();
        run(&mut s, "type", json!({"category": "wall", "name": "Plain", "thickness": 500}));
        let corner = json!([[0, 0], [4000, 0], [4000, -3000]]);
        let made = ids(&run(&mut s, "wall", json!({"points": corner, "type": kind, "height": 3000, "location": "centre"})));
        run(&mut s, "window", json!({"wall": made[0], "offset": 1500}));
        let of: Vec<Vec<Id>> = made.iter().map(|w| parts(&mut s, *w)).collect();
        for profile in profiles {
            run(&mut s, "batter", json!({"id": made[0], "face": "exterior", "profile": profile}));
            for (w, of) in made.iter().zip(&of) {
                let sum: f64 = of.iter().map(|id| measured(&s.model, *id).1).sum();
                near(
                    sum,
                    walls::volume(&s.model, *w, true) / 1e9,
                    1e-5,
                    &format!("wall {w}, {kind}, {profile}: the parts' volume and the wall's"),
                );
            }
        }
    }
}

#[test]
fn a_surveyed_faces_relief_is_in_the_parts_with_an_opening_through_it() {
    let mut s = session();
    let w = wall(&mut s, json!([[0, 0], [4000, 0]]))[0];
    run(&mut s, "window", json!({"wall": w, "offset": 2600}));
    let of = parts(&mut s, w);
    let (flat, _) = measured(&s.model, of[0]);
    for smooth in [false, true] {
        run(
            &mut s,
            "edit_wall_face_shape",
            json!({"id": w, "face": "exterior", "smooth": smooth, "points": [
                {"at": [900, 1400], "z": 60}, {"at": [1700, 700], "z": -25}, {"at": [3200, 2600], "z": 35}]}),
        );
        add_up(&s.model, w, &of);
        let (area, volume) = measured(&s.model, of[0]);
        assert!(area > flat && area < flat * 1.02, "relief has a little more surface than the flat face: {area} over {flat}");
        near(volume, flat * 0.02, 1e-5, "the plaster keeps its thickness");
        let inside = measured(&s.model, of[2]);
        near(inside.0, flat, 1e-9, "the far face as it was");
    }
}

#[test]
fn a_wall_that_ends_on_a_shaped_face_has_parts_that_reach_it() {
    let mut s = session();
    let host = wall(&mut s, json!([[0, 0], [6000, 0]]))[0];
    let branch = wall(&mut s, json!([[3000, 0], [3000, 4000]]))[0];
    let of = parts(&mut s, branch);
    let before: Vec<f64> = of.iter().map(|id| measured(&s.model, *id).1).collect();
    run(&mut s, "batter", json!({"id": host, "face": "exterior", "top": 200}));
    for (id, was) in of.iter().zip(&before) {
        let now = measured(&s.model, *id).1;
        // As much shorter as the face leans out, 100 mm on average.
        near(now, was * 3.65 / 3.75, 1e-9, "a layer's part ends on the leaning face");
    }
    add_up(&s.model, branch, &of);
    run(&mut s, "reset_wall_shape", json!({"id": host}));
    run(
        &mut s,
        "edit_wall_face_shape",
        json!({"id": host, "face": "exterior", "points": [{"at": [3100, 1500], "z": 90}, {"at": [1000, 2000], "z": -20}]}),
    );
    add_up(&s.model, branch, &of);
}

#[test]
fn a_division_cuts_the_real_solid_and_its_pieces_hold_the_part() {
    let mut s = session();
    let w = wall(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let of = parts(&mut s, w);
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "profile": [[1000, 80], [3000, 120]]}));
    let (area, volume) = measured(&s.model, of[0]);
    let made = run(
        &mut s,
        "divide_parts",
        json!({"id": of[0], "cuts": [
            {"cut": {"plane": {"point": [1500, 0, 0], "normal": [1, 0, 0]}}},
            {"cut": {"plane": {"point": [0, 0, 1700], "normal": [0, 0, 1]}}}]}),
    );
    let pieces = s.model.part_divisions(of[0]);
    assert_eq!(pieces.len(), 4, "{made}");
    let sums = pieces.iter().map(|id| measured(&s.model, *id)).fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
    near(sums.0, area, 1e-6, "the pieces' faces");
    near(sums.1, volume, 1e-6, "the pieces' volumes");
    // Shaped again, the pieces follow.
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": -50}));
    let again = measured(&s.model, of[0]);
    let sum: f64 = pieces.iter().map(|id| measured(&s.model, *id).0).sum();
    near(sum, again.0, 1e-6, "the pieces follow the face");
}

#[test]
fn a_shaped_walls_parts_go_out_to_ifc_and_come_back() {
    let mut s = session();
    let w = wall(&mut s, json!([[0, 0], [4000, 0]]))[0];
    run(&mut s, "window", json!({"wall": w, "offset": 2600}));
    let of = parts(&mut s, w);
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    let want: Vec<(f64, f64)> = of.iter().map(|id| measured(&s.model, *id)).collect();
    let file = crate::ifc::export(&s.model);
    let back = crate::import::ifc(file.as_bytes(), "shaped parts").unwrap();
    let walls: Vec<Id> = back.model.elements.iter().filter(|(_, e)| e.category() == "wall").map(|(id, _)| *id).collect();
    let [again] = walls[..] else { panic!("one wall: {walls:?}") };
    let got: Vec<(f64, f64)> = back.model.parts_of(again).iter().map(|id| measured(&back.model, *id)).collect();
    assert_eq!(got.len(), want.len(), "every layer's part came back");
    for (a, b) in got.iter().zip(&want) {
        near(a.0, b.0, 1e-3, "net area");
        near(a.1, b.1, 1e-3, "volume");
    }
}

#[test]
fn views_draw_a_shaped_walls_parts_where_its_faces_are() {
    let mut s = session();
    let w = wall(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let of = parts(&mut s, w);
    let level = s.model.wall(w).unwrap().level;
    let view = s.model.elements.id(level).unwrap();
    run(&mut s, "graphics", json!({"view": view, "parts_visibility": "parts"}));
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    let look = crate::graphics::Look::of(&s.model, view);
    assert!(look.shows(of[0]) && !look.shows(w), "the parts stand for the wall");
    assert!(crate::parts::exported(&s.model).contains_key(&of[0]));
    let mut components = crate::component_geometry::Components::new(&s.model);
    let e = s.model.elements.get(of[0]).unwrap();
    let solids = crate::view3d::lazy_solids(&s.model, of[0], e, &mut components);
    let far = solids.iter().flat_map(|x| x.triangles()).flatten().map(|q| q[1]).fold(f64::MIN, f64::max);
    near(far, 550.0, 1e-6, "the 3D view's plaster leans out with the face");
}

#[test]
fn a_smoothed_survey_of_many_points_is_taken_apart_and_kept() {
    let mut s = session();
    let w = wall(&mut s, json!([[0, 0], [6000, 0]]))[0];
    let of = parts(&mut s, w);
    let points: Vec<Value> = (1..12)
        .flat_map(|i| (1..6).map(move |j| json!({"at": [i * 500, j * 500], "z": f64::from((i * 7 + j * 13) % 11) * 5.0 - 25.0})))
        .collect();
    run(&mut s, "edit_wall_face_shape", json!({"id": w, "face": "exterior", "smooth": true, "points": points}));
    add_up(&s.model, w, &of);
    // Moved, the wall's parts go with it: nothing kept from before.
    run(&mut s, "move", json!({"ids": [w], "by": [0, 1000]}));
    let tris = s.model.part_solid(part(&s.model, of[2])).unwrap();
    let low = tris.iter().flatten().map(|q| q[1]).fold(f64::MAX, f64::min);
    near(low, 750.0, 1e-6, "the far plaster where the wall went");
}

#[test]
fn a_surveyed_and_leaning_wall_ends_cleanly_at_a_layered_corner() {
    // The wall of the lower GUID carries its structure through the corner, and GUIDs are drawn at random: until each way
    // has come up.
    let mut seen = [false; 2];
    for _ in 0..64 {
        let mut s = session();
        let made = wall(&mut s, json!([[0, 0], [5000, 0], [5000, -4000]]));
        let through = s.model.guid(made[0]) < s.model.guid(made[1]);
        if std::mem::replace(&mut seen[usize::from(through)], true) {
            continue;
        }
        let of = parts(&mut s, made[0]);
        run(&mut s, "batter", json!({"id": made[0], "face": "exterior", "profile": [[1000, 250], [3000, 300]]}));
        run(
            &mut s,
            "edit_wall_face_shape",
            json!({"id": made[0], "face": "interior", "smooth": true, "points": [
                {"at": [1500, 1500], "z": 90}, {"at": [3500, 1200], "z": -60}, {"at": [4300, 2200], "z": 50}]}),
        );
        // Behind the other wall's plaster its structure stops at that wall's, or runs on to the far side of it.
        let end = if through { 5230.0 } else { 4770.0 };
        for id in &of {
            for q in s.model.part_solid(part(&s.model, *id)).unwrap().iter().flatten() {
                assert!(q[0] <= end + 0.01 || q[1] >= 230.0 - 0.01, "through: {through}, part {id} reaches into the other wall at {q:?}");
            }
        }
        let sum: f64 = of.iter().map(|id| measured(&s.model, *id).1).sum();
        near(sum, walls::volume(&s.model, made[0], true) / 1e9, 1e-5, &format!("through: {through}, the parts' volume and the wall's"));
    }
    assert_eq!(seen, [true; 2], "each wall's structure ran through the corner once");
}

#[test]
fn a_cut_through_a_battered_part_adds_nothing_to_its_net_area() {
    for (way, area) in [([1.0, 0.0, 0.0], 1.0), ([-0.05, 1.0, 0.0], 1.0), ([0.0, 1.0, 0.03], 1.0), ([0.0, 1.0, 0.0], 2.0)] {
        for top in [0, 30] {
            let mut s = session();
            let w = wall(&mut s, json!([[0, 0], [4000, 0]]))[0];
            let of = parts(&mut s, w);
            if top > 0 {
                run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": top}));
            }
            let (whole, volume) = measured(&s.model, of[1]);
            run(&mut s, "divide_parts", json!({"id": of[1], "cuts": [{"cut": {"plane": {"point": [2000, 0, 1500], "normal": way}}}]}));
            let pieces = s.model.part_divisions(of[1]);
            assert_eq!(pieces.len(), 2);
            let sum = pieces.iter().map(|id| measured(&s.model, *id)).fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
            // Cut parallel to the wall, the piece behind shows a face of its own, as a flat wall's does.
            let want = if area > 1.0 { whole + 12.0 } else { whole };
            near(sum.0, want, 1e-5, &format!("top {top}, cut {way:?}: the pieces' area"));
            near(sum.1, volume, 1e-6, "the pieces' volume");
        }
    }
}

#[test]
fn a_cut_parallel_to_a_leaning_face_shows_a_face_of_its_own() {
    let mut s = session();
    let w = wall(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let of = parts(&mut s, w);
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    let (whole, _) = measured(&s.model, of[1]);
    run(&mut s, "divide_parts", json!({"id": of[1], "cuts": [{"cut": {"plane": {"point": [0, 130, 0], "normal": [0, 1, -0.1]}}}]}));
    let sum: f64 = s.model.part_divisions(of[1]).iter().map(|id| measured(&s.model, *id).0).sum();
    near(sum, whole * 2.0, 1e-6, "the masonry's face and the one 100 mm behind it");
}

#[test]
fn a_smoothed_face_is_measured_whole_and_in_pieces() {
    let mut s = session();
    let w = wall(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let of = parts(&mut s, w);
    run(
        &mut s,
        "edit_wall_face_shape",
        json!({"id": w, "face": "exterior", "smooth": true, "points": [
            {"at": [900, 1400], "z": 60}, {"at": [1700, 700], "z": -25}, {"at": [3200, 2600], "z": 35}]}),
    );
    // The plaster's outer face, and the masonry's under it, the same surface moved in: the same area.
    let (plaster, core) = (measured(&s.model, of[0]).0, measured(&s.model, of[1]).0);
    assert!(plaster > 12.0, "{plaster}");
    near(core, plaster, 1e-5, "the two faces");
    run(&mut s, "divide_parts", json!({"id": of[0], "cuts": [{"cut": {"plane": {"point": [2100, 0, 0], "normal": [1, 0, 0.3]}}}]}));
    let sum: f64 = s.model.part_divisions(of[0]).iter().map(|id| measured(&s.model, *id).0).sum();
    near(sum, plaster, 1e-5, "the pieces' faces");
}

#[test]
fn a_window_whose_family_has_its_own_void_is_cut_from_the_parts() {
    let mut s = session();
    run(
        &mut s,
        "family",
        json!({"name": "Holed", "category": "window", "types": {"A": {}},
        "parameters": [{"name": "Width", "value": 1000}, {"name": "Height", "value": 1500}, {"name": "Sill Height", "value": 900}],
        "forms": [
            {"void": true, "plane": "xz", "profile": [[-500, 0], [500, 0], [500, 1500], [-500, 1500]], "from": -250, "to": 250},
            {"profile": [[-500, -40], [500, -40], [500, 40], [-500, 40]], "from": 0, "to": 40, "material": ""}
        ]}),
    );
    let w = wall(&mut s, json!([[0, 0], [4000, 0]]))[0];
    let win = run(&mut s, "window", json!({"wall": w, "offset": 2000, "family": "Holed"}))["id"].as_u64().unwrap();
    let of = parts(&mut s, w);
    let flat: Vec<(f64, f64)> = of.iter().map(|id| measured(&s.model, *id)).collect();
    for (k, thick) in [0.02, 0.46, 0.02].into_iter().enumerate() {
        near(flat[k].0, 10.5, 1e-6, "the elevation less the window");
        near(flat[k].1, 10.5 * thick, 1e-6, "the layer less the window");
    }
    // A plan through the window draws the plaster on either side of it, never across.
    let tris = s.model.part_solid(part(&s.model, of[0])).unwrap();
    assert_eq!(crate::view3d::slice_level(&tris, 1500.0).unwrap().len(), 2);
    assert!(s.model.part_prisms(part(&s.model, of[0])).unwrap().is_none(), "cut by a void, it is no prisms");
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    near(measured(&s.model, of[0]).0, 10.5 * 3.0_f64.hypot(0.3) / 3.0, 1e-6, "the leaning face less the window");
    // 10.5 m² of 460 mm, and the wedge less what of it stood over the window, 165 mm on average.
    near(measured(&s.model, of[1]).1, 10.5 * 0.46 + 1.8 - 1.5 * 0.165, 1e-6, "the masonry less the window");
    near(measured(&s.model, of[2]).0, 10.5, 1e-6, "the far face less the window");
    run(&mut s, "reset_wall_shape", json!({"id": w}));
    for smooth in [false, true] {
        run(
            &mut s,
            "edit_wall_face_shape",
            json!({"id": w, "face": "exterior", "smooth": smooth, "points": [{"at": [500, 1500], "z": 20}, {"at": [2300, 1700], "z": 45}]}),
        );
        add_up(&s.model, w, &of);
    }
    // Without the window the hole is gone: nothing kept from before.
    run(&mut s, "reset_wall_shape", json!({"id": w}));
    run(&mut s, "delete", json!({"ids": [win]}));
    near(measured(&s.model, of[0]).0, 12.0, 1e-9, "the elevation with no window");
}
