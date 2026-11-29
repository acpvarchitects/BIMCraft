//! W1a: door and window linings can be constrained to the faces of the wall they occupy.
use serde_json::{Value, json};

use crate::engine::Session;
use crate::model::Model;

const EXTERIOR: &str = "9e3c0a10-1f0b-4d8c-8a5e-0000000000a4";
const INTERIOR: &str = "9e3c0a10-1f0b-4d8c-8a5e-0000000000a5";
const CENTER: &str = "9e3c0a10-1f0b-4d8c-8a5e-0000000000a2";
const OUTER_LINING: &str = "22222222-2222-4222-8222-000000000001";
const INNER_LINING: &str = "22222222-2222-4222-8222-000000000002";

fn lined_door() -> Value {
    let lining = |guid, start, end| {
        json!({
            "guid": guid, "host": {"plane": CENTER}, "from": start, "to": end,
            "profile": [[-450, 0], [-400, 0], [-400, 2100], [-450, 2100]],
        })
    };
    let face_lock = |plane, form, end| {
        json!({
            "refs": [{"plane": plane}, {"form": form, "end": end}], "view": "plan", "at": [0, 0, 0],
            "alignment": true, "locked": [{"segment": 0, "length": 0}],
        })
    };
    let thickness = |form| {
        json!({
            "refs": [{"form": form, "end": "start"}, {"form": form, "end": "end"}], "view": "plan",
            "at": [0, 0, 0], "locked": [{"segment": 0, "length": 40}],
        })
    };
    json!({
        "name": "Lined Door", "category": "door", "types": {"A": {}},
        "parameters": [{"name": "Width", "value": 900}, {"name": "Height", "value": 2100}],
        "forms": [lining(OUTER_LINING, -100, -60), lining(INNER_LINING, 60, 100)],
        "dimensions": [face_lock(EXTERIOR, OUTER_LINING, "start"), thickness(OUTER_LINING),
                       face_lock(INTERIOR, INNER_LINING, "end"), thickness(INNER_LINING)]
    })
}

#[test]
fn a_lining_locked_to_a_wall_face_follows_the_wall_thickness() {
    let mut session = Session::new();
    session.execute("family", &lined_door()).unwrap();
    let family = &session.model.families["Lined Door"];
    for wall in [100.0, 200.0, 300.0] {
        let values = family.values_in("A", &Default::default(), wall).unwrap();
        let pieces = family.pieces(&values).unwrap();
        for (index, bounds) in [[wall / 2.0 - 40.0, wall / 2.0], [-wall / 2.0, -wall / 2.0 + 40.0]].into_iter().enumerate() {
            let guid = family.forms[index].guid;
            let ys = pieces.iter().filter(|piece| piece.form == guid).flat_map(|p| p.tris.iter().flatten().map(|v| v[1]));
            let lo = ys.clone().fold(f64::INFINITY, f64::min);
            let hi = ys.fold(f64::NEG_INFINITY, f64::max);
            assert!((lo - bounds[0]).abs() < 1e-6 && (hi - bounds[1]).abs() < 1e-6, "wall {wall}, form {index}: [{lo}, {hi}]");
        }
    }
}

#[test]
fn the_project_reader_keeps_both_host_face_locks_and_both_lining_thicknesses() {
    let mut session = Session::new();
    let mut explicit = lined_door();
    let ref_plane = |guid, y| json!({"guid":guid, "start":[-1000,y,0], "end":[1000,y,0], "up":[0,0,1]});
    explicit["ref_planes"] = json!([ref_plane(EXTERIOR, 100), ref_plane(INTERIOR, -100)]);
    session.execute("family", &explicit).unwrap();
    let mut file: Value = serde_json::from_str(&session.model.to_json().unwrap()).unwrap();
    let planes = file["families"]["Lined Door"]["planes"].as_array_mut().unwrap();
    let before = planes.len();
    planes.retain(|plane| !matches!(plane["guid"].as_str(), Some(EXTERIOR | INTERIOR)));
    assert_eq!(before - planes.len(), 2);
    let (opened, omitted) = Model::read(&file.to_string()).unwrap();
    assert!(omitted.is_empty(), "{omitted:?}");
    assert_eq!(opened.families["Lined Door"].dimensions, session.model.families["Lined Door"].dimensions);
}
