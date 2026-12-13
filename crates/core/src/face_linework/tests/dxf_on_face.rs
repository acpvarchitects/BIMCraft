//! Imported elements become ordinary, editable strokes on a face.

use super::*;

const LINE: &str = "0\nLINE\n8\nJoint\n10\n0\n20\n0\n11\n1\n21\n0.25\n";
const TEXT: &str = "0\nTEXT\n8\nJoint\n10\n0\n20\n0\n40\n0.15\n1\nNorth\n";
const CIRCLE: &str = "0\nCIRCLE\n8\nJoint\n10\n0.5\n20\n0.5\n40\n0.1\n";
const ARC: &str = "0\nARC\n8\nJoint\n10\n0\n20\n0\n40\n0.5\n50\n0\n51\n90\n";

fn import(s: &mut Session, test: &str, strokes: &str, angle: f64) -> Id {
    let path = std::env::temp_dir().join(format!("bimcraft-face-{}-{test}.dxf", std::process::id()));
    let header = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n6\n0\nENDSEC\n";
    let layers = "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n0\nLAYER\n2\nJoint\n62\n7\n0\nLAYER\n2\nHide\n62\n1\n0\nENDTAB\n0\nENDSEC\n";
    let file = format!("{header}{layers}0\nSECTION\n2\nENTITIES\n{strokes}0\nENDSEC\n0\nEOF\n");
    std::fs::write(&path, file).unwrap();
    let result = run(s, "import_cad", json!({"path":path, "position":"origin","at":[9400,7200],"layers":["Joint"],"angle":angle}));
    std::fs::remove_file(path).unwrap();
    result["id"].as_u64().unwrap()
}

fn input(host: Id, face: FaceId, cad: impl serde::Serialize) -> Value {
    json!({"host":host,"face":face,"from_cad":cad,"at":[2700,1100],"style":"Thin Lines"})
}

#[test]
fn elevations_read_right_and_up_from_either_side_even_after_flipping_the_wall() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let cad = import(&mut s, "flip", &format!("{LINE}{ARC}"), 0.0);
    for flip in [false, true] {
        if flip {
            run(&mut s, "flip", json!({"ids":[host]}));
        }
        for face in [FaceId::Exterior, FaceId::Interior] {
            let placed = run(&mut s, "face_linework", input(host, face, cad))["id"].as_u64().unwrap();
            let drawing = linework(&s.model, placed);
            let chart = s.model.face_chart(drawing.host, face).unwrap();
            let first = &drawing.curves[0];
            assert_eq!(first.start(), P2(2700., 1100.));
            let (a, b) = (chart.point(first.start()), chart.point(first.end()));
            let n = chart.normal(first.start());
            // With the face normal towards the observer, screen right is up cross normal.
            let right = -(b[0] - a[0]) * n[1] + (b[1] - a[1]) * n[0];
            assert!((right - 1000.).abs() < EPS && (b[2] - a[2] - 250.).abs() < EPS, "{face:?}, flipped={flip}, {a:?} to {b:?}");
            let Curve::Poly { arcs, points, .. } = &drawing.curves[1] else { panic!("lost arc") };
            assert_eq!(arcs.len(), 1);
            let sign = (first.end().0 - first.start().0).signum();
            assert!((arcs[0] - sign * 90.).abs() < EPS);
            assert!(points[0].dist(P2(2700. + sign * 500., 1100.)) < EPS);
            assert!(points[1].dist(P2(2700., 1600.)) < EPS);
        }
    }
}

#[test]
fn floor_uses_plan_axes_and_uses_the_instance_units_layers_and_angle_unless_overridden() {
    let mut s = Session::new();
    let host = run(&mut s, "floor", json!({"boundary":[[0,0],[6000,0],[6000,4000],[0,4000]]}))["id"].as_u64().unwrap();
    let hidden = LINE.replace("Joint", "Hide");
    let poly = "0\nLWPOLYLINE\n8\nJoint\n90\n3\n70\n1\n10\n0\n20\n0\n10\n0.5\n20\n0\n10\n0\n20\n0.5\n";
    let cad = import(&mut s, "plan", &format!("{LINE}{hidden}{CIRCLE}{poly}{TEXT}"), 90.);
    let mut p = input(host, FaceId::Top, s.model.guid(cad));
    let out = run(&mut s, "face_linework", p.clone());
    assert_eq!(out["skipped"], 1);
    let id = out["id"].as_u64().unwrap();
    let drawing = linework(&s.model, id);
    assert_eq!(drawing.curves.len(), 3);
    assert!(drawing.curves[0].end().dist(P2(2450., 2100.)) < EPS);
    let Curve::Circle { centre, radius } = drawing.curves[1] else { panic!("lost circle") };
    assert!(centre.dist(P2(2200., 1600.)) < EPS && (radius - 100.).abs() < EPS);
    assert!(matches!(drawing.curves[2], Curve::Poly { closed: true, .. }));
    p["angle"] = json!(0);
    p["scale"] = json!(2000);
    let id2 = run(&mut s, "face_linework", p)["id"].as_u64().unwrap();
    let drawing = linework(&s.model, id2).clone();
    assert!(drawing.curves[0].end().dist(P2(4700., 1600.)) < EPS);
    run(&mut s, "undo", json!({}));
    assert!(s.model.elements.get(id2).is_none());
    assert!(s.model.elements.get(cad).is_some());
    run(&mut s, "redo", json!({}));
    run(&mut s, "delete", json!({"ids":[cad]}));
    let (model, warnings) = Model::read(&s.model.to_json().unwrap()).unwrap();
    assert!(warnings.is_empty());
    assert_eq!(linework(&model, id2), &drawing);
}

#[test]
fn an_imports_plan_rotation_is_the_default_on_top_but_the_wall_starts_unrotated() {
    let mut s = Session::new();
    let wall = wall(&mut s);
    let floor = run(&mut s, "floor", json!({"boundary":[[0,0],[6000,0],[6000,4000],[0,4000]]}))["id"].as_u64().unwrap();
    let cad = import(&mut s, "default-angle", LINE, 90.);
    for (host, face, expected) in [(wall, FaceId::Exterior, P2(1700., 1350.)), (floor, FaceId::Top, P2(2450., 2100.))] {
        let placed = run(&mut s, "face_linework", input(host, face, cad))["id"].as_u64().unwrap();
        let actual = linework(&s.model, placed).curves[0].end();
        assert!(actual.dist(expected) < EPS, "{face:?}: got {actual:?}, expected {expected:?}");
    }
    let mut p = input(wall, FaceId::Exterior, cad);
    p["angle"] = json!(90);
    let placed = run(&mut s, "face_linework", p)["id"].as_u64().unwrap();
    assert!(linework(&s.model, placed).curves[0].end().dist(P2(2950., 2100.)) < EPS);
}

#[test]
fn a_curved_wall_keeps_the_anchor_station_and_physical_dimensions_even_beyond_the_edge() {
    let mut s = Session::new();
    let host = run(&mut s, "wall", json!({"points":[[0,0],[4000,0]],"arc":180,"height":3000}))["ids"][0].as_u64().unwrap();
    let cad = import(&mut s, "arc", &format!("{LINE}{CIRCLE}"), 0.);
    for face in [FaceId::Exterior, FaceId::Interior] {
        let mut p = input(host, face, cad);
        p["at"] = json!([2700, 2950]);
        let result = run(&mut s, "face_linework", p);
        assert_eq!(result["outside"], true);
        let id = result["id"].as_u64().unwrap();
        let drawing = linework(&s.model, id);
        assert!(drawing.curves[0].start().dist(P2(2700., 2950.)) < EPS);
        let (chart, d) = drawing.developed(&s.model).unwrap();
        let line = &d.curves[0];
        let frame = chart.frame(line.start());
        let screen_right = P2(-frame.normal[1], frame.normal[0]);
        let right = P2(frame.x[0], frame.x[1]).dot(screen_right).signum();
        let delta = line.end() - line.start();
        assert!(delta.dist(P2(right * 1000., 250.)) < EPS, "{face:?}: {delta:?}");
        assert!(matches!(d.curves[1], Curve::Circle { radius, .. } if (radius - 100.).abs() < EPS));
    }
}

#[test]
fn dxf_placement_skips_degenerate_strokes_at_the_applied_scale_and_keeps_good_siblings() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let coincident = "0\nLINE\n8\nJoint\n10\n0\n20\n0\n11\n0\n21\n0\n";
    let short = "0\nLINE\n8\nJoint\n10\n0\n20\n0\n11\n0.0006\n21\n0\n";
    let tiny_circle = "0\nCIRCLE\n8\nJoint\n10\n0\n20\n0\n40\n0.0006\n";
    let tiny_arc = "0\nARC\n8\nJoint\n10\n0\n20\n0\n40\n0.002\n50\n0\n51\n20\n";
    let tiny_poly = "0\nLWPOLYLINE\n8\nJoint\n90\n3\n70\n1\n10\n0\n20\n0\n10\n0.0006\n20\n0\n10\n0.0003\n20\n0.00045\n";
    let poly = concat!(
        "0\nLWPOLYLINE\n8\nJoint\n90\n6\n70\n1\n10\n0\n20\n0\n10\n0.0006\n20\n0\n10\n0.5\n20\n0\n",
        "10\n0.5\n20\n0.5\n10\n0\n20\n0.5\n10\n0\n20\n0.0006\n"
    );
    let noise = format!("{coincident}{short}{tiny_circle}{tiny_arc}{tiny_poly}{TEXT}");
    let cad = import(&mut s, "tiny-siblings", &format!("{LINE}{poly}{noise}"), 0.);
    let preview = DxfPlacement::new(&s.model, cad).unwrap();
    assert_eq!(preview.skipped_at_scale(1000.), 6);
    assert_eq!(preview.skipped_at_scale(2000.), 2);
    let mut p = input(host, FaceId::Interior, cad);
    let result = run(&mut s, "face_linework", p.clone());
    assert_eq!(result["skipped"], 6);
    let curves = &linework(&s.model, result["id"].as_u64().unwrap()).curves;
    assert_eq!(curves.len(), 2);
    assert_eq!(curves[0].end(), P2(3700., 1350.));
    let Curve::Poly { points, closed: true, .. } = &curves[1] else { panic!("lost the cleaned loop") };
    assert_eq!(points, &[P2(2700., 1100.), P2(3200., 1100.), P2(3200., 1600.), P2(2700., 1600.)]);

    p["scale"] = json!(2000);
    let result = run(&mut s, "face_linework", p);
    assert_eq!(result["skipped"], 2);
    let curves = &linework(&s.model, result["id"].as_u64().unwrap()).curves;
    assert_eq!(curves.len(), 6);
    assert!(matches!(&curves[1], Curve::Poly { points, closed: true, .. } if points.len() == 6));

    let all_noise = import(&mut s, "tiny-only", &noise, 0.);
    let before = s.model.clone();
    assert!(s.execute("face_linework", &input(host, FaceId::Interior, all_noise)).is_err());
    assert_eq!(s.model.elements.len(), before.elements.len());
}

#[test]
fn conflicting_placement_inputs_and_empty_or_oversized_drawings_leave_no_partial_result() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let cad = import(&mut s, "base", LINE, 0.);
    let empty = import(&mut s, "empty", TEXT, 0.);
    let many = import(&mut s, "many", &LINE.repeat(MAX_POINTS / 2 + 1), 0.);
    let many_drawn = import(&mut s, "circles", &CIRCLE.repeat(1500), 0.);
    let existing = stroke(&mut s, host);
    let before = s.model.clone();
    for change in [
        json!({"id":existing}),
        json!({"curves":[{"start":[0,0],"end":[5,5]}]}),
        json!({"from_cad":host}),
        json!({"from_cad":null}),
        json!({"at":null}),
        json!({"at":[MAX_COORD,1100]}),
        json!({"scale":0}),
        json!({"scale":1e14}),
        json!({"angle":"east"}),
        json!({"from_cad":empty}),
        json!({"from_cad":many}),
        json!({"from_cad":many_drawn}),
    ] {
        let mut p = input(host, FaceId::Interior, cad);
        p.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
        let error = s.execute("face_linework", &p).unwrap_err();
        assert!(!error.contains("isn't one of its parameters"), "{error}");
        assert_eq!(s.model.elements.len(), before.elements.len(), "{p}");
        assert_eq!(linework(&s.model, existing), linework(&before, existing));
    }
    for key in ["at", "scale", "angle"] {
        let mut p = json!({"id":existing});
        p[key] = if key == "at" { json!([40, 40]) } else { json!(12) };
        assert!(s.execute("face_linework", &p).is_err());
    }
}

#[test]
fn the_placement_anchor_is_the_instance_origin_and_never_its_plan_location() {
    let mut s = Session::new();
    let host = wall(&mut s);
    let source = import(&mut s, "centre", LINE, 0.);
    let Some(Element::CadImport(instance)) = s.model.elements.get(source) else { panic!("missing import") };
    let name = instance.cad.clone();
    let centred = run(&mut s, "import_cad", json!({"cad":name,"position":"center","at":[200000,-200000]}))["id"].as_u64().unwrap();
    let id = run(&mut s, "face_linework", input(host, FaceId::Interior, centred))["id"].as_u64().unwrap();
    let line = &linework(&s.model, id).curves[0];
    assert!(((line.start() + line.end()) * 0.5).dist(P2(2700., 1100.)) < EPS);
    assert!((line.end().1 - line.start().1 - 250.).abs() < EPS);
}
