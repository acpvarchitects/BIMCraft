//! Survey footprints measured against live building parts and applied through the ordinary division command.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::model::Id;

fn run(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn refuses(s: &mut Session, command: &str, params: Value) {
    let before = s.model.clone();
    s.execute(command, &params).expect_err(&format!("{command} {params} should fail"));
    assert_eq!(*s.model, *before, "a refused {command} changes nothing");
}

fn close(got: &Value, want: f64) {
    let got = got.as_f64().unwrap_or_else(|| panic!("expected {want}, got {got}"));
    assert!((got - want).abs() < 1e-7, "expected {want}, got {got}");
}

fn ids(value: &Value) -> Vec<Id> {
    value["ids"].as_array().unwrap().iter().map(|id| id.as_u64().unwrap()).collect()
}

/// The 4 m by 3 m wall has 20 mm of exterior plaster, 445 mm of masonry and 35 mm of interior plaster.
fn wall(s: &mut Session) -> Id {
    run(
        s,
        "type",
        json!({"category": "wall", "name": "Survey wall", "layers": [
            {"function": "finish", "thickness": 20},
            {"function": "structure", "thickness": 445},
            {"function": "finish", "thickness": 35},
        ]}),
    );
    ids(&run(s, "wall", json!({"points": [[0, 0], [4000, 0]], "type": "Survey wall", "height": 3000})))[0]
}

fn wall_parts(s: &mut Session, host: Id) -> [Id; 3] {
    ids(&run(s, "create_parts", json!({"id": host}))).try_into().unwrap()
}

fn patch(s: &mut Session, host: Id, face: &str, depth: Option<f64>) -> Id {
    run(
        s,
        "survey_area",
        json!({"host": host, "face": face, "outline": [[1000, 500], [2000, 500], [2000, 1500], [1000, 1500]],
               "depth": depth, "condition": "crust"}),
    )["id"]
        .as_u64()
        .unwrap()
}

fn coverage(s: &mut Session, id: Id, host: Id, net: f64, uncovered: f64) -> Value {
    let before = s.model.clone();
    let result = run(s, "survey_parts", json!({"id": id}));
    assert_eq!(*s.model, *before, "a query changes nothing");
    assert_eq!(result["id"], id, "{result}");
    assert_eq!(result["host"], host, "{result}");
    close(&result["net_m2"], net);
    close(&result["uncovered_m2"], uncovered);
    result["parts"].clone()
}

fn overlap(parts: &Value, id: Id, area: f64, volume: Option<f64>) {
    let row = parts.as_array().unwrap().iter().find(|row| row["part"] == id).unwrap_or_else(|| panic!("part {id} missing: {parts}"));
    close(&row["area_m2"], area);
    match volume {
        Some(volume) => close(&row["estimated_m3"], volume),
        None => assert_eq!(row.get("estimated_m3"), Some(&Value::Null), "{row}"),
    }
}

#[test]
fn surveys_see_only_the_exposed_layer_on_each_side() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let exterior = patch(&mut s, host, "exterior", Some(8.0));
    let interior = patch(&mut s, host, "interior", None);
    assert_eq!(coverage(&mut s, exterior, host, 1.0, 1.0), json!([]));

    let [outer, _, inner] = wall_parts(&mut s, host);
    let parts = coverage(&mut s, exterior, host, 1.0, 0.0);
    assert_eq!(parts.as_array().unwrap().len(), 1, "{parts}");
    overlap(&parts, outer, 1.0, Some(0.008));
    let parts = coverage(&mut s, interior, host, 1.0, 0.0);
    assert_eq!(parts.as_array().unwrap().len(), 1, "{parts}");
    overlap(&parts, inner, 1.0, None);
    let guid = s.model.guid(interior);
    let by_guid = run(&mut s, "survey_parts", json!({"id": guid}));
    assert_eq!(by_guid, run(&mut s, "survey_parts", json!({"id": interior})));

    run(&mut s, "survey_area", json!({"id": interior, "depth": 30, "outline": [[1000, 500], [2500, 500], [2500, 1500], [1000, 1500]]}));
    let parts = coverage(&mut s, interior, host, 1.5, 0.0);
    overlap(&parts, inner, 1.5, Some(0.045));
}

#[test]
fn survey_holes_and_wall_openings_are_taken_out_and_changes_are_measured_again() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let [outer, ..] = wall_parts(&mut s, host);
    let area = run(
        &mut s,
        "survey_area",
        json!({"host": host, "face": "exterior", "outline": [[500, 500], [3500, 500], [3500, 2500], [500, 2500]],
               "holes": [[[750, 750], [1000, 750], [1000, 1250], [750, 1250]]], "depth": 8}),
    )["id"]
        .as_u64()
        .unwrap();
    // The survey outlines 6 m² and leaves 0.125 m² unsurveyed inside its hole.
    let parts = coverage(&mut s, area, host, 5.875, 0.0);
    assert_eq!(parts.as_array().unwrap().len(), 1, "{parts}");
    overlap(&parts, outer, 5.875, Some(0.047));
    refuses(&mut s, "cut_survey_part", json!({"id": area, "part": outer}));

    run(&mut s, "type", json!({"category": "window", "name": "Survey window", "width": 1000, "height": 1000, "sill": 1000}));
    run(&mut s, "window", json!({"at": [2000, 0], "type": "Survey window"}));
    let parts = coverage(&mut s, area, host, 4.875, 0.0);
    assert_eq!(parts.as_array().unwrap().len(), 1, "{parts}");
    overlap(&parts, outer, 4.875, Some(0.039));

    let window_patch = patch(&mut s, host, "exterior", Some(8.0));
    refuses(&mut s, "cut_survey_part", json!({"id": window_patch, "part": outer}));
    run(&mut s, "undo", json!({}));
    run(&mut s, "undo", json!({}));
    let parts = coverage(&mut s, area, host, 5.875, 0.0);
    overlap(&parts, outer, 5.875, Some(0.047));
}

fn piece(result: &Value, parent: Id, key: &str, volume: f64) -> Id {
    let row =
        result["pieces"].as_array().unwrap().iter().find(|row| row["key"] == key).unwrap_or_else(|| panic!("missing {key}: {result}"));
    assert_eq!(row["of"], parent, "{row}");
    close(&row["volume_m3"], volume);
    row["id"].as_u64().unwrap()
}

#[test]
fn a_division_reports_only_its_live_pieces_and_leaves_gaps_and_exclusions_uncovered() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let [outer, ..] = wall_parts(&mut s, host);
    let area = patch(&mut s, host, "exterior", Some(8.0));
    let division = run(
        &mut s,
        "divide_parts",
        json!({"id": outer, "cuts": [{"cut": {"plane": {"point": [1500, 0, 0], "normal": [1, 0, 0]}}, "gap": 100}]}),
    );
    let east = piece(&division, outer, "0.front.0", 0.147);
    let west = piece(&division, outer, "0.back.0", 0.087);
    let parts = coverage(&mut s, area, host, 1.0, 0.1);
    assert_eq!(parts.as_array().unwrap().len(), 2, "{parts}");
    overlap(&parts, east, 0.45, Some(0.0036));
    overlap(&parts, west, 0.45, Some(0.0036));

    run(&mut s, "part", json!({"id": east, "excluded": true}));
    run(&mut s, "part", json!({"id": west, "SU_Code": "USM 12"}));
    let parts = coverage(&mut s, area, host, 1.0, 0.55);
    assert_eq!(parts.as_array().unwrap().len(), 1, "{parts}");
    overlap(&parts, west, 0.45, Some(0.0036));
    for id in [outer, west] {
        refuses(&mut s, "cut_survey_part", json!({"id": area, "part": id}));
    }
    let parts_after = coverage(&mut s, area, host, 1.0, 0.55);
    assert_eq!(parts_after, parts);
}

#[test]
fn a_cut_to_survey_depth_creates_a_patch_and_leaves_the_plaster_behind_it() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let [outer, buried, inner] = wall_parts(&mut s, host);
    let area = patch(&mut s, host, "exterior", Some(25.0));
    refuses(&mut s, "cut_survey_part", json!({"id": area, "part": outer}));
    run(&mut s, "survey_area", json!({"id": area, "depth": 8}));
    for part in [host, buried, inner] {
        refuses(&mut s, "cut_survey_part", json!({"id": area, "part": part}));
    }
    let survey = run(&mut s, "survey_area", json!({"id": area}));
    let before = s.model.clone();
    let result = run(&mut s, "cut_survey_part", json!({"id": area, "part": outer}));
    assert_eq!(result["deleted"], json!([]));
    assert_eq!(result["pieces"].as_array().unwrap().len(), 2, "{result}");
    let removed = piece(&result, outer, "0.inside.0", 0.008);
    let remainder = piece(&result, outer, "0.outside.0", 0.232);
    assert_ne!(removed, remainder);
    let parts = coverage(&mut s, area, host, 1.0, 0.0);
    assert_eq!(parts.as_array().unwrap().len(), 1, "{parts}");
    overlap(&parts, removed, 1.0, Some(0.008));
    assert_eq!(run(&mut s, "survey_area", json!({"id": area})), survey);
    let after = s.model.clone();
    for part in [outer, removed] {
        refuses(&mut s, "cut_survey_part", json!({"id": area, "part": part}));
    }

    run(&mut s, "undo", json!({}));
    assert_eq!(*s.model, *before);
    let parts = coverage(&mut s, area, host, 1.0, 0.0);
    overlap(&parts, outer, 1.0, Some(0.008));
    run(&mut s, "redo", json!({}));
    assert_eq!(*s.model, *after);
    let parts = coverage(&mut s, area, host, 1.0, 0.0);
    overlap(&parts, removed, 1.0, Some(0.008));
}

#[test]
fn a_survey_without_depth_cuts_through_the_selected_interior_layer() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let [outer, _, inner] = wall_parts(&mut s, host);
    let area = patch(&mut s, host, "interior", None);
    let exterior = patch(&mut s, host, "exterior", None);
    let (area_guid, part_guid) = (s.model.guid(area), s.model.guid(inner));
    let result = run(&mut s, "cut_survey_part", json!({"id": area_guid, "part": part_guid}));
    let cut = piece(&result, inner, "0.inside.0", 0.035);
    piece(&result, inner, "0.outside.0", 0.385);
    let parts = coverage(&mut s, area, host, 1.0, 0.0);
    assert_eq!(parts.as_array().unwrap().len(), 1, "{parts}");
    overlap(&parts, cut, 1.0, None);
    let parts = coverage(&mut s, exterior, host, 1.0, 0.0);
    overlap(&parts, outer, 1.0, None);
}

#[test]
fn a_survey_at_the_square_end_of_a_wall_measures_all_the_layers_it_crosses() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let [outer, masonry, inner] = wall_parts(&mut s, host);
    // At the end, u runs from the exterior across the 500 mm wall. This 1 m high patch includes
    // 10 mm of exterior plaster, 445 mm of masonry, and 20 mm of interior plaster.
    let area = run(
        &mut s,
        "survey_area",
        json!({"host": host, "face": "end", "outline": [[10, 500], [485, 500], [485, 1500], [10, 1500]], "depth": 8}),
    )["id"]
        .as_u64()
        .unwrap();
    let parts = coverage(&mut s, area, host, 0.475, 0.0);
    assert_eq!(parts.as_array().unwrap().len(), 3, "{parts}");
    overlap(&parts, outer, 0.010, Some(0.00008));
    overlap(&parts, masonry, 0.445, Some(0.00356));
    overlap(&parts, inner, 0.020, Some(0.00016));
    refuses(&mut s, "cut_survey_part", json!({"id": area, "part": masonry}));
}

#[test]
fn a_flat_slab_survey_measures_its_top_finish_net_of_floor_openings() {
    let mut s = Session::new();
    run(
        &mut s,
        "type",
        json!({"category": "floor", "name": "Survey slab", "layers": [
            {"function": "finish", "thickness": 20},
            {"function": "structure", "thickness": 180},
        ]}),
    );
    let floor = run(
        &mut s,
        "floor",
        json!({"type": "Survey slab", "boundary": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]],
               "openings": [[[1200, 700], [1700, 700], [1700, 1200], [1200, 1200]]]}),
    )["id"]
        .as_u64()
        .unwrap();
    let finish = ids(&run(&mut s, "create_parts", json!({"id": floor})))[0];
    let area = patch(&mut s, floor, "top", Some(12.0));
    let parts = coverage(&mut s, area, floor, 0.75, 0.0);
    assert_eq!(parts.as_array().unwrap().len(), 1, "{parts}");
    overlap(&parts, finish, 0.75, Some(0.009));
    refuses(&mut s, "cut_survey_part", json!({"id": area, "part": finish}));
}

#[test]
fn neither_a_curved_host_nor_a_drawn_item_supports_survey_part_operations() {
    let mut s = Session::new();
    let straight = wall(&mut s);
    let [outer, ..] = wall_parts(&mut s, straight);
    let item = run(
        &mut s,
        "survey_area",
        json!({"host": straight, "face": "exterior", "outline": [[1000, 500], [2000, 500], [2000, 1500], [1000, 1500]],
               "item": "stone"}),
    )["id"]
        .as_u64()
        .unwrap();
    let curved =
        ids(&run(&mut s, "wall", json!({"points": [[0, 8000], [4000, 8000]], "type": "Survey wall", "arc": 90, "height": 3000})))[0];
    let [curved_outer, ..] = wall_parts(&mut s, curved);
    let area = patch(&mut s, curved, "exterior", Some(8.0));
    for (id, part) in [(item, outer), (area, curved_outer)] {
        refuses(&mut s, "survey_parts", json!({"id": id}));
        refuses(&mut s, "cut_survey_part", json!({"id": id, "part": part}));
    }
    refuses(&mut s, "survey_parts", json!({"id": straight}));
}

#[test]
fn the_survey_sketch_uses_true_distances_on_a_sloping_slab() {
    let mut s = Session::new();
    let host = run(
        &mut s,
        "floor",
        json!({
            "boundary": [[0,0],[5000,0],[5000,4000],[0,4000]], "slope":10, "arrow":[[0,0],[5000,0]]
        }),
    )["id"]
        .as_u64()
        .unwrap();
    let finish = ids(&run(&mut s, "create_parts", json!({"id":host})))[0];
    let survey = patch(&mut s, host, "top", Some(5.0));
    let measured = 1.0 / 10f64.to_radians().cos();
    let parts = coverage(&mut s, survey, host, measured, 0.0);
    overlap(&parts, finish, measured, Some(measured * 0.005));
    let cut = run(&mut s, "cut_survey_part", json!({"id":survey,"part":finish}));
    let patch_id = piece(&cut, finish, "0.inside.0", (measured * 5000.0).round() / 1e6);
    let parts = coverage(&mut s, survey, host, measured, 0.0);
    overlap(&parts, patch_id, measured, Some(measured * 0.005));
}

#[test]
fn the_cut_follows_its_wall_while_the_survey_can_be_redrawn_independently() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let [finish, ..] = wall_parts(&mut s, host);
    let survey = patch(&mut s, host, "exterior", Some(5.0));
    let cut = run(&mut s, "cut_survey_part", json!({"id":survey,"part":finish}));
    let piece_id = piece(&cut, finish, "0.inside.0", 0.005);
    let rest = piece(&cut, finish, "0.outside.0", 0.235);
    run(&mut s, "rotate", json!({"ids":[host],"about":[0,0],"angle":37}));
    let parts = coverage(&mut s, survey, host, 1.0, 0.0);
    overlap(&parts, piece_id, 1.0, Some(0.005));
    let before = s.model.clone();
    run(&mut s, "survey_area", json!({"id":survey,"outline":[[1500,500],[2500,500],[2500,1500],[1500,1500]],"depth":10}));
    let parts = coverage(&mut s, survey, host, 1.0, 0.0);
    overlap(&parts, piece_id, 0.5, Some(0.005));
    overlap(&parts, rest, 0.5, Some(0.005));
    for part in [finish, piece_id, rest] {
        assert_eq!(s.model.elements.get(part), before.elements.get(part));
    }
}

#[test]
fn a_shaft_opening_leaves_the_slab_in_its_island_available_to_survey() {
    let mut s = Session::new();
    let floor = run(&mut s, "floor", json!({"boundary": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]]}))["id"].as_u64().unwrap();
    let finish = ids(&run(&mut s, "create_parts", json!({"id": floor})))[0];
    run(
        &mut s,
        "shaft",
        json!({"boundary": [[500, 500], [3500, 500], [3500, 2500], [500, 2500]], "base_offset": -500, "height": 1000,
               "openings": [[[1000, 1000], [2500, 1000], [2500, 2000], [1000, 2000]]]}),
    );
    let island = run(
        &mut s,
        "survey_area",
        json!({"host": floor, "face": "top", "outline": [[1400, 1250], [1900, 1250], [1900, 1750], [1400, 1750]], "depth": 8}),
    )["id"]
        .as_u64()
        .unwrap();
    let parts = coverage(&mut s, island, floor, 0.25, 0.0);
    assert_eq!(parts.as_array().unwrap().len(), 1, "{parts}");
    overlap(&parts, finish, 0.25, Some(0.002));

    let void = run(
        &mut s,
        "survey_area",
        json!({"host": floor, "face": "top", "outline": [[2800, 1250], [3300, 1250], [3300, 1750], [2800, 1750]]}),
    )["id"]
        .as_u64()
        .unwrap();
    assert_eq!(coverage(&mut s, void, floor, 0.0, 0.0), json!([]));
}

#[test]
fn a_survey_crossing_a_hole_in_an_edited_wall_profile_is_refused() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let [finish, ..] = wall_parts(&mut s, host);
    let area = patch(&mut s, host, "exterior", Some(8.0));
    let parts = coverage(&mut s, area, host, 1.0, 0.0);
    overlap(&parts, finish, 1.0, Some(0.008));
    run(
        &mut s,
        "modify",
        json!({"id": host, "profile": [[[0, 0], [4000, 0], [4000, 3000], [0, 3000]],
                                      [[1200, 700], [1600, 700], [1600, 1100], [1200, 1100]]]}),
    );
    refuses(&mut s, "survey_parts", json!({"id": area}));
    refuses(&mut s, "cut_survey_part", json!({"id": area, "part": finish}));
}

#[test]
fn floor_cut_eligibility_checks_the_part_thickness_and_minimum_sketch_depth() {
    use crate::model::Element;
    use crate::survey_area::parts::{cut_reason, measure};

    let mut s = Session::new();
    run(
        &mut s,
        "type",
        json!({"category": "floor", "name": "Survey slab", "layers": [
            {"function": "finish", "thickness": 20},
            {"function": "structure", "thickness": 180},
        ]}),
    );
    let floor = run(&mut s, "floor", json!({"type": "Survey slab", "boundary": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]]}))["id"]
        .as_u64()
        .unwrap();
    let finish = ids(&run(&mut s, "create_parts", json!({"id": floor})))[0];
    let survey = patch(&mut s, floor, "top", None);
    for (depth, eligible) in [(Some(8.0), true), (Some(25.0), false), (Some(0.005), false), (None, true)] {
        run(&mut s, "survey_area", json!({"id": survey, "depth": depth}));
        let Some(Element::SurveyArea(area)) = s.model.elements.get(survey) else { panic!("missing survey area {survey}") };
        let breakdown = measure(&s.model, area).unwrap();
        let reason = cut_reason(&s.model, area, &breakdown, finish);
        assert_eq!(reason.is_none(), eligible, "depth {depth:?}: {reason:?}");
        if !eligible {
            refuses(&mut s, "cut_survey_part", json!({"id": survey, "part": finish}));
        }
    }
}

#[test]
fn the_top_of_a_joined_wall_does_not_count_the_wall_that_trims_it() {
    let mut s = Session::new();
    run(&mut s, "wall", json!({"points":[[-2000,0],[2000,0]],"type":"Exterior - 300mm"}));
    let host = ids(&run(&mut s, "wall", json!({"points":[[0,0],[0,3000]],"type":"Interior - 100mm"})))[0];
    run(&mut s, "create_parts", json!({"id":host}));
    // The branch begins at y=150 mm, although its location line starts at zero.
    let survey = run(
        &mut s,
        "survey_area",
        json!({
            "host":host,"face":"top","outline":[[-30,50],[30,50],[30,250],[-30,250]]
        }),
    )["id"]
        .as_u64()
        .unwrap();
    let parts = coverage(&mut s, survey, host, 0.006, 0.0);
    assert!(!parts.as_array().unwrap().is_empty());
}
