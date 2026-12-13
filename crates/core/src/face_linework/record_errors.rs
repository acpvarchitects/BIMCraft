use crate::engine::Session;
use serde_json::{Value, json};

fn record_error(curves: Value, arc: f64) -> String {
    let mut s = Session::new();
    let wall = s.execute("wall", &json!({"points": [[0, 0], [4000, 0]], "height": 3000, "arc": arc})).unwrap()["ids"][0].as_u64().unwrap();
    let source =
        s.execute("face_linework", &json!({"host": wall, "face": "exterior", "style": "Thin Lines", "curves": curves})).unwrap()["id"]
            .as_u64()
            .unwrap();
    let before = s.model.clone();
    let history = s.history().len();
    let error = s.execute("survey_area", &json!({"from_linework": source, "item": "Stone"})).unwrap_err();
    assert_eq!(s.model, before);
    assert_eq!(s.history().len(), history);
    error
}

fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Value {
    json!({"points": [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], "closed": true})
}

#[test]
fn open_strokes_and_two_millimetre_gaps_report_open_ends() {
    for curve in [
        json!({"start": [500, 300], "end": [1200, 300]}),
        json!({"points": [[100, 100], [1000, 100], [1000, 1000], [100, 1000], [100, 102]]}),
    ] {
        let error = record_error(json!([curve]), 0.0);
        assert!(error.contains("loop is open"), "{error}");
        assert!(!error.contains("shared joint networks"), "{error}");
    }
}

#[test]
fn duplicate_outlines_report_overlaps() {
    for top in [1000.0, 1000.4] {
        let error = record_error(json!([rectangle(100.0, 100.0, 1000.0, 1000.0), rectangle(100.0, 100.0, 1000.0, top)]), 0.0);
        assert!(error.contains("overlap"), "{error}");
        assert!(!error.contains("shared joint networks"), "{error}");
    }
}

#[test]
fn thin_outlines_report_short_edges() {
    let error = record_error(json!([rectangle(1000.0, 500.0, 1000.6, 1500.0)]), 0.0);
    assert!(error.contains("less than 1 mm apart"), "{error}");
    assert!(!error.contains("shared joint networks"), "{error}");
}

#[test]
fn open_ends_on_a_curved_wall_use_drawing_stations() {
    let error = record_error(json!([{"start": [1000, 500], "end": [2000, 1500]}]), 180.0);
    assert!(error.contains("[1000, 500]") && error.contains("[2000, 1500]"), "{error}");
}

#[test]
fn short_edges_on_a_curved_wall_use_drawing_stations() {
    let error = record_error(json!([rectangle(1000.0, 500.0, 1000.6, 1500.0)]), 180.0);
    assert!(error.contains("less than 1 mm apart, at [1000, 500]"), "{error}");
}

#[test]
fn outlines_meeting_at_a_corner_report_shared_joint_networks() {
    for arc in [0.0, 180.0] {
        let error = record_error(json!([rectangle(100.0, 100.0, 1000.0, 1000.0), rectangle(1000.0, 1000.0, 2000.0, 2000.0)]), arc);
        assert!(error.contains("shared joint networks") && error.contains("meet at [1000, 1000]"), "{error}");
    }
}

#[test]
fn crossings_on_a_curved_wall_use_drawing_stations() {
    let error = record_error(
        json!([
            {"start": [800, 300], "end": [1200, 700]},
            {"start": [800, 700], "end": [1200, 300]},
        ]),
        180.0,
    );
    assert!(error.contains("shared joint networks") && error.contains("intersect at [1000, 500]"), "{error}");
}
