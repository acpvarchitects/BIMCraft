//! The Decay Summary measures classified survey areas on live, exposed Parts.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::model::{Element, Id};

const NAME: &str = "Decay Summary";

fn run(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn wall(s: &mut Session, y: i32, arc: Option<i32>) -> Id {
    run(s, "wall", json!({"points": [[0, y], [4000, y]], "height": 3000, "arc": arc}))["ids"][0].as_u64().unwrap()
}

fn parts(s: &mut Session, host: Id) -> Id {
    run(s, "create_parts", json!({"id": host}))["ids"][0].as_u64().unwrap()
}

fn observation(s: &mut Session, host: Id, attrs: Value) -> Id {
    let mut params = json!({"host": host, "face": "exterior", "outline": [[1000, 500], [2000, 500], [2000, 1500], [1000, 1500]]});
    params.as_object_mut().unwrap().extend(attrs.as_object().unwrap().clone());
    run(s, "survey_area", params)["id"].as_u64().unwrap()
}

fn starter(s: &mut Session) -> Value {
    run(s, "schedule", json!({"starter": "decay-summary"}))
}

fn summary(s: &mut Session) -> Value {
    run(s, "schedule", json!({"name": NAME}))
}

fn quantities(row: &Value, area: f64, volume: Option<f64>, count: f64) {
    let near = |cell: &Value, want: f64| {
        assert!(cell.as_f64().is_some_and(|got| (got - want).abs() < 1e-8), "expected {want}, got {cell} in {row}");
    };
    near(&row[2], area);
    if let Some(volume) = volume {
        near(&row[3], volume);
    } else {
        assert_eq!(row[3], Value::Null, "unknown volume in {row}");
    }
    near(&row[4], count);
}

fn group(table: &Value, condition: &str, severity: Option<u8>, ids: &[Id], area: f64, volume: Option<f64>) {
    let rows = table["rows"].as_array().unwrap();
    let (index, row) = rows
        .iter()
        .enumerate()
        .find(|(_, r)| {
            r[0] == condition
                && match severity {
                    Some(severity) => r[1].as_f64() == Some(f64::from(severity)),
                    None => r[1].is_null(),
                }
        })
        .unwrap_or_else(|| panic!("missing group {condition} with severity {severity:?} in {table}"));
    quantities(row, area, volume, ids.len() as f64);
    let mut got: Vec<Id> = serde_json::from_value(table["elements"][index].clone()).unwrap();
    got.sort_unstable();
    let mut want = ids.to_vec();
    want.sort_unstable();
    assert_eq!(got, want, "the group selects its survey observations");
}

#[test]
fn decay_summary_groups_observations_and_preserves_unknowns_when_reopened() {
    let mut s = Session::new();
    let host = wall(&mut s, 0, None);
    parts(&mut s, host);
    let measured = observation(&mut s, host, json!({"condition": "crust", "severity": 2, "depth": 8}));
    let unknown = observation(&mut s, host, json!({"condition": "crust", "severity": 2}));
    let ungraded = observation(&mut s, host, json!({"condition": "crust", "depth": 5}));
    let other = observation(&mut s, host, json!({"condition": "erosion", "severity": 2, "depth": 12}));

    let table = starter(&mut s);
    assert_eq!(table["name"], NAME);
    assert_eq!(table["category"], "surveydecay");
    assert_eq!(table["columns"], json!(["Condition", "Severity", "Area (m²)", "Estimated Volume (m³)", "Count"]));
    assert_eq!(table["rows"].as_array().unwrap().len(), 3);
    group(&table, "Crust", Some(2), &[measured, unknown], 2.0, None);
    group(&table, "Crust", None, &[ungraded], 1.0, Some(0.005));
    group(&table, "Erosion", Some(2), &[other], 1.0, Some(0.012));
    assert_eq!((&table["totals"][0], &table["totals"][1]), (&Value::Null, &Value::Null));
    quantities(&table["totals"], 4.0, None, 4.0);

    let id = table["id"].as_u64().unwrap();
    assert!(matches!(s.model.elements.get(id), Some(Element::Schedule(sc)) if sc.grouped));
    assert_eq!(starter(&mut s), table);
    assert_eq!(summary(&mut s), table);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("survey.bimcraft");
    run(&mut s, "save", json!({"path": path}));
    let mut reopened = Session::new();
    run(&mut reopened, "open", json!({"path": path}));
    assert_eq!(starter(&mut reopened), table);
    assert_eq!(reopened.model.elements.iter().filter(|(_, el)| matches!(el, Element::Schedule(_))).count(), 1);

    run(&mut reopened, "survey_area", json!({"id": unknown, "severity": 4, "depth": 10}));
    let updated = summary(&mut reopened);
    assert_eq!(updated["id"], id);
    assert_eq!(updated["rows"].as_array().unwrap().len(), 4);
    group(&updated, "Crust", Some(2), &[measured], 1.0, Some(0.008));
    group(&updated, "Crust", Some(4), &[unknown], 1.0, Some(0.010));
    quantities(&updated["totals"], 4.0, Some(0.035), 4.0);
}

#[test]
fn decay_summary_counts_the_covered_surface_once_and_skips_unmeasurable_observations() {
    let mut s = Session::new();
    let host = wall(&mut s, 0, None);
    let finish = parts(&mut s, host);
    let measured = observation(
        &mut s,
        host,
        json!({"condition": "crust", "depth": 8, "holes": [[[1150, 750], [1250, 750], [1250, 1250], [1150, 1250]]]}),
    );
    observation(&mut s, host, json!({"condition": "crack", "item": "stone", "depth": 8}));
    observation(&mut s, host, json!({"depth": 8}));
    let bare = wall(&mut s, 4000, None);
    observation(&mut s, bare, json!({"condition": "detachment"}));
    let curved = wall(&mut s, 8000, Some(90));
    parts(&mut s, curved);
    let unsupported = observation(&mut s, curved, json!({"condition": "erosion", "depth": 8}));

    let table = starter(&mut s);
    assert_eq!(table["rows"].as_array().unwrap().len(), 1);
    group(&table, "Crust", None, &[measured], 0.95, Some(0.0076));
    let notes = table["notes"].to_string();
    assert!(notes.contains(&unsupported.to_string()) && notes.contains("curved"), "{table}");

    // The survey hole removes 0.05 m² west of a 100 mm joint that removes another 0.10 m².
    let split = run(
        &mut s,
        "divide_parts",
        json!({"id": finish, "cuts": [{"cut": {"plane": {"point": [1500, 0, 0], "normal": [1, 0, 0]}}, "gap": 100}]}),
    );
    group(&summary(&mut s), "Crust", None, &[measured], 0.85, Some(0.0068));

    let pieces = split["pieces"].as_array().unwrap();
    let east = pieces.iter().find(|p| p["key"] == "0.front.0").unwrap()["id"].as_u64().unwrap();
    let west = pieces.iter().find(|p| p["key"] == "0.back.0").unwrap()["id"].as_u64().unwrap();
    run(&mut s, "part", json!({"id": east, "excluded": true}));
    let table = summary(&mut s);
    group(&table, "Crust", None, &[measured], 0.40, Some(0.0032));
    quantities(&table["totals"], 0.40, Some(0.0032), 1.0);
    run(&mut s, "part", json!({"id": west, "excluded": true}));
    let table = summary(&mut s);
    assert_eq!(table["rows"], json!([]));
    assert_eq!(table["elements"], json!([]));
}

#[test]
fn decay_summary_exports_quantities_and_blanks_to_csv_and_xlsx() {
    let mut s = Session::new();
    let host = wall(&mut s, 0, None);
    parts(&mut s, host);
    observation(&mut s, host, json!({"condition": "crust"}));
    observation(&mut s, host, json!({"condition": "erosion", "severity": 2, "depth": 8}));
    starter(&mut s);

    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("decay.csv");
    let xlsx = dir.path().join("decay.xlsx");
    run(&mut s, "schedule", json!({"name": NAME, "path": csv}));
    run(&mut s, "schedule", json!({"name": NAME, "path": xlsx}));
    let csv = std::fs::read_to_string(csv).unwrap();
    assert_eq!(
        csv,
        "Condition,Severity,Area (m²),Estimated Volume (m³),Count\n\
         Crust,,1.0,,1.0\n\
         Erosion,2,1.0,0.008,1.0\n\
         ,,2.0,,2.0\n"
    );

    let workbook = crate::xlsx::unzip(&std::fs::read(xlsx).unwrap());
    assert!(workbook["xl/workbook.xml"].contains(r#"name="Decay Summary""#));
    let sheet = &workbook["xl/worksheets/sheet1.xml"];
    assert!(sheet.contains(r#"<c r="D3"><v>0.008</v></c>"#), "{sheet}");
    assert!(sheet.contains(r#"<c r="C4" s="1"><v>2</v></c>"#), "{sheet}");
    for blank in ["B2", "D2", "D4"] {
        assert!(!sheet.contains(&format!(r#"<c r="{blank}""#)), "{blank} in {sheet}");
    }
}

#[test]
fn decay_summary_distinguishes_numeric_condition_names_and_leaves_existing_parameters_available() {
    let mut s = Session::new();
    let host = wall(&mut s, 0, None);
    parts(&mut s, host);
    let scheme = "Decay Summary (Parts)";
    let first = observation(&mut s, host, json!({"condition":{"custom":"01"},"severity":1,"depth":8}));
    let second = observation(&mut s, host, json!({"condition":{"custom":"1"},"severity":1,"depth":4}));
    run(&mut s, "colour_fill", json!({"view":"{3D}","by":scheme,"legend":true}));
    run(&mut s, "parameter", json!({"name":"Decay Summary","kind":"text","categories":["surveyarea"]}));
    let legend = run(&mut s, "colour_fill", json!({"view":"{3D}"}));
    assert_eq!(legend["rows"].as_array().unwrap().len(), 2);
    assert_eq!(legend["estimated_m3"], 0.012);
    let plain = run(&mut s, "colour_fill", json!({"view":"{3D}","by":"Decay Summary"}));
    assert!(plain.get("estimated_m3").is_none());
    let table = starter(&mut s);
    assert_eq!(table["rows"].as_array().unwrap().len(), 2);
    group(&table, "01", Some(1), &[first], 1.0, Some(0.008));
    group(&table, "1", Some(1), &[second], 1.0, Some(0.004));
}

#[test]
fn decay_summary_respects_an_existing_view_name_and_reuses_the_numbered_starter() {
    let mut s = Session::new();
    let walls = run(&mut s, "schedule", json!({"name": NAME, "category":"wall"}));
    let made = starter(&mut s);
    assert_eq!(made["name"], "Decay Summary 2");
    assert_eq!(made["category"], "surveydecay");
    assert_eq!(starter(&mut s), made);
    assert_eq!(summary(&mut s), walls);
}

#[test]
fn decay_summary_accepts_a_swatch_for_a_full_length_custom_condition() {
    let mut s = Session::new();
    let host = wall(&mut s, 0, None);
    parts(&mut s, host);
    let condition = "x".repeat(crate::model::MAX_TEXT);
    observation(&mut s, host, json!({"condition":{"custom":condition},"severity":3,"depth":8}));
    let scheme = run(&mut s, "colour_fill", json!({"view":"{3D}","by":"Decay Summary (Parts)","legend":true}));
    let key = scheme["rows"][0]["value"].as_str().unwrap();
    let custom = run(&mut s, "colour_fill", json!({"view":"{3D}","colors":{(key): [33,44,55]}}));
    assert_eq!(custom["rows"][0]["color"], json!([33, 44, 55]));
}

#[test]
fn decay_summary_opens_the_saved_schedule_after_changing_project_language() {
    let mut s = Session::new();
    run(&mut s, "language", json!({"code":"uk"}));
    let made = starter(&mut s);
    assert_eq!(made["name"], "Зведення пошкоджень");
    let edited = run(&mut s, "schedule", json!({"name":made["name"], "fields":["Condition","Count"]}));
    run(&mut s, "language", json!({"code":"en"}));
    assert_eq!(starter(&mut s), edited);
    assert_eq!(s.model.lookup().rare("schedule").count(), 1);
}
