//! Survey areas and drawn items (`survey_area.rs`, `commands/survey.rs`): an outline on a face in its own coordinates, which
//! follows its host moved, lengthened, thickened and retyped; measured on the true surface, less the openings that cut
//! it; kept in conflict off its face; surveys as library entries; undo; files.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::model::{Element, Id, Model};
use crate::survey_area::SurveyArea;
use crate::view3d::P3;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn err(s: &mut Session, id: &str, p: Value) -> String {
    match s.execute(id, &p) {
        Ok(r) => panic!("{id} {p} should have been refused, and did {r}"),
        Err(e) => e,
    }
}

fn first(v: &Value) -> Id {
    v["ids"].get(0).or(Some(&v["id"])).and_then(Value::as_u64).unwrap()
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() < tol
}

fn near3(a: P3, b: P3) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

fn area_of(s: &Session, id: Id) -> &SurveyArea {
    match s.model.elements.get(id) {
        Some(Element::SurveyArea(a)) => a,
        other => panic!("{id} is no survey area: {other:?}"),
    }
}

#[test]
fn crack_keeps_open_length_and_observation_on_undo_and_reopen() {
    let mut s = Session::new();
    let host = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    run(&mut s, "survey", json!({"name": "Spring", "date": "2026-04-12", "method": "visual"}));
    let before = s.model.clone();
    let crack = json!({"width_mm": 0.25, "direction": "stepped", "evolution": "stable", "observed_on": "2026-04-15"});
    let id = first(&run(
        &mut s,
        "survey_area",
        json!({"host": host, "face": "exterior", "outline": [[500, 500], [800, 500], [800, 900]], "survey": "Spring", "crack": crack}),
    ));
    let guid = s.model.guid(id);
    let got = run(&mut s, "survey_area", json!({"id": guid}));
    // The closing diagonal would add 500 mm.
    assert_eq!(got["length_m"], json!(0.7));
    assert_eq!(got["kind"]["crack"], crack);
    assert_eq!(got["survey"], "Spring");
    run(&mut s, "undo", json!({}));
    assert_eq!(*s.model, *before);
    run(&mut s, "redo", json!({}));
    assert_eq!(run(&mut s, "survey_area", json!({"id": guid})), got);
    let (back, left_out) = Model::read(&s.model.to_json().unwrap()).unwrap();
    assert!(left_out.is_empty());
    assert_eq!(back.guid(id), guid);
    assert_eq!(back, *s.model);
}

#[test]
fn crack_length_follows_the_batter_in_the_record_schedule_and_legend() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000})));
    let vertical = run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[500, 500], [500, 1500]], "crack": {"width_mm": 0.25}}),
    );
    let horizontal = run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[1500, 500], [2500, 500]], "crack": {"width_mm": 0.35}}),
    );
    let guid = s.model.guid(first(&vertical));
    assert_eq!(vertical["length_m"], 1.0);
    let schedule = run(&mut s, "schedule", json!({"starter": "crack-patterns"}));
    assert_eq!(schedule["totals"][6], 2000.0);
    let fill = run(&mut s, "colour_fill", json!({"view": "{3D}", "by": "Crack Width", "legend": true}));
    assert_eq!(fill["length_m"], 2.0);

    // Every metre of rise adds 100 mm of offset. A level stroke stays one metre long.
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "top": 300}));
    let slope = 1000_f64.hypot(100.0);
    let got = run(&mut s, "survey_area", json!({"id": guid}));
    assert!(near(got["crack_length_mm"].as_f64().unwrap(), slope, 1e-6));
    assert!(near(got["length_m"].as_f64().unwrap(), slope / 1000.0, 5e-7));
    assert_eq!(run(&mut s, "survey_area", json!({"id": first(&horizontal)}))["length_m"], 1.0);
    let table = run(&mut s, "schedule", json!({"name": schedule["name"]}));
    assert_eq!(table["id"], schedule["id"]);
    assert!(near(table["totals"][6].as_f64().unwrap(), slope + 1000.0, 1e-6), "{table}");
    let legend = run(&mut s, "colour_fill", json!({"view": "{3D}"}));
    assert_eq!(legend["count"], 2);
    assert!(near(legend["length_m"].as_f64().unwrap(), 1.0 + slope / 1000.0, 1e-9), "{legend}");
    let row = legend["rows"].as_array().unwrap().iter().find(|r| r["value"] == "0.25 mm").unwrap();
    assert!(near(row["length_m"].as_f64().unwrap(), slope / 1000.0, 1e-9));

    // The same stroke crosses a change of slope. Its chord would miss the bend.
    run(&mut s, "batter", json!({"id": w, "face": "exterior", "profile": [[1000, 80], [3000, 120]]}));
    let bent = 500_f64.hypot(40.0) + 500_f64.hypot(10.0);
    let measured = run(&mut s, "survey_area", json!({"id": guid}));
    assert!(near(measured["crack_length_mm"].as_f64().unwrap(), bent, 1e-6));
}

#[test]
fn crack_two_points_and_partial_edits_keep_direction_and_reject_invalid_data() {
    let mut s = Session::new();
    let host = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    let id = first(&run(
        &mut s,
        "survey_area",
        json!({"host": host, "face": "exterior", "outline": [[500, 500], [800, 900]], "crack": {"direction":"diagonal"}}),
    ));
    let got = run(&mut s, "survey_area", json!({"id": id, "crack": {"evolution":"progressing"}}));
    assert_eq!(got["length_m"], json!(0.5));
    assert_eq!(got["area_m2"], json!(0.0));
    assert_eq!(got["kind"]["crack"]["direction"], "diagonal");
    assert_eq!(got["kind"]["crack"]["evolution"], "progressing");
    assert!(got["kind"]["crack"]["width_mm"].is_null());
    let before = s.model.clone();
    for bad in [
        json!({"id": id, "crack": {"width_mm": -1}}),
        json!({"id": id, "crack": {"observed_on":"2026-02-29"}}),
        json!({"id": id, "crack": {"trend":"slow"}}),
        json!({"id": id, "outline": [[500, 500], [800, 900], [500, 500]]}),
        json!({"id": id, "holes": [[[510,510],[550,510],[520,540]]]}),
    ] {
        err(&mut s, "survey_area", bad);
        assert_eq!(*s.model, *before);
    }
}

#[test]
fn crack_patterns_counts_only_open_cracks_and_keeps_unknown_width_blank() {
    let (mut s, host, _) = crusted();
    run(&mut s, "survey_area", json!({"host":host,"face":"exterior","item":"Crack","outline":[[50,50],[100,50],[100,100]]}));
    for (x, crack) in
        [(500, json!({"width_mm":0.25,"direction":"vertical","evolution":"stable","observed_on":"2026-04-15"})), (900, json!({}))]
    {
        run(&mut s, "survey_area", json!({"host":host,"face":"exterior","outline":[[x,500],[x,800]],"crack":crack}));
    }
    let table = run(&mut s, "schedule", json!({"starter":"crack-patterns"}));
    let rows = table["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{table}");
    assert!(rows.iter().any(|r| r[1] == 0.25 && r[2] == "vertical" && r[3] == "stable" && r[4] == "2026-04-15"));
    assert!(rows.iter().any(|r| r[1].is_null()));
    assert_eq!(table["totals"][6], json!(600.0), "{table}");
}

/// A metre square of black crust on the exterior of a wall 6 m long and 3 m tall, from 1 m along and 0.5 m up.
fn crusted() -> (Session, Id, Id) {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    let a = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[1000, 500], [2000, 500], [2000, 1500], [1000, 1500]],
               "condition": "crust", "severity": 3, "description": "Black crust under the sill", "depth": 5}),
    ));
    (s, w, a)
}

#[test]
fn an_area_drawn_on_a_wall_measures_its_outline_and_holds_no_shape_of_its_own() {
    let (mut s, w, a) = crusted();
    let v = s.execute("survey_area", &json!({"id": a})).unwrap();
    assert!(near(v["area"].as_f64().unwrap(), 1e6, 1e-6), "{v}");
    assert_eq!(v["net_area"], v["area"]);
    assert_eq!(v["cut"], json!(0.0));
    assert!(near(v["volume"].as_f64().unwrap(), 5e6, 1e-3), "{v}");
    assert_eq!(v["conflict"], Value::Null);
    let area = area_of(&s, a);
    assert_eq!(area.host, s.model.guid(w));
    assert_eq!(area.condition, Some(crate::decay::Decay::Crust));
    // Listed with the elements, with its quantities.
    let listed = crate::commands::element_json(&s.model, a);
    assert_eq!(listed["category"], "surveyarea");
    assert!(near(listed["area"].as_f64().unwrap(), 1e6, 1e-6), "{listed}");
    // Nothing of the wall changed: its faces measure as before.
    let ext = s.model.face_chart(s.model.guid(w), crate::face::FaceId::Exterior).unwrap();
    assert!(near(ext.area(), 18e6, 1e-3));
}

#[test]
fn an_area_follows_its_wall_moved_lengthened_thickened_and_retyped() {
    let (mut s, w, a) = crusted();
    let corner = |s: &Session| s.model.survey_resolved(area_of(s, a)).outline[0];
    assert!(near3(corner(&s), [1000.0, 100.0, 500.0]), "{:?}", corner(&s));
    run(&mut s, "move", json!({"ids": [w], "by": [0, 1000]}));
    assert!(near3(corner(&s), [1000.0, 1100.0, 500.0]), "moved: {:?}", corner(&s));
    run(&mut s, "modify", json!({"id": w, "end": [9000, 1000]}));
    assert!(near3(corner(&s), [1000.0, 1100.0, 500.0]), "lengthened: {:?}", corner(&s));
    run(&mut s, "type", json!({"category": "wall", "name": "Thick", "thickness": 600}));
    run(&mut s, "modify", json!({"id": w, "type": "Thick"}));
    assert!(near3(corner(&s), [1000.0, 1300.0, 500.0]), "retyped, thicker: {:?}", corner(&s));
    run(&mut s, "type", json!({"name": "Thick", "category": "wall", "thickness": 1000}));
    assert!(near3(corner(&s), [1000.0, 1500.0, 500.0]), "its type thickened: {:?}", corner(&s));
    let r = s.model.survey_resolved(area_of(&s, a));
    assert!(near(r.area, 1e6, 1e-6) && r.conflict.is_none(), "{r:?}");
    // Turned with it.
    run(&mut s, "rotate", json!({"ids": [w], "about": [0, 0], "angle": 90}));
    assert!(near3(corner(&s), [-1500.0, 1000.0, 500.0]), "turned: {:?}", corner(&s));
    // Moved alone, it says where to go instead.
    let e = err(&mut s, "move", json!({"ids": [a], "by": [100, 0]}));
    assert!(e.contains("outline"), "{e}");
    // Moved with its host, it goes along.
    run(&mut s, "move", json!({"ids": [w, a], "by": [100, 0]}));
    assert!(near3(corner(&s), [-1400.0, 1000.0, 500.0]), "{:?}", corner(&s));
}

#[test]
fn an_area_on_a_curved_wall_measures_its_developed_area() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 180, "height": 3000})));
    // Along the whole of the interior side, a metre tall: its arc length by a metre.
    let faces = run(&mut s, "faces", json!({"id": w, "face": "interior"}));
    let len = faces["faces"][0]["outline"][0].as_array().unwrap().iter().map(|q| q[0].as_f64().unwrap()).fold(0.0, f64::max);
    let a = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "interior", "outline": [[0, 1000], [len, 1000], [len, 2000], [0, 2000]], "condition": "efflorescence"}),
    ));
    let r = s.model.survey_resolved(area_of(&s, a));
    // `u` is along the location line (radius 2000); the interior side, radius 2100, is that much longer.
    assert!(near(len, std::f64::consts::PI * 2000.0, 1e-6), "{len}");
    let developed = std::f64::consts::PI * 2100.0 * 1000.0;
    assert!(near(r.area, developed, 1e-3), "{} against {developed}", r.area);
    assert!(r.area > 4000.0 * 1000.0, "more than its chord: {}", r.area);
    assert!(r.conflict.is_none(), "{r:?}");
    // In space its outline follows the curve, every point on the side's radius.
    let radii: Vec<f64> = r.outline.iter().map(|p| (p[0] - 2000.0).hypot(p[1])).collect();
    assert!(r.outline.len() > 20, "{}", r.outline.len());
    assert!(radii.iter().all(|x| near(*x, radii[0], 1e-6)), "{radii:?}");
}

#[test]
fn an_area_over_a_window_in_a_curved_wall_stays_over_it_thickened_retyped_and_its_line_moved() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 180, "height": 3000})));
    run(&mut s, "window", json!({"wall": w, "offset": 3000}));
    // An outline the window's own hole on the exterior: all of it is cut.
    let hole = s.model.face_chart(s.model.guid(w), crate::face::FaceId::Exterior).unwrap().openings[0].clone();
    let outline: Vec<[f64; 2]> = hole.iter().map(|q| [q.0, q.1]).collect();
    let a = first(&run(&mut s, "survey_area", json!({"host": w, "face": "exterior", "outline": outline, "condition": "crack"})));
    let all_cut = |s: &Session| {
        let r = s.model.survey_resolved(area_of(s, a));
        near(r.cut_share, 1.0, 1e-9) && r.conflict.is_none()
    };
    assert!(all_cut(&s));
    run(&mut s, "type", json!({"category": "wall", "name": "Thick", "thickness": 700}));
    run(&mut s, "modify", json!({"id": w, "type": "Thick"}));
    assert!(all_cut(&s), "retyped thicker: {:?}", s.model.survey_resolved(area_of(&s, a)));
    run(&mut s, "type", json!({"category": "wall", "name": "Thick", "thickness": 900}));
    assert!(all_cut(&s), "its type thickened");
    run(&mut s, "modify", json!({"id": w, "location": "exterior-finish"}));
    assert!(all_cut(&s), "its location line moved: {:?}", s.model.survey_resolved(area_of(&s, a)));
}

#[test]
fn an_opening_cut_later_takes_its_share_out() {
    let (mut s, _, _) = crusted();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 5000], [6000, 5000]], "height": 3000})));
    let a = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "interior", "outline": [[500, 0], [4500, 0], [4500, 2800], [500, 2800]], "condition": "moist-area", "depth": 20}),
    ));
    let before = s.model.survey_resolved(area_of(&s, a));
    assert!(near(before.area, 4000.0 * 2800.0, 1e-3) && before.cut == 0.0);
    run(&mut s, "door", json!({"at": [2000, 5000]}));
    let after = s.model.survey_resolved(area_of(&s, a));
    let ext = s.model.face_chart(s.model.guid(w), crate::face::FaceId::Interior).unwrap();
    let door = &ext.openings[0];
    let width = door.iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max) - door.iter().map(|q| q.0).fold(f64::INFINITY, f64::min);
    let height = door.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max);
    assert!(near(after.area, before.area, 1e-3), "{after:?}");
    assert!(near(after.cut, width * height, 1e-3), "{} against {}", after.cut, width * height);
    assert!(near(after.net, before.area - width * height, 1e-3));
    assert!(near(after.cut_share, width * height / before.area, 1e-9));
    assert!(near(after.volume.unwrap(), after.net * 20.0, 1e-3));
    let v = run(&mut s, "survey_area", json!({"id": a}));
    assert!(near(v["cut_share"].as_f64().unwrap(), after.cut_share, 1e-12), "{v}");
}

#[test]
fn an_outline_off_its_face_keeps_its_data_and_is_in_conflict() {
    let (mut s, w, a) = crusted();
    // Shortened to 1.5 m: half the square is past the wall's end.
    run(&mut s, "modify", json!({"id": w, "end": [1500, 0]}));
    let r = s.model.survey_resolved(area_of(&s, a));
    assert!(near(r.area, 500_000.0, 1e-3) && near(r.outside, 500_000.0, 1e-3), "{r:?}");
    assert!(r.conflict.as_deref().is_some_and(|c| c.contains("off")), "{r:?}");
    // Shorter still: all of it is off, and it is still there, with all it said.
    run(&mut s, "modify", json!({"id": w, "end": [800, 0]}));
    let r = s.model.survey_resolved(area_of(&s, a));
    assert_eq!(r.area, 0.0);
    assert!(r.conflict.is_some());
    assert_eq!(area_of(&s, a).description, "Black crust under the sill");
    let v = run(&mut s, "survey_area", json!({"id": a}));
    assert!(v["conflict"].is_string(), "{v}");
    // Back to its length: no conflict.
    run(&mut s, "modify", json!({"id": w, "end": [6000, 0]}));
    assert!(s.model.survey_resolved(area_of(&s, a)).conflict.is_none());
    // A face its host no longer has: a floor's side past its edges once its outline lost a corner.
    let f = first(&run(&mut s, "floor", json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]]})));
    let edge = first(&run(
        &mut s,
        "survey_area",
        json!({"host": f, "face": {"side": 3}, "outline": [[100, 50], [900, 50], [900, 150], [100, 150]]}),
    ));
    run(&mut s, "modify", json!({"id": f, "boundary": [[0, 0], [6000, 0], [0, 4000]]}));
    let r = s.model.survey_resolved(area_of(&s, edge));
    assert!(r.conflict.as_deref().is_some_and(|c| c.contains("side 3")), "{r:?}");
}

#[test]
fn a_wall_side_survey_uses_its_joined_extent_and_keeps_its_uv_when_the_join_goes() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000})));
    // A perpendicular return makes a 90 degree corner at the wall's end.
    let neighbour = first(&run(&mut s, "wall", json!({"points": [[4000, 0], [4000, 3000]], "height": 3000})));
    let short = crate::face::FaceId::Exterior;
    let extended = crate::face::FaceId::Interior;

    // The survey straddles the location-line end. It fits on the extended side, while lying beyond the short side.
    let a = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": extended, "outline": [[3950, 500], [4050, 500], [4050, 1500], [3950, 1500]], "condition": "crack"}),
    ));
    let stored_uv = area_of(&s, a).outline.clone();
    let joined = s.model.survey_resolved(area_of(&s, a));
    assert!(near(joined.area, 100_000.0, 1e-3) && near(joined.net, 100_000.0, 1e-3), "{joined:?}");
    assert!(joined.conflict.is_none(), "{joined:?}");
    let b = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": short, "outline": [[3950, 500], [4050, 500], [4050, 1500], [3950, 1500]], "condition": "crack"}),
    ));
    let short_side = s.model.survey_resolved(area_of(&s, b));
    assert_eq!(short_side.area, 0.0);
    // Half lies in the mitre, half beyond both the joined side and the square end.
    assert!(near(short_side.outside, 50_000.0, 1e-3), "{short_side:?}");
    assert!(short_side.conflict.as_deref().is_some_and(|c| c.contains("off")), "{short_side:?}");

    // Removing the return leaves half the survey on the host. Undo restores the join.
    run(&mut s, "delete", json!({"ids": [neighbour]}));
    let deleted = s.model.survey_resolved(area_of(&s, a));
    assert!(near(deleted.area, 50_000.0, 1e-3) && near(deleted.net, 50_000.0, 1e-3), "{deleted:?}");
    assert!(near(deleted.outside, 50_000.0, 1e-3) && deleted.conflict.as_deref().is_some_and(|c| c.contains("off")), "{deleted:?}");
    assert_eq!(area_of(&s, a).outline, stored_uv);
    run(&mut s, "undo", json!({}));
    let restored = s.model.survey_resolved(area_of(&s, a));
    assert!(near(restored.net, 100_000.0, 1e-3) && restored.conflict.is_none(), "{restored:?}");
    assert_eq!(area_of(&s, a).outline, stored_uv);
}

#[test]
fn survey_conflicts_ignore_only_what_the_joins_trim_from_the_square_side() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000})));
    let id =
        first(&run(&mut s, "survey_area", json!({"host": w, "face": "exterior", "outline": [[0, 0], [4000, 0], [4000, 3000], [0, 3000]]})));
    let stored = area_of(&s, id).outline.clone();
    for points in [[[0, 3000], [0, 0]], [[4000, 0], [4000, 3000]]] {
        run(&mut s, "wall", json!({"points": points, "height": 3000}));
    }
    let full = s.model.survey_resolved(area_of(&s, id));
    assert!(near(full.net, 11_400_000.0, 1e-3) && near(full.outside, 0.0, 1e-3) && full.conflict.is_none(), "{full:?}");
    assert_eq!(area_of(&s, id).outline, stored);

    // A hole straddles the square end. The 100 mm above the wall is outside even over the mitre.
    let id = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[3800, 2800], [4100, 2800], [4100, 3100], [3800, 3100]],
          "holes": [[[3950, 2850], [4050, 2850], [4050, 2950], [3950, 2950]]]}),
    ));
    let partial = s.model.survey_resolved(area_of(&s, id));
    assert!(near(partial.net, 20_000.0, 1e-3) && near(partial.outside, 45_000.0, 1e-3), "{partial:?}");
    assert!(partial.conflict.as_deref().is_some_and(|c| c.contains("45000")), "{partial:?}");
}

#[test]
fn a_wall_return_trims_the_survey_in_elevation_3d_and_ifc_without_losing_its_outline() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "height": 3000})));
    run(&mut s, "wall", json!({"points": [[4000, 0], [4000, 3000]], "height": 3000}));
    let view = first(&run(&mut s, "elevation", json!({"on": w, "at": [2000, 3000]})));
    let a = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior",
            "outline": [[3800, 500], [4000, 500], [4000, 1500], [3800, 1500]],
            "holes": [[[3820, 700], [3860, 700], [3860, 800], [3820, 800]]]
        }),
    ));
    let survey = area_of(&s, a);
    let chart = s.model.face_chart(survey.host, survey.face).unwrap();
    let resolved = s.model.survey_resolved(survey);
    // The last 100 mm are past the inside corner. The 40 by 100 mm hole stays in the visible half.
    assert!(near(resolved.net, 96_000.0, 1e-3) && near(resolved.outside, 0.0, 1e-3), "{resolved:?}");
    assert!(resolved.conflict.is_none(), "{resolved:?}");
    assert!(survey.outline.iter().any(|q| q.0 == 4000.0));
    for triangles in [crate::survey_area::ifc_patch(survey, &chart), s.model.survey_decal(survey)] {
        let area: f64 = triangles.iter().map(|t| crate::geom::area(&t.map(|[x, _, z]| crate::geom::P2(x, z))).abs()).sum();
        assert!(near(area, resolved.net, 1e-3), "{area}");
        assert!(triangles.iter().flatten().all(|p| p[0] <= 3900.0 + 1e-6));
    }
    let elevation = s.model.section_geometry(view).unwrap();
    let rings = s.model.survey_in_section(survey, &elevation);
    let area: f64 = rings.iter().map(|r| crate::geom::area(r)).sum();
    assert!(near(area.abs(), resolved.net, 1e-3), "{rings:?}");
}

#[test]
fn an_area_is_refused_what_doesnt_make_sense_and_goes_with_its_host() {
    let (mut s, w, a) = crusted();
    let square = json!([[0, 0], [100, 0], [100, 100], [0, 100]]);
    let cases = [
        (json!({"host": w, "face": "top", "outline": [[0, 0], [100, 0]]}), "3 to"),
        (json!({"host": w, "face": "exterior", "outline": [[0, 0], [100, 0], [200, 0]]}), "no area"),
        (json!({"host": w, "face": "exterior", "outline": [[0, 0], [100, 100], [100, 0], [0, 100]]}), "crosses itself"),
        (json!({"host": w, "face": {"side": 0}, "outline": square}), "no side 0"),
        (json!({"host": w, "face": "exterior", "outline": square, "severity": 6}), "severity"),
        (json!({"host": w, "face": "exterior", "outline": square, "condition": "rust"}), "condition"),
        (json!({"host": w, "face": "exterior", "outline": square, "survey": "Spring"}), "no survey"),
        (json!({"host": w, "face": "exterior", "outline": square, "photos": ["../secret.jpg"]}), "photo"),
        (json!({"host": w, "face": "exterior", "outline": square, "depth": -1}), "depth"),
        (json!({"host": w, "face": "exterior", "outline": square, "holes": [[[500, 500], [600, 500], [600, 600]]]}), "hole 0"),
        (json!({"host": a, "face": "exterior", "outline": square}), "no faces"),
        (json!({"face": "exterior", "outline": square}), "host"),
    ];
    for (p, says) in cases {
        let e = err(&mut s, "survey_area", p.clone());
        assert!(e.contains(says), "{p}: {e}");
    }
    // A custom condition, an item, photos.
    let item = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[3000, 0], [3300, 0], [3300, 200], [3000, 200]], "item": "stone",
               "condition": {"custom": "Salt fringe"}, "photos": ["photos/north-01.jpg"], "intervention": "Desalination"}),
    ));
    assert_eq!(area_of(&s, item).kind, crate::survey_area::SurveyKind::Item("stone".into()));
    assert_eq!(area_of(&s, item).condition, Some(crate::decay::Decay::Custom("Salt fringe".into())));
    // Deleted with its host.
    run(&mut s, "delete", json!({"ids": [w]}));
    assert!(s.model.elements.get(a).is_none() && s.model.elements.get(item).is_none());
}

#[test]
fn surveys_are_named_campaigns_areas_follow_renamed_and_hold_by_guid_in_a_file() {
    let (mut s, _, a) = crusted();
    run(&mut s, "survey", json!({"name": "Spring 2026", "date": "2026-04-12", "method": "thermography"}));
    assert!(err(&mut s, "survey", json!({"name": "Bad", "date": "2026-02-30"})).contains("YYYY-MM-DD"));
    assert!(err(&mut s, "survey", json!({"name": "Bad", "method": "dowsing"})).contains("method"));
    run(&mut s, "survey_area", json!({"id": a, "survey": "Spring 2026"}));
    let entry = s.model.library.id(&crate::library::Kind::Survey, "Spring 2026");
    assert!(entry.is_some());
    // In a file, the area holds the survey's GUID; read back, its name.
    let text = s.model.to_json().unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    let held = file["elements"].as_object().unwrap().values().find(|e| e["category"] == "surveyarea").unwrap()["survey"].clone();
    assert_ne!(held, json!("Spring 2026"), "{held}");
    let (back, left_out) = Model::read(&text).unwrap();
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!(back.elements.get(a), s.model.elements.get(a));
    assert_eq!(back.surveys, s.model.surveys);
    // Renamed: the area follows, the entry keeps its id. One in use can't be deleted.
    run(&mut s, "survey", json!({"name": "Spring 2026", "rename": "April survey"}));
    assert_eq!(area_of(&s, a).survey.as_deref(), Some("April survey"));
    assert_eq!(s.model.library.id(&crate::library::Kind::Survey, "April survey"), entry);
    assert!(err(&mut s, "survey", json!({"name": "April survey", "delete": true})).contains(&a.to_string()));
    run(&mut s, "survey_area", json!({"id": a, "survey": null}));
    run(&mut s, "survey", json!({"name": "April survey", "delete": true}));
    assert!(s.model.surveys.is_empty());
    let listed = run(&mut s, "survey", json!({}));
    assert_eq!(listed["surveys"], json!({}));
}

#[test]
fn undo_takes_an_area_and_its_edits_back() {
    let (mut s, _, a) = crusted();
    run(&mut s, "survey_area", json!({"id": a, "severity": 5, "outline": [[0, 0], [500, 0], [500, 500], [0, 500]]}));
    assert_eq!(area_of(&s, a).severity, Some(5));
    run(&mut s, "undo", json!({}));
    assert_eq!(area_of(&s, a).severity, Some(3));
    assert_eq!(area_of(&s, a).outline.len(), 4);
    run(&mut s, "undo", json!({}));
    assert!(s.model.elements.get(a).is_none());
    run(&mut s, "redo", json!({}));
    assert!(s.model.elements.get(a).is_some());
}

#[test]
fn an_area_reads_back_from_json_as_it_was() {
    let (mut s, _, a) = crusted();
    run(&mut s, "survey_area", json!({"id": a, "holes": [[[1200, 700], [1400, 700], [1400, 900], [1200, 900]]], "item": "brick"}));
    let area = area_of(&s, a).clone();
    let v = serde_json::to_value(Element::SurveyArea(area.clone())).unwrap();
    assert_eq!(v["category"], "surveyarea");
    assert_eq!(v["face"], "exterior");
    assert_eq!(v["kind"], json!({"item": "brick"}));
    assert_eq!(v["condition"], "crust");
    let back: Element = serde_json::from_value(v).unwrap();
    assert_eq!(back, Element::SurveyArea(area));
    // A side reads as {"side": i}.
    let side: crate::face::FaceId = serde_json::from_value(json!({"side": 2})).unwrap();
    assert_eq!(side, crate::face::FaceId::Side(2));
    // The whole project, through a file and back.
    let text = s.model.to_json().unwrap();
    let (back, _) = Model::read(&text).unwrap();
    assert_eq!(back.to_json().unwrap(), text);
}

#[test]
fn a_project_without_surveys_saves_as_it_always_did() {
    let mut s = Session::new();
    s.script(crate::sample::SAMPLE).unwrap();
    let text = s.model.to_json().unwrap();
    assert!(!text.contains("\"surveys\"") && !text.contains("surveyarea"), "an unused feature leaves no trace in the file");
    let (back, left_out) = Model::read(&text).unwrap();
    assert!(left_out.is_empty());
    assert_eq!(back.to_json().unwrap(), text);
}

#[test]
fn a_schedule_of_survey_areas_lists_their_condition_and_net_quantities() {
    let (mut s, w, _) = crusted();
    run(&mut s, "door", json!({"at": [1500, 0]}));
    let r = run(
        &mut s,
        "schedule",
        json!({"name": "Condition survey", "category": "surveyarea",
        "fields": ["Kind", "Condition", "Severity", "Area", "Openings Area", "Volume", "Face", {"name": "Count", "total": true}]}),
    );
    let rows = r["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{r}");
    let row = rows[0].as_array().unwrap();
    assert_eq!(row[0], "Survey Area");
    assert_eq!(row[1], "Crust");
    assert_eq!(row[2], json!(3.0));
    let (net, cut) = (row[3].as_f64().unwrap(), row[4].as_f64().unwrap());
    assert!(cut > 0.0 && near(net + cut, 1.0, 1e-9), "{row:?}");
    assert!(near(row[5].as_f64().unwrap(), net * 0.005, 1e-9), "{row:?}");
    assert_eq!(row[6], "exterior");
    let _ = w;
}

#[test]
fn drawing_an_area_changes_nothing_of_its_host_in_ifc() {
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000})));
    let host_data = |m: &Model| {
        let text = crate::ifc::export(m);
        text.lines()
            .filter(|line| {
                ["=IFCWALL(", "=IFCEXTRUDEDAREASOLID(", "=IFCQUANTITYAREA('NetSideArea'", "=IFCQUANTITYVOLUME('NetVolume'"]
                    .iter()
                    .any(|entity| line.contains(entity))
            })
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let before = host_data(&s.model);
    assert!(before.iter().any(|line| line.contains("=IFCWALL(")));
    run(&mut s, "survey", json!({"name": "First", "method": "visual"}));
    run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior", "outline": [[0, 0], [500, 0], [500, 500], [0, 500]], "condition": "graffiti", "survey": "First"}),
    );
    assert_eq!(host_data(&s.model), before);
}

/// A file saved before survey areas (format 20): it opens with nothing left out, and the survey work adds nothing to it when
/// it is saved again (no surveys, survey areas or shaped walls), and saving it once more gives the same bytes.
#[test]
fn a_file_from_before_survey_areas_opens_and_saves_with_nothing_of_the_survey_added() {
    let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/format20-before-surveys.bimcraft");
    let dir = tempfile::tempdir().unwrap();
    let (to, again) = (dir.path().join("once.bimcraft"), dir.path().join("twice.bimcraft"));
    let mut s = Session::new();
    let opened = run(&mut s, "open", json!({"path": from.to_string_lossy()}));
    assert!(opened["left_out"].as_array().is_none_or(|l| l.is_empty()), "{opened}");
    run(&mut s, "save", json!({"path": to.to_string_lossy()}));
    let saved: Value = serde_json::from_slice(&std::fs::read(&to).unwrap()).unwrap();
    assert!(saved.get("surveys").is_none(), "no surveys");
    let elements = saved["elements"].as_object().map(|o| o.values().cloned().collect::<Vec<_>>()).unwrap_or_default();
    assert!(elements.iter().all(|e| e["category"] != "surveyarea" && e.get("shape").is_none()), "nothing of the survey");
    assert!(elements.iter().any(|e| e["category"] == "wall"), "it has walls");
    let mut s2 = Session::new();
    run(&mut s2, "open", json!({"path": to.to_string_lossy()}));
    run(&mut s2, "save", json!({"path": again.to_string_lossy()}));
    assert!(std::fs::read(&to).unwrap() == std::fs::read(&again).unwrap(), "saved twice, the same bytes");
    // Its walls, floor, roof and column have faces to survey.
    let curved = s.model.elements.iter().find(|(_, e)| matches!(e, Element::Wall(w) if w.arc != 0.0)).map(|(id, _)| *id).unwrap();
    assert_eq!(s.model.faces_of(s.model.guid(curved)).len(), 6);
}

/// The area's outline in space, its points rounded to a micron and sorted, to compare as a set.
fn points_of(s: &Session, a: Id) -> Vec<[i64; 3]> {
    let r = s.model.survey_resolved(area_of(s, a));
    let mut out: Vec<[i64; 3]> = r.outline.iter().map(|p| p.map(|c| (c * 1000.0).round() as i64)).collect();
    out.sort_unstable();
    out
}

fn mirrored_x(points: &[[i64; 3]], x: i64) -> Vec<[i64; 3]> {
    let mut out: Vec<[i64; 3]> = points.iter().map(|p| [2 * x * 1000 - p[0], p[1], p[2]]).collect();
    out.sort_unstable();
    out
}

#[test]
fn a_flipped_wall_keeps_its_areas_where_they_are_on_its_other_side() {
    let (mut s, w, a) = crusted();
    let before = points_of(&s, a);
    run(&mut s, "flip", json!({"ids": [w]}));
    assert_eq!(area_of(&s, a).face, crate::face::FaceId::Interior);
    assert_eq!(points_of(&s, a), before);
    let r = s.model.survey_resolved(area_of(&s, a));
    assert!(r.conflict.is_none() && near(r.area, 1e6, 1e-6), "{r:?}");
    // An area on its start goes to its end, as far across from its exterior as it was from its interior.
    let end =
        first(&run(&mut s, "survey_area", json!({"host": w, "face": "start", "outline": [[20, 100], [60, 100], [60, 300], [20, 300]]})));
    let before = points_of(&s, end);
    run(&mut s, "flip", json!({"ids": [w]}));
    assert_eq!(area_of(&s, end).face, crate::face::FaceId::End);
    assert_eq!(points_of(&s, end), before);
    assert_eq!(area_of(&s, a).face, crate::face::FaceId::Exterior);
}

#[test]
fn a_mirrored_wall_takes_its_areas_with_it_from_its_other_end() {
    let (mut s, w, a) = crusted();
    let before = points_of(&s, a);
    run(&mut s, "mirror", json!({"ids": [w], "axis": [[8000, 0], [8000, 1000]]}));
    assert_eq!(points_of(&s, a), mirrored_x(&before, 8000));
    assert!(s.model.survey_resolved(area_of(&s, a)).conflict.is_none());
    // Selected with it, the same.
    let before = points_of(&s, a);
    run(&mut s, "mirror", json!({"ids": [w, a], "axis": [[0, 0], [0, 1000]]}));
    assert_eq!(points_of(&s, a), mirrored_x(&before, 0));
}

#[test]
fn an_area_on_a_top_goes_with_its_host_moved_turned_and_mirrored() {
    let mut s = Session::new();
    let f = first(&run(&mut s, "floor", json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]]})));
    let a = first(&run(
        &mut s,
        "survey_area",
        json!({"host": f, "face": "top", "outline": [[1000, 1000], [2000, 1000], [2000, 1500], [1000, 1500]], "condition": "deposit"}),
    ));
    let before = points_of(&s, a);
    run(&mut s, "move", json!({"ids": [f], "by": [500, 0]}));
    let moved: Vec<[i64; 3]> = before.iter().map(|p| [p[0] + 500_000, p[1], p[2]]).collect();
    assert_eq!(points_of(&s, a), moved);
    run(&mut s, "mirror", json!({"ids": [f], "axis": [[10000, 0], [10000, 1000]]}));
    assert_eq!(points_of(&s, a), mirrored_x(&moved, 10000));
    run(&mut s, "rotate", json!({"ids": [f], "about": [0, 0], "angle": 90}));
    let r = s.model.survey_resolved(area_of(&s, a));
    assert!(r.conflict.is_none() && near(r.area, 500_000.0, 1e-3), "{r:?}");
    // A column's top too.
    run(&mut s, "type", json!({"category": "column", "name": "Pier 600", "width": 600, "depth": 600}));
    let c = first(&run(&mut s, "column", json!({"at": [20000, 0], "type": "Pier 600", "height": 3000})));
    let on = first(&run(
        &mut s,
        "survey_area",
        json!({"host": c, "face": "top", "outline": [[19800, -200], [20000, -200], [20000, 0], [19800, 0]]}),
    ));
    run(&mut s, "move", json!({"ids": [c], "by": [0, 3000]}));
    let r = s.model.survey_resolved(area_of(&s, on));
    assert!(r.conflict.is_none() && near(r.outline[0][1], 2800.0, 1e-6), "{r:?}");
}

#[test]
fn an_area_copied_with_its_host_is_on_the_copy() {
    let (mut s, w, a) = crusted();
    let made = run(&mut s, "copy", json!({"ids": [w, a], "by": [0, 5000]}));
    let copies: Vec<Id> = made["ids"].as_array().unwrap().iter().filter_map(Value::as_u64).collect();
    let copy = copies.iter().copied().find(|id| matches!(s.model.elements.get(*id), Some(Element::SurveyArea(_)))).unwrap();
    let wall = copies.iter().copied().find(|id| s.model.wall(*id).is_some()).unwrap();
    assert_eq!(area_of(&s, copy).host, s.model.guid(wall));
    let moved: Vec<[i64; 3]> = points_of(&s, a).iter().map(|p| [p[0], p[1] + 5_000_000, p[2]]).collect();
    assert_eq!(points_of(&s, copy), moved);
}

#[test]
fn an_outline_of_many_points_crossing_itself_and_holes_that_overlap_or_leave_it_are_refused() {
    let (mut s, w, _) = crusted();
    // A circle of 2000 points, its last two swapped: a bow tie at the end of a long ring.
    let mut ring: Vec<[f64; 2]> = (0..2000)
        .map(|i| {
            let a = std::f64::consts::TAU * f64::from(i) / 2000.0;
            [3000.0 + 1000.0 * a.cos(), 1500.0 + 1000.0 * a.sin()]
        })
        .collect();
    ring.swap(1997, 1998);
    let e = err(&mut s, "survey_area", json!({"host": w, "face": "exterior", "outline": ring}));
    assert!(e.contains("crosses itself"), "{e}");
    let outline = json!([[0, 0], [2000, 0], [2000, 2000], [0, 2000]]);
    let a = json!([[100, 100], [600, 100], [600, 600], [100, 600]]);
    let b = json!([[500, 500], [900, 500], [900, 900], [500, 900]]);
    let e = err(&mut s, "survey_area", json!({"host": w, "face": "exterior", "outline": outline, "holes": [a, b]}));
    assert!(e.contains("overlap"), "{e}");
    // An L whose hole's corners are all in it, but whose edge crosses its notch.
    let ell = json!([[0, 0], [2000, 0], [2000, 1000], [1000, 1000], [1000, 2000], [0, 2000]]);
    let across = json!([[1500, 500], [1800, 500], [500, 1800], [500, 1500]]);
    let e = err(&mut s, "survey_area", json!({"host": w, "face": "exterior", "outline": ell, "holes": [across]}));
    assert!(e.contains("inside its outline"), "{e}");
    // Holes apart, inside it: fine.
    let c = json!([[1200, 1200], [1500, 1200], [1500, 1500], [1200, 1500]]);
    run(&mut s, "survey_area", json!({"host": w, "face": "exterior", "outline": outline, "holes": [a, c]}));
}

#[test]
fn the_survey_patch_reaches_the_physical_chord_at_a_curved_mitre() {
    use crate::{geom, walls};
    let mut s = Session::new();
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 180, "height": 3000})));
    run(&mut s, "wall", json!({"points": [[0, 0], [3000, 0]], "height": 3000}));
    let patch = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "interior",
        "outline": [[-92, 500], [-70, 500], [-70, 1500], [-92, 1500]]}),
    ));
    let survey = area_of(&s, patch);
    let chart = s.model.face_chart(survey.host, survey.face).unwrap();
    // Areas develop on the cylinder. The physical triangles meet the tangent corner of the first chord.
    assert!(near(s.model.survey_resolved(survey).net, 22_000.0 * 1.05, 1e-4));
    let outline = walls::outline_at(&s.model, w, 1000.0);
    let (a, b) = (outline[0], *outline.last().unwrap());
    for (triangles, lift) in
        [(crate::survey_area::ifc_patch(survey, &chart), 0.0), (s.model.survey_decal(survey), crate::survey_area::LIFT)]
    {
        assert!(!triangles.is_empty());
        for p in triangles.iter().flatten() {
            let gap = geom::dist_to_segment(geom::P2(p[0], p[1]), a, b);
            assert!(near(gap, lift, 0.02), "{p:?} is {gap} mm from the chord, expected {lift}");
        }
    }

    // Look obliquely at the chord so the radial displacement shows along the elevation line.
    let view = first(&run(&mut s, "elevation", json!({"start": [-1500, 1000], "end": [-500, -1000]})));
    let elevation = s.model.section_geometry(view).unwrap();
    let survey = area_of(&s, patch);
    let rings = s.model.survey_in_section(survey, &elevation);
    let frame = crate::survey_area::Frame::of(&elevation);
    let centre = geom::P2(2000.0, 0.0);
    for &uv in &survey.outline {
        let [x, y, z] = chart.point(uv);
        let on_chord = geom::line_intersection(centre, geom::P2(x, y), a, b).unwrap();
        let expected = frame.seen([on_chord.0, on_chord.1, z]);
        assert!(rings.iter().flatten().any(|q| q.dist(expected) < 1e-6), "expected {expected:?} on the chord in {rings:?}");
    }
}

#[test]
fn a_survey_aligned_with_the_join_ledges_stops_at_the_notch_in_elevation() {
    let mut s = Session::new();
    run(&mut s, "wall", json!({"points": [[4000, 0], [0, 0]], "base_offset": 1000, "height": 2000}));
    let wall = first(&run(&mut s, "wall", json!({"points": [[0, 0], [0, 4000]], "height": 4000})));
    let view = first(&run(&mut s, "elevation", json!({"on": wall, "at": [3000, 2000]})));
    let id = first(&run(
        &mut s,
        "survey_area",
        json!({"host": wall, "face": "interior", "outline": [[-100, 500], [400, 500], [400, 3500], [-100, 3500]]}),
    ));
    let survey = area_of(&s, id);
    let resolved = s.model.survey_resolved(survey);
    // The survey touches the outer end of both ledges. Between them the face starts at u = 100.
    // Only the 100 mm beyond the original start of the middle band lies off both faces.
    assert!(near(resolved.net, 1_100_000.0, 1e-3) && near(resolved.outside, 200_000.0, 1e-3), "{resolved:?}");
    assert!(resolved.conflict.is_some());
    let elevation = s.model.section_geometry(view).unwrap();
    let rings = s.model.survey_in_section(survey, &elevation);
    let area: f64 = rings.iter().map(|r| crate::geom::area(r)).sum();
    assert!(near(area.abs(), resolved.net, 1e-3), "{rings:?}");
}

#[test]
fn a_short_walls_inner_face_opens_above_two_lower_returns() {
    use crate::{face::FaceId, geom::P2};
    let mut s = Session::new();
    run(&mut s, "wall", json!({"points": [[0, 3000], [0, 0]], "height": 3000}));
    let w = first(&run(&mut s, "wall", json!({"points": [[0, 0], [150, 0]], "height": 6000})));
    run(&mut s, "wall", json!({"points": [[150, 0], [150, 3000]], "height": 3000}));

    // The returns consume 100 mm each at the bottom. Only the 350 mm wide face above them remains.
    let side = s.model.face_chart(s.model.guid(w), FaceId::Exterior).unwrap();
    assert_eq!(side.outline.len(), 1);
    assert!(side.outline[0].iter().all(|q| q.1 >= 3000.0), "{:?}", side.outline);
    assert!(near(side.area(), 350.0 * 3000.0, 1e-3), "{}", side.area());
    let patch = first(&run(
        &mut s,
        "survey_area",
        json!({"host": w, "face": "exterior",
        "outline": [[0, 3500], [100, 3500], [100, 3600], [0, 3600]]}),
    ));
    let resolved = s.model.survey_resolved(area_of(&s, patch));
    assert!(near(resolved.net, 10_000.0, 1e-3) && resolved.conflict.is_none(), "{resolved:?}");
    let lower = side.measure(&[P2(0., 500.), P2(100., 500.), P2(100., 600.), P2(0., 600.)], &[]);
    assert!(near(lower.area, 0.0, 1e-3) && near(lower.outside, 10_000.0, 1e-3), "{lower:?}");
}

#[test]
fn a_survey_on_a_short_wall_spans_two_disjoint_visible_bands() {
    use crate::face::FaceId;
    use crate::geom::{self, P2};

    let mut s = Session::new();
    let wall = first(&run(&mut s, "wall", json!({"points": [[0, 0], [150, 0]], "height": 6000})));
    for points in [[[0, 3000], [0, 0]], [[150, 0], [150, 3000]]] {
        run(&mut s, "wall", json!({"points": points, "base_offset": 2000, "height": 2000}));
    }
    let guid = s.model.guid(wall);
    let exterior = s.model.face_chart(guid, FaceId::Exterior).unwrap();
    let interior = s.model.face_chart(guid, FaceId::Interior).unwrap();
    let assert_bands = |rings: &[Vec<P2>], bands: [(f64, f64); 2], width: f64| {
        assert_eq!(rings.len(), bands.len(), "{rings:?}");
        for (lo, hi) in bands {
            assert!(
                rings.iter().any(|r| r.iter().all(|q| (lo - 1e-6..=hi + 1e-6).contains(&q.1))
                    && near(geom::area(r).abs(), width * (hi - lo), 1e-3)),
                "expected a band from {lo} to {hi}, got {rings:?}"
            );
        }
    };
    // Both inner mitres take 100 mm in the middle band. The square caps above and below reach 100 mm past each end.
    assert_bands(&exterior.outline, [(0.0, 2000.0), (4000.0, 6000.0)], 350.0);
    assert!(near(exterior.area(), 1_400_000.0, 1e-3));
    assert_eq!(interior.outline.len(), 1, "{:?}", interior.outline);
    assert!(near(interior.area(), 2_100_000.0, 1e-3));

    let outline = [[0.0, 1000.0], [150.0, 1000.0], [150.0, 5000.0], [0.0, 5000.0]];
    let uv = outline.map(|[u, v]| P2(u, v));
    for (chart, area, outside) in [(&exterior, 300_000.0, 300_000.0), (&interior, 600_000.0, 0.0)] {
        let m = chart.measure(&uv, &[]);
        assert!(near(m.area, area, 1e-3) && near(m.outside, outside, 1e-3), "{:?}: {m:?}", chart.face);
    }

    let view = first(&run(&mut s, "elevation", json!({"on": wall, "at": [75, 4000]})));
    let id = first(&run(&mut s, "survey_area", json!({"host": wall, "face": "exterior", "outline": outline})));
    let elevation = s.model.section_geometry(view).unwrap();
    let rings = s.model.survey_in_section(area_of(&s, id), &elevation);
    assert_bands(&rings, [(1000.0, 2000.0), (4000.0, 5000.0)], 150.0);
}

#[test]
fn a_survey_follows_both_terminal_chords_where_a_curved_join_steps() {
    use crate::{geom, walls};

    let mut s = Session::new();
    let wall = first(&run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]], "arc": 180, "height": 6000})));
    run(&mut s, "wall", json!({"points": [[0, 0], [3000, 0]], "height": 3000}));
    let step = 3000.0;
    let (lo, hi) = (2400.0, 3700.0);
    let patch = first(&run(
        &mut s,
        "survey_area",
        json!({"host": wall, "face": "exterior", "outline": [[110, lo], [120, lo], [120, hi], [110, hi]]}),
    ));
    let view = first(&run(&mut s, "elevation", json!({"start": [1500, -1200], "end": [500, 800]})));
    let survey = area_of(&s, patch);
    let chart = s.model.face_chart(survey.host, survey.face).unwrap();
    let elevation = s.model.section_geometry(view).unwrap();
    let frame = crate::survey_area::Frame::of(&elevation);
    let rings = s.model.survey_in_section(survey, &elevation);

    // Below the step the arc ends at the mitre. Above, its square cap reaches the return's far side.
    let chords = [1000.0, 5000.0].map(|z| {
        let corner = *walls::cap_at(&s.model, wall, false, z).last().unwrap();
        let outline = walls::outline_at(&s.model, wall, z);
        let i = outline.iter().position(|p| p.dist(corner) < 1e-6).unwrap();
        (corner, outline[i + 1])
    });
    assert!(chords[0].0.dist(chords[1].0) > 100.0, "{chords:?}");
    let centre = geom::P2(2000.0, 0.0);
    for ((a, b), height) in chords.into_iter().zip([lo, hi]) {
        for (u, z) in [(110.0, height), (120.0, height), (110.0, step), (120.0, step)] {
            let [x, y, _] = chart.point(geom::P2(u, z));
            let p = geom::line_intersection(centre, geom::P2(x, y), a, b).unwrap();
            assert!(geom::dist_to_segment(p, a, b) < 1e-6, "{p:?} lies beyond {a:?} to {b:?}");
            let expected = frame.seen([p.0, p.1, z]);
            assert!(rings.iter().flatten().any(|q| q.dist(expected) < 1e-6), "missing {expected:?} in {rings:?}");
        }
    }

    let mut seen = [false; 2];
    for triangle in crate::survey_area::ifc_patch(survey, &chart) {
        let upper = triangle.iter().any(|p| p[2] > step + 1e-6);
        let band = usize::from(upper);
        let (a, b) = chords[band];
        for [x, y, z] in triangle {
            assert!(if upper { z >= step - 1e-6 } else { z <= step + 1e-6 }, "{triangle:?} crosses the step");
            assert!(geom::dist_to_segment(geom::P2(x, y), a, b) < 1e-6, "{triangle:?} leaves the chord of band {band}");
        }
        seen[band] = true;
    }
    assert_eq!(seen, [true; 2]);
}
