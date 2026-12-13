use super::*;
use crate::engine::Session;
use crate::model::{Element, FORMAT, Id};
use serde_json::{Value, json};

fn run(s: &mut Session, c: &str, p: Value) -> Value {
    s.execute(c, &p).unwrap_or_else(|e| panic!("{c}: {e}"))
}

fn wall(s: &mut Session) -> Id {
    run(s, "wall", json!({"points": [[0, 0], [6000, 0]], "height": 3000}))["ids"][0].as_u64().unwrap()
}

fn stroke(s: &mut Session, host: Id) -> Id {
    run(
        s,
        "face_linework",
        json!({"host": host, "face": "exterior", "curves": [{"start": [500, 1400], "end": [4500, 1400]}], "style": "Thin Lines"}),
    )["id"]
        .as_u64()
        .unwrap()
}

fn linework(m: &Model, id: Id) -> &FaceLinework {
    match m.elements.get(id) {
        Some(Element::FaceLinework(a)) => a,
        other => panic!("{id} is not face linework: {other:?}"),
    }
}

#[test]
fn a_filled_sketch_keeps_its_curves_and_library_references_in_the_file() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let id = stroke(&mut s, host);
    let style_id = s.model.library.id(&crate::library::Kind::LineStyle, "Thin Lines");
    let fill_id = s.model.library.id(&crate::library::Kind::FillPattern, "Solid fill");
    assert!(style_id.is_some() && fill_id.is_some());
    let update = json!({"id": id, "detail": "fine", "fill": "Solid fill", "curves": [
        {"points": [[200, 200], [2200, 200], [2200, 2200], [200, 2200]], "closed": true},
        {"centre": [1000, 1000], "radius": 300}
    ]});
    run(&mut s, "face_linework", update);
    let a = linework(&s.model, id);
    assert_eq!(a.region().unwrap().holes.len(), 1);
    assert_eq!(a.detail, Detail::Fine);
    assert!(!a.outside(&s.model));
    let text = s.model.to_json().unwrap();
    let mut file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["format"], FORMAT);
    let saved = &file["elements"][&id.to_string()];
    assert_eq!(saved["category"], "facelinework");
    assert_eq!(saved["host"], json!(s.model.guid(host)));
    assert_ne!(saved["style"], "Thin Lines");
    assert_ne!(saved["fill"], "Solid fill");
    let (loaded, left) = Model::read(&text).unwrap();
    assert!(left.is_empty());
    assert_eq!(linework(&loaded, id), a);
    file["elements"][&id.to_string()]["curves"][0]["future"] = json!(true);
    let (loaded, left) = Model::read(&file.to_string()).unwrap();
    assert_eq!(left, [format!("/elements/{id}/curves/0/future")]);
    assert_eq!(linework(&loaded, id), a);
    assert_eq!(run(&mut s, "face_linework", json!({"id": id}))["outside"], false);
    run(&mut s, "face_linework", json!({"id": id, "fill": null}));
    assert!(linework(&s.model, id).fill.is_none());
    run(&mut s, "undo", json!({}));
    assert_eq!(linework(&s.model, id).fill.as_deref(), Some("Solid fill"));
    run(&mut s, "undo", json!({}));
    assert_eq!(linework(&s.model, id).detail, Detail::Coarse);
    assert!(linework(&s.model, id).fill.is_none());
    run(&mut s, "undo", json!({}));
    assert!(s.model.elements.get(id).is_none());
}

#[test]
fn invalid_updates_roll_back_and_a_malformed_host_cannot_recurse() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let id = stroke(&mut s, host);
    let before = s.model.clone();
    for input in [
        json!({"style": "Missing"}),
        json!({"fill": "Missing"}),
        json!({"fill": "Solid fill"}),
        json!({"host": id}),
        json!({"host": 999999}),
        json!({"face": "side"}),
        json!({"curves": [{"start": [0, 0], "end": [1e30, 0]}]}),
        json!({"curves": [{"start": [0, 0], "end": [10, 0], "arcs": [10]}]}),
        json!({"curves": [{"points": [[0, 0], [10, 0]], "arcs": vec![0; MAX_POINTS + 1]}]}),
        json!({"curves": vec![json!({"centre": [0, 0], "radius": 900_000_000.0}); 4]}),
        json!({"curves": vec![json!({"start": [0, 0], "end": [10, 0]}); MAX_POINTS + 1]}),
    ] {
        let mut p = input.as_object().unwrap().clone();
        p.insert("id".into(), json!(id));
        assert!(s.execute("face_linework", &Value::Object(p.clone())).is_err(), "accepted keys {:?}", p.keys());
        assert_eq!(s.model, before);
    }
    let mut malformed = (*before).clone();
    let guid = malformed.guid(id);
    let Some(Element::FaceLinework(a)) = malformed.elements.get_mut(id) else { panic!("missing linework") };
    a.host = guid;
    assert!(malformed.check().is_err());
    assert!(malformed.level_of(malformed.elements.get(id).unwrap()).is_none());
    assert!(linework(&malformed, id).outside(&malformed));
    let mut bad_curve = (*before).clone();
    let Some(Element::FaceLinework(a)) = bad_curve.elements.get_mut(id) else { panic!("missing linework") };
    a.curves = vec![Curve::Circle { centre: P2(0.0, 0.0), radius: f64::NAN }];
    assert!(bad_curve.check().is_err());
}

#[test]
fn strokes_go_with_the_host_and_copy_to_its_copy() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let id = stroke(&mut s, host);
    let start = |m: &Model, id| {
        let a = linework(m, id);
        m.face_chart(a.host, a.face).unwrap().point(a.curves[0].start())
    };
    assert_eq!(start(&s.model, id), [500.0, 100.0, 1400.0]);
    run(&mut s, "move", json!({"ids": [host], "by": [0, 1000]}));
    assert_eq!(start(&s.model, id), [500.0, 1100.0, 1400.0]);
    run(&mut s, "rotate", json!({"ids": [host], "about": [0, 0], "angle": 90}));
    assert_eq!(start(&s.model, id), [-1100.0, 500.0, 1400.0]);
    let made = run(&mut s, "copy", json!({"ids": [host], "by": [3000, 0]}));
    let ids = made["ids"].as_array().unwrap();
    let copied_host = ids[0].as_u64().unwrap();
    let copied_stroke = ids[1].as_u64().unwrap();
    assert_eq!(linework(&s.model, copied_stroke).host, s.model.guid(copied_host));
    assert_eq!(start(&s.model, copied_stroke), [1900.0, 500.0, 1400.0]);
    run(&mut s, "delete", json!({"ids": [host]}));
    assert!(s.model.elements.get(id).is_none());
    assert!(s.model.elements.get(copied_stroke).is_some());
    run(&mut s, "face_linework", json!({"id": copied_stroke, "delete": true}));
    assert!(s.model.elements.get(copied_stroke).is_none());
    run(&mut s, "undo", json!({}));
    assert!(s.model.elements.get(copied_stroke).is_some());
}

#[test]
fn a_stroke_crossing_an_opening_is_kept_with_a_warning() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let id = stroke(&mut s, host);
    run(&mut s, "window", json!({"wall": host, "offset": 3000}));
    let a = linework(&s.model, id);
    assert!(a.outside(&s.model));
    let chart = s.model.face_chart(a.host, a.face).unwrap();
    assert_eq!(a.clipped_paths(&chart).len(), 2);
    assert!(s.model.check().is_ok());
}

#[test]
fn a_stroke_can_cross_the_seam_of_a_round_face_on_any_turn() {
    let mut s = Session::new();
    run(&mut s, "type", json!({"category": "column", "name": "Round shaft", "width": 1000, "round": true}));
    let host = run(&mut s, "column", json!({"at": [0, 0], "height": 3000, "type": "Round shaft"}))["id"].as_u64().unwrap();
    let chart = s.model.face_chart(s.model.guid(host), FaceId::Side(0)).unwrap();
    let period = chart.period().unwrap();
    let id = run(
        &mut s,
        "face_linework",
        json!({"host": host, "face": {"side": 0}, "curves": [{"start": [-period - 100.0, 1500], "end": [-period + 100.0, 1500]}], "style": "Thin Lines"}),
    )["id"]
        .as_u64()
        .unwrap();
    let a = linework(&s.model, id);
    assert!(!a.outside(&s.model));
    let paths = a.clipped_paths(&chart);
    assert_eq!(paths.len(), 2);
    assert!((paths[0][0].0 - (period - 100.0)).abs() < EPS);
    assert!((paths[0][1].0 - period).abs() < EPS);
    assert!(paths[1][0].0.abs() < EPS);
    assert!((paths[1][1].0 - 100.0).abs() < EPS);
}

#[test]
fn mirroring_wall_and_floor_faces_moves_survey_areas_and_linework_together() {
    let mut s = Session::new();
    let host = wall(&mut s);
    check_mirrored_drawings(&mut s, host, FaceId::Exterior, Some(FaceId::Exterior));
    check_mirrored_drawings(&mut s, host, FaceId::Start, Some(FaceId::End));

    let floor = run(&mut s, "floor", json!({"boundary": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]]}))["id"].as_u64().unwrap();
    check_mirrored_drawings(&mut s, floor, FaceId::Side(0), Some(FaceId::Side(2)));
    check_mirrored_drawings(&mut s, floor, FaceId::Side(3), Some(FaceId::Side(3)));
}

#[test]
fn mirroring_column_and_footing_faces_moves_survey_areas_and_linework_together() {
    let mut s = Session::new();
    let round = run(&mut s, "column", json!({"at": [4000, 1000], "type": "Round 300", "angle": 30}))["id"].as_u64().unwrap();
    check_mirrored_drawings(&mut s, round, FaceId::Side(0), Some(FaceId::Side(0)));

    run(&mut s, "type", json!({"category": "column", "name": "Rectangular pier", "width": 550, "depth": 350}));
    let rectangular = run(&mut s, "column", json!({"at": [900, 2000], "type": "Rectangular pier", "angle": 30}))["id"].as_u64().unwrap();
    check_mirrored_drawings(&mut s, rectangular, FaceId::Side(0), Some(FaceId::Side(2)));
    check_mirrored_drawings(&mut s, rectangular, FaceId::Side(1), Some(FaceId::Side(1)));

    run(&mut s, "type", json!({"category": "structuralcolumn", "name": "Steel pier", "profile": "IPE 550"}));
    let profiled = run(&mut s, "structural_column", json!({"at": [800, 700], "type": "Steel pier", "angle": 60}))["id"].as_u64().unwrap();
    check_mirrored_drawings(&mut s, profiled, FaceId::Side(0), None);

    let footing = run(&mut s, "footing", json!({"at": [3000, 4000], "angle": 30}))["id"].as_u64().unwrap();
    check_mirrored_drawings(&mut s, footing, FaceId::Side(0), Some(FaceId::Side(2)));
}

/// The same reflection must take an open stroke and both rings of an area to their reflected model points.
fn check_mirrored_drawings(s: &mut Session, host: Id, face: FaceId, expected: Option<FaceId>) {
    let points = [[20, 20], [80, 20], [80, 60], [20, 60]];
    let hole = [[30, 30], [40, 30], [40, 40], [30, 40]];
    let stroke = run(s, "face_linework", json!({"host": host, "face": face, "curves": [{"points": points}], "style": "Thin Lines"}))["id"]
        .as_u64()
        .unwrap();
    let survey = run(s, "survey_area", json!({"host": host, "face": face, "outline": points, "holes": [hole]}))["id"].as_u64().unwrap();
    let survey_points = |m: &Model| {
        let Some(Element::SurveyArea(a)) = m.elements.get(survey) else { panic!("missing survey area") };
        let chart = m.face_chart(a.host, a.face).unwrap();
        (a.face, a.outline.iter().chain(a.holes.iter().flatten()).map(|q| chart.point(*q)).collect::<Vec<_>>())
    };
    let stroke_points = |m: &Model| {
        let a = linework(m, stroke);
        assert!(!a.outside(m));
        let chart = m.face_chart(a.host, a.face).unwrap();
        a.curves[0].points().into_iter().map(|q| chart.point(q)).collect::<Vec<_>>()
    };
    let before_survey = survey_points(&s.model).1;
    let before_stroke = stroke_points(&s.model);
    run(s, "mirror", json!({"ids": [host], "axis": [[8000, -500], [9000, 500]]}));
    let (to, after_survey) = survey_points(&s.model);
    let after_stroke = stroke_points(&s.model);
    assert_eq!(to, linework(&s.model, stroke).face);
    assert!(expected.is_none_or(|want| want == to), "expected {expected:?}, found {to:?}");
    let compare = |before: Vec<[f64; 3]>, after: Vec<[f64; 3]>| {
        assert_eq!(before.len(), after.len());
        for (p, q) in before.into_iter().zip(after) {
            let target = [p[1] + 8500.0, p[0] - 8500.0, p[2]];
            assert!(target.into_iter().zip(q).all(|(a, b)| (a - b).abs() < 0.001), "{face:?} → {to:?}: {q:?} instead of {target:?}");
        }
    };
    compare(before_survey, after_survey);
    compare(before_stroke, after_stroke);
}

#[test]
fn mirroring_an_unmatched_column_face_is_refused_atomically() {
    for command in ["face_linework", "survey_area"] {
        let mut s = Session::new();
        let other = wall(&mut s);
        run(
            &mut s,
            "type",
            json!({"category": "structuralcolumn", "name": "Unequal angle", "shape": "L", "width": 160, "depth": 100, "thickness": 10}),
        );
        let host =
            run(&mut s, "structural_column", json!({"at": [800, 700], "type": "Unequal angle", "angle": 30}))["id"].as_u64().unwrap();
        // The entire lower leg's outer face has no reflected edge on this section.
        let face = FaceId::Side(0);
        assert!(s.model.face_chart(s.model.guid(host), face).is_some());
        let drawing = match command {
            "face_linework" => json!({"host": host, "face": face, "curves": [{"start": [20, 20], "end": [80, 60]}], "style": "Thin Lines"}),
            _ => json!({"host": host, "face": face, "outline": [[20, 20], [80, 20], [80, 60], [20, 60]]}),
        };
        let drawing = run(&mut s, command, drawing)["id"].as_u64().unwrap();
        let before = s.model.clone();
        let history = s.history().len();
        for copy in [false, true] {
            // Mirror copies bring linework along with its host. Include the survey area to copy it explicitly.
            let mut ids = vec![other, host];
            if copy && command == "survey_area" {
                ids.push(drawing);
            }
            let error = s.execute("mirror", &json!({"ids": ids, "axis": [[0, 0], [0, 1000]], "copy": copy})).unwrap_err();
            assert!(error.contains("can't be mirrored") && error.contains(&host.to_string()), "{error}");
            assert_eq!(s.model, before, "{command}, copy: {copy}");
            assert_eq!(s.history().len(), history);
        }
        run(&mut s, "rotate", json!({"ids": [host], "about": [0, 0], "angle": 90}));
        assert_ne!(s.model, before);
    }
}

mod dxf_on_face;
