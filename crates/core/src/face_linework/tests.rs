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
        json!({"curves": vec![json!({"centre": [0, 0], "radius": 900_000_000.0}); MAX_DRAWN_POINTS / crate::curves::MAX_DRAWN + 1]}),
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
fn a_plain_rectangle_skips_clipping_only_in_its_interior() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let id = stroke(&mut s, host);
    let mut a = linework(&s.model, id).clone();
    let mut chart = s.model.face_chart(a.host, a.face).unwrap();
    let ring = vec![P2(20., 200.), P2(120., 210.), P2(100., 500.), P2(40., 450.)];
    for closed in [true, false] {
        let curve = Curve::Poly { points: ring.clone(), arcs: Vec::new(), closed };
        let original: Vec<_> = curve.samples().into_iter().map(|(_, p)| p).collect();
        assert_eq!(curve.points(), original);
        assert_eq!(curve.drawn_len(), original.len());
        a.curves = vec![curve];
        assert_eq!(a.clipped_paths(&chart), vec![original.clone()]);
        assert!(!a.clip_to_limit(&chart, original.len()).1);
        assert!(a.clip_to_limit(&chart, original.len() - 1).1);
        assert_eq!(chart.lift_path(&original, 0.1), original.iter().map(|&p| chart.point(p)).collect::<Vec<_>>());
    }
    let rect = FaceRect::new(&chart).unwrap();
    assert!(rect.contains(&ring));
    assert!(!rect.contains(&[P2(0., 300.)]));
    assert!(!rect.contains(&[P2(-10., 300.)]));
    chart.outline[0].reverse();
    assert!(FaceRect::new(&chart).unwrap().contains(&ring));
    chart.openings.push(ring);
    assert!(FaceRect::new(&chart).is_none());
    chart.openings.clear();
    chart.outline[0][0].0 += 1.;
    assert!(FaceRect::new(&chart).is_none());
}

#[test]
fn drawing_point_and_chord_budgets_are_independent() {
    let poly = |n: usize| Curve::Poly { points: (0..n).map(|i| P2(5. * i as f64, 0.)).collect(), arcs: Vec::new(), closed: false };
    let mut curves = vec![poly(MAX_POINTS); MAX_CURVE_POINTS / MAX_POINTS];
    curves.push(poly(MAX_CURVE_POINTS % MAX_POINTS));
    check_curves("at limit", &curves).unwrap();
    curves.push(poly(2));
    assert!(check_curves("over limit", &curves).unwrap_err().contains("curve points"));
    let circle = Curve::Circle { centre: P2(0., 0.), radius: 1_000_000. };
    let circles = vec![circle.clone(); MAX_DRAWN_POINTS / circle.drawn_len() + 1];
    assert!(check_curves("too many chords", &circles).unwrap_err().contains("drawn points"));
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
    let mut huge = linework(&s.model, id).clone();
    assert!(!huge.clipped_strokes(&chart).1);
    huge.curves.push(Curve::line(P2(0., 500.), P2(period * (MAX_TURNS + 1.), 500.)));
    let (kept, incomplete) = huge.clipped_strokes(&chart);
    assert!(incomplete);
    assert_eq!(kept, paths);
    assert!(crate::render::face_linework::decal(&s.model, &huge).unwrap().2);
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

#[test]
fn stone_records_from_unfilled_loops_keep_holes_metadata_and_one_undo() {
    use crate::survey_area::SurveyKind;
    let mut s = Session::new();
    let host = wall(&mut s);
    run(&mut s, "survey", json!({"name": "North elevation", "method": "visual"}));
    let source = run(
        &mut s,
        "face_linework",
        json!({"host": host, "face":"exterior", "style":"Thin Lines", "curves":[
            {"points":[[100,100],[1100,100],[1100,1100],[100,1100]],"closed":true},
            {"points":[[300,300],[500,300],[500,500],[300,500]],"closed":true},
            {"start":[1300,100],"end":[1800,100]},
            {"start":[1800,600],"end":[1800,100]},
            {"start":[1800,600],"end":[1300,600]},
            {"start":[1300,100],"end":[1300,600]}
        ]}),
    )["id"]
        .as_u64()
        .unwrap();
    let guid = s.model.guid(source);
    let drawing = linework(&s.model, source).clone();
    let reply = run(
        &mut s,
        "survey_area",
        json!({"from_linework":guid,"item":"Stone","condition":"crust","severity":3,
        "survey":"North elevation","description":"Limestone","intervention":"Clean","depth":12,"photos":["img/block.jpg"]}),
    );
    let ids: Vec<Id> = serde_json::from_value(reply["ids"].clone()).unwrap();
    assert_eq!(ids.len(), 2);
    assert_eq!(linework(&s.model, source), &drawing);
    let text = s.model.to_json().unwrap();
    let (reopened, left) = Model::read(&text).unwrap();
    assert!(left.is_empty());
    assert_eq!(linework(&reopened, source), &drawing);
    for (&id, (area, holes)) in ids.iter().zip([(960_000.0, 1), (250_000.0, 0)]) {
        let Some(Element::SurveyArea(a)) = reopened.elements.get(id) else { panic!("missing item {id}") };
        assert_eq!((a.host, a.face), (drawing.host, drawing.face));
        assert_eq!(a.kind, SurveyKind::Item("Stone".into()));
        assert_eq!(serde_json::to_value(a).unwrap()["source_linework"], json!(guid));
        assert_eq!(a.holes.len(), holes);
        assert_eq!(a.condition, Some(crate::decay::Decay::Crust));
        assert_eq!(a.severity, Some(3));
        assert_eq!(a.description, "Limestone");
        assert_eq!(a.intervention, "Clean");
        assert_eq!(a.survey.as_deref(), Some("North elevation"));
        assert_eq!(a.photos, ["img/block.jpg"]);
        let r = reopened.survey_resolved(a);
        assert!((r.net - area).abs() < 1e-6 && r.conflict.is_none(), "{r:?}");
        assert_eq!(r.volume, Some(12.0 * area));
    }
    run(&mut s, "undo", json!({}));
    assert!(ids.iter().all(|id| s.model.elements.get(*id).is_none()));
    assert_eq!(linework(&s.model, source), &drawing);
    run(&mut s, "redo", json!({}));
    run(&mut s, "delete", json!({"ids":[source]}));
    for id in &ids {
        assert_eq!(run(&mut s, "survey_area", json!({"id":id}))["source_linework"], json!(guid));
    }
    let (reopened, left) = Model::read(&s.model.to_json().unwrap()).unwrap();
    assert!(left.is_empty());
    assert!(reopened.elements.get(guid).is_none());
    for id in &ids {
        let Some(Element::SurveyArea(a)) = reopened.elements.get(*id) else { panic!("missing item {id}") };
        assert_eq!(a.source_linework, Some(guid));
    }
    run(&mut s, "delete", json!({"ids":[host]}));
    assert!(ids.iter().all(|id| s.model.elements.get(*id).is_none()));
}

#[test]
fn a_stone_record_uses_the_developed_radius_of_a_filled_circle_on_an_arc() {
    let mut s = Session::new();
    let host = run(&mut s, "wall", json!({"points":[[0,0],[4000,0]],"height":3000,"arc":180}))["ids"][0].as_u64().unwrap();
    let source = run(
        &mut s,
        "face_linework",
        json!({"host":host,"face":"exterior","style":"Thin Lines","fill":"Solid fill",
        "curves":[{"centre":[2000,1100],"radius":400}]}),
    )["id"]
        .as_u64()
        .unwrap();
    let item = run(&mut s, "survey_area", json!({"from_linework":source,"item":"Brick"}))["ids"][0].as_u64().unwrap();
    let Some(Element::SurveyArea(a)) = s.model.elements.get(item) else { panic!("missing item") };
    let area = s.model.survey_resolved(a);
    assert!((area.net / (std::f64::consts::PI * 400.0 * 400.0) - 1.0).abs() < 0.01, "{area:?}");
    assert!(a.outline.iter().all(|q| ((0.95 * (q.0 - 2000.0)).hypot(q.1 - 1100.0) - 400.0).abs() < 1e-5));
}

#[test]
fn stone_records_require_only_closed_loops_and_never_partly_record_a_sketch() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let source = stroke(&mut s, host);
    let input = json!({"from_linework":source, "item":"Stone"});
    for extra in [json!({"start":[0,0],"end":[250,0]}), json!({"points":[[10,10],[200,250],[10,250],[200,10]],"closed":true})] {
        run(&mut s, "face_linework", json!({"id":source,"curves":[{"centre":[1500,1000],"radius":100},extra]}));
        let before = s.model.clone();
        let err = s.execute("survey_area", &input).unwrap_err();
        assert!(err.contains("closed"), "{err}");
        assert_eq!(s.model, before);
    }
    run(&mut s, "face_linework", json!({"id":source,"curves":[{"centre":[1500,1000],"radius":100}]}));
    let before = s.model.clone();
    let history = s.history().len();
    for other in [
        json!({"id":source}),
        json!({"host":host}),
        json!({"face":"interior"}),
        json!({"outline":[]}),
        json!({"holes":[]}),
        json!({"item":null}),
        json!({"item":" "}),
        json!({"from_linework":host}),
        json!({"severity":7}),
        json!({"survey":"Missing"}),
    ] {
        let mut bad = input.clone();
        bad.as_object_mut().unwrap().extend(other.as_object().unwrap().clone());
        assert!(s.execute("survey_area", &bad).is_err(), "{bad}");
        assert_eq!(s.model, before);
        assert_eq!(s.history().len(), history);
    }
    assert!(s.execute("survey_area", &json!({"from_linework":source})).is_err());
}

#[test]
fn shared_joints_explain_why_they_cannot_be_recorded_as_separate_stones() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let source = run(
        &mut s,
        "face_linework",
        json!({"host":host,"face":"exterior","style":"Thin Lines","curves":[
            {"points":[[0,0],[500,0],[1000,0],[1000,500],[500,500],[0,500]],"closed":true},
            {"start":[500,0],"end":[500,500]}
        ]}),
    )["id"]
        .as_u64()
        .unwrap();
    let before = s.model.clone();
    let why = s.execute("survey_area", &json!({"from_linework":source,"item":"Stone"})).unwrap_err();
    assert!(why.contains("shared joint networks"), "{why}");
    assert_eq!(s.model, before);
}

#[test]
fn stone_records_do_not_silently_drop_a_stroke_that_welds_to_one_point() {
    let mut s = Session::new();
    let host = wall(&mut s);
    // The tiny open arc is longer than 1 mm, but its chord and all its samples weld to one point.
    let tiny = json!({"centre":[2000,1000],"radii":[1.1,1.1],"span":[0,54]});
    for curves in [json!([tiny]), json!([tiny,{"centre":[800,900],"radius":100}])] {
        let id = run(&mut s, "face_linework", json!({"host":host,"face":"exterior","style":"Thin Lines","curves":curves}))["id"]
            .as_u64()
            .unwrap();
        let before = s.model.clone();
        let why = s.execute("survey_area", &json!({"from_linework":id,"item":"Stone"})).unwrap_err();
        assert!(why.contains("closed"), "{why}");
        assert_eq!(s.model, before);
    }
}

#[test]
fn stone_records_bound_the_total_size_of_repeated_survey_data() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let curves: Vec<_> = (0..256)
        .map(|i| {
            let x = 20 * i;
            json!({"points":[[x,100],[x+10,100],[x+10,110],[x,110]],"closed":true})
        })
        .collect();
    let id =
        run(&mut s, "face_linework", json!({"host":host,"face":"exterior","style":"Thin Lines","curves":curves}))["id"].as_u64().unwrap();
    let before = s.model.clone();
    let photos: Vec<_> = (0..64).map(|i| format!("{}-{i}.jpg", "石".repeat(240))).collect();
    let long = "石".repeat(4000);
    let error = s
        .execute(
            "survey_area",
            &json!({"from_linework":id,"item":"Stone","photos":photos,
        "description":long,"intervention":long}),
        )
        .unwrap_err();
    assert!(error.contains("survey data"), "{error}");
    assert_eq!(s.model, before);
}

#[test]
fn stone_records_on_an_interior_face_keep_the_island_inside_a_hole() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let square = |a, b| json!({"points":[[a,a],[b,a],[b,b],[a,b]],"closed":true});
    let source = run(
        &mut s,
        "face_linework",
        json!({"host":host,"face":"interior","style":"Thin Lines",
        "curves":[square(900,1100),square(200,1800),square(600,1400)]}),
    )["id"]
        .as_u64()
        .unwrap();
    let out = run(&mut s, "survey_area", json!({"from_linework":source,"item":"Stone"}));
    let mut sizes = Vec::new();
    for id in out["ids"].as_array().unwrap() {
        let Some(Element::SurveyArea(area)) = s.model.elements.get(id.as_u64().unwrap()) else { panic!("missing item") };
        assert_eq!(area.face, FaceId::Interior);
        assert_eq!(area.source_linework, Some(s.model.guid(source)));
        sizes.push((area.holes.len(), s.model.survey_resolved(area).net));
    }
    sizes.sort_by_key(|s| s.0);
    assert_eq!(sizes, [(0, 40_000.), (1, 1_920_000.)]);
}

fn stone_source(m: &Model, item: Id) -> Option<Guid> {
    let Some(Element::SurveyArea(a)) = m.elements.get(item) else { panic!("missing item") };
    a.source_linework
}

#[test]
fn stone_records_copied_with_the_drawing_follow_its_copy_but_never_require_it() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let source = run(
        &mut s,
        "face_linework",
        json!({"host":host,"face":"exterior","style":"Thin Lines",
        "curves":[{"centre":[1000,1000],"radius":200}]}),
    )["id"]
        .as_u64()
        .unwrap();
    let item = run(&mut s, "survey_area", json!({"from_linework":source,"item":"Stone"}))["ids"][0].as_u64().unwrap();
    let original = s.model.guid(source);
    // The survey item's GUID is read-only. Check the actual stored reference type as well.
    let mut invalid = (*s.model).clone();
    let Some(Element::SurveyArea(a)) = invalid.elements.get_mut(item) else { panic!("missing item") };
    a.source_linework = Some(s.model.guid(host));
    assert!(invalid.check().unwrap_err().contains("source drawing"));
    let mut pasted = (*s.model).clone();
    let inserted = crate::insert::insert(&mut pasted, &s.model, &[item, source]).unwrap();
    let new_source = pasted.guid(inserted.ids[&source]);
    assert_ne!(new_source, original);
    assert_eq!(stone_source(&pasted, inserted.ids[&item]), Some(new_source));
    pasted.check().unwrap();
    // List the item first so the drawing's copy is only known at the end of the command.
    let copied = run(&mut s, "copy", json!({"ids":[host,item,source],"by":[0,6000]}));
    let copied_id = |index: usize| copied["ids"][index].as_u64().unwrap();
    let (new_item, new_drawing) = (copied_id(1), copied_id(2));
    let copied_guid = s.model.guid(new_drawing);
    assert_eq!(stone_source(&s.model, new_item), Some(copied_guid));
    assert_eq!(stone_source(&s.model, item), Some(original));
    run(&mut s, "delete", json!({"ids":[new_drawing]}));
    assert_eq!(stone_source(&s.model, new_item), Some(copied_guid));
    assert!(s.model.check().is_ok());
}

mod dxf_on_face;
mod stone_perf;
