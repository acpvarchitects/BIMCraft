use super::{opening_items, run, wall_filled_at};
use crate::engine::Session;
use crate::family::{CENTER_FRONT_BACK, HOST_EXTERIOR, HOST_INTERIOR};
use crate::model::Id;
use serde_json::{Value, json};

fn door(origin_y: i32, locked: bool) -> (Session, Id, Id, Value) {
    door_on(origin_y, locked, [[0, 0], [6000, 0]])
}

/// A triangular door cutter; the extrusion starts on Exterior and ends on Interior.
fn door_on(origin_y: i32, locked: bool, points: [[i32; 2]; 2]) -> (Session, Id, Id, Value) {
    let mut s = Session::new();
    let cutter = "22222222-2222-4222-8222-000000000011";
    let align = |plane, end| {
        json!({"refs":[{"plane":plane},{"form":cutter,"end":end}], "view":"plan",
        "at":[0,0,0], "alignment":true, "locked":[{"segment":0,"length":0}]})
    };
    let dimensions = if locked { vec![align(HOST_EXTERIOR, "start"), align(HOST_INTERIOR, "end")] } else { Vec::new() };
    let result = run(
        &mut s,
        "family",
        json!({
            "name":"Triangular Door","category":"door","types":{"A":{}},
            "parameters":[{"name":"Width","value":900},{"name":"Height","value":2100}],
            "ref_planes":[{"guid":"11111111-cccc-4111-8111-111111111111","start":[-1000,origin_y,0],
                "end":[1000,origin_y,0],"up":[0,0,1],"defines_origin":true}],
            "forms":[{"guid":cutter,"host":{"plane":CENTER_FRONT_BACK},"void":true,"cuts":"host",
                "profile":[[-450,0],[450,0],[0,2100]],"from":-100,"to":100}],
            "dimensions":dimensions
        }),
    );
    run(&mut s, "type", json!({"category":"wall","name":"Host 200","thickness":200}));
    let wall = run(&mut s, "wall", json!({"points":points,"height":3000,"type":"Host 200"}))["ids"][0].as_u64().unwrap();
    let door = run(&mut s, "door", json!({"family":"Triangular Door","wall":wall,"offset":3000}))["id"].as_u64().unwrap();
    (s, wall, door, result["warnings"].clone())
}

#[test]
fn a_face_locked_triangle_cuts_the_same_wall_at_zero_and_offset_family_origins() {
    for origin in [0, 250] {
        let (mut s, wall, door, _) = door(origin, true);
        let f = &s.model.families["Triangular Door"];
        let v = f.values_in("A", &Default::default(), 200.).unwrap();
        let shape = &f.shapes(&v)[0];
        assert_eq!([shape.min[1], shape.max[1]], [f64::from(origin - 100), f64::from(origin + 100)], "solved cutter");
        let meshes = s.model.opening_voids(&s.model.elements[&door]);
        assert_eq!(meshes.len(), 1, "origin {origin}: a wall-cutting triangle");
        let ys = meshes[0].iter().flatten().map(|v| v[1]);
        assert_eq!((ys.clone().fold(f64::INFINITY, f64::min), ys.fold(f64::NEG_INFINITY, f64::max)), (-100., 100.));
        for y in [-77., 77.] {
            let filled = wall_filled_at(&mut s, wall, y);
            assert!(!filled(3000., 1000.), "open under the apex at y={y}");
            assert!(filled(2620., 1800.), "wall above the slope at y={y}; a rectangular opening removes it");
        }
    }
}

#[test]
fn a_host_void_near_the_family_datum_but_outside_the_actual_wall_is_excluded() {
    let (s, _, id, warnings) = door(250, false);
    assert!(s.model.opening_voids_local(&s.model.elements[&id]).is_empty(), "the fixed cutter spans −100…100, the wall spans 150…350");
    assert!(warnings.to_string().contains("cuts nothing"), "{warnings}");
}

#[test]
fn a_face_locked_void_reaching_the_offset_wall_is_recognised_by_family_validation() {
    let (_, _, _, warnings) = door(250, true);
    assert!(!warnings.to_string().contains("cuts nothing"), "{warnings}");
}

#[test]
fn the_ifc_opening_is_the_face_locked_triangle_placed_at_the_offset_origin() {
    use crate::step::V;
    let (s, _, _, _) = door_on(250, true, [[1100, 700], [1100, 6700]]);
    let text = crate::ifc::export(&s.model);
    assert_eq!(opening_items(&text), ["IFCTRIANGULATEDFACESET"]);
    let file = crate::step::parse(text.as_bytes()).unwrap();
    let find = |name: &str| {
        let (&id, entity) = file.entities.iter().find(|(_, e)| e.name == name).unwrap();
        (V::Ref(id), entity)
    };
    let (opening_ref, opening) = find("IFCOPENINGELEMENT");
    let (wall_ref, wall) = find("IFCWALL");
    let (door_ref, filling) = find("IFCDOOR");
    let entity = |v: &V| {
        let V::Ref(id) = v else { panic!("expected IFC reference: {v:?}") };
        &file.entities[id]
    };
    let one = |v: &V| {
        let V::List(items) = v else { panic!("expected IFC list: {v:?}") };
        assert_eq!(items.len(), 1);
        entity(&items[0])
    };
    let (_, voids) = find("IFCRELVOIDSELEMENT");
    let (_, fills) = find("IFCRELFILLSELEMENT");
    assert_eq!(voids.args[4..], [wall_ref, opening_ref.clone()]);
    assert_eq!(fills.args[4..], [opening_ref, door_ref]);
    assert_eq!(entity(&opening.args[5]).args[0], wall.args[5], "the opening is placed relative to its wall");
    assert_eq!(entity(&filling.args[5]).args[0], opening.args[5], "the door is placed relative to its opening");

    let to_world = crate::import::ifc_product_to_world(&file, opening);
    let filling_to_world = crate::import::ifc_product_to_world(&file, filling);
    assert_eq!(to_world([0.0; 3]), [1350.0, 3700.0, 0.0]);
    assert_eq!(filling_to_world([0.0; 3]), [1350.0, 3700.0, 0.0]);
    let body = one(&entity(&opening.args[6]).args[2]);
    let item = one(&body.args[3]);
    let V::List(points) = &entity(&item.args[0]).args[0] else { panic!("expected mesh vertices") };
    let world: Vec<_> = points
        .iter()
        .map(|p| {
            let V::List(coords) = p else { panic!("expected vertex coordinates: {p:?}") };
            let [V::Real(x), V::Real(y), V::Real(z)] = coords.as_slice() else { panic!("expected 3D vertex: {coords:?}") };
            to_world([*x, *y, *z])
        })
        .collect();
    assert_eq!(world.len(), 6);
    for x in [1000., 1200.] {
        for (y, z) in [(3250., 0.), (4150., 0.), (3700., 2100.)] {
            assert!(world.contains(&[x, y, z]), "missing world-space triangle corner at ({x}, {y}, {z}): {world:?}");
        }
    }
}

#[test]
fn a_format_17_triangular_door_keeps_its_wall_cut_after_the_family_is_normalized_and_reopened() {
    use crate::model::Model;
    let (s, _, id, _) = door(0, false);
    let mut file: Value = serde_json::from_str(&s.model.to_json().unwrap()).unwrap();
    file["format"] = json!(17);
    let family = file["families"]["Triangular Door"].as_object_mut().unwrap();
    family.remove("planes");
    // FORMAT 17 put extrusions on the old XZ plane, with no cuts field or family origin.
    family.insert("forms".into(), json!([{"void":true,"plane":"xz","profile":[[-450,0],[450,0],[0,2100]],"from":-100,"to":100}]));
    let normalized = Model::from_json(&file.to_string()).unwrap();
    let reopened = Model::from_json(&normalized.to_json().unwrap()).unwrap();
    for m in [&*s.model, &normalized, &reopened] {
        let meshes = m.opening_voids(&m.elements[&id]);
        assert_eq!(meshes.len(), 1);
        let volume = crate::ifc_geometry_tests::volume(&meshes[0]).abs();
        assert!((volume - 189_000_000.).abs() < 1e-3, "900 × 2100 / 2 × 200 mm³: {volume}");
        assert_eq!(opening_items(&crate::ifc::export(m)), ["IFCTRIANGULATEDFACESET"]);
    }
}
