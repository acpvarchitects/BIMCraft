//! `import_osm`: buildings from an OpenStreetMap file made into masses on the ground, through `Session::execute`.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::model::Element;

const HOME: (f64, f64) = (-46.6333, -23.5505);

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn refused(s: &mut Session, p: Value) -> String {
    s.execute("import_osm", &p).expect_err(&format!("import_osm {p} should be refused"))
}

/// A project whose site is at `HOME`, on WGS 84's UTM zone there.
fn placed() -> Session {
    let mut s = Session::new();
    let name = s.model.coordinates.active.clone();
    let crs = format!("EPSG:{}", crate::geo::utm_epsg(HOME.0, HOME.1));
    run(&mut s, "location", json!({"name": name, "crs": crs, "latitude": HOME.1, "longitude": HOME.0}));
    s
}

/// The site's projector.
fn projector(s: &Session) -> crate::geo::Projector {
    crate::geo::Projector::of(&s.model).unwrap()
}

/// A square about `size` metres across with its corner at `HOME` moved by (`east`, `north`) degrees, closed.
fn square(east: f64, north: f64, size: f64) -> Vec<(f64, f64)> {
    let (lon, lat) = (HOME.0 + east, HOME.1 + north);
    let (dx, dy) = (size * 0.000_01, size * 0.000_009);
    vec![(lon, lat), (lon + dx, lat), (lon + dx, lat + dy), (lon, lat + dy), (lon, lat)]
}

fn geometry(points: &[(f64, f64)]) -> String {
    points.iter().map(|(lon, lat)| format!(r#"{{"lat":{lat},"lon":{lon}}}"#)).collect::<Vec<_>>().join(",")
}

fn way(id: i64, points: &[(f64, f64)], tags: &str) -> String {
    format!(r#"{{"type":"way","id":{id},"geometry":[{}],"tags":{{{tags}}}}}"#, geometry(points))
}

fn file(elements: &[String]) -> String {
    format!(r#"{{"version":0.6,"elements":[{}]}}"#, elements.join(","))
}

fn masses(s: &Session) -> Vec<(u64, crate::model::Mass)> {
    s.model.elements.iter().filter_map(|(id, e)| if let Element::Mass(m) = e { Some((*id, m.clone())) } else { None }).collect()
}

fn osm_id(m: &crate::model::Mass) -> String {
    m.params.get("OSM Id").and_then(Value::as_str).unwrap_or_default().to_string()
}

fn two_houses() -> String {
    file(&[
        way(1, &square(0.0, 0.0, 20.0), r#""building":"house","height":"12","name":"Casa""#),
        way(2, &square(0.0005, 0.0, 30.0), r#""building":"yes","building:levels":"3""#),
    ])
}

#[test]
fn buildings_become_masses_with_their_heights_and_their_osm_ids() {
    let mut s = placed();
    let r = run(&mut s, "import_osm", json!({"data": two_houses()}));
    assert_eq!((r["made"].clone(), r["updated"].clone(), r["skipped"].clone()), (json!(2), json!(0), json!(0)), "{r}");
    let all = masses(&s);
    assert_eq!(all.len(), 2);
    let (_, house) = all.iter().find(|(_, m)| osm_id(m) == "way/1").unwrap();
    assert_eq!((house.name.as_str(), house.height, house.base_offset), ("Casa", 12000.0, 0.0));
    assert_eq!(house.params.get("OSM Building"), Some(&json!("house")));
    let area = crate::geom::area(&house.footprint());
    assert!((380e6..430e6).contains(&area), "20 m by 20 m, about: {area} mm²");
    // North east of the origin, which is where the site is. The project's axes are the map grid's (upstream's convention: project
    // north is grid north unless the site is turned), here about 0.65 degrees off true north, so a corner north of another is a
    // little west of it.
    assert!(house.footprint().iter().all(|p| p.0 > -500.0 && p.1 > -500.0), "from the origin, which is where the site is");
    let (_, other) = all.iter().find(|(_, m)| osm_id(m) == "way/2").unwrap();
    assert_eq!(other.height, 9000.0, "three levels of 3 m");
    assert_eq!(other.name, "way/2", "named for its id when the file names it nothing");
    assert!(r["attribution"].as_str().unwrap().contains("OpenStreetMap"));
    // The parameters it declared are text parameters of masses, and the project still checks.
    assert_eq!(s.model.parameters["OSM Id"].categories, ["mass"]);
}

#[test]
fn a_part_lifted_off_the_ground_stands_on_its_min_height() {
    let mut s = placed();
    let data = file(&[way(1, &square(0.0, 0.0, 20.0), r#""building:part":"yes","height":"20","min_height":"8""#)]);
    run(&mut s, "import_osm", json!({"data": data, "parts": true}));
    let (_, m) = masses(&s).remove(0);
    assert_eq!((m.base_offset, m.height), (8000.0, 12000.0), "from 8 m up to 20 m");
}

#[test]
fn importing_again_updates_the_masses_in_place_and_leaves_the_rest() {
    let mut s = placed();
    run(&mut s, "import_osm", json!({"data": two_houses()}));
    let (id, guid) = {
        let (id, _) = masses(&s).into_iter().find(|(_, m)| osm_id(m) == "way/1").unwrap();
        (id, s.model.guid(id))
    };
    // Someone's own parameter on it, and a mass of their own.
    run(&mut s, "parameter", json!({"name": "Owner", "kind": "text", "categories": ["mass"]}));
    run(&mut s, "modify", json!({"ids": [id], "params": {"Owner": "Ana"}}));
    let own = run(&mut s, "mass", json!({"boundary": [[100000, 100000], [110000, 100000], [110000, 110000]], "height": 3000}))["id"]
        .as_u64()
        .unwrap();
    let taller = file(&[way(1, &square(0.0, 0.0, 20.0), r#""building":"house","height":"18","name":"Casa Grande""#)]);
    let r = run(&mut s, "import_osm", json!({"data": taller}));
    assert_eq!((r["made"].clone(), r["updated"].clone()), (json!(0), json!(1)), "{r}");
    let (_, m) = masses(&s).into_iter().find(|(i, _)| *i == id).unwrap();
    assert_eq!((s.model.guid(id), m.height, m.name.as_str()), (guid, 18000.0, "Casa Grande"));
    assert_eq!(m.params.get("Owner"), Some(&json!("Ana")), "what is theirs stays");
    assert_eq!(masses(&s).len(), 3, "way/2 and the one drawn by hand are still there");
    assert!(masses(&s).iter().any(|(i, _)| *i == own));
    // Not replacing makes another.
    let r = run(&mut s, "import_osm", json!({"data": taller, "replace": false}));
    assert_eq!((r["made"].clone(), r["updated"].clone()), (json!(1), json!(0)));
}

#[test]
fn walls_are_made_on_request_for_the_buildings_asked_for() {
    let mut s = placed();
    let count = |s: &Session, c: &str| s.model.elements.values().filter(|e| e.category() == c).count();
    run(&mut s, "import_osm", json!({"data": two_houses()}));
    assert_eq!((count(&s, "wall"), count(&s, "floor"), count(&s, "roof")), (0, 0, 0), "masses only, by default");
    let r = run(&mut s, "import_osm", json!({"data": two_houses(), "detail": ["way/1"]}));
    assert_eq!(count(&s, "wall"), 4, "{r}");
    // A floor at the ground and over each of the three storeys that 12 m makes, and a roof.
    assert_eq!((count(&s, "floor"), count(&s, "roof")), (4, 1));
    assert_eq!(r["detail"]["detailed"], json!(["way/1"]));
    let r = run(&mut s, "import_osm", json!({"data": two_houses(), "detail": ["way/99"]}));
    assert_eq!(r["detail"]["not_found"], json!(["way/99"]));
}

#[test]
fn courtyards_are_counted_and_buildings_outside_the_box_are_left_out() {
    let mut s = placed();
    let outer = square(0.0, 0.0, 40.0);
    let court = square(0.00015, 0.00013, 8.0);
    let rel = format!(
        r#"{{"type":"relation","id":5,"members":[{{"type":"way","ref":1,"role":"outer","geometry":[{}]}},{{"type":"way","ref":2,"role":"inner","geometry":[{}]}}],"tags":{{"type":"multipolygon","building":"yes","height":"9"}}}}"#,
        geometry(&outer),
        geometry(&court)
    );
    let r = run(
        &mut s,
        "import_osm",
        json!({"data": file(&[rel, way(7, &square(0.5, 0.0, 20.0), r#""building":"yes""#)]), "bbox": [-23.56, -46.64, -23.54, -46.62]}),
    );
    // The courtyard is not filled: the building is cut into masses that leave it open, and the one outside the box is left out.
    assert_eq!(r["courtyards_filled"], 0, "{r}");
    let pieces = r["pieces"].as_u64().unwrap();
    assert!(pieces >= 4 && r["made"].as_u64() == Some(pieces), "{r}");
    assert_eq!(masses(&s).len() as u64, pieces);
    assert!(masses(&s).iter().all(|(_, m)| osm_id(m).starts_with("relation/5~")));
}

#[test]
fn the_same_buildings_come_from_json_xml_and_a_file() {
    let node = |id: i64, p: (f64, f64)| format!(r#"<node id="{id}" lat="{}" lon="{}"/>"#, p.1, p.0);
    let ring = square(0.0, 0.0, 20.0);
    let xml = format!(
        r#"<osm version="0.6">{}<way id="1">{}<tag k="building" v="yes"/><tag k="height" v="12"/></way></osm>"#,
        ring[..4].iter().enumerate().map(|(i, p)| node(i as i64 + 1, *p)).collect::<String>(),
        (1..=4).chain([1]).map(|i| format!(r#"<nd ref="{i}"/>"#)).collect::<String>()
    );
    let json_text = file(&[way(1, &ring, r#""building":"yes","height":"12""#)]);
    let (mut a, mut b, mut c) = (placed(), placed(), placed());
    run(&mut a, "import_osm", json!({"data": xml}));
    run(&mut b, "import_osm", json!({"data": json_text.clone()}));
    // An Overpass reply as a JSON object, not text.
    run(&mut c, "import_osm", json!({"data": serde_json::from_str::<Value>(&json_text).unwrap()}));
    let (ma, mb, mc) = (masses(&a).remove(0).1, masses(&b).remove(0).1, masses(&c).remove(0).1);
    for m in [&mb, &mc] {
        assert_eq!((m.height, m.footprint().len()), (ma.height, ma.footprint().len()));
        assert!(m.footprint().iter().zip(ma.footprint()).all(|(p, q)| (p.0 - q.0).abs() < 1.0 && (p.1 - q.1).abs() < 1.0));
    }
    // A file beside the project.
    let dir = std::env::temp_dir().join(format!("bimcraft-osm-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("block.json"), &json_text).unwrap();
    let mut d = placed();
    let r = run(&mut d, "import_osm", json!({"path": dir.join("block.json").to_str().unwrap()}));
    assert_eq!(r["made"], 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_cannot_be_imported_is_refused_with_what_to_fix() {
    let mut s = Session::new();
    assert!(refused(&mut s, json!({"data": two_houses()})).contains("no place on Earth"));
    let mut s = placed();
    for (p, says) in [
        (json!({}), "`path`"),
        (json!({"data": two_houses(), "path": "x.json"}), "not both"),
        (json!({"data": "hello"}), "neither"),
        (json!({"data": 5}), "`data`"),
        (json!({"path": "/nonexistent/none.json"}), "none.json"),
        (json!({"data": two_houses(), "bbox": [1, 2, 3]}), "bbox"),
        (json!({"data": two_houses(), "bbox": [10, 0, -10, 1]}), "bbox"),
        (json!({"data": two_houses(), "level_height": 5}), "level_height"),
        (json!({"data": two_houses(), "default_height": -1}), "default_height"),
        (json!({"data": two_houses(), "colour": 1}), "colour"),
        (json!({"data": two_houses(), "detail": "all"}), "detail"),
    ] {
        assert!(refused(&mut s, p.clone()).contains(says), "{p}");
    }
    assert!(masses(&s).is_empty(), "nothing was made");
}

#[test]
fn skipped_features_are_reported_by_reason() {
    let mut s = placed();
    let sq = square(0.0, 0.0, 20.0);
    let data = file(&[
        way(1, &sq[..4], r#""building":"yes""#),
        way(2, &sq[..4], r#""building":"yes""#),
        way(3, &sq, r#""building":"yes","height":"4","min_height":"6""#),
        way(4, &sq, r#""building":"yes""#),
    ]);
    let r = run(&mut s, "import_osm", json!({"data": data}));
    assert_eq!((r["made"].clone(), r["skipped"].clone()), (json!(1), json!(3)), "{r}");
    let reasons = r["skipped_by_reason"].as_object().unwrap();
    assert!(reasons.values().any(|n| n == 2), "the two open ways are one reason: {reasons:?}");
    assert_eq!(r["skipped_list"].as_array().unwrap().len(), 3);
    assert_eq!(r["defaulted_height"], 1);
}

#[test]
fn a_district_of_thousands_is_one_command() {
    let mut s = placed();
    let elements: Vec<String> = (0..2000)
        .map(|i| way(i + 1, &square((i % 50) as f64 * 0.0003, (i / 50) as f64 * 0.0003, 20.0), r#""building":"yes","building:levels":"2""#))
        .collect();
    let r = run(&mut s, "import_osm", json!({"data": file(&elements)}));
    assert_eq!(r["made"], 2000);
    assert_eq!(masses(&s).len(), 2000);
    assert_eq!(r["ids"].as_array().unwrap().len(), 1000, "the first thousand are listed");
    assert_eq!(r["ids_truncated"], true);
    // One undo takes the lot back.
    s.execute("undo", &json!({})).unwrap();
    assert!(masses(&s).is_empty());
}

#[test]
fn the_masses_export_to_ifc_and_are_drawn_in_plans() {
    use crate::render::{self, Prim};
    let mut s = placed();
    run(&mut s, "import_osm", json!({"data": two_houses()}));
    let text = crate::ifc::export(&s.model);
    assert_eq!(text.matches("=IFCBUILDINGELEMENTPROXY(").count(), 2);
    assert!(text.contains("IFCMAPCONVERSION"), "and the place");
    let ids: Vec<u64> = masses(&s).iter().map(|(i, _)| *i).collect();
    let d = render::plan(&s.model, 100000, 800, 600);
    let drawn =
        d.prims.iter().zip(&d.owners).filter(|(p, o)| matches!(p, Prim::Line { .. }) && o.is_some_and(|o| ids.contains(&o))).count();
    assert!(drawn >= 2, "both are in the plan: {drawn}");
}

/// The elements of `category` with their ids.
fn of(s: &Session, category: &str) -> Vec<(u64, Element)> {
    s.model.elements.iter().filter(|(_, e)| e.category() == category).map(|(id, e)| (*id, e.clone())).collect()
}

#[test]
fn building_parts_replace_their_outline_and_say_whose_they_are() {
    let mut s = placed();
    let (dx, dy) = (40.0 * 0.000_01, 20.0 * 0.000_009);
    let rect = |x0: f64, x1: f64| {
        vec![(HOME.0 + x0, HOME.1), (HOME.0 + x1, HOME.1), (HOME.0 + x1, HOME.1 + dy), (HOME.0 + x0, HOME.1 + dy), (HOME.0 + x0, HOME.1)]
    };
    let data = file(&[
        way(1, &rect(0.0, dx), r#""building":"yes","name":"Hall""#),
        way(2, &rect(0.0, dx / 2.0), r#""building:part":"yes","height":"8""#),
        way(3, &rect(dx / 2.0, dx), r#""building:part":"yes","height":"14","roof:shape":"gabled","roof:height":"3""#),
    ]);
    // Without parts wanted the outline is the building, as before.
    let r = run(&mut s, "import_osm", json!({"data": data, "parts": false}));
    assert_eq!((r["made"].as_u64(), r["outlines_replaced"].as_u64()), (Some(1), Some(0)), "{r}");
    let mut s = placed();
    let r = run(&mut s, "import_osm", json!({"data": data}));
    assert_eq!((r["made"].as_u64(), r["outlines_replaced"].as_u64()), (Some(2), Some(1)), "{r}");
    assert_eq!(r["skipped_by_reason"]["replaced by its building parts"], 1, "{r}");
    let ms = masses(&s);
    let ids: Vec<String> = ms.iter().map(|(_, m)| osm_id(m)).collect();
    assert!(ids.contains(&"way/2".to_string()) && ids.contains(&"way/3".to_string()) && !ids.contains(&"way/1".to_string()), "{ids:?}");
    for (_, m) in &ms {
        assert_eq!(m.params.get("OSM Part Of").and_then(Value::as_str), Some("way/1"));
        assert_eq!(m.name, "Hall", "a part with no name has its outline's");
    }
    // The tall part's facade is its height less its roof: 14 m less 3 m.
    let tall = ms.iter().find(|(_, m)| osm_id(m) == "way/3").unwrap();
    assert_eq!(tall.1.height, 11000.0);
    assert_eq!(tall.1.params.get("OSM Roof Shape").and_then(Value::as_str), Some("gabled"));
    assert_eq!(tall.1.params.get("OSM Roof Height").and_then(Value::as_str), Some("3000"));
}

#[test]
fn the_shell_of_a_building_follows_its_tags_storeys_roof_shape_and_height() {
    let mut s = placed();
    // 12 m tall with a 3 m gabled roof: a 9 m facade of three storeys; the ridge runs along the 30 m side.
    let (w, h) = (30.0 * 0.000_01, 12.0 * 0.000_009);
    let ring = vec![(HOME.0, HOME.1), (HOME.0 + w, HOME.1), (HOME.0 + w, HOME.1 + h), (HOME.0, HOME.1 + h), (HOME.0, HOME.1)];
    let data = file(&[way(1, &ring, r#""building":"house","height":"12","building:levels":"3","roof:shape":"gabled","roof:height":"3""#)]);
    let r = run(&mut s, "import_osm", json!({"data": data, "detail": ["way/1"]}));
    assert_eq!(r["detail"]["detailed"], json!(["way/1"]), "{r}");
    assert_eq!((r["detail"]["walls"].as_u64(), r["detail"]["floors"].as_u64(), r["detail"]["roofs"].as_u64()), (Some(4), Some(3), Some(1)));
    let mass = &masses(&s)[0].1;
    assert!((mass.height - 9000.0).abs() < 1e-6, "{}", mass.height);
    let offsets: Vec<f64> = {
        let mut v: Vec<f64> = of(&s, "floor")
            .iter()
            .filter_map(|(_, e)| if let Element::Floor(f) = e { Some(f.offset - mass.base_offset) } else { None })
            .collect();
        v.sort_by(f64::total_cmp);
        v
    };
    assert_eq!(offsets, [0.0, 3000.0, 6000.0], "a floor at the ground and over each storey but the last, whose top is the roof's");
    let roofs = of(&s, "roof");
    let Element::Roof(roof) = &roofs[0].1 else { panic!("a roof") };
    assert_eq!(roof.gables.len(), 2, "the short ends stand upright");
    let top = s
        .model
        .roof_faces(roof)
        .unwrap()
        .iter()
        .flat_map(|(loops, plane)| loops.iter().flatten().map(move |q| plane.at(*q)))
        .fold(f64::MIN, f64::max);
    let base = s.model.elevation(roof.level) + roof.offset;
    assert!((top - base - 3000.0).abs() < 1.0, "the roof is the 3 m the tag says: {}", top - base);
    // Importing again with the same detail leaves the shell alone: it is reported skipped, not doubled.
    let before = s.model.elements.len();
    let r = run(&mut s, "import_osm", json!({"data": data, "detail": ["way/1"]}));
    assert_eq!(s.model.elements.len(), before, "{r}");
    assert_eq!(r["detail"]["skipped"], json!(["way/1"]));
}

// ---- 7b: the bell tower files ----

/// A circle of `n` corners `size` metres across at (`east`, `north`) degrees from `HOME`, closed.
fn disc(east: f64, north: f64, size: f64, n: usize) -> Vec<(f64, f64)> {
    let mut ring: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU;
            (HOME.0 + east + size / 2.0 * 0.000_01 * a.cos(), HOME.1 + north + size / 2.0 * 0.000_009 * a.sin())
        })
        .collect();
    ring.push(ring[0]);
    ring
}

/// The small tower: a kiosk that is its own part, a roof disc over it with no min_height, and seven 5 cm columns.
fn small_tower() -> String {
    let mut e = vec![
        way(1, &disc(0.0, 0.0, 1.0, 12), r#""building":"kiosk","building:part":"yes","height":"4","material":"concrete""#),
        way(
            2,
            &disc(0.0, 0.0, 1.6, 12),
            r#""building:part":"roof","height":"6","roof:height":"0.05","roof:shape":"flat","roof:material":"concrete""#,
        ),
    ];
    for k in 0..7 {
        let (dx, dy) = (0.2 * f64::from(k).cos() * 0.000_01, 0.2 * f64::from(k).sin() * 0.000_009);
        e.push(way(
            10 + i64::from(k),
            &disc(dx, dy, 0.05, 8),
            r#""man_made":"column","column:shape":"circle","height":"6","min_height":"4","material":"metal""#,
        ));
    }
    file(&e)
}

#[test]
fn the_small_tower_is_a_cylinder_with_columns_under_a_roof_disc() {
    let mut s = placed();
    let r = run(&mut s, "import_osm", json!({"data": small_tower()}));
    assert_eq!((r["made"].as_u64(), r["skipped"].as_u64(), r["outlines_replaced"].as_u64()), (Some(9), Some(0), Some(0)), "{r}");
    let ms = masses(&s);
    let by = |id: &str| ms.iter().find(|(_, m)| osm_id(m) == id).map(|(_, m)| m.clone()).unwrap();
    let kiosk = by("way/1");
    assert_eq!((kiosk.height, kiosk.base_offset), (4000.0, 0.0));
    assert_eq!(kiosk.params.get("OSM Building").and_then(Value::as_str), Some("kiosk"));
    // The roof is a disc 50 mm thick at 6 m, not a prism from the ground.
    let roof = by("way/2");
    assert_eq!((roof.height, roof.base_offset), (50.0, 5950.0));
    // Seven columns from 4 m to 6 m, however thin.
    let columns: Vec<_> = ms.iter().filter(|(_, m)| m.params.get("OSM Building").and_then(Value::as_str) == Some("column")).collect();
    assert_eq!(columns.len(), 7);
    assert!(
        columns.iter().all(|(_, m)| m.height == 2000.0 && m.base_offset == 4000.0),
        "{:?}",
        columns.iter().map(|(_, m)| (m.height, m.base_offset)).collect::<Vec<_>>()
    );
    // Again: the same nine, in place.
    let r = run(&mut s, "import_osm", json!({"data": small_tower()}));
    assert_eq!((r["made"].as_u64(), r["updated"].as_u64()), (Some(0), Some(9)), "{r}");
    assert_eq!(masses(&s).len(), 9);
    // With parts off, the kiosk alone.
    let mut s = placed();
    let r = run(&mut s, "import_osm", json!({"data": small_tower(), "parts": false}));
    assert_eq!(r["made"], 1, "{r}");
}

/// A ring 7.4 m across with a 3 m opening in it, as a multipolygon `building:part=roof` slab between `min` and `top` m.
fn slab(id: i64, min: f64, top: f64) -> String {
    let outer = square(0.0, 0.0, 7.4);
    let hole = square(0.000_02, 0.000_02, 3.0);
    format!(
        r#"{{"type":"relation","id":{id},"members":[{{"type":"way","ref":{id}1,"role":"outer","geometry":[{}]}},{{"type":"way","ref":{id}2,"role":"inner","geometry":[{}]}}],"tags":{{"type":"multipolygon","building:part":"roof","height":"{top}","min_height":"{min}"}}}}"#,
        geometry(&outer),
        geometry(&hole)
    )
}

#[test]
fn a_slab_with_an_opening_is_cut_into_pieces_that_leave_it_open() {
    let mut s = placed();
    let r = run(&mut s, "import_osm", json!({"data": file(&[slab(9, 6.9, 7.1)])}));
    assert_eq!(r["courtyards_filled"], 0, "{r}");
    let pieces = r["pieces"].as_u64().unwrap();
    assert!((4..=12).contains(&pieces), "{r}");
    let ms = masses(&s);
    assert_eq!(ms.len() as u64, pieces);
    assert!(ms.iter().all(|(_, m)| osm_id(m).starts_with("relation/9~") && m.height == 200.0 && m.base_offset == 6900.0));
    // Together they are the ring and not the opening.
    let area: f64 = ms.iter().map(|(_, m)| crate::geom::area(&m.boundary)).sum();
    let loc = projector(&s);
    let project = |r: Vec<(f64, f64)>| r.iter().map(|(lo, la)| loc.point(*lo, *la).unwrap()).collect::<Vec<_>>();
    let (outer, hole) =
        (crate::geom::area(&project(square(0.0, 0.0, 7.4))).abs(), crate::geom::area(&project(square(0.000_02, 0.000_02, 3.0))).abs());
    assert!((area - (outer - hole)).abs() < 0.002 * outer, "{area} {}", outer - hole);
    // The same again replaces the pieces by their ids, and a smaller opening that needs fewer leaves none stale.
    let r = run(&mut s, "import_osm", json!({"data": file(&[slab(9, 6.9, 7.1)])}));
    assert_eq!((r["made"].as_u64(), r["updated"].as_u64()), (Some(0), Some(pieces)), "{r}");
    assert_eq!(masses(&s).len() as u64, pieces);
}

#[test]
fn the_shell_of_a_cut_building_has_no_wall_where_the_cut_was_made() {
    let mut s = placed();
    run(&mut s, "import_osm", json!({"data": file(&[slab(9, 0.0, 3.0)]), "detail": ["relation/9"]}));
    let walls: Vec<_> = s.model.elements.values().filter_map(|e| if let Element::Wall(w) = e { Some(w.clone()) } else { None }).collect();
    assert!(!walls.is_empty());
    // Every wall lies along the outer side or the opening, none across the ring.
    let outer = {
        let r = square(0.0, 0.0, 7.4);
        let loc = projector(&s);
        r.iter().take(4).map(|(lo, la)| loc.point(*lo, *la).unwrap()).collect::<Vec<_>>()
    };
    let hole: Vec<_> = {
        let r = square(0.000_02, 0.000_02, 3.0);
        let loc = projector(&s);
        r.iter().take(4).map(|(lo, la)| loc.point(*lo, *la).unwrap()).collect()
    };
    for w in &walls {
        let mid = (w.start + w.end) * 0.5;
        let near = |ring: &[crate::geom::P2]| crate::geom::ring_edges(ring).any(|(a, b)| crate::geom::dist_to_segment(mid, a, b) < 2.0);
        assert!(near(&outer) || near(&hole), "a wall across the slab at {mid:?}");
    }
}

#[test]
fn a_cone_part_gets_a_conical_roof_of_the_height_its_tag_says() {
    let mut s = placed();
    let round = disc(0.0, 0.0, 14.0, 20);
    let data =
        file(&[way(1, &round, r#""building:part":"yes","building:levels":"1","height":"6.5","roof:height":"2","roof:shape":"cone""#)]);
    let r = run(&mut s, "import_osm", json!({"data": data, "detail": ["way/1"]}));
    assert!(r["detail"]["notes"].as_array().is_none_or(|n| n.is_empty()), "{r}");
    let roofs: Vec<_> = s.model.elements.values().filter_map(|e| if let Element::Roof(r) = e { Some(r.clone()) } else { None }).collect();
    assert_eq!(roofs.len(), 1);
    assert!(roofs[0].slope > 0.0 && roofs[0].gables.is_empty());
    let top = s
        .model
        .roof_faces(&roofs[0])
        .unwrap()
        .iter()
        .flat_map(|(loops, plane)| loops.iter().flatten().map(move |q| plane.at(*q)))
        .fold(f64::MIN, f64::max);
    let base = s.model.elevation(roofs[0].level) + roofs[0].offset;
    assert!((top - base - 2000.0).abs() < 1.0, "{}", top - base);
}

#[test]
fn a_church_with_its_parts_outside_and_no_relation_still_comes_in_as_its_parts() {
    // An outline, two columns and a roof slab outside it, a gabled part inside: no relation anywhere.
    let mut s = placed();
    let outline = square(0.0, 0.0, 30.0);
    let data = file(&[
        way(1, &outline, r#""building":"church","name":"Our Lady""#),
        way(2, &square(0.000_01, 0.000_01, 20.0), r#""building:part":"yes","height":"5","roof:height":"2","roof:shape":"gabled""#),
        way(3, &disc(-0.000_1, 0.0, 1.0, 10), r#""building:part":"column","height":"17.3""#),
        way(4, &disc(-0.000_1, 0.0, 7.0, 16), r#""building:part":"roof","height":"17.1","min_height":"16.9","name":"Belltower""#),
    ]);
    let r = run(&mut s, "import_osm", json!({"data": data}));
    // The nave part covers 20 x 20 of the 30 x 30 outline (44%): the outline stays, and the tower pieces stand on their own.
    assert_eq!(r["made"], 4, "{r}");
    assert_eq!(r["outlines_kept"], 1, "{r}");
    let ids: Vec<String> = masses(&s).iter().map(|(_, m)| osm_id(m)).collect();
    assert!(ids.contains(&"way/3".to_string()) && ids.contains(&"way/4".to_string()), "{ids:?}");
    // A bigger nave covers it, and the outline goes.
    let mut s = placed();
    let big = file(&[
        way(1, &outline, r#""building":"church","name":"Our Lady""#),
        way(2, &square(0.0, 0.0, 30.0), r#""building:part":"yes","height":"5""#),
    ]);
    let r = run(&mut s, "import_osm", json!({"data": big}));
    assert_eq!((r["made"].as_u64(), r["outlines_replaced"].as_u64()), (Some(1), Some(1)), "{r}");
}

// ---- 7c: entrances, doors and exits ----

/// An entrance node `east` and `north` metres from `HOME` (as `square` measures metres).
fn entrance(id: i64, east: f64, north: f64, tags: &str) -> String {
    format!(r#"{{"type":"node","id":{id},"lat":{},"lon":{},"tags":{{{tags}}}}}"#, HOME.1 + north * 9e-6, HOME.0 + east * 1e-5)
}

fn entrances_of(s: &Session, osm: &str) -> Vec<String> {
    masses(s)
        .iter()
        .filter(|(_, m)| osm_id(m) == osm)
        .flat_map(|(_, m)| {
            m.params
                .get("OSM Entrances")
                .and_then(Value::as_str)
                .map(|t| t.split(';').map(str::to_string).collect::<Vec<_>>())
                .unwrap_or_default()
        })
        .collect()
}

#[test]
fn an_entrance_on_a_buildings_edge_is_kept_on_its_mass_with_its_kind_width_and_door() {
    let mut s = placed();
    let data = file(&[
        way(1, &square(0.0, 0.0, 20.0), r#""building":"yes","height":"6""#),
        entrance(10, 10.0, 0.0, r#""entrance":"main","door":"hinged","width":"1.2","height":"2.1""#),
        entrance(11, 20.0, 10.0, r#""entrance":"exit""#),
    ]);
    let r = run(&mut s, "import_osm", json!({"data": data}));
    assert_eq!(
        (r["entrances"].as_u64(), r["entrances_unplaced"].as_u64(), r["entrances_dropped"].as_u64()),
        (Some(2), Some(0), Some(0)),
        "{r}"
    );
    assert_eq!(r["entrances_by_kind"], json!({"main": 1, "exit": 1}), "{r}");
    let held = entrances_of(&s, "way/1");
    assert_eq!(held.len(), 2, "{held:?}");
    let first: Vec<&str> = held[0].split(',').collect();
    assert_eq!(first.len(), 6, "{held:?}");
    let (x, y): (f64, f64) = (first[0].parse().unwrap(), first[1].parse().unwrap());
    assert!((9000.0..11500.0).contains(&x) && y.abs() < 300.0, "{x} {y}: on the south edge, 10 m along");
    assert_eq!(&first[2..], ["main", "1200", "2100", "hinged"]);
    assert!(held[1].contains(",exit,"), "{held:?}");
}

#[test]
fn an_entrance_goes_to_the_mass_whose_edge_is_nearest_and_never_to_a_column_or_a_roof_slab() {
    let mut s = placed();
    // A big house, and a small part inside it; the entrance is on the part's own edge, 5 m in from the house's.
    let data = file(&[
        way(1, &square(0.0, 0.0, 40.0), r#""building":"yes","height":"6""#),
        way(2, &square(0.00005, 0.00005, 6.0), r#""building:part":"yes","height":"9""#),
        entrance(10, 5.0, 5.0, r#""entrance":"yes""#),
    ]);
    let r = run(&mut s, "import_osm", json!({"data": data}));
    assert_eq!(r["entrances"], 1, "{r}");
    assert_eq!((entrances_of(&s, "way/1").len(), entrances_of(&s, "way/2").len()), (0, 1));
    // A column's edge is no wall: an entrance on it finds no mass.
    let mut s = placed();
    let data = file(&[
        way(1, &disc(0.0, 0.0, 1.0, 12), r#""man_made":"column","height":"6","min_height":"4""#),
        entrance(10, 0.5, 0.0, r#""entrance":"yes""#),
    ]);
    let r = run(&mut s, "import_osm", json!({"data": data}));
    assert_eq!((r["entrances"].as_u64(), r["entrances_unplaced"].as_u64()), (Some(0), Some(1)), "{r}");
}

#[test]
fn an_entrance_far_from_every_building_is_listed_unplaced_and_too_many_for_the_parameter_are_counted() {
    let mut s = placed();
    let mut e =
        vec![way(1, &square(0.0, 0.0, 40.0), r#""building":"yes","height":"6""#), entrance(99, 100.0, 100.0, r#""entrance":"yes""#)];
    for k in 0..40 {
        e.push(entrance(100 + k, 1.0 + f64::from(k as u8), 0.0, r#""entrance":"service","width":"0.9""#));
    }
    let r = run(&mut s, "import_osm", json!({"data": file(&e)}));
    assert_eq!(r["entrances_unplaced"], 1, "{r}");
    assert_eq!(r["entrances_unplaced_list"], json!(["node/99"]), "{r}");
    let text = masses(&s)[0].1.params.get("OSM Entrances").and_then(Value::as_str).unwrap().to_string();
    assert!(text.chars().count() <= 256, "{}", text.len());
    assert!(r["entrances_dropped"].as_u64().unwrap() > 0, "{r}");
    assert_eq!(r["entrances"].as_u64().unwrap() as usize + r["entrances_dropped"].as_u64().unwrap() as usize, 40, "{r}");
}

#[test]
fn entrances_are_replaced_by_a_second_import_and_left_out_when_asked() {
    let mut s = placed();
    let with =
        file(&[way(1, &square(0.0, 0.0, 20.0), r#""building":"yes","height":"6""#), entrance(10, 10.0, 0.0, r#""entrance":"main""#)]);
    run(&mut s, "import_osm", json!({"data": with}));
    assert_eq!(entrances_of(&s, "way/1").len(), 1);
    // The door moved: the old place is not kept besides the new one.
    let moved =
        file(&[way(1, &square(0.0, 0.0, 20.0), r#""building":"yes","height":"6""#), entrance(10, 5.0, 0.0, r#""entrance":"main""#)]);
    run(&mut s, "import_osm", json!({"data": moved}));
    assert_eq!(entrances_of(&s, "way/1").len(), 1);
    // None in the file: none kept.
    let none = file(&[way(1, &square(0.0, 0.0, 20.0), r#""building":"yes","height":"6""#)]);
    run(&mut s, "import_osm", json!({"data": none}));
    assert!(entrances_of(&s, "way/1").is_empty());
    // `entrances: false` reads none.
    let mut s = placed();
    let r = run(&mut s, "import_osm", json!({"data": with, "entrances": false}));
    assert_eq!(r["entrances"], 0, "{r}");
    assert!(entrances_of(&s, "way/1").is_empty());
    assert!(refused(&mut s, json!({"data": with, "entrances": "yes"})).contains("entrances"));
}

/// What the project's information keeps of the data's credit.
fn credit(s: &Session) -> Option<String> {
    let (_, info) = s.model.project_info()?;
    info.params.get("Data Attribution").and_then(Value::as_str).map(str::to_string)
}

#[test]
fn the_projects_information_keeps_openstreetmaps_credit_once_in_the_same_undo_step_and_its_files() {
    let mut s = placed();
    // Importing nothing credits nothing.
    run(&mut s, "import_osm", json!({"data": file(&[])}));
    assert_eq!(credit(&s), None);
    let steps = s.history().len();
    run(&mut s, "import_osm", json!({"data": two_houses()}));
    let said = credit(&s).expect("the credit, kept in the project");
    assert!(said.contains("OpenStreetMap contributors") && said.contains("ODbL"), "{said}");
    assert_eq!(s.model.parameters["Data Attribution"].categories, ["project"]);
    assert_eq!(s.history().len(), steps + 1, "one undo step");
    run(&mut s, "undo", json!({}));
    assert_eq!((credit(&s), masses(&s).len()), (None, 0), "taken back with the masses");
    run(&mut s, "redo", json!({}));
    // Importing again does not say it twice; what else it says stays.
    run(&mut s, "import_osm", json!({"data": two_houses()}));
    assert_eq!(credit(&s).unwrap().matches("OpenStreetMap").count(), 1);
    run(&mut s, "project_info", json!({"params": {"Data Attribution": "Survey (c) Topo Ltd"}}));
    run(&mut s, "import_osm", json!({"data": two_houses()}));
    let said = credit(&s).unwrap();
    assert!(said.starts_with("Survey (c) Topo Ltd; Data (c) OpenStreetMap contributors"), "{said}");
    run(&mut s, "import_osm", json!({"data": two_houses()}));
    assert_eq!(credit(&s).unwrap(), said);

    // Through the project's file and IFC.
    let dir = tempfile::tempdir().unwrap();
    let native = dir.path().join("osm.bimcraft").to_string_lossy().into_owned();
    run(&mut s, "save", json!({"path": native}));
    let mut again = Session::new();
    run(&mut again, "open", json!({"path": native}));
    assert_eq!(credit(&again).as_deref(), Some(said.as_str()));
    let ifc = crate::ifc::export(&s.model);
    assert!(ifc.contains("'Data Attribution',$,IFCTEXT('Survey (c) Topo Ltd; Data (c) OpenStreetMap contributors"), "on the project");
}

// ---------- what is round the buildings (`context`) ----------

/// A line of points moved from `HOME` by degrees.
fn from_home(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
    points.iter().map(|(e, n)| (HOME.0 + e, HOME.1 + n)).collect()
}

fn member(way: i64, role: &str, points: &[(f64, f64)]) -> String {
    format!(r#"{{"type":"way","ref":{way},"role":"{role}","geometry":[{}]}}"#, geometry(points))
}

fn relation(id: i64, members: &[String], tags: &str) -> String {
    format!(r#"{{"type":"relation","id":{id},"members":[{}],"tags":{{"type":"multipolygon",{tags}}}}}"#, members.join(","))
}

/// A street, a railway, a river, a lake in two halves (one of them mapped backwards) with an island, and a park.
fn surroundings() -> Vec<String> {
    let lake = square(0.002, 0.0, 100.0);
    let back: Vec<_> = lake[2..].iter().rev().copied().collect();
    vec![
        way(11, &from_home(&[(0.0, -0.001), (0.001, -0.001), (0.002, -0.0012)]), r#""highway":"residential""#),
        way(12, &from_home(&[(0.0, -0.002), (0.003, -0.002)]), r#""railway":"rail""#),
        way(13, &from_home(&[(0.0, -0.003), (0.003, -0.0031)]), r#""waterway":"river""#),
        relation(
            21,
            &[member(1, "outer", &lake[..3]), member(2, "outer", &back), member(3, "inner", &square(0.0023, 0.0003, 20.0))],
            r#""natural":"water""#,
        ),
        way(14, &square(0.004, 0.0, 80.0), r#""leisure":"park""#),
    ]
}

/// The drawing import `id` places: each entity's layer, its points in the project and whether it is closed.
fn drawing(s: &Session, id: &Value) -> Vec<(String, Vec<crate::geom::P2>, bool)> {
    let Some(Element::CadImport(ci)) = s.model.elements.get(id.as_u64().unwrap()) else { panic!("{id} is no import") };
    let place = crate::model::cad_place(ci);
    let entity = |e: &crate::dxf::Entity| match &e.shape {
        crate::dxf::Shape::Polyline { pts, closed, .. } => (e.layer.clone(), pts.iter().map(|q| place(*q)).collect(), *closed),
        other => panic!("{other:?}"),
    };
    s.model.cads[&ci.cad].dxf().entities.iter().map(entity).collect()
}

fn imports(s: &Session) -> Vec<u64> {
    s.model.elements.iter().filter(|(_, e)| matches!(e, Element::CadImport(_))).map(|(id, _)| *id).collect()
}

/// How many of the classes' features the reply says were drawn: roads, rail, water, green.
fn drawn(r: &Value) -> [u64; 4] {
    ["roads", "rail", "water", "green"].map(|k| r["context"]["features"][k].as_u64().unwrap_or(99))
}

#[test]
fn streets_rail_water_and_parks_come_as_one_drawing_with_a_layer_each_where_they_are() {
    let mut s = placed();
    let mut elements = surroundings();
    elements.push(way(1, &square(0.0, 0.0, 20.0), r#""building":"house","height":"12""#));
    let steps = s.history().len();
    let r = run(&mut s, "import_osm", json!({"data": file(&elements), "context": true}));
    assert_eq!((r["made"].clone(), drawn(&r)), (json!(1), [1, 1, 1 + 1, 1]), "{r}");
    assert_eq!((imports(&s).len(), r["context"]["updated"].clone(), r["context"]["left_out"].clone()), (1, json!(false), json!({})));
    let all = drawing(&s, &r["context"]["id"]);
    let layers: Vec<&str> = all.iter().map(|(l, ..)| l.as_str()).collect();
    assert_eq!(layers, ["water", "water", "roads", "rail", "water", "green"], "the lake's outline and its island, then the ways");
    let closed: Vec<bool> = all.iter().map(|(.., c)| *c).collect();
    assert_eq!(closed, [true, true, false, false, false, true]);
    // Each point where the projector puts it, as a building's corners are, to the millimetre.
    let p = projector(&s);
    let at = |points: &[(f64, f64)]| points.iter().map(|(lon, lat)| p.point(*lon, *lat).unwrap()).collect::<Vec<_>>();
    for (k, points) in [
        (2, from_home(&[(0.0, -0.001), (0.001, -0.001), (0.002, -0.0012)])),
        (5, square(0.004, 0.0, 80.0)[..4].to_vec()),
        (1, square(0.0023, 0.0003, 20.0)[..4].to_vec()),
    ] {
        let want = at(&points);
        assert_eq!(all[k].1.len(), want.len());
        assert!(all[k].1.iter().zip(&want).all(|(g, w)| g.dist(*w) < 1.0), "{:?} against {want:?}", all[k].1);
    }
    assert_eq!(all[0].1.len(), 4, "the lake's two halves are one ring");
    // The credit and the licence, in the reply and at the head of the drawing; no date, as the data gives none.
    let map = &r["context"]["map"];
    assert!(map["source"].as_str().unwrap().contains("OpenStreetMap contributors") && map["licence"].as_str().unwrap().contains("ODbL"));
    assert_eq!(map["date"], Value::Null);
    assert_eq!(s.history().len(), steps + 1, "one undo step");
    run(&mut s, "undo", json!({}));
    assert_eq!((masses(&s).len(), imports(&s).len(), s.model.cads.len(), credit(&s)), (0, 0, 0, None));
}

#[test]
fn without_context_the_model_and_the_reply_are_what_they_were() {
    let mut elements = surroundings();
    elements.push(way(1, &square(0.0, 0.0, 20.0), r#""building":"house","height":"12""#));
    for p in [json!({"data": file(&elements)}), json!({"data": file(&elements), "context": false})] {
        let mut s = placed();
        let r = run(&mut s, "import_osm", p);
        let keys: Vec<&String> = r.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            [
                "attribution",
                "courtyards_filled",
                "defaulted_height",
                "entrances",
                "entrances_by_kind",
                "entrances_dropped",
                "entrances_unplaced",
                "entrances_unplaced_list",
                "ids",
                "ids_truncated",
                "made",
                "outlines_kept",
                "outlines_replaced",
                "pieces",
                "pieces_of",
                "skipped",
                "skipped_by_reason",
                "skipped_list",
                "updated"
            ]
        );
        assert_eq!((r["skipped"].clone(), imports(&s).len(), s.model.cads.len()), (json!(0), 0, 0));
        // The house, where it is and as tall as its tag says.
        let houses = masses(&s);
        assert_eq!((r["made"].clone(), houses.len(), houses[0].1.height), (json!(1), 1, 12000.0));
        let p = projector(&s);
        let corners = &square(0.0, 0.0, 20.0)[..4];
        let near = |q: &crate::geom::P2| corners.iter().any(|(lon, lat)| p.point(*lon, *lat).unwrap().dist(*q) < 1.0);
        assert!(houses[0].1.boundary.len() == 4 && houses[0].1.boundary.iter().all(near), "{:?}", houses[0].1.boundary);
        // With `context` there is a drawing more, and the rest of the reply and of the masses is the same.
        let mut with = placed();
        let mut said = run(&mut with, "import_osm", json!({"data": file(&elements), "context": true}));
        assert!(said.as_object_mut().unwrap().remove("context").is_some());
        assert_eq!(said, r);
        let of = |s: &Session| {
            let one = |(id, m): (u64, crate::model::Mass)| (id, m.boundary, m.height, m.base_offset, m.params);
            (masses(s).into_iter().map(one).collect::<Vec<_>>(), s.model.parameters.clone())
        };
        assert_eq!(of(&with), of(&s));
    }
}

#[test]
fn a_way_repeated_without_its_tags_keeps_them() {
    // `out body; >; out skel qt;` tells a relation's ways once with their tags, for what they are, and again bare, as its members.
    let park = square(0.0, 0.0, 100.0);
    let house = square(0.002, 0.0, 20.0);
    let place = |i: usize| if i < 4 { park[i] } else { house[i - 4] };
    let ways = [(10, "1,2,3", "highway", "residential"), (11, "3,4,1", "waterway", "stream"), (12, "5,6,7,8,5", "building", "house")];
    let json = |bare_first: bool| {
        let told: Vec<String> =
            ways.iter().map(|(id, n, k, v)| format!(r#"{{"type":"way","id":{id},"nodes":[{n}],"tags":{{"{k}":"{v}"}}}}"#)).collect();
        let bare = ways.iter().map(|(id, n, ..)| format!(r#"{{"type":"way","id":{id},"nodes":[{n}]}}"#));
        let members = r#"{"type":"way","ref":10,"role":"outer"},{"type":"way","ref":11,"role":"outer"}"#;
        let park = format!(r#""id":20,"members":[{members}]"#);
        let whole = format!(r#"{{"type":"relation",{park},"tags":{{"type":"multipolygon","leisure":"park"}}}}"#);
        let nodes = (0..8).map(|i| format!(r#"{{"type":"node","id":{},"lat":{},"lon":{}}}"#, i + 1, place(i).1, place(i).0));
        let mut all: Vec<String> = told.into_iter().chain([whole]).chain(nodes).chain(bare).collect();
        all.push(format!(r#"{{"type":"relation",{park}}}"#));
        if bare_first {
            all.reverse();
        }
        file(&all)
    };
    let xml = {
        let nodes: String = (0..8).map(|i| format!(r#"<node id="{}" lat="{}" lon="{}"/>"#, i + 1, place(i).1, place(i).0)).collect();
        let nd = |n: &str| n.split(',').map(|i| format!(r#"<nd ref="{i}"/>"#)).collect::<String>();
        let told: String = ways.iter().map(|(id, n, k, v)| format!(r#"<way id="{id}">{}<tag k="{k}" v="{v}"/></way>"#, nd(n))).collect();
        let bare: String = ways.iter().map(|(id, n, ..)| format!(r#"<way id="{id}">{}</way>"#, nd(n))).collect();
        let members = r#"<member type="way" ref="10" role="outer"/><member type="way" ref="11" role="outer"/>"#;
        let park = format!(r#"<relation id="20">{members}<tag k="type" v="multipolygon"/><tag k="leisure" v="park"/></relation>"#);
        format!(r#"<osm version="0.6">{told}{park}{nodes}{bare}<relation id="20">{members}</relation></osm>"#)
    };
    for (what, data) in [("json", json(false)), ("the bare ones first", json(true)), ("xml", xml)] {
        let r = run(&mut placed(), "import_osm", json!({"data": data, "context": true}));
        assert_eq!((r["made"].clone(), drawn(&r), r["context"]["left_out"].clone()), (json!(1), [1, 0, 1, 1], json!({})), "{what}: {r}");
    }
}

#[test]
fn a_neighbouring_area_that_takes_the_first_ones_place_says_so() {
    let area = |id: i64, east: f64| {
        file(&[
            way(id, &square(east, 0.0, 20.0), r#""building":"house""#),
            way(id + 1, &from_home(&[(east, -0.001), (east + 0.001, -0.001)]), r#""highway":"residential""#),
        ])
    };
    let mut s = placed();
    run(&mut s, "import_osm", json!({"data": area(1, 0.0), "context": true}));
    let gone = |r: &Value| r["context"]["notes"].to_string().contains("what was drawn there is gone");
    // The same area again takes nothing away.
    let r = run(&mut s, "import_osm", json!({"data": area(1, 0.0), "context": true}));
    assert!(!gone(&r), "{r}");
    let r = run(&mut s, "import_osm", json!({"data": area(3, 0.02), "context": true}));
    assert!(gone(&r) && r["context"]["notes"].to_string().contains("`replace: false`"), "{r}");
    assert_eq!((masses(&s).len(), imports(&s).len(), drawing(&s, &r["context"]["id"]).len()), (2, 1, 1));
    // Beside it, nothing is lost and nothing is said.
    let r = run(&mut s, "import_osm", json!({"data": area(1, 0.0), "context": true, "replace": false}));
    assert!(!gone(&r), "{r}");
    assert_eq!(imports(&s).len(), 2);
}

#[test]
fn a_second_import_redraws_the_same_element_where_it_is() {
    let mut s = placed();
    let r = run(&mut s, "import_osm", json!({"data": file(&surroundings()), "context": true}));
    assert_eq!(r["made"], 0, "no building, and no error");
    let id = r["context"]["id"].clone();
    let n = id.as_u64().unwrap();
    let guid = s.model.guid(n);
    let first = drawing(&s, &id);
    run(&mut s, "cad_layers", json!({"id": id, "hide": ["rail", "green"]}));
    let level = s.model.levels()[1].0;
    // The street goes on further now: the middle of the drawing is elsewhere, and what didn't change is where it was.
    let mut more = surroundings();
    more[0] = way(11, &from_home(&[(0.0, -0.001), (0.001, -0.001), (0.02, -0.0012)]), r#""highway":"residential""#);
    let r = run(&mut s, "import_osm", json!({"data": file(&more), "context": true}));
    assert_eq!((&r["context"]["id"], &r["context"]["updated"], s.model.guid(n)), (&id, &json!(true), guid), "{r}");
    assert_eq!((imports(&s).len(), s.model.cads.len()), (1, 1));
    let now = drawing(&s, &id);
    assert!(now[5].1.iter().zip(&first[5].1).all(|(a, b)| a.dist(*b) < 0.01));
    let hidden = |s: &Session| {
        let Some(Element::CadImport(ci)) = s.model.elements.get(n) else { panic!() };
        (ci.hidden.iter().cloned().collect::<Vec<_>>(), ci.level)
    };
    assert_eq!(hidden(&s).0, ["green", "rail"]);
    assert!(!r["context"]["notes"].to_string().contains("moved"), "{r}");
    // Moved by hand, it stays moved, and the reply says so; a level given takes it there.
    run(&mut s, "move", json!({"ids": [id], "by": [5000, 0]}));
    let r = run(&mut s, "import_osm", json!({"data": file(&more), "context": true, "level": level}));
    let moved = drawing(&s, &id);
    assert!(moved[5].1.iter().zip(&first[5].1).all(|(a, b)| a.dist(*b + crate::geom::P2(5000.0, 0.0)) < 0.01));
    assert!(r["context"]["notes"].to_string().contains("moved in the project by hand"), "{r}");
    assert_eq!(hidden(&s).1, s.model.guid(level));
    // Fewer classes: the drawing holds what is asked for now, and a hidden layer that is gone is still hidden when it is back.
    let r = run(&mut s, "import_osm", json!({"data": file(&more), "context": ["roads"]}));
    assert_eq!((&r["context"]["id"], &r["context"]["features"]), (&id, &json!({"roads": 1})), "{r}");
    assert!(drawing(&s, &id).iter().all(|(l, ..)| l == "roads"));
    run(&mut s, "import_osm", json!({"data": file(&more), "context": true}));
    assert_eq!((hidden(&s).0, drawing(&s, &id).len()), (vec!["green".to_string(), "rail".into()], 6));
    // Nothing of it in the data takes nothing away; without `context` it isn't touched.
    let before = drawing(&s, &id);
    let r = run(&mut s, "import_osm", json!({"data": two_houses(), "context": true}));
    assert_eq!((&r["context"]["id"], &r["context"]["updated"], &r["made"]), (&id, &json!(false), &json!(2)), "{r}");
    assert!(r["context"]["notes"].to_string().contains("kept as it was"), "{r}");
    run(&mut s, "import_osm", json!({"data": file(&surroundings())}));
    assert_eq!(drawing(&s, &id), before);
    // `replace: false` draws another; the next import redraws the first.
    let r = run(&mut s, "import_osm", json!({"data": file(&more), "context": true, "replace": false}));
    assert_eq!((imports(&s).len(), r["context"]["cad"].as_str()), (2, Some("OpenStreetMap 2")), "{r}");
    let r = run(&mut s, "import_osm", json!({"data": file(&more), "context": true}));
    assert_eq!((&r["context"]["id"], imports(&s).len()), (&id, 2));
}

#[test]
fn a_project_moved_on_the_map_since_has_its_drawing_placed_again() {
    let mut s = placed();
    let r = run(&mut s, "import_osm", json!({"data": file(&surroundings()), "context": true}));
    let id = r["context"]["id"].clone();
    let name = s.model.coordinates.active.clone();
    let crs = s.model.site().crs.clone();
    run(&mut s, "location", json!({"name": name, "crs": crs, "latitude": HOME.1 + 0.001, "longitude": HOME.0, "angle": 20}));
    let r = run(&mut s, "import_osm", json!({"data": file(&surroundings()), "context": true}));
    assert!(r["context"]["notes"].to_string().contains("placed again by its coordinates"), "{r}");
    let (lon, lat) = square(0.004, 0.0, 80.0)[0];
    assert!(drawing(&s, &id)[5].1[0].dist(projector(&s).point(lon, lat).unwrap()) < 1.0, "in line with the buildings again");
}

#[test]
fn the_context_s_credit_and_date_are_there_after_save_and_open() {
    let mut s = placed();
    let dated = file(&surroundings()).replace("\"version\":0.6", r#""osm3s":{"timestamp_osm_base":"2026-01-31T10:00:00Z"}"#);
    let r = run(&mut s, "import_osm", json!({"data": dated, "context": true}));
    assert_eq!(r["context"]["map"]["date"], "2026-01-31T10:00:00Z");
    assert!(credit(&s).unwrap().contains("ODbL"), "credited though no mass was made");
    let dir = tempfile::tempdir().unwrap();
    let native = dir.path().join("context.bimcraft").to_string_lossy().into_owned();
    run(&mut s, "save", json!({"path": native}));
    let mut again = Session::new();
    run(&mut again, "open", json!({"path": native}));
    let header = crate::gis::Header::read(again.model.cads["OpenStreetMap"].head()).unwrap();
    assert_eq!(header.date.as_deref(), Some("2026-01-31T10:00:00Z"));
    assert!(header.source.unwrap().contains("OpenStreetMap contributors") && header.licence.unwrap().contains("ODbL"));
    // It is still the drawing an import redraws, and it can be placed again as any map is.
    let r = run(&mut again, "import_osm", json!({"data": dated, "context": true}));
    assert_eq!((r["context"]["updated"].clone(), imports(&again).len()), (json!(true), 1), "{r}");
    assert!(!r["context"]["notes"].to_string().contains("moved"), "{r}");
    let r = run(&mut again, "import_cad", json!({"cad": "OpenStreetMap"}));
    assert!(r["map"]["licence"].as_str().unwrap().contains("ODbL"), "{r}");
    // A date that isn't one isn't told.
    for bad in ["soon", "2026-13-01", "2026-01-31T<b>", "2026-01-31-01", ""] {
        let text = dated.replace("2026-01-31T10:00:00Z", bad);
        let mut s = placed();
        let r = run(&mut s, "import_osm", json!({"data": text, "context": true}));
        assert_eq!(r["context"]["map"]["date"], Value::Null, "{bad}");
    }
    // Overpass's XML says it too.
    let xml = r#"<osm version="0.6"><meta osm_base="2026-02-01T00:00:00Z"/><way id="5"><nd ref="1" lat="-23.55" lon="-46.63"/><nd ref="2" lat="-23.551" lon="-46.63"/><tag k="highway" v="service"/></way></osm>"#;
    let r = run(&mut placed(), "import_osm", json!({"data": xml, "context": ["roads"]}));
    assert_eq!((drawn(&r)[0], r["context"]["map"]["date"].as_str()), (1, Some("2026-02-01T00:00:00Z")), "{r}");
}

#[test]
fn a_class_is_told_by_its_tags_and_a_feature_goes_to_one() {
    let line = from_home(&[(0.0, 0.0), (0.001, 0.0), (0.001, 0.001)]);
    let ring = square(0.0, 0.0, 50.0);
    let one = |points: &[(f64, f64)], tags: &str, context: Value| {
        let mut s = placed();
        let r = run(&mut s, "import_osm", json!({"data": file(&[way(5, points, tags)]), "context": context}));
        let shape = if r["context"]["id"].is_null() { None } else { Some(drawing(&s, &r["context"]["id"])[0].2) };
        (drawn(&r).map(|n| if n == 99 { 0 } else { n }), shape, r["context"]["left_out"].clone())
    };
    let all = json!(true);
    for (points, tags, want, closed) in [
        (&line, r#""highway":"motorway_link""#, [1, 0, 0, 0], false),
        (&line, r#""highway":"footway""#, [0; 4], false),
        (&line, r#""highway":"proposed""#, [0; 4], false),
        // A roundabout is a line; a square mapped as an area is its outline.
        (&ring, r#""highway":"residential","junction":"roundabout""#, [1, 0, 0, 0], false),
        (&ring, r#""highway":"pedestrian","area":"yes""#, [1, 0, 0, 0], true),
        (&line, r#""railway":"tram""#, [0, 1, 0, 0], false),
        (&line, r#""railway":"abandoned""#, [0; 4], false),
        (&line, r#""natural":"coastline""#, [0, 0, 1, 0], false),
        (&line, r#""natural":"water","waterway":"canal""#, [0, 0, 1, 0], false),
        (&ring, r#""natural":"water","waterway":"canal""#, [0, 0, 1, 0], true),
        (&ring, r#""landuse":"forest""#, [0, 0, 0, 1], true),
        (&ring, r#""landuse":"residential""#, [0; 4], false),
        // In two classes: roads, rail, water, green, the first of those asked for.
        (&line, r#""highway":"residential","railway":"tram""#, [1, 0, 0, 0], false),
        (&ring, r#""natural":"water","leisure":"park""#, [0, 0, 1, 0], true),
        (&line, r#""highway":"primary","tunnel":"building_passage""#, [1, 0, 0, 0], false),
        (&line, r#""highway":"primary","tunnel":"no""#, [1, 0, 0, 0], false),
    ] {
        let (n, shape, left) = one(points, tags, all.clone());
        assert_eq!((n, shape.unwrap_or(false), left), (want, closed, json!({})), "{tags}");
    }
    assert_eq!(one(&ring, r#""natural":"water","leisure":"park""#, json!(["green"])).0, [0, 0, 0, 1]);
    // Under the ground: not drawn, and told.
    for tags in [
        r#""highway":"primary","tunnel":"yes""#,
        r#""waterway":"stream","tunnel":"culvert""#,
        r#""railway":"subway","location":"underground""#,
    ] {
        let (n, _, left) = one(&line, tags, all.clone());
        assert_eq!((n, left), ([0; 4], json!({"underground (a tunnel or a culvert)": 1})), "{tags}");
    }
}

#[test]
fn an_outline_that_doesn_t_close_is_counted_and_never_drawn_closed() {
    let lake = square(0.0, 0.0, 100.0);
    let island = square(0.0002, 0.0002, 20.0);
    let import = |elements: &[String]| {
        let mut s = placed();
        let r = run(&mut s, "import_osm", json!({"data": file(elements), "context": true}));
        let n = if r["context"]["id"].is_null() { 0 } else { drawing(&s, &r["context"]["id"]).len() };
        (n, r["context"]["left_out"].clone())
    };
    let water = r#""natural":"water""#;
    // A way, and a multipolygon with a side missing from it.
    let open = "an area whose outline isn't closed in the file";
    assert_eq!(import(&[way(1, &lake[..4], water)]), (0, json!({open: 1})));
    assert_eq!(import(&[relation(1, &[member(1, "outer", &lake[..3])], water)]), (0, json!({open: 1})));
    // The island doesn't close, the lake does.
    let (n, left) = import(&[relation(1, &[member(1, "outer", &lake), member(2, "inner", &island[..3])], water)]);
    assert_eq!((n, left), (1, json!({"a ring of an area that isn't closed in the file (its other rings are drawn)": 1})));
    // A member that isn't in the file, a relation naming itself, and one of nothing.
    let absent = r#"{"type":"way","ref":99,"role":"inner"}"#.to_string();
    let itself = r#"{"type":"relation","ref":1,"role":"outer"}"#.to_string();
    let (n, left) = import(&[relation(1, &[member(1, "outer", &lake), absent, itself.clone()], water)]);
    assert_eq!((n, left), (1, json!({"a line of an area's outline missing from the file (its whole rings are drawn)": 1})));
    assert_eq!(import(&[relation(1, &[itself], water)]).0, 0);
    // An outline tagged as its relation is comes once.
    assert_eq!(import(&[way(1, &lake, water), relation(1, &[member(1, "outer", &lake)], water)]), (1, json!({})));
    // So does one with an island, or a piece of another ring, that isn't in the file, or whose island doesn't close.
    let partial = json!({"a line of an area's outline missing from the file (its whole rings are drawn)": 1});
    let absent = || r#"{"type":"way","ref":99,"role":"inner"}"#.to_string();
    let bare = |id: i64, role: &str| format!(r#"{{"type":"way","ref":{id},"role":"{role}"}}"#);
    assert_eq!(import(&[way(1, &lake, water), relation(9, &[bare(1, "outer"), absent()], water)]), (1, partial.clone()));
    let halves = [way(1, &lake[..3], water), way(2, &lake[2..], water)];
    let two = |third: String| [halves[0].clone(), halves[1].clone(), relation(9, &[bare(1, "outer"), bare(2, "outer"), third], water)];
    assert_eq!(import(&two(absent())), (1, partial));
    let ring = json!({"a ring of an area that isn't closed in the file (its other rings are drawn)": 1});
    let mut with_island = two(bare(3, "inner")).to_vec();
    with_island.push(way(3, &island[..3], water));
    assert_eq!(import(&with_island), (1, ring));
    // An open lake is counted once, not again for each of its sides, nor for one whose nodes aren't in the file.
    let sides =
        |tags: &str| [way(1, &lake[..2], tags), way(2, &lake[1..3], tags), relation(9, &[bare(1, "outer"), bare(2, "outer")], water)];
    assert_eq!(import(&sides(water)), (0, json!({open: 1})));
    let lost = r#"{"type":"way","id":2,"nodes":[1,2],"tags":{"natural":"water"}}"#.to_string();
    let r = relation(9, &[bare(1, "outer"), bare(2, "outer")], water);
    assert_eq!(import(&[way(1, &lake[..3], water), lost, r]), (0, json!({open: 1})));
    // Its sides that are lines of their own are still drawn as lines.
    assert_eq!(import(&sides(r#""waterway":"river""#)), (2, json!({open: 1})));
    // Two lakes touching at a corner are two rings, whatever order their sides come in.
    let two = [&lake[..3], &lake[2..]].map(<[_]>::to_vec);
    let other: Vec<_> = lake.iter().map(|(x, y)| (2.0 * lake[2].0 - x, 2.0 * lake[2].1 - y)).collect();
    let members: Vec<String> = two.iter().chain([&other]).enumerate().map(|(i, p)| member(i as i64, "outer", p)).collect();
    assert_eq!(import(&[relation(1, &members, water)]).0, 2);
}

#[test]
fn context_is_cut_to_the_box_with_no_edge_along_it() {
    let mut s = placed();
    // A box 200 m or so each way from HOME; a park half in it, a street through it twice, a lake round it and a road elsewhere.
    let d = 0.002;
    let bbox = json!([HOME.1 - d, HOME.0 - d, HOME.1 + d, HOME.0 + d]);
    let elements = [
        way(1, &from_home(&[(0.0, 0.0), (0.004, 0.0), (0.004, 0.001), (0.0, 0.001), (0.0, 0.0)]), r#""leisure":"park""#),
        way(2, &from_home(&[(-0.004, -0.001), (0.004, -0.001), (0.004, -0.0015), (-0.004, -0.0015)]), r#""highway":"service""#),
        way(3, &from_home(&[(-0.1, -0.1), (0.1, -0.1), (0.1, 0.1), (-0.1, 0.1), (-0.1, -0.1)]), r#""natural":"water""#),
        way(4, &from_home(&[(0.01, 0.01), (0.02, 0.01)]), r#""highway":"service""#),
        way(5, &square(-0.001, 0.0005, 30.0), r#""leisure":"garden""#),
        // It only touches the box's corner.
        way(6, &from_home(&[(d, d), (0.01, 0.01)]), r#""highway":"service""#),
    ];
    let r = run(&mut s, "import_osm", json!({"data": file(&elements), "context": true, "bbox": bbox}));
    assert_eq!(drawn(&r), [1, 0, 0, 2], "{r}");
    assert_eq!(r["context"]["left_out"], json!({"outside the box": 3}));
    let all = drawing(&s, &r["context"]["id"]);
    let shapes: Vec<(&str, usize, bool)> = all.iter().map(|(l, p, c)| (l.as_str(), p.len(), *c)).collect();
    // The park's edges in the box, in two lines from where it starts; the street's two runs; the garden whole.
    assert_eq!(shapes, [("green", 2, false), ("green", 3, false), ("roads", 2, false), ("roads", 2, false), ("green", 4, true)], "{all:?}");
    let p = projector(&s);
    let edge = p.point(HOME.0 + d, HOME.1).unwrap();
    assert!(all[0].1[1].dist(edge) < 1.0, "cut on the box's edge: {:?} against {edge:?}", all[0].1);
}

#[test]
fn what_is_past_a_map_s_caps_is_left_out_and_counted() {
    use crate::gis::{MAX_FEATURES, MAX_POINTS};
    let mut s = placed();
    let short = |i: usize| way(i as i64, &from_home(&[(0.0, i as f64 * 1e-8), (0.001, 0.0)]), r#""highway":"service""#);
    let many: Vec<String> = (0..MAX_FEATURES + 7).map(short).collect();
    let r = run(&mut s, "import_osm", json!({"data": file(&many), "context": true}));
    assert_eq!(drawn(&r)[0] as usize, MAX_FEATURES);
    assert_eq!(r["context"]["left_out"], json!({"past the most a map holds": 7}));
    // Ways of the most points one may have: as many as the points a map holds.
    let nodes: Vec<String> = (0..20_000)
        .map(|i| {
            format!(r#"{{"type":"node","id":{},"lat":{},"lon":{}}}"#, i + 1, HOME.1 + f64::from(i % 2) * 1e-5, HOME.0 + f64::from(i) * 1e-7)
        })
        .collect();
    let refs = (1..=20_000).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    let long = |i: i64| format!(r#"{{"type":"way","id":{i},"nodes":[{refs}],"tags":{{"waterway":"river"}}}}"#);
    let fit = MAX_POINTS / 20_000;
    let elements: Vec<String> = nodes.into_iter().chain((0..fit as i64 + 2).map(long)).collect();
    let r = run(&mut s, "import_osm", json!({"data": file(&elements), "context": true}));
    assert_eq!((drawn(&r)[2] as usize, r["context"]["left_out"].clone()), (fit, json!({"past the most a map holds": 2})));
}

#[test]
fn hostile_context_is_counted_not_trusted_and_takes_no_long_time() {
    let start = std::time::Instant::now();
    let mut s = placed();
    let base = surroundings();
    let mut elements = base.clone();
    elements.extend([
        // Off the Earth, with no geometry, of one point, with nodes that aren't there.
        r#"{"type":"way","id":31,"geometry":[{"lat":1e999,"lon":0},{"lat":0,"lon":0}],"tags":{"highway":"service"}}"#
            .replace("1e999", "91"),
        r#"{"type":"way","id":32,"geometry":[null,{"lat":-23.55,"lon":-46.63}],"tags":{"highway":"service"}}"#.into(),
        r#"{"type":"way","id":33,"nodes":[1,2,3],"tags":{"highway":"service"}}"#.into(),
        r#"{"type":"way","id":34,"tags":{"highway":"service"}}"#.into(),
        way(35, &from_home(&[(0.0, 0.0), (0.0, 0.0)]), r#""highway":"service""#),
        // The other side of the Earth.
        way(36, &[(120.0, 40.0), (120.1, 40.0)], r#""highway":"service""#),
        way(37, &from_home(&[(0.0, 0.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)]), r#""natural":"water""#),
        relation(38, &[], r#""natural":"water""#),
    ]);
    let r = run(&mut s, "import_osm", json!({"data": file(&elements), "context": true}));
    assert_eq!(drawn(&r), [1, 1, 2, 1], "{r}");
    let left: u64 = r["context"]["left_out"].as_object().unwrap().values().map(|n| n.as_u64().unwrap()).sum();
    assert_eq!(left, 8, "every one of them is told: {r}");
    assert!(crate::model::Model::read(&s.model.to_json().unwrap()).is_ok());
    // An outline of 2,000 pieces shuffled, in many relations, and relations that all name one long way.
    let n = 2000usize;
    let corner = |i: usize| {
        let a = (i % n) as f64 / n as f64 * std::f64::consts::TAU;
        (HOME.0 + 0.01 * a.cos(), HOME.1 + 0.01 * a.sin())
    };
    let sides: Vec<String> = (0..n).map(|i| i * 7919 % n).map(|i| member(i as i64, "outer", &[corner(i), corner(i + 1)])).collect();
    let rings: Vec<String> = (0..40).map(|i| relation(i, &sides, r#""natural":"water""#)).collect();
    let r = run(&mut s, "import_osm", json!({"data": file(&rings), "context": true}));
    assert_eq!((drawn(&r)[2], drawing(&s, &r["context"]["id"])[0].1.len()), (40, n), "{r}");
    let long: Vec<(f64, f64)> = (0..20_000).map(corner).collect();
    let mut one = vec![way(1, &long, r#""note":"x""#)];
    let bare = r#"{"type":"way","ref":1,"role":"outer"}"#.to_string();
    one.extend((0..3000).map(|i| relation(i, std::slice::from_ref(&bare), r#""natural":"water""#)));
    let r = run(&mut s, "import_osm", json!({"data": file(&one), "context": true}));
    assert!(r["context"]["left_out"]["past the most a map holds"].as_u64().unwrap() > 2700, "{r}");
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}

#[test]
fn context_is_refused_with_what_it_takes_and_where_a_map_can_t_be_drawn() {
    let mut s = placed();
    for v in [json!("roads"), json!([]), json!(["roads", "trees"]), json!([1]), json!(1), json!({"roads": true})] {
        let e = refused(&mut s, json!({"data": two_houses(), "context": v}));
        assert!(e.contains("`context` is true, or a list of one or more of roads, rail, water, green"), "{v}: {e}");
    }
    // A grid that counts west and south, with nothing left half made.
    let mut lo = Session::new();
    let name = lo.model.coordinates.active.clone();
    run(&mut lo, "location", json!({"name": name, "crs": "EPSG:2048", "latitude": -33.9, "longitude": 18.4}));
    let e = refused(&mut lo, json!({"data": two_houses(), "context": true}));
    assert!(e.contains("counts west and south"), "{e}");
    assert_eq!((masses(&lo).len(), credit(&lo)), (0, None));
}

#[test]
fn the_context_is_drawn_under_the_masses_in_its_colours() {
    let mut s = placed();
    let mut elements = surroundings();
    elements.push(way(1, &square(0.0, 0.0, 60.0), r#""building":"house","height":"12""#));
    run(&mut s, "import_osm", json!({"data": file(&elements), "context": true}));
    let level = s.model.levels()[0].0;
    // At a scale its pens are some pixels wide at, so each colour is seen whole.
    run(&mut s, "scale", json!({"view": level, "scale": 5000}));
    let count = |s: &Session, is: fn(u8, u8, u8) -> bool| {
        let png = crate::render::png(&crate::render::plan(&s.model, level, 800, 800)).unwrap();
        let pm = tiny_skia::Pixmap::decode_png(&png).unwrap();
        pm.pixels().iter().map(|p| p.demultiply()).filter(|p| is(p.red(), p.green(), p.blue())).count()
    };
    // A mass's own line is a paler blue, 80 apart.
    let blue = |r: u8, _: u8, b: u8| b > r.saturating_add(90);
    let green = |r: u8, g: u8, b: u8| g > r.saturating_add(90) && g > b.saturating_add(90);
    let (water, park) = (count(&s, blue), count(&s, green));
    assert!(water > 100 && park > 50, "{water} {park}");
    let id = imports(&s)[0];
    run(&mut s, "cad_layers", json!({"id": id, "hide": ["water"]}));
    assert_eq!((count(&s, blue), count(&s, green)), (0, park), "a class is hidden as a layer is");
}
