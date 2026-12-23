//! The shared Heritage fork writes a separate project format. Upstream numbers between
//! its base and its own format do not imply that this reader knows their schemas.

use crate::engine::Session;
use crate::memory::Budget;
use crate::model::{FORMAT, Model};
use serde_json::{Value, json};

fn project() -> Value {
    serde_json::from_str(&Session::new().model.to_json().unwrap()).unwrap()
}

#[test]
fn heritage_projects_save_as_the_fork_format() {
    let mut file = project();
    assert_eq!(file["format"], 10001);
    assert_eq!(FORMAT, 10001);
    let budget = Budget::none();
    for version in [21, 22, 10001] {
        file["format"] = json!(version);
        let text = file.to_string();
        let (raw, skipped) = Model::read_parts(&text, &budget).unwrap().unwrap();
        assert_eq!(raw.format, version);
        assert!(skipped.is_empty(), "{skipped:?}");
        for (opened, skipped) in [Model::read(&text).unwrap(), Model::read_whole(&text, &budget).unwrap()] {
            assert!(skipped.is_empty(), "{skipped:?}");
            let saved = opened.to_json().unwrap();
            assert_eq!(serde_json::from_str::<Value>(&saved).unwrap()["format"], 10001);
            assert_eq!(Model::from_json(&saved).unwrap(), opened);
        }
    }
}

#[test]
fn unrelated_project_formats_are_refused_before_decoding_elements() {
    let mut file = project();
    let budget = Budget::none();
    for version in [23_u64, 24, 9999, 10000, 10002, u64::MAX] {
        file["format"] = json!(version);
        let text = file.to_string();
        assert!(Model::read_parts(&text, &budget).unwrap().is_none(), "decoded format {version}");
        let mut unknown = file.clone();
        unknown["elements"]["100000"]["category"] = json!("future_category");
        for input in [text, unknown.to_string()] {
            for result in [Model::read(&input), Model::read_whole(&input, &budget)] {
                let reason = result.unwrap_err();
                assert!(reason.contains(&format!("format {version}")) && !reason.contains("unknown variant"), "{reason}");
                assert!(reason.contains("10001"), "{reason}");
            }
        }
    }
}

#[test]
fn the_combined_project_retains_parts_and_their_survey_area() {
    let mut s = Session::new();
    let wall =
        s.execute("wall", &json!({"points":[[0,0],[6000,0]],"height":3000,"type":"Exterior - 300mm"})).unwrap()["ids"][0].as_u64().unwrap();
    s.execute("create_parts", &json!({"ids":[wall]})).unwrap();
    s.execute("survey", &json!({"name":"North elevation","method":"visual"})).unwrap();
    s.execute("survey_area", &json!({"host":wall,"face":"exterior","outline":[[1000,500],[2000,500],[2000,1500],[1000,1500]],"condition":"crust","severity":3,"depth":5,"survey":"North elevation"})).unwrap();
    let saved = s.model.to_json().unwrap();
    let (loaded, skipped) = Model::read(&saved).unwrap();
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(loaded, *s.model);
    assert_eq!(loaded.elements.values().filter(|e| e.category() == "part").count(), 4);
    assert_eq!(loaded.elements.values().filter(|e| e.category() == "surveyarea").count(), 1);
}

#[test]
fn the_fork_upgrade_keeps_renamed_grid_patterns_in_a_format_22_project() {
    let mut s = Session::new();
    let name = crate::lines::grid_patterns(s.model.language).into_keys().next().unwrap();
    s.execute("line_pattern", &json!({"name": name, "rename":"Custom grid pattern"})).unwrap();
    let mut file: Value = serde_json::from_str(&s.model.to_json().unwrap()).unwrap();
    file["format"] = json!(22);
    let (loaded, skipped) = Model::read(&file.to_string()).unwrap();
    assert!(skipped.is_empty(), "{skipped:?}");
    assert!(loaded.line_patterns.contains_key("Custom grid pattern"));
    assert!(!loaded.line_patterns.contains_key(&name));
}

#[test]
fn shaped_wall_parts_keep_their_recipes_and_measure_the_shape_when_reopened() {
    use crate::graphics::Look;
    let mut s = Session::new();
    let w = s.execute("wall", &json!({"points":[[0,0],[4000,0]],"height":3000})).unwrap()["ids"][0].as_u64().unwrap();
    let id = s.execute("create_parts", &json!({"id":w})).unwrap()["ids"][0].as_u64().unwrap();
    s.execute("graphics", &json!({"view":100000,"parts_visibility":"parts"})).unwrap();
    let original = s.model.part_state(id).unwrap();
    let guid = s.model.guid(id);
    s.execute("batter", &json!({"id":w,"face":"exterior","angle":1})).unwrap();
    let shaped = s.model.part_state(id).unwrap();
    assert!(shaped.conflict.is_none() && shaped.net_area > original.net_area, "{shaped:?}");
    let m = Model::from_json(&s.model.to_json().unwrap()).unwrap();
    assert_eq!(m.part_state(id).unwrap(), shaped);
    let look = Look::of(&m, 100000);
    assert!(look.shows(id) && !look.shows(w));
    assert!(crate::parts::exported(&m).contains_key(&id));
    assert_eq!(m.guid(id), guid);
    s.execute("reset_wall_shape", &json!({"id":w})).unwrap();
    assert_eq!(s.model.part_state(id).unwrap(), original);
}

#[test]
fn a_part_changes_only_at_the_shaped_face_of_a_joined_wall() {
    let mut s = Session::new();
    let mut wall = |start: [i32; 2], end: [i32; 2]| {
        s.execute("wall", &json!({"points":[start,end],"height":3000,"location":"centre"})).unwrap()["ids"][0].as_u64().unwrap()
    };
    let host = wall([0, 0], [6000, 0]);
    let north = wall([3000, 0], [3000, 4000]);
    let south = wall([3000, 0], [3000, -4000]);
    let [a, b] = [north, south].map(|id| s.execute("create_parts", &json!({"id":id})).unwrap()["ids"][0].as_u64().unwrap());
    let volumes = |s: &Session| [a, b].map(|id| s.model.part_state(id).unwrap().net_volume);
    let flat = volumes(&s);
    s.execute("batter", &json!({"id":host,"face":"exterior","top":75.0})).unwrap();
    let now = volumes(&s);
    assert!(now[0] > 0.0 && now[0] < flat[0] && now[1] == flat[1], "{now:?} from {flat:?}");
    s.execute("reset_wall_shape", &json!({"id":host})).unwrap();
    assert_eq!(volumes(&s), flat);
}
