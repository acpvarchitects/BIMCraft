#![allow(clippy::unwrap_used)]
use bimcraft_core::{
    engine::Session,
    ifc,
    model::{Element, Model},
};
use serde_json::json;

fn setup() -> (Session, u64, u64) {
    let mut s = Session::new();
    let wall = s.execute("wall", &json!({"points":[[0,0],[6000,0]],"height":3000})).unwrap()["ids"][0].as_u64().unwrap();
    s.execute(
        "family",
        &json!({"name":"Drill","types":{"A":{}},"options":{"cut_with_voids_when_loaded":true},
            "forms":[{"void":true,"profile":[[-150,-250],[150,-250],[150,250],[-150,250]],"from":800,"to":1300},
                     {"profile":[[-25,460],[25,460],[25,490],[-25,490]],"from":0,"to":25}]
        }),
    )
    .unwrap();
    let cutter = s.execute("component", &json!({"family":"Drill","type":"A","at":[3000,0]})).unwrap()["id"].as_u64().unwrap();
    (s, wall, cutter)
}

#[test]
fn an_explicit_cut_round_trips_by_guid_and_exports_as_an_opening() {
    let (mut s, wall, cutter) = setup();
    let args = json!({"target":s.model.guid(wall),"cutter":s.model.guid(cutter)});
    assert!(!ifc::export(&s.model).contains("IFCOPENINGELEMENT("));
    s.execute("cut_geometry", &args).unwrap();
    assert_eq!(s.model.wall(wall).unwrap().void_cuts, vec![s.model.guid(cutter)]);
    assert_eq!(ifc::export(&s.model).matches("IFCOPENINGELEMENT(").count(), 1);
    let text = s.model.to_json().unwrap();
    let (loaded, _) = Model::read(&text).unwrap();
    assert_eq!(loaded.hosted_voids(wall).len(), 1);
    assert!(s.execute("cut_geometry", &args).is_err());
    s.execute("uncut_geometry", &args).unwrap();
    assert!(s.model.hosted_voids(wall).is_empty());
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(s.model.hosted_voids(wall).len(), 1);
    s.execute("delete", &json!({"ids":[cutter]})).unwrap();
    assert!(s.model.wall(wall).unwrap().void_cuts.is_empty());
    assert!(matches!(s.model.elements.get(wall), Some(Element::Wall(_))));
}

#[test]
fn a_void_that_misses_the_wall_is_refused_atomically() {
    let (mut s, wall, _) = setup();
    let other = s.execute("component", &json!({"family":"Drill","type":"A","at":[3000,1500]})).unwrap()["id"].as_u64().unwrap();
    assert!(s.execute("cut_geometry", &json!({"target":wall,"cutter":other})).is_err());
    assert_eq!(s.model.wall(wall).unwrap().void_cuts, Vec::new());
}

#[test]
fn cutting_with_a_disabled_family_or_cutting_twice_does_not_add_an_undo_step() {
    let (mut s, wall, cutter) = setup();
    let args = json!({"target":wall,"cutter":cutter});
    s.execute("family", &json!({"name":"Drill","options":{"cut_with_voids_when_loaded":false}})).unwrap();
    assert!(s.execute("cut_geometry", &args).is_err());
    s.execute("family", &json!({"name":"Drill","options":{"cut_with_voids_when_loaded":true}})).unwrap();
    s.execute("cut_geometry", &args).unwrap();
    assert!(s.execute("cut_geometry", &args).is_err());
    s.execute("undo", &json!({})).unwrap();
    assert!(s.model.wall(wall).unwrap().void_cuts.is_empty());
}

#[test]
fn copies_keep_the_original_cutter_unless_the_cutter_is_copied_too() {
    let (mut s, wall, cutter) = setup();
    s.execute("cut_geometry", &json!({"target":wall,"cutter":cutter})).unwrap();
    let copy = s.execute("copy", &json!({"ids":[wall],"by":[0,800]})).unwrap();
    let new_wall = copy["ids"][0].as_u64().unwrap();
    assert_eq!(s.model.wall(new_wall).unwrap().void_cuts, [s.model.guid(cutter)]);
    let copied = s.execute("copy", &json!({"ids":[wall,cutter],"by":[1500,1200]})).unwrap();
    let ids: Vec<_> = copied["ids"].as_array().unwrap().iter().filter_map(|x| x.as_u64()).collect();
    let copied_wall = ids.iter().find_map(|id| s.model.wall(*id)).unwrap();
    let copied_cutter = *ids.iter().find(|id| matches!(s.model.elements.get(**id), Some(Element::Component(_)))).unwrap();
    assert_eq!(copied_wall.void_cuts, [s.model.guid(copied_cutter)]);
}

#[test]
fn two_small_recesses_are_effective_and_a_lofted_wall_exports_only_actual_openings() {
    let mut s = Session::new();
    let wall = s.execute("wall", &json!({"points":[[0,0],[6000,0]],"height":3000,"slant":30})).unwrap()["ids"][0].as_u64().unwrap();
    s.execute(
        "family",
        &json!({"name":"Small cutter","types":{"A":{}},"options":{"cut_with_voids_when_loaded":true},"forms":[
            {"void":true,"profile":[[-20,-4],[-12,-4],[-12,4],[-20,4]],"from":2500,"to":2510},
            {"void":true,"profile":[[12,-4],[20,-4],[20,4],[12,4]],"from":2500,"to":2510},
            {"profile":[[0,200],[25,200],[25,225],[0,225]],"from":0,"to":25}
        ]}),
    )
    .unwrap();
    let y = 2505.0 * 30f64.to_radians().tan();
    let by = s.execute("component", &json!({"family":"Small cutter","type":"A","at":[3000,y]})).unwrap()["id"].as_u64().unwrap();
    s.execute("cut_geometry", &json!({"target":wall,"cutter":by})).unwrap();
    assert!(ifc::export(&s.model).contains("IFCOPENINGELEMENT("));
    s.execute("move", &json!({"ids":[by],"by":[0,-y]})).unwrap();
    assert_eq!(s.model.wall(wall).unwrap().void_cuts.len(), 1);
    assert!(!ifc::export(&s.model).contains("IFCOPENINGELEMENT("));
}
