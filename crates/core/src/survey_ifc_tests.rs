//! Survey areas and drawn items through IFC and back (`ifc.rs` writes them, `import/survey.rs` reads them): in IFC2x3, IFC4
//! and IFC4.3, the same areas on the same faces of the same hosts, with what the survey said of them; an area off its face
//! too; a file without `Outline`, rebuilt from the shape; and a file whose set says what an area may not hold.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::geom::P2;
use crate::ifc::{Origin, Schema, export_as};
use crate::import::{Imported, ifc};
use crate::model::{Element, Guid, Id, Model};
use crate::survey_area::{SurveyArea, SurveyKind};

const SCHEMAS: [Schema; 3] = [Schema::Ifc2x3, Schema::Ifc4, Schema::Ifc4x3];

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn first(v: &Value) -> Id {
    v["ids"].get(0).or(Some(&v["id"])).and_then(Value::as_u64).unwrap()
}

/// A wall with a window, a floor, a campaign, and on them: an area of crust over the window with a hole, a stone drawn on the
/// floor's top, and an area wholly past the wall's end, off its face: the areas' ids.
fn surveyed() -> (Session, [Id; 3]) {
    let mut s = Session::new();
    let wall = first(&run(&mut s, "wall", json!({"points": [[1000, 2000], [7000, 2000]], "height": 3000})));
    run(&mut s, "type", json!({"category": "window", "name": "Survey window", "width": 900, "height": 1200, "sill": 900}));
    run(&mut s, "window", json!({"wall": wall, "offset": 3000, "type": "Survey window"}));
    let floor = first(&run(&mut s, "floor", json!({"boundary": [[0, 3000], [6000, 3000], [6000, 8000], [0, 8000]]})));
    run(&mut s, "survey", json!({"name": "Courtyard", "date": "2026-04-15", "method": "thermography"}));
    run(&mut s, "survey", json!({"name": "Drone", "method": {"custom": "drone photogrammetry"}}));
    let crust = first(&run(
        &mut s,
        "survey_area",
        json!({
            "host": wall, "face": "exterior", "outline": [[1000, 500], [4000, 500], [4000, 2500], [1000, 2500]],
            "holes": [[[1200, 700], [1400, 700], [1400, 900], [1200, 900]]], "condition": "crust", "severity": 3,
            "description": "Black crust,\nthickest under the sill", "intervention": "Poultice", "depth": 5,
            "survey": "Courtyard", "photos": ["field/private.jpg"]
        }),
    ));
    let stone = first(&run(
        &mut s,
        "survey_area",
        json!({
            "host": floor, "face": "top", "outline": [[500, 3500], [1500, 3500], [1500, 4100], [500, 4100]], "item": "stone",
            "condition": {"custom": "Worn tread"}, "survey": "Drone"
        }),
    ));
    let off = first(&run(
        &mut s,
        "survey_area",
        json!({"host": wall, "face": "interior", "outline": [[9000, 500], [9500, 500], [9500, 900], [9000, 900]], "condition": "crack"}),
    ));
    run(&mut s, "parameter", json!({"name": "Mark", "kind": "text", "categories": ["surveyarea"]}));
    run(&mut s, "modify", json!({"id": crust, "params": {"Mark": "SA-01"}}));
    (s, [crust, stone, off])
}

fn areas(m: &Model) -> Vec<(Guid, &SurveyArea)> {
    m.elements
        .with_guids()
        .filter_map(|(_, g, e)| match e {
            Element::SurveyArea(a) => Some((g, a)),
            _ => None,
        })
        .collect()
}

fn near(a: &[P2], b: &[P2]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.dist(*q) <= 1.0)
}

/// The same ring, from any corner, either way round, within a millimetre.
fn same_ring(a: &[P2], b: &[P2]) -> bool {
    let n = a.len();
    n == b.len()
        && (0..n).any(|k| {
            let turned: Vec<P2> = (0..n).map(|i| a[(i + k) % n]).collect();
            let back: Vec<P2> = (0..n).map(|i| a[(k + n - i) % n]).collect();
            near(&turned, b) || near(&back, b)
        })
}

fn round_trip(s: &Session, schema: Schema) -> Imported {
    let file = export_as(&s.model, Origin::Internal, schema);
    ifc(file.as_bytes(), "back").unwrap_or_else(|e| panic!("{schema:?}: {e}"))
}

fn said_of<'a>(i: &'a Imported, what: &str) -> Vec<&'a String> {
    i.skipped.iter().filter(|n| n.contains(what)).collect()
}

fn crack_observations() -> (Session, [Id; 3]) {
    let mut s = Session::new();
    let wall = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000})));
    let records = [
        json!({"host": wall, "face": "exterior", "outline": [[500, 500], [800, 500], [800, 900]], "item": "Crack"}),
        json!({"host": wall, "face": "exterior", "outline": [[1500, 500], [1500, 1500]], "crack": {}}),
        json!({"host": wall, "face": "exterior", "outline": [[2000, 500], [2300, 500], [2300, 900]],
               "crack": {"width_mm": 0.25, "direction": "stepped", "evolution": "stable", "observed_on": "2026-01-02"}}),
    ];
    let ids = records.map(|record| first(&run(&mut s, "survey_area", record)));
    (s, ids)
}

/// The points of the single polyline in an annotation's shape, in its local placement.
fn crack_curve(file: &crate::step::File, guid: Guid) -> Vec<[f64; 3]> {
    use crate::step::V;
    fn one(values: &V) -> &V {
        let V::List(values) = values else { panic!("expected a list: {values:?}") };
        assert_eq!(values.len(), 1);
        &values[0]
    }
    let entity = |reference: &V| match reference {
        V::Ref(id) => &file.entities[id],
        _ => panic!("expected a reference: {reference:?}"),
    };
    let guid = V::Str(crate::ifc::compress(guid.as_u128()));
    let annotation = file.entities.values().find(|e| e.name == "IFCANNOTATION" && e.args[0] == guid).unwrap();
    let shape = entity(&annotation.args[6]);
    assert_eq!(shape.name, "IFCPRODUCTDEFINITIONSHAPE");
    let rep = entity(one(&shape.args[2]));
    assert_eq!(rep.name, "IFCSHAPEREPRESENTATION");
    assert_eq!(rep.args[1], V::Str("Annotation".into()));
    assert_eq!(rep.args[2], V::Str("Curve3D".into()));
    let line = entity(one(&rep.args[3]));
    assert_eq!(line.name, "IFCPOLYLINE");
    let V::List(points) = &line.args[0] else { panic!("no polyline points") };
    points
        .iter()
        .map(|reference| {
            let point = entity(reference);
            assert_eq!(point.name, "IFCCARTESIANPOINT");
            let V::List(coordinates) = &point.args[0] else { panic!("no coordinates") };
            assert_eq!(coordinates.len(), 3);
            std::array::from_fn(|i| match &coordinates[i] {
                V::Real(n) => *n,
                other => panic!("expected a coordinate: {other:?}"),
            })
        })
        .collect()
}

#[test]
fn ifc_open_cracks_round_trip_in_mm_and_metres_with_an_item_named_crack() {
    let (s, ids) = crack_observations();
    for schema in SCHEMAS {
        let file = export_as(&s.model, Origin::Internal, schema);
        assert_eq!(file.matches("IFCLABEL('OpenCrack')").count(), 2, "{schema:?}");
        for property in ["CrackWidth", "CrackDirection", "CrackEvolution", "ObservedOn"] {
            assert_eq!(file.matches(&format!("IFCPROPERTYSINGLEVALUE('{property}'")).count(), 1, "{schema:?}: {property}");
        }
        assert!(file.contains("IFCPOSITIVELENGTHMEASURE(0.25)"));
        let date = if schema == Schema::Ifc2x3 { "IFCIDENTIFIER('2026-01-02')" } else { "IFCDATE('2026-01-02')" };
        assert!(file.contains(date), "{schema:?}");
        assert!(file.contains("IFCQUANTITYLENGTH('Length',$,$,700."));
        assert!(file.contains("IFCQUANTITYLENGTH('Length',$,$,1000."));
        assert_eq!(file.matches("IFCQUANTITYLENGTH('Perimeter'").count(), 1);
        assert_eq!(file.matches("IFCQUANTITYAREA('NetArea'").count(), 1);
        let step = crate::step::parse(file.as_bytes()).unwrap();
        for (i, id) in ids[1..].iter().enumerate() {
            let points = crack_curve(&step, s.model.guid(*id));
            assert_eq!(points.len(), i + 2, "{schema:?}: {points:?}");
            assert_ne!(points.first(), points.last());
        }
        for file in [in_metres(&file), file] {
            let back = ifc(file.as_bytes(), "back").unwrap();
            assert!(notes(&back).is_empty(), "{schema:?}: {:?}", back.skipped);
            let got = areas(&back.model);
            assert_eq!(got.len(), 3, "{schema:?}");
            for id in ids {
                let (_, now) = got.iter().find(|(guid, _)| *guid == s.model.guid(id)).unwrap();
                let Some(Element::SurveyArea(was)) = s.model.elements.get(id) else { panic!() };
                assert_eq!(now.host, was.host);
                assert_eq!(now.face, was.face);
                assert_eq!(now.kind, was.kind);
                assert!(near(&now.outline, &was.outline));
            }
            back.model.check().unwrap();
        }
    }
}

#[test]
fn ifc_open_crack_curves_follow_curved_and_surveyed_wall_faces() {
    for curved in [true, false] {
        let mut s = Session::new();
        let wall_params = if curved {
            json!({"points": [[0, 0], [4000, 0]], "height": 3000, "arc": 90})
        } else {
            json!({"points": [[0, 0], [4000, 0]], "height": 3000})
        };
        let wall = first(&run(&mut s, "wall", wall_params));
        if !curved {
            run(&mut s, "add_wall_face_point", json!({"id": wall, "face": "exterior", "at": [2000, 1500], "z": 100}));
        }
        let path = [P2(1000.0, 1500.0), P2(3000.0, 1500.0)];
        let id = first(&run(&mut s, "survey_area", json!({"host": wall, "face": "exterior", "outline": path, "crack": {}})));
        let guid = s.model.guid(id);
        let face = crate::face::FaceId::Exterior;
        let chart = s.model.face_chart(s.model.guid(wall), face).unwrap();
        let length = chart.path_length(&path);
        let middle = chart.point(P2(2000.0, 1500.0));
        let dist = |a: [f64; 3], b: [f64; 3]| (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2]);
        for schema in SCHEMAS {
            let file = export_as(&s.model, Origin::Internal, schema);
            let step = crate::step::parse(file.as_bytes()).unwrap();
            let points = crack_curve(&step, guid);
            let (&start, &end) = (points.first().unwrap(), points.last().unwrap());
            assert!(dist(start, chart.point(path[0])) < 0.001 && dist(end, chart.point(path[1])) < 0.001);
            let chord_mid = std::array::from_fn(|i| (start[i] + end[i]) / 2.0);
            assert!(dist(middle, chord_mid) > 10.0, "the fixture must depart from a straight stroke");
            assert!(points.iter().any(|&p| dist(p, middle) < 0.001), "{schema:?}, curved={curved}: {points:?}");
            let polyline: f64 = points.windows(2).map(|p| dist(p[0], p[1])).sum();
            assert!(polyline > dist(start, end) && (polyline - length).abs() < 1.0, "{schema:?}, curved={curved}");

            let back = ifc(file.as_bytes(), "back").unwrap();
            assert!(notes(&back).is_empty(), "{schema:?}, curved={curved}: {:?}", back.skipped);
            let (_, now) = areas(&back.model).into_iter().find(|(g, _)| *g == guid).unwrap();
            assert!(matches!(now.kind, SurveyKind::Crack(_)));
            assert!(near(&now.outline, &path));
            let returned = back.model.face_chart(now.host, now.face).unwrap();
            assert!((returned.path_length(&now.outline) - length).abs() < 1.0);
        }
    }
}

#[test]
fn ifc_blank_optional_crack_properties_keep_the_observation() {
    let (s, ids) = crack_observations();
    let id = ids[2];
    let guid = s.model.guid(id);
    let Some(Element::SurveyArea(was)) = s.model.elements.get(id) else { panic!() };
    for schema in SCHEMAS {
        let file = export_as(&s.model, Origin::Internal, schema);
        let date = if schema == Schema::Ifc2x3 { "IFCIDENTIFIER" } else { "IFCDATE" };
        let dates = format!("{date}('2026-01-02')");
        let blank_date = format!("{date}('')");
        for (index, (written, unset)) in [
            ("IFCPOSITIVELENGTHMEASURE(0.25)", "$"),
            ("IFCTEXT('stepped')", "$"),
            ("IFCTEXT('stable')", "$"),
            (dates.as_str(), "$"),
            ("IFCTEXT('stepped')", "IFCTEXT('   ')"),
            ("IFCTEXT('stable')", "IFCTEXT('')"),
            (dates.as_str(), blank_date.as_str()),
        ]
        .into_iter()
        .enumerate()
        {
            assert!(file.contains(written), "{schema:?}: {written}");
            let modified = file.replacen(written, unset, 1);
            let back = ifc(modified.as_bytes(), "back").unwrap();
            assert!(notes(&back).is_empty(), "{schema:?}: {written} → {unset}, {:?}", back.skipped);
            let got = areas(&back.model);
            let (_, now) = got.into_iter().find(|(g, _)| *g == guid).unwrap();
            let mut expected = was.kind.clone();
            let SurveyKind::Crack(crack) = &mut expected else { panic!() };
            match index {
                0 => crack.width_mm = None,
                1 | 4 => crack.direction = None,
                2 | 5 => crack.evolution = None,
                _ => crack.observed_on = None,
            }
            assert_eq!(now.kind, expected, "{schema:?}: {written} → {unset}");
            assert_eq!(now.outline, was.outline);
        }
    }
}

#[test]
fn ifc_reports_legacy_project_parameters_reserved_for_crack_fields() {
    let (mut s, ids) = surveyed();
    let names = [
        ("Site Width", "Crack Width"),
        ("Site Direction", "Crack Direction"),
        ("Site Evolution", "Crack Evolution"),
        ("Site Date", "Observed On"),
        ("Site Length", "Crack Length"),
    ];
    for (old, _) in names {
        run(&mut s, "parameter", json!({"name": old, "kind": "number", "categories": ["surveyarea", "wall"]}));
    }
    let guid = s.model.guid(ids[0]);
    let Some(Element::SurveyArea(area)) = s.model.elements.get(ids[0]) else { panic!() };
    let host = area.host;
    let values: std::collections::BTreeMap<_, _> = names.into_iter().map(|(name, _)| (name, 7)).collect();
    run(&mut s, "modify", json!({"id": ids[0], "params": values}));
    let wall = s.model.elements.id(host).unwrap();
    run(&mut s, "modify", json!({"id": wall, "params": values}));
    for schema in SCHEMAS {
        let file = export_as(&s.model, Origin::Internal, schema);
        let original = ifc(file.as_bytes(), "back").unwrap();
        for (old, _) in names {
            assert_eq!(original.model.parameters[old].categories, ["surveyarea", "wall"]);
        }
        let renamed = names.into_iter().fold(file, |file, (old, reserved)| file.replace(&format!("'{old}'"), &format!("'{reserved}'")));
        let back = ifc(renamed.as_bytes(), "back").unwrap();
        let (_, area) = areas(&back.model).into_iter().find(|(g, _)| *g == guid).unwrap();
        assert_eq!(area.params["Mark"], json!("SA-01"));
        let wall_params = back.model.elements.get(host).unwrap().params().unwrap();
        for (_, name) in names {
            assert!(!area.params.contains_key(name), "{schema:?}: {name}");
            assert_eq!(back.model.parameters[name].categories, ["wall"]);
            assert_eq!(wall_params[name].as_f64(), Some(7.0));
            let warning = format!("project parameter `{name}` on survey areas was left out");
            assert_eq!(said_of(&back, &warning).len(), 1, "{schema:?}: {name}, {:?}", back.skipped);
        }
        back.model.check().unwrap();
    }
}

#[test]
fn ifc_invalid_crack_markers_data_and_outlines_are_reported_without_creating_areas() {
    let (s, ids) = crack_observations();
    let file = export_as(&s.model, Origin::Internal, Schema::Ifc4);
    for (from, to, warning, kept) in [
        ("IFCLABEL('OpenCrack')", "IFCLABEL('Unknown')", "ObservationType", 1),
        ("IFCTEXT('stepped')", "IFCINTEGER(5)", "its CrackDirection isn't text", 2),
        ("IFCPOSITIVELENGTHMEASURE(0.25)", "IFCPOSITIVELENGTHMEASURE(-0.25)", "crack width", 2),
        ("IFCDATE('2026-01-02')", "IFCDATE('2026-02-31')", "observed_on", 2),
        (r#"[2000.0,500.0],[2300.0,500.0],[2300.0,900.0]"#, r#"[2000.0,500.0],[2300.0,500.0],[2000.0,500.0]"#, "an open path", 2),
        ("'Outline'", "'Drawn'", "usable Outline", 0),
    ] {
        let broken = file.replace(from, to);
        let back = ifc(broken.as_bytes(), "back").unwrap();
        let got = areas(&back.model);
        // The unmarked item can still rebuild its own shape if its Outline is missing.
        assert_eq!(got.len(), kept.max(1), "{warning}: {:?}", back.skipped);
        assert!(got.iter().any(|(g, _)| *g == s.model.guid(ids[0])));
        assert_eq!(got.iter().filter(|(_, area)| matches!(area.kind, SurveyKind::Item(_))).count(), 1);
        assert!(!said_of(&back, warning).is_empty(), "{warning}: {:?}", back.skipped);
    }
}

#[test]
fn ifc_reports_ambiguous_legacy_cracks_and_keeps_shapeless_items_with_a_perimeter() {
    let mut s = Session::new();
    let wall = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000})));
    let item = first(&run(
        &mut s,
        "survey_area",
        json!({"host": wall, "face": "exterior", "outline": [[5000, 500], [5300, 500], [5300, 900]], "item": "Crack"}),
    ));
    let guid = s.model.guid(item);
    let ifc_guid = crate::ifc::compress(guid.as_u128());
    let drawn = r#""outline":[[5000.0,500.0],[5300.0,500.0],[5300.0,900.0]]"#;
    for schema in SCHEMAS {
        // A genuine off-face closed item has no shape and zero areas, but has a nonzero perimeter.
        let file = export_as(&s.model, Origin::Internal, schema);
        let back = ifc(file.as_bytes(), "back").unwrap();
        assert!(notes(&back).is_empty(), "{schema:?}: {:?}", back.skipped);
        let got = areas(&back.model);
        assert_eq!(got.len(), 1, "{schema:?}");
        assert_eq!(got[0].0, guid);
        assert_eq!(got[0].1.kind, SurveyKind::Item("Crack".into()));

        // The preview writer's legacy signature was no shape, Kind Crack and four zero quantities.
        assert!(file.contains(drawn));
        assert!(file.contains("IFCQUANTITYLENGTH('Perimeter',$,$,1200."));
        let legacy = file.replace("IFCQUANTITYLENGTH('Perimeter',$,$,1200.", "IFCQUANTITYLENGTH('Perimeter',$,$,0.");
        // A 2x3/4 annotation ends at Representation. Check the parsed slot, including the last argument.
        let step = crate::step::parse(legacy.as_bytes()).unwrap();
        let annotation =
            step.entities.values().find(|e| e.name == "IFCANNOTATION" && e.args[0] == crate::step::V::Str(ifc_guid.clone())).unwrap();
        assert_eq!(annotation.args[6], crate::step::V::Null);
        for path in [r#""outline":[[500.0,500.0],[500.0,1500.0]]"#, r#""outline":[[500.0,500.0],[800.0,500.0],[800.0,900.0]]"#] {
            let legacy = legacy.replace(drawn, path);
            let back = ifc(legacy.as_bytes(), "back").unwrap();
            assert!(areas(&back.model).is_empty(), "{schema:?}: {path}, {:?}", back.skipped);
            let messages = said_of(&back, "ambiguous legacy Crack annotation");
            assert_eq!(messages.len(), 1, "{schema:?}: {path}, {:?}", back.skipped);
            assert!(messages[0].contains(&ifc_guid));
        }
    }
}

#[test]
fn survey_areas_come_back_from_ifc_as_they_went_out() {
    let (s, ids) = surveyed();
    for schema in SCHEMAS {
        let back = round_trip(&s, schema);
        let m = &back.model;
        assert!(said_of(&back, "Survey Area").is_empty() && said_of(&back, "IFCANNOTATION").is_empty(), "{schema:?}: {:?}", back.skipped);
        assert_eq!(m.surveys, s.model.surveys, "{schema:?}: the campaigns come back");
        let got = areas(m);
        assert_eq!(got.len(), 3, "{schema:?}: {:?}", back.skipped);
        for id in ids {
            let guid = s.model.guid(id);
            let Some(Element::SurveyArea(was)) = s.model.elements.get(id) else { panic!() };
            let (_, now) = got.iter().find(|(g, _)| *g == guid).unwrap_or_else(|| panic!("{schema:?}: area {id} under its GUID"));
            // Its host is what its host came in as: the same GUID.
            assert_eq!(now.host, was.host, "{schema:?}");
            assert_eq!(now.face, was.face);
            assert_eq!(now.kind, was.kind);
            assert_eq!(now.condition, was.condition);
            assert_eq!(now.severity, was.severity);
            assert_eq!(now.description, was.description);
            assert_eq!(now.intervention, was.intervention);
            assert_eq!(now.depth, was.depth);
            assert_eq!(now.survey, was.survey);
            assert!(now.photos.is_empty(), "photos never come back");
            assert_eq!(now.params, was.params, "{schema:?}: its values of the project's parameters come back");
            assert!(same_ring(&now.outline, &was.outline), "{schema:?}: {:?} vs {:?}", now.outline, was.outline);
            assert_eq!(now.holes.len(), was.holes.len());
            for (h, w) in now.holes.iter().zip(&was.holes) {
                assert!(same_ring(h, w), "{schema:?}: {h:?} vs {w:?}");
            }
            // What it measures on its host as it came in is what it measured going out.
            let (a, b) = (m.survey_resolved(now), s.model.survey_resolved(was));
            assert!((a.area - b.area).abs() < 1.0 && (a.net - b.net).abs() < 1.0, "{schema:?}: {a:?} vs {b:?}");
            assert_eq!(a.conflict.is_some(), b.conflict.is_some(), "{schema:?}: the off-face record stays off its face");
        }
        assert_eq!(got.iter().filter(|(_, a)| matches!(&a.kind, SurveyKind::Item(c) if c == "stone")).count(), 1);
        m.check().unwrap();
    }
}

#[test]
fn a_file_without_outline_rebuilds_an_area_from_its_shape_and_says_so() {
    let mut s = Session::new();
    let wall = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    let area = first(&run(
        &mut s,
        "survey_area",
        json!({
            "host": wall, "face": "exterior", "outline": [[1000, 500], [3000, 500], [3000, 2000], [1000, 2000]],
            "holes": [[[1500, 1000], [2000, 1000], [2000, 1500], [1500, 1500]]], "condition": "crust"
        }),
    ));
    run(&mut s, "survey_area", json!({"host": wall, "face": "interior", "outline": [[9000, 500], [9500, 500], [9500, 900], [9000, 900]]}));
    for schema in SCHEMAS {
        let file = export_as(&s.model, Origin::Internal, schema).replace("'Outline'", "'Drawn'");
        let back = ifc(file.as_bytes(), "back").unwrap();
        let got = areas(&back.model);
        assert_eq!(got.len(), 1, "{schema:?}: the off-face record has no shape to rebuild: {:?}", back.skipped);
        let Some(Element::SurveyArea(was)) = s.model.elements.get(area) else { panic!() };
        let now = got[0].1;
        assert!(same_ring(&now.outline, &was.outline), "{schema:?}: {:?}", now.outline);
        assert_eq!(now.holes.len(), 1, "{schema:?}");
        assert!(same_ring(&now.holes[0], &was.holes[0]), "{schema:?}: {:?}", now.holes);
        assert_eq!(said_of(&back, "it has no Outline").len(), 1, "{schema:?}: {:?}", back.skipped);
        assert_eq!(said_of(&back, "it has no outline").len(), 1, "{schema:?}: {:?}", back.skipped);
    }
}

#[test]
fn what_an_area_may_not_hold_is_left_out_of_it_and_said() {
    let (s, ids) = surveyed();
    for schema in SCHEMAS {
        let file = export_as(&s.model, Origin::Internal, schema)
            .replace("IFCINTEGER(3)", "IFCINTEGER(9)")
            .replace("IFCLENGTHMEASURE(5.)", "IFCLENGTHMEASURE(-5.)")
            .replace("'2026-04-15'", "'15/04/2026'")
            .replace("IFCLABEL('top')", "IFCLABEL('north')");
        let back = ifc(file.as_bytes(), "back").unwrap();
        let got = areas(&back.model);
        assert_eq!(got.len(), 2, "{schema:?}: the stone on a face no one knows is left out: {:?}", back.skipped);
        assert_eq!(said_of(&back, "its face `north` isn't one BIMCraft knows").len(), 1, "{:?}", back.skipped);
        let crust = got.iter().find(|(g, _)| *g == s.model.guid(ids[0])).unwrap().1;
        assert_eq!((crust.severity, crust.depth), (None, None));
        assert_eq!(back.model.surveys["Courtyard"].date, "");
        for what in ["its severity 9 isn't 1 to 5", "its depth -5 mm isn't a length over 0", "isn't a day as YYYY-MM-DD"] {
            assert_eq!(said_of(&back, what).len(), 1, "{schema:?} {what}: {:?}", back.skipped);
        }
        back.model.check().unwrap();
    }
}

#[test]
fn an_area_whose_host_isnt_there_or_whose_outline_is_garbled_is_said() {
    let (s, _) = surveyed();
    for schema in SCHEMAS {
        let file = export_as(&s.model, Origin::Internal, schema);
        // With no assignment to a host, no area comes in, each said.
        let unhosted = file.replace("IFCRELASSIGNSTOPRODUCT(", "IFCRELASSIGNSTOGROUP(");
        let back = ifc(unhosted.as_bytes(), "back").unwrap();
        assert!(areas(&back.model).is_empty(), "{schema:?}");
        assert_eq!(said_of(&back, "it is assigned to no host").len(), 3, "{schema:?}: {:?}", back.skipped);
        // An Outline that isn't one: the shape is read instead, and the off-face record, with none, is left out.
        let garbled = garble_outlines(&file);
        let back = ifc(garbled.as_bytes(), "back").unwrap();
        assert_eq!(areas(&back.model).len(), 2, "{schema:?}: {:?}", back.skipped);
        assert_eq!(said_of(&back, "its Outline isn't an outline and holes").len(), 3, "{schema:?}: {:?}", back.skipped);
        assert_eq!(said_of(&back, "it has no outline").len(), 1, "{schema:?}: {:?}", back.skipped);
        // A measure in the file that isn't what the area measures is said, and the area kept.
        let tampered = tamper_net_area(&file);
        let back = ifc(tampered.as_bytes(), "back").unwrap();
        assert_eq!(areas(&back.model).len(), 3);
        assert_eq!(said_of(&back, "its NetArea in the file is").len(), 1, "{schema:?}: {:?}", back.skipped);
    }
}

/// `file` with each `Outline`'s JSON made a word.
fn garble_outlines(file: &str) -> String {
    file.lines()
        .map(|l| match l.find("'Outline',") {
            Some(at) => {
                let start = l[at..].find("IFCTEXT('").map(|k| at + k + "IFCTEXT('".len()).unwrap();
                let end = start + l[start..].find("')").unwrap();
                format!("{}garbled{}", &l[..start], &l[end..])
            }
            None => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `file` with the first survey area's `NetArea` nine units more, its digits led by a 9.
fn tamper_net_area(file: &str) -> String {
    let set = file.lines().find(|l| l.contains("'BIMCraft_SurveyAreaQuantities'")).unwrap();
    let members: Vec<String> = set.rsplit_once(",(").unwrap().1.trim_end_matches(");").split(',').map(String::from).collect();
    let net =
        file.lines().find(|l| l.contains("IFCQUANTITYAREA('NetArea'") && members.iter().any(|m| l.starts_with(&format!("{m}=")))).unwrap();
    file.replacen(net, &net.replace("IFCQUANTITYAREA('NetArea',$,$,", "IFCQUANTITYAREA('NetArea',$,$,9"), 1)
}

/// The annotations' notes in what the import left out.
fn notes(i: &Imported) -> Vec<&String> {
    said_of(i, "IFCANNOTATION")
}

#[test]
fn an_outline_away_from_its_shape_or_one_an_area_may_not_have_is_said() {
    let (s, ids) = surveyed();
    let drawn = r#""outline":[[1000.0,500.0],[4000.0,500.0],[4000.0,2500.0],[1000.0,2500.0]]"#;
    for schema in SCHEMAS {
        let file = export_as(&s.model, Origin::Internal, schema);
        assert!(file.contains(drawn));
        // Moved 100 mm along the wall, the same area: kept, and said.
        let moved = file.replace(drawn, r#""outline":[[1100.0,500.0],[4100.0,500.0],[4100.0,2500.0],[1100.0,2500.0]]"#);
        let back = ifc(moved.as_bytes(), "back").unwrap();
        let crust = areas(&back.model).into_iter().find(|(g, _)| *g == s.model.guid(ids[0])).unwrap().1.clone();
        assert_eq!(crust.outline[0], P2(1100.0, 500.0), "{schema:?}: the outline is kept");
        assert_eq!(said_of(&back, "mm from its shape in the file").len(), 1, "{schema:?}: {:?}", back.skipped);
        // Its hole dropped: each corner lies in the other's patch, but not as much area; kept, and said.
        let hole = r#""holes":[[[1200.0,700.0],[1400.0,700.0],[1400.0,900.0],[1200.0,900.0]]]"#;
        assert!(file.contains(hole));
        let back = ifc(file.replace(hole, r#""holes":[]"#).as_bytes(), "back").unwrap();
        let crust = areas(&back.model).into_iter().find(|(g, _)| *g == s.model.guid(ids[0])).unwrap().1.clone();
        assert!(crust.holes.is_empty(), "{schema:?}: the outline is kept");
        assert_eq!(said_of(&back, "mm from its shape in the file").len(), 1, "{schema:?}: {:?}", back.skipped);
        // Crossing itself: the shape's outline instead, and said.
        let crossed = file.replace(drawn, r#""outline":[[1000.0,500.0],[4000.0,2500.0],[4000.0,500.0],[1000.0,2500.0]]"#);
        let back = ifc(crossed.as_bytes(), "back").unwrap();
        assert_eq!(areas(&back.model).len(), 3, "{schema:?}: {:?}", back.skipped);
        assert_eq!(said_of(&back, "its Outline isn't one an area may have").len(), 1, "{schema:?}: {:?}", back.skipped);
        assert_eq!(said_of(&back, "so: its outline is its shape on the face").len(), 1, "{schema:?}: {:?}", back.skipped);
        assert!(said_of(&back, "it has no Outline").is_empty(), "{schema:?}: {:?}", back.skipped);
        back.model.check().unwrap();
    }
}

/// `file` with the body of the product whose GlobalId is `guid` taken away.
fn without_body(file: &str, guid: &str) -> String {
    let line = file.lines().find(|l| l.contains(&format!("('{guid}',")) && !l.contains("IFCREL")).unwrap();
    let (head, args) = line.split_once('(').unwrap();
    let mut depth = 0;
    let mut parts = vec![String::new()];
    for ch in args.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(String::new());
                continue;
            }
            _ => {}
        }
        parts.last_mut().unwrap().push(ch);
    }
    parts[6] = "$".into();
    file.replacen(line, &format!("{head}({}", parts.join(",")), 1)
}

#[test]
fn an_area_whose_host_didnt_come_in_is_left_out_and_said() {
    let (s, ids) = surveyed();
    let Some(Element::SurveyArea(crust)) = s.model.elements.get(ids[0]) else { panic!() };
    let wall = crate::ifc::compress(crust.host.as_u128());
    for schema in SCHEMAS {
        let file = without_body(&export_as(&s.model, Origin::Internal, schema), &wall);
        let back = ifc(file.as_bytes(), "back").unwrap();
        // The crust and the area off the wall's other face; the stone on the floor comes in.
        assert_eq!(areas(&back.model).len(), 1, "{schema:?}: {:?}", back.skipped);
        assert_eq!(said_of(&back, "didn't come in").len(), 2, "{schema:?}: {:?}", back.skipped);
        assert!(notes(&back).iter().all(|n| n.contains(" 0") || n.contains("IFCANNOTATION #")), "named by GlobalId: {:?}", notes(&back));
        back.model.check().unwrap();
    }
}

#[test]
fn a_tops_area_comes_back_on_it_from_a_file_at_another_origin() {
    let (mut s, ids) = surveyed();
    run(&mut s, "survey_area", json!({"id": ids[1], "holes": [[[700, 3700], [900, 3700], [900, 3900], [700, 3900]]]}));
    run(&mut s, "georeference", json!({"crs": "EPSG:31983"}));
    run(
        &mut s,
        "location",
        json!({"name": "Internal", "east": 333_317_911.294, "north": 7_394_644_036.688, "elevation": 760_000.0, "angle": 10.0}),
    );
    run(&mut s, "coordinates", json!({"base": [1000.0, 2000.0, 0.0], "survey": [3000.0, -1000.0, 0.0]}));
    for at in [Origin::Internal, Origin::Base, Origin::Survey, Origin::Shared] {
        for schema in SCHEMAS {
            let file = export_as(&s.model, at, schema);
            let back = ifc(file.as_bytes(), "back").unwrap();
            assert!(notes(&back).is_empty(), "{at:?} {schema:?}: {:?}", notes(&back));
            let m = &back.model;
            for id in ids {
                let Some(Element::SurveyArea(was)) = s.model.elements.get(id) else { panic!() };
                let (_, now) = areas(m).into_iter().find(|(g, _)| *g == s.model.guid(id)).unwrap();
                assert!(same_ring(&now.outline, &was.outline), "{at:?} {schema:?}: {:?} vs {:?}", now.outline, was.outline);
                assert_eq!(now.holes.len(), was.holes.len(), "{at:?} {schema:?}");
                for (got, want) in now.holes.iter().zip(&was.holes) {
                    assert!(same_ring(got, want), "{at:?} {schema:?}: {got:?} vs {want:?}");
                }
                let (a, b) = (m.survey_resolved(now), s.model.survey_resolved(was));
                assert!((a.area - b.area).abs() < 1.0 && (a.net - b.net).abs() < 1.0, "{at:?} {schema:?}: {a:?} vs {b:?}");
                assert_eq!(a.conflict.is_some(), b.conflict.is_some(), "{at:?} {schema:?}: {:?}", a.conflict);
            }
        }
    }
}

/// An arc wall, a round column, a roof and a floor's underside, each with an area: across where the column's u starts again,
/// along the arc, on the roof's top and the floor's bottom.
fn curved() -> (Session, [Id; 4]) {
    let mut s = Session::new();
    let arc = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 90, "height": 3000})));
    let column = first(&run(&mut s, "column", json!({"at": [8000, 3000], "type": "Round 300", "height": 2500})));
    let roof = first(&run(&mut s, "roof", json!({"boundary": [[10000, 0], [16000, 0], [16000, 5000], [10000, 5000]]})));
    let floor = first(&run(&mut s, "floor", json!({"boundary": [[0, 6000], [6000, 6000], [6000, 10000], [0, 10000]]})));
    let area = |s: &mut Session, host: Id, face: Value, outline: Value| {
        first(&run(s, "survey_area", json!({"host": host, "face": face, "outline": outline, "condition": "crust"})))
    };
    let ids = [
        area(&mut s, arc, json!("exterior"), json!([[500, 500], [2500, 500], [2500, 2000], [500, 2000]])),
        area(&mut s, column, json!({"side": 0}), json!([[-200, 500], [200, 500], [200, 1500], [-200, 1500]])),
        area(&mut s, roof, json!("top"), json!([[11000, 1000], [13000, 1000], [13000, 3000], [11000, 3000]])),
        area(&mut s, floor, json!("bottom"), json!([[1000, 7000], [3000, 7000], [3000, 9000], [1000, 9000]])),
    ];
    (s, ids)
}

#[test]
fn areas_on_an_arc_a_round_column_a_roof_and_an_underside_come_back() {
    let (s, ids) = curved();
    for schema in SCHEMAS {
        for strip in [false, true] {
            let mut file = export_as(&s.model, Origin::Internal, schema);
            if strip {
                file = file.replace("'Outline'", "'Drawn'");
            }
            let back = ifc(file.as_bytes(), "back").unwrap_or_else(|e| panic!("{schema:?}: {e}"));
            let m = &back.model;
            for id in ids {
                let Some(Element::SurveyArea(was)) = s.model.elements.get(id) else { panic!() };
                let Some((_, now)) = areas(m).into_iter().find(|(g, _)| *g == s.model.guid(id)) else {
                    panic!("{schema:?} {} without Outline {strip}: {:?}", was.face.name(), back.skipped)
                };
                let (a, b) = (m.survey_resolved(now), s.model.survey_resolved(was));
                // Rebuilt from chords, an arc's area comes back as the chords': within a thousandth.
                let near = |x: f64, y: f64| (x - y).abs() <= 1.0f64.max(y * 1e-3);
                assert!(near(a.net, b.net), "{schema:?} {} without Outline {strip}: {} vs {}", was.face.name(), a.net, b.net);
                if !strip {
                    assert!(same_ring(&now.outline, &was.outline), "{schema:?}: {:?} vs {:?}", now.outline, was.outline);
                }
            }
            let quiet: Vec<_> = notes(&back).into_iter().filter(|n| !n.contains("it has no Outline")).collect();
            assert!(quiet.is_empty(), "{schema:?} without Outline {strip}: {quiet:?}");
            m.check().unwrap();
        }
    }
}

/// `file`, all in millimetres, with its lengths in metres: its unit, its points, its extrusions, its storeys' heights, its
/// lengths' quantities and properties, and each `Outline`.
fn in_metres(file: &str) -> String {
    const LENGTHS: [&str; 8] = [
        "IFCCARTESIANPOINT(",
        "IFCCARTESIANPOINTLIST3D(",
        "IFCEXTRUDEDAREASOLID(",
        "IFCBUILDINGSTOREY(",
        "IFCQUANTITYLENGTH(",
        "IFCLENGTHMEASURE(",
        "IFCPOSITIVELENGTHMEASURE(",
        "'Outline',",
    ];
    let scaled = |l: &str| {
        let (mut out, chars): (String, Vec<char>) = (String::new(), l.chars().collect());
        let mut i = 0;
        while i < chars.len() {
            let before = i.checked_sub(1).and_then(|k| chars.get(k)).copied().unwrap_or(' ');
            let starts = chars[i].is_ascii_digit() || (chars[i] == '-' && chars.get(i + 1).is_some_and(char::is_ascii_digit));
            if starts && !(before.is_alphanumeric() || before == '#' || before == '_') {
                let from = i;
                i += 1;
                while i < chars.len() && (chars[i].is_ascii_digit() || matches!(chars[i], '.' | 'E' | 'e' | '+')) {
                    i += 1;
                }
                let token: String = chars[from..i].iter().collect();
                match token.parse::<f64>() {
                    Ok(x) if token.contains('.') => out.push_str(&format!("{:?}", x / 1000.0)),
                    _ => out.push_str(&token),
                }
            } else {
                out.push(chars[i]);
                i += 1;
            }
        }
        out
    };
    file.lines()
        .map(|l| {
            if l.contains(".LENGTHUNIT.,.MILLI.,.METRE.") {
                l.replace(".LENGTHUNIT.,.MILLI.,.METRE.", ".LENGTHUNIT.,$,.METRE.")
            } else if LENGTHS.iter().any(|k| l.contains(k)) {
                scaled(l)
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn an_area_comes_back_the_same_from_a_file_in_metres() {
    let mut s = Session::new();
    let wall = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    let area = first(&run(
        &mut s,
        "survey_area",
        json!({
            "host": wall, "face": "exterior", "outline": [[1000, 500], [3000, 500], [3000, 2000], [1000, 2000]],
            "holes": [[[1500, 1000], [2000, 1000], [2000, 1500], [1500, 1500]]], "depth": 5
        }),
    ));
    let Some(Element::SurveyArea(was)) = s.model.elements.get(area) else { panic!() };
    for schema in SCHEMAS {
        let metres = in_metres(&export_as(&s.model, Origin::Internal, schema));
        assert!(metres.contains(".LENGTHUNIT.,$,.METRE.") && metres.contains("[1.0,0.5]"), "{schema:?}");
        let back = ifc(metres.as_bytes(), "back").unwrap();
        assert!(notes(&back).is_empty(), "{schema:?}: {:?}", notes(&back));
        let got = areas(&back.model);
        let now = got.first().unwrap_or_else(|| panic!("{schema:?}: {:?}", back.skipped)).1;
        assert!(same_ring(&now.outline, &was.outline) && same_ring(&now.holes[0], &was.holes[0]), "{schema:?}: {now:?}");
        assert_eq!(now.depth, was.depth);
    }
}
