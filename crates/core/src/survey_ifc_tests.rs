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
